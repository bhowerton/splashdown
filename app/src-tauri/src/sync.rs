//! Folder-backed, conflict-free cross-device sync (`splashdown_config::sync`).
//!
//! Each device writes only its own JSON snapshot under
//! `<sync_folder>/devices/<device_id>.json` and polls peer snapshots every 30 s
//! (plus whenever local settings or writing styles change). API keys, hotkeys,
//! microphones, models, hooks, actions, and dictation history never leave this
//! computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use splashdown_config::Settings;
use splashdown_config::sync::{
    self as cfg_sync, DeviceSnapshot, FolderSummary, JoinMode, PeerDevice, SNAPSHOT_VERSION,
};
use splashdown_core::sync::Locked;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::commands::require_window;
use crate::notes::CloudPlace;
use crate::snapshot::Snapshot;
use crate::state::AppState;

/// Default folder name created inside a chosen cloud drive.
pub const SYNC_FOLDER_NAME: &str = "Splashdown Sync";

const DEVICES_DIR: &str = "devices";
const LOCAL_STATE_FILE: &str = "sync-state.json";
const POLL_INTERVAL: Duration = Duration::from_secs(30);
const STARTUP_DELAY: Duration = Duration::from_secs(2);

/// Serializes all sync read/merge/write passes so concurrent saves and background
/// polls never race on `sync-state.json` or the device snapshot file.
static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// Suppresses re-entrant `notify_local_change` calls triggered while `sync_once`
/// itself is writing merged remote updates into `AppState`.
static IN_SYNC_APPLY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default, Clone)]
struct RuntimeStatus {
    last_synced_ms: Option<u64>,
    summary: FolderSummary,
    error: Option<String>,
    /// Last observed directory signature (`filename -> (mtime, len)`).
    dir_stamp: BTreeMap<String, (Option<SystemTime>, u64)>,
}

static STATUS: Mutex<RuntimeStatus> = Mutex::new(RuntimeStatus {
    last_synced_ms: None,
    summary: FolderSummary {
        devices: Vec::new(),
        words: 0,
        snippets: 0,
        replacements: 0,
        presets: 0,
        transforms: 0,
        styles: 0,
    },
    error: None,
    dir_stamp: BTreeMap::new(),
});

/// One candidate cloud drive shown in Settings → Privacy & system → Sync.
#[derive(Debug, Clone, Serialize)]
pub struct SyncPlace {
    pub service: String,
    pub account: Option<String>,
    pub folder: String,
    pub label: String,
    pub icon: Option<String>,
    /// True when the user's Notes folder is already kept in this same service.
    pub same_as_notes: bool,
}

/// Full status payload returned to Settings.
#[derive(Debug, Clone, Serialize)]
pub struct SyncStatus {
    pub enabled: bool,
    pub folder: Option<String>,
    pub label: Option<String>,
    pub service: Option<String>,
    pub service_icon: Option<String>,
    pub device_id: Option<String>,
    pub device_name: String,
    pub vocabulary: bool,
    pub snippets: bool,
    pub presets: bool,
    pub style: bool,
    pub last_synced_ms: Option<u64>,
    pub devices: Vec<PeerDevice>,
    pub summary: FolderSummary,
    pub error: Option<String>,
    pub places: Vec<SyncPlace>,
}

/// Response from enabling sync or running an immediate sync pass.
#[derive(Serialize)]
pub struct SyncActionResult {
    pub status: SyncStatus,
    pub state: Snapshot,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn current_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        std::env::consts::OS
    }
}

fn friendly_device_name() -> String {
    #[cfg(windows)]
    {
        if let Ok(name) = std::env::var("COMPUTERNAME") {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        return "Windows PC".into();
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        // SAFETY: `buf` is a writable stack buffer of length `buf.len()`.
        let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) == 0 };
        if ok {
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            if let Ok(raw) = std::str::from_utf8(&buf[..end]) {
                let clean = raw.trim().trim_end_matches(".local").trim();
                if !clean.is_empty() {
                    return clean.to_string();
                }
            }
        }
        if cfg!(target_os = "macos") {
            "Mac".into()
        } else {
            "Computer".into()
        }
    }
}

