//! The lower display line (R02, R03, R08). Like the WeatherSTAR 4000's, it
//! alternates two modes: a still line held for a few seconds, then the next
//! (the 4000's cycling current-observation readout; R03 "CLEAR", R08 "LIGHT
//! RAIN AND FOG"), and a left crawl (R02). Both carry the block's ticker
//! entries, which are already attributed statements from the publication:
//! the still mode shows each entry a whole line at a time, the crawl the
//! entries end to end. With reduced motion the line is always still.

use crate::canvas::{GOLD, Painter, WHITE};
use crate::{
    Renderer, SAFE_LEFT, SAFE_RIGHT, TICKER_BAND, TICKER_BOTTOM, TICKER_PIXELS_PER_SECOND,
    TICKER_TOP, WIDTH, geometry, text,
};
use station_contracts::scene::BlockPlan;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

const LINE_PX: f32 = geometry::LINE_PX;
/// The lettering rows: from inside the band's light rule to the foot of
/// title-safe. The band itself runs on to the foot of the picture.
const STRIP_TOP: usize = TICKER_TOP as usize + 3;
const STRIP_HEIGHT: usize = TICKER_BOTTOM as usize - STRIP_TOP;
const BASELINE: f32 = 39.0;
/// Separator mark: a square on the capital height.
const MARK: (i32, i32, i32) = (22, 9, 22);
/// Each still line is held 6 s (the 04 minimum still-ticker page; the
/// 4000's readout held each line about 4-6 s, ws4kp 4 s).
pub const STILL_SECONDS: u64 = 6;
/// One minute of the line: five still lines, then 30 s of crawl.
pub const STILL_LINES: u64 = 5;
pub const CRAWL_SECONDS: u64 = 30;
const CYCLE_SECONDS: u64 = STILL_LINES * STILL_SECONDS + CRAWL_SECONDS;
/// A crawl of at most one block's crawl travel (half of 600 s at 150 px/s),
/// so every entry of a block's ticker is on screen within that block.
const TICKER_MAX_WIDTH: usize = 45_000;
const TICKER_GAP: usize = geometry::TICKER_GAP_PX;
const WINDOW: usize = (SAFE_RIGHT - SAFE_LEFT) as usize;
/// Where an entry's text starts after its separator mark.
const TEXT_LEFT: usize = 64;

pub(super) struct TickerStrip {
    key: u64,
    /// The crawl: every entry end to end; empty with reduced motion.
    width: usize,
    data: Vec<u8>,
    /// Window-wide still lines, each a whole line of an entry.
    lines: Vec<Vec<u8>>,
}

/// What the line shows at an absolute frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The still line with this index, counted from the first frame.
    Still(u64),
    /// The crawl, this many frames of crawl time from the first frame.
    Crawl(u64),
}

/// The line's mode at `absolute_frame`. Both counters run on across pages,
/// scenes and blocks, so the line never restarts at a boundary.
#[must_use]
pub fn mode(absolute_frame: u64, fps: u64, reduced_motion: bool) -> Mode {
    let fps = fps.max(1);
    let still = STILL_SECONDS * fps;
    if reduced_motion {
        return Mode::Still(absolute_frame / still);
    }
    let cycle = CYCLE_SECONDS * fps;
    let (cycles, into) = (absolute_frame / cycle, absolute_frame % cycle);
    let still_part = STILL_LINES * still;
    if into < still_part {
        Mode::Still(cycles * STILL_LINES + into / still)
    } else {
        Mode::Crawl(cycles * CRAWL_SECONDS * fps + into - still_part)
    }
}

