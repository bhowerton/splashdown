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
    /// Order is part of a replacement pipeline. Older snapshots lack this field.
    pub replacement_order: Option<Entry<Vec<String>>>,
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

/// Replacement is destructive. Require the same devices seen in the preview
/// and at least one live item in the categories selected for this join.
pub fn validate_replacement(
    peers: &[DeviceSnapshot],
    expected: &[String],
    scope: &SyncSettings,
) -> Result<(), String> {
    let ids: HashSet<_> = peers.iter().map(|p| &p.device_id).collect();
    if ids.is_empty()
        || ids.len() != peers.len()
        || ids.len() != expected.len()
        || !expected.iter().all(|id| ids.contains(id))
    {
        return Err("The synced computers changed. Choose the folder again to review them.".into());
    }
    let summary = summarize(peers);
    if (scope.vocabulary() && summary.words > 0)
        || (scope.snippets() && summary.snippets + summary.replacements > 0)
        || (scope.presets() && summary.presets + summary.transforms > 0)
        || (scope.style() && summary.styles > 0)
    {
        Ok(())
    } else {
        Err("No synced items are available for the selected categories. Merge instead.".into())
    }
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
    // Regexes are case sensitive. Whitespace can be significant in both modes.
    if r.regex {
        format!("re\0{}", r.find)
    } else {
        format!("lit\0{}", r.find.to_lowercase())
    }
}