fn generate_device_id() -> String {
    let mut bytes = [0u8; 6];
    let _ = getrandom::fill(&mut bytes);
    let prefix = if cfg!(target_os = "macos") {
        "mac"
    } else if cfg!(windows) {
        "win"
    } else {
        "dev"
    };
    let mut hex = String::with_capacity(12);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("{prefix}-{hex}")
}

fn is_safe_device_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn ensure_device_id(settings: &mut Settings) -> String {
    if let Some(id) = settings
        .sync
        .device_id
        .as_deref()
        .filter(|s| is_safe_device_id(s))
    {
        return id.to_string();
    }
    let id = generate_device_id();
    settings.sync.device_id = Some(id.clone());
    id
}

fn local_state_path() -> Result<PathBuf, String> {
    Ok(crate::engine::paths()?.config_dir.join(LOCAL_STATE_FILE))
}

fn read_local_state(device_id: &str) -> DeviceSnapshot {
    let mut snap: DeviceSnapshot = local_state_path()
        .ok()
        .map(|p| crate::data::read(&p))
        .unwrap_or_default();
    snap.version = SNAPSHOT_VERSION;
    snap.device_id = device_id.to_string();
    snap.device_name = friendly_device_name();
    snap.platform = current_platform().to_string();
    snap
}

fn write_local_state(snap: &DeviceSnapshot) -> Result<(), String> {
    let path = local_state_path()?;
    let text = serde_json::to_string_pretty(snap).map_err(|e| e.to_string())?;
    crate::data::write_text(&path, &text).map_err(|e| e.to_string())
}

/// Triggers macOS iCloud download for evicted `.icloud` placeholder files in
/// `devices_dir`, matching `notes/phone.rs`.
fn hydrate_icloud_placeholders(devices_dir: &Path) {
    #[cfg(target_os = "macos")]
    {
        let Ok(entries) = std::fs::read_dir(devices_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') && name.ends_with(".icloud") {
                let _ = std::process::Command::new("/usr/bin/brctl")
                    .arg("download")
                    .arg(entry.path())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = devices_dir;
}

fn dir_stamp(devices_dir: &Path) -> BTreeMap<String, (Option<SystemTime>, u64)> {
    let mut map = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(devices_dir) else {
        return map;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".json") && !name.ends_with(".icloud") {
            continue;
        }
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            map.insert(name, (meta.modified().ok(), meta.len()));
        }
    }
    map
}

/// Reads all valid peer device snapshots in `<folder>/devices/`, excluding
/// `own_device_id` when supplied.
fn read_peers(folder: &Path, own_device_id: Option<&str>) -> Vec<DeviceSnapshot> {
    let devices_dir = folder.join(DEVICES_DIR);
    hydrate_icloud_placeholders(&devices_dir);
    let Ok(entries) = std::fs::read_dir(&devices_dir) else {
        return Vec::new();
    };
    let mut peers = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(snap) = serde_json::from_str::<DeviceSnapshot>(&text) else {
            tracing::warn!("skipping unreadable sync snapshot {}", path.display());
            continue;
        };
        if snap.device_id.is_empty() || own_device_id == Some(snap.device_id.as_str()) {
            continue;
        }
        peers.push(snap);
    }
    peers
}

