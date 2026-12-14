//! Downloadable local models: speech models run by
//! transcribe.cpp, and the built-in text models run by llama.cpp. Both are
//! GGUF files fetched from Hugging Face when the user asks, never bundled.
//! Downloading doesn't need the `local-speech` feature, so the app can fetch
//! a model before loading it.

use std::path::{Path, PathBuf};

use splashdown_core::ProviderError;

use crate::download::*;
pub use crate::download::{in_use, rename_patiently};

/// Catalog files in the managed directory have pinned digests. A custom
/// GGUF outside that directory may legitimately have the same filename.
pub(crate) fn verify_managed(path: &Path) -> Result<(), ProviderError> {
    let Some(dir) = splashdown_config::Paths::resolve().map(|p| p.models_dir) else {
        return Ok(());
    };
    if path.parent() != Some(dir.as_path()) {
        return Ok(());
    }
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    let hashes = SpeechModel::ALL
        .into_iter()
        .map(|m| (m.file_name(), m.sha256()))
        .chain(
            LocalModel::ALL
                .into_iter()
                .map(|m| (m.file_name(), m.sha256())),
        )
        .chain([
            (Diarizer::FILE, Diarizer::SHA256),
            (Embedder::FILE, Embedder::SHA256),
            (VoiceModel::FILE, VoiceModel::SHA256),
        ]);
    for (file, sha) in hashes {
        if name == file {
            return verify_existing(path, sha);
        }
    }
    Ok(())
}

/// Local speech-to-text models, run by transcribe.cpp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeechModel {
    /// NVIDIA Nemotron streaming, English: transcribes while you speak, so
    /// the text is ready moments after you stop.
    NemotronEn,
    /// NVIDIA Nemotron 3.5 streaming: the same, in 32 languages. The default.
    Nemotron,
    /// NVIDIA Parakeet TDT v2, English, transcribed when you stop.
    ParakeetV2,
    /// NVIDIA Parakeet TDT v3, 25 European languages.
    ParakeetV3,
    /// OpenAI Whisper base.en: small and English-only.
    WhisperBaseEn,
    /// OpenAI Whisper small.en.
    WhisperSmallEn,
    /// OpenAI Whisper large-v3-turbo, 4-bit: about 100 languages.
    WhisperTurbo,
    /// Cohere Transcribe 2 Nano (450M), 8-bit: 14 languages, transcribed
    /// when you stop.
    CohereNano,
    /// Cohere Transcribe 2 (2B), 4-bit: the same 14 languages, the most
    /// accurate here, and the largest.
    Cohere,
}

impl SpeechModel {
    /// In order of preference, so the default comes first.
    pub const ALL: [SpeechModel; 9] = [
        SpeechModel::Nemotron,
        SpeechModel::NemotronEn,
        SpeechModel::ParakeetV2,
        SpeechModel::ParakeetV3,
        SpeechModel::WhisperBaseEn,
        SpeechModel::WhisperSmallEn,
        SpeechModel::WhisperTurbo,
        SpeechModel::CohereNano,
        SpeechModel::Cohere,
    ];

