"use strict";

// Snippets and find-and-replace rules (on the Words & language tab).
// Snippets: spoken trigger phrases that insert saved text, saved straight
// into settings.snippets on every change.

const SNIPPET_TOKENS = [
  { token: "{date}", label: "{date}", title: "Today's date (e.g. October 30, 2026)" },
  { token: "{iso-date}", label: "{iso-date}", title: "ISO date (e.g. 2026-10-30)" },
  { token: "{time}", label: "{time}", title: "Current time (12-hour)" },
  { token: "{time-24}", label: "{time-24}", title: "Current time (24-hour)" },
  { token: "{month}", label: "{month}", title: "Month name" },
  { token: "{year}", label: "{year}", title: "Four-digit year" },
  { token: "{datetime}", label: "{datetime}", title: "Date and 24-hour time" },
  { token: "{selected}", label: "{selected}", title: "Select text, then say just this snippet’s trigger to wrap it" },
  { token: "{day}", label: "{day}", title: "Day of the week" },
  { token: "{clipboard}", label: "{clipboard}", title: "Current clipboard text" },
  { token: "{app}", label: "{app}", title: "Active app name" },
  { token: "{user}", label: "{user}", title: "Your name (from above)" },
];

let lastSnippetTextarea = null;

/** Preview of a snippet's fill-in tokens, or empty if it uses none. */
function previewSnippet(text) {
  if (!text || !text.includes("{")) return "";
  const now = new Date();
  const pad = (n) => String(n).padStart(2, "0");
  const isoDate = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
  const time24 = `${pad(now.getHours())}:${pad(now.getMinutes())}`;
  const vals = {
    date: now.toLocaleDateString("en-US", { month: "long", day: "numeric", year: "numeric" }),
    "iso-date": isoDate,
    day: now.toLocaleDateString("en-US", { weekday: "long" }),
    month: now.toLocaleDateString("en-US", { month: "long" }),
    year: String(now.getFullYear()),
    time: now.toLocaleTimeString("en-US", { hour: "numeric", minute: "2-digit" }),
    "time-24": time24,
    datetime: `${isoDate} ${time24}`,
    clipboard: "[clipboard]",
    app: "Slack",
    user: state?.settings?.general?.user_name?.trim() || "[your name]",
    selected: "[selected text]",
  };
  let out = text;
  let changed = false;
  for (const [k, v] of Object.entries(vals)) {
    const double = `{{${k}}}`;
    const single = `{${k}}`;
    if (out.includes(double) || out.includes(single)) {
      out = out.replaceAll(double, v).replaceAll(single, v);
      changed = true;
    }
  }
  return changed ? out : "";
}

function renderSnippetTokens() {
  const host = $("snippet-tokens");
  if (!host || host.childElementCount > 0) return;
  const label = document.createElement("span");
  label.className = "snippet-tokens-lbl";
  label.textContent = "Insert fill-in:";
  host.append(label);
  for (const item of SNIPPET_TOKENS) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "token-chip";
    b.textContent = item.label;
    b.title = item.title;
    // Prevent stealing focus before we check which textarea was active.
    b.onmousedown = (e) => e.preventDefault();
    b.onclick = () => insertSnippetToken(item.token);
    host.append(b);
  }
}

function insertSnippetToken(token) {
  let target = lastSnippetTextarea && lastSnippetTextarea.isConnected ? lastSnippetTextarea : null;
  if (!target) {
    const all = $("snippets").querySelectorAll("textarea");
    target = all[all.length - 1] ?? null;
  }
  if (!target) {
    state.settings.snippets.push({ trigger: "", text: token });
    renderSnippets();
    const last = $("snippets").querySelector(".snippet:last-child textarea");
    last?.focus();
    return;
  }
  const start = target.selectionStart ?? target.value.length;
  const end = target.selectionEnd ?? target.value.length;
  target.value = target.value.slice(0, start) + token + target.value.slice(end);
  const pos = start + token.length;
  target.focus();
  target.setSelectionRange(pos, pos);
  target.dispatchEvent(new Event("input"));
  target.dispatchEvent(new Event("change"));
}

