//! The alert/correction strip (04 z80 "Alert/correction strip"; 05 "The
//! correction strip is an overlay, not a mandatory full-screen slot"; R06,
//! R11): it sits over routine content at the foot of the panel, above the
//! footer's first line and clear of the caption band (z75) and the lower
//! display line, while a correction is active or an urgent notice is in
//! force.
//!
//! A correction names the earlier, withdrawn claim and the corrected one in
//! words; an alert names its scope, headline and issuer. Text that does not
//! fit one line is split into whole-line parts shown in turn, each for the
//! minimum page time, so nothing is cut; with both a correction and an
//! alert their lines alternate in one cycle. The parts are rendered once per
//! notice; a frame only copies one in. An alert shows from its plan's
//! `from_frame`, so a notice in a plan swapped in mid-block is on screen at
//! the next frame boundary.

use crate::canvas::{ALERT_RED, CREAM, GOLD, INK, Painter, Rgb, WHITE};
use crate::pages::cg::upper;
use crate::text::Face;
use crate::{Renderer, SAFE_LEFT, SAFE_RIGHT, STRIP_BOTTOM, STRIP_TOP, WIDTH, text};
use station_contracts::publication::CorrectionItem;
use station_contracts::scene::{AlertNotice, BlockPlan, PageBody};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const STRIP_LEFT: usize = SAFE_LEFT as usize + 8;
const STRIP_WIDTH: usize = (SAFE_RIGHT - SAFE_LEFT) as usize - 16;
const STRIP_HEIGHT: usize = (STRIP_BOTTOM - STRIP_TOP) as usize;
const STRIP_PX: f32 = 30.0;
const CORRECTION_TAG: &str = "CORRECTION";
const ALERT_TAG: &str = "ALERT";
/// Each part stays on screen for the minimum page time (04 §4).
const PART_SECONDS: u64 = 6;
/// Lines per statement. Statements are bounded by the publication contract;
/// this only keeps a malformed one from allocating without limit.
const MAX_LINES: usize = 32;

pub(super) struct CorrectionStrip {
    key: u64,
    parts: Vec<Vec<u8>>,
}

/// The correction a block carries, if any: the strip is on screen for the
/// whole block that airs it.
pub fn active_correction(plan: &BlockPlan) -> Option<&CorrectionItem> {
    plan.scenes
        .iter()
        .flat_map(|scene| &scene.pages)
        .find_map(|page| match &page.body {
            PageBody::Correction { item } => Some(item),
            _ => None,
        })
}

/// The block's urgent notice, from its first frame until it expires.
pub fn active_alert(plan: &BlockPlan, frame_in_block: u64, now_unix: i64) -> Option<&AlertNotice> {
    plan.alert
        .as_ref()
        .filter(|a| frame_in_block >= a.from_frame && now_unix < a.expires_unix)
}

/// One strip line: its tag, the tag's colours and the text.
struct Line {
    tag: &'static str,
    field: Rgb,
    ink: Rgb,
    text: String,
}

