//! Text: glyph rasterization, measurement and wrapping. Nothing here
//! shortens text: a run that does not fit is reported to the recorder
//! (`crate::validate`) so the page can be rejected, never drawn with an
//! ellipsis.
//!
//! Lettering is the Spleen bitmap face (BSD-2-Clause), bundled as exact
//! BDF strikes (6x12, 12x24, 16x32) plus the station's condensed 15x26
//! strike derived from 16x32 (narrow letters on a wide pitch, as the
//! WeatherSTAR 4000's), and scaled by whole numbers only, as a
//! character generator draws: a size request is served by the smallest
//! strike-times-scale cell at least that tall, so no glyph is ever drawn
//! below its type role (04 "Graphics composition"). The condensed cell
//! serves 49-52 px (titles, clock, lower display line) and 73-78 px (text
//! pages); no Spleen cell lies in those ranges. Each glyph also carries
//! a dilated outline mask for the WeatherSTAR 4000 treatment: black outline
//! and hard drop shadow (`Painter::text`). With no strike loaded the
//! built-in 5x7 bitmap face is used, so a page can always be drawn as text.

use std::collections::HashMap;

use crate::bdf::Strike;
use crate::builtin_face::builtin_table;
use crate::validate::{Issue, IssueLog};

/// A coverage mask placed relative to the pen and baseline.
pub struct Mask {
    pub width: usize,
    pub height: usize,
    /// Offset of the mask's left edge from the pen position.
    pub left: i32,
    /// Offset of the mask's top edge above the baseline (positive is up).
    pub top: i32,
    pub coverage: Vec<u8>,
}

pub struct Glyph {
    pub fill: Mask,
    /// The fill grown by the outline width on every side.
    pub halo: Mask,
    /// Shadow offset down and right, in pixels.
    pub shadow: i32,
    pub advance: f32,
}

pub struct Fonts {
    /// Bitmap strikes, smallest cell first.
    strikes: Vec<Strike>,
    builtin: HashMap<char, [u8; 7]>,
    cache: HashMap<(char, u32), Glyph>,
    /// Smallest size any glyph was requested at for drawing.
    smallest: Option<f32>,
    /// Problems found while a page is laid out (cut text, missing glyphs).
    pub(crate) record: IssueLog,
}

/// Characters that must never reach the rasterizer: controls, bidirectional
/// overrides and zero-width marks. Other whitespace becomes a plain space.
pub fn visible(ch: char) -> Option<char> {
    match ch {
        '\t' | '\n' | '\r' | '\u{a0}' | '\u{2028}' | '\u{2029}' => Some(' '),
        c if c.is_control() => None,
        '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{2069}'
        | '\u{61c}'
        | '\u{feff}'
        | '\u{fff9}'..='\u{fffb}' => None,
        c => Some(c),
    }
}