function renderSnippets() {
  renderSnippetTokens();
  const host = $("snippets");
  // Don't rebuild while the user is typing in it.
  if (typingIn(host)) return;
  host.replaceChildren(
    ...state.settings.snippets.map((sn, i) => {
      const row = document.createElement("div");
      row.className = "snippet";
      const trigger = document.createElement("input");
      trigger.type = "text";
      trigger.setAttribute("aria-label", "Snippet trigger phrase");
      trigger.placeholder = "Trigger, e.g. my address";
      trigger.value = sn.trigger;
      const textWrap = document.createElement("div");
      textWrap.className = "snippet-body";
      const text = document.createElement("textarea");
      text.rows = 1;
      text.setAttribute("aria-label", "Snippet text to insert");
      text.placeholder = "Text to insert";
      text.value = sn.text;
      const preview = document.createElement("small");
      preview.className = "snippet-preview";
      const updatePreview = () => {
        const p = previewSnippet(text.value);
        preview.hidden = !p;
        preview.textContent = p ? `→ ${p}` : "";
      };
      updatePreview();
      text.onfocus = () => (lastSnippetTextarea = text);
      text.oninput = updatePreview;
      textWrap.append(text, preview);
      const commit = () => saveSnippets((list) => (list[i] = { trigger: trigger.value.trim(), text: text.value }));
      trigger.onchange = commit;
      text.onchange = commit;
      const x = document.createElement("button");
      x.className = "x";
      x.textContent = "×";
      x.title = "Remove";
      x.setAttribute("aria-label", `Remove snippet ${sn.trigger || ""}`.trim());
      x.onclick = () => saveSnippets((list) => list.splice(i, 1));
      const wrap = document.createElement("div");
      wrap.className = "rule";
      wrap.append(x);
      row.append(trigger, textWrap, wrap);
      return row;
    })
  );
  // Two snippets with the same trigger: only the first is used.
  const seen = new Set();
  const dupes = new Set();
  state.settings.snippets.forEach((sn) => {
    const t = sn.trigger.trim().toLowerCase();
    if (!t) return;
    if (seen.has(t)) dupes.add(sn.trigger.trim());
    seen.add(t);
  });
  const warn = $("snippet-warn");
  warn.hidden = dupes.size === 0;
  warn.textContent = dupes.size ? `More than one snippet uses “${[...dupes].join("”, “")}”; only the first is used.` : "";
}

function saveSnippets(change) {
  const s = collect();
  s.snippets = structuredClone(state.settings.snippets);
  change(s.snippets);
  // Half-filled rows are kept while editing; empty ones are dropped on save.
  s.snippets = s.snippets.filter((sn) => sn.trigger || sn.text);
  state.settings.snippets = s.snippets;
  save(s);
}

// ---------------------------------------------------------------- replacements

function renderReplacements() {
  const host = $("replacements");
  if (typingIn(host)) return;
  host.replaceChildren(
    ...(state.settings.replacements ?? []).map((r, i) => {
      const row = document.createElement("div");
      row.className = "replacement";
      const find = document.createElement("input");
      find.type = "text";
      find.spellcheck = false;
      find.placeholder = "Find";
      find.value = r.find;
      find.setAttribute("aria-label", "Find");
      const arrow = document.createElement("span");
      arrow.className = "arrow";
      arrow.textContent = "→";
      arrow.setAttribute("aria-hidden", "true");
      const replace = document.createElement("input");
      replace.type = "text";
      replace.spellcheck = false;
      replace.placeholder = "Replace with";
      replace.value = r.replace;
      replace.setAttribute("aria-label", "Replace with");
      const regexLabel = document.createElement("label");
      regexLabel.className = "regex-toggle";
      const regex = document.createElement("input");
      regex.type = "checkbox";
      regex.checked = !!r.regex;
      regexLabel.append(regex, document.createTextNode("Regex"));
      const commit = () => saveReplacements((list) => (list[i] = { find: find.value, replace: replace.value, regex: regex.checked }));
      find.onchange = commit;
      replace.onchange = commit;
      regex.onchange = commit;
      const x = document.createElement("button");
      x.className = "x";
      x.textContent = "×";
      x.setAttribute("aria-label", `Remove replacement ${r.find}`.trim());
      x.onclick = () => saveReplacements((list) => list.splice(i, 1));
      row.append(find, arrow, replace, regexLabel, x);
      return row;
    })
  );
}

async function saveReplacements(change) {
  const s = collect();
  s.replacements = structuredClone(state.settings.replacements ?? []);
  change(s.replacements);
  s.replacements = s.replacements.filter((r) => r.find || r.replace);
  state.settings.replacements = s.replacements;
  // A bad pattern is refused by the backend; say so next to the list.
  try {
    const r = await invoke("save_settings", { settings: s });
    state = r.state;
    $("replacement-warn").hidden = true;
    render();
    toast("Saved");
  } catch (e) {
    $("replacement-warn").textContent = String(e);
    $("replacement-warn").hidden = false;
  }
}

$("replacement-add").addEventListener("click", () => {
  state.settings.replacements = [...(state.settings.replacements ?? []), { find: "", replace: "", regex: false }];
  renderReplacements();
  $("replacements").querySelector(".replacement:last-child input")?.focus();
});

$("snippet-add").addEventListener("click", () => {
  state.settings.snippets.push({ trigger: "", text: "" });
  renderSnippets();
  $("snippets").querySelector(".snippet:last-child input")?.focus();
});
