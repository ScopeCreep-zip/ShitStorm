#![forbid(unsafe_code)]
//! Wire primitives. The JSON schemas in contracts/ are normative; generated typed domain
//! structures must pass the same fixtures. No network or process control in this crate.
use serde::{Deserialize, Serialize};
pub const MAX_CONTROL_BYTES: usize = 1_048_576;
pub const FPS: u64 = 30;
pub const SAMPLE_RATE: u64 = 48_000;
pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
pub const FRAME_BYTES: usize = WIDTH * HEIGHT * 4;
pub fn video_pts_ns(frame: u64) -> Option<u64> {
    u64::try_from(u128::from(frame) * 1_000_000_000 / u128::from(FPS)).ok()
}
pub fn audio_pts_ns(sample: u64) -> Option<u64> {
    u64::try_from(u128::from(sample) * 1_000_000_000 / u128::from(SAMPLE_RATE)).ok()
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Scope { Consumer, Enterprise, Developer, CriticalInfrastructure, InternetInfrastructure, EmergingTechnology }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum CurrentConditions { Unknown, NoNewReports, NoWidespreadHarmEstablished, LocalizedIncident, SevereObserved, Recovering }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum ThreatOutlook { Unknown, ResearchAdvisory, Watch, ScopedWarning, SevereThreatWarning }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionRef { pub publication_id: String, pub revision: u64 }
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn exact_clock() { assert_eq!(video_pts_ns(18_000), Some(600_000_000_000)); assert_eq!(audio_pts_ns(28_800_000), Some(600_000_000_000)); assert_eq!(FRAME_BYTES, 8_294_400); }
}