    pub fn id(self) -> &'static str {
        match self {
            SpeechModel::NemotronEn => "nemotron-en",
            SpeechModel::Nemotron => "nemotron",
            SpeechModel::ParakeetV2 => "parakeet-v2",
            SpeechModel::ParakeetV3 => "parakeet-v3",
            SpeechModel::WhisperBaseEn => "base.en",
            SpeechModel::WhisperSmallEn => "small.en",
            SpeechModel::WhisperTurbo => "large-v3-turbo",
            SpeechModel::CohereNano => "cohere-2-nano",
            SpeechModel::Cohere => "cohere-2",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        // The whisper.cpp-era id of the turbo model.
        let id = if id == "large-v3-turbo-q5_0" {
            "large-v3-turbo"
        } else {
            id
        };
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    /// The model's Hugging Face repo, pinned commit revision, file, and SHA-256 digest.
    fn source(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            SpeechModel::NemotronEn => (
                "nemotron-speech-streaming-en-0.6b",
                "7df420cc3fb915a3b334560dac712af44fc41ef5",
                "nemotron-speech-streaming-en-0.6b-Q4_K_M.gguf",
                "dc959ca31499b114e395c44eb4f0778968f20e5cfb03305a08a39925b2da8e1e",
            ),
            SpeechModel::Nemotron => (
                "nemotron-3.5-asr-streaming-0.6b",
                "53ce288f69326b415aeef030cfcb02a08a8096dd",
                "nemotron-3.5-asr-streaming-0.6b-Q4_K_M.gguf",
                "41c99fa5fb6f3d35f68e79adc3e755eca2232a8d921178bd647b71194792b8fd",
            ),
            SpeechModel::ParakeetV2 => (
                "parakeet-tdt-0.6b-v2",
                "58239cf6d0ecb0af921e7936c1e5e0a8dba91dbb",
                "parakeet-tdt-0.6b-v2-Q4_K_M.gguf",
                "4853f9653f641d376e6f7de65d73c7a34a73677704a606727bf51acc83f999f3",
            ),
            SpeechModel::ParakeetV3 => (
                "parakeet-tdt-0.6b-v3",
                "d8d8c32cb2017c57e5307767343e97870f8a7f53",
                "parakeet-tdt-0.6b-v3-Q4_K_M.gguf",
                "b68557be1e3c40207fd7c4bd9d63f1d3316b963f15325bfb0cc16a8bb0ffd181",
            ),
            SpeechModel::WhisperBaseEn => (
                "whisper-base.en",
                "0dd374130837de419035c77d76440aad61ca135c",
                "whisper-base.en-Q8_0.gguf",
                "3b46ca40bccbf7609c68d88a36d96077a04ca7c87f2060ede06f129fac3e7652",
            ),
            SpeechModel::WhisperSmallEn => (
                "whisper-small.en",
                "ab86448a84fcc15a96a9a2216d93a8dac8427da3",
                "whisper-small.en-Q8_0.gguf",
                "9614e6b7fda2d26018e4f268aece8ca25a83296ea0b534169a585b740bfd71ef",
            ),
            SpeechModel::WhisperTurbo => (
                "whisper-large-v3-turbo",
                "18ada752005f5fddef499256f9a458d0b37a203a",
                "whisper-large-v3-turbo-Q5_K_M.gguf",
                "06fc9923c09fb3ae878ea12c34d1be3ed18fad039ab14b4b045c7b6c40af56b2",
            ),
            // The 8-bit Nano is quicker on a CPU than its 4-bit file; the
            // 4-bit 2B scores the same as its 8-bit one at 60% of the size.
            SpeechModel::CohereNano => (
                "cohere-transcribe-2.0-nano",
                "e964315c3683c5c767418452ccce0819f455ac11",
                "cohere-transcribe-2.0-nano-Q8_0.gguf",
                "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89",
            ),
            SpeechModel::Cohere => (
                "cohere-transcribe-2.0",
                "c5ee570b152bafdede71a08da15a10526d889209",
                "cohere-transcribe-2.0-Q4_K_M.gguf",
                "27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890",
            ),
        }
    }

