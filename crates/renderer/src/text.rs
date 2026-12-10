//! Text: glyph rasterization, measurement and wrapping. Nothing here
//! shortens text: a run that does not fit is reported to the recorder
//! (`crate::validate`) so the page can be rejected, never drawn with an
//! ellipsis.
//!
//! Licensed faces are loaded from the font manifest: a narrow broadcast
//! display face for titles, tables, clock and lower line, a condensed text
//! face for paragraphs and credits, and a character-generator accent face.
//! A missing face falls back to another one, and with none at all the
//! built-in 5x7 bitmap face is used, so a page can always be drawn as text.

use std::collections::HashMap;

use crate::validate::{Issue, IssueLog};

/// Which face a run of text uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Proportional face for titles, body and ticker.
    Primary,
    /// Character-generator face (fallback only since v0.14).
    Accent,
    /// Narrow broadcast face for titles, headings, table rows, clock and
    /// the lower display line.
    Display,
}

pub struct Glyph {
    pub width: usize,
    pub height: usize,
    /// Offset of the bitmap's left edge from the pen position.
    pub left: i32,
    /// Offset of the bitmap's top edge above the baseline (positive is up).
    pub top: i32,
    pub advance: f32,
    pub coverage: Vec<u8>,
}

pub struct Fonts {
    primary: Option<fontdue::Font>,
    accent: Option<fontdue::Font>,
    display: Option<fontdue::Font>,
    builtin: HashMap<char, [u8; 7]>,
    cache: HashMap<(Face, char, u32), Glyph>,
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

impl Fonts {
    /// Build from font file bytes that have already passed hash verification.
    /// A face that fails to parse is treated as missing.
    pub fn new(primary: Option<Vec<u8>>, accent: Option<Vec<u8>>) -> Self {
        let parse = |bytes: Option<Vec<u8>>| {
            bytes.and_then(|b| fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).ok())
        };
        Self {
            primary: parse(primary),
            accent: parse(accent),
            display: None,
            builtin: builtin_table(),
            cache: HashMap::new(),
            smallest: None,
            record: IssueLog::default(),
        }
    }

    /// Add the display face (bytes already hash-verified). Without it,
    /// display text uses the primary face.
    pub fn with_display(mut self, display: Option<Vec<u8>>) -> Self {
        self.display = display
            .and_then(|b| fontdue::Font::from_bytes(b, fontdue::FontSettings::default()).ok());
        self.cache.clear();
        self
    }

    /// The smallest size any visible glyph was drawn at.
    pub fn smallest_drawn(&self) -> Option<f32> {
        self.smallest
    }

    pub fn has_display(&self) -> bool {
        self.display.is_some()
    }

    fn face_font(&self, face: Face) -> Option<&fontdue::Font> {
        match face {
            Face::Primary => self.primary.as_ref(),
            Face::Accent => self.accent.as_ref(),
            Face::Display => self.display.as_ref(),
        }
    }

    /// Faces to try for a character, in order.
    fn order(face: Face) -> [Face; 3] {
        match face {
            Face::Primary => [Face::Primary, Face::Display, Face::Accent],
            Face::Accent => [Face::Accent, Face::Primary, Face::Display],
            Face::Display => [Face::Display, Face::Primary, Face::Accent],
        }
    }

    pub fn has_primary(&self) -> bool {
        self.primary.is_some()
    }

    pub fn has_accent(&self) -> bool {
        self.accent.is_some()
    }

    /// The face that sets metrics for a run: the requested one, else the
    /// first available in its fallback order.
    fn font(&self, face: Face) -> Option<(Face, &fontdue::Font)> {
        Self::order(face)
            .into_iter()
            .find_map(|f| self.face_font(f).map(|font| (f, font)))
    }

