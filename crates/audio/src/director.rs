//! Deterministic music selection and the persisted play history.
//!
//! `select_track` sees only track identities, artists, recent plays, the
//! rotation policy and a seed derived from the block index. It has no
//! publication, severity or scene input, so programme content cannot steer
//! the music.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// Tracks with this catalog role start at the forecast cues.
pub const SIGNATURE_ROLE: &str = "signature";

/// The programming profile the bed follows (05 "Scheduling and
/// integration"): signature tracks at scheduled forecast cues, otherwise a
/// time-of-day role.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MusicProfile {
    /// Block-relative samples at which a signature track starts.
    pub signature_cues: Vec<u64>,
    /// `(hour of day, role)`, hours ascending (UTC, the station clock).
    pub periods: Vec<(u8, String)>,
}

impl MusicProfile {
    /// The role preferred at absolute sample `sample`. Sample 0 is the Unix
    /// epoch (block `n` starts at sample `n * block_samples`); before the
    /// first period of the day the last one still applies.
    #[must_use]
    pub fn role_at(&self, sample: u64) -> Option<&str> {
        let hour = sample / u64::from(crate::pcm::SAMPLE_RATE) / 3600 % 24;
        self.periods
            .iter()
            .rev()
            .find(|(from, _)| u64::from(*from) <= hour)
            .or(self.periods.last())
            .map(|(_, role)| role.as_str())
    }
}

/// What selection may know about a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackKey<'a> {
    pub id: &'a str,
    pub artist: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RotationPolicy {
    pub repeat_window_tracks: usize,
    pub artist_repeat_window_tracks: usize,
}

/// Seed for one selection: the block the track starts in and how many tracks
/// already started in that block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionSeed {
    pub block_index: u64,
    pub ordinal: u64,
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Choose the next track. `recent` is oldest first. Returns an index into
/// `pool`, or `None` when the pool is empty.
///
/// Preference order: tracks outside the repeat window whose artist is outside
/// the artist window; then the artist constraint is dropped; then the track
/// window shrinks one play at a time until something is eligible.
#[must_use]
pub fn select_track(
    pool: &[TrackKey<'_>],
    recent: &[TrackKey<'_>],
    policy: RotationPolicy,
    seed: SelectionSeed,
) -> Option<usize> {
    if pool.is_empty() {
        return None;
    }
    let last = |n: usize| &recent[recent.len().saturating_sub(n)..];
    let recent_artists = last(policy.artist_repeat_window_tracks);
    let pick = |track_window: usize, artists: bool| -> Vec<usize> {
        let recent_tracks = last(track_window);
        let mut v: Vec<usize> = (0..pool.len())
            .filter(|&i| {
                let track_recent = recent_tracks.iter().any(|r| r.id == pool[i].id);
                let artist_recent =
                    artists && recent_artists.iter().any(|r| r.artist == pool[i].artist);
                !track_recent && !artist_recent
            })
            .collect();
        v.sort_by(|&a, &b| pool[a].id.cmp(pool[b].id));
        v
    };
    let mut candidates = pick(policy.repeat_window_tracks, true);
    let mut window = policy.repeat_window_tracks;
    if candidates.is_empty() {
        candidates = pick(window, false);
    }
    while candidates.is_empty() && window > 0 {
        window -= 1;
        candidates = pick(window, false);
    }
    if candidates.is_empty() {
        return None;
    }
    let r =
        splitmix64(splitmix64(seed.block_index) ^ seed.ordinal.wrapping_mul(0xA24B_AED4_963E_E407));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The remainder is smaller than the candidate count, which is a usize"
    )]
    let index = (r % candidates.len() as u64) as usize;
    Some(candidates[index])
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Play {
    pub track_id: String,
    pub artist: String,
    /// Absolute sample at which the track started.
    pub started_sample: u64,
}

/// Tracks that actually played, oldest first. Stored at
/// `state/playout/music-history.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayHistory {
    pub version: u32,
    pub plays: Vec<Play>,
}

impl PlayHistory {
    pub const MAX_PLAYS: usize = 64;
    pub const FILE: &'static str = "playout/music-history.json";

