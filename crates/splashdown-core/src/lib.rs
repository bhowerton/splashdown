//! Platform-agnostic core of Splashdown: shared types, provider interfaces,
//! prompts, the sanity guard and the processing pipeline. Nothing in this
//! crate calls the OS; the only platform differences are compile-time
//! defaults and key names (`gesture::PhysicalKey`).

pub mod action;
pub mod aloud;
pub mod ask;
mod audio;
pub mod call_link;
pub mod command;
pub mod compose;
pub mod computer;
pub mod conversation;
pub mod dashes;
pub mod fallback;
pub mod files;
pub mod gesture;
pub mod guard;
pub mod instruct;
pub mod language;
pub mod local_llm;
pub mod meeting;
mod mode;
pub mod pipeline;
pub mod prompt;
pub mod provider;
pub mod replace;
pub mod spoken;
pub mod style;
pub mod subtitles;
pub mod sync;
pub mod turn_language;
pub mod vocab;
pub mod voices;

pub use audio::AudioClip;
pub use mode::Mode;
pub use pipeline::{
    ActionOutcome, AudioJob, CommandOutcome, Fallback, Outcome, Pipeline, PipelineError, Prefix,
    TextJob,
};
pub use prompt::{CleanupLevel, PromptContext};
pub use provider::{
    Completion, OnText, ProviderError, ProviderResult, Source, SpeechStream, SpeechToText,
    SttHints, TextModel, TextRequest, Transcript, Usage, WEB_SEARCH_RULE,
};