    /// The accent face draws smaller than the primary at the same nominal
    /// size; scale it so mixed runs look even.
    fn effective_px(&self, face: Face, px: f32) -> f32 {
        if face == Face::Accent && self.accent.is_some() {
            px * 1.2
        } else {
            px
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "glyph cache keys round to quarter-pixel units with a minimum key of four and u32 saturation"
    )]
    pub fn glyph(&mut self, face: Face, ch: char, px: f32) -> &Glyph {
        if ch != ' ' {
            self.smallest = Some(self.smallest.map_or(px, |s| s.min(px)));
            if self.record.is_active() && !self.covers(ch) {
                self.record.push(Issue::MissingGlyph { ch });
            }
        }
        let key = (face, ch, (px * 4.0).round().max(4.0) as u32);
        if !self.cache.contains_key(&key) {
            // Bound the cache; pages use a small fixed set of sizes.
            if self.cache.len() > 8_192 {
                self.cache.clear();
            }
            let glyph = self.rasterize(face, ch, px);
            self.cache.insert(key, glyph);
        }
        &self.cache[&key]
    }

    /// Whether some loaded face, or the built-in face when none loaded, has
    /// a real glyph for `ch`.
    pub fn covers(&self, ch: char) -> bool {
        let faces = [&self.primary, &self.accent, &self.display];
        if faces.iter().all(|f| f.is_none()) {
            let upper = ch.to_uppercase().next().unwrap_or(ch);
            return ch == ' ' || self.builtin.contains_key(&upper);
        }
        faces
            .iter()
            .filter_map(|f| f.as_ref())
            .any(|font| font.lookup_glyph_index(ch) != 0)
    }

    fn rasterize(&self, face: Face, ch: char, px: f32) -> Glyph {
        // Prefer the requested face, then the others, then the bitmap.
        let mut fallback = None;
        for candidate in Self::order(face) {
            if let Some(font) = self.face_font(candidate) {
                let size = self.effective_px(candidate, px);
                if font.lookup_glyph_index(ch) != 0 {
                    return from_fontdue(font.rasterize(ch, size));
                }
                fallback.get_or_insert((font, size));
            }
        }
        match fallback {
            // No face covers the character: draw the font's missing-glyph box.
            Some((font, size)) => from_fontdue(font.rasterize_indexed(0, size)),
            None => self.builtin_glyph(ch, px),
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "bitmap scale is clamped to 1..=16, making glyphs at most 112px high with advances at most 96px"
    )]
    fn builtin_glyph(&self, ch: char, px: f32) -> Glyph {
        let scale = ((px / 10.0).round() as usize).clamp(1, 16);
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
        Glyph {
            width,
            height,
            left: 0,
            top: height as i32,
            advance: (6 * scale) as f32,
            coverage,
        }
    }

