//! Caption parts and their timing.
//!
//! The caption band (04 "Graphics composition": z75, above the lower display
//! line) holds one line of the caption face (docs/08 "Caption band").
//! Whether a text fits is decided
//! by the renderer's own font measurement, passed in as a `CaptionFit`, so
//! the narration compiler and the band agree to the pixel. A caption that
//! does not fit is split into the fewest consecutive parts that do, broken
//! at a sentence end where possible, then at a clause boundary, then between
//! words, with the parts as even as those breaks allow. A part never ends on
//! a colon when any other break serves: "An exploitation watch on
//! CVE-2026-0342:" alone on the band reads as a sentence with nothing
//! after it (owner review, docs/08 "Whole sentences"). Words are never cut and nothing is dropped: identifiers, versions,
//! scope and source names always appear whole, and the parts joined with
//! single spaces are the approved caption.
//!
//! Every part stays on screen for at least its reading time: the measured
//! reading speed of 04 "Scene grammar" (150 words a minute), and never less
//! than `MIN_CAPTION_PART_MS`.

use station_contracts::scene::{CaptionPart, SpeechCue};

use crate::timebase::Timebase;

/// Whether caption text fits the caption band (one line at the band's real
/// pixel width). The renderer implements this with its font measurement.
pub trait CaptionFit {
    fn fits(&mut self, text: &str) -> bool;
}

/// Reading speed a caption part is timed for (04 "Scene grammar").
pub const READING_WPM: u64 = 150;
/// Shortest time any caption part is on screen.
pub const MIN_CAPTION_PART_MS: u64 = 1500;

/// Cost of breaking after a word: lower is a better place to break.
fn break_cost(word: &str, next: Option<&str>) -> u32 {
    if station_contracts::sentence::ends_sentence(word) {
        0
    } else if word.ends_with([':', '.']) {
        // What the colon introduces stays with it, and an abbreviation
        // with the word it qualifies ("U.S. federal agencies").
        3
    } else if word.ends_with([';', ',']) || matches!(word, "-" | "\u{2014}") {
        1
    } else if matches!(next, Some("-" | "\u{2014}")) {
        // Breaking before a spaced dash keeps the clause it opens together.
        1
    } else {
        2
    }
}

/// `text` as the fewest consecutive parts that each fit the band, broken at
/// the best boundaries those few parts allow. A single word that does not
/// fit on its own is a part of its own, whole.
pub fn split(text: &str, fit: &mut dyn CaptionFit) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }
    if fit.fits(&words.join(" ")) {
        return vec![words.join(" ")];
    }
    // reach[i]: the end (exclusive) of the longest fitting part from word i;
    // always at least one word.
    let mut reach = vec![0usize; n];
    for (i, slot) in reach.iter_mut().enumerate() {
        let mut j = i + 1;
        while j < n && fit.fits(&words[i..=j].join(" ")) {
            j += 1;
        }
        *slot = j;
    }
    // best[j]: (parts, cost, longest part in characters, previous break)
    // for words[..j].
    let mut best: Vec<Option<(usize, u32, usize, usize)>> = vec![None; n + 1];
    best[0] = Some((0, 0, 0, 0));
    for i in 0..n {
        let Some((parts, cost, longest, _)) = best[i] else {
            continue;
        };
        for j in i + 1..=reach[i] {
            let step = if j == n {
                0
            } else {
                break_cost(words[j - 1], words.get(j).copied())
            };
            let chars = words[i..j]
                .iter()
                .map(|w| w.chars().count() + 1)
                .sum::<usize>();
            let candidate = (parts + 1, cost + step, longest.max(chars), i);
            if best[j]
                .is_none_or(|(p, c, l, _)| (candidate.0, candidate.1, candidate.2) < (p, c, l))
            {
                best[j] = Some(candidate);
            }
        }
    }
    let mut bounds = vec![n];
    let mut at = n;
    while at > 0 {
        let (_, _, _, previous) = best[at].expect("every word end is reachable one word at a time");
        bounds.push(previous);
        at = previous;
    }
    bounds.reverse();
    bounds
        .windows(2)
        .map(|w| words[w[0]..w[1]].join(" "))
        .collect()
}

/// Samples a viewer needs to read one part.
#[must_use]
pub fn reading_samples(part: &str, timebase: &Timebase) -> u64 {
    let words = part.split_whitespace().count() as u64;
    let ms = (words * 60_000)
        .div_ceil(READING_WPM)
        .max(MIN_CAPTION_PART_MS);
    timebase.ms_to_samples(ms)
}

