//! API keys. Stored in the OS keychain (macOS Keychain, Windows Credential
//! Manager). Environment variables override the keychain, which keeps
//! development and the CLI working with a `.env.local` file.

use serde::{Deserialize, Serialize};

const KEYCHAIN_SERVICE: &str = "Splashdown";
/// The keychain service before the app was renamed to Splashdown.
const LEGACY_KEYCHAIN_SERVICE: &str = "just-say-it";

/// Which key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyName {
    Openai,
    Openrouter,
    /// Claude, for the AI pass only (Anthropic has no speech-to-text).
    Anthropic,
    /// Optional key for a custom OpenAI-compatible server (the AI step).
    Custom,
    /// Groq: speech-to-text (Whisper) and the AI step.
    Groq,
    /// Google's Gemini API: speech-to-text and the AI step.
    Gemini,
    /// Optional key for a custom OpenAI-compatible speech-to-text server.
    CustomSpeech,
}

impl KeyName {
    pub const ALL: [KeyName; 7] = [
        KeyName::Openai,
        KeyName::Openrouter,
        KeyName::Anthropic,
        KeyName::Groq,
        KeyName::Gemini,
        KeyName::Custom,
        KeyName::CustomSpeech,
    ];

    /// The service a pasted key is from, told by how it starts: each of
    /// these prefixes is the provider's own. `None` when it isn't one of
    /// them (a custom server's key, or a format we don't know).
    pub fn recognize(key: &str) -> Option<KeyName> {
        let key = key.trim();
        Some(if key.starts_with("sk-or-") {
            KeyName::Openrouter
        } else if key.starts_with("sk-ant-") {
            KeyName::Anthropic
        } else if key.starts_with("gsk_") {
            KeyName::Groq
        } else if key.starts_with("AIza") {
            KeyName::Gemini
        } else if key.starts_with("sk-") {
            KeyName::Openai
        } else {
            return None;
        })
    }

    /// The cloud services a key is for, as opposed to a custom server's.
    pub fn is_service(self) -> bool {
        !matches!(self, KeyName::Custom | KeyName::CustomSpeech)
    }

    pub fn env_var(self) -> &'static str {
        match self {
            KeyName::Openai => "OPENAI_API_KEY",
            KeyName::Openrouter => "OPENROUTER_API_KEY",
            KeyName::Anthropic => "ANTHROPIC_API_KEY",
            KeyName::Custom => "SPLASHDOWN_CUSTOM_API_KEY",
            KeyName::Groq => "GROQ_API_KEY",
            KeyName::Gemini => "GEMINI_API_KEY",
            KeyName::CustomSpeech => "SPLASHDOWN_CUSTOM_SPEECH_API_KEY",
        }
    }

    fn account(self) -> &'static str {
        match self {
            KeyName::Openai => "openai",
            KeyName::Openrouter => "openrouter",
            KeyName::Anthropic => "anthropic",
            KeyName::Custom => "custom",
            KeyName::Groq => "groq",
            KeyName::Gemini => "gemini",
            KeyName::CustomSpeech => "custom-speech",
        }
    }
}

/// Where a key came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeySource {
    Environment,
    Keychain,
}

#[derive(Clone, Default)]
pub struct Secrets {
    pub openai: Option<String>,
    pub openrouter: Option<String>,
    pub anthropic: Option<String>,
    pub custom: Option<String>,
    pub groq: Option<String>,
    pub gemini: Option<String>,
    pub custom_speech: Option<String>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mark = |k: &Option<String>| if k.is_some() { "set" } else { "unset" };
        f.debug_struct("Secrets")
            .field("openai", &mark(&self.openai))
            .field("openrouter", &mark(&self.openrouter))
            .field("anthropic", &mark(&self.anthropic))
            .field("custom", &mark(&self.custom))
            .field("groq", &mark(&self.groq))
            .field("gemini", &mark(&self.gemini))
            .field("custom_speech", &mark(&self.custom_speech))
            .finish()
    }
}

impl Secrets {
    /// Keys from environment variables only (`OPENAI_API_KEY`,
    /// `OPENROUTER_API_KEY` and the others in `KeyName::env_var`).
    pub fn from_env() -> Self {
        let mut s = Self::default();
        for name in KeyName::ALL {
            *s.slot(name) = env_key(name);
        }
        s
    }

    /// Environment variables, falling back to the keychain.
    pub fn load() -> Self {
        let mut s = Self::from_env();
        for name in KeyName::ALL {
            let slot = s.slot(name);
            if slot.is_none() {
                *slot = keychain_key(name);
            }
        }
        s
    }