    pub fn file_name(self) -> &'static str {
        self.source().2
    }

    pub fn sha256(self) -> &'static str {
        self.source().3
    }

    pub fn url(self) -> String {
        let (repo, revision, file, _) = self.source();
        format!("https://huggingface.co/handy-computer/{repo}-gguf/resolve/{revision}/{file}")
    }

    /// Approximate download size in MB, for UI.
    pub fn approx_mb(self) -> u32 {
        match self {
            SpeechModel::NemotronEn | SpeechModel::ParakeetV2 => 475,
            SpeechModel::Nemotron => 495,
            SpeechModel::ParakeetV3 => 485,
            SpeechModel::WhisperBaseEn => 84,
            SpeechModel::WhisperSmallEn => 269,
            SpeechModel::WhisperTurbo => 619,
            SpeechModel::CohereNano => 528,
            SpeechModel::Cohere => 1405,
        }
    }

    /// Only understands English.
    pub fn english_only(self) -> bool {
        matches!(
            self,
            SpeechModel::NemotronEn
                | SpeechModel::ParakeetV2
                | SpeechModel::WhisperBaseEn
                | SpeechModel::WhisperSmallEn
        )
    }

    /// Transcribes while the user speaks.
    pub fn streams(self) -> bool {
        matches!(self, SpeechModel::NemotronEn | SpeechModel::Nemotron)
    }

    /// What loading needs to know before the file is read: streaming
    /// models stay on the CPU, where each small piece is quickest.
    #[cfg(feature = "local-speech")]
    pub fn profile(self) -> crate::SpeechProfile {
        crate::SpeechProfile {
            cpu: self.streams(),
            english_only: self.english_only(),
            streams: self.streams(),
        }
    }

    /// A short description, for UI.
    pub fn label(self) -> &'static str {
        match self {
            SpeechModel::NemotronEn => "Nemotron · English · text as you speak",
            SpeechModel::Nemotron => "Nemotron 3.5 · 32 languages · text as you speak",
            SpeechModel::ParakeetV2 => "Parakeet v2 · English",
            SpeechModel::ParakeetV3 => "Parakeet v3 · 25 European languages",
            SpeechModel::WhisperBaseEn => "Whisper base · English · smallest",
            SpeechModel::WhisperSmallEn => "Whisper small · English",
            SpeechModel::WhisperTurbo => "Whisper large-v3-turbo · about 100 languages",
            SpeechModel::CohereNano => "Cohere Transcribe 2 Nano · 14 languages",
            SpeechModel::Cohere => "Cohere Transcribe 2 · 14 languages · larger",
        }
    }

    /// The model's license, which the app shows next to it.
    pub fn license(self) -> &'static str {
        match self {
            SpeechModel::NemotronEn => "NVIDIA Open Model License",
            SpeechModel::Nemotron => "OpenMDW-1.1",
            SpeechModel::ParakeetV2 | SpeechModel::ParakeetV3 => "CC-BY-4.0 (NVIDIA)",
            SpeechModel::WhisperBaseEn
            | SpeechModel::WhisperSmallEn
            | SpeechModel::WhisperTurbo => "MIT (OpenAI)",
            SpeechModel::CohereNano | SpeechModel::Cohere => "Apache-2.0 (Cohere)",
        }
    }

    pub fn path_in(self, models_dir: &Path) -> PathBuf {
        models_dir.join(self.file_name())
    }

    /// Whether the model is already downloaded to `models_dir`.
    pub fn is_downloaded(self, models_dir: &Path) -> bool {
        available(&self.path_in(models_dir), self.sha256())
    }

    /// Downloads the model into `models_dir`. `progress` receives
    /// `(downloaded_bytes, total_bytes)`.
    pub async fn download(
        self,
        models_dir: &Path,
        progress: impl FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, ProviderError> {
        download_verified(
            &self.url(),
            &self.path_in(models_dir),
            self.sha256(),
            progress,
        )
        .await
    }
}

/// Built-in local text models: GGUF files from Hugging Face, run by
/// llama.cpp (feature `llm-local`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalModel {
    /// Qwen3 4B Instruct (2507), 4-bit. Apache-2.0. ~2.5 GB.
    Qwen3_4B,
    /// The same Qwen3 4B, packed smaller (IQ3_XXS). ~1.7 GB, and about
    /// 2.6 GB of memory on the CPU: the most the eval gets from a computer
    /// with about 8 GB (74%, against 52–55% for Qwen3 1.7B, which uses as
    /// much memory there).
    Qwen3_4BCompact,
    /// Qwen3 1.7B, 4-bit, thinking off (by `splashdown-llm`). Apache-2.0.
    /// ~1.1 GB. Kept for those who chose it; the compact 4B does better.
    Qwen3_1_7B,
}

impl LocalModel {
    pub const ALL: [LocalModel; 3] = [
        LocalModel::Qwen3_4B,
        LocalModel::Qwen3_4BCompact,
        LocalModel::Qwen3_1_7B,
    ];

