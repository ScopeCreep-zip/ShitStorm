//! Built-in sources so `station-playout` runs before the renderer and audio
//! crates exist, and so the encode chain can be measured against known input:
//! colour bars and a grey ramp for colourimetry, a moving block and a frame
//! counter for continuity, and a one-frame flash with a simultaneous click
//! once a second for audio/video sync.

use std::sync::Arc;

use station_contracts::media::{AudioSource, FrameSource};

use crate::controls::Controls;

/// 100% colour bars, left to right.
pub const BAR_COLOURS: [[u8; 3]; 8] = [
    [255, 255, 255],
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 0, 0],
    [0, 0, 255],
    [0, 0, 0],
];

/// Tone level: -18 dBFS peak.
pub const TONE_AMPLITUDE: f32 = 0.125_892_54;
pub const TONE_HZ: u32 = 1_000;
/// The sync click: a 6 kHz square burst, much louder than the tone.
pub const CLICK_AMPLITUDE: f32 = 0.8;
pub const CLICK_SAMPLES: u64 = 96;

const DIGITS: [[u8; 7]; 10] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ],
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
    ],
    [
        0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ],
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
    ],
];

/// Where things are in the test picture, in pixels. Shared with the tests
/// that decode the encoded output and look for them.
#[derive(Debug, Clone, Copy)]
pub struct PatternLayout {
    pub width: usize,
    pub height: usize,
    /// Bars occupy rows `0..bars_bottom`.
    pub bars_bottom: usize,
    /// The 0..255 grey ramp occupies rows `bars_bottom..ramp_bottom`.
    pub ramp_bottom: usize,
    /// The flash box: black, white for one frame at the top of each second.
    pub flash: Rect,
    pub digits_x: usize,
    pub digits_y: usize,
    pub digit_scale: usize,
    pub block_size: usize,
    pub block_y: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl PatternLayout {
    pub fn new(width: usize, height: usize) -> Self {
        let bars_bottom = height * 2 / 3;
        let ramp_bottom = bars_bottom + height / 12;
        Self {
            width,
            height,
            bars_bottom,
            ramp_bottom,
            flash: Rect {
                x: width / 24,
                y: height * 39 / 50,
                w: width / 6,
                h: height * 9 / 50,
            },
            digits_x: width / 4,
            digits_y: height * 4 / 5,
            digit_scale: (width / 192).max(1),
            block_size: width / 24,
            block_y: height / 3 - width / 48,
        }
    }

    pub fn bar_width(&self) -> usize {
        self.width / BAR_COLOURS.len()
    }

    /// Left edge of the moving block at a frame.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "The moving block position is reduced modulo the usable width, which is a usize"
    )]
    pub fn block_x(&self, frame_in_block: u64) -> usize {
        ((frame_in_block * 8) % (self.width - self.block_size) as u64) as usize
    }
}

fn fill_rect(out: &mut [u8], width: usize, rect: Rect, rgb: [u8; 3]) {
    for row in rect.y..rect.y + rect.h {
        let start = (row * width + rect.x) * 4;
        for pixel in out[start..start + rect.w * 4].as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
}

fn draw_digit(
    out: &mut [u8],
    width: usize,
    x: usize,
    y: usize,
    scale: usize,
    digit: u8,
    rgb: [u8; 3],
) {
    for (row, bits) in DIGITS[usize::from(digit % 10)].iter().enumerate() {
        for col in 0..5 {
            if bits & (0b10000 >> col) != 0 {
                let cell = Rect {
                    x: x + col * scale,
                    y: y + row * scale,
                    w: scale,
                    h: scale,
                };
                fill_rect(out, width, cell, rgb);
            }
        }
    }
}

/// Draw `value` zero-padded to `digits` places; returns the x after the text.
fn draw_number(
    out: &mut [u8],
    layout: &PatternLayout,
    x: usize,
    value: u64,
    digits: u32,
    rgb: [u8; 3],
) -> usize {
    let scale = layout.digit_scale;
    let mut cursor = x;
    for place in (0..digits).rev() {
        let digit = (value / 10u64.pow(place) % 10) as u8;
        draw_digit(
            out,
            layout.width,
            cursor,
            layout.digits_y,
            scale,
            digit,
            rgb,
        );
        cursor += 6 * scale;
    }
    cursor
}

/// The test pattern numbers its frames in blocks of this many seconds; it
/// has no programme of its own to pace.
const TEST_BLOCK_SECONDS: u64 = 600;

/// Colour bars, grey ramp, moving block, block and frame numbers, sync flash.
pub struct TestPattern {
    layout: PatternLayout,
    fps: u64,
    background: Vec<u8>,
    fallback: Vec<u8>,
    controls: Option<Arc<Controls>>,
}

impl TestPattern {
    pub fn new(width: usize, height: usize, fps: u32) -> Self {
        let layout = PatternLayout::new(width, height);
        let mut background = vec![0u8; width * height * 4];
        fill_rect(
            &mut background,
            width,
            Rect {
                x: 0,
                y: 0,
                w: width,
                h: height,
            },
            [0, 0, 0],
        );
        let bar = layout.bar_width();
        for (index, colour) in BAR_COLOURS.iter().enumerate() {
            let rect = Rect {
                x: index * bar,
                y: 0,
                w: bar,
                h: layout.bars_bottom,
            };
            fill_rect(&mut background, width, rect, *colour);
        }
        for x in 0..width {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "x is strictly less than width, so the ramp level is in 0 through 255"
            )]
            let level = (x * 255 / (width - 1)) as u8;
            let rect = Rect {
                x,
                y: layout.bars_bottom,
                w: 1,
                h: layout.ramp_bottom - layout.bars_bottom,
            };
            fill_rect(&mut background, width, rect, [level, level, level]);
        }
        Self {
            layout,
            fps: u64::from(fps),
            background,
            fallback: crate::slate::render(width, height, "Test signal", None),
            controls: None,
        }
    }

    /// Show the holding picture while the operator's `force-fallback` flag is
    /// set, as a real source would switch to its fallback programme.
    pub fn with_controls(mut self, controls: Arc<Controls>) -> Self {
        self.controls = Some(controls);
        self
    }

    pub fn layout(&self) -> PatternLayout {
        self.layout
    }

    /// True on the frame that carries the flash (and whose first sample
    /// carries the click).
    pub fn is_flash_frame(&self, frame_in_block: u64) -> bool {
        frame_in_block.is_multiple_of(self.fps)
    }
}

