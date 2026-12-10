//! Conflict-free, folder-backed cross-device sync.
//!
//! Each device writes only its own JSON file (`devices/<device_id>.json`) inside
//! the user's chosen synced folder (iCloud Drive, Dropbox, OneDrive, Google
//! Drive, etc.), so cloud drives never produce conflicted copies. Every synced
//! item carries a last-modified timestamp and a tombstone flag (`deleted`), and
//! merging all device snapshots deterministically produces the newest state per
//! item while keeping machine-local settings (API keys, hotkeys, microphones,
//! models, hooks, history) strictly on each computer.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use splashdown_core::spoken::Snippet;

use crate::{Preset, Replacement, Settings, SyncSettings, Transform};

pub const SNAPSHOT_VERSION: u32 = 1;

/// One timestamped, tombstoned item in a device snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Entry<T> {
    /// Unix epoch milliseconds when this device last changed or deleted the item.
    pub updated_at: u64,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<T>,
}

impl<T> Entry<T> {
    pub fn live(value: T, updated_at: u64) -> Self {
        Self {
            updated_at,
            deleted: false,
            value: Some(value),
        }
    }

    pub fn tombstone(updated_at: u64) -> Self {
        Self {
            updated_at,
            deleted: true,
            value: None,
        }
    }
}

/// What one device publishes to `<sync_folder>/devices/<device_id>.json` and
/// tracks locally in `sync-state.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceSnapshot {
    pub version: u32,
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub updated_at: u64,
    pub vocabulary: BTreeMap<String, Entry<String>>,
    pub learned_words: BTreeMap<String, Entry<String>>,
    pub forgotten_words: BTreeMap<String, Entry<String>>,
    pub misheard: BTreeMap<String, Entry<Vec<String>>>,
    pub snippets: BTreeMap<String, Entry<Snippet>>,
    pub replacements: BTreeMap<String, Entry<Replacement>>,
    pub presets: BTreeMap<String, Entry<Preset>>,
    pub transforms: BTreeMap<String, Entry<Transform>>,
    /// Learned writing-style profile text by app category ("email", "chat", ...).
    /// Never contains raw draft samples.
    pub style_profiles: BTreeMap<String, Entry<String>>,
}

/// Summary of what peer snapshots in a sync folder contain, shown before
/// joining an existing folder and in Settings status.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FolderSummary {
    pub devices: Vec<PeerDevice>,
    pub words: usize,
    pub snippets: usize,
    pub replacements: usize,
    pub presets: usize,
    pub transforms: usize,
    pub styles: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PeerDevice {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub updated_at: u64,
}

/// How to initialize when joining an existing sync folder that already has
/// data from another device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinMode {
    /// Keep local items and combine them with synced items (default).
    Merge,
    /// Replace this machine's synced categories with the synced folder's data.
    ReplaceLocal,
}

/// Result of merging local state with peer device snapshots.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeOutcome {
    pub settings_changed: bool,
    pub style_changed: bool,
    pub style_profiles: BTreeMap<String, String>,
}

fn word_key(w: &str) -> String {
    w.trim().to_lowercase()
}

fn snippet_key(s: &Snippet) -> String {
    s.trigger.trim().to_lowercase()
}

fn replacement_key(r: &Replacement) -> String {
    format!(
        "{}\0{}",
        if r.regex { "re" } else { "lit" },
        r.find.trim().to_lowercase()
    )
}

/// Reconciles a `BTreeMap<String, Entry<T>>` against the current live items on
/// this device, updating timestamps only for entries that were added, changed,
/// or removed. Returns `true` if `map` changed.
fn diff_map<T: PartialEq>(
    map: &mut BTreeMap<String, Entry<T>>,
    current: BTreeMap<String, T>,
    now_ms: u64,
) -> bool {
    let mut changed = false;
    // Mark removed items as tombstones.
    let current_keys: HashSet<String> = current.keys().cloned().collect();
    for (k, entry) in map.iter_mut() {
        if !current_keys.contains(k) && !entry.deleted {
            *entry = Entry::tombstone(now_ms);
            changed = true;
        }
    }
    // Insert or update added/modified items.
    for (k, val) in current {
        let same = map
            .get(&k)
            .is_some_and(|e| !e.deleted && e.value.as_ref() == Some(&val));
        if !same {
            map.insert(k, Entry::live(val, now_ms));
            changed = true;
        }
    }
    changed
}

