"use strict";

// Settings window core, loaded last: the backend state, tab switching, render()
// (which calls each tab's render function), collect()/save(), and startup.

/** The snapshot from get_state; every tab renders from it. */
let state = null;

// ---------------------------------------------------------------- tabs

/** Grouped sections that share one sidebar entry with a top switcher, keeping
 *  every direct hash (#meetings, #spending, #insights, #permissions, #about)
 *  working transparently. */
const SUBTAB_GROUPS = [
  { nav: "notes", tabs: [["notes", "Notes"], ["meetings", "Meetings"]] },
  { nav: "providers", tabs: [["providers", "AI Models"], ["spending", "Spending"]] },
  { nav: "history", tabs: [["history", "History"], ["insights", "Insights"]] },
  { nav: "privacy", tabs: [["privacy", "Privacy"], ["sync", "Sync"], ["permissions", "Permissions"], ["about", "About"]] },
];

function groupForTab(tab) {
  return SUBTAB_GROUPS.find((g) => g.tabs.some(([id]) => id === tab)) ?? null;
}

function renderSubtabs(tab) {
  const bar = $("subtabs");
  if (!bar) return;
  const group = groupForTab(tab);
  bar.hidden = !group;
  if (!group) {
    bar.replaceChildren();
    return;
  }
  const needsPerm = state && !permissionsDone();
  bar.replaceChildren(
    ...group.tabs.map(([id, label]) => {
      const b = document.createElement("button");
      b.type = "button";
      b.role = "tab";
      const on = id === tab;
      b.className = on ? "on" : "";
      b.setAttribute("aria-selected", String(on));
      b.textContent = label;
      if (id === "permissions" && needsPerm) {
        const dot = document.createElement("span");
        dot.className = "dot-warn subtab-dot";
        dot.setAttribute("aria-hidden", "true");
        b.append(dot);
      }
      b.onclick = () => {
        try {
          history.replaceState(null, "", `#${id}`);
        } catch {
          /* ignore */
        }
        showTab(id);
      };
      return b;
    }),
  );
}

function showTab(tab = (location.hash || "#general").slice(1)) {
  if (!document.getElementById(`tab-${tab}`)) tab = "general";
  if (tab === "history") loadHistory();
  if (tab === "insights") loadInsights();
  if (tab === "presets") loadRecentApps();
  if (tab === "general") loadMicrophones();
  // Asks each agent's own program, so only when the tab is shown.
  if (tab === "privacy") renderCodingAgents();
  if (tab === "sync") loadSync();
  if (tab === "about") {
    invoke("cli_path").then((path) => {
      $("about-cli-row").hidden = !path;
      $("about-cli").textContent = path ?? "";
    }).catch(() => {});
  }
  document.querySelectorAll(".tab").forEach((s) => (s.hidden = s.id !== `tab-${tab}`));
  const navTab = groupForTab(tab)?.nav ?? tab;
  document.querySelectorAll(".side a[data-tab]").forEach((a) => {
    const on = a.dataset.tab === navTab;
    a.classList.toggle("on", on);
    if (on) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  });
  renderSubtabs(tab);
  document.querySelector(`#tab-${tab} h1`)?.setAttribute("tabindex", "-1");
}
document.querySelectorAll(".side a[data-tab]").forEach((a) => {
  a.addEventListener("click", (e) => {
    e.preventDefault();
    try {
      history.replaceState(null, "", `#${a.dataset.tab}`);
    } catch {
      /* not every page origin allows it; the tab still switches */
    }
    showTab(a.dataset.tab);
  });
});

// ---------------------------------------------------------------- render

/** Sets a control's value unless the user is editing it right now. */
function setValue(el, value) {
  if (document.activeElement !== el) el.value = value ?? "";
}

function render() {
  renderGeneral();
  renderProviders();
  renderPermissions();
  renderPresets();
  renderPrivacy();
  renderSyncCheckboxes();
  renderActions();
  renderSnippets();
  renderReplacements();
  renderTransforms();
  renderSpending();
  showDictationKey(state);

  // About
  $("about-version").textContent = state.version;
  $("side-version").textContent = `Version ${state.version}`;
  $("about-platform").textContent = state.platform;
  fitPlatform(state.platform);
  $("about-config").textContent = state.config_path;
  renderUpdate();
  renderManaged();
}

/** What the organization set (state.managed, see managed.rs): each is
 *  shown as theirs under its name, and can't be changed here. Last in
 *  render(), so nothing after it turns a control back on. */
