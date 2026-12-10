//! Hooks (Settings → Actions → When something happens): when a dictation
//! goes into a field, a meeting or transcript is finished, a note comes
//! from the iPhone, a time of day comes round (`schedule`, with the notes
//! made since), or a meeting on the calendar is about to start
//! (`calendar`, with the earlier notes about it), run the user's script or
//! program with the text, send
//! it to a web address as signed JSON, or ask the AI to do something with
//! it (`ask`). One kind runs before a dictation is inserted and changes
//! its text. What each gets is in docs/HOOKS.md.
//!
//! Hooks are only ever added in Settings, where saving one says exactly
//! what it will run; one found in `config.toml` without that (written by
//! hand, or by something else) asks before its first run. Programs are
//! started directly, never through a shell, with the text on their standard
//! input. Hooks after the fact run one at a time on a thread of their own,
//! so nothing waits for them.

mod ask;
pub mod calendar;
mod notice;
pub mod runs;
pub mod schedule;

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local};
use serde::Serialize;
use splashdown_config::{Hook, HookEvent, HookTarget, PutIn, Settings};
use splashdown_platform::{OverlayState, Tone};
use tauri::{AppHandle, Manager};

use crate::programs::Ended;
use crate::state::AppState;
use crate::ui::Ui;
use splashdown_core::sync::Locked;

/// How long a hook after the fact may run before it's stopped.
const AFTER_LIMIT: Duration = Duration::from_secs(60);
/// How long a dictation waits for a hook that changes its text. Past
/// that it's inserted as it was.
pub const BEFORE_LIMIT: Duration = Duration::from_secs(2);
/// How long a web address has to answer.
const WEB_LIMIT: Duration = Duration::from_secs(15);
/// How long a hook's failure shows.
const WARNING_FOR: Duration = Duration::from_secs(4);
/// How much of what the AI is asked shows in a question or a list.
const ASKS_SHOWN: usize = 120;
/// What each hook gets, and examples.
const DOCS: &str = "https://github.com/bhowerton/splashdown/blob/main/docs/HOOKS.md";
/// The file in the settings folder that holds the webhook secret.
const SECRET_FILE: &str = "webhook-secret";

static UI: OnceLock<Ui> = OnceLock::new();
static QUEUE: OnceLock<Mutex<Sender<(Hook, Happened)>>> = OnceLock::new();

/// Called once at start-up with the status pill, to tell of failures.
pub fn init(ui: Ui) {
    let _ = UI.set(ui);
}

// ---------------------------------------------------------------- what happened

/// What happened, as a hook gets it.
#[derive(Debug, Clone, Serialize)]
pub struct Happened {
    pub event: &'static str,
    /// When it happened (said, for a note from the iPhone).
    pub at: String,
    /// The dictation, the note from the iPhone, the whole note (Markdown)
    /// for a meeting or transcript, the notes of the day or week for a
    /// schedule, or the meeting about to start and the earlier notes about
    /// it.
    pub text: String,
    /// The app dictated into.
    pub app: Option<String>,
    /// The dictation's preset, by name.
    pub preset: Option<String>,
    pub note: Option<NoteRef>,
    /// For a hook on a schedule: the notes in `text` were made from then
    /// until `at`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// For a hook before a meeting: the calendar event about to start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meeting: Option<Coming>,
    /// Sent by Test in Settings.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub test: bool,
    /// The preset's id, to choose the hooks.
    #[serde(skip)]
    preset_id: Option<String>,
}

/// A calendar event about to start.
#[derive(Debug, Clone, Serialize)]
pub struct Coming {
    pub title: String,
    /// When it starts.
    pub starts: String,
    /// The other people invited, by name (or address when there's no name).
    pub people: Vec<String>,
}

/// The note a meeting or transcript went into.
#[derive(Debug, Clone, Serialize)]
pub struct NoteRef {
    pub title: String,
    /// The note's file.
    pub path: PathBuf,
    /// Its summary, when it has one.
    pub summary: Option<String>,
    /// Where it is in the notes folder.
    #[serde(skip)]
    rel: String,
}

impl Happened {
    fn new(event: HookEvent, text: String, at: DateTime<Local>) -> Self {
        Happened {
            event: event.name(),
            at: at.to_rfc3339(),
            text,
            app: None,
            preset: None,
            note: None,
            since: None,
            meeting: None,
            test: false,
            preset_id: None,
        }
    }

    /// A time of day came round at `due`: the notes made from `since`
    /// until then.
    fn scheduled(notes: String, since: DateTime<Local>, due: DateTime<Local>) -> Self {
        Happened {
            since: Some(since.to_rfc3339()),
            ..Happened::new(HookEvent::Schedule, notes, due)
        }
    }

    /// A calendar event is about to start: `text` holds it and the earlier
    /// notes about it.
    fn coming(text: String, event: &calendar::Event, now: DateTime<Local>) -> Self {
        Happened {
            meeting: Some(Coming {
                title: event.title.trim().to_string(),
                starts: event.starts.to_rfc3339(),
                people: event.people.clone(),
            }),
            ..Happened::new(HookEvent::BeforeMeeting, text, now)
        }
    }