impl DeviceSnapshot {
    /// Remove local-only fields even when reading old snapshots.
    pub fn sanitize(&mut self, scope: &SyncSettings) -> bool {
        let mut changed = false;
        if !scope.vocabulary() {
            changed |= !self.vocabulary.is_empty()
                || !self.learned_words.is_empty()
                || !self.forgotten_words.is_empty()
                || !self.misheard.is_empty();
            self.vocabulary.clear();
            self.learned_words.clear();
            self.forgotten_words.clear();
            self.misheard.clear();
        }
        if !scope.snippets() {
            changed |= !self.snippets.is_empty()
                || !self.replacements.is_empty()
                || self.replacement_order.is_some();
            self.snippets.clear();
            self.replacements.clear();
            self.replacement_order = None;
        }
        if !scope.style() {
            changed |= !self.style_profiles.is_empty();
            self.style_profiles.clear();
        }
        if !scope.presets() {
            changed |= !self.presets.is_empty() || !self.transforms.is_empty();
            self.presets.clear();
            self.transforms.clear();
        }
        for preset in self.presets.values_mut().filter_map(|e| e.value.as_mut()) {
            changed |= preset.shortcut.take().is_some();
        }
        for transform in self
            .transforms
            .values_mut()
            .filter_map(|e| e.value.as_mut())
        {
            changed |= transform.shortcut.take().is_some();
        }
        changed
    }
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
    let mut changed = local.sanitize(scope);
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
        let mut order = Vec::new();
        for r in &settings.replacements {
            if !r.find.is_empty() {
                let base = replacement_key(r);
                let mut key = base.clone();
                let mut index = 1;
                while replacements.contains_key(&key) {
                    index += 1;
                    key = format!("{base}\0{index}");
                }
                order.push(key.clone());
                replacements.insert(key, r.clone());
            }
        }
        if local
            .replacement_order
            .as_ref()
            .and_then(|e| e.value.as_ref())
            != Some(&order)
            && (!order.is_empty() || local.replacement_order.is_some())
        {
            local.replacement_order = Some(Entry::live(order, now_ms));
            changed = true;
        }
        changed |= diff_map(&mut local.replacements, replacements, now_ms);
    }

    if scope.presets() {
        // None on a fresh device means "no opinion". After customization it
        // means the user restored the built-ins, which must also sync.
        if settings.presets.is_some() || !local.presets.is_empty() {
            let map = settings
                .presets()
                .into_iter()
                .filter(|p| !p.id.trim().is_empty())
                .map(|mut p| {
                    p.shortcut = None;
                    (p.id.clone(), p)
                })
                .collect();
            changed |= diff_map(&mut local.presets, map, now_ms);
        }
        if settings.transforms.is_some() || !local.transforms.is_empty() {
            let map = settings
                .transforms()
                .into_iter()
                .filter(|t| !t.id.trim().is_empty())
                .map(|mut t| {
                    t.shortcut = None;
                    (t.id.clone(), t)
                })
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
    local.sanitize(scope);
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
    let order = all
        .iter()
        .filter_map(|s| s.replacement_order.as_ref().map(|o| (o, &s.device_id)))
        .max_by_key(|(o, id)| (o.updated_at, *id))
        .map(|(o, _)| o.clone());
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
        // Index canonical spellings once. A vocabulary and its correction
        // list can both contain thousands of entries.
        let canonical: BTreeMap<_, _> = vocab.iter().map(|w| (word_key(w), w)).collect();
        learned.retain(|w| canonical.contains_key(&word_key(w)));

        let mut misheard = BTreeMap::new();
        for (k, entry) in &merged_misheard {
            if !entry.deleted
                && let Some(vals) = &entry.value
                && let Some(&canonical) = canonical.get(k)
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
        let mut remaining = merged_replacements.clone();
        let mut replacements = Vec::new();
        if let Some(keys) = order.as_ref().and_then(|entry| entry.value.as_ref()) {
            for key in keys {
                if let Some(e) = remaining.remove(key)
                    && !e.deleted
                    && let Some(rule) = e.value
                {
                    replacements.push(rule);
                }
            }
        }
        replacements.extend(live_values(&remaining));
        local.replacement_order = order;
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
            let existing = settings.presets();
            for old in &existing {
                if let Some(mut item) = by_id.remove(&old.id) {
                    item.shortcut = old.shortcut.clone();
                    ordered.push(item);
                }
            }
            for mut item in by_id.into_values() {
                item.shortcut = None;
                ordered.push(item);
            }
            if ordered != existing {
                settings.presets = Some(ordered);
            }
        }
        let transforms = live_values(&merged_transforms);
        if !transforms.is_empty() || !merged_transforms.is_empty() {
            let mut ordered = Vec::with_capacity(transforms.len());
            let mut by_id: BTreeMap<String, Transform> =
                transforms.into_iter().map(|t| (t.id.clone(), t)).collect();
            let existing = settings.transforms();
            for old in &existing {
                if let Some(mut item) = by_id.remove(&old.id) {
                    item.shortcut = old.shortcut.clone();
                    ordered.push(item);
                }
            }
            for mut item in by_id.into_values() {
                item.shortcut = None;
                ordered.push(item);
            }
            if ordered != existing {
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

    local.sanitize(scope);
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
    #[ignore = "release benchmark, run with --ignored --nocapture"]
    fn benchmark_large_dictionary_merge() {
        let scope = SyncSettings::default();
        let mut s = Settings::default();
        for i in 0..10_000 {
            let word = format!("Term{i:05}");
            s.general.vocabulary.push(word.clone());
            s.general.learned_words.push(word.clone());
            s.general.misheard.insert(word, vec![format!("term {i}")]);
        }
        let styles = BTreeMap::new();
        let mut a = device("a", "macos");
        record_local(&mut a, &s, &styles, &scope, 1);
        let mut samples = vec![];
        for _ in 0..11 {
            let mut b = device("b", "windows");
            let mut settings = Settings::default();
            let start = std::time::Instant::now();
            merge_into_local(
                &mut b,
                std::slice::from_ref(&a),
                &mut settings,
                &styles,
                &scope,
            );
            samples.push(start.elapsed());
            assert_eq!(settings.general.misheard.len(), 10_000);
            assert_eq!(settings.general.learned_words.len(), 10_000);
        }
        samples.sort();
        println!(
            "10,000 words, corrections and learned entries, median {:?}",
            samples[5]
        );
    }

    #[test]
    fn replacement_requires_the_previewed_devices_and_live_data() {
        let scope = SyncSettings::default();
        let ids = vec!["mac".into()];
        let mut peer = device("mac", "macos");
        assert!(validate_replacement(&[], &ids, &scope).is_err());
        assert!(validate_replacement(std::slice::from_ref(&peer), &ids, &scope).is_err());
        peer.vocabulary
            .insert("word".into(), Entry::live("word".into(), 1));
        assert!(validate_replacement(std::slice::from_ref(&peer), &ids, &scope).is_ok());
        assert!(validate_replacement(&[peer], &["other".into()], &scope).is_err());
    }

    #[test]
    fn replacements_preserve_order_duplicates_case_and_spaces() {
        let mut a = device("a", "macos");
        let mut b = device("b", "windows");
        let scope = SyncSettings::default();
        let mut s = Settings::default();
        for find in ["zulu", "alpha", "ABC", "abc", "abc", " abc "] {
            s.replacements.push(Replacement {
                find: find.into(),
                replace: "ok".into(),
                regex: true,
            });
        }
        let styles = BTreeMap::new();
        record_local(&mut a, &s, &styles, &scope, 10);
        let mut dest = Settings::default();
        merge_into_local(&mut b, &[a], &mut dest, &styles, &scope);
        assert_eq!(dest.replacements, s.replacements);
        assert!(!record_local(&mut b, &dest, &styles, &scope, 20));
    }

    #[test]
    fn shortcuts_never_leave_the_machine_and_disabled_categories_are_removed() {
        let mut a = device("a", "macos");
        let mut b = device("b", "windows");
        let mut s = Settings {
            transforms: Some(vec![Transform {
                id: "t".into(),
                shortcut: Some("local".into()),
                ..Default::default()
            }]),
            presets: Some(vec![Preset {
                id: "p".into(),
                shortcut: Some("local".into()),
                ..Default::default()
            }]),
            ..Default::default()
        };
        s.general.vocabulary.push("example".into());
        let styles = BTreeMap::new();
        let mut scope = SyncSettings::default();
        record_local(&mut a, &s, &styles, &scope, 1);
        assert!(a.transforms["t"].value.as_ref().unwrap().shortcut.is_none());
        assert!(a.presets["p"].value.as_ref().unwrap().shortcut.is_none());
        a.transforms
            .get_mut("t")
            .unwrap()
            .value
            .as_mut()
            .unwrap()
            .shortcut = Some("legacy".into());
        merge_into_local(&mut b, &[a], &mut s, &styles, &scope);
        assert_eq!(s.transforms()[0].shortcut.as_deref(), Some("local"));
        assert_eq!(s.presets()[0].shortcut.as_deref(), Some("local"));
        scope.vocabulary = Some(false);
        scope.presets = Some(false);
        assert!(record_local(&mut b, &s, &styles, &scope, 2));
        assert!(!record_local(&mut b, &s, &styles, &scope, 3));
        assert!(b.transforms.is_empty() && b.presets.is_empty() && b.vocabulary.is_empty());
    }

    #[test]
    fn last_deletion_and_reset_do_not_resurrect_custom_transforms() {
        let mut a = device("a", "macos");
        let mut b = device("b", "windows");
        let mut s = Settings {
            transforms: Some(vec![Transform {
                id: "t".into(),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let mut dest = Settings::default();
        let scope = SyncSettings::default();
        let styles = BTreeMap::new();
        for (i, value) in [s.transforms.clone(), Some(vec![]), None]
            .into_iter()
            .enumerate()
        {
            s.transforms = value;
            record_local(&mut a, &s, &styles, &scope, 10 + i as u64);
            merge_into_local(&mut b, std::slice::from_ref(&a), &mut dest, &styles, &scope);
            assert_eq!(dest.transforms().len(), s.transforms().len());
            assert!(!record_local(&mut b, &dest, &styles, &scope, 50));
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
