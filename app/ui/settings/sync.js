"use strict";

// Sync tab (under Privacy & system): folder-backed, zero-server sync across
// the user's computers via iCloud Drive, Dropbox, Google Drive, OneDrive, or
// any folder.

let syncStatus = null;
let pendingSyncFolder = null;

function formatRelativeTime(ms) {
  if (!ms) return "Not synced yet";
  const diff = Math.max(0, Date.now() - ms);
  if (diff < 15_000) return "Just now";
  if (diff < 60_000) return `${Math.round(diff / 1000)} s ago`;
  if (diff < 3_600_000) return `${Math.round(diff / 60_000)} min ago`;
  return new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
}

function summarizeCounts(summary) {
  if (!summary) return "";
  const parts = [
    summary.words && plural(summary.words, "word"),
    summary.snippets && plural(summary.snippets, "snippet"),
    summary.replacements && plural(summary.replacements, "replacement"),
    summary.presets && plural(summary.presets, "preset"),
    summary.transforms && plural(summary.transforms, "transform"),
    summary.styles && plural(summary.styles, "style profile"),
  ].filter(Boolean);
  return parts.length ? parts.join(", ") : "empty so far";
}

function renderSyncCheckboxes() {
  const sy = state?.settings?.sync ?? {};
  $("sync-vocab").checked = sy.vocabulary !== false;
  $("sync-snippets").checked = sy.snippets !== false;
  $("sync-presets").checked = sy.presets !== false;
  $("sync-style").checked = sy.style !== false;
}

function renderSync() {
  renderSyncCheckboxes();
  const s = syncStatus;
  if (!s) return;

  const err = $("sync-error");
  err.hidden = !s.error;
  err.textContent = s.error ?? "";

  $("sync-setup").hidden = s.enabled;
  $("sync-active").hidden = !s.enabled;

  if (!s.enabled) {
    const host = $("sync-places");
    host.replaceChildren(
      ...(s.places ?? []).map((p) => {
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "btn sync-place";
        if (p.icon) {
          const img = document.createElement("img");
          img.src = p.icon;
          img.alt = "";
          img.width = 16;
          img.height = 16;
          btn.append(img);
        }
        const label = p.account ? `${p.service} (${p.account})` : p.service;
        btn.append(document.createTextNode(p.same_as_notes ? `${label} · same as Notes` : label));
        btn.onclick = () => chooseSyncFolder(p.folder, label);
        return btn;
      }),
    );
    $("sync-places-empty").hidden = (s.places ?? []).length > 0;
  } else {
    pendingSyncFolder = null;
    $("sync-join").hidden = true;
    const where = $("sync-where");
    where.replaceChildren();
    if (s.service_icon) {
      const img = document.createElement("img");
      img.src = s.service_icon;
      img.alt = "";
      img.width = 16;
      img.height = 16;
      img.className = "sync-icon";
      where.append(img);
    }
    where.append(document.createTextNode(s.label || s.folder || "Sync folder"));
    const counts = summarizeCounts(s.summary);
    $("sync-meta").textContent = `Last synced: ${formatRelativeTime(s.last_synced_ms)} · ${counts}`;

    const devices = (s.devices ?? []).map((d) => {
      const tag = d.device_id === s.device_id ? `${d.device_name} (this computer)` : d.device_name;
      return tag;
    });
    $("sync-devices").textContent = devices.length
      ? devices.join(" · ")
      : `${s.device_name} (this computer)`;
  }
}

async function loadSync() {
  try {
    syncStatus = await invoke("sync_status");
    renderSync();
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  }
}

async function chooseSyncFolder(folder, displayName) {
  $("sync-error").hidden = true;
  try {
    const existing = await invoke("sync_inspect", { folder });
    if (existing.devices && existing.devices.length > 0) {
      pendingSyncFolder = { folder, revision: existing.revision, expected: existing.devices.map(d => d.device_id) };
      const names = existing.devices.map((d) => d.device_name).join(", ");
      const counts = summarizeCounts(existing);
      $("sync-join-text").textContent =
        `Found synced Splashdown data in ${displayName || folder} from ${names} (${counts}).`;
      $("sync-join").hidden = false;
      return;
    }
    await enableSyncFolder(folder, "merge");
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  }
}

async function enableSyncFolder(folder, mode, expected = [], revision = null) {
  $("sync-join").hidden = true;
  $("sync-error").hidden = true;
  try {
    const res = await invoke("sync_enable", { folder, mode, expected, revision });
    syncStatus = res.status;
    state = res.state;
    pendingSyncFolder = null;
    render();
    renderSync();
    toast("Sync turned on");
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  }
}

$("sync-pick").addEventListener("click", async () => {
  try {
    const folder = await invoke("sync_pick_folder");
    if (folder) await chooseSyncFolder(folder, folder);
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  }
});

$("sync-join-merge").addEventListener("click", () => {
  if (pendingSyncFolder) enableSyncFolder(pendingSyncFolder.folder, "merge", pendingSyncFolder.expected, pendingSyncFolder.revision);
});

$("sync-join-replace").addEventListener("click", () => {
  if (pendingSyncFolder) enableSyncFolder(pendingSyncFolder.folder, "replace", pendingSyncFolder.expected, pendingSyncFolder.revision);
});

$("sync-join-cancel").addEventListener("click", () => {
  pendingSyncFolder = null;
  $("sync-join").hidden = true;
});

$("sync-now").addEventListener("click", async () => {
  const btn = $("sync-now");
  btn.disabled = true;
  try {
    const res = await invoke("sync_run_now");
    syncStatus = res.status;
    state = res.state;
    render();
    renderSync();
    toast("Synced");
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  } finally {
    btn.disabled = false;
  }
});

$("sync-open").addEventListener("click", () => {
  invoke("sync_open_folder").catch((e) => toast(String(e), true));
});

$("sync-stop").addEventListener("click", async () => {
  try {
    const res = await invoke("sync_disable");
    syncStatus = res.status;
    state = res.state;
    render();
    renderSync();
    toast("Sync turned off");
  } catch (e) {
    $("sync-error").hidden = false;
    $("sync-error").textContent = String(e);
  }
});