/// Runs one full sync cycle: updates our device snapshot from local state,
/// merges all peer snapshots, writes back changes, and refreshes `AppState`
/// when remote changes arrived.
fn sync_once(app: &AppHandle, join_mode: Option<JoinMode>) -> Result<(), String> {
    let _guard = SYNC_LOCK.locked();
    let state = app.state::<AppState>();
    let mut settings = state.settings();
    let Some(folder) = settings.sync.folder.clone() else {
        return Ok(());
    };
    let device_id = ensure_device_id(&mut settings);
    if state.settings().sync.device_id.as_deref() != Some(device_id.as_str()) {
        let id = device_id.clone();
        IN_SYNC_APPLY.store(true, Ordering::Release);
        let _ = state.update(app, |s| s.sync.device_id = Some(id));
        IN_SYNC_APPLY.store(false, Ordering::Release);
    }

    let devices_dir = folder.join(DEVICES_DIR);
    std::fs::create_dir_all(&devices_dir).map_err(|e| {
        let msg = format!("Couldn't open sync folder: {e}");
        STATUS.locked().error = Some(msg.clone());
        msg
    })?;

    let scope = settings.sync.clone();
    let styles = crate::style::all_profiles();
    let now = now_ms();
    let peers = read_peers(&folder, Some(&device_id));

    let mut local = match join_mode {
        Some(JoinMode::ReplaceLocal) => DeviceSnapshot {
            version: SNAPSHOT_VERSION,
            device_id: device_id.clone(),
            device_name: friendly_device_name(),
            platform: current_platform().to_string(),
            updated_at: now,
            ..DeviceSnapshot::default()
        },
        Some(JoinMode::Merge) => {
            // Seed local items at timestamp 1 so newer peer edits win on
            // conflicts while unique local items survive and get uploaded.
            let mut fresh = DeviceSnapshot {
                version: SNAPSHOT_VERSION,
                device_id: device_id.clone(),
                device_name: friendly_device_name(),
                platform: current_platform().to_string(),
                updated_at: 1,
                ..DeviceSnapshot::default()
            };
            cfg_sync::record_local(&mut fresh, &settings, &styles, &scope, 1);
            fresh
        }
        None => {
            let mut snap = read_local_state(&device_id);
            cfg_sync::record_local(&mut snap, &settings, &styles, &scope, now);
            snap
        }
    };

    let outcome = cfg_sync::merge_into_local(&mut local, &peers, &mut settings, &styles, &scope);

    // Ensure our own file reflects merged timestamps & any local items.
    local.updated_at = local.updated_at.max(now);
    let own_file = devices_dir.join(format!("{device_id}.json"));
    let serialized = serde_json::to_string_pretty(&local).map_err(|e| e.to_string())?;
    let needs_write = std::fs::read_to_string(&own_file).ok().as_deref() != Some(&serialized);
    if needs_write {
        crate::data::write_text(&own_file, &serialized).map_err(|e| {
            let msg = format!("Couldn't write sync file: {e}");
            STATUS.locked().error = Some(msg.clone());
            msg
        })?;
    }
    let _ = write_local_state(&local);

    if outcome.style_changed {
        crate::style::apply_synced_profiles(&outcome.style_profiles);
    }

    if outcome.settings_changed {
        let synced_vocab = settings.general.vocabulary.clone();
        let synced_learned = settings.general.learned_words.clone();
        let synced_forgotten = settings.general.forgotten_words.clone();
        let synced_misheard = settings.general.misheard.clone();
        let synced_snippets = settings.snippets.clone();
        let synced_replacements = settings.replacements.clone();
        let synced_presets = settings.presets.clone();
        let synced_transforms = settings.transforms.clone();
        let apply_scope = scope.clone();

        IN_SYNC_APPLY.store(true, Ordering::Release);
        let updated = state.update(app, |s| {
            if apply_scope.vocabulary() {
                s.general.vocabulary = synced_vocab;
                s.general.learned_words = synced_learned;
                s.general.forgotten_words = synced_forgotten;
                s.general.misheard = synced_misheard;
            }
            if apply_scope.snippets() {
                s.snippets = synced_snippets;
                s.replacements = synced_replacements;
            }
            if apply_scope.presets() {
                s.presets = synced_presets;
                s.transforms = synced_transforms;
            }
        });
        IN_SYNC_APPLY.store(false, Ordering::Release);
        updated?;
        crate::state::rebuild_in_background(app);
    } else if outcome.style_changed {
        crate::state::settings_changed_elsewhere(app);
    }

    let mut all_snaps = Vec::with_capacity(1 + peers.len());
    all_snaps.push(local);
    all_snaps.extend(peers);
    let summary = cfg_sync::summarize(&all_snaps);
    let stamp = dir_stamp(&devices_dir);
    {
        let mut st = STATUS.locked();
        st.last_synced_ms = Some(now);
        st.summary = summary;
        st.error = None;
        st.dir_stamp = stamp;
    }
    Ok(())
}