    /// The days a scheduled hook's notes are from, as a heading says it:
    /// "2026-11-10" for a day, "2026-11-03 to 2026-11-10" for more.
    fn period(&self) -> Option<String> {
        let since = DateTime::parse_from_rfc3339(self.since.as_deref()?).ok()?;
        let until = DateTime::parse_from_rfc3339(&self.at).ok()?;
        let day = |t: DateTime<chrono::FixedOffset>| t.format("%Y-%m-%d").to_string();
        // A day, give or take the hour a clock change adds.
        Some(if until - since <= chrono::Duration::hours(25) {
            day(until)
        } else {
            format!("{} to {}", day(since), day(until))
        })
    }

    /// A dictation into `app` with the preset `(id, name)`.
    pub fn dictation(
        event: HookEvent,
        text: &str,
        app: Option<&str>,
        preset: (&str, &str),
    ) -> Self {
        Happened {
            app: app.map(str::to_string),
            preset: Some(preset.1.to_string()),
            preset_id: Some(preset.0.to_string()),
            ..Happened::new(event, text.to_string(), Local::now())
        }
    }

    /// A note said on the iPhone at `at`.
    pub fn phone(text: &str, at: DateTime<Local>) -> Self {
        Happened::new(HookEvent::PhoneNote, text.to_string(), at)
    }

    /// The note at `rel` in the notes folder, finished.
    fn note(settings: &Settings, event: HookEvent, rel: &str) -> Result<Self, String> {
        let store = crate::notes::existing_store_for(settings.notes.folder.clone())
            .ok_or_else(|| format!("there's no note at {rel}"))?;
        let note = store.read(rel).map_err(|e| e.to_string())?;
        let summary =
            crate::notes::markdown::section(&note.body, "Summary").filter(|s| !s.trim().is_empty());
        Ok(Happened {
            note: Some(NoteRef {
                title: crate::notes::markdown::title_of(&note.body),
                path: store.root().join(rel),
                summary,
                rel: rel.to_string(),
            }),
            ..Happened::new(event, note.body, Local::now())
        })
    }

    /// The details a program gets in its environment.
    fn env(&self) -> Vec<(&'static str, String)> {
        let mut env = vec![
            ("SPLASHDOWN_EVENT", self.event.to_string()),
            ("SPLASHDOWN_AT", self.at.clone()),
        ];
        if let Some(app) = &self.app {
            env.push(("SPLASHDOWN_APP", app.clone()));
        }
        if let Some(preset) = &self.preset {
            env.push(("SPLASHDOWN_PRESET", preset.clone()));
        }
        if let Some(since) = &self.since {
            env.push(("SPLASHDOWN_SINCE", since.clone()));
        }
        if let Some(note) = &self.note {
            env.push(("SPLASHDOWN_TITLE", note.title.clone()));
            env.push(("SPLASHDOWN_NOTE", note.path.to_string_lossy().into_owned()));
        }
        if let Some(meeting) = &self.meeting {
            env.push(("SPLASHDOWN_TITLE", meeting.title.clone()));
            env.push(("SPLASHDOWN_STARTS", meeting.starts.clone()));
            env.push(("SPLASHDOWN_PEOPLE", meeting.people.join(", ")));
        }
        if self.test {
            env.push(("SPLASHDOWN_TEST", "1".into()));
        }
        env
    }
}

// ---------------------------------------------------------------- after the fact

/// Runs the hooks for what happened, one at a time in the background.
pub fn fire(app: &AppHandle, happened: Happened) {
    let Some(settings) = app.try_state::<AppState>().map(|s| s.settings()) else {
        return;
    };
    let Some(event) = event_named(happened.event) else {
        return;
    };
    let title = happened.note.as_ref().map(|n| n.title.as_str());
    let hooks: Vec<Hook> = settings
        .hooks
        .iter()
        .filter(|h| h.applies_to(event, happened.preset_id.as_deref(), title))
        .cloned()
        .collect();
    if hooks.is_empty() {
        return;
    }
    for hook in hooks {
        run_later(app, hook, happened.clone());
    }
}

