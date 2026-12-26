//! Configuration file, secrets and on-disk locations.

pub mod import;
pub mod managed;
mod presets;
mod secrets;
mod settings;
pub mod shared;
pub mod sync;
mod transforms;

pub use presets::{
    AppContext, AppRule, CleanupLevel, DEFAULT_PRESET_ID, InsertMode, Preset, PresetModel, Tone,
    WORD_FOR_WORD_ID, builtin_presets, match_preset, preset_from_file, preset_to_file, style_kind,
    translate_instruction,
};
pub use secrets::{
    KeyName, KeySource, Secrets, delete_key, key_source, migrate_legacy_keys, store_key,
};
pub use settings::{
    ActionSettings, AiChoice, AiProvider, AiSettings, Before, Budget, CaptureTo, Covers,
    DEFAULT_SOUND_VOLUME, Day, Destination, GeneralSettings, Hook, HookEvent, HookTarget,
    HotkeySettings, LOCAL_FAST_MS, LOCAL_SLOW_MS, LoadError, MOST_TRANSLATE_TARGETS,
    MeetingSummary, MyAction, MyActionKind, NotesSettings, OtherAudio, PutIn,
    READY_MADE_INSTRUCTIONS, Replacement, ResolveError, Schedule, SearchEngine, Settings,
    Situation, SpeechChoice, SpeechProvider, SpeechSettings, SyncSettings, TEXT_SLOT,
    WatchedFolder, defaults, is_local_url, is_ready_made, replacement_problem,
};
pub use transforms::{
    NOTHING_TO_DO, Place, Transform, builtin_transforms, is_nothing_to_do, tidy_answer,
};

use std::path::PathBuf;

const APP_DIR: &str = "Splashdown";
/// The folder name before the app was renamed to Splashdown.
const LEGACY_APP_DIR: &str = "just-say-it";

/// Where Splashdown keeps its files on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `config.toml` and `history.jsonl`.
    pub config_dir: PathBuf,
    /// Downloaded models: speech, the built-in text model, voices.
    pub models_dir: PathBuf,
    pub logs_dir: PathBuf,
}

impl Paths {
    /// Resolves the per-user locations, or `None` if the home directory
    /// can't be determined.
    pub fn resolve() -> Option<Self> {
        Self::for_app(APP_DIR)
    }

    fn for_app(app_dir: &str) -> Option<Self> {
        let base = directories::BaseDirs::new()?;

        // macOS: ~/Library/Application Support, ~/Library/Application Support/.../models, ~/Library/Logs
        // Windows: %APPDATA%, %LOCALAPPDATA%\Splashdown\models, %LOCALAPPDATA%\Splashdown\logs
        let config_dir = base.config_dir().join(app_dir);
        let models_dir = base.data_local_dir().join(app_dir).join("models");
        let logs_dir = if cfg!(target_os = "macos") {
            base.home_dir().join("Library/Logs").join(app_dir)
        } else {
            base.data_local_dir().join(app_dir).join("logs")
        };

        Some(Self {
            config_dir,
            models_dir,
            logs_dir,
        })
    }