    /// Advance width of a run, after removing unsafe characters.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "bitmap scale is clamped to 1..=16 and run width is measured in f32 pixel units"
    )]
    pub fn width(&mut self, face: Face, text: &str, px: f32) -> f32 {
        if let Some((first, font)) = self.font(face) {
            // Metrics only; no rasterization needed to measure. Mirrors the
            // fallback order of `rasterize`.
            let size = self.effective_px(first, px);
            return text
                .chars()
                .filter_map(visible)
                .map(|ch| {
                    for candidate in Self::order(face) {
                        if let Some(other) = self.face_font(candidate)
                            && other.lookup_glyph_index(ch) != 0
                        {
                            return other
                                .metrics(ch, self.effective_px(candidate, px))
                                .advance_width;
                        }
                    }
                    font.metrics(ch, size).advance_width
                })
                .sum();
        }
        let scale = ((px / 10.0).round() as usize).clamp(1, 16);
        (text.chars().filter_map(visible).count() * 6 * scale) as f32
    }

    /// Break into lines no wider than `widths[i]` (the last width repeats).
    /// Returns at most `max_lines` whole lines and whether text was left
    /// over. Left-over text is never marked on screen: it is recorded as a
    /// cut (`Issue::Cut`) so the page fails validation.
    pub fn wrap(
        &mut self,
        face: Face,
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
            if self.width(face, &next, px) <= limit {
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
                        if head.is_empty() || self.width(face, &probe, px) <= limit {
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

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "glyph heights are raster metrics at the renderer font sizes, with the largest nominal size 128px"
)]
fn from_fontdue((metrics, coverage): (fontdue::Metrics, Vec<u8>)) -> Glyph {
    Glyph {
        width: metrics.width,
        height: metrics.height,
        left: metrics.xmin,
        top: metrics.height as i32 + metrics.ymin,
        advance: metrics.advance_width,
        coverage,
    }
}

/// Upper-case 5x7 bitmap face, used only when no licensed font loads.
const BUILTIN: &[(char, &str)] = &[
    ('A', "01110/10001/10001/11111/10001/10001/10001"),
    ('B', "11110/10001/10001/11110/10001/10001/11110"),
    ('C', "01110/10001/10000/10000/10000/10001/01110"),
    ('D', "11110/10001/10001/10001/10001/10001/11110"),
    ('E', "11111/10000/10000/11110/10000/10000/11111"),
    ('F', "11111/10000/10000/11110/10000/10000/10000"),
    ('G', "01110/10001/10000/10111/10001/10001/01111"),
    ('H', "10001/10001/10001/11111/10001/10001/10001"),
    ('I', "01110/00100/00100/00100/00100/00100/01110"),
    ('J', "00111/00010/00010/00010/00010/10010/01100"),
    ('K', "10001/10010/10100/11000/10100/10010/10001"),
    ('L', "10000/10000/10000/10000/10000/10000/11111"),
    ('M', "10001/11011/10101/10101/10001/10001/10001"),
    ('N', "10001/11001/10101/10011/10001/10001/10001"),
    ('O', "01110/10001/10001/10001/10001/10001/01110"),
    ('P', "11110/10001/10001/11110/10000/10000/10000"),
    ('Q', "01110/10001/10001/10001/10101/10010/01101"),
    ('R', "11110/10001/10001/11110/10100/10010/10001"),
    ('S', "01111/10000/10000/01110/00001/00001/11110"),
    ('T', "11111/00100/00100/00100/00100/00100/00100"),
    ('U', "10001/10001/10001/10001/10001/10001/01110"),
    ('V', "10001/10001/10001/10001/10001/01010/00100"),
    ('W', "10001/10001/10001/10101/10101/10101/01010"),
    ('X', "10001/10001/01010/00100/01010/10001/10001"),
    ('Y', "10001/10001/01010/00100/00100/00100/00100"),
    ('Z', "11111/00001/00010/00100/01000/10000/11111"),
    ('0', "01110/10001/10011/10101/11001/10001/01110"),
    ('1', "00100/01100/00100/00100/00100/00100/01110"),
    ('2', "01110/10001/00001/00010/00100/01000/11111"),
    ('3', "11110/00001/00001/01110/00001/00001/11110"),
    ('4', "00010/00110/01010/10010/11111/00010/00010"),
    ('5', "11111/10000/11110/00001/00001/10001/01110"),
    ('6', "00110/01000/10000/11110/10001/10001/01110"),
    ('7', "11111/00001/00010/00100/01000/01000/01000"),
    ('8', "01110/10001/10001/01110/10001/10001/01110"),
    ('9', "01110/10001/10001/01111/00001/00010/01100"),
    ('.', "00000/00000/00000/00000/00000/01100/01100"),
    (',', "00000/00000/00000/00000/01100/00100/01000"),
    (':', "00000/01100/01100/00000/01100/01100/00000"),
    (';', "00000/01100/01100/00000/01100/00100/01000"),
    ('-', "00000/00000/00000/11111/00000/00000/00000"),
    ('\u{2013}', "00000/00000/00000/11111/00000/00000/00000"),
    ('\u{2014}', "00000/00000/00000/11111/00000/00000/00000"),
    ('+', "00000/00100/00100/11111/00100/00100/00000"),
    ('/', "00001/00001/00010/00100/01000/10000/10000"),
    ('(', "00010/00100/01000/01000/01000/00100/00010"),
    (')', "01000/00100/00010/00010/00010/00100/01000"),
    ('%', "11001/11001/00010/00100/01000/10011/10011"),
    ('!', "00100/00100/00100/00100/00100/00000/00100"),
    ('?', "01110/10001/00001/00010/00100/00000/00100"),
    ('\'', "00100/00100/01000/00000/00000/00000/00000"),
    ('\u{2019}', "00100/00100/01000/00000/00000/00000/00000"),
    ('"', "01010/01010/00000/00000/00000/00000/00000"),
    ('&', "01100/10010/10100/01000/10101/10010/01101"),
    ('=', "00000/00000/11111/00000/11111/00000/00000"),
    ('_', "00000/00000/00000/00000/00000/00000/11111"),
    ('#', "01010/01010/11111/01010/11111/01010/01010"),
    ('<', "00010/00100/01000/10000/01000/00100/00010"),
    ('>', "01000/00100/00010/00001/00010/00100/01000"),
    ('*', "00000/00100/10101/01110/10101/00100/00000"),
    ('@', "01110/10001/10111/10101/10111/10000/01110"),
    ('\u{b7}', "00000/00000/00000/00100/00000/00000/00000"),
    ('\u{2026}', "00000/00000/00000/00000/00000/00000/10101"),
];

fn builtin_table() -> HashMap<char, [u8; 7]> {
    BUILTIN
        .iter()
        .map(|(ch, rows)| {
            let mut bits = [0u8; 7];
            for (index, row) in rows.split('/').take(7).enumerate() {
                bits[index] = u8::from_str_radix(row, 2).unwrap_or(0);
            }
            (*ch, bits)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_face_measures_and_wraps_without_an_ellipsis() {
        let mut fonts = Fonts::new(None, None);
        assert!(!fonts.has_primary());
        assert_eq!(
            fonts.width(Face::Primary, "ABC", 40.0).to_bits(),
            72.0_f32.to_bits()
        );
        let glyph = fonts.glyph(Face::Primary, 'a', 40.0);
        assert_eq!((glyph.width, glyph.height), (20, 28));
        assert!(glyph.coverage.contains(&255));

        let (lines, truncated) = fonts.wrap(
            Face::Primary,
            "one two three four five six seven",
            40.0,
            &[300.0],
            2,
        );
        assert_eq!(lines.len(), 2);
        assert!(truncated);
        assert!(lines.iter().all(|l| !l.contains('\u{2026}')), "{lines:?}");
        for line in &lines {
            assert!(fonts.width(Face::Primary, line, 40.0) <= 300.0, "{line}");
        }
    }

    #[test]
    fn cut_text_and_missing_glyphs_are_recorded_while_recording() {
        let mut fonts = Fonts::new(None, None);
        fonts.record.start();
        let _ = fonts.wrap(Face::Primary, "one two three four", 40.0, &[300.0], 1);
        let _ = fonts.glyph(Face::Primary, '\u{4e2d}', 40.0);
        let _ = fonts.glyph(Face::Primary, 'A', 40.0);
        let issues = fonts.record.finish();
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(matches!(issues[0], Issue::Cut { .. }));
        assert_eq!(issues[1], Issue::MissingGlyph { ch: '\u{4e2d}' });
        // Outside a recording nothing is kept.
        let _ = fonts.wrap(Face::Primary, "one two three four", 40.0, &[300.0], 1);
        fonts.record.start();
        assert!(fonts.record.finish().is_empty());
    }

    #[test]
    fn a_token_wider_than_the_line_is_split_not_lost() {
        let mut fonts = Fonts::new(None, None);
        let (lines, truncated) = fonts.wrap(Face::Primary, &"W".repeat(40), 40.0, &[480.0], 4);
        assert!(!truncated);
        assert_eq!(lines.concat(), "W".repeat(40));
    }

    #[test]
    fn unsafe_characters_are_removed() {
        assert_eq!(clean("a\u{202e}b\u{0}c\n\n d\u{200b}"), "abc d");
        assert_eq!(clean("  spaced   out  "), "spaced out");
    }
}