    pub fn id(self) -> &'static str {
        match self {
            LocalModel::Qwen3_4B => "qwen3-4b",
            LocalModel::Qwen3_4BCompact => "qwen3-4b-compact",
            LocalModel::Qwen3_1_7B => "qwen3-1.7b",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.id() == id)
    }

    pub fn file_name(self) -> &'static str {
        match self {
            LocalModel::Qwen3_4B => "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
            LocalModel::Qwen3_4BCompact => "Qwen3-4B-Instruct-2507-UD-IQ3_XXS.gguf",
            LocalModel::Qwen3_1_7B => "Qwen3-1.7B-Q4_K_M.gguf",
        }
    }

    pub fn sha256(self) -> &'static str {
        match self {
            LocalModel::Qwen3_4B => {
                "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597"
            }
            LocalModel::Qwen3_4BCompact => {
                "c886effc2f09e63bbf9419a8136fab49dba22a578c24885f63c5f483de75ad3e"
            }
            LocalModel::Qwen3_1_7B => {
                "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897"
            }
        }
    }

    pub fn url(self) -> String {
        let (repo, revision) = match self {
            LocalModel::Qwen3_4B | LocalModel::Qwen3_4BCompact => (
                "unsloth/Qwen3-4B-Instruct-2507-GGUF",
                "a06e946bb6b655725eafa393f4a9745d460374c9",
            ),
            LocalModel::Qwen3_1_7B => (
                "unsloth/Qwen3-1.7B-GGUF",
                "d7f544eead698dbd1f15126ef60b45a1e1933222",
            ),
        };
        format!(
            "https://huggingface.co/{repo}/resolve/{revision}/{}",
            self.file_name()
        )
    }

    pub fn path_in(self, models_dir: &Path) -> PathBuf {
        models_dir.join(self.file_name())
    }

    /// Approximate download size in MB, for UI.
    pub fn approx_mb(self) -> u32 {
        match self {
            LocalModel::Qwen3_4B => 2500,
            LocalModel::Qwen3_4BCompact => 1670,
            LocalModel::Qwen3_1_7B => 1100,
        }
    }

    /// Approximate memory while loaded, in MB, for UI (measured on a Mac;
    /// CPU-only runs use more).
    pub fn approx_ram_mb(self) -> u32 {
        match self {
            LocalModel::Qwen3_4B => 3000,
            LocalModel::Qwen3_4BCompact => 2300,
            LocalModel::Qwen3_1_7B => 1700,
        }
    }

    /// A short description, for UI.
    pub fn label(self) -> &'static str {
        match self {
            LocalModel::Qwen3_4B => "Qwen3 4B · best quality",
            LocalModel::Qwen3_4BCompact => "Qwen3 4B compact · for about 8 GB of memory",
            LocalModel::Qwen3_1_7B => "Qwen3 1.7B · smallest",
        }
    }

    pub fn is_downloaded(self, models_dir: &Path) -> bool {
        available(&self.path_in(models_dir), self.sha256())
    }

    pub async fn download(
        self,
        models_dir: &Path,
        progress: impl FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, ProviderError> {
        download_verified(
            &self.url(),
            &self.path_in(models_dir),
            self.sha256(),
            progress,
        )
        .await
    }
}

/// Downloads a catalog model (speech or local text) by id.
/// NVIDIA's streaming Sortformer: who spoke when, for up to four speakers.
/// Tells the other people on a meeting apart. NVIDIA Open Model License,
/// 8-bit, about 139 MB.
pub struct Diarizer;

impl Diarizer {
    pub const ID: &'static str = "sortformer";
    pub const FILE: &'static str = "diar_streaming_sortformer_4spk-v2.1-Q8_0.gguf";
    const REVISION: &'static str = "60ebab3ef7cae9869be0abcde13360347e96ba03";
    pub const SHA256: &'static str =
        "a5dacdc650790266c7a362e54e6bf51952015487edaa606c4e11632bc32442a9";
    /// Approximate download size in MB, for UI.
    pub const APPROX_MB: u32 = 139;

    pub fn url() -> String {
        format!(
            "https://huggingface.co/handy-computer/diar_streaming_sortformer_4spk-v2.1-gguf/resolve/{}/{}",
            Self::REVISION,
            Self::FILE
        )
    }

    pub fn path_in(models_dir: &Path) -> PathBuf {
        models_dir.join(Self::FILE)
    }

    pub fn is_downloaded(models_dir: &Path) -> bool {
        available(&Self::path_in(models_dir), Self::SHA256)
    }
}

