//! The production music library against the rotation policy: every
//! time-of-day role has a pool deep enough for the repeat windows, and a day
//! week of selection with the real catalog and policy honours both windows.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use station_audio::director::{SIGNATURE_ROLE, SelectionSeed, TrackKey, select_track};
use station_audio::library::{CatalogTrack, MusicPolicy};
use station_audio::mixer::BedConfig;

/// Tracks a time-of-day role holds beyond the repeat window, so a dozen
/// remain to choose from after the window is excluded.
const ROLE_MARGIN: usize = 12;
/// Fewest artists a time-of-day role may hold: one more than the artist
/// window, so the artist rule never has to be relaxed for lack of artists.
const MIN_ROLE_ARTISTS: usize = 3;

#[derive(Deserialize)]
struct Entry {
    #[serde(flatten)]
    track: CatalogTrack,
    /// Decoded length at 48 kHz, measured when the track was acquired.
    sample_count: Option<u64>,
    station_addition: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    tracks: Vec<Entry>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn policy() -> MusicPolicy {
    MusicPolicy::load(&repo_root().join("production/music/policy.json")).unwrap()
}

fn catalog() -> Vec<Entry> {
    let bytes = std::fs::read(repo_root().join("production/music/catalog.json")).unwrap();
    serde_json::from_slice::<Catalog>(&bytes).unwrap().tracks
}

fn pool<'a>(tracks: &'a [Entry], role: &str) -> Vec<&'a Entry> {
    tracks
        .iter()
        .filter(|e| e.track.roles.iter().any(|r| r == role))
        .collect()
}

#[test]
fn the_library_meets_the_target_and_keeps_the_design_tracks() {
    let tracks = catalog();
    let policy: serde_json::Value = serde_json::from_slice(
        &std::fs::read(repo_root().join("production/music/policy.json")).unwrap(),
    )
    .unwrap();
    let target = policy["library_target"].as_array().unwrap();
    let (low, high) = (target[0].as_u64().unwrap(), target[1].as_u64().unwrap());
    let n = tracks.len() as u64;
    assert!((low..=high).contains(&n), "{n} tracks, target {low}-{high}");
    let design = tracks.iter().filter(|e| e.station_addition.is_none());
    assert_eq!(design.count(), 14, "the design's 14 candidates stay");
    let ids: BTreeSet<&str> = tracks.iter().map(|e| e.track.id.as_str()).collect();
    assert_eq!(ids.len(), tracks.len(), "duplicate track id");
    for e in tracks.iter().filter(|e| e.station_addition.is_some()) {
        let t = &e.track;
        assert!(
            !t.roles.iter().any(|r| r == SIGNATURE_ROLE),
            "{}: signature tracks are the design's",
            t.id
        );
        assert!(
            t.sha256.is_some() && t.local_path.is_some(),
            "{}: not acquired",
            t.id
        );
        assert!(
            t.credit_text
                .as_deref()
                .is_some_and(|c| c.contains(&t.title)),
            "{}: credit line",
            t.id
        );
        assert!(e.sample_count.is_some(), "{}: no measured length", t.id);
    }
}

#[test]
fn every_time_of_day_role_has_a_deep_pool_from_several_artists() {
    let tracks = catalog();
    let policy = policy();
    assert!(MIN_ROLE_ARTISTS > policy.artist_repeat_window_tracks);
    for period in &policy.time_of_day {
        let pool = pool(&tracks, &period.role);
        let artists: BTreeSet<&str> = pool.iter().map(|e| e.track.artist.as_str()).collect();
        assert!(
            pool.len() >= policy.repeat_window_tracks + ROLE_MARGIN,
            "{}: {} tracks",
            period.role,
            pool.len()
        );
        assert!(
            artists.len() >= MIN_ROLE_ARTISTS,
            "{}: artists {artists:?}",
            period.role
        );
    }
}

/// A week of back-to-back tracks chosen the way the bed chooses them: the
/// role of the hour, the persisted recent plays, and a seed from the block
/// and the ordinal within it. Each track ends one crossfade before its full
/// length. Signature cues are left out; they draw from their own pool.
#[test]
fn a_simulated_week_never_repeats_a_track_or_artist_inside_its_window() {
    let tracks = catalog();
    let cfg = BedConfig::from_policy(&policy());
    let rate = 48_000u64;
    let day_start = 20_432 * 86_400 * rate;
    let mut at = day_start;
    let mut recent: Vec<TrackKey<'_>> = Vec::new();
    let mut last_start: HashMap<&str, u64> = HashMap::new();
    let mut min_gap: HashMap<String, u64> = HashMap::new();
    let (mut seed_block, mut ordinal) = (u64::MAX, 0);
    while at < day_start + 7 * 86_400 * rate {
        let role = cfg.profile.role_at(at).unwrap();
        let pool = pool(&tracks, role);
        let keys: Vec<TrackKey<'_>> = pool
            .iter()
            .map(|e| TrackKey {
                id: &e.track.id,
                artist: &e.track.artist,
            })
            .collect();
        // Seeds as a station of ten-minute blocks marks them.
        let block = at / (600 * rate);
        if block != seed_block {
            (seed_block, ordinal) = (block, 0);
        }
        let seed = SelectionSeed {
            block_index: block,
            ordinal,
        };
        ordinal += 1;
        let k = select_track(&keys, &recent, cfg.rotation, seed).unwrap();
        let pick = keys[k];
        let window = &recent[recent
            .len()
            .saturating_sub(cfg.rotation.repeat_window_tracks)..];
        assert!(
            window.iter().all(|r| r.id != pick.id),
            "{} repeated inside {} plays",
            pick.id,
            cfg.rotation.repeat_window_tracks
        );
        let artists = &recent[recent
            .len()
            .saturating_sub(cfg.rotation.artist_repeat_window_tracks)..];
        assert!(
            artists.iter().all(|r| r.artist != pick.artist),
            "{} by {} follows the same artist",
            pick.id,
            pick.artist
        );
        if let Some(prev) = last_start.insert(pick.id, at) {
            let gap = min_gap.entry(role.to_string()).or_insert(u64::MAX);
            *gap = (*gap).min(at - prev);
        }
        recent.push(pick);
        let frames = pool[k].sample_count.unwrap();
        at += frames - cfg.crossfade;
    }
    // A 24-play window over a 41-track evening pool: no evening track
    // returns within 70 minutes (measured minimum over the week: 73).
    let evening = min_gap.get("evening").copied().unwrap_or(u64::MAX);
    assert!(
        evening >= 70 * 60 * rate,
        "an evening track returned after {} minutes",
        evening / rate / 60
    );
}