/// Puts one hook in line to run for what happened, in the background.
fn run_later(app: &AppHandle, hook: Hook, happened: Happened) {
    let queue = QUEUE.get_or_init(|| {
        let (send, receive) = channel::<(Hook, Happened)>();
        let app = app.clone();
        let started = std::thread::Builder::new()
            .name("hooks".into())
            .spawn(move || {
                for (hook, happened) in receive {
                    // Not allowed to run: nothing happened.
                    if !hook.trusted && !allowed(&app, &hook) {
                        continue;
                    }
                    // Nor allowed to give the text to a cloud AI.
                    if !may_go_to_the_cloud(&app, &hook) {
                        continue;
                    }
                    // A hook at work is no time for an update to restart
                    // the app: before it, and again when it's done.
                    crate::updates::active();
                    // From here, so that how long it took doesn't count
                    // the wait for an answer.
                    let started = Instant::now();
                    let result = run_after(&app, &hook, &happened);
                    crate::updates::active();
                    let (ok, said) = match &result {
                        Ok(did) => (true, did.said.clone()),
                        Err(e) => (false, e.clone()),
                    };
                    runs::record(
                        &app,
                        runs::Run {
                            at: Local::now().to_rfc3339(),
                            event: happened.event.to_string(),
                            hook: name(&hook),
                            about: notice::about(&happened),
                            ok,
                            said,
                            took: started.elapsed().as_secs_f32(),
                        },
                    );
                    match result {
                        Err(e) => {
                            tracing::warn!("hook {} ({}): {e}", name(&hook), happened.event);
                            warn(&format!("{}: {e}", name(&hook)));
                        }
                        // The user asked to be told when it has written.
                        Ok(Did {
                            said,
                            wrote: Some(wrote),
                        }) if hook.notify => notice::tell(&app, &hook, &happened, &said, &wrote),
                        Ok(_) => {}
                    }
                }
            });
        if let Err(e) = started {
            tracing::error!("couldn't start running hooks: {e}");
        }
        Mutex::new(send)
    });
    let _ = queue.locked().send((hook, happened));
}

/// A meeting's or transcript's note at `rel` is finished.
pub fn note_finished(app: &AppHandle, event: HookEvent, rel: &str) {
    let Some(settings) = app.try_state::<AppState>().map(|s| s.settings()) else {
        return;
    };
    if !settings.hooks.iter().any(|h| h.applies(event, None)) {
        return;
    }
    match Happened::note(&settings, event, rel) {
        Ok(happened) => fire(app, happened),
        Err(e) => tracing::warn!("a hook couldn't read {rel}: {e}"),
    }
}

/// What a hook did.
struct Did {
    /// In a few words, for what ran: "Added to Briefs".
    said: String,
    /// What the AI wrote, for a hook that asked it and got something.
    wrote: Option<String>,
}

impl Did {
    fn only(said: impl Into<String>) -> Self {
        Did {
            said: said.into(),
            wrote: None,
        }
    }
}

/// Runs a hook for what happened, once it's allowed to: what it did.
fn run_after(app: &AppHandle, hook: &Hook, happened: &Happened) -> Result<Did, String> {
    match &hook.run {
        HookTarget::Program { path, args } => {
            match crate::programs::run(path, args, &happened.text, &happened.env(), AFTER_LIMIT)? {
                Ended::Finished { ok: true, .. } => Ok(Did::only("Ran without errors")),
                Ended::Finished { error, .. } if !error.is_empty() => Err(error),
                Ended::Finished { .. } => Err("stopped with an error".into()),
                Ended::TooLong => Err(format!("stopped after {} seconds", AFTER_LIMIT.as_secs())),
            }
        }
        HookTarget::Web { url } => {
            let body = serde_json::to_string(happened).map_err(|e| e.to_string())?;
            send(app, url, happened.event, body)?;
            Ok(Did::only(format!("Sent to {}", host(url))))
        }
        HookTarget::Ask { .. } => {
            let asked = ask::Asked::of(hook).ok_or("not something to ask")?;
            ask::run(app, &asked, happened)
        }
    }
}

// ---------------------------------------------------------------- now

/// Runs a hook that's on a schedule or before a meeting now, as if its
/// time had come, on the notes it would get: what it's running on, in a few
/// words. Its result is put where the hook says, and shown, since it was
/// asked for.
pub fn run_now(app: &AppHandle, hook: &Hook) -> Result<String, String> {
    let (happened, on) = match (hook.when, &hook.schedule) {
        (HookEvent::Schedule, Some(schedule)) => {
            let (happened, notes) = schedule::now(app, hook)
                .ok_or_else(|| format!("You have no notes from {}.", schedule.covers.words()))?;
            (happened, format!("your notes ({notes})"))
        }
        (HookEvent::BeforeMeeting, _) => calendar::next(app, hook).ok_or(
            "No meeting on your calendar in the next week has earlier notes to write from.",
        )?,
        _ => {
            return Err(
                "This hook runs when something happens: there's nothing to run it on now.".into(),
            );
        }
    };
    let hook = Hook {
        notify: true,
        ..hook.clone()
    };
    let named = name(&hook);
    tracing::info!("running the hook {named} now");
    run_later(app, hook, happened);
    Ok(format!("Running “{named}” on {on}"))
}

/// Whether a hook can be run now: it's on a schedule or before a meeting,
/// so it has notes of its own to run on.
fn runs_now(hook: &Hook) -> bool {
    matches!(hook.when, HookEvent::Schedule | HookEvent::BeforeMeeting)
}

/// The hooks that can be run by saying their name ("run my weekly
/// review"), as the planner of voice actions sees the user's own actions:
/// ones that ask the AI, are on, and can be run now.
pub fn for_planner(hooks: &[Hook]) -> Vec<splashdown_core::action::Mine> {
    hooks
        .iter()
        .filter(|h| h.on && runs_now(h) && matches!(h.run, HookTarget::Ask { .. }))
        .map(|h| splashdown_core::action::Mine {
            name: name(h),
            about: format!(
                "writes it now from {}, without waiting for its time",
                given(h)
            ),
            takes_text: false,
        })
        .collect()
}

