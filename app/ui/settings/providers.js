"use strict";

// AI Models tab: API keys, speech-to-text (cloud, local model downloads,
// Apple on-device), cleanup & formatting, the "Try it" box, and reading
// aloud (the voices, their download, speed).

/** Suggestions shown in the model fields. Any model id can be typed. */
const SUGGESTIONS = {
  stt: {
    openai: ["gpt-4o-mini-transcribe", "gpt-4o-transcribe", "whisper-1"],
    openrouter: ["microsoft/mai-transcribe-2.5", "mistralai/voxtral-mini-transcribe-3-0", "openai/gpt-transcribe", "google/gemini-3.1-flash-lite"],
    groq: ["whisper-large-v3-turbo", "whisper-large-v3"],
    gemini: ["gemini-3.1-flash-lite", "gemini-3.5-flash-lite"],
    custom: ["whisper-1", "Systran/faster-whisper-large-v3"],
  },
  ai: {
    openai: ["gpt-4.1-mini", "gpt-4.1-nano"],
    openrouter: [
      "google/gemini-2.5-flash-lite",
      "mistralai/mistral-small-3.2-24b-instruct",
      "openai/gpt-4.1-mini",
    ],
    anthropic: ["claude-haiku-5-5", "claude-sonnet-5-5"],
    groq: ["openai/gpt-oss-120b", "openai/gpt-oss-20b"],
    gemini: ["gemini-3.1-flash-lite", "gemini-3.5-flash-lite"],
    custom: ["qwen2.5:3b", "llama3.2:3b"],
  },
};

/** Each key: its name as shown, what it's for, and what to know before
 *  getting one. */
const KEY_INFO = {
  openrouter: { label: "OpenRouter", help: "One key, many models: speech to text and cleanup", note: "Needs a few dollars of credit at OpenRouter, which lasts months." },
  openai: { label: "OpenAI", help: "Speech to text and cleanup", note: "Needs prepaid credit on your OpenAI account; a few dollars lasts months." },
  anthropic: { label: "Anthropic", help: "Claude, for cleanup (Anthropic has no speech to text)", note: "Needs prepaid credit on your Anthropic account." },
  groq: { label: "Groq", help: "The fastest and cheapest speech to text (Whisper), and cleanup", note: "Has a free tier to start with." },
  gemini: { label: "Google Gemini", help: "Speech to text and cleanup", note: "On the free tier, Google uses what you send to improve its products; on a paid account it doesn't." },
  custom: { label: "Server key", help: "Only if your server needs one" },
  "custom-speech": { label: "Server key", help: "Only if your server needs one" },
};

/** The key each provider needs, by its value in the menus. */
const PROVIDER_KEY = { openai: "openai", openrouter: "openrouter", anthropic: "anthropic", groq: "groq", gemini: "gemini" };

/** What "Using now" calls each key's service. */
const SERVICE_NAME = { openai: "OpenAI", openrouter: "OpenRouter", anthropic: "Anthropic", groq: "Groq", gemini: "Google Gemini" };

function keyStatus(name) {
  return state.keys.find((k) => k.name === name);
}

function hasKey(name) {
  return !!keyStatus(name)?.source;
}

function renderProviders() {
  const s = state.settings;
  renderReading();
  const err = $("engine-error");
  err.hidden = !state.engine_error;
  err.textContent = state.engine_error ? `Dictation isn't ready: ${state.engine_error}` : "";
  renderKeys();
  markNeedsKey($("stt-provider"));
  markNeedsKey($("ai-provider"));

  renderAppleOptions();
  setValue($("stt-provider"), s.speech.provider);
  const stt = s.speech.provider;
  const local = stt === "whisper-local";
  $("stt-model-row").hidden = local || stt === "auto" || stt === "apple";
  setValue($("stt-model"), local ? "" : s.speech.model);
  $("stt-model").placeholder = defaultModel("stt", stt);
  fillList("stt-models", SUGGESTIONS.stt[stt]);
  $("stt-url-row").hidden = stt !== "custom";
  setValue($("stt-url"), s.speech.base_url);
  inlineKey($("stt-key"), PROVIDER_KEY[stt]);
  customKey($("stt-custom-key"), stt === "custom" ? "custom-speech" : null, "stt-url");
  $("stt-gemini-note").hidden = stt !== "gemini";
  renderLocalSpeech(local);
  renderAppleSpeech();
  $("resolved-speech").textContent = resolved(state.resolved_speech);

  const ai = s.ai.provider;
  setValue($("ai-provider"), ai);
  $("ai-url-row").hidden = ai !== "custom";
  setValue($("ai-url"), s.ai.base_url);
  inlineKey($("ai-key"), PROVIDER_KEY[ai]);
  customKey($("ai-custom-key"), ai === "custom" ? "custom" : null, "ai-url");
  $("ai-model-row").hidden = ["auto", "off", "apple", "local"].includes(ai);
  $("ai-gemini-note").hidden = ai !== "gemini" || stt === "gemini";
  renderLocalModels();
  const aiNote = $("apple-ai-note");
  aiNote.hidden = ai !== "apple";
  aiNote.querySelector("small").textContent = state.apple?.language_model
    ? "Free and private. Good at cleanup; less reliable than the cloud models at following longer instructions."
    : `Not available: ${state.apple?.language_model_detail ?? "needs a Mac with Apple Intelligence"}.`;
  aiNote.classList.toggle("warn-text", !state.apple?.language_model);
  // Only offered while cleanup runs locally and a cloud key exists.
  const routing = !!s.ai.cloud_for_instructions;
  $("ai-route-row").hidden = !state.can_route_instructions && !routing;
  $("ai-route").checked = routing;
  const cloud = state.resolved_instructions?.split(" · ")[0];
  $("ai-route-note").textContent = routing && !state.resolved_instructions
    ? "Not in use: needs cleanup on this computer, a cloud key, and local-only mode off"
    : `Plain dictation stays on this computer. Spoken instructions (“format as an email”) and edits of selected text go to ${cloud ?? "your cloud provider"}, which follows them more reliably.`;
  renderAskWeb();
  setValue($("ai-model"), s.ai.model);
  $("ai-model").placeholder = defaultModel("ai", ai);
  fillList("ai-models", SUGGESTIONS.ai[ai]);
  $("resolved-ai").textContent = resolved(state.resolved_ai);
  showModelCheck("stt");
  showModelCheck("ai");
}