impl Renderer {
    /// Copy the current strip part into the frame.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the part index is reduced modulo the part count, which is a usize"
    )]
    pub(super) fn draw_strip(
        &mut self,
        correction: Option<&CorrectionItem>,
        alert: Option<&AlertNotice>,
        absolute_frame: u64,
        out: &mut [u8],
    ) {
        let mut hasher = DefaultHasher::new();
        correction
            .map(|c| {
                (
                    &c.correction_id,
                    &c.withdrawn,
                    &c.replacement,
                    c.issued_unix,
                )
            })
            .hash(&mut hasher);
        alert
            .map(|a| (&a.bulletin_id, a.scope.label(), &a.headline, &a.issuer))
            .hash(&mut hasher);
        let key = hasher.finish();
        if self.strip.as_ref().is_none_or(|s| s.key != key) {
            self.strip = Some(self.build_strip(correction, alert, key));
        }
        let Some(strip) = self.strip.as_ref().filter(|s| !s.parts.is_empty()) else {
            return;
        };
        let part = (absolute_frame / (PART_SECONDS * self.fps.max(1))) % strip.parts.len() as u64;
        let data = &strip.parts[part as usize];
        for row in 0..STRIP_HEIGHT {
            let src = &data[row * STRIP_WIDTH * 4..][..STRIP_WIDTH * 4];
            let at = ((STRIP_TOP as usize + row) * WIDTH + STRIP_LEFT) * 4;
            out[at..at + STRIP_WIDTH * 4].copy_from_slice(src);
        }
    }

    /// Both tags share the wider tag's width so the text column is fixed.
    fn tag_width(&mut self) -> f32 {
        let widest = [CORRECTION_TAG, ALERT_TAG]
            .iter()
            .map(|tag| self.fonts.width(Face::Display, tag, STRIP_PX))
            .fold(0.0, f32::max);
        widest.ceil() + 40.0
    }

    #[expect(clippy::cast_precision_loss, reason = "the strip is 1712 pixels wide")]
    fn strip_lines(
        &mut self,
        tag: &'static str,
        (field, ink): (Rgb, Rgb),
        statements: &[String],
    ) -> Vec<Line> {
        let room = STRIP_WIDTH as f32 - self.tag_width() - 32.0;
        let mut lines = Vec::new();
        for statement in statements {
            let statement = upper(&text::clean(statement));
            let (wrapped, _) =
                self.fonts
                    .wrap(Face::Display, &statement, STRIP_PX, &[room], MAX_LINES);
            lines.extend(wrapped.into_iter().map(|text| Line {
                tag,
                field,
                ink,
                text,
            }));
        }
        lines
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_precision_loss,
        reason = "the strip is 1712x40 pixels and the positive tag width rounds to whole pixels"
    )]
    fn build_strip(
        &mut self,
        correction: Option<&CorrectionItem>,
        alert: Option<&AlertNotice>,
        key: u64,
    ) -> CorrectionStrip {
        let mut corrections = Vec::new();
        if let Some(item) = correction {
            let replacement = item
                .replacement
                .as_deref()
                .unwrap_or("No replacement statement has been issued.");
            let statements = [
                format!("Was: {}", item.withdrawn),
                format!("Now: {replacement}"),
            ];
            corrections = self.strip_lines(CORRECTION_TAG, (GOLD, INK), &statements);
        }
        let mut alerts = Vec::new();
        if let Some(notice) = alert {
            let statement = format!(
                "Scope: {}. {} - {}",
                notice.scope.label(),
                notice.headline,
                notice.issuer
            );
            alerts = self.strip_lines(ALERT_TAG, (ALERT_RED, WHITE), &[statement]);
        }
        let mut lines = Vec::with_capacity(corrections.len() + alerts.len());
        let (mut corrections, mut alerts) = (corrections.into_iter(), alerts.into_iter());
        loop {
            let (next_c, next_a) = (corrections.next(), alerts.next());
            if next_c.is_none() && next_a.is_none() {
                break;
            }
            lines.extend(next_c);
            lines.extend(next_a);
        }
        let tag_width = self.tag_width();
        let mut parts = Vec::with_capacity(lines.len());
        for line in &lines {
            let mut data = vec![0u8; STRIP_WIDTH * STRIP_HEIGHT * 4];
            let mut p = Painter::new(&mut data, STRIP_WIDTH, STRIP_HEIGHT, &mut self.fonts);
            let (w, h) = (STRIP_WIDTH as i32, STRIP_HEIGHT as i32);
            p.rect(0, 0, w, h, CREAM);
            p.rect(0, 0, tag_width as i32, h, line.field);
            p.rect(0, h - 3, w, 3, line.field);
            let baseline = h as f32 / 2.0 + STRIP_PX * 0.35;
            p.text_flat(Face::Display, line.tag, 20.0, baseline, STRIP_PX, line.ink);
            p.text_flat(
                Face::Display,
                &line.text,
                tag_width + 20.0,
                baseline,
                STRIP_PX,
                INK,
            );
            parts.push(data);
        }
        CorrectionStrip { key, parts }
    }
}