/// Voiceprints of meeting speakers, to know someone again in a later
/// meeting: NVIDIA TitaNet-small (NeMo Toolkit license, Apache-2.0), as
/// sherpa-onnx exports it, about 38 MB.
pub struct VoiceModel;

impl VoiceModel {
    pub const ID: &'static str = "titanet-small";
    pub const FILE: &'static str = "nemo_en_titanet_small.onnx";
    pub const SHA256: &'static str =
        "ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e";
    /// Approximate download size in MB, for UI.
    pub const APPROX_MB: u32 = 38;

    pub fn url() -> String {
        format!(
            "https://github.com/k2-fsa/sherpa-onnx/releases/download/speaker-recongition-models/{}",
            Self::FILE
        )
    }

    pub fn path_in(models_dir: &Path) -> PathBuf {
        models_dir.join(Self::FILE)
    }

    pub fn is_downloaded(models_dir: &Path) -> bool {
        available(&Self::path_in(models_dir), Self::SHA256)
    }
}

/// Finds notes by what they mean rather than the words they use, for Ask.
/// Qwen3 Embedding 0.6B, 8-bit, run by `splashdown-llm`; over 100
/// languages. Apache-2.0, about 639 MB.
pub struct Embedder;

impl Embedder {
    pub const ID: &'static str = "qwen3-embedding";
    pub const FILE: &'static str = "Qwen3-Embedding-0.6B-Q8_0.gguf";
    const REVISION: &'static str = "370f27d7550e0def9b39c1f16d3fbaa13aa67728";
    pub const SHA256: &'static str =
        "06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439";
    /// Approximate download size in MB, for UI.
    pub const APPROX_MB: u32 = 639;

    pub fn url() -> String {
        format!(
            "https://huggingface.co/Qwen/Qwen3-Embedding-0.6B-GGUF/resolve/{}/{}",
            Self::REVISION,
            Self::FILE
        )
    }

    pub fn path_in(models_dir: &Path) -> PathBuf {
        models_dir.join(Self::FILE)
    }

    pub fn is_downloaded(models_dir: &Path) -> bool {
        available(&Self::path_in(models_dir), Self::SHA256)
    }
}

/// The natural reading voice: Gradium's Phonon 31M, English, run in
/// process by `ptts` (feature `natural-voice`). Apache-2.0, about 68 MB:
/// the weights (8-bit), the tokenizer, and the British and American voices,
/// each a small embedding. Pinned to a revision of each repo, so what's
/// downloaded doesn't change under us.
pub struct NaturalVoice;

/// One of the natural voice's voices, from its catalog.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NaturalVoiceEntry {
    pub name: String,
    /// The file, relative to the catalog.
    pub filename: String,
    pub language: String,
    /// "en-us" or "en-gb".
    pub locale: String,
    #[serde(default)]
    pub gender: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

impl NaturalVoice {
    pub const ID: &'static str = "phonon-en";
    pub const DIR: &'static str = "phonon-31m-en";
    /// Approximate download size in MB, for UI.
    pub const APPROX_MB: u32 = 68;
    const MODEL_REPO: &'static str = "gradium/phonon-31m-en";
    const MODEL_REVISION: &'static str = "92741c5b07d085ff840e26fea8ce43110b87852f";
    const VOICES_REPO: &'static str = "gradium/phonon-voices";
    const VOICES_REVISION: &'static str = "0ee17205f254b5abc43b266c8a0f215565c352f7";
    const VOICES_CATALOG_SHA256: &'static str =
        "874f34998ce581b94f2b8912aa015639f52b5fd62eba3ba11e1b64dcaed7d802";
    /// The model's files, their sizes, and SHA-256 digests, the weights last
    /// but one (the voice catalog, written last, marks the download complete).
    const FILES: [(&'static str, u64, &'static str); 4] = [
        (
            "config.json",
            4_634,
            "b5d0f88353638370d94035b7d73d7d6577c0554d78f8d7ecfd40490aae39ae85",
        ),
        (
            "tokenizer.json",
            277_967,
            "691a00068fa7b989f2f3e5ae5daa2d1a5bb319f2d5360deafcfb19a8bb6e7936",
        ),
        (
            "default-voice.safetensors",
            256_136,
            "dc537478eaadc1a5257fcda2e3501ab81e14c111a5d95a5838f350db2afd0f1a",
        ),
        (
            "model.q8.gguf",
            64_512_352,
            "a7d9aad2cd6dc66473f24a08bc6d2939030ef4d751ef82349361fbef3272dbae",
        ),
    ];
    const VOICE_BYTES: u64 = 256_136;
    /// The catalog of the voices we keep.
    pub const CATALOG: &'static str = "voices.jsonl";

