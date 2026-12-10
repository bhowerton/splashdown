//! Settings → Sync: folder-backed, zero-server sync across the user's own
//! computers via iCloud Drive, Dropbox, Google Drive, OneDrive, or any synced
//! folder.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncSettings {
    /// Sync folder on this machine (e.g. `~/Dropbox/Splashdown Sync`).
    /// Unset means sync is off.
    pub folder: Option<PathBuf>,
    /// Stable identifier for this computer's file inside `devices/`.
    pub device_id: Option<String>,
    /// Sync dictionary words, learned/forgotten words, and misheard hints.
    /// Unset means on.
    pub vocabulary: Option<bool>,
    /// Sync snippets and find-and-replace rules. Unset means on.
    pub snippets: Option<bool>,
    /// Sync presets and transforms. Unset means on.
    pub presets: Option<bool>,
    /// Sync distilled writing-style descriptions (never raw drafts). Unset means on.
    pub style: Option<bool>,
}

impl SyncSettings {
    pub fn enabled(&self) -> bool {
        self.folder
            .as_ref()
            .is_some_and(|p| !p.as_os_str().is_empty())
    }

    pub fn vocabulary(&self) -> bool {
        self.vocabulary.unwrap_or(true)
    }

    pub fn snippets(&self) -> bool {
        self.snippets.unwrap_or(true)
    }

    pub fn presets(&self) -> bool {
        self.presets.unwrap_or(true)
    }

    pub fn style(&self) -> bool {
        self.style.unwrap_or(true)
    }
}
