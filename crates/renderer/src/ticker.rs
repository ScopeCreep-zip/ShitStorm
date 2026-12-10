use crate::canvas::{GOLD, Painter, WHITE};
use crate::{
    Renderer, SAFE_LEFT, SAFE_RIGHT, TICKER_BAND, TICKER_BOTTOM, TICKER_PIXELS_PER_SECOND,
    TICKER_TOP, WIDTH, geometry, text,
};
use station_contracts::scene::BlockPlan;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;

const TICKER_PX: f32 = geometry::TICKER_PX;
/// The lower display line inside its 3 px bevels.
const TICKER_STRIP_TOP: usize = TICKER_TOP as usize + 3;
const TICKER_STRIP_HEIGHT: usize = (TICKER_BOTTOM - TICKER_TOP) as usize - 6;
const BASELINE: f32 = 33.0;
/// A crawl of at most one block's travel (600 s at 90 px/s), so every
/// entry of a block's ticker is on screen within that block.
const TICKER_MAX_WIDTH: usize = 54_000;
const TICKER_GAP: usize = geometry::TICKER_GAP_PX;

pub(super) struct TickerStrip {
    key: u64,
    width: usize,
    data: Vec<u8>,
    /// Reduced motion: window-wide still pages, each a whole line of an
    /// entry, shown in turn instead of the crawl.
    pages: Vec<Vec<u8>>,
}

/// Each still ticker page stays up for the minimum page time (04 §4).
const PAGE_SECONDS: u64 = 6;
const WINDOW: usize = (SAFE_RIGHT - SAFE_LEFT) as usize;

impl Renderer {
    /// Blit the crawl. Its position depends only on the absolute frame, so
    /// it carries on across page, scene and block changes.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the modulo offset is smaller than the allocated ticker strip, at most 54,000 pixels, and the page index is below the page count"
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
        let Some(strip) = self.ticker.as_ref().filter(|t| t.width > 0) else {
            return;
        };

        let window_left = SAFE_LEFT as usize;
        let window = WINDOW;
        if !strip.pages.is_empty() {
            let index =
                (absolute_frame / (PAGE_SECONDS * self.fps.max(1))) % strip.pages.len() as u64;
            let page = &strip.pages[index as usize];
            for row in 0..TICKER_STRIP_HEIGHT {
                let dst_start = ((TICKER_STRIP_TOP + row) * WIDTH + window_left) * 4;
                out[dst_start..dst_start + window * 4]
                    .copy_from_slice(&page[row * window * 4..][..window * 4]);
            }
            return;
        }
        // Advanced from the absolute frame index (`motion.ticker.rule`).
        let travelled = absolute_frame.wrapping_mul(TICKER_PIXELS_PER_SECOND) / self.fps.max(1);
        let offset = (travelled % strip.width as u64) as usize;
        for row in 0..TICKER_STRIP_HEIGHT {
            let src_row = &strip.data[row * strip.width * 4..][..strip.width * 4];
            let dst_start = ((TICKER_STRIP_TOP + row) * WIDTH + window_left) * 4;
            let dst = &mut out[dst_start..dst_start + window * 4];
            let mut written = 0;
            let mut src_x = offset;
            while written < window {
                let run = (strip.width - src_x).min(window - written);
                dst[written * 4..(written + run) * 4]
                    .copy_from_slice(&src_row[src_x * 4..(src_x + run) * 4]);
                written += run;
                src_x = 0;
            }
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "the measured width rounds up to whole pixels and strips are capped at 54,000x48 before drawing"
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
            let width = self.fonts.width(&entry, TICKER_PX).ceil() as usize + TICKER_GAP;
            if total + width > TICKER_MAX_WIDTH {
                break;
            }
            total += width;
            entries.push((entry, width));
        }
        if entries.is_empty() {
            return TickerStrip {
                key,
                width: 0,
                data: Vec::new(),
                pages: Vec::new(),
            };
        }
        if self.reduced_motion {
            return TickerStrip {
                key,
                width: WINDOW,
                data: Vec::new(),
                pages: self.ticker_pages(&entries),
            };
        }
        // A short ticker is padded to the window so one entry is never on
        // screen twice.
        let width = total.max((SAFE_RIGHT - SAFE_LEFT) as usize);
        let mut data = vec![0u8; width * TICKER_STRIP_HEIGHT * 4];
        let mut painter = Painter::new(&mut data, width, TICKER_STRIP_HEIGHT, &mut self.fonts);
        painter.rect(0, 0, width as i32, TICKER_STRIP_HEIGHT as i32, TICKER_BAND);
        let mut x = 0usize;
        for (entry, entry_width) in &entries {
            // Square separator mark, then the entry.
            painter.rect(x as i32 + 22, 17, 14, 14, GOLD);
            painter.text(entry, (x + 64) as f32, BASELINE, TICKER_PX, WHITE);
            x += entry_width;
        }
        TickerStrip {
            key,
            width,
            data,
            pages: Vec::new(),
        }
    }

    /// Still pages for reduced motion: each entry wrapped at whole words to
    /// the window, one line per page, the separator mark on its first line.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the ticker window is 1728x48 pixels"
    )]
    fn ticker_pages(&mut self, entries: &[(String, usize)]) -> Vec<Vec<u8>> {
        let room = (WINDOW - 64 - 16) as f32;
        let mut pages = Vec::new();
        for (entry, _) in entries {
            let (lines, _) = self.fonts.wrap(entry, TICKER_PX, &[room], usize::MAX);
            for (index, line) in lines.iter().enumerate() {
                let mut data = vec![0u8; WINDOW * TICKER_STRIP_HEIGHT * 4];
                let mut painter =
                    Painter::new(&mut data, WINDOW, TICKER_STRIP_HEIGHT, &mut self.fonts);
                painter.rect(0, 0, WINDOW as i32, TICKER_STRIP_HEIGHT as i32, TICKER_BAND);
                if index == 0 {
                    painter.rect(22, 17, 14, 14, GOLD);
                }
                painter.text(line, 64.0, BASELINE, TICKER_PX, WHITE);
                pages.push(data);
            }
        }
        pages
    }
}