/** Marks the providers in a menu whose key isn't saved: "OpenAI · needs a
 *  key". */
function markNeedsKey(select) {
  for (const option of select.options) {
    const key = PROVIDER_KEY[option.value];
    if (!key) continue;
    option.dataset.name ??= option.textContent;
    option.textContent = hasKey(key) ? option.dataset.name : `${option.dataset.name} · needs a key`;
  }
}

/** "Let Ask look things up on the web", and a quiet line under it when
 *  Ask can't search: local-only mode, or the model that answers Ask
 *  (state.resolved_ask) isn't OpenRouter's. */
function renderAskWeb() {
  $("ai-ask-web").checked = !!state.settings.ai.ask_web_search;
  const note = $("ai-ask-web-note");
  const name = state.resolved_ask?.split(" · ")[0];
  let text = "";
  if (state.settings.general.local_only) {
    text = "Local-only mode is on, so Ask doesn't search the web.";
  } else if (name && !state.ask_can_search) {
    text = `Ask is answered by ${name} right now, which can't search the web. Searching works when the AI is an OpenRouter model.`;
  }
  note.textContent = text;
  note.hidden = !text;
}

/** A provider the backend resolved (Rust `Result` as JSON) as display text. */
function resolved(r) {
  return "Ok" in r ? r.Ok : `not available (${r.Err})`;
}

function defaultModel(kind, provider) {
  const d = state.defaults;
  const map = kind === "stt"
    ? { openai: d.openai_stt, openrouter: d.openrouter_stt, groq: d.groq_stt, gemini: d.gemini_stt, custom: "e.g. whisper-1" }
    : { openai: d.openai_ai, openrouter: d.openrouter_ai, anthropic: d.anthropic_ai, groq: d.groq_ai, gemini: d.gemini_ai, custom: "e.g. qwen2.5:3b" };
  const m = map[provider];
  return m ? (provider === "custom" ? m : `${m} (default)`) : "";
}

function fillList(id, items = []) {
  $(id).replaceChildren(...items.map((v) => new Option(v)));
}

// ---------------------------------------------------------------- API keys

/** The keys saved for cloud services, each with what it's used for now. */
function renderKeys() {
  $("keys-where").textContent = state.platform === "macos" ? "stored in your Keychain" : "stored in Windows Credential Manager";
  const host = $("keys");
  host.replaceChildren(
    ...state.keys
      .filter((k) => k.source && SERVICE_NAME[k.name])
      .map((k) => {
        const row = document.createElement("div");
        row.className = "row key-row";
        const lbl = document.createElement("span");
        lbl.className = "lbl";
        lbl.textContent = KEY_INFO[k.name].label;
        const small = document.createElement("small");
        small.textContent = usedFor(k.name);
        lbl.append(small);
        const st = document.createElement("span");
        st.className = "state";
        if (k.source === "keychain") {
          st.append(badge(`Saved · …${k.hint}`, "ok"));
          const remove = button("Remove", () => removeKey(k.name), "btn danger");
          remove.setAttribute("aria-label", `Remove the ${KEY_INFO[k.name].label} key`);
          st.append(remove);
        } else {
          const b = badge(`From .env · …${k.hint}`, "muted");
          b.title = "Set by an environment variable or .env.local, which overrides a saved key";
          st.append(b);
        }
        row.append(lbl, st);
        return row;
      }),
  );
}