/// Runs the hook called `name` now, for a voice action: what it's running
/// on. `None` when no hook that can be run by name is called that.
pub fn run_named(app: &AppHandle, called: &str) -> Option<Result<String, String>> {
    let settings = app.try_state::<AppState>()?.settings();
    let hook = settings.hooks.iter().find(|h| {
        h.on && runs_now(h)
            && matches!(h.run, HookTarget::Ask { .. })
            && name(h).eq_ignore_ascii_case(called.trim())
    })?;
    Some(run_now(app, hook))
}

/// Asks before running a hook that wasn't set up in Settings; allowing it
/// means not asking again.
fn allowed(app: &AppHandle, hook: &Hook) -> bool {
    let event = when(hook);
    let answer = crate::prompt::ask(
        app,
        &format!("Run “{}” {event}?", name(hook)),
        &format!(
            "{}. It's in your settings, but wasn't added in Settings.",
            describe(hook)
        ),
        &["Allow", "Don't run it"],
    );
    if answer != Some(0) {
        return false;
    }
    let state = app.state::<AppState>();
    let saved = state.update(app, |s| {
        for h in &mut s.hooks {
            if h.runs_same_as(hook) && h.preset == hook.preset {
                h.trusted = true;
            }
        }
    });
    if let Err(e) = saved {
        tracing::warn!("couldn't remember allowing a hook: {e}");
    }
    crate::state::settings_changed_elsewhere(app);
    true
}

/// Asks, once, before a hook gives its text to a cloud AI the user hasn't
/// agreed to for it: one saved while the AI was on this computer, or with
/// another cloud AI, or added outside Settings. Agreeing is remembered
/// with the AI's name. True when there's nothing to ask.
fn may_go_to_the_cloud(app: &AppHandle, hook: &Hook) -> bool {
    let Some(state) = app.try_state::<AppState>() else {
        return true;
    };
    let ai = crate::meeting::summary_ai(&state.settings());
    let Some(cloud) = hook.cloud_to_ask(ai.as_ref().map(|(name, local)| (name.as_str(), *local)))
    else {
        return true;
    };
    let answer = crate::prompt::ask(
        app,
        &format!("Let “{}” use {cloud}?", name(hook)),
        &format!(
            "It gives {} to the AI, which is now {cloud}, in the cloud. Each time it runs, that text is sent there. You're asked once.",
            given(hook)
        ),
        &["Allow", "Don't run it"],
    );
    if answer != Some(0) {
        tracing::info!("the hook {} wasn't allowed to use {cloud}", name(hook));
        return false;
    }
    let agreed = cloud.to_string();
    let saved = state.update(app, |s| {
        for h in &mut s.hooks {
            if h.runs_same_as(hook) && h.preset == hook.preset {
                h.cloud_ok = Some(agreed.clone());
            }
        }
    });
    if let Err(e) = saved {
        tracing::warn!("couldn't remember that a hook may use {cloud}: {e}");
    }
    crate::state::settings_changed_elsewhere(app);
    true
}

/// Shows a hook's failure for a moment without stalling the hooks queue.
fn warn(text: &str) {
    let Some(ui) = UI.get() else {
        return;
    };
    ui.show(OverlayState::Message {
        tone: Tone::Warning,
        text: text.to_string(),
    });
    let shown = ui.generation();
    let ui = ui.clone();
    std::thread::spawn(move || {
        std::thread::sleep(WARNING_FOR);
        ui.hide_if_unchanged(shown);
    });
}

// ---------------------------------------------------------------- before inserting

/// A hook will change this preset's dictations before they're inserted (so
/// they aren't typed as they stream in).
pub fn changes_text(settings: &Settings, preset: &str) -> bool {
    settings
        .hooks
        .iter()
        .any(|h| h.applies(HookEvent::BeforeInsert, Some(preset)))
}

/// Runs the hooks that change a dictation, in order: the text to insert, or
/// why it's inserted as it was. Blocks for up to `BEFORE_LIMIT` each.
pub fn change(
    app: &AppHandle,
    settings: &Settings,
    mut happened: Happened,
) -> Result<String, String> {
    for hook in settings
        .hooks
        .iter()
        .filter(|h| h.applies(HookEvent::BeforeInsert, happened.preset_id.as_deref()))
    {
        if !hook.trusted && !allowed(app, hook) {
            continue;
        }
        happened.text = changed(hook, &happened)?;
    }
    Ok(happened.text)
}