    pub fn dir_in(models_dir: &Path) -> PathBuf {
        models_dir.join(Self::DIR)
    }

    pub fn is_downloaded(models_dir: &Path) -> bool {
        let dir = Self::dir_in(models_dir);
        dir.join(Self::CATALOG).is_file()
            && Self::FILES
                .iter()
                .all(|(f, _, sha)| available(&dir.join(f), sha))
    }

    pub fn verify(models_dir: &Path) -> Result<(), ProviderError> {
        let dir = Self::dir_in(models_dir);
        for (file, _, sha) in Self::FILES {
            verify_existing(&dir.join(file), sha)?;
        }
        Ok(())
    }

    /// The voices that were downloaded, British and American.
    pub fn voices(models_dir: &Path) -> Vec<NaturalVoiceEntry> {
        let path = Self::dir_in(models_dir).join(Self::CATALOG);
        std::fs::read_to_string(path)
            .map(|text| Self::readable_voices(&text))
            .unwrap_or_default()
    }

    /// The catalog's British and American voices (not the character
    /// voices, which aren't for reading text back).
    fn readable_voices(catalog: &str) -> Vec<NaturalVoiceEntry> {
        catalog
            .lines()
            .filter_map(|line| serde_json::from_str::<NaturalVoiceEntry>(line).ok())
            .filter(|v| {
                v.language == "en"
                    && matches!(v.locale.as_str(), "en-us" | "en-gb")
                    && is_safe_relative_path(&v.filename)
            })
            .collect()
    }

    fn url(repo: &str, revision: &str, file: &str) -> String {
        format!("https://huggingface.co/{repo}/resolve/{revision}/{file}")
    }
}