/// Updates `local` from `settings` and `style_profiles` at `now_ms`, respecting
/// which categories are enabled in `scope`. Returns `true` if `local` changed.
pub fn record_local(
    local: &mut DeviceSnapshot,
    settings: &Settings,
    style_profiles: &BTreeMap<String, String>,
    scope: &SyncSettings,
    now_ms: u64,
) -> bool {
    let mut changed = false;
    if local.version != SNAPSHOT_VERSION {
        local.version = SNAPSHOT_VERSION;
        changed = true;
    }

    if scope.vocabulary() {
        let vocab: BTreeMap<String, String> = settings
            .general
            .vocabulary
            .iter()
            .filter(|w| !w.trim().is_empty())
            .map(|w| (word_key(w), w.trim().to_string()))
            .collect();
        changed |= diff_map(&mut local.vocabulary, vocab, now_ms);

        let learned: BTreeMap<String, String> = settings
            .general
            .learned_words
            .iter()
            .filter(|w| !w.trim().is_empty())
            .map(|w| (word_key(w), w.trim().to_string()))
            .collect();
        changed |= diff_map(&mut local.learned_words, learned, now_ms);

        let forgotten: BTreeMap<String, String> = settings
            .general
            .forgotten_words
            .iter()
            .filter(|w| !w.trim().is_empty())
            .map(|w| (word_key(w), w.trim().to_string()))
            .collect();
        changed |= diff_map(&mut local.forgotten_words, forgotten, now_ms);

        let misheard: BTreeMap<String, Vec<String>> = settings
            .general
            .misheard
            .iter()
            .filter(|(k, v)| !k.trim().is_empty() && !v.is_empty())
            .map(|(k, v)| (word_key(k), v.clone()))
            .collect();
        changed |= diff_map(&mut local.misheard, misheard, now_ms);
    }

    if scope.snippets() {
        let mut snippets = BTreeMap::new();
        for s in &settings.snippets {
            let key = snippet_key(s);
            if !key.is_empty() {
                snippets.entry(key).or_insert_with(|| s.clone());
            }
        }
        changed |= diff_map(&mut local.snippets, snippets, now_ms);

        let mut replacements = BTreeMap::new();
        for r in &settings.replacements {
            if !r.find.trim().is_empty() {
                replacements
                    .entry(replacement_key(r))
                    .or_insert_with(|| r.clone());
            }
        }
        changed |= diff_map(&mut local.replacements, replacements, now_ms);
    }

    if scope.presets() {
        if let Some(presets) = &settings.presets {
            let map: BTreeMap<String, Preset> = presets
                .iter()
                .filter(|p| !p.id.trim().is_empty())
                .map(|p| (p.id.clone(), p.clone()))
                .collect();
            changed |= diff_map(&mut local.presets, map, now_ms);
        }
        if let Some(transforms) = &settings.transforms {
            let map: BTreeMap<String, Transform> = transforms
                .iter()
                .filter(|t| !t.id.trim().is_empty())
                .map(|t| (t.id.clone(), t.clone()))
                .collect();
            changed |= diff_map(&mut local.transforms, map, now_ms);
        }
    }

    if scope.style() {
        let styles: BTreeMap<String, String> = style_profiles
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (k.clone(), v.trim().to_string()))
            .collect();
        changed |= diff_map(&mut local.style_profiles, styles, now_ms);
    }

    if changed {
        local.updated_at = now_ms;
    }
    changed
}