/** What a key's service does now: "Used for speech to text and cleanup". */
function usedFor(name) {
  const service = SERVICE_NAME[name];
  const uses = [];
  const by = (r) => (r && "Ok" in r ? r.Ok : r)?.split?.(" · ")[0];
  if (by(state.resolved_speech) === service) uses.push("speech to text");
  if (by(state.resolved_ai) === service) uses.push("cleanup");
  else if (state.resolved_instructions?.split(" · ")[0] === service) uses.push("spoken instructions");
  if (!uses.length) return `Not in use: choose ${service} below to use it`;
  return `Used for ${uses.join(" and ")}`;
}

// "Add a key": one field for any service's key, told apart by how it starts.
$("key-new").addEventListener("input", () => {
  $("key-new-save").hidden = !$("key-new").value.trim();
});
$("key-new").addEventListener("keydown", (e) => e.key === "Enter" && addKey());
$("key-new-save").addEventListener("click", addKey);
$("key-which").addEventListener("change", () => $("key-new").value.trim() && addKey());

async function addKey() {
  const input = $("key-new");
  const which = $("key-which");
  if (!input.value.trim()) return input.focus();
  try {
    await saveKey(which.value || null, input, $("key-new-save"));
    which.hidden = true;
    which.value = "";
    $("key-new-save").hidden = true;
  } catch (e) {
    if (String(e) === "which-service") {
      which.hidden = false;
      which.focus();
      toast("Choose which service the key is from");
    }
  }
}

/** Under a provider menu: the key it needs, when none is saved, with where
 *  to get one. */
function inlineKey(host, name) {
  if (!name || hasKey(name)) return host.replaceChildren();
  if (typingTextIn(host)) return;
  const info = KEY_INFO[name];
  host.replaceChildren(keyEntryRow(name, `${info.label} API key`, `${info.help}. ${info.note}`, true));
}

/** A custom server's optional key, beside its address. */
function customKey(host, name, urlId) {
  if (!name) return host.replaceChildren();
  if (typingTextIn(host)) return;
  const key = keyStatus(name);
  if (key?.source) {
    const row = document.createElement("div");
    row.className = "row key-row";
    row.innerHTML = `<span class="lbl">Server key</span><span class="state"></span>`;
    const st = row.querySelector(".state");
    if (key.source === "keychain") {
      st.append(badge(`Saved · …${key.hint}`, "ok"), button("Remove", () => removeKey(name), "btn danger"));
    } else {
      st.append(badge(`From .env · …${key.hint}`, "muted"));
    }
    return host.replaceChildren(row);
  }
  host.replaceChildren(keyEntryRow(name, "Server key", "Only if your server needs one", false, urlId));
}

/** A row to paste one service's key into: Save shows once there's text;
 *  `link` adds Get a key. `urlId` is the address field a custom server's
 *  key is checked against. */
function keyEntryRow(name, title, help, link, urlId) {
  const row = document.createElement("div");
  row.className = "row key-row";
  const lbl = document.createElement("span");
  lbl.className = "lbl";
  lbl.textContent = title;
  const small = document.createElement("small");
  small.textContent = help;
  lbl.append(small);
  const st = document.createElement("span");
  st.className = "key-entry";
  const input = document.createElement("input");
  input.type = "password";
  input.placeholder = "Paste key…";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.setAttribute("aria-label", title);
  const save = button("Save", () => submit(), "btn primary");
  save.hidden = true;
  save.setAttribute("aria-label", `Check and save the ${title}`);
  const submit = () => {
    if (!input.value.trim()) return input.focus();
    saveKey(name, input, save, urlId && $(urlId).value.trim()).catch(() => {});
  };
  input.oninput = () => (save.hidden = !input.value.trim());
  input.onkeydown = (e) => e.key === "Enter" && submit();
  if (link) st.append(button("Get a key", () => call("open_key_page", { provider: name }), "btn"));
  st.append(input, save);
  row.append(lbl, st);
  return row;
}

/** Checks and saves a key, then says what it changed. Rethrows the error
 *  (shown already) for callers that do more with it. */
async function saveKey(name, input, btn, baseUrl) {
  const value = input.value.trim();
  if (!value) return input.focus();
  const before = {
    speech: state.speech_destination,
    speechProvider: state.settings.speech.provider,
    speechLabel: resolvedName(state.resolved_speech),
    ai: resolvedName(state.resolved_ai),
  };
  btn.disabled = true;
  const label = btn.textContent;
  btn.textContent = "Checking…";
  try {
    const r = await invoke("save_key", { name, value, baseUrl: baseUrl || null });
    state = r.state;
    input.value = "";
    // Saved with Return, the field still has the keyboard, and the keys
    // aren't redrawn while one is being typed in: it's done with now.
    input.blur();
    render();
    explainKey(r, before);
  } catch (e) {
    if (String(e) !== "which-service") toast(String(e), true);
    throw e;
  } finally {
    btn.disabled = false;
    btn.textContent = label;
  }
}