    /// Moves files from earlier locations to today's folders:
    /// - settings, logs, and models saved under the app's former name (`just-say-it`)
    /// - macOS models previously kept under `~/Library/Caches/Splashdown/models`
    ///   (which macOS can purge under storage pressure) into
    ///   `~/Library/Application Support/Splashdown/models`.
    ///
    /// A folder moves only while the destination doesn't exist (or is empty), so
    /// this runs once and never overwrites existing data. Returns the destination
    /// folders that were populated.
    pub fn migrate_legacy(&self) -> Vec<PathBuf> {
        let Some(base) = directories::BaseDirs::new() else {
            return Vec::new();
        };
        let mut moves = Vec::new();
        if let Some(old) = Self::for_app(LEGACY_APP_DIR) {
            moves.push((old.config_dir, self.config_dir.clone()));
            moves.push((old.logs_dir, self.logs_dir.clone()));
        }
        // Prefer Splashdown's previous cache location over the even older
        // `just-say-it` cache location if both somehow exist.
        let prev_cache_models = base.cache_dir().join(APP_DIR).join("models");
        if prev_cache_models != self.models_dir {
            moves.push((prev_cache_models, self.models_dir.clone()));
        }
        let legacy_cache_models = base.cache_dir().join(LEGACY_APP_DIR).join("models");
        if legacy_cache_models != self.models_dir {
            moves.push((legacy_cache_models, self.models_dir.clone()));
        }
        move_folders(&moves)
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// What cloud providers have cost, per day and month.
    pub fn spend_file(&self) -> PathBuf {
        self.config_dir.join("spend.json")
    }

    pub fn history_file(&self) -> PathBuf {
        self.config_dir.join("history.jsonl")
    }

    /// What an update that installed itself was from and to, so the next
    /// launch can say so.
    pub fn updated_file(&self) -> PathBuf {
        self.config_dir.join("updated.json")
    }

    /// Where the mini bar was last dragged to.
    pub fn mini_bar_file(&self) -> PathBuf {
        self.config_dir.join("mini-bar.json")
    }

    /// The running app's control socket (macOS), which `splashdown-cli` and
    /// `splashdown-mcp` talk to. Windows uses a named pipe instead.
    pub fn control_socket(&self) -> PathBuf {
        self.config_dir.join("control.sock")
    }
}

/// True when `path` is an existing directory with no entries.
fn is_empty_dir(path: &std::path::Path) -> bool {
    path.is_dir()
        && std::fs::read_dir(path)
            .ok()
            .and_then(|mut it| it.next())
            .is_none()
}

/// Renames each `from` to `to` when `from` exists and `to` doesn't (or is an
/// empty directory), then removes `from`'s parent if it became empty.
fn move_folders(moves: &[(PathBuf, PathBuf)]) -> Vec<PathBuf> {
    let mut moved = Vec::new();
    for (from, to) in moves {
        if !from.is_dir() {
            continue;
        }
        if to.exists() {
            if !is_empty_dir(to) {
                continue;
            }
            if std::fs::remove_dir(to).is_err() {
                continue;
            }
        }
        if to
            .parent()
            .is_none_or(|p| std::fs::create_dir_all(p).is_ok())
            && std::fs::rename(from, to).is_ok()
        {
            if let Some(parent) = from.parent()
                && Some(parent) != to.parent()
            {
                let _ = std::fs::remove_dir(parent);
            }
            moved.push(to.clone());
        }
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_folders_move_once() {
        let root = std::env::temp_dir().join(format!("splashdown-migrate-{}", std::process::id()));
        let old = root.join("old");
        let new = root.join("nested/new");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("config.toml"), "x").unwrap();

        let moved = move_folders(&[(old.clone(), new.clone())]);
        assert_eq!(moved, vec![new.clone()]);
        assert!(new.join("config.toml").exists() && !old.exists());

        // An existing non-empty new folder is never overwritten.
        std::fs::create_dir_all(&old).unwrap();
        assert!(move_folders(&[(old.clone(), new.clone())]).is_empty());
        assert!(old.exists());

        // An empty destination directory is replaced, and the now-empty old
        // parent folder is cleaned up.
        let old_cache = root.join("Caches/Splashdown/models");
        let new_models = root.join("AppSupport/Splashdown/models");
        std::fs::create_dir_all(&old_cache).unwrap();
        std::fs::write(old_cache.join("m.gguf"), "weights").unwrap();
        std::fs::create_dir_all(&new_models).unwrap();
        let moved = move_folders(&[(old_cache.clone(), new_models.clone())]);
        assert_eq!(moved, vec![new_models.clone()]);
        assert!(new_models.join("m.gguf").exists());
        assert!(!old_cache.exists());
        assert!(!root.join("Caches/Splashdown").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resolves_app_specific_dirs() {
        let paths = Paths::resolve().expect("home dir");
        for dir in [&paths.config_dir, &paths.models_dir, &paths.logs_dir] {
            assert!(
                dir.components().any(|c| c.as_os_str() == APP_DIR),
                "{dir:?} should contain {APP_DIR}"
            );
        }
        #[cfg(target_os = "macos")]
        assert!(
            paths.models_dir.starts_with(&paths.config_dir),
            "macOS models should live in Application Support, got {:?}",
            paths.models_dir
        );
        assert!(paths.config_file().ends_with("config.toml"));
    }
}
