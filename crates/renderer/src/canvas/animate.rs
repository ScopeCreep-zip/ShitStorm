//! Fixed-length icon loops (05: animation assets with fixed durations).
//! The WeatherSTAR 4000 animated its Extended Forecast icons from February
//! 1991 (TWCClassics timeline) by palette cycling (Hackaday WeatherSTAR Jr.
//! log 207757). A looped icon is drawn on the cached page at its first
//! frame; each video frame then restores the pixels under it and draws the
//! frame that is due, so only the icon's box changes.

use std::collections::HashMap;

use super::Painter;
use crate::assets::Icon;

/// Video frames each loop frame is held: a third of a second at 30 fps, so
/// a four-frame loop lasts 1.33 s and no part changes more than three
/// times a second.
pub const LOOP_TICKS: u64 = 10;

/// One looped icon on a cached page.
pub struct Loop {
    /// Icon ids of the frames in order; the first is drawn on the page.
    frames: Vec<String>,
    origin: (i32, i32),
    scale: usize,
    /// The clipped box the icon covers (left, top, right, bottom) and the
    /// page's pixels under it before the icon was drawn.
    clip: [i32; 4],
    underlay: Vec<u8>,
}

/// The ids of `id`'s loop: `id`, then `id.f1`, `id.f2`, ... while present.
fn frames(icons: &HashMap<String, Icon>, id: &str) -> Vec<String> {
    let mut out = vec![id.to_string()];
    loop {
        let next = format!("{id}.f{}", out.len());
        if !icons.contains_key(&next) {
            return out;
        }
        out.push(next);
    }
}

impl Painter<'_> {
    /// Draw `icon` (the asset `id`) at `scale` and, when the asset has loop
    /// frames, keep what is needed to play them (`Loop::play`).
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss,
        reason = "loaded sprites are at most 256px per side at scales up to eight, inside the clipped 1920x1080 frame"
    )]
    pub fn looped_icon(
        &mut self,
        icons: &HashMap<String, Icon>,
        id: &str,
        icon: &Icon,
        (x, y): (i32, i32),
        scale: usize,
    ) {
        let frames = frames(icons, id);
        if frames.len() > 1 {
            let [left, top, right, bottom] = self.clip;
            let clip = [
                x.clamp(left, right),
                y.clamp(top, bottom),
                (x + (icon.width * scale) as i32).clamp(left, right),
                (y + (icon.height * scale) as i32).clamp(top, bottom),
            ];
            let mut underlay = Vec::new();
            for row in clip[1]..clip[3] {
                let at = (row as usize * self.width + clip[0] as usize) * 4;
                underlay.extend_from_slice(&self.data[at..at + (clip[2] - clip[0]) as usize * 4]);
            }
            self.loops.push(Loop {
                frames,
                origin: (x, y),
                scale,
                clip,
                underlay,
            });
        }
        self.icon(icon, x, y, scale);
    }
}

impl Loop {
    /// Draw the frame due at `absolute_frame` over a copy of the page in
    /// `painter`. The first frame is already on the page.
    #[expect(
        clippy::cast_sign_loss,
        reason = "the loop index is below the frame count and the box lies in the 1920x1080 frame"
    )]
    pub fn play(&self, painter: &mut Painter, icons: &HashMap<String, Icon>, absolute_frame: u64) {
        let index = ((absolute_frame / LOOP_TICKS) % self.frames.len() as u64) as usize;
        let Some(icon) = icons.get(&self.frames[index]).filter(|_| index > 0) else {
            return;
        };
        let [left, top, right, bottom] = self.clip;
        let span = (right - left) as usize * 4;
        for (n, row) in (top..bottom).enumerate() {
            let at = (row as usize * painter.width + left as usize) * 4;
            painter.data[at..at + span].copy_from_slice(&self.underlay[n * span..][..span]);
        }
        painter.set_clip(left, top, right, bottom);
        painter.icon(icon, self.origin.0, self.origin.1, self.scale);
        painter.clear_clip();
    }
}