impl FrameSource for TestPattern {
    fn render(&mut self, frame: u64, out: &mut [u8]) -> bool {
        let block_frames = TEST_BLOCK_SECONDS * self.fps;
        let (block_index, frame_in_block) = (frame / block_frames, frame % block_frames);
        if self.controls.as_ref().is_some_and(|c| c.force_fallback()) {
            out.copy_from_slice(&self.fallback);
            return frame_in_block == 0;
        }
        out.copy_from_slice(&self.background);
        let layout = &self.layout;
        let block = Rect {
            x: layout.block_x(frame_in_block),
            y: layout.block_y,
            w: layout.block_size,
            h: layout.block_size,
        };
        fill_rect(out, layout.width, block, [128, 128, 128]);
        if self.is_flash_frame(frame_in_block) {
            fill_rect(out, layout.width, layout.flash, [255, 255, 255]);
        }
        let white = [235, 235, 235];
        let after_block = draw_number(out, layout, layout.digits_x, block_index, 8, white);
        draw_number(
            out,
            layout,
            after_block + 4 * layout.digit_scale,
            frame_in_block,
            5,
            white,
        );
        frame_in_block == 0
    }
}

/// 1 kHz at -18 dBFS, optionally with a click on the first samples of every
/// second. Phase is a function of the absolute sample index, so the tone is
/// continuous across blocks, restarts and silence-filled gaps.
pub struct TestTone {
    sample_rate: u64,
    click: bool,
}

impl TestTone {
    pub fn new(sample_rate: u32, click: bool) -> Self {
        Self {
            sample_rate: u64::from(sample_rate),
            click,
        }
    }

    pub fn sample(&self, index: u64) -> f32 {
        let in_second = index % self.sample_rate;
        if self.click && in_second < CLICK_SAMPLES {
            // 6 kHz square at 48 kHz: four samples up, four down.
            let period = (self.sample_rate / 6_000).max(2);
            return if in_second % period < period / 2 {
                CLICK_AMPLITUDE
            } else {
                -CLICK_AMPLITUDE
            };
        }
        let phase = (in_second * u64::from(TONE_HZ)) % self.sample_rate;
        #[expect(
            clippy::cast_precision_loss,
            reason = "The test tone converts its sample phase to radians at f32 PCM precision"
        )]
        let radians = phase as f32 / self.sample_rate as f32 * std::f32::consts::TAU;
        TONE_AMPLITUDE * radians.sin()
    }
}