    pub fn get(&self, name: KeyName) -> Option<&str> {
        match name {
            KeyName::Openai => self.openai.as_deref(),
            KeyName::Openrouter => self.openrouter.as_deref(),
            KeyName::Anthropic => self.anthropic.as_deref(),
            KeyName::Custom => self.custom.as_deref(),
            KeyName::Groq => self.groq.as_deref(),
            KeyName::Gemini => self.gemini.as_deref(),
            KeyName::CustomSpeech => self.custom_speech.as_deref(),
        }
    }

    fn slot(&mut self, name: KeyName) -> &mut Option<String> {
        match name {
            KeyName::Openai => &mut self.openai,
            KeyName::Openrouter => &mut self.openrouter,
            KeyName::Anthropic => &mut self.anthropic,
            KeyName::Custom => &mut self.custom,
            KeyName::Groq => &mut self.groq,
            KeyName::Gemini => &mut self.gemini,
            KeyName::CustomSpeech => &mut self.custom_speech,
        }
    }
}

/// Where the key in effect comes from, if any.
pub fn key_source(name: KeyName) -> Option<KeySource> {
    if env_key(name).is_some() {
        Some(KeySource::Environment)
    } else if keychain_key(name).is_some() {
        Some(KeySource::Keychain)
    } else {
        None
    }
}

/// Saves a key to the keychain. A blank value deletes any existing entry.
pub fn store_key(name: KeyName, value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return delete_key(name);
    }
    entry(name)?
        .set_password(trimmed)
        .map_err(|e| e.to_string())
}

/// Removes a key from the keychain. Removing a key that isn't there is fine.
pub fn delete_key(name: KeyName) -> Result<(), String> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Moves keys saved under the app's former name to today's keychain
/// entries (only where none is saved yet). Returns how many moved.
pub fn migrate_legacy_keys() -> usize {
    KeyName::ALL
        .into_iter()
        .filter(|&name| keychain_key(name).is_none())
        .filter(|&name| {
            let Ok(old) = keyring::Entry::new(LEGACY_KEYCHAIN_SERVICE, name.account()) else {
                return false;
            };
            let Ok(key) = old.get_password() else {
                return false;
            };
            let stored = store_key(name, &key).is_ok();
            if stored {
                let _ = old.delete_credential();
            }
            stored
        })
        .count()
}

fn entry(name: KeyName) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYCHAIN_SERVICE, name.account()).map_err(|e| e.to_string())
}

fn env_key(name: KeyName) -> Option<String> {
    std::env::var(name.env_var())
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn keychain_key(name: KeyName) -> Option<String> {
    let entry = match entry(name) {
        Ok(e) => e,
        Err(e) => {
            tracing::warn!("keychain entry for {} failed: {e}", name.account());
            return None;
        }
    };
    match entry.get_password() {
        Ok(v) => {
            let trimmed = v.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        }
        Err(keyring::Error::NoEntry) => None,
        Err(e) => {
            tracing::warn!("keychain read for {} failed: {e}", name.account());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_never_shows_keys() {
        let s = Secrets {
            openai: Some("sk-very-secret".into()),
            openrouter: None,
            anthropic: None,
            custom: Some("another-secret".into()),
            ..Secrets::default()
        };
        let shown = format!("{s:?}");
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("openai: \"set\""));
        assert!(shown.contains("openrouter: \"unset\""));
    }

    #[test]
    fn keys_are_recognized_by_their_prefix() {
        assert_eq!(
            KeyName::recognize("sk-or-v1-abc"),
            Some(KeyName::Openrouter)
        );
        assert_eq!(
            KeyName::recognize(" sk-ant-api03-x"),
            Some(KeyName::Anthropic)
        );
        assert_eq!(KeyName::recognize("gsk_abc"), Some(KeyName::Groq));
        assert_eq!(KeyName::recognize("AIzaSyabc"), Some(KeyName::Gemini));
        assert_eq!(KeyName::recognize("sk-proj-abc"), Some(KeyName::Openai));
        assert_eq!(KeyName::recognize("sk-abc"), Some(KeyName::Openai));
        assert_eq!(KeyName::recognize("lm-studio"), None);
    }

    #[test]
    fn each_key_has_its_own_slot_and_names() {
        let mut s = Secrets::default();
        for (i, name) in KeyName::ALL.into_iter().enumerate() {
            *s.slot(name) = Some(i.to_string());
        }
        for (i, name) in KeyName::ALL.into_iter().enumerate() {
            assert_eq!(s.get(name), Some(i.to_string().as_str()));
        }
        let vars: std::collections::HashSet<_> = KeyName::ALL.map(KeyName::env_var).into();
        let accounts: std::collections::HashSet<_> = KeyName::ALL.map(KeyName::account).into();
        assert_eq!(vars.len(), KeyName::ALL.len());
        assert_eq!(accounts.len(), KeyName::ALL.len());
    }
}