/// Picks the newest entry per key across all snapshots (deterministic tie-break
/// by `device_id`).
fn merge_entries<'a, T: Clone + 'a>(
    snapshots: &'a [&'a DeviceSnapshot],
    field: impl Fn(&'a DeviceSnapshot) -> &'a BTreeMap<String, Entry<T>>,
) -> BTreeMap<String, Entry<T>> {
    let mut winners: BTreeMap<String, (&str, Entry<T>)> = BTreeMap::new();
    for snap in snapshots {
        for (k, entry) in field(snap) {
            let take = match winners.get(k) {
                None => true,
                Some((prev_dev, prev)) => {
                    entry.updated_at > prev.updated_at
                        || (entry.updated_at == prev.updated_at
                            && snap.device_id.as_str() > *prev_dev)
                }
            };
            if take {
                winners.insert(k.clone(), (snap.device_id.as_str(), entry.clone()));
            }
        }
    }
    winners.into_iter().map(|(k, (_, e))| (k, e)).collect()
}

/// Merges presets across devices: scalar fields follow newest `updated_at`,
/// while OS-specific `app_ids` (e.g. macOS bundle IDs vs Windows `.exe` names)
/// from peers on other platforms are preserved so a single preset matches on
/// both macOS and Windows.
fn merge_presets(snapshots: &[&DeviceSnapshot]) -> BTreeMap<String, Entry<Preset>> {
    let mut merged = merge_entries(snapshots, |s| &s.presets);
    for (id, entry) in merged.iter_mut() {
        if entry.deleted {
            continue;
        }
        let Some(preset) = entry.value.as_mut() else {
            continue;
        };
        // Find the winning snapshot's platform so we only merge app_ids from
        // *other* platforms (same-platform removals are respected).
        let winner_platform = snapshots
            .iter()
            .filter_map(|s| s.presets.get(id).map(|e| (s, e)))
            .max_by(|(sa, ea), (sb, eb)| {
                ea.updated_at
                    .cmp(&eb.updated_at)
                    .then_with(|| sa.device_id.cmp(&sb.device_id))
            })
            .map(|(s, _)| s.platform.as_str())
            .unwrap_or("");

        // Latest live entry per distinct other platform.
        let mut by_platform: BTreeMap<&str, (&DeviceSnapshot, &Entry<Preset>)> = BTreeMap::new();
        for snap in snapshots {
            if snap.platform.is_empty() || snap.platform == winner_platform {
                continue;
            }
            if let Some(peer) = snap.presets.get(id)
                && !peer.deleted
            {
                let newer = by_platform
                    .get(snap.platform.as_str())
                    .is_none_or(|(ps, pe)| {
                        peer.updated_at > pe.updated_at
                            || (peer.updated_at == pe.updated_at && snap.device_id > ps.device_id)
                    });
                if newer {
                    by_platform.insert(snap.platform.as_str(), (snap, peer));
                }
            }
        }
        for (_, peer) in by_platform.into_values() {
            if let Some(peer_preset) = &peer.value {
                for rule in &peer_preset.rules {
                    if rule.app.is_some() && !preset.rules.contains(rule) {
                        preset.rules.push(rule.clone());
                    }
                }
            }
        }
    }
    merged
}

fn live_values<T>(map: &BTreeMap<String, Entry<T>>) -> Vec<T>
where
    T: Clone,
{
    map.values()
        .filter(|e| !e.deleted)
        .filter_map(|e| e.value.clone())
        .collect()
}

/// Summarizes what a set of snapshots contains after merging (used for the join
/// preview dialog and the Settings status line).
pub fn summarize(snapshots: &[DeviceSnapshot]) -> FolderSummary {
    let refs: Vec<&DeviceSnapshot> = snapshots.iter().collect();
    let vocab = merge_entries(&refs, |s| &s.vocabulary);
    let snippets = merge_entries(&refs, |s| &s.snippets);
    let replacements = merge_entries(&refs, |s| &s.replacements);
    let presets = merge_presets(&refs);
    let transforms = merge_entries(&refs, |s| &s.transforms);
    let styles = merge_entries(&refs, |s| &s.style_profiles);

    let mut devices: Vec<PeerDevice> = snapshots
        .iter()
        .map(|s| PeerDevice {
            device_id: s.device_id.clone(),
            device_name: if s.device_name.is_empty() {
                s.device_id.clone()
            } else {
                s.device_name.clone()
            },
            platform: s.platform.clone(),
            updated_at: s.updated_at,
        })
        .collect();
    devices.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.device_name.cmp(&b.device_name))
    });

    FolderSummary {
        devices,
        words: live_values(&vocab).len(),
        snippets: live_values(&snippets).len(),
        replacements: live_values(&replacements).len(),
        presets: live_values(&presets).len(),
        transforms: live_values(&transforms).len(),
        styles: live_values(&styles).len(),
    }
}

