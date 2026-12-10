//! Drawing primitives over a tightly packed opaque RGBA buffer.

mod animate;
mod shapes;

pub use animate::{LOOP_TICKS, Loop};

use crate::assets::Icon;
use crate::text::{Fonts, Mask, visible};

pub type Rgb = [u8; 3];

#[derive(Clone, Copy)]
enum Pass {
    Fill,
    Halo,
    Shadow,
}

// Palette from the art direction in design/PacketWeather-v0.21/05-assets-audio.md.
pub const DEEP_BLUE: Rgb = [0x10, 0x25, 0x4b];
pub const MID_BLUE: Rgb = [0x28, 0x5b, 0x96];
pub const PALE_BLUE: Rgb = [0xd6, 0xe6, 0xf5];
pub const CREAM: Rgb = [0xff, 0xf0, 0xc8];
pub const GOLD: Rgb = [0xe9, 0xba, 0x52];
pub const GRAY: Rgb = [0xa8, 0xb4, 0xc4];
pub const ALERT_RED: Rgb = [0xb8, 0x32, 0x42];
pub const WARNING_ORANGE: Rgb = [0xf0, 0xa3, 0x49];
pub const WHITE: Rgb = [0xff, 0xff, 0xff];
pub const BLACK: Rgb = [0x00, 0x00, 0x00];
pub const INK: Rgb = [0x08, 0x12, 0x28];

// WeatherSTAR 4000 family (05 "Art direction", references R02-R09). The
// frame colours are sampled from the R08 off-air capture (TWCClassics, the
// best exposed of R02, R03, R04 and R08) and corrected for its studio-swing
// levels, video black at 16 and white at 235 decoded as full range:
// c = (sample - 16) * 255 / 219. The corrected values agree with ws4kp's
// recreation within a few steps (docs/08 C12).
/// Top strip and clock field: indigo-purple (R08 (32, 21, 83); ws4kp
/// #1C0A57). The clock field continues the top strip, as in R03 and R08.
pub const TOP_INDIGO: Rgb = [0x13, 0x06, 0x4e];
pub const CLOCK_FIELD: Rgb = TOP_INDIGO;
/// Heading field: orange at the top (R08 row 38: (189, 100, 34)), through
/// brown (row 54: (149, 82, 47)) to purple at its foot (row 86:
/// (74, 43, 67); ws4kp #C05C03, #833E22, #48213F).
pub const HEADING_HI: Rgb = [0xc9, 0x62, 0x15];
pub const HEADING_LO: Rgb = [0x9b, 0x4d, 0x24];
pub const HEADING_FOOT: Rgb = [0x44, 0x1f, 0x3b];
/// Frame sides beside the panel: purple at the top (R08 (52, 30, 76)) to
/// orange at the foot (R08 (199, 101, 40); ws4kp #2E1251 to #C15C02).
pub const SIDE_HI: Rgb = [0x2a, 0x10, 0x46];
pub const SIDE_LO: Rgb = [0xd5, 0x63, 0x1c];
/// Recessed content panel, banded from top to bottom.
pub const PANEL_HI: Rgb = [0x2a, 0x46, 0x98];
pub const PANEL_LO: Rgb = [0x13, 0x28, 0x62];
/// Inset bevel: dark upper-left edge, light lower-right edge, mid frame.
pub const BEVEL_DARK: Rgb = [0x06, 0x0e, 0x2a];
pub const BEVEL_LIGHT: Rgb = [0x9a, 0xb2, 0xe6];
pub const PANEL_FRAME: Rgb = [0x4a, 0x68, 0xbe];
/// Page titles: pale yellow, hard black shadow.
pub const TITLE_YELLOW: Rgb = [0xff, 0xe0, 0x6a];
/// Lower display line.
pub const LOWER_BLUE: Rgb = [0x22, 0x3c, 0x86];
/// Exceptional bulletin field (R06), banded.
pub const BULLETIN_HI: Rgb = [0x8a, 0x26, 0x16];
pub const BULLETIN_LO: Rgb = [0x66, 0x1a, 0x0e];
/// Map layers (R05; `production/geography.json` `water_rgb`, `land_rgb`,
/// `border_rgb`, `selected_region_rgb`): blue water, gray land, dark
/// outlines, and the yellow of a selected area.
pub const MAP_WATER: Rgb = [0x27, 0x4d, 0x8c];
pub const MAP_LAND: Rgb = [0x9b, 0xa1, 0xa5];
pub const MAP_BORDER: Rgb = [0x46, 0x4d, 0x59];
pub const MAP_SELECTED: Rgb = [0xe4, 0xd4, 0x5e];