function renderManaged() {
  const m = state.managed ?? {};
  const theirs = [
    [m.local_only, ["pv-local"]],
    [m.no_history, ["hist-keep", "hist-audio"]],
    [m.no_ask_web, ["ai-ask-web"]],
    [!!m.updates, ["gen-updates"]],
    [!!m.shared_vocabulary, ["shared-words-choose", "shared-words-stop", "shared-words-start", "shared-words-join"]],
  ];
  for (const [on, ids] of theirs) {
    for (const id of ids) {
      const el = $(id);
      if (on) el.disabled = true;
      const label = el.closest(".row")?.querySelector(".lbl");
      let note = label?.querySelector(".managed-note");
      if (on && label && !note) {
        note = document.createElement("small");
        note.className = "managed-note";
        note.textContent = "Set by your organization.";
        label.append(note);
      } else if (!on) {
        note?.remove();
      }
    }
  }
}

/** Settings → About → Updates, from state.update (see updates.rs). */
function renderUpdate() {
  const u = state.update ?? {};
  const busy = u.checking || u.installing;
  let title;
  let detail = "";
  if (u.installing) {
    title = `Installing version ${u.available}…`;
    detail = u.progress != null && u.progress < 100 ? `Downloading: ${u.progress}%` : "Splashdown restarts when it's done";
  } else if (u.available) {
    title = `Version ${u.available} is available`;
    detail = state.settings.general.install_updates === true && state.settings.general.check_for_updates !== false
      ? `You have ${state.version}. It installs by itself once it has been out two days and Splashdown is idle, or now if you click.`
      : `You have ${state.version}. Nothing is installed until you click, then Splashdown restarts.`;
  } else if (u.checking) {
    title = "Checking for updates…";
  } else if (u.updated) {
    title = `Updated to version ${u.updated}`;
    detail = "It installed by itself while Splashdown was idle, as you chose in General.";
  } else if (u.last_checked) {
    title = "Splashdown is up to date";
    detail = `Last checked ${new Date(u.last_checked).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}`;
  } else {
    title = "Updates";
    detail = state.settings.general.check_for_updates === false ? "Automatic checks are off (General)" : "Not checked yet";
  }
  $("upd-title").textContent = title;
  const small = $("upd-detail");
  small.textContent = u.error || detail;
  small.classList.toggle("warn-text", !!u.error);
  $("upd-check").disabled = busy;
  $("upd-check").textContent = u.checking ? "Checking…" : "Check now";
  $("upd-install").hidden = !u.available;
  $("upd-changed").hidden = !u.updated || !!u.available || busy;
  $("upd-install").disabled = busy;
  $("upd-notes-row").hidden = !(u.available && u.notes);
  $("upd-notes").textContent = u.notes ?? "";
}

// ---------------------------------------------------------------- save

/** The vocabulary box's terms: one per line, or comma-separated on a line,
 *  except that a line that's already a term (with a comma in it) stays one. */
function vocabularyFrom(text, known) {
  return text
    .split("\n")
    .flatMap((line) => (known.includes(line.trim()) ? [line] : line.split(",")))
    .map((v) => v.trim())
    .filter(Boolean);
}

