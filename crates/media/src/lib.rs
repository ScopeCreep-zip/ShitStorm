//! The real-time media engine behind `station-playout`.
//!
//! One master clock counts frames; everything else is derived from the frame
//! index. Rendering and audio run on worker threads so a slow source can never
//! hold the clock, frames reach the encoder through a small bounded queue so a
//! slow encoder cannot either, and the encoder itself is a supervised child
//! process that never sees a credential or the network.

pub mod clock;
pub mod continuity;
pub mod controls;
pub mod encoder;
pub mod engine;
pub mod ffmpeg;
pub mod housekeeping;
pub mod output;
pub mod selftest;
pub mod sink;
pub mod slate;
pub mod station;
pub mod stats;
pub mod testsrc;