function resolvedName(r) {
  return r && "Ok" in r ? r.Ok.split(" · ")[0] : null;
}

/** After a key is saved: what it changed, in a line that stays until
 *  dismissed. Speech that was on this computer and now goes to the cloud
 *  is said plainly, with a button to keep it here. */
function explainKey(r, before) {
  const service = SERVICE_NAME[r.name] ?? "The server";
  const speechNow = resolvedName(state.resolved_speech);
  const aiNow = resolvedName(state.resolved_ai);
  let text;
  let action = null;
  if (r.warning) {
    showKeyNote(`${service}'s key is saved, but ${r.warning}`, "warn");
    return;
  }
  if (r.engine_error) {
    showKeyNote(`Key saved — but dictation isn't ready: ${r.engine_error}`, "warn");
    return;
  }
  const speechMoved = before.speech === "local" && state.speech_destination === "cloud";
  const tasks = [];
  if (speechNow === service && before.speechLabel !== service) tasks.push("turns your speech into text");
  if (aiNow === service && before.ai !== service) tasks.push("tidies up your words");
  if (tasks.length) {
    text = `Key saved. ${service} now ${tasks.join(" and ")}.`;
    if (speechMoved) {
      text += " Your voice is sent to it instead of staying on this computer.";
      const keep = before.speechLabel === "Apple on-device" ? "apple" : "whisper-local";
      action = {
        label: "Keep speech on this computer",
        run: () => {
          const s = collect();
          s.speech.provider = keep;
          s.speech.model = null;
          save(s);
        },
      };
    }
  } else if (usedFor(r.name).startsWith("Not in use")) {
    text = `Key saved. To use it, choose ${service} as a provider below.`;
  } else {
    text = "Key saved.";
  }
  showKeyNote(text, "ok", action);
}

function showKeyNote(text, kind, action = null) {
  const note = $("key-note");
  note.className = `banner ${kind}`;
  $("key-note-text").textContent = text;
  const btn = $("key-note-action");
  btn.hidden = !action;
  if (action) {
    btn.textContent = action.label;
    btn.onclick = () => {
      action.run();
      note.hidden = true;
    };
  }
  note.hidden = false;
}

$("key-note-close").addEventListener("click", () => ($("key-note").hidden = true));

async function removeKey(name) {
  try {
    const r = await invoke("delete_key", { name });
    state = r.state;
    render();
    toast("Key removed");
  } catch (e) {
    toast(String(e), true);
  }
}

document.querySelectorAll("[data-key-page]").forEach((b) =>
  b.addEventListener("click", () => call("open_key_page", { provider: b.dataset.keyPage })),
);

document.querySelectorAll("[data-fill-url]").forEach((b) =>
  b.addEventListener("click", () => {
    $("ai-url").value = b.dataset.fillUrl;
    $("ai-url").dispatchEvent(new Event("change"));
  }),
);

// ---------------------------------------------------------------- does the model work?

/** The last check of each step's model: { key, ok, text }, where `key` is
 *  what was checked (provider, model, address), so a change shows nothing
 *  until it's checked again. */
const modelChecks = { stt: null, ai: null };

/** Which settings a step's check depends on. */
function checkKey(step) {
  const s = state.settings;
  return step === "stt"
    ? `${s.speech.provider}|${s.speech.model ?? ""}|${s.speech.base_url ?? ""}|${resolved(state.resolved_speech)}`
    : `${s.ai.provider}|${s.ai.model ?? ""}|${s.ai.base_url ?? ""}|${resolved(state.resolved_ai)}`;
}

/** A step whose provider is in the cloud or on a custom server, where a
 *  model's name is typed. */
function checkable(step) {
  const p = step === "stt" ? state.settings.speech.provider : state.settings.ai.provider;
  const r = step === "stt" ? state.resolved_speech : state.resolved_ai;
  return "Ok" in r && ["openai", "openrouter", "anthropic", "groq", "gemini", "custom"].includes(p);
}

async function checkModel(step) {
  if (!checkable(step)) return;
  const key = checkKey(step);
  modelChecks[step] = { key, ok: null, text: "Checking that it works…" };
  showModelCheck(step);
  let check;
  try {
    const ms = await invoke("check_model", { step: step === "stt" ? "speech" : "ai" });
    check = { key, ok: true, text: `✓ Works (answered in ${ms})` };
  } catch (e) {
    check = { key, ok: false, text: `Didn't work: ${e}` };
  }
  // Only if nothing changed while it was checked.
  if (checkKey(step) === key) modelChecks[step] = check;
  showModelCheck(step);
}