/** The settings as shown in the form (every tab), ready for save_settings. */
function collect() {
  const s = structuredClone(state.settings);
  s.hotkeys.dictation = $("hk-dictation").dataset.value;
  s.hotkeys.instruction = $("hk-instruction").dataset.value;
  // A letter; H (the default) is saved as unset.
  const letter = $("hk-hands-free").value.trim().toLowerCase();
  s.hotkeys.hands_free = /^[a-z]$/.test(letter) && letter !== "h" ? letter : null;
  s.hotkeys.double_tap = $("hk-double-tap").checked ? true : null;
  // A letter; the default (N, or M when hands-free is N) is saved as unset.
  const note = $("hk-note").value.trim().toLowerCase();
  const noteDefault = letter === "n" ? "m" : "n";
  s.hotkeys.note = /^[a-z]$/.test(note) && note !== noteDefault ? note : null;
  // A letter; the default (A, or the next free one) is saved as unset. A
  // default that was only shown stays unset when another letter takes its
  // place, so it moves rather than clashing.
  const ask = $("hk-ask").value.trim().toLowerCase();
  const shownDefault = !state.settings.hotkeys.ask && ask === askDefault(state.settings.hotkeys);
  s.hotkeys.ask = /^[a-z]$/.test(ask) && ask !== askDefault(s.hotkeys) && !shownDefault ? ask : null;
  // The compose letter is off when empty.
  const compose = $("hk-compose").value.trim().toLowerCase();
  s.hotkeys.compose = /^[a-z]$/.test(compose) ? compose : null;
  // A letter; the default (T, or the next free one) is saved as unset, and
  // moves like Ask's when another letter takes its place.
  const translate = $("hk-translate").value.trim().toLowerCase();
  const translateShown =
    !state.settings.hotkeys.translate && translate === translateDefault(state.settings.hotkeys);
  s.hotkeys.translate =
    /^[a-z]$/.test(translate) && translate !== translateDefault(s.hotkeys) && !translateShown
      ? translate
      : null;
  // A letter; the default (D, or the next free one) is saved as unset, and
  // moves like Ask's when another letter takes its place.
  const draft = $("hk-draft").value.trim().toLowerCase();
  const draftShown = !state.settings.hotkeys.draft && draft === draftDefault(state.settings.hotkeys);
  s.hotkeys.draft = /^[a-z]$/.test(draft) && draft !== draftDefault(s.hotkeys) && !draftShown ? draft : null;
  s.notes = { ...(s.notes ?? {}) };
  s.notes.capture_to = $("nt-capture-to").value;
  s.notes.daily_folder = $("nt-daily-folder").value.trim() || null;
  s.notes.daily_format = $("nt-daily-format").value.trim() || null;
  s.notes.keep_audio = $("nt-keep-audio").checked;
  s.notes.watched = watchedFolders();
  s.notes.meeting_summary = $("mt-summary").value || null;
  s.notes.keep_meeting_audio = $("mt-keep-audio").checked;
  // On is the default, saved as unset.
  s.notes.stop_when_quiet = $("mt-stop-quiet").checked ? null : false;
  s.notes.offer_on_calls = $("mt-offer").checked ? null : false;
  s.notes.meeting_calendar = $("mt-calendar").checked;
  s.notes.offer_on_calendar = $("mt-calendar-offer").checked;
  s.notes.meeting_speakers = $("mt-speakers").checked;
  s.notes.remember_speakers = $("mt-remember").checked;
  s.notes.ask_by_meaning = $("nt-meaning").checked;
  s.notes.from_phone = $("nt-phone").checked;
  // The default (on for Windows, off for macOS) is saved as unset.
  const pillDefault = state.platform === "windows";
  s.notes.meeting_pill = $("mt-pill").checked === pillDefault ? null : $("mt-pill").checked;
  s.general.speak_questions = $("pv-agents-speak").checked ? null : false;
  s.notes.agents_read = $("pv-agents-read").checked;
  s.notes.ask_uses_notes = $("pv-ask-notes").checked ? null : false;
  s.notes.agents_write = $("pv-agents-read").checked && $("pv-agents-write").checked;
  s.notes.agents_meetings = $("pv-agents-read").checked && $("pv-agents-meetings").checked;
  // Apart from the notes switches, and only while a history is kept:
  // turning history off turns this off with it.
  s.notes.agents_history = $("hist-keep").checked && $("pv-agents-history").checked;
  s.notes.shortcuts_read = $("pv-shortcuts-read").checked ? null : false;
  s.general.user_name = $("gen-name").value.trim() || null;
  s.general.language = $("gen-language").value || null;
  s.general.vocabulary = vocabularyFrom($("gen-vocab").value, state.settings.general.vocabulary);
  s.general.live_preview = $("gen-live").checked ? null : false;
  s.general.stream_typing = $("gen-stream").checked ? null : false;
  s.general.keep_history = $("hist-keep").checked ? true : null;
  s.general.keep_audio = $("hist-audio").checked ? true : null;
  s.general.overlay_near_cursor = $("gen-near-cursor").checked ? null : false;
  s.general.whisper_mode = $("gen-whisper").checked ? true : null;
  s.general.languages = mixedLanguages();
  s.general.translate_targets = translateTargets();
  s.general.reply_in_their_language = $("gen-their").checked;
  s.general.mini_bar = $("gen-mini-bar").checked ? true : null;
  s.general.noise_reduction = $("gen-noise").checked ? true : null;
  s.general.warm_mic = $("gen-warm-mic").checked ? true : null;
  s.general.history_days = Number($("hist-days").value) || null;
  // Turn down (the default) is saved as unset.
  s.general.other_sounds = $("gen-other-audio").value === "lower" ? null : $("gen-other-audio").value;
  s.general.insights = $("ins-keep").checked ? null : false;
  s.general.learn_vocabulary = $("gen-learn").checked ? null : false;
  s.general.learn_style = $("gen-learn-style").checked ? null : false;
  s.general.check_for_updates = $("gen-updates").value === "off" ? false : null;
  s.general.install_updates = $("gen-updates").value === "install" ? true : null;
  s.general.sounds = $("gen-sounds").checked ? null : false;
  s.general.sound_volume = Number($("gen-volume").value) / 100;
  s.general.read_voice = ttsVoice();
  const readSpeed = Number($("gen-read-speed").value) / 100;
  s.general.read_speed = readSpeed === 1 ? null : readSpeed;
  s.general.microphone = $("gen-mic").value || null;
  s.general.microphone_backup = (s.general.microphone && $("gen-mic-backup").value) || null;
  s.general.budget = collectBudget();
  s.general.local_only = $("pv-local").checked;
  s.sync = {
    ...(s.sync ?? {}),
    vocabulary: $("sync-vocab").checked ? null : false,
    snippets: $("sync-snippets").checked ? null : false,
    presets: $("sync-presets").checked ? null : false,
    style: $("sync-style").checked ? null : false,
  };
  s.general.share_app_name = $("pv-appname").checked ? null : false;
  s.general.share_recent = $("pv-recent").checked ? null : false;
  s.general.compose_reads_window = $("pv-window").checked ? null : false;
  s.general.screen_words = $("pv-screen-words").checked ? null : false;
  s.general.compose_panel = $("gen-compose-panel").checked ? true : null;
  s.general.compose_style = $("gen-compose-style").checked ? null : false;
  s.actions = collectActions(s.actions);

  const sttProvider = $("stt-provider").value;
  if (sttProvider !== s.speech.provider) {
    s.speech.model = null; // a new provider starts from its default
  } else if (sttProvider !== "whisper-local") {
    s.speech.model = $("stt-model").value.trim() || null;
  }
  s.speech.provider = sttProvider;
  s.speech.base_url = $("stt-url").value.trim() || null;

  const aiProvider = $("ai-provider").value;
  if (aiProvider !== s.ai.provider) {
    s.ai.model = null;
  } else {
    s.ai.model = $("ai-model").value.trim() || null;
  }
  s.ai.provider = aiProvider;
  s.ai.base_url = $("ai-url").value.trim() || null;
  s.ai.cloud_for_instructions = $("ai-route").checked;
  s.ai.ask_web_search = $("ai-ask-web").checked;
  return s;
}