fn changed(hook: &Hook, happened: &Happened) -> Result<String, String> {
    // Only a program answers in time to change a dictation.
    let HookTarget::Program { path, args } = &hook.run else {
        return Ok(happened.text.clone());
    };
    let who = name(hook);
    match crate::programs::run(path, args, &happened.text, &happened.env(), BEFORE_LIMIT)
        .map_err(|e| format!("{who}: {e}"))?
    {
        Ended::Finished {
            ok: true, output, ..
        } => {
            let output = output.trim_end_matches(['\n', '\r']);
            if output.trim().is_empty() {
                Err(format!("{who} gave back no text"))
            } else {
                Ok(output.to_string())
            }
        }
        Ended::Finished { error, .. } if !error.is_empty() => Err(format!("{who}: {error}")),
        Ended::Finished { .. } => Err(format!("{who} stopped with an error")),
        Ended::TooLong => Err(format!(
            "{who} took over {} seconds",
            BEFORE_LIMIT.as_secs()
        )),
    }
}

// ---------------------------------------------------------------- web addresses

/// Posts `body` (what happened, as JSON) to `url`, signed with the secret,
/// trying once more if the server or network failed.
pub(super) fn send(app: &AppHandle, url: &str, event: &str, body: String) -> Result<(), String> {
    if app.state::<AppState>().settings().general.local_only
        && !splashdown_config::is_local_url(url)
    {
        return Err("Local-only mode is on, so webhooks only go to this computer.".into());
    }
    let secret = secret()?;
    let client = reqwest::Client::builder()
        .timeout(WEB_LIMIT)
        // Never follow redirects: avoids leaking HMAC headers or bouncing into
        // internal endpoints.
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Splashdown/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| e.to_string())?;
    let mut last = String::new();
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let at = chrono::Utc::now().timestamp().to_string();
        let request = client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header("X-Splashdown-Event", event)
            .header("X-Splashdown-Timestamp", &at)
            .header("X-Splashdown-Signature", signature(&secret, &at, &body))
            .body(body.clone())
            .send();
        match tauri::async_runtime::block_on(request) {
            Ok(r) if r.status().is_success() => return Ok(()),
            Ok(r) if r.status().is_server_error() => {
                last = format!("the server said {}", r.status())
            }
            Ok(r) => return Err(format!("the server said {}", r.status())),
            Err(e) if e.is_timeout() => last = "no answer in time".into(),
            Err(e) => last = format!("couldn't reach it ({})", short_error(&e)),
        }
    }
    Err(last)
}

fn short_error(e: &reqwest::Error) -> String {
    use std::error::Error;
    let mut source: &dyn Error = e;
    while let Some(inner) = source.source() {
        source = inner;
    }
    source.to_string()
}