function showModelCheck(step) {
  const el = $(`${step}-model-check`);
  const check = modelChecks[step];
  const current = check && check.key === checkKey(step);
  el.hidden = !current;
  if (!current) return;
  el.textContent = check.text;
  el.classList.toggle("warn-text", check.ok === false);
  el.classList.toggle("ok-text", check.ok === true);
}

/** After a setting is saved (main.js): a new provider, model or address is
 *  tried, so a mistyped model name shows here rather than at the next
 *  dictation. */
function settingChanged(el) {
  if (["stt-provider", "stt-model", "stt-url"].includes(el.id)) checkModel("stt");
  if (["ai-provider", "ai-model", "ai-url"].includes(el.id)) checkModel("ai");
}

// ---------------------------------------------------------------- local speech

/** The speech models that run on this computer (Nemotron, Parakeet, Whisper),
 *  downloaded when chosen. */
let allSpeechModels = false;

function renderLocalSpeech(visible) {
  const host = $("local-speech-models");
  host.hidden = !visible;
  $("more-speech-row").hidden = !visible;
  if (!visible) return host.replaceChildren();
  const selected = state.settings.speech.model ?? state.defaults.local_speech;
  // The recommended model, the one chosen, and any downloaded or
  // downloading; the rest behind "More models".
  const shown = state.speech_models.filter(
    (m) => allSpeechModels || m.id === selected || m.id === state.defaults.local_speech || m.downloaded || downloadPct(m.id) !== undefined,
  );
  const hidden = state.speech_models.length - shown.length;
  const more = $("more-speech");
  $("more-speech-row").hidden = !hidden && !allSpeechModels;
  more.textContent = allSpeechModels ? "Fewer models" : `More models (${hidden})…`;
  host.replaceChildren(
    ...shown.map((m) => {
      const row = document.createElement("div");
      row.className = "row";
      row.dataset.model = m.id;
      const lbl = document.createElement("span");
      lbl.className = "lbl";
      lbl.textContent = m.label ?? m.id;
      const small = document.createElement("small");
      small.textContent = `~${m.mb} MB · ${m.license ?? ""}${m.id === state.defaults.local_speech ? " · recommended" : ""}`;
      lbl.append(small);
      const st = document.createElement("span");
      st.className = "state";
      row.append(lbl, st);
      if (m.id === selected) {
        const loading = m.downloaded && state.speech_loading;
        const b = document.createElement("span");
        b.className = m.downloaded && !loading ? "badge ok" : "badge warn";
        b.textContent = loading ? "Loading…" : m.downloaded ? "In use" : "Selected · not downloaded";
        st.append(b);
        if (loading) recheckLoading();
      }
      const pct = downloadPct(m.id);
      if (pct !== undefined) {
        st.replaceChildren();
        showProgress(st, pct);
      } else if (m.downloaded) {
        if (m.id !== selected) st.append(button("Use", () => chooseLocalSpeech(m.id)));
      } else {
        st.append(button("Download", () => downloadSpeechModel(m.id, m.id !== selected)));
      }
      return row;
    })
  );
}

$("more-speech").addEventListener("click", () => {
  allSpeechModels = !allSpeechModels;
  renderLocalSpeech(true);
});

/** While the chosen model loads, look again every second, so "Loading…"
 *  turns into "In use" when it's ready. Only this list is redrawn, so
 *  nothing being typed elsewhere in Settings is lost. */
let loadingCheck = null;
function recheckLoading() {
  if (loadingCheck) return;
  loadingCheck = setTimeout(async () => {
    loadingCheck = null;
    try {
      const fresh = await invoke("get_state");
      state.speech_loading = fresh.speech_loading;
      renderLocalSpeech(!$("local-speech-models").hidden);
    } catch {
      // Tried again on the next render.
    }
  }, 1000);
}

/** Models downloading now, with their progress (0–100): speech models and
 *  the built-in text models alike. */
const downloads = new Map();
/** The downloads this window started, which tell the user how they ended
 *  themselves. */
const mine = new Set();

/** How far a model's download has got (0–100), or undefined if it isn't
 *  downloading. One started before this window opened is in the state. */
function downloadPct(id) {
  if (downloads.has(id)) return downloads.get(id);
  const d = state.downloads?.find((d) => d.id === id);
  return d ? percent(d.done, d.total) : undefined;
}

function percent(done, total) {
  return total ? Math.floor((done / total) * 100) : 0;
}

function showProgress(st, pct) {
  st.innerHTML = `<span class="progress"><i style="width:${pct}%"></i></span><span class="mono pct">${pct}%</span>`;
}

function chooseLocalSpeech(id) {
  const s = collect();
  s.speech.model = id;
  save(s);
}

/** Downloads a speech model. The model in use stays in use until this one
 *  is ready; then, if `select`, this one takes over. */
