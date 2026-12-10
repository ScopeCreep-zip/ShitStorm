use super::cg::{Block, LEADING, draw_lines, flow, upper};
use super::chrome::{BODY_PX, LEFT, RIGHT, TOP, thousands};
use super::conditions::outlook_status;
use crate::canvas::{CREAM, Painter, WHITE};
use crate::text::Face::Display;
use crate::text::Fonts;
use station_contracts::publication::{ScopeAssessment, StrategicSignificance, ThreatOutlook};
use std::fmt::Write as _;

const HORIZON: &str = "HORIZON: AHEAD OF OBSERVED CONDITIONS";
const TEXT_LEFT: f32 = LEFT + 40.0;
const TEXT_WIDTH: f32 = RIGHT - LEFT - 80.0;
const FIRST: f32 = TOP + 50.0 + 2.0 * LEADING;

/// One plain sentence per audience: prospective outlook and strategic
/// significance in words, never a number the evidence does not give.
fn sentence(row: &ScopeAssessment) -> String {
    let mut parts = Vec::new();
    if row.outlook != ThreatOutlook::Unknown {
        let mut part = format!("{} outlook", outlook_status(row.outlook).0);
        match row.outlook_event_count {
            0 => {}
            1 => part.push_str(", 1 supporting event"),
            n => {
                let _ = write!(part, ", {} supporting events", thousands(u64::from(n)));
            }
        }
        parts.push(part);
    }
    match row.strategic_significance {
        StrategicSignificance::Unknown => {}
        StrategicSignificance::Potential => parts.push("potential strategic significance".into()),
        StrategicSignificance::Realized => parts.push("realized strategic significance".into()),
    }
    if parts.is_empty() {
        parts.push("insufficient evidence".into());
    }
    format!("{}: {}.", row.scope.label(), parts.join("; "))
}

fn blocks(rows: &[ScopeAssessment]) -> Vec<Block> {
    rows.iter()
        .map(|row| Block {
            heading: String::new(),
            heading_color: CREAM,
            text: sentence(row),
            text_color: WHITE,
        })
        .collect()
}

/// Audiences that fit the page as whole sentences.
pub(super) fn fitted(fonts: &mut Fonts, rows: &[ScopeAssessment]) -> usize {
    flow(fonts, &blocks(rows), FIRST, TEXT_WIDTH).1
}

/// Strategic outlook (R09): a centred horizon label and restrained
/// upper-case text at body size, outlook only.
pub(super) fn strategic(p: &mut Painter, rows: &[ScopeAssessment]) {
    p.text_center(
        Display,
        &upper(HORIZON),
        LEFT.midpoint(RIGHT),
        TOP + 50.0,
        BODY_PX,
        CREAM,
    );
    let (lines, _) = flow(p.fonts, &blocks(rows), FIRST, TEXT_WIDTH);
    draw_lines(p, &lines, TEXT_LEFT);
}