/** Serializes `save_settings` calls so rapid or coupled edits never overwrite
 *  newer state with an out-of-order response. */
let saveQueue = Promise.resolve();

function save(settings) {
  const run = async () => {
    const payload = settings ?? collect();
    // Matching keys are already flagged next to them (renderHotkeyTip);
    // saving would only be refused.
    if (payload.hotkeys.dictation === payload.hotkeys.instruction) return;
    try {
      const r = await invoke("save_settings", { settings: payload });
      state = r.state;
      render();
      if (r.engine_error) toast(`Saved — but dictation isn't ready: ${r.engine_error}`, true);
      else toast("Saved");
    } catch (e) {
      toast(String(e), true);
      render();
    }
  };
  saveQueue = saveQueue.then(run, run);
  return saveQueue;
}

/** Re-reads everything (used after errors). Shows what went wrong if it
 *  can't, keeping the last snapshot. */
async function refresh() {
  try {
    state = await invoke("get_state");
  } catch (e) {
    toast(String(e), true);
    return;
  }
  render();
}

// ---------------------------------------------------------------- wiring

// Any control marked data-setting saves the whole form when it changes.
document.querySelectorAll("[data-setting]").forEach((el) => {
  el.addEventListener("change", async () => {
    await save();
    settingChanged(el);
  });
});
$("run-setup").addEventListener("click", () => call("open_onboarding"));
// The log never contains dictated text, so it's safe to attach to a bug report.
$("show-log").addEventListener("click", () => call("show_log_file"));

// The settings file changed outside the app (`splashdown-cli words import`).
listen("settings-reloaded", () => refresh());