/// Ensures a catalog filename is a clean relative path (no `..`, root, drive
/// prefix, or backslashes) so joining it onto a local folder cannot escape.
fn is_safe_relative_path(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('\\')
        && !name.starts_with('/')
        && Path::new(name)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

impl NaturalVoice {
    /// Downloads the model and its voices into `models_dir`. `progress`
    /// receives `(downloaded_bytes, total_bytes)` across all the files.
    pub async fn download(
        models_dir: &Path,
        mut progress: impl FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, ProviderError> {
        let dir = Self::dir_in(models_dir);
        std::fs::create_dir_all(dir.join("voices")).map_err(io_error)?;
        let all = dir.join("voices.all.jsonl");
        download_verified(
            &Self::url(Self::VOICES_REPO, Self::VOICES_REVISION, "voices.jsonl"),
            &all,
            Self::VOICES_CATALOG_SHA256,
            |_, _| {},
        )
        .await?;
        let catalog = std::fs::read_to_string(&all).map_err(io_error)?;
        let voices = Self::readable_voices(&catalog);
        if voices.is_empty() {
            return Err(ProviderError::Unavailable(
                "the voice list had no English voices".into(),
            ));
        }
        let total = Self::FILES.iter().map(|(_, n, _)| n).sum::<u64>()
            + Self::VOICE_BYTES * voices.len() as u64;
        let mut done = 0;
        let files = Self::FILES.iter().map(|(f, n, sha)| {
            (
                Self::url(Self::MODEL_REPO, Self::MODEL_REVISION, f),
                *f,
                *n,
                Some(*sha),
            )
        });
        let voice_files = voices.iter().map(|v| {
            (
                Self::url(Self::VOICES_REPO, Self::VOICES_REVISION, &v.filename),
                v.filename.as_str(),
                Self::VOICE_BYTES,
                None,
            )
        });
        for (url, file, size, sha) in voice_files.chain(files) {
            let mut on_progress = |got: u64, _| progress(done + got.min(size), Some(total));
            match sha {
                Some(expected) => {
                    download_verified(&url, &dir.join(file), expected, &mut on_progress).await?;
                }
                None => {
                    download_file(&url, &dir.join(file), &mut on_progress).await?;
                }
            }
            done += size;
        }
        let kept = voices
            .iter()
            .filter_map(|v| serde_json::to_string(v).ok())
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(dir.join(Self::CATALOG), kept + "\n").map_err(io_error)?;
        let _ = std::fs::remove_file(&all);
        progress(total, Some(total));
        Ok(dir)
    }
}

pub async fn download_by_id(
    id: &str,
    models_dir: &Path,
    progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, ProviderError> {
    if id == NaturalVoice::ID {
        NaturalVoice::download(models_dir, progress).await
    } else if id == Diarizer::ID {
        download_verified(
            &Diarizer::url(),
            &Diarizer::path_in(models_dir),
            Diarizer::SHA256,
            progress,
        )
        .await
    } else if id == Embedder::ID {
        download_verified(
            &Embedder::url(),
            &Embedder::path_in(models_dir),
            Embedder::SHA256,
            progress,
        )
        .await
    } else if id == VoiceModel::ID {
        download_verified(
            &VoiceModel::url(),
            &VoiceModel::path_in(models_dir),
            VoiceModel::SHA256,
            progress,
        )
        .await
    } else if let Some(m) = SpeechModel::from_id(id) {
        m.download(models_dir, progress).await
    } else if let Some(m) = LocalModel::from_id(id) {
        m.download(models_dir, progress).await
    } else {
        Err(ProviderError::Unavailable(format!(
            "unknown model \"{id}\""
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_british_and_american_voices() {
        let catalog = concat!(
            r#"{"filename": "voices/a.safetensors", "name": "Zoey", "language": "en", "locale": "en-us", "gender": "female", "description": "Upbeat."}"#,
            "\n",
            r#"{"filename": "voices/b.safetensors", "name": "Pirate", "language": "en", "locale": "characters"}"#,
            "\n",
            r#"{"filename": "voices/c.safetensors", "name": "Léa", "language": "fr", "locale": "fr-fr"}"#,
            "\n",
            r#"{"filename": "../x.safetensors", "name": "Sneaky", "language": "en", "locale": "en-gb"}"#,
        );
        let voices = NaturalVoice::readable_voices(catalog);
        assert_eq!(voices.len(), 1);
        assert_eq!(voices[0].name, "Zoey");
        assert_eq!(voices[0].gender.as_deref(), Some("female"));
    }

    fn is_sha256_hex(s: &str) -> bool {
        s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }

    #[test]
    fn ids_round_trip() {
        for m in SpeechModel::ALL {
            assert_eq!(SpeechModel::from_id(m.id()), Some(m));
            assert!(!m.url().contains("/resolve/main/"), "{}", m.url());
            assert!(is_sha256_hex(m.sha256()), "bad sha256 for {}", m.id());
        }
        for m in LocalModel::ALL {
            assert_eq!(LocalModel::from_id(m.id()), Some(m));
            assert!(!m.url().contains("/resolve/main/"), "{}", m.url());
            assert!(is_sha256_hex(m.sha256()), "bad sha256 for {}", m.id());
        }
        for (url, sha) in [
            (Diarizer::url(), Diarizer::SHA256),
            (Embedder::url(), Embedder::SHA256),
            (VoiceModel::url(), VoiceModel::SHA256),
        ] {
            assert!(!url.contains("/resolve/main/"), "{url}");
            assert!(is_sha256_hex(sha), "bad sha256 {sha}");
        }
        assert!(is_sha256_hex(NaturalVoice::VOICES_CATALOG_SHA256));
        for (_, _, sha) in NaturalVoice::FILES {
            assert!(is_sha256_hex(sha), "bad sha256 {sha}");
        }
        assert_eq!(
            SpeechModel::from_id("large-v3-turbo-q5_0"),
            Some(SpeechModel::WhisperTurbo)
        );
        assert_eq!(
            SpeechModel::NemotronEn.url(),
            "https://huggingface.co/handy-computer/nemotron-speech-streaming-en-0.6b-gguf/resolve/7df420cc3fb915a3b334560dac712af44fc41ef5/nemotron-speech-streaming-en-0.6b-Q4_K_M.gguf"
        );
    }
}