/// Merges `local` and `peers` and applies enabled categories into `settings`
/// and `style_profiles`, also updating `local` to reflect the merged entries so
/// subsequent local diffs accurately detect future edits and deletions.
pub fn merge_into_local(
    local: &mut DeviceSnapshot,
    peers: &[DeviceSnapshot],
    settings: &mut Settings,
    current_styles: &BTreeMap<String, String>,
    scope: &SyncSettings,
) -> MergeOutcome {
    let mut all: Vec<&DeviceSnapshot> = Vec::with_capacity(1 + peers.len());
    all.push(local);
    for p in peers {
        all.push(p);
    }

    let merged_vocab = merge_entries(&all, |s| &s.vocabulary);
    let merged_learned = merge_entries(&all, |s| &s.learned_words);
    let merged_forgotten = merge_entries(&all, |s| &s.forgotten_words);
    let merged_misheard = merge_entries(&all, |s| &s.misheard);
    let merged_snippets = merge_entries(&all, |s| &s.snippets);
    let merged_replacements = merge_entries(&all, |s| &s.replacements);
    let merged_presets = merge_presets(&all);
    let merged_transforms = merge_entries(&all, |s| &s.transforms);
    let merged_styles = merge_entries(&all, |s| &s.style_profiles);

    let before_settings = settings.clone();
    let mut out_styles = current_styles.clone();

    if scope.vocabulary() {
        let mut vocab = live_values(&merged_vocab);
        vocab.sort_by_key(|a| a.to_lowercase());
        let mut learned = live_values(&merged_learned);
        learned.sort_by_key(|a| a.to_lowercase());
        let mut forgotten = live_values(&merged_forgotten);
        forgotten.sort_by_key(|a| a.to_lowercase());
        // A forgotten word stays out of vocabulary if its forgotten entry is
        // at least as new as its vocabulary entry.
        let forgotten_keys: HashSet<String> = merged_forgotten
            .iter()
            .filter(|(k, fe)| {
                !fe.deleted
                    && merged_vocab
                        .get(*k)
                        .is_none_or(|ve| fe.updated_at >= ve.updated_at)
            })
            .map(|(k, _)| k.clone())
            .collect();
        vocab.retain(|w| !forgotten_keys.contains(&word_key(w)));
        learned.retain(|w| vocab.iter().any(|v| v.eq_ignore_ascii_case(w)));

        let mut misheard = BTreeMap::new();
        for (k, entry) in &merged_misheard {
            if !entry.deleted
                && let Some(vals) = &entry.value
                && let Some(canonical) = vocab.iter().find(|v| word_key(v) == *k)
            {
                misheard.insert(canonical.clone(), vals.clone());
            }
        }

        settings.general.vocabulary = vocab;
        settings.general.learned_words = learned;
        settings.general.forgotten_words = forgotten;
        settings.general.misheard = misheard;
        local.vocabulary = merged_vocab;
        local.learned_words = merged_learned;
        local.forgotten_words = merged_forgotten;
        local.misheard = merged_misheard;
    }

    if scope.snippets() {
        let mut snippets = live_values(&merged_snippets);
        snippets.sort_by_key(|a| a.trigger.to_lowercase());
        let mut replacements = live_values(&merged_replacements);
        replacements.sort_by_key(|a| (a.regex, a.find.to_lowercase()));
        settings.snippets = snippets;
        settings.replacements = replacements;
        local.snippets = merged_snippets;
        local.replacements = merged_replacements;
    }

    if scope.presets() {
        let presets = live_values(&merged_presets);
        if !presets.is_empty() || !merged_presets.is_empty() {
            // Preserve existing order where possible, appending newly synced presets.
            let mut ordered = Vec::with_capacity(presets.len());
            let mut by_id: BTreeMap<String, Preset> =
                presets.into_iter().map(|p| (p.id.clone(), p)).collect();
            if let Some(existing) = &settings.presets {
                for old in existing {
                    if let Some(p) = by_id.remove(&old.id) {
                        ordered.push(p);
                    }
                }
            }
            ordered.extend(by_id.into_values());
            if !ordered.is_empty() {
                settings.presets = Some(ordered);
            }
        }
        let transforms = live_values(&merged_transforms);
        if !transforms.is_empty() || !merged_transforms.is_empty() {
            let mut ordered = Vec::with_capacity(transforms.len());
            let mut by_id: BTreeMap<String, Transform> =
                transforms.into_iter().map(|t| (t.id.clone(), t)).collect();
            if let Some(existing) = &settings.transforms {
                for old in existing {
                    if let Some(t) = by_id.remove(&old.id) {
                        ordered.push(t);
                    }
                }
            }
            ordered.extend(by_id.into_values());
            if !ordered.is_empty() {
                settings.transforms = Some(ordered);
            }
        }
        local.presets = merged_presets;
        local.transforms = merged_transforms;
    }

    if scope.style() {
        let mut next_styles = BTreeMap::new();
        for (k, entry) in &merged_styles {
            if !entry.deleted
                && let Some(val) = &entry.value
                && !val.trim().is_empty()
            {
                next_styles.insert(k.clone(), val.trim().to_string());
            }
        }
        out_styles = next_styles;
        local.style_profiles = merged_styles;
    }

    let settings_changed = *settings != before_settings;
    let style_changed = out_styles != *current_styles;
    MergeOutcome {
        settings_changed,
        style_changed,
        style_profiles: out_styles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, platform: &str) -> DeviceSnapshot {
        DeviceSnapshot {
            version: SNAPSHOT_VERSION,
            device_id: id.into(),
            device_name: id.into(),
            platform: platform.into(),
            ..DeviceSnapshot::default()
        }
    }

    #[test]
    fn offline_edits_on_two_devices_merge_without_loss() {
        let scope = SyncSettings::default();
        let mut mac_snap = device("mac-1", "macos");
        let mut win_snap = device("win-1", "windows");

        let mut mac_settings = Settings::default();
        mac_settings.general.vocabulary = vec!["Splashdown".into(), "Priya".into()];
        record_local(&mut mac_snap, &mac_settings, &BTreeMap::new(), &scope, 1000);

        let mut win_settings = Settings::default();
        win_settings.general.vocabulary = vec!["Tauri".into()];
        win_settings.snippets = vec![Snippet {
            trigger: "my email".into(),
            text: "ben@example.com".into(),
        }];
        record_local(&mut win_snap, &win_settings, &BTreeMap::new(), &scope, 2000);

        let mut styles = BTreeMap::new();
        styles.insert("email".into(), "Concise and warm.".into());
        record_local(&mut mac_snap, &mac_settings, &styles, &scope, 3000);

        // Merge on Windows: receives Mac's words and style, keeps its own word + snippet.
        let outcome = merge_into_local(
            &mut win_snap,
            &[mac_snap.clone()],
            &mut win_settings,
            &BTreeMap::new(),
            &scope,
        );
        assert!(outcome.settings_changed);
        assert!(outcome.style_changed);
        assert_eq!(
            win_settings.general.vocabulary,
            vec!["Priya", "Splashdown", "Tauri"]
        );
        assert_eq!(win_settings.snippets.len(), 1);
        assert_eq!(
            outcome.style_profiles.get("email").map(String::as_str),
            Some("Concise and warm.")
        );
    }

    #[test]
    fn tombstones_propagate_deletions_and_revivals() {
        let scope = SyncSettings::default();
        let mut a = device("mac-1", "macos");
        let mut b = device("win-1", "windows");

        let mut sa = Settings::default();
        sa.snippets.push(Snippet {
            trigger: "addr".into(),
            text: "1 Infinite Loop".into(),
        });
        record_local(&mut a, &sa, &BTreeMap::new(), &scope, 1000);

        let mut sb = Settings::default();
        merge_into_local(&mut b, &[a.clone()], &mut sb, &BTreeMap::new(), &scope);
        assert_eq!(sb.snippets.len(), 1);

        // Delete snippet on A at t=2000.
        sa.snippets.clear();
        record_local(&mut a, &sa, &BTreeMap::new(), &scope, 2000);
        merge_into_local(&mut b, &[a.clone()], &mut sb, &BTreeMap::new(), &scope);
        assert!(sb.snippets.is_empty(), "deletion should propagate");

        // Re-add on B at t=3000.
        sb.snippets.push(Snippet {
            trigger: "addr".into(),
            text: "New Address".into(),
        });
        record_local(&mut b, &sb, &BTreeMap::new(), &scope, 3000);
        merge_into_local(&mut a, &[b.clone()], &mut sa, &BTreeMap::new(), &scope);
        assert_eq!(sa.snippets.len(), 1);
        assert_eq!(sa.snippets[0].text, "New Address");
    }

    #[test]
    fn presets_preserve_cross_platform_app_rules() {
        use crate::AppRule;
        let scope = SyncSettings::default();
        let mut mac = device("mac-1", "macos");
        let mut win = device("win-1", "windows");

        let mac_rule = AppRule {
            app: Some("com.tinyspeck.slackmacgap".into()),
            ..AppRule::default()
        };
        let win_rule = AppRule {
            app: Some("slack.exe".into()),
            ..AppRule::default()
        };

        let mut sm = Settings {
            presets: Some(vec![Preset {
                id: "chat".into(),
                name: "Work chat".into(),
                rules: vec![mac_rule.clone()],
                instructions: "Keep it brief.".into(),
                ..Preset::default()
            }]),
            ..Settings::default()
        };
        record_local(&mut mac, &sm, &BTreeMap::new(), &scope, 1000);

        let sw = Settings {
            presets: Some(vec![Preset {
                id: "chat".into(),
                name: "Work chat".into(),
                rules: vec![win_rule.clone()],
                instructions: "Super casual.".into(),
                ..Preset::default()
            }]),
            ..Settings::default()
        };
        record_local(&mut win, &sw, &BTreeMap::new(), &scope, 2000);

        merge_into_local(&mut mac, &[win], &mut sm, &BTreeMap::new(), &scope);
        let p = &sm.presets.as_ref().unwrap()[0];
        assert_eq!(p.instructions, "Super casual.");
        assert!(p.rules.contains(&win_rule));
        assert!(p.rules.contains(&mac_rule));
    }

    #[test]
    fn scope_toggles_isolate_disabled_categories_and_keep_machine_settings() {
        let scope = SyncSettings {
            vocabulary: Some(false),
            snippets: Some(true),
            presets: Some(false),
            style: Some(false),
            ..SyncSettings::default()
        };
        let mut peer = device("mac-1", "macos");
        let mut sp = Settings::default();
        sp.general.vocabulary = vec!["FromMac".into()];
        sp.snippets.push(Snippet {
            trigger: "hi".into(),
            text: "Hello!".into(),
        });
        record_local(
            &mut peer,
            &sp,
            &BTreeMap::new(),
            &SyncSettings::default(),
            2000,
        );

        let mut local = device("win-1", "windows");
        let mut sl = Settings::default();
        sl.general.vocabulary = vec!["LocalOnly".into()];
        sl.general.microphone = Some("Yeti".into());
        merge_into_local(&mut local, &[peer], &mut sl, &BTreeMap::new(), &scope);
        assert_eq!(sl.general.vocabulary, vec!["LocalOnly"]);
        assert_eq!(sl.snippets.len(), 1);
        assert_eq!(sl.general.microphone.as_deref(), Some("Yeti"));
    }
}