/// Remove unsafe characters and collapse runs of whitespace.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = true;
    for ch in text.chars().filter_map(visible).take(2_000) {
        if ch == ' ' {
            if !space {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(ch);
            space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Largest enlargement of a strike when another strike can serve the size:
/// beyond three times, single strike pixels read as blocks (a 6x12 cell at
/// 60 px). Sizes above 96 px enlarge the largest strike, up to `MAX_SCALE`.
const PREFERRED_SCALE: u32 = 3;
const MAX_SCALE: u32 = 8;

/// Outline width and shadow offset at a scale, after the WeatherSTAR 4000
/// lettering (ws4kp `text-shadow(3px, 1.5px)` on its 4:3 raster): half a
/// strike pixel of outline, rounded up, and a two-strike-pixel drop
/// shadow, both scaled with the glyph. A wider outline fills the 2 px
/// counters of the 12x24 face and joins neighbouring letters.
const fn treatment(scale: u32) -> (u32, u32) {
    (scale.div_ceil(2), 2 * scale)
}

impl Fonts {
    /// Build from parsed strikes (bytes already hash-verified).
    pub fn new(mut strikes: Vec<Strike>) -> Self {
        strikes.sort_by_key(|s| s.cell_height);
        Self {
            strikes,
            builtin: builtin_table(),
            cache: HashMap::new(),
            smallest: None,
            record: IssueLog::default(),
        }
    }

    /// The smallest size any visible glyph was drawn at.
    pub fn smallest_drawn(&self) -> Option<f32> {
        self.smallest
    }

    pub fn has_font(&self) -> bool {
        !self.strikes.is_empty()
    }

    /// The strike and scale that serve a `px` request: the smallest cell at
    /// least `px` tall at no more than `PREFERRED_SCALE`, ties going to the
    /// larger strike (fewer enlarged pixels). `None` without strikes.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "requested sizes are positive and below 1080 pixels"
    )]
    fn pick(&self, px: f32) -> Option<(&Strike, u32)> {
        let want = px.max(1.0).ceil() as u32;
        self.strikes
            .iter()
            .map(|s| (s, want.div_ceil(s.cell_height).max(1)))
            .filter(|(_, scale)| *scale <= PREFERRED_SCALE)
            .min_by_key(|(s, scale)| (s.cell_height * scale, std::cmp::Reverse(s.cell_height)))
            .or_else(|| {
                let largest = self.strikes.last()?;
                Some((
                    largest,
                    want.div_ceil(largest.cell_height).clamp(1, MAX_SCALE),
                ))
            })
    }

    /// The scale of the built-in face for a request: cells of 7 rows.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "requested sizes are positive and below 1080 pixels"
    )]
    fn builtin_scale(px: f32) -> usize {
        ((px.max(1.0) / 7.0).ceil() as usize).clamp(1, 16)
    }

    /// Ascent and descent of the cell drawn for a `px` request, for the
    /// box a run occupies.
    #[expect(
        clippy::cast_precision_loss,
        reason = "cell metrics are below 1080 pixels"
    )]
    pub fn vertical(&self, px: f32) -> (f32, f32) {
        match self.pick(px) {
            Some((strike, scale)) => {
                let ascent = strike.ascent as f32 * scale as f32;
                let cell = (strike.cell_height * scale) as f32;
                (ascent, cell - ascent)
            }
            None => ((7 * Self::builtin_scale(px)) as f32, 0.0),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "glyph cache keys round to quarter-pixel units with u32 saturation"
    )]
    pub fn glyph(&mut self, ch: char, px: f32) -> &Glyph {
        if ch != ' ' {
            self.smallest = Some(self.smallest.map_or(px, |s| s.min(px)));
            if self.record.is_active() && !self.covers(ch) {
                self.record.push(Issue::MissingGlyph { ch });
            }
        }
        let key = (ch, (px * 4.0).round().max(4.0) as u32);
        if !self.cache.contains_key(&key) {
            // Bound the cache; pages use a small fixed set of sizes.
            if self.cache.len() > 8_192 {
                self.cache.clear();
            }
            let glyph = self.rasterize(ch, px);
            self.cache.insert(key, glyph);
        }
        &self.cache[&key]
    }

    /// Whether every loaded strike, or the built-in face when none loaded,
    /// has a real glyph for `ch`.
    pub fn covers(&self, ch: char) -> bool {
        if ch == ' ' {
            return true;
        }
        if self.strikes.is_empty() {
            let upper = ch.to_uppercase().next().unwrap_or(ch);
            return self.builtin.contains_key(&upper);
        }
        self.strikes.iter().all(|s| s.glyphs.contains_key(&ch))
    }

    #[expect(
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "strike cells are at most 64 pixels and scales at most 8"
    )]
    fn rasterize(&self, ch: char, px: f32) -> Glyph {
        let Some((strike, scale)) = self.pick(px) else {
            return self.builtin_glyph(ch, px);
        };
        let s = scale as usize;
        let (outline, shadow) = treatment(scale);
        let fill = match strike.glyphs.get(&ch) {
            Some(g) => {
                let (w, h) = (g.width as usize * s, g.height as usize * s);
                let mut coverage = vec![0u8; w * h];
                for y in 0..g.height {
                    for x in 0..g.width {
                        if g.bit(x, y) {
                            for dy in 0..s {
                                let row = (y as usize * s + dy) * w + x as usize * s;
                                coverage[row..row + s].fill(255);
                            }
                        }
                    }
                }
                Mask {
                    width: w,
                    height: h,
                    left: g.x_off * scale as i32,
                    top: (g.y_off + g.height as i32) * scale as i32,
                    coverage,
                }
            }
            // No glyph: a hollow box the size of the cell's capitals.
            None => hollow_box(strike, scale),
        };
        let advance = strike
            .glyphs
            .get(&ch)
            .map_or(strike.cell_width, |g| g.advance)
            * scale;
        Glyph {
            halo: dilate(&fill, outline as usize),
            fill,
            shadow: shadow as i32,
            advance: advance as f32,
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "bitmap scale is clamped to 1..=16, making glyphs at most 112px high with advances at most 96px"
    )]
    fn builtin_glyph(&self, ch: char, px: f32) -> Glyph {
        let scale = Self::builtin_scale(px);
        let upper = ch.to_uppercase().next().unwrap_or(ch);
        let rows = match upper {
            ' ' => [0u8; 7],
            c => self
                .builtin
                .get(&c)
                .copied()
                .unwrap_or([31, 17, 17, 17, 17, 17, 31]),
        };
        let (width, height) = (5 * scale, 7 * scale);
        let mut coverage = vec![0u8; width * height];
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for y in 0..scale {
                        let start = (row * scale + y) * width + col * scale;
                        coverage[start..start + scale].fill(255);
                    }
                }
            }
        }
        let fill = Mask {
            width,
            height,
            left: 0,
            top: height as i32,
            coverage,
        };
        Glyph {
            halo: dilate(&fill, scale),
            fill,
            shadow: 2 * scale as i32,
            advance: (6 * scale) as f32,
        }
    }

    /// Advance width of a run, after removing unsafe characters.
    #[expect(
        clippy::cast_precision_loss,
        reason = "advances are at most 512 pixels and runs at most 2,000 characters"
    )]
    pub fn width(&mut self, text: &str, px: f32) -> f32 {
        if let Some((strike, scale)) = self.pick(px) {
            return text
                .chars()
                .filter_map(visible)
                .map(|ch| {
                    let advance = strike
                        .glyphs
                        .get(&ch)
                        .map_or(strike.cell_width, |g| g.advance);
                    (advance * scale) as f32
                })
                .sum();
        }
        let scale = Self::builtin_scale(px);
        (text.chars().filter_map(visible).count() * 6 * scale) as f32
    }

    /// Break into lines no wider than `widths[i]` (the last width repeats).
    /// Returns at most `max_lines` whole lines and whether text was left
    /// over. Left-over text is never marked on screen: it is recorded as a
    /// cut (`Issue::Cut`) so the page fails validation.
    pub fn wrap(
        &mut self,
        text: &str,
        px: f32,
        widths: &[f32],
        max_lines: usize,
    ) -> (Vec<String>, bool) {
        let text = clean(text);
        let mut lines: Vec<String> = Vec::new();
        if text.is_empty() || max_lines == 0 || widths.is_empty() {
            return (lines, !text.is_empty());
        }
        let width_of = |index: usize| widths[index.min(widths.len() - 1)];
        let mut line = String::new();
        let mut words = text
            .split(' ')
            .map(str::to_string)
            .collect::<std::collections::VecDeque<_>>();
        let mut truncated = false;
        while let Some(word) = words.pop_front() {
            let limit = width_of(lines.len());
            let mut next = line.clone();
            if !next.is_empty() {
                next.push(' ');
            }
            next.push_str(&word);
            if self.width(&next, px) <= limit {
                line = next;
                continue;
            }
            if line.is_empty() {
                // A token wider than the line: split it by character.
                let mut head = String::new();
                let mut rest = String::new();
                for ch in word.chars() {
                    if rest.is_empty() {
                        let mut probe = head.clone();
                        probe.push(ch);
                        if head.is_empty() || self.width(&probe, px) <= limit {
                            head = probe;
                            continue;
                        }
                    }
                    rest.push(ch);
                }
                line = head;
                if !rest.is_empty() {
                    words.push_front(rest);
                }
            } else {
                words.push_front(word);
            }
            if lines.len() + 1 == max_lines {
                truncated = true;
                break;
            }
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            lines.push(line);
        }
        if truncated {
            self.record.push(Issue::Cut { text });
        }
        (lines, truncated)
    }
}