/// Samples needed to read every part in turn.
#[must_use]
pub fn total_reading_samples(parts: &[String], timebase: &Timebase) -> u64 {
    parts.iter().map(|p| reading_samples(p, timebase)).sum()
}

/// Start offsets of `parts` across `length` samples: each part gets its
/// reading time and the rest is shared in proportion to words. When
/// `length` is shorter than the reading time (only a cue clamped by its
/// page can be), the parts share it in proportion to their reading times.
fn offsets(parts: &[String], length: u64, timebase: &Timebase) -> Vec<u64> {
    let mins: Vec<u64> = parts.iter().map(|p| reading_samples(p, timebase)).collect();
    let words: Vec<u64> = parts
        .iter()
        .map(|p| p.split_whitespace().count().max(1) as u64)
        .collect();
    let need: u64 = mins.iter().sum();
    let all_words: u64 = words.iter().sum();
    let mut out = Vec::with_capacity(parts.len());
    let mut at = 0u64;
    for (min, w) in mins.iter().zip(&words) {
        out.push(at);
        at += if length >= need {
            min + (length - need) * w / all_words.max(1)
        } else {
            length * min / need.max(1)
        };
    }
    out
}

/// The parts after the first, placed from `start` across `length` samples.
fn place(parts: &[String], start: u64, length: u64, timebase: &Timebase) -> Vec<CaptionPart> {
    offsets(parts, length, timebase)
        .into_iter()
        .zip(parts)
        .skip(1)
        .map(|(offset, text)| CaptionPart {
            start_sample: start + offset,
            text: text.clone(),
        })
        .collect()
}

/// The cue's first caption and its continuation parts, scheduled from
/// `start` over `samples`.
pub(crate) fn cue_parts(
    parts: &[String],
    start: u64,
    samples: u64,
    timebase: &Timebase,
) -> (String, Vec<CaptionPart>) {
    let first = parts.first().cloned().unwrap_or_default();
    (first, place(parts, start, samples, timebase))
}

/// Re-place a cue's caption parts for the clip that will actually play:
/// across the longer of the measured clip and the parts' reading time, from
/// the cue's start, never past the cue's end. Playout calls this when it
/// loads the clip, since only then is its length known.
#[must_use]
pub fn retime_caption_parts(
    cue: &SpeechCue,
    clip_samples: u64,
    timebase: &Timebase,
) -> Vec<CaptionPart> {
    let mut parts = vec![cue.caption.clone()];
    parts.extend(cue.caption_parts.iter().map(|p| p.text.clone()));
    let span = cue.end_sample.saturating_sub(cue.start_sample);
    let length = clip_samples
        .max(total_reading_samples(&parts, timebase))
        .min(span);
    place(&parts, cue.start_sample, length, timebase)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Chars(usize);

    impl CaptionFit for Chars {
        fn fits(&mut self, text: &str) -> bool {
            text.chars().count() <= self.0
        }
    }

    #[test]
    fn fewest_parts_then_best_boundary() {
        let text = "one two three, four five six seven";
        let parts = split(text, &mut Chars(22));
        assert_eq!(parts, ["one two three,", "four five six seven"]);
        let token = "x".repeat(30);
        let parts = split(&format!("a {token} b"), &mut Chars(10));
        assert_eq!(parts, ["a", token.as_str(), "b"]);
        assert_eq!(split("", &mut Chars(10)), Vec::<String>::new());
    }

    #[test]
    fn an_abbreviation_is_not_a_sentence_end() {
        // A live caption of 11 December 2026 split as "… deadline for U.S."
        // and "federal agencies …".
        let text = "For CVE-2026-131530, CISA set December 12 as the deadline for U.S. federal agencies and strongly recommends every organization fix it.";
        let parts = split(text, &mut Chars(80));
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert!(parts.iter().all(|p| !p.ends_with("U.S.")), "{parts:?}");
        assert_eq!(parts.join(" "), text);
    }

    #[test]
    fn a_part_never_ends_on_a_colon_and_parts_are_even() {
        // A live caption of 10 December 2026, at the band's width in
        // characters.
        let text = "An exploitation watch on CVE-2026-0342: CISA added it to the known exploited list on December 10.";
        let parts = split(text, &mut Chars(60));
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert!(parts.iter().all(|p| !p.ends_with(':')), "{parts:?}");
        assert_eq!(parts.join(" "), text);
        let (a, b) = (parts[0].chars().count(), parts[1].chars().count());
        assert!(a.abs_diff(b) <= 12, "{parts:?}");
    }
}