    /// Load the history. A missing file is an empty history (first run);
    /// a file that cannot be read or parsed is an error, so the caller can
    /// say that it starts fresh.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    version: 1,
                    plays: Vec::new(),
                });
            }
            Err(err) => return Err(format!("{}: {err}", path.display())),
        };
        if bytes.len() > 1 << 20 {
            return Err(format!("{}: larger than 1 MiB", path.display()));
        }
        let mut h: PlayHistory =
            serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", path.display()))?;
        h.version = 1;
        h.trim();
        Ok(h)
    }

    pub fn push(&mut self, play: Play) {
        self.version = 1;
        self.plays.push(play);
        self.trim();
    }

    fn trim(&mut self) {
        if self.plays.len() > Self::MAX_PLAYS {
            let cut = self.plays.len() - Self::MAX_PLAYS;
            self.plays.drain(..cut);
        }
    }

    /// Write atomically (temporary file, then rename).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: RotationPolicy = RotationPolicy {
        repeat_window_tracks: 12,
        artist_repeat_window_tracks: 2,
    };

    fn keys<'a>(v: &'a [(&'a str, &'a str)]) -> Vec<TrackKey<'a>> {
        v.iter()
            .map(|(id, artist)| TrackKey { id, artist })
            .collect()
    }

    fn run<'a>(pool: &[TrackKey<'a>], n: usize, block: u64) -> Vec<TrackKey<'a>> {
        let mut recent: Vec<TrackKey<'a>> = Vec::new();
        for i in 0..n {
            let seed = SelectionSeed {
                block_index: block + (i / 3) as u64,
                ordinal: (i % 3) as u64,
            };
            let k = select_track(pool, &recent, POLICY, seed).unwrap();
            recent.push(pool[k]);
        }
        recent
    }

    #[test]
    fn empty_pool_selects_nothing() {
        assert_eq!(
            select_track(
                &[],
                &[],
                POLICY,
                SelectionSeed {
                    block_index: 0,
                    ordinal: 0
                }
            ),
            None
        );
    }

    #[test]
    fn large_pool_respects_both_windows() {
        let names: Vec<(String, String)> = (0..40)
            .map(|i| (format!("t{i:02}"), format!("artist{}", i % 8)))
            .collect();
        let pairs: Vec<(&str, &str)> = names
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let pool = keys(&pairs);
        let seq = run(&pool, 200, 7);
        for i in 0..seq.len() {
            for j in i.saturating_sub(12)..i {
                assert_ne!(
                    seq[i].id, seq[j].id,
                    "track repeated within 12 plays at {i}"
                );
            }
            for j in i.saturating_sub(2)..i {
                assert_ne!(
                    seq[i].artist, seq[j].artist,
                    "artist repeated within 2 plays at {i}"
                );
            }
        }
        // Every track gets airtime.
        for k in &pool {
            assert!(seq.iter().any(|s| s.id == k.id), "{} never played", k.id);
        }
    }

    #[test]
    fn single_artist_relaxes_artist_rule_but_not_track_rule() {
        let names: Vec<String> = (0..14).map(|i| format!("t{i:02}")).collect();
        let pairs: Vec<(&str, &str)> = names.iter().map(|n| (n.as_str(), "solo")).collect();
        let pool = keys(&pairs);
        let seq = run(&pool, 100, 0);
        for i in 0..seq.len() {
            for j in i.saturating_sub(12)..i {
                assert_ne!(seq[i].id, seq[j].id);
            }
        }
    }

    #[test]
    fn small_pool_never_repeats_back_to_back_and_cycles() {
        let pool = keys(&[("a", "x"), ("b", "x"), ("c", "y")]);
        let seq = run(&pool, 60, 3);
        for w in seq.windows(3) {
            // With three tracks the window shrinks to two: a strict cycle.
            assert_ne!(w[0].id, w[1].id);
            assert_ne!(w[1].id, w[2].id);
            assert_ne!(w[0].id, w[2].id);
        }
        let one = keys(&[("only", "x")]);
        assert!(run(&one, 5, 0).iter().all(|k| k.id == "only"));
    }

    #[test]
    fn deterministic_and_seed_sensitive() {
        let names: Vec<(String, String)> = (0..30)
            .map(|i| (format!("t{i:02}"), format!("artist{}", i % 10)))
            .collect();
        let pairs: Vec<(&str, &str)> = names
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let pool = keys(&pairs);
        assert_eq!(run(&pool, 50, 11), run(&pool, 50, 11));
        assert_ne!(run(&pool, 50, 11), run(&pool, 50, 12));
        // Pool order does not matter.
        let mut rev = pool.clone();
        rev.reverse();
        let a: Vec<&str> = run(&pool, 50, 11).iter().map(|k| k.id).collect();
        let b: Vec<&str> = run(&rev, 50, 11).iter().map(|k| k.id).collect();
        assert_eq!(a, b);
    }

    #[test]
    fn the_time_of_day_role_follows_the_hour_and_wraps_past_midnight() {
        let profile = MusicProfile {
            signature_cues: Vec::new(),
            periods: vec![
                (5, "morning".into()),
                (10, "daytime".into()),
                (22, "overnight".into()),
            ],
        };
        let at = |hour: u64| profile.role_at((3 * 86_400 + hour * 3600) * 48_000);
        assert_eq!(at(5), Some("morning"));
        assert_eq!(at(9), Some("morning"));
        assert_eq!(at(10), Some("daytime"));
        assert_eq!(at(23), Some("overnight"));
        assert_eq!(
            at(2),
            Some("overnight"),
            "before 05:00 the night role holds"
        );
        assert_eq!(MusicProfile::default().role_at(0), None);
    }

    #[test]
    fn history_round_trip_and_bound() {
        let dir = std::env::temp_dir().join(format!("station-audio-hist-{}", std::process::id()));
        let path = dir.join("playout/music-history.json");
        assert_eq!(PlayHistory::load(&path).unwrap().plays.len(), 0);
        let mut h = PlayHistory::default();
        for i in 0..100u64 {
            h.push(Play {
                track_id: format!("t{i}"),
                artist: "a".into(),
                started_sample: i,
            });
        }
        assert_eq!(h.plays.len(), PlayHistory::MAX_PLAYS);
        h.save(&path).unwrap();
        assert_eq!(PlayHistory::load(&path).unwrap(), h);
        std::fs::write(&path, b"not json").unwrap();
        let err = PlayHistory::load(&path).unwrap_err();
        assert!(err.contains("music-history.json"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