/// Status marks. Each status pairs one of these with a written label, so
/// meaning never depends on colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Ring,
    RingDot,
    Diamond,
    TriangleOutline,
    Triangle,
    TriangleBang,
    Octagon,
    Square,
    ArrowUp,
    /// Hollow square with a question mark.
    Question,
}

/// Linear mix of two colours, `t` in 0..=1.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the interpolation fraction is in 0..=1, so rounded channels fit in 0..=255"
)]
pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let channel =
        |i: usize| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8;
    [channel(0), channel(1), channel(2)]
}

pub struct Painter<'a> {
    pub data: &'a mut [u8],
    pub width: usize,
    pub height: usize,
    pub fonts: &'a mut Fonts,
    /// Rectangles, text and sprites are confined to this box
    /// (left, top, right, bottom), so content can never leave its panel.
    clip: [i32; 4],
    /// How far a page's footer is raised to make room for the z80 strip;
    /// body layouts end this much higher.
    pub raise: f32,
    /// Icon loops drawn on this surface, played per frame (`animate`).
    pub loops: Vec<Loop>,
    /// The page's block start, so a date in another year carries its year
    /// (`pages::cg::date`); set by `pages::render`.
    pub today_unix: i64,
}

impl<'a> Painter<'a> {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "renderer surfaces are 1920x1080 or ticker strips at most 54,000x48"
    )]
    pub fn new(data: &'a mut [u8], width: usize, height: usize, fonts: &'a mut Fonts) -> Self {
        debug_assert!(data.len() >= width * height * 4);
        Self {
            data,
            width,
            height,
            fonts,
            clip: [0, 0, width as i32, height as i32],
            raise: 0.0,
            loops: Vec::new(),
            today_unix: 0,
        }
    }

    /// Confine later drawing to a box, itself limited to the surface.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "renderer surfaces are 1920x1080 or ticker strips at most 54,000x48"
    )]
    pub fn set_clip(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        self.clip = [
            left.clamp(0, self.width as i32),
            top.clamp(0, self.height as i32),
            right.clamp(0, self.width as i32),
            bottom.clamp(0, self.height as i32),
        ];
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "renderer surfaces are 1920x1080 or ticker strips at most 54,000x48"
    )]
    pub fn clear_clip(&mut self) {
        self.clip = [0, 0, self.width as i32, self.height as i32];
    }

    /// Fill an axis-aligned rectangle, clipped.
    #[expect(
        clippy::cast_sign_loss,
        reason = "coordinates are clamped to the nonnegative surface clip before indexing"
    )]
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        let [left, top, right, bottom] = self.clip;
        let x0 = x.clamp(left, right) as usize;
        let x1 = x.saturating_add(w).clamp(left, right) as usize;
        let y0 = y.clamp(top, bottom) as usize;
        let y1 = y.saturating_add(h).clamp(top, bottom) as usize;
        if x0 >= x1 {
            return;
        }
        let pixel = [color[0], color[1], color[2], 255];
        for row in y0..y1 {
            let start = (row * self.width + x0) * 4;
            let end = (row * self.width + x1) * 4;
            for px in self.data[start..end].as_chunks_mut::<4>().0 {
                px.copy_from_slice(&pixel);
            }
        }
    }

    /// A rectangular outline of thickness `t`, drawn inside the bounds.
    pub fn outline(&mut self, x: i32, y: i32, width: i32, height: i32, thickness: i32, color: Rgb) {
        self.rect(x, y, width, thickness, color);
        self.rect(x, y + height - thickness, width, thickness, color);
        self.rect(x, y, thickness, height, color);
        self.rect(x + width - thickness, y, thickness, height, color);
    }

    /// Vertical gradient in hard horizontal bands of `band` pixels: the
    /// restrained banding of the period, no dithering or noise.
    #[expect(
        clippy::cast_precision_loss,
        reason = "the renderer divides at most 1080 frame rows into bands"
    )]
    pub fn bands(
        &mut self,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        top: Rgb,
        bottom: Rgb,
        band: i32,
    ) {
        let band = band.max(1);
        let count = (height + band - 1) / band;
        for index in 0..count {
            let fraction = if count > 1 {
                index as f32 / (count - 1) as f32
            } else {
                0.0
            };
            let top_y = y + index * band;
            let height = band.min(y + height - top_y);
            self.rect(x, top_y, width, height, mix(top, bottom, fraction));
        }
    }

    /// Square inset bevel drawn inside the bounds: dark top and left edge,
    /// light bottom and right edge, then a mid-tone frame.
    pub fn bevel_inset(&mut self, x: i32, y: i32, width: i32, height: i32, thickness: i32) {
        self.rect(x, y, width, thickness, BEVEL_DARK);
        self.rect(x, y, thickness, height, BEVEL_DARK);
        self.rect(x, y + height - thickness, width, thickness, BEVEL_LIGHT);
        self.rect(
            x + width - thickness,
            y + thickness,
            thickness,
            height - thickness,
            BEVEL_LIGHT,
        );
        self.outline(
            x + thickness,
            y + thickness,
            width - 2 * thickness,
            height - 2 * thickness,
            thickness,
            PANEL_FRAME,
        );
    }

    /// Raised square bevel (light top-left, dark bottom-right).
    pub fn bevel_raised(&mut self, x: i32, y: i32, width: i32, height: i32, thickness: i32) {
        self.rect(x, y + height - thickness, width, thickness, BEVEL_DARK);
        self.rect(x + width - thickness, y, thickness, height, BEVEL_DARK);
        self.rect(x, y, width - thickness, thickness, BEVEL_LIGHT);
        self.rect(x, y, thickness, height - thickness, BEVEL_LIGHT);
    }

    /// Recessed content panel: banded deep blue with a square inset bevel.
    pub fn panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // 60-pixel bands keep band edges out of the footer's text rows.
        self.bands(x, y, w, h, PANEL_HI, PANEL_LO, 60);
        self.bevel_inset(x, y, w, h, 4);
    }

    /// Copy an opaque RGBA image to (`x`, `y`), clipped.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        reason = "the 1722x592 map and 26px legend swatches fit i32, and destination offsets are clipped before indexing"
    )]
    pub fn blit(&mut self, rgba: &[u8], w: usize, h: usize, x: i32, y: i32) {
        let [left, top, right, bottom] = self.clip;
        if rgba.len() < w * h * 4 {
            return;
        }
        let x0 = x.max(left);
        let x1 = (x + w as i32).min(right);
        if x0 >= x1 {
            return;
        }
        for row in 0..h as i32 {
            let py = y + row;
            if py < top || py >= bottom {
                continue;
            }
            let src = &rgba[(row as usize * w + (x0 - x) as usize) * 4..][..(x1 - x0) as usize * 4];
            let at = (py as usize * self.width + x0 as usize) * 4;
            self.data[at..at + src.len()].copy_from_slice(src);
        }
    }

    /// Blend one glyph mask with its top-left corner at (`gx`, `gy`).
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        reason = "glyph masks are a few hundred pixels across on surfaces at most 54,000px wide, clipped offsets are nonnegative, and blended channels fit in 0..=255"
    )]
    fn blend(
        data: &mut [u8],
        width: usize,
        clip: [i32; 4],
        mask: &Mask,
        (gx, gy): (i32, i32),
        color: Rgb,
    ) {
        let [left, top, right, bottom] = clip;
        for row in 0..mask.height as i32 {
            let y = gy + row;
            if y < top || y >= bottom {
                continue;
            }
            let col0 = (left - gx).max(0);
            let col1 = (right - gx).min(mask.width as i32);
            if col0 >= col1 {
                continue;
            }
            let src = &mask.coverage[row as usize * mask.width..][..mask.width];
            let dst_start = (y as usize * width + (gx + col0) as usize) * 4;
            let dst = &mut data[dst_start..dst_start + ((col1 - col0) as usize) * 4];
            for (px_out, cov) in dst
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(&src[col0 as usize..col1 as usize])
            {
                let a = u32::from(*cov);
                if a == 0 {
                    continue;
                }
                let inv = 255 - a;
                for channel in 0..3 {
                    let value = u32::from(color[channel]) * a + u32::from(px_out[channel]) * inv;
                    px_out[channel] = ((value + 127) / 255) as u8;
                }
                px_out[3] = 255;
            }
        }
    }

    /// One pass over a run: each glyph's fill, halo or shadow (the halo
    /// moved down and right). Returns the pen position after the run.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "pen positions are on surfaces at most 54,000px wide"
    )]
    fn glyphs(
        &mut self,
        text: &str,
        x: f32,
        baseline: f32,
        px: f32,
        color: Rgb,
        pass: Pass,
    ) -> f32 {
        let mut pen = x;
        let (clip, width) = (self.clip, self.width);
        for ch in text.chars().filter_map(visible) {
            let glyph = self.fonts.glyph(ch, px);
            let (mask, shift) = match pass {
                Pass::Fill => (&glyph.fill, 0),
                Pass::Halo => (&glyph.halo, 0),
                Pass::Shadow => (&glyph.halo, glyph.shadow),
            };
            let gx = (pen + mask.left as f32).round() as i32 + shift;
            let gy = baseline.round() as i32 - mask.top + shift;
            Self::blend(self.data, width, clip, mask, (gx, gy), color);
            pen += glyph.advance;
        }
        pen
    }

    /// Lettering in the WeatherSTAR 4000 treatment: a hard black drop
    /// shadow down and right, a black outline, then the fill. Each pass
    /// covers the whole run before the next, so an outline never cuts into
    /// the neighbouring letter. Returns the pen position after the run.
    pub fn text(&mut self, text: &str, x: f32, baseline: f32, px: f32, color: Rgb) -> f32 {
        self.glyphs(text, x, baseline, px, BLACK, Pass::Shadow);
        self.glyphs(text, x, baseline, px, BLACK, Pass::Halo);
        let end = self.glyphs(text, x, baseline, px, color, Pass::Fill);
        self.note_text(text, x, end, baseline, px);
        end
    }

    /// Text without a shadow, for dark-on-light labels.
    pub fn text_flat(&mut self, text: &str, x: f32, baseline: f32, px: f32, color: Rgb) -> f32 {
        let end = self.glyphs(text, x, baseline, px, color, Pass::Fill);
        self.note_text(text, x, end, baseline, px);
        end
    }

    /// Tell the validation recorder where a run went: its box from cap
    /// height to descender, checked against the clip and, on a full frame,
    /// the title-safe area.
    #[expect(
        clippy::cast_precision_loss,
        reason = "clip and safe-area edges are pixel coordinates of surfaces at most 54,000px wide"
    )]
    fn note_text(&mut self, text: &str, left: f32, right: f32, baseline: f32, px: f32) {
        if !self.fonts.record.is_active() {
            return;
        }
        let [c_left, c_top, c_right, c_bottom] = self.clip.map(|v| v as f32);
        let mut bounds = [c_left, c_top, c_right, c_bottom];
        if self.width == crate::WIDTH && self.height == crate::HEIGHT {
            bounds[0] = bounds[0].max(crate::SAFE_LEFT as f32);
            bounds[2] = bounds[2].min(crate::SAFE_RIGHT as f32);
        }
        let (ascent, descent) = self.fonts.vertical(px);
        let rect = [left, baseline - ascent, right, baseline + descent];
        self.fonts.record.text(text, rect, bounds);
    }

    pub fn text_right(
        &mut self,
        text: &str,
        right: f32,
        baseline: f32,
        px: f32,
        color: Rgb,
    ) -> f32 {
        let x = right - self.fonts.width(text, px);
        self.text(text, x, baseline, px, color);
        x
    }

    pub fn text_center(&mut self, text: &str, center: f32, baseline: f32, px: f32, color: Rgb) {
        let x = center - self.fonts.width(text, px) / 2.0;
        self.text(text, x, baseline, px, color);
    }

    pub fn measure(&mut self, text: &str, px: f32) -> f32 {
        self.fonts.width(text, px)
    }

    /// The largest of `sizes` at which `text` fits `max_width`, or `None`.
    pub fn fit(&mut self, text: &str, sizes: &[f32], max_width: f32) -> Option<f32> {
        sizes
            .iter()
            .copied()
            .find(|px| self.fonts.width(text, *px) <= max_width)
    }

    /// Whether `text` fits `max_width` at `px`; when it does not, the run is
    /// recorded as cut for validation.
    pub fn fits_whole(&mut self, text: &str, px: f32, max_width: f32) -> bool {
        let fits = self.fonts.width(text, px) <= max_width;
        if !fits {
            self.fonts.record.push(crate::validate::Issue::Cut {
                text: text.to_string(),
            });
        }
        fits
    }

    /// Draw one line only if it fits `max_width` whole. A line that does not
    /// fit is not drawn and is recorded as cut, so validation rejects the
    /// page; it is never shortened. Returns the pen position.
    pub fn text_whole(
        &mut self,
        text: &str,
        x: f32,
        baseline: f32,
        px: f32,
        max_width: f32,
        color: Rgb,
    ) -> f32 {
        if !self.fits_whole(text, px, max_width) {
            return x;
        }
        self.text(text, x, baseline, px, color)
    }

    /// Draw wrapped lines; returns (lines drawn, whether text was cut).
    #[expect(
        clippy::too_many_arguments,
        reason = "face, text, position, size, leading, width, line limit and colour are independent inputs of one text run"
    )]
    #[expect(
        clippy::cast_precision_loss,
        reason = "the renderer caps paragraphs to the lines that fit inside the 1080px frame"
    )]
    pub fn paragraph(
        &mut self,
        text: &str,
        x: f32,
        first_baseline: f32,
        px: f32,
        line_height: f32,
        max_width: f32,
        max_lines: usize,
        color: Rgb,
    ) -> (usize, bool) {
        let (lines, truncated) = self.fonts.wrap(text, px, &[max_width], max_lines);
        for (index, line) in lines.iter().enumerate() {
            self.text(
                line,
                x,
                first_baseline + index as f32 * line_height,
                px,
                color,
            );
        }
        (lines.len(), truncated)
    }

    /// Integer-scaled sprite, nearest neighbour, alpha blended.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        reason = "loaded sprites are at most 256px per side, renderer scales are at most nine, and destination pixels are clipped before indexing"
    )]
    pub fn icon(&mut self, icon: &Icon, x: i32, y: i32, scale: usize) {
        let scale = scale.max(1);
        for sy in 0..icon.height {
            for sx in 0..icon.width {
                let src = &icon.rgba[(sy * icon.width + sx) * 4..][..4];
                let alpha = u32::from(src[3]);
                if alpha == 0 {
                    continue;
                }
                let inv = 255 - alpha;
                for dy in 0..scale {
                    let py = y + (sy * scale + dy) as i32;
                    if py < self.clip[1] || py >= self.clip[3] {
                        continue;
                    }
                    for dx in 0..scale {
                        let px = x + (sx * scale + dx) as i32;
                        if px < self.clip[0] || px >= self.clip[2] {
                            continue;
                        }
                        let at = (py as usize * self.width + px as usize) * 4;
                        let dst = &mut self.data[at..at + 4];
                        for channel in 0..3 {
                            // Source is premultiplied.
                            let value =
                                u32::from(src[channel]) + u32::from(dst[channel]) * inv / 255;
                            dst[channel] = value.min(255) as u8;
                        }
                        dst[3] = 255;
                    }
                }
            }
        }
    }
}