async function downloadSpeechModel(id, select) {
  await download(id, renderLocalSpeech.bind(null, true), async (r) => {
    if (!select) return r;
    const s = r.state.settings;
    s.speech.model = id;
    return invoke("save_settings", { settings: s });
  });
}

/** Downloads a built-in text model. With "Built-in local model" or
 *  "Automatic" chosen, it's used as soon as it's here. */
async function downloadLocalModel(id) {
  await download(id, renderLocalModels, async (r) => r);
}

/** Runs a download, showing its progress, then `then` (which may save
 *  settings) with the answer. */
async function download(id, redraw, then) {
  if (downloadPct(id) !== undefined) return;
  downloads.set(id, 0);
  mine.add(id);
  redraw();
  try {
    const r = await then(await invoke("download_model", { id }));
    downloads.delete(id);
    state = r.state;
    render();
    toast(r.engine_error ? `Downloaded — but: ${r.engine_error}` : `${modelName(id)} is downloaded`);
  } catch (e) {
    downloads.delete(id);
    toast(String(e), true);
    refresh();
  } finally {
    // Its "model-downloaded" event may come after this answer.
    setTimeout(() => mine.delete(id), 2000);
  }
}

function modelName(id) {
  const m = [...state.speech_models, ...(state.local_models ?? [])].find((m) => m.id === id);
  return (m?.label ?? id).split(" · ")[0];
}

listen("model-download", (event) => {
  const { id, done, total } = event.payload;
  const pct = percent(done, total);
  const known = downloads.has(id);
  downloads.set(id, pct);
  const row = document.querySelector(`[data-model="${id}"]`);
  const bar = row?.querySelector(".progress > i");
  if (!bar) {
    // Started elsewhere (onboarding, before this window opened): show it.
    if (!known && row) render();
    return;
  }
  bar.style.width = `${pct}%`;
  const label = row.querySelector(".pct");
  if (label) label.textContent = `${pct}%`;
});

// A download this window didn't start (or can't hear back from) ended.
listen("model-downloaded", (event) => {
  const { id, error } = event.payload;
  downloads.delete(id);
  if (mine.has(id)) return;
  if (error) toast(error, true);
  refresh();
});

// ---------------------------------------------------------------- built-in local model

// The downloadable text models, shown when "Built-in local model" is chosen,
// or under "Automatic" while nothing does the cleanup yet. "Automatic" only
// uses the default (first) model, so only that one is offered there.
function renderLocalModels() {
  const host = $("local-models");
  const s = state.settings;
  const off = "Ok" in state.resolved_ai && state.resolved_ai.Ok === "Off";
  const local = s.ai.provider === "local";
  const show = local || (s.ai.provider === "auto" && off);
  if (!show || !state.local_models?.length) return host.replaceChildren();
  const selected = s.ai.model ?? state.local_models[0].id;
  const models = local ? state.local_models : state.local_models.slice(0, 1);
  host.replaceChildren(
    ...models.map((m) => {
      const row = document.createElement("div");
      row.className = "row";
      row.dataset.model = m.id;
      const ram = ((m.ram_mb ?? 3000) / 1000).toFixed(1).replace(/\.0$/, "");
      row.innerHTML = `<span class="lbl"><span></span><small>Free and private: runs on this computer, no account or key. ~${(m.mb / 1000).toFixed(1)} GB download; uses about ${ram} GB of memory while in use.</small></span><span class="state"></span>`;
      row.querySelector(".lbl > span").textContent = m.label ?? m.id;
      const st = row.querySelector(".state");
      const pct = downloadPct(m.id);
      if (pct !== undefined) {
        showProgress(st, pct);
      } else if (m.downloaded) {
        const inUse = s.ai.provider !== "auto" ? m.id === selected : !off;
        if (inUse || !local) {
          st.append(badge(inUse ? "In use" : "Downloaded", "ok"));
        } else {
          st.append(button("Use", () => chooseLocalModel(m.id)));
        }
        // How fast it is here, as the setup guide measured it.
        if (inUse && s.ai.local_ms) {
          const secs = s.ai.local_ms / 1000;
          const slow = s.ai.local_ms > 5000;
          row.querySelector("small").append(
            ` On this computer it tidies up a dictation in about ${secs < 10 ? secs.toFixed(1) : Math.round(secs)} s${slow ? ", which is slow: a cloud key (OpenRouter, Groq, OpenAI, Anthropic or Gemini) is much quicker." : "."}`,
          );
        }
      } else {
        st.append(button("Download", () => downloadLocalModel(m.id)));
      }
      return row;
    })
  );
}

function chooseLocalModel(id) {
  const s = collect();
  s.ai.model = id;
  save(s);
}

// ---------------------------------------------------------------- Apple on-device

