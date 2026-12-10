//! The opaque page wipe (`layouts.json` `motion.wipe`).

use crate::geometry::{BUG, CLOCK, CREDITS, TITLE, WIPE_FRAMES, WIPE_SWAP};
use crate::{Renderer, WIDTH, WIPE_FIELD};

impl Renderer {
    /// Frame `into` of the opaque wipe from page `previous` to page
    /// `current` (`motion.wipe`): a neutral blue field closes left to right
    /// over title, body and credits on the old page, the pages swap behind
    /// it at frame 7, and it opens from the same edge over the new page, so
    /// old and new facts and credits are never on screen together. The bug
    /// and the clock field are not covered.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wipe edges are columns of the 1920px frame"
    )]
    pub(crate) fn wipe(&mut self, current: usize, previous: usize, into: u64, out: &mut [u8]) {
        let width = u64::from(TITLE[2].unsigned_abs());
        let (page, cover) = if into < WIPE_SWAP {
            (previous, 0..width * (into + 1) / WIPE_SWAP)
        } else {
            let open = WIPE_FRAMES - WIPE_SWAP;
            (current, width * (into - WIPE_SWAP) / open..width)
        };
        out.copy_from_slice(&self.pages[page].data);
        let left = TITLE[0] as u64;
        let x0 = (left + cover.start) as usize;
        let x1 = (left + cover.end) as usize;
        let field = [WIPE_FIELD[0], WIPE_FIELD[1], WIPE_FIELD[2], 255];
        for row in TITLE[1] as usize..(CREDITS[1] + CREDITS[3]) as usize {
            for px in out[(row * WIDTH + x0) * 4..(row * WIDTH + x1) * 4].chunks_exact_mut(4) {
                px.copy_from_slice(&field);
            }
        }
        // The bug and clock field persist through the transition; both are
        // the same on every page.
        let data = &self.pages[current].data;
        for [x, y, w, h] in [BUG, CLOCK] {
            for row in y as usize..(y + h) as usize {
                let at = (row * WIDTH + x as usize) * 4;
                out[at..at + w as usize * 4].copy_from_slice(&data[at..at + w as usize * 4]);
            }
        }
    }
}