impl AudioSource for TestTone {
    fn fill(&mut self, first_sample: u64, out: &mut [f32]) {
        for (offset, pair) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let value = self.sample(first_sample + offset as u64);
            pair[0] = value;
            pair[1] = value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 384;
    const H: usize = 216;

    fn pixel(frame: &[u8], x: usize, y: usize) -> [u8; 4] {
        let at = (y * W + x) * 4;
        [frame[at], frame[at + 1], frame[at + 2], frame[at + 3]]
    }

    fn render(source: &mut TestPattern, block: u64, frame: u64) -> Vec<u8> {
        let mut out = vec![0x55; W * H * 4];
        source.render(block * TEST_BLOCK_SECONDS * source.fps + frame, &mut out);
        out
    }

    #[test]
    fn pattern_fills_the_frame_with_opaque_pixels_and_known_bars() {
        let mut source = TestPattern::new(W, H, 30);
        let frame = render(&mut source, 123, 45);
        assert!(
            frame.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "every pixel is opaque"
        );
        let layout = source.layout();
        for (index, colour) in BAR_COLOURS.iter().enumerate() {
            let x = index * layout.bar_width() + layout.bar_width() / 2;
            assert_eq!(pixel(&frame, x, 10), [colour[0], colour[1], colour[2], 255]);
        }
        // Ramp runs black to white.
        let ramp_y = usize::midpoint(layout.bars_bottom, layout.ramp_bottom);
        assert_eq!(pixel(&frame, 0, ramp_y)[0], 0);
        assert_eq!(pixel(&frame, W - 1, ramp_y)[0], 255);
    }

    #[test]
    fn flash_appears_on_exactly_one_frame_per_second() {
        let mut source = TestPattern::new(W, H, 30);
        let layout = source.layout();
        let (fx, fy) = (
            layout.flash.x + layout.flash.w / 2,
            layout.flash.y + layout.flash.h / 2,
        );
        let lit: Vec<u64> = (0..90)
            .filter(|f| pixel(&render(&mut source, 0, *f), fx, fy)[0] == 255)
            .collect();
        assert_eq!(lit, [0, 30, 60]);
    }

    #[test]
    fn block_moves_and_numbers_change() {
        let mut source = TestPattern::new(W, H, 30);
        let layout = source.layout();
        let a = render(&mut source, 7, 100);
        let b = render(&mut source, 7, 101);
        let c = render(&mut source, 8, 100);
        assert_ne!(a, b, "consecutive frames differ");
        assert_ne!(a, c, "the block number is drawn");
        assert_eq!(
            a,
            render(&mut source, 7, 100),
            "rendering is a pure function of the position"
        );
        let y = layout.block_y + layout.block_size / 2;
        assert_eq!(pixel(&a, layout.block_x(100) + 1, y), [128, 128, 128, 255]);
        assert_eq!(layout.block_x(101) - layout.block_x(100), 8);
    }

    #[test]
    fn digits_are_distinct_glyphs() {
        for (index, glyph) in DIGITS.iter().enumerate() {
            assert!(
                DIGITS.iter().skip(index + 1).all(|other| other != glyph),
                "digit {index} has a twin"
            );
        }
        assert!(DIGITS.iter().flatten().all(|row| *row < 32));
    }

    #[test]
    fn force_fallback_flag_reaches_the_source() {
        let controls = Arc::new(Controls::new());
        let mut source = TestPattern::new(W, H, 30).with_controls(Arc::clone(&controls));
        let normal = render(&mut source, 1, 1);
        controls.set_force_fallback(true);
        assert_eq!(
            render(&mut source, 1, 1),
            crate::slate::render(W, H, "Test signal", None)
        );
        controls.set_force_fallback(false);
        assert_eq!(render(&mut source, 1, 1), normal);
    }

    #[test]
    fn tone_is_minus_18_dbfs_and_click_marks_each_second() {
        let mut tone = TestTone::new(48_000, true);
        let mut second = vec![0.0f32; 48_000 * 2];
        // Start mid-stream, three seconds past a block boundary.
        tone.fill(48_000 * 603, &mut second);
        let peak_after_click = second[usize::try_from(CLICK_SAMPLES).unwrap() * 2..]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        let db = 20.0 * peak_after_click.log10();
        assert!((db + 18.0).abs() < 0.05, "{db} dBFS");
        assert!(
            second[..usize::try_from(CLICK_SAMPLES).unwrap() * 2]
                .iter()
                .all(|v| v.abs() == CLICK_AMPLITUDE)
        );
        assert!(
            second
                .as_chunks::<2>()
                .0
                .iter()
                .all(|pair| pair[0].to_bits() == pair[1].to_bits()),
            "dual mono"
        );

        // Filling in pieces gives the same samples as filling at once.
        let mut pieces = vec![0.0f32; 48_000 * 2];
        for (index, chunk) in pieces.chunks_mut(3200).enumerate() {
            tone.fill(48_000 * 603 + index as u64 * 1600, chunk);
        }
        assert_eq!(pieces, second);

        // Without the click it is a clean tone throughout.
        let mut plain = vec![0.0f32; 200];
        TestTone::new(48_000, false).fill(0, &mut plain);
        assert!(plain.iter().all(|v| v.abs() <= TONE_AMPLITUDE + 1e-6));
    }
}