// Hides the Apple options off macOS; marks them when they can't be used.
function renderAppleOptions() {
  const a = state.apple;
  const stt = $("stt-provider").querySelector('option[value="apple"]');
  const ai = $("ai-provider").querySelector('option[value="apple"]');
  stt.hidden = ai.hidden = !a;
  if (!a) return;
  stt.textContent = a.speech === "unavailable"
    ? "Apple on-device (not available on this Mac)"
    : "Apple on-device (private, built into macOS)";
  ai.textContent = a.language_model
    ? "Apple on-device (private, built into macOS)"
    : "Apple on-device (not available on this Mac)";
}

// The Apple speech model's status, with a Download button when needed.
// Shown when Apple is chosen, or when "Automatic" could use it.
function renderAppleSpeech() {
  const host = $("apple-speech");
  const a = state.apple;
  const provider = state.settings.speech.provider;
  const show = a && (provider === "apple" || (provider === "auto" && a.speech !== "unavailable" && a.speech !== "ready"));
  if (!show) return host.replaceChildren();
  if (host.dataset.busy) return; // a download is running
  const row = document.createElement("div");
  row.className = "row";
  const blurb = provider === "auto"
    ? "Free and private. Used automatically once downloaded, unless you add an API key"
    : "Free and private, runs on this Mac";
  row.innerHTML = `<span class="lbl">Apple's speech model<small></small></span><span class="state"></span>`;
  const small = row.querySelector("small");
  const st = row.querySelector(".state");
  if (a.speech === "ready") {
    small.textContent = blurb;
    st.append(badge("Ready", "ok"));
  } else if (a.speech === "needs-download") {
    small.textContent = `${blurb} · downloaded from Apple`;
    st.append(button("Download", () => prepareAppleSpeech(host, st)));
  } else if (a.speech === "downloading") {
    small.textContent = "macOS is downloading it; this updates when it's done";
    st.append(badge("Downloading…", "muted"));
  } else {
    small.textContent = a.speech_detail;
    small.classList.add("warn-text");
    st.append(badge("Not available", "warn"));
  }
  host.replaceChildren(row);
}

async function prepareAppleSpeech(host, st) {
  host.dataset.busy = "1";
  st.replaceChildren(badge("Downloading…", "muted"));
  try {
    const r = await invoke("prepare_apple_speech");
    delete host.dataset.busy;
    state = r.state;
    render();
    toast(r.engine_error ? `Downloaded — but: ${r.engine_error}` : "Apple's speech model is ready");
  } catch (e) {
    delete host.dataset.busy;
    toast(String(e), true);
    refresh();
  }
}

// ---------------------------------------------------------------- try it

async function tryIt() {
  const btn = $("try-btn");
  const out = $("try-out");
  btn.disabled = true;
  btn.textContent = "Running…";
  try {
    const r = await invoke("test_ai", { text: $("try-text").value });
    out.hidden = false;
    out.innerHTML = "";
    out.append(r.output);
    const meta = document.createElement("div");
    meta.className = "meta";
    meta.textContent = [r.model ?? "AI pass off — shown unedited", `${r.millis} ms`, r.note]
      .filter(Boolean)
      .join(" · ");
    out.append(meta);
  } catch (e) {
    out.hidden = false;
    out.textContent = String(e);
  } finally {
    btn.disabled = false;
    btn.textContent = "Test";
  }
}

$("try-btn").addEventListener("click", tryIt);
$("try-text").addEventListener("keydown", (e) => e.key === "Enter" && tryIt());

// ---------------------------------------------------------------- text to speech

/** The voices (`reading::Voice`): Phonon's once downloaded, then the
 *  system's. Loaded once. */
let readVoices = null;
/** Phonon is downloaded. */
let naturalHere = false;
/** A saved voice: `natural:<name>` (Phonon), `system:` (the system's best
 *  for each language), a system voice's id, or none (Automatic). */
const NATURAL = "natural:";
const SYSTEM = "system:";
/** The Phonon voice Automatic reads English in. */
const NATURAL_DEFAULT = "Harper";

/** The system's voices, by who makes them. */
function systemName() {
  return state.platform === "windows" ? "Windows, built in" : "Apple, built into macOS";
}

/** Which provider a saved voice belongs to. */
function ttsProvider(voice) {
  if (!voice) return "auto";
  return voice.startsWith(NATURAL) ? "natural" : "system";
}

function renderReading() {
  const s = state.settings;
  $("tts-system-option").textContent = systemName();
  setValue($("gen-read-speed"), Math.round((s.general.read_speed ?? 1) * 100));
  invoke("reading_natural")
    .then((natural) => {
      naturalHere = natural.downloaded;
      $("gen-natural-get").textContent = `Download (${natural.mb} MB)`;
      showReading(state.settings.general.read_voice ?? "");
    })
    .catch(() => {});
  if (readVoices) {
    showReading(s.general.read_voice ?? "");
    return;
  }
  loadVoices();
}

async function loadVoices() {
  readVoices = await invoke("reading_voices").catch(() => []);
  showReading(state.settings.general.read_voice ?? "");
}

