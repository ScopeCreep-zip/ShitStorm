//! The caption band (04 z75): approved narration text, burned in above the
//! lower display line, inside its reserved `captions` region and nowhere
//! else. Narration splits captions into parts with the same measurement
//! (`Renderer::caption_fits`, through `station_narration::CaptionFit`), so
//! every part fits the band's line at its real pixel width. A caption that
//! does not fit is a bug upstream: it is never shortened or marked with an
//! ellipsis here.
//!
//! One line, not two (docs/08 C12 "Caption band"): two 36 px lines filled
//! the 86 px region to within a few pixels of its border, and on air the
//! box read as running into the credits band and the lower display line.

use crate::canvas::{BLACK, PALE_BLUE, Painter, WHITE};
use crate::text::Fonts;
use crate::{CAPTION_BOTTOM, CAPTION_TOP, HEIGHT, Renderer, SAFE_LEFT, SAFE_RIGHT, WIDTH};

/// Caption type: the ticker size, in the condensed text face.
pub const CAPTION_PX: f32 = crate::geometry::TICKER_PX;
/// Lines the band shows at once.
pub const CAPTION_LINES: usize = 1;
/// Usable line width: the title-safe width less the band's padding.
#[expect(
    clippy::cast_precision_loss,
    reason = "the title-safe width is 1728 pixels"
)]
pub const CAPTION_WIDTH: f32 = (SAFE_RIGHT - SAFE_LEFT - 64) as f32;

/// The band's lines for `text`, and whether it fits them.
pub(crate) fn layout(fonts: &mut Fonts, text: &str) -> (Vec<String>, bool) {
    // Measuring for narration must not count as a cut on a page being
    // validated, so the wrap runs outside any recording.
    let recording = fonts.record.pause();
    let (lines, truncated) = fonts.wrap(text, CAPTION_PX, &[CAPTION_WIDTH], CAPTION_LINES);
    fonts.record.resume(recording);
    (lines, !truncated)
}

impl Renderer {
    /// Whether `text` fits the caption band's line whole.
    pub fn caption_fits(&mut self, text: &str) -> bool {
        layout(&mut self.fonts, text).1
    }

    /// Captions that did not fit the band since the renderer was created;
    /// each is a narration bug (debug builds stop on the first).
    pub fn caption_overflows(&self) -> u64 {
        self.caption_overflows
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "caption coordinates fit the 1920x1080 frame"
    )]
    pub(crate) fn draw_caption(&mut self, caption: &str, out: &mut [u8]) {
        let (lines, fits) = layout(&mut self.fonts, caption);
        debug_assert!(fits, "caption overflows the band: `{caption}`");
        if !fits {
            self.caption_overflows += 1;
        }
        let mut painter = Painter::new(out, WIDTH, HEIGHT, &mut self.fonts);
        let (left, width) = (SAFE_LEFT, SAFE_RIGHT - SAFE_LEFT);
        painter.rect(
            left,
            CAPTION_TOP,
            width,
            CAPTION_BOTTOM - CAPTION_TOP,
            BLACK,
        );
        painter.outline(
            left,
            CAPTION_TOP,
            width,
            CAPTION_BOTTOM - CAPTION_TOP,
            3,
            PALE_BLUE,
        );
        let center = (SAFE_LEFT + SAFE_RIGHT) as f32 / 2.0;
        for line in &lines {
            let x = center - painter.measure(line, CAPTION_PX) / 2.0;
            painter.text_flat(line, x, CAPTION_TOP as f32 + 52.0, CAPTION_PX, WHITE);
        }
    }
}

/// The renderer's caption measurement for the narration compiler.
impl station_narration::CaptionFit for Renderer {
    fn fits(&mut self, text: &str) -> bool {
        self.caption_fits(text)
    }
}

/// The band measurement on borrowed fonts, for use while other renderer
/// fields are borrowed.
pub(crate) struct Band<'a>(pub &'a mut Fonts);

impl station_narration::CaptionFit for Band<'_> {
    fn fits(&mut self, text: &str) -> bool {
        layout(self.0, text).1
    }
}