// Updates: the Rust side sends the new status whenever it changes.
listen("update-status", (event) => {
  if (!state) return;
  state.update = event.payload;
  renderUpdate();
});
$("upd-check").addEventListener("click", async () => {
  try {
    const version = await invoke("check_for_updates");
    if (!version) toast("Splashdown is up to date");
  } catch {
    /* the reason is shown in the Updates row */
  }
  await refresh();
});
// On this click: downloads, installs and relaunches. (With "Install them
// by themselves" chosen in General, the app also does it when it's idle.)
$("upd-install").addEventListener("click", () => call("install_update"));
$("upd-changed").addEventListener("click", () => call("show_release_notes", { version: state.update?.updated ?? state.version }));
$("gen-updates").addEventListener("change", describeUpdates);
$("send-feedback").addEventListener("click", () => call("send_feedback"));

// About → Settings: export writes config.toml (no keys) to Downloads; import
// reads a file chosen here and hands its text to the app.
$("cfg-export").addEventListener("click", async () => {
  try {
    const path = await invoke("export_settings");
    toast(`Saved to ${path.split(/[\\/]/).pop()} in Downloads`);
  } catch (e) {
    toast(String(e), true);
  }
});
/** "a, b and c". */
function listJoin(items) {
  return items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} and ${items.at(-1)}`;
}

// Words & language → Import: another dictation app's export, merged into
// the settings shown here after a confirmation.
$("words-import").addEventListener("click", () => $("words-import-file").click());
$("words-import-file").addEventListener("change", async () => {
  const input = $("words-import-file");
  const file = input.files[0];
  input.value = ""; // so choosing the same file again still fires
  if (!file) return;
  try {
    const r = await invoke("import_words", { text: await file.text(), settings: collect() });
    const parts = [
      r.vocabulary && plural(r.vocabulary, "word"),
      r.replacements && plural(r.replacements, "correction"),
      r.snippets && plural(r.snippets, "snippet"),
    ].filter(Boolean);
    const notes = [
      r.duplicates && `${r.duplicates} already here`,
      r.conflicts && `${plural(r.conflicts, "entry", "entries")} kept as you have ${r.conflicts === 1 ? "it" : "them"}`,
      r.skipped && `${plural(r.skipped, "line")} couldn't be used`,
    ].filter(Boolean);
    if (!parts.length) {
      toast(`Nothing new in “${file.name}”${notes.length ? ` (${notes.join(", ")})` : ""}`);
      return;
    }
    const sure = await askConfirm(`Add ${listJoin(parts)} from “${file.name}”?`, {
      action: "Add",
      detail: `Read as a ${r.kind}.${notes.length ? ` ${notes.join("; ")}.` : ""} Nothing you already have changes.`,
    });
    if (sure) await save(r.settings);
  } catch (e) {
    toast(String(e), true);
  }
});

$("cfg-import").addEventListener("click", () => $("cfg-import-file").click());
$("cfg-import-file").addEventListener("change", async () => {
  const input = $("cfg-import-file");
  const file = input.files[0];
  input.value = ""; // so choosing the same file again still fires
  if (!file) return;
  try {
    const text = await file.text();
    const found = await invoke("check_settings_file", { text });
    const presets = found.presets == null ? "the built-in presets" : plural(found.presets, "preset");
    // What the file would run or send text to, spelled out: a settings
    // file can come from anyone.
    const outside = found.outside?.length
      ? `\n\nThis file also sets up the following. Each will ask before its first run; import only if you expect them:\n${found.outside.map((line) => `• ${line}`).join("\n")}`
      : "";
    const sure = await askConfirm(`Replace your settings with “${file.name}”?`, {
      action: "Import",
      detail: `Every setting here is replaced: ${presets}, ${plural(found.snippets, "snippet")}, ${plural(found.vocabulary, "vocabulary word")}. Your API keys and history stay as they are.${outside}`,
    });
    if (!sure) return;
    const r = await invoke("import_settings", { text });
    state = r.state;
    render();
    if (r.engine_error) toast(`Imported — but dictation isn't ready: ${r.engine_error}`, true);
    else toast("Settings imported");
  } catch (e) {
    toast(String(e), true);
  }
});
// The menu bar opens a tab here ("Update to…" → About).
listen("show-tab", (event) => showTab(event.payload));
// A microphone plugged in while the window was in the background.
window.addEventListener("focus", () => {
  if (state && !$("tab-general").hidden) loadMicrophones();
});

(async () => {
  showTab();
  await refresh();
  // Nothing to show without a first snapshot; the toast says why.
  if (!state) return;
  loadMicrophones();
  // Until setup is finished, start on the Permissions tab.
  if (!location.hash && !permissionsDone()) showTab("permissions");
  startPermissionPolling();
})();