/** The provider, its voices with `voice` selected, the speed (for the
 *  system's voices) and what's used now. */
function showReading(voice) {
  const provider = ttsProvider(voice);
  setValue($("tts-provider"), provider);
  $("gen-natural-row").hidden = naturalHere || provider === "system";
  const voices = (readVoices ?? []).filter((v) => (provider === "natural") === (v.quality === "Natural"));
  const select = $("gen-read-voice");
  if (provider === "natural") {
    select.replaceChildren(
      ...voices.map((v) => {
        const option = new Option(`${v.name} · ${v.language === "en-GB" ? "British" : "American"}`, v.id);
        if (v.about) option.title = v.about;
        return option;
      }),
    );
  } else {
    select.replaceChildren(new Option("The best voice for each language", SYSTEM), ...systemVoiceGroups(voices));
  }
  select.value = [...select.options].some((o) => o.value === voice) ? voice : select.options[0]?.value ?? "";
  $("tts-voice-row").hidden = provider === "auto" || (provider === "natural" && !naturalHere);
  // Phonon has no speed of its own.
  const phonon = naturalHere && provider !== "system";
  $("tts-speed-row").hidden = provider === "natural" && naturalHere;
  const note = $("gen-read-speed-note");
  note.hidden = !(phonon && provider === "auto");
  note.textContent = `For ${state.platform === "windows" ? "Windows" : "Apple"} voices; Phonon reads at its own pace`;
  $("resolved-tts").textContent = usingNow(provider, select);
}

/** The system's voices as option groups, by language. */
function systemVoiceGroups(voices) {
  const names = new Intl.DisplayNames(["en"], { type: "language" });
  const languageName = (code) => {
    try {
      return names.of(code.replace("_", "-")) ?? code;
    } catch {
      return code;
    }
  };
  const groups = new Map();
  for (const voice of voices) {
    const language = languageName(voice.language);
    if (!groups.has(language)) groups.set(language, []);
    groups.get(language).push(voice);
  }
  return [...groups.keys()].sort().map((language) => {
    const group = document.createElement("optgroup");
    group.label = language;
    for (const voice of groups.get(language)) {
      group.append(new Option(`${voice.name}${voice.quality ? ` (${voice.quality})` : ""}`, voice.id));
    }
    return group;
  });
}

/** What reads text now, as the other groups say it. */
function usingNow(provider, select) {
  const others = `${state.platform === "windows" ? "Windows" : "Apple"} voices for other languages`;
  const system = `${systemName()} · `;
  if (provider !== "system" && naturalHere) {
    const name = provider === "natural" ? select.selectedOptions[0]?.text.split(" · ")[0] : NATURAL_DEFAULT;
    return `On this computer · Phonon 31M · ${name ?? NATURAL_DEFAULT} for English · ${others}`;
  }
  if (provider === "natural") return `${system}the best voice for each language, until Phonon 31M is downloaded`;
  if (provider === "system" && select.value !== SYSTEM) return system + select.selectedOptions[0]?.text;
  return `${system}the best voice for each language`;
}

/** The voice to save: none for Automatic, else the one chosen (Phonon's
 *  default or the system's best before there's a list to choose from). */
function ttsVoice() {
  const provider = $("tts-provider").value;
  if (provider === "auto") return null;
  return $("gen-read-voice").value || voiceFor(provider);
}

/** The voice to save for the provider chosen. */
function voiceFor(provider) {
  if (provider === "natural") return `${NATURAL}${NATURAL_DEFAULT}`;
  if (provider === "system") return SYSTEM;
  return "";
}

$("tts-provider").addEventListener("change", async (e) => {
  showReading(voiceFor(e.target.value));
  await save();
});

$("gen-read-voice").addEventListener("change", () => showReading($("gen-read-voice").value));

// Downloads Phonon, then reads English in it.
$("gen-natural-get").addEventListener("click", async (e) => {
  const button = e.target;
  const label = button.textContent;
  button.disabled = true;
  const stop = await listen("model-download", (ev) => {
    if (ev.payload.id !== "phonon-en" || !ev.payload.total) return;
    button.textContent = `Downloading… ${Math.floor((ev.payload.done / ev.payload.total) * 100)}%`;
  });
  try {
    await invoke("download_model", { id: "phonon-en" });
    naturalHere = true;
    await loadVoices();
    toast(`Phonon 31M is ready: English is read in ${NATURAL_DEFAULT}.`);
  } catch (err) {
    toast(`Couldn't download Phonon 31M: ${err}`, true);
  } finally {
    stop();
    button.textContent = label;
    button.disabled = false;
  }
});

$("gen-read-try").addEventListener("click", () => {
  const provider = $("tts-provider").value;
  call("reading_try", {
    voice: provider === "auto" ? null : $("gen-read-voice").value || null,
    speed: Number($("gen-read-speed").value) / 100,
  });
});