impl Renderer {
    /// Blit the line for `absolute_frame`.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the modulo offset is smaller than the allocated ticker strip, at most 45,000 pixels, and the line index is below the line count"
    )]
    pub(super) fn draw_ticker(&mut self, plan: &BlockPlan, absolute_frame: u64, out: &mut [u8]) {
        let mut hasher = DefaultHasher::new();
        for entry in &plan.ticker {
            hasher.write(entry.as_bytes());
            hasher.write_u8(0);
        }
        let key = hasher.finish();
        if self.ticker.as_ref().is_none_or(|t| t.key != key) {
            self.ticker = Some(self.build_ticker(plan, key));
        }
        let Some(strip) = self.ticker.as_ref().filter(|t| !t.lines.is_empty()) else {
            return;
        };
        let window_left = SAFE_LEFT as usize;
        let reduced = self.reduced_motion || strip.width == 0;
        match mode(absolute_frame, self.fps, reduced) {
            Mode::Still(index) => {
                let line = &strip.lines[(index % strip.lines.len() as u64) as usize];
                for row in 0..STRIP_HEIGHT {
                    let dst_start = ((STRIP_TOP + row) * WIDTH + window_left) * 4;
                    out[dst_start..dst_start + WINDOW * 4]
                        .copy_from_slice(&line[row * WINDOW * 4..][..WINDOW * 4]);
                }
            }
            Mode::Crawl(frames) => {
                let travelled = frames.wrapping_mul(TICKER_PIXELS_PER_SECOND) / self.fps.max(1);
                let offset = (travelled % strip.width as u64) as usize;
                for row in 0..STRIP_HEIGHT {
                    let src_row = &strip.data[row * strip.width * 4..][..strip.width * 4];
                    let dst_start = ((STRIP_TOP + row) * WIDTH + window_left) * 4;
                    let dst = &mut out[dst_start..dst_start + WINDOW * 4];
                    let mut written = 0;
                    let mut src_x = offset;
                    while written < WINDOW {
                        let run = (strip.width - src_x).min(WINDOW - written);
                        dst[written * 4..(written + run) * 4]
                            .copy_from_slice(&src_row[src_x * 4..(src_x + run) * 4]);
                        written += run;
                        src_x = 0;
                    }
                }
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "the measured width rounds up to whole pixels and strips are capped at 45,000x51 before drawing"
    )]
    fn build_ticker(&mut self, plan: &BlockPlan, key: u64) -> TickerStrip {
        // Measure first so the strip is exactly as wide as its entries.
        let mut entries: Vec<(String, usize)> = Vec::new();
        let mut total = 0usize;
        for entry in plan.ticker.iter().take(32) {
            let entry = text::clean(entry);
            if entry.is_empty() {
                continue;
            }
            let width = self.fonts.width(&entry, LINE_PX).ceil() as usize + TICKER_GAP;
            if total + width > TICKER_MAX_WIDTH {
                break;
            }
            total += width;
            entries.push((entry, width));
        }
        let lines = self.ticker_lines(&entries);
        if entries.is_empty() || self.reduced_motion {
            return TickerStrip {
                key,
                width: 0,
                data: Vec::new(),
                lines,
            };
        }
        // A short ticker is padded to the window so one entry is never on
        // screen twice.
        let width = total.max(WINDOW);
        let mut data = vec![0u8; width * STRIP_HEIGHT * 4];
        let mut painter = Painter::new(&mut data, width, STRIP_HEIGHT, &mut self.fonts);
        painter.rect(0, 0, width as i32, STRIP_HEIGHT as i32, TICKER_BAND);
        let mut x = 0usize;
        for (entry, entry_width) in &entries {
            let (left, top, side) = MARK;
            painter.rect(x as i32 + left, top, side, side, GOLD);
            painter.text(entry, (x + TEXT_LEFT) as f32, BASELINE, LINE_PX, WHITE);
            x += entry_width;
        }
        TickerStrip {
            key,
            width,
            data,
            lines,
        }
    }

    /// The still lines: each entry wrapped at whole words to the window,
    /// one line each, the separator mark on an entry's first line.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the ticker window is 1728x51 pixels"
    )]
    fn ticker_lines(&mut self, entries: &[(String, usize)]) -> Vec<Vec<u8>> {
        let room = (WINDOW - TEXT_LEFT - 16) as f32;
        let mut pages = Vec::new();
        for (entry, _) in entries {
            let (lines, _) = self.fonts.wrap(entry, LINE_PX, &[room], usize::MAX);
            for (index, line) in lines.iter().enumerate() {
                let mut data = vec![0u8; WINDOW * STRIP_HEIGHT * 4];
                let mut painter = Painter::new(&mut data, WINDOW, STRIP_HEIGHT, &mut self.fonts);
                painter.rect(0, 0, WINDOW as i32, STRIP_HEIGHT as i32, TICKER_BAND);
                if index == 0 {
                    let (left, top, side) = MARK;
                    painter.rect(left, top, side, side, GOLD);
                }
                painter.text(line, TEXT_LEFT as f32, BASELINE, LINE_PX, WHITE);
                pages.push(data);
            }
        }
        pages
    }
}

#[cfg(test)]
mod tests {
    use super::{CRAWL_SECONDS, Mode, STILL_LINES, STILL_SECONDS, mode};

    #[test]
    fn the_line_alternates_still_lines_and_the_crawl_and_both_carry_on() {
        let fps = 30;
        let still = STILL_SECONDS * fps;
        assert_eq!(mode(0, fps, false), Mode::Still(0));
        assert_eq!(mode(still - 1, fps, false), Mode::Still(0));
        assert_eq!(mode(still, fps, false), Mode::Still(1));
        let crawl_start = STILL_LINES * still;
        assert_eq!(mode(crawl_start, fps, false), Mode::Crawl(0));
        let cycle = crawl_start + CRAWL_SECONDS * fps;
        assert_eq!(
            mode(cycle - 1, fps, false),
            Mode::Crawl(CRAWL_SECONDS * fps - 1)
        );
        // The next minute resumes both where they stopped.
        assert_eq!(mode(cycle, fps, false), Mode::Still(STILL_LINES));
        assert_eq!(
            mode(cycle + crawl_start, fps, false),
            Mode::Crawl(CRAWL_SECONDS * fps)
        );
        // Reduced motion never crawls.
        assert_eq!(mode(crawl_start, fps, true), Mode::Still(STILL_LINES));
    }
}