/// `sha256=` and the HMAC-SHA256 of `"{timestamp}.{body}"` with the
/// secret, in hex: what `X-Splashdown-Signature` holds.
fn signature(secret: &str, at: &str, body: &str) -> String {
    use hmac::{Hmac, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes())
        .expect("HMAC takes a key of any length");
    mac.update(at.as_bytes());
    mac.update(b".");
    mac.update(body.as_bytes());
    format!("sha256={}", hex(&mac.finalize().into_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn secret_file() -> Result<PathBuf, String> {
    Ok(crate::engine::paths()?.config_dir.join(SECRET_FILE))
}

/// Serializes first-time creation / rotation of the webhook secret file.
static SECRET_LOCK: Mutex<()> = Mutex::new(());

/// The secret webhooks are signed with, made the first time it's needed.
fn secret() -> Result<String, String> {
    let _guard = SECRET_LOCK.locked();
    let file = secret_file()?;
    if let Ok(secret) = std::fs::read_to_string(&file)
        && !secret.trim().is_empty()
    {
        return Ok(secret.trim().to_string());
    }
    write_new_secret(&file)
}

fn new_secret(file: &std::path::Path) -> Result<String, String> {
    let _guard = SECRET_LOCK.locked();
    write_new_secret(file)
}

fn write_new_secret(file: &std::path::Path) -> Result<String, String> {
    use std::io::Write;
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let secret = format!("sds_{}", hex(&bytes));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(file)
            .map_err(|e| e.to_string())?;
        f.write_all(secret.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    {
        let mut f = std::fs::File::create(file).map_err(|e| e.to_string())?;
        f.write_all(secret.as_bytes()).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
    }
    Ok(secret)
}

// ---------------------------------------------------------------- words

fn event_named(name: &str) -> Option<HookEvent> {
    [
        HookEvent::Dictation,
        HookEvent::BeforeInsert,
        HookEvent::Meeting,
        HookEvent::Transcript,
        HookEvent::PhoneNote,
        HookEvent::Schedule,
        HookEvent::BeforeMeeting,
    ]
    .into_iter()
    .find(|e| e.name() == name)
}

/// What a hook is called: its program's file name, its web address's
/// host, or the name the user gave what the AI is asked.
fn name(hook: &Hook) -> String {
    match &hook.run {
        HookTarget::Program { path, .. } => std::path::Path::new(path)
            .file_name()
            .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned()),
        HookTarget::Web { url } => host(url),
        HookTarget::Ask { name, .. } => name.trim().to_string(),
    }
}

/// A web address's host.
fn host(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .unwrap_or(url)
        .to_string()
}

/// When a hook runs, to end a sentence.
fn when(hook: &Hook) -> String {
    match hook.when {
        HookEvent::Dictation => "after each dictation",
        HookEvent::BeforeInsert => "to change each dictation",
        HookEvent::Meeting => "after each meeting",
        HookEvent::Transcript => "after each transcript",
        HookEvent::PhoneNote => "for each note from your iPhone",
        HookEvent::Schedule => {
            return hook
                .schedule
                .as_ref()
                .map_or_else(|| "on a schedule".into(), schedule::words);
        }
        HookEvent::BeforeMeeting => return calendar::words(hook),
    }
    .into()
}

/// What a hook is given, to go in a sentence: "the text", the notes a
/// scheduled one reads, or what one before a meeting does.
fn given(hook: &Hook) -> String {
    match (hook.when, &hook.schedule) {
        (HookEvent::Schedule, Some(schedule)) => {
            format!("your notes from {}", schedule.covers.words())
        }
        (HookEvent::Schedule, None) => "your notes".into(),
        (HookEvent::BeforeMeeting, _) => "the meeting and your earlier notes about it".into(),
        _ => "the text".into(),
    }
}

/// What a hook does and when, in a line: for the confirmation before a
/// settings file that has it is imported.
pub(crate) fn summary(hook: &Hook) -> String {
    format!("{} {}", describe(hook), when(hook))
}

/// What a hook does, in a sentence.
fn describe(hook: &Hook) -> String {
    match &hook.run {
        HookTarget::Program { path, args } => {
            let mut line = format!("Runs {path}");
            for arg in args {
                line.push(' ');
                if arg.is_empty() || arg.contains(char::is_whitespace) {
                    line.push_str(&format!("“{arg}”"));
                } else {
                    line.push_str(arg);
                }
            }
            line
        }
        HookTarget::Web { url } => format!("Sends {} to {url}", given(hook)),
        HookTarget::Ask {
            instruction,
            put,
            to,
            ..
        } => {
            let to = to.as_deref().unwrap_or_default();
            let puts = match put {
                PutIn::Note => "puts what it writes in the note".to_string(),
                PutIn::OtherNote => format!("adds what it writes to the note {to}"),
                PutIn::File => format!("adds what it writes to {to}"),
                PutIn::Clipboard => "copies what it writes".to_string(),
                PutIn::Web => format!("sends what it writes to {to}"),
                PutIn::Reminders => match to.trim() {
                    "" => "adds a reminder to your Reminders for each to-do it writes".to_string(),
                    list => format!(
                        "adds a reminder to your Reminders list {list} for each to-do it writes"
                    ),
                },
                // The addresses as the hook has them: what the draft is to.
                PutIn::EmailDraft => match PutIn::addresses(to) {
                    Some(to) if !to.is_empty() => format!(
                        "opens what it writes as an email draft to {}, which is not sent",
                        to.join(", ")
                    ),
                    _ => "opens what it writes as an email draft to no one, which is not sent"
                        .to_string(),
                },
            };
            let asks: String = instruction.trim().chars().take(ASKS_SHOWN).collect();
            let more = if instruction.trim().chars().count() > ASKS_SHOWN {
                "…"
            } else {
                ""
            };
            format!(
                "Gives {} to the AI with “{asks}{more}” and {puts}",
                given(hook)
            )
        }
    }
}

// ---------------------------------------------------------------- Settings

/// What's wrong with a hook before it's saved, if anything.
#[tauri::command]
pub fn hooks_problem(hook: Hook) -> Option<String> {
    hook.problem()
}

/// Test: runs the hook now with sample text for its event; what happened.
/// What the AI writes is shown, not put anywhere.
#[tauri::command]
pub async fn hooks_test(
    hook: Hook,
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> Result<String, String> {
    crate::commands::require_window(&window, &["settings"])?;
    if let Some(problem) = hook.problem() {
        return Err(problem);
    }
    tauri::async_runtime::spawn_blocking(move || test(&app, &hook))
        .await
        .map_err(|e| e.to_string())?
}

/// Run now: runs a hook on a schedule or before a meeting as if its time
/// had come; what it's running on. What it writes goes where the hook
/// says, and is shown when it's done.
#[tauri::command]
pub async fn hooks_run_now(
    hook: Hook,
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> Result<String, String> {
    crate::commands::require_window(&window, &["settings"])?;
    if let Some(problem) = hook.problem() {
        return Err(problem);
    }
    tauri::async_runtime::spawn_blocking(move || run_now(&app, &hook))
        .await
        .map_err(|e| e.to_string())?
}

/// The AI that a hook's instruction goes to, and whether it's on this
/// computer; `None` without one.
#[tauri::command]
pub fn hooks_ai(app: AppHandle) -> Option<(String, bool)> {
    let settings = app.try_state::<AppState>()?.settings();
    crate::meeting::summary_ai(&settings)
}

fn test(app: &AppHandle, hook: &Hook) -> Result<String, String> {
    if let Some(asked) = ask::Asked::of(hook) {
        // A scheduled hook is tried on the notes it would get now, and one
        // before a meeting on the next meeting that has earlier notes,
        // when there are any: a sample says little about the user's own.
        let own = schedule::now(app, hook)
            .map(|(happened, notes)| (happened, format!("your notes ({notes})")))
            .or_else(|| calendar::next(app, hook));
        let (happened, from, there) = match own {
            Some((happened, from)) => (happened, from, "your notes".to_string()),
            None => (
                ask::sample(hook.when),
                "a sample".to_string(),
                "the sample".to_string(),
            ),
        };
        return Ok(match ask::write(app, asked.instruction, &happened)? {
            Some(text) => {
                // Said, not done: Test puts nothing anywhere.
                let would = ask::would(&asked, &happened, &text)
                    .map_or_else(String::new, |would| format!("\n\n{would}"));
                format!("From {from}, it wrote:\n\n{text}{would}")
            }
            None => format!("It found nothing to do in {there}."),
        });
    }
    let happened = sample(hook.when);
    match (&hook.run, hook.when) {
        (HookTarget::Program { .. }, HookEvent::BeforeInsert) => {
            let text = changed(hook, &happened)?;
            Ok(format!("It gave back: “{}”", text.trim()))
        }
        (HookTarget::Program { path, args }, _) => {
            match crate::programs::run(path, args, &happened.text, &happened.env(), AFTER_LIMIT)? {
                Ended::Finished { ok: true, .. } => Ok("It ran without errors.".into()),
                Ended::Finished { error, .. } if !error.is_empty() => Err(error),
                Ended::Finished { .. } => Err("It stopped with an error.".into()),
                Ended::TooLong => Err(format!(
                    "It ran over {} seconds and was stopped.",
                    AFTER_LIMIT.as_secs()
                )),
            }
        }
        (HookTarget::Web { url }, _) => {
            let body = serde_json::to_string(&happened).map_err(|e| e.to_string())?;
            send(app, url, happened.event, body).map(|()| "Sent, and the server took it.".into())
        }
        (HookTarget::Ask { .. }, _) => Err("That isn't something to test.".into()),
    }
}

/// Sample text for Test.
fn sample(event: HookEvent) -> Happened {
    let mut happened = match event {
        HookEvent::Dictation | HookEvent::BeforeInsert => Happened::dictation(
            event,
            "This is a test from Splashdown.",
            Some("Notes"),
            ("default", "Default"),
        ),
        HookEvent::PhoneNote => Happened::phone("This is a test from Splashdown.", Local::now()),
        HookEvent::Schedule => {
            let now = Local::now();
            Happened::scheduled(
                schedule::SAMPLE.into(),
                now - chrono::Duration::days(7),
                now,
            )
        }
        HookEvent::BeforeMeeting => {
            let now = Local::now();
            let event = calendar::Event {
                id: String::new(),
                starts: now + chrono::Duration::minutes(10),
                all_day: false,
                declined: false,
                title: "Pricing review".into(),
                link: None,
                people: vec!["Dana Lee".into(), "Sam Reyes".into()],
            };
            Happened::coming(calendar::SAMPLE.into(), &event, now)
        }
        HookEvent::Meeting | HookEvent::Transcript => {
            let title = if event == HookEvent::Meeting {
                "Test meeting"
            } else {
                "Test transcript"
            };
            Happened {
                note: Some(NoteRef {
                    title: title.into(),
                    path: PathBuf::new(),
                    summary: Some("A test from Splashdown.".into()),
                    rel: String::new(),
                }),
                ..Happened::new(
                    event,
                    format!(
                        "# {title}\n\n## Summary\n\nA test from Splashdown.\n\n## Transcript\n\n**[0:00] You:** This is a test.\n"
                    ),
                    Local::now(),
                )
            }
        }
    };
    happened.test = true;
    happened
}

/// Settings → What each one gets: the hooks reference.
#[tauri::command]
pub fn hooks_docs_page() -> Result<(), String> {
    splashdown_platform::open_url(DOCS).map_err(|e| e.to_string())
}

/// The secret webhooks are signed with, to give to the receiving end.
#[tauri::command]
pub fn hooks_secret(window: tauri::WebviewWindow) -> Result<String, String> {
    crate::commands::require_window(&window, &["settings"])?;
    secret()
}

/// A new secret, after the old one was shared by mistake.
#[tauri::command]
pub fn hooks_new_secret(window: tauri::WebviewWindow) -> Result<String, String> {
    crate::commands::require_window(&window, &["settings"])?;
    new_secret(&secret_file()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhooks_are_signed_as_documented() {
        // openssl: printf '1700000000.{"event":"test"}' | openssl dgst -sha256 -hmac sds_example
        assert_eq!(
            signature("sds_example", "1700000000", r#"{"event":"test"}"#),
            "sha256=1b2905a82cfcfd0b94ab961e72682041ebcd30560989f075185a3195ef5331a8"
        );
    }

    #[test]
    fn what_a_hook_gets() {
        let happened = Happened::dictation(
            HookEvent::Dictation,
            "Ship it",
            Some("Slack"),
            ("chat", "Chat"),
        );
        let json: serde_json::Value = serde_json::to_value(&happened).unwrap();
        assert_eq!(json["event"], "dictation");
        assert_eq!(json["text"], "Ship it");
        assert_eq!(json["app"], "Slack");
        assert_eq!(json["preset"], "Chat");
        assert!(json.get("preset_id").is_none());
        assert!(json.get("test").is_none());
        let env = happened.env();
        assert!(env.contains(&("SPLASHDOWN_EVENT", "dictation".into())));
        assert!(env.contains(&("SPLASHDOWN_APP", "Slack".into())));
        let test = sample(HookEvent::Meeting);
        assert!(test.text.contains("## Summary"));
        assert!(test.env().contains(&("SPLASHDOWN_TEST", "1".into())));
        assert_eq!(serde_json::to_value(&test).unwrap()["test"], true);
    }

    #[test]
    fn hooks_are_named_by_program_or_host() {
        let hook = |run| Hook {
            when: HookEvent::Meeting,
            run,
            preset: None,
            title_has: None,
            on: true,
            trusted: false,
            notify: false,
            cloud_ok: None,
            schedule: None,
            before: None,
        };
        let asks = hook(HookTarget::Ask {
            name: " Follow-up email ".into(),
            instruction: "Draft a follow-up email to the people in this meeting.".into(),
            put: PutIn::OtherNote,
            to: Some("Drafts".into()),
        });
        assert_eq!(name(&asks), "Follow-up email");
        assert_eq!(
            summary(&asks),
            "Gives the text to the AI with “Draft a follow-up email to the people in this meeting.” and adds what it writes to the note Drafts after each meeting"
        );
        assert_eq!(
            name(&hook(HookTarget::Program {
                path: "/Users/me/bin/to-slack.sh".into(),
                args: vec![]
            })),
            "to-slack.sh"
        );
        assert_eq!(
            name(&hook(HookTarget::Web {
                url: "https://hooks.zapier.com/hooks/catch/1/abc".into()
            })),
            "hooks.zapier.com"
        );
        for event in [
            HookEvent::Dictation,
            HookEvent::BeforeInsert,
            HookEvent::Meeting,
            HookEvent::Transcript,
            HookEvent::PhoneNote,
            HookEvent::Schedule,
            HookEvent::BeforeMeeting,
        ] {
            assert_eq!(event_named(event.name()), Some(event));
        }
        let weekly = Hook {
            when: HookEvent::Schedule,
            schedule: Some(splashdown_config::Schedule {
                at: "16:00".into(),
                days: vec![splashdown_config::Day::Fri],
                covers: splashdown_config::Covers::Week,
            }),
            ..asks.clone()
        };
        assert_eq!(
            summary(&weekly),
            "Gives your notes from the last 7 days to the AI with “Draft a follow-up email to the people in this meeting.” and adds what it writes to the note Drafts on Fridays at 16:00"
        );
        let brief = Hook {
            when: HookEvent::BeforeMeeting,
            before: Some(splashdown_config::Before { minutes: 15 }),
            ..asks.clone()
        };
        assert_eq!(
            summary(&brief),
            "Gives the meeting and your earlier notes about it to the AI with “Draft a follow-up email to the people in this meeting.” and adds what it writes to the note Drafts 15 minutes before a meeting on your calendar"
        );
        let sent = Hook {
            run: HookTarget::Web {
                url: "https://example.com/brief".into(),
            },
            before: None,
            ..brief
        };
        assert_eq!(
            summary(&sent),
            "Sends the meeting and your earlier notes about it to https://example.com/brief 10 minutes before a meeting on your calendar"
        );
        let test = sample(HookEvent::BeforeMeeting);
        assert_eq!(test.meeting.as_ref().unwrap().title, "Pricing review");
        assert!(test.test && test.text.starts_with("# Pricing review\n["));
    }

    #[cfg(unix)]
    #[test]
    fn a_hook_changes_the_text_or_says_why_not() {
        let dir = std::env::temp_dir().join(format!("sd-hooks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = |name: &str, body: &str| {
            use std::os::unix::fs::PermissionsExt;
            let path = dir.join(name);
            std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            Hook {
                when: HookEvent::BeforeInsert,
                run: HookTarget::Program {
                    path: path.to_string_lossy().into_owned(),
                    args: vec![],
                },
                preset: Some("code".into()),
                title_has: None,
                on: true,
                trusted: true,
                notify: false,
                cloud_ok: None,
                schedule: None,
                before: None,
            }
        };
        let happened =
            Happened::dictation(HookEvent::BeforeInsert, "use react", None, ("code", "Code"));
        let fix = script("fix.sh", "sed 's/react/React/'");
        assert_eq!(changed(&fix, &happened).unwrap(), "use React");
        let empty = script("empty.sh", "cat >/dev/null");
        assert!(changed(&empty, &happened).unwrap_err().contains("no text"));
        let slow = script("slow.sh", "sleep 5");
        assert!(changed(&slow, &happened).unwrap_err().contains("took over"));
        let settings = Settings {
            hooks: vec![fix],
            ..Settings::default()
        };
        assert!(changes_text(&settings, "code"));
        assert!(!changes_text(&settings, "email"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