/// Runs a non-blocking sync pass after a local settings or writing-style save.
pub fn notify_local_change(app: &AppHandle) {
    if IN_SYNC_APPLY.load(Ordering::Acquire) {
        return;
    }
    let enabled = app
        .try_state::<AppState>()
        .is_some_and(|s| s.settings().sync.enabled());
    if !enabled {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = sync_once(&app, None) {
            tracing::warn!("sync push failed: {e}");
        }
    });
}

/// Background watcher: runs an initial sync shortly after startup and polls the
/// sync folder every 30 s for peer changes.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("splashdown-sync".into())
        .spawn(move || {
            std::thread::sleep(STARTUP_DELAY);
            if app
                .try_state::<AppState>()
                .is_some_and(|s| s.settings().sync.enabled())
                && let Err(e) = sync_once(&app, None)
            {
                tracing::warn!("initial sync failed: {e}");
            }
            loop {
                std::thread::sleep(POLL_INTERVAL);
                let folder = app
                    .try_state::<AppState>()
                    .and_then(|s| s.settings().sync.folder);
                let Some(folder) = folder else {
                    continue;
                };
                let devices_dir = folder.join(DEVICES_DIR);
                hydrate_icloud_placeholders(&devices_dir);
                let now_stamp = dir_stamp(&devices_dir);
                let changed = STATUS.locked().dir_stamp != now_stamp;
                if changed {
                    tracing::info!("sync folder changed: merging peer updates");
                    if let Err(e) = sync_once(&app, None) {
                        tracing::warn!("background sync failed: {e}");
                    }
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!("couldn't watch the sync folder: {e}");
    }
}

fn candidate_places(notes_folder: Option<&Path>) -> Vec<SyncPlace> {
    let notes_service = notes_folder.and_then(crate::notes::folder_service);
    let mut places: Vec<SyncPlace> = crate::notes::cloud_places_for(SYNC_FOLDER_NAME)
        .into_iter()
        .map(|p: CloudPlace| {
            let same = notes_service.is_some_and(|ns| ns == p.service);
            SyncPlace {
                service: p.service,
                account: p.account,
                folder: p.folder,
                label: p.label,
                icon: p.icon,
                same_as_notes: same,
            }
        })
        .collect();
    // Put the cloud service already holding Notes first.
    places.sort_by_key(|p| !p.same_as_notes);
    places
}

fn build_status(settings: &Settings) -> SyncStatus {
    let folder = settings.sync.folder.clone();
    let label = folder.as_deref().map(crate::notes::folder_label);
    let service = folder
        .as_deref()
        .and_then(crate::notes::folder_service)
        .map(str::to_string);
    let service_icon = service.as_deref().and_then(crate::notes::service_icon);
    let rt = STATUS.locked().clone();
    let places = candidate_places(settings.notes.folder.as_deref());
    SyncStatus {
        enabled: settings.sync.enabled(),
        folder: folder.map(|p| p.display().to_string()),
        label,
        service,
        service_icon,
        device_id: settings.sync.device_id.clone(),
        device_name: friendly_device_name(),
        vocabulary: settings.sync.vocabulary(),
        snippets: settings.sync.snippets(),
        presets: settings.sync.presets(),
        style: settings.sync.style(),
        last_synced_ms: rt.last_synced_ms,
        devices: rt.summary.devices.clone(),
        summary: rt.summary,
        error: rt.error,
        places,
    }
}

// ---------------------------------------------------------------- commands

#[tauri::command]
pub async fn sync_status(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<SyncStatus, String> {
    require_window(&window, &["settings"])?;
    let settings = state.settings();
    tauri::async_runtime::spawn_blocking(move || build_status(&settings))
        .await
        .map_err(|e| e.to_string())
}

/// Checks whether a candidate folder already holds peer sync snapshots so
/// Settings can offer Merge vs. Use synced only before enabling.
#[tauri::command]
pub async fn sync_inspect(
    folder: String,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<FolderSummary, String> {
    require_window(&window, &["settings"])?;
    let own = state.settings().sync.device_id;
    let path = PathBuf::from(folder.trim());
    tauri::async_runtime::spawn_blocking(move || {
        let peers = read_peers(&path, own.as_deref());
        cfg_sync::summarize(&peers)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn sync_enable(
    folder: String,
    mode: Option<String>,
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<SyncActionResult, String> {
    require_window(&window, &["settings"])?;
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        return Err("Choose a folder first.".into());
    }
    let path = PathBuf::from(trimmed);
    let join = match mode.as_deref() {
        Some("replace") => JoinMode::ReplaceLocal,
        _ => JoinMode::Merge,
    };
    state.update(&app, |s| {
        s.sync.folder = Some(path.clone());
        ensure_device_id(s);
    })?;
    let app_clone = app.clone();
    let sync_res = tauri::async_runtime::spawn_blocking(move || sync_once(&app_clone, Some(join)))
        .await
        .map_err(|e| e.to_string())?;
    if let Err(e) = sync_res {
        // Roll back enabling if the folder couldn't be created/written.
        let _ = state.update(&app, |s| s.sync.folder = None);
        return Err(e);
    }
    let settings = state.settings();
    let status = tauri::async_runtime::spawn_blocking(move || build_status(&settings))
        .await
        .map_err(|e| e.to_string())?;
    Ok(SyncActionResult {
        status,
        state: state.snapshot(),
    })
}

#[tauri::command]
pub async fn sync_disable(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<SyncActionResult, String> {
    require_window(&window, &["settings"])?;
    state.update(&app, |s| {
        s.sync.folder = None;
    })?;
    {
        let mut st = STATUS.locked();
        st.error = None;
        st.dir_stamp.clear();
    }
    let settings = state.settings();
    let status = tauri::async_runtime::spawn_blocking(move || build_status(&settings))
        .await
        .map_err(|e| e.to_string())?;
    Ok(SyncActionResult {
        status,
        state: state.snapshot(),
    })
}

#[tauri::command]
pub async fn sync_run_now(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<SyncActionResult, String> {
    require_window(&window, &["settings"])?;
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || sync_once(&app_clone, None))
        .await
        .map_err(|e| e.to_string())??;
    let settings = state.settings();
    let status = tauri::async_runtime::spawn_blocking(move || build_status(&settings))
        .await
        .map_err(|e| e.to_string())?;
    Ok(SyncActionResult {
        status,
        state: state.snapshot(),
    })
}

#[tauri::command]
pub async fn sync_pick_folder(
    window: tauri::WebviewWindow,
    app: AppHandle,
) -> Result<Option<String>, String> {
    require_window(&window, &["settings"])?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog()
        .file()
        .set_title("Choose a folder for Splashdown Sync")
        .pick_folder(move |picked| {
            let path = picked
                .and_then(|p| p.into_path().ok())
                .map(|p| {
                    // If the user picked an empty root or cloud drive, create
                    // Splashdown Sync inside it unless they picked a folder
                    // that already contains `devices/` or is named Splashdown Sync.
                    if p.join(DEVICES_DIR).is_dir()
                        || p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.eq_ignore_ascii_case(SYNC_FOLDER_NAME))
                    {
                        p
                    } else {
                        p.join(SYNC_FOLDER_NAME)
                    }
                })
                .map(|p| p.display().to_string());
            let _ = tx.send(path);
        });
    rx.await.map_err(|_| "Folder picker closed.".into())
}

#[tauri::command]
pub fn sync_open_folder(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    require_window(&window, &["settings"])?;
    let Some(folder) = state.settings().sync.folder else {
        return Err("Sync is not turned on.".into());
    };
    splashdown_platform::reveal_in_file_manager(&folder).map_err(|e| e.to_string())
}