/// The missing-glyph mark: a hollow box over the capital height of a cell.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "strike cells are at most 64 pixels with a positive ascent, and scales at most 8"
)]
fn hollow_box(strike: &Strike, scale: u32) -> Mask {
    let s = scale as usize;
    let width = (strike.cell_width as usize).saturating_sub(2).max(1) * s;
    let height = (strike.ascent.max(2) as usize - 1) * s;
    let mut coverage = vec![0u8; width * height];
    for y in 0..height {
        for x in 0..width {
            if x < s || y < s || x + s >= width || y + s >= height {
                coverage[y * width + x] = 255;
            }
        }
    }
    Mask {
        width,
        height,
        left: scale as i32,
        top: height as i32,
        coverage,
    }
}

/// `mask` grown by `radius` pixels on every side (square kernel), for the
/// outline and the shadow.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "masks are at most a few hundred pixels across"
)]
fn dilate(mask: &Mask, radius: usize) -> Mask {
    let (w, h) = (mask.width + 2 * radius, mask.height + 2 * radius);
    // Horizontal pass, then vertical: a square kernel is separable.
    let mut wide = vec![0u8; w * mask.height];
    for y in 0..mask.height {
        for x in 0..mask.width {
            if mask.coverage[y * mask.width + x] != 0 {
                wide[y * w + x..=y * w + x + 2 * radius].fill(255);
            }
        }
    }
    let mut coverage = vec![0u8; w * h];
    for y in 0..mask.height {
        for x in 0..w {
            if wide[y * w + x] != 0 {
                for dy in 0..=2 * radius {
                    coverage[(y + dy) * w + x] = 255;
                }
            }
        }
    }
    Mask {
        width: w,
        height: h,
        left: mask.left - radius as i32,
        top: mask.top + radius as i32,
        coverage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spleen() -> Fonts {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let strikes = [
            "spleen/spleen-6x12.bdf",
            "spleen/spleen-12x24.bdf",
            "spleen/spleen-16x32.bdf",
            "condensed/packetweather-condensed-15x26.bdf",
        ]
        .iter()
        .map(|f| crate::bdf::parse(&std::fs::read(dir.join(f)).unwrap()).unwrap())
        .collect();
        Fonts::new(strikes)
    }

    #[test]
    fn a_size_is_served_by_the_smallest_whole_scaled_cell_at_least_that_tall() {
        let fonts = spleen();
        let cell = |px: f32| {
            let (strike, scale) = fonts.pick(px).unwrap();
            (strike.cell_height, scale)
        };
        // The 04 type roles: metadata, ticker, body, secondary, condition,
        // headline; then the station's condensed roles (title line, text).
        assert_eq!(cell(30.0), (32, 1));
        assert_eq!(cell(36.0), (12, 3));
        assert_eq!(cell(42.0), (24, 2));
        assert_eq!(cell(48.0), (24, 2));
        assert_eq!(cell(60.0), (32, 2));
        assert_eq!(cell(72.0), (24, 3));
        assert_eq!(cell(96.0), (32, 3));
        assert_eq!(cell(52.0), (26, 2));
        assert_eq!(cell(78.0), (26, 3));
        for px in 10..=120u16 {
            let (h, scale) = cell(f32::from(px));
            assert!(h * scale >= u32::from(px), "{px}");
        }
    }

    #[test]
    fn glyphs_are_exact_scaled_bitmaps_with_an_outline_and_shadow() {
        let mut fonts = spleen();
        let advance = fonts.width("AB", 42.0);
        assert_eq!(advance.to_bits(), 48.0_f32.to_bits());
        let glyph = fonts.glyph('H', 42.0);
        assert!(glyph.fill.coverage.iter().all(|c| *c == 0 || *c == 255));
        assert_eq!((glyph.fill.width, glyph.fill.height), (24, 48));
        let (outline, shadow) = treatment(2);
        assert_eq!(glyph.halo.width, 24 + 2 * outline as usize);
        assert_eq!(glyph.shadow, 4);
        assert_eq!(shadow, 4);
        // Every inked fill pixel is inside the halo.
        let r = outline as usize;
        for y in 0..glyph.fill.height {
            for x in 0..glyph.fill.width {
                if glyph.fill.coverage[y * glyph.fill.width + x] != 0 {
                    assert_eq!(glyph.halo.coverage[(y + r) * glyph.halo.width + x + r], 255);
                }
            }
        }
        assert!(fonts.covers('\u{b0}') && fonts.covers('\u{e9}'));
        assert!(!fonts.covers('\u{4e2d}'));
    }

    #[test]
    fn builtin_face_measures_and_wraps_without_an_ellipsis() {
        let mut fonts = Fonts::new(Vec::new());
        assert!(!fonts.has_font());
        assert_eq!(fonts.width("ABC", 40.0).to_bits(), 108.0_f32.to_bits());
        let glyph = fonts.glyph('a', 40.0);
        assert_eq!((glyph.fill.width, glyph.fill.height), (30, 42));
        assert!(glyph.fill.coverage.contains(&255));

        let (lines, truncated) = fonts.wrap("one two three four five six seven", 40.0, &[400.0], 2);
        assert_eq!(lines.len(), 2);
        assert!(truncated);
        assert!(lines.iter().all(|l| !l.contains('\u{2026}')), "{lines:?}");
        for line in &lines {
            assert!(fonts.width(line, 40.0) <= 400.0, "{line}");
        }
    }

    #[test]
    fn cut_text_and_missing_glyphs_are_recorded_while_recording() {
        let mut fonts = spleen();
        fonts.record.start();
        let _ = fonts.wrap("one two three four", 42.0, &[300.0], 1);
        let _ = fonts.glyph('\u{4e2d}', 42.0);
        let _ = fonts.glyph('A', 42.0);
        let issues = fonts.record.finish();
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(matches!(issues[0], Issue::Cut { .. }));
        assert_eq!(issues[1], Issue::MissingGlyph { ch: '\u{4e2d}' });
        // Outside a recording nothing is kept.
        let _ = fonts.wrap("one two three four", 42.0, &[300.0], 1);
        fonts.record.start();
        assert!(fonts.record.finish().is_empty());
    }

    #[test]
    fn a_token_wider_than_the_line_is_split_not_lost() {
        let mut fonts = spleen();
        let (lines, truncated) = fonts.wrap(&"W".repeat(40), 42.0, &[480.0], 4);
        assert!(!truncated);
        assert_eq!(lines.concat(), "W".repeat(40));
    }

    #[test]
    fn unsafe_characters_are_removed() {
        assert_eq!(clean("a\u{202e}b\u{0}c\n\n d\u{200b}"), "abc d");
        assert_eq!(clean("  spaced   out  "), "spaced out");
    }
}
