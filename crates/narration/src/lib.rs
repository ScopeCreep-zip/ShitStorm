//! Deterministic narration: typed templates in, scheduled speech cues out,
//! plus the offline speech-synthesis worker's library half.
//!
//! No generative model is involved. Sentences come from the reviewed catalog
//! (`production/narration/catalog.json`); slots are filled only from typed
//! fields; every spoken external fact carries its source, and derived
//! assessments are attributed to the station. Captions are the plain display
//! sentence; the spoken form applies the pronunciation lexicon and the
//! number, date and identifier formatters.
//!
//! The speech engine itself (Piper by default) is GPL software and is only
//! ever run as a separate process by `station-tts`; nothing here links it.

pub mod caption;
pub mod catalog;
pub mod compile;
pub mod events;
pub mod forecast;
pub mod format;
pub mod lexicon;
pub mod timebase;
pub mod tts;
pub mod vocabulary;

pub use caption::{CaptionFit, retime_caption_parts};
pub use catalog::{Attribution, Catalog, Template};
pub use compile::{
    Station, Timebase, compile_speech, compile_speech_with_credits, page_speech_samples,
};
pub use events::single_event;
pub use forecast::{Evidence, ForecastLexicon, SkyClass};
pub use lexicon::Lexicon;
pub use tts::{Pcm, SpeechCache};
pub use vocabulary::Vocabulary;

/// Paths of the narration inputs, relative to the configuration directory.
pub const CATALOG_PATH: &str = "production/narration/catalog.json";
pub const LEXICON_PATH: &str = "production/narration/pronunciation.json";
pub const ENGINE_CONFIG_PATH: &str = "production/narration/tts-engine.json";
pub const STATION_PATH: &str = "config/station.json";
