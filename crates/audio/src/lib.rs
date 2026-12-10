//! Music director, mixer and loudness measurement for the station's
//! programme audio (48 kHz interleaved stereo f32).
//!
//! Nothing here touches the network. Music is played only from tracks that
//! are approved, present and hash-verified; with no such track (the state of
//! the catalog today) the output is exact digital silence.

pub mod bed;
pub mod director;
pub mod library;
pub mod limiter;
pub mod loudness;
pub mod meter;
pub mod mixer;
pub mod pcm;

pub use director::{
    MusicProfile, PlayHistory, RotationPolicy, SIGNATURE_ROLE, SelectionSeed, TrackKey,
    select_track,
};
pub use library::{Library, MusicPolicy, Rejection, Track};
pub use loudness::SpeechBus;
pub use meter::{Loudness, ProgrammeMeter};
pub use mixer::{BedConfig, MixConfig, Mixer, MusicBed, SPEECH_WITHDRAW_FADE, SpeechClip};
pub use pcm::SAMPLE_RATE;
