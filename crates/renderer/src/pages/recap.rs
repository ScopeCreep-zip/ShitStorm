//! Security on the 8s recap: the briefing's items once more as short
//! headed lines (R08 text page), never a repeat of an earlier page.

use super::cg::{Block, LEADING, TEXT_WIDTH, draw_lines, flow};
use super::chrome::{LEFT, TOP};
use super::conditions::{current_status, outlook_status};
use crate::canvas::{GOLD, Painter, WHITE};
use station_contracts::publication::{
    AdvisoryItem, PatchItem, ScopeAssessment, ThreatOutlook, VulnerabilityCard,
};
use std::fmt::Write as _;

const FIRST: f32 = TOP + LEADING;

/// What a recap page restates, as the contract carries it.
pub(super) struct Recap<'a> {
    pub conditions: &'a [ScopeAssessment],
    pub vulnerability: Option<&'a VulnerabilityCard>,
    pub advisory: Option<&'a AdvisoryItem>,
    pub action: Option<&'a PatchItem>,
    pub guidance: Option<&'a str>,
}

fn block(heading: &str, text: String) -> Block {
    Block {
        heading: heading.to_string(),
        heading_color: GOLD,
        text,
        text_color: WHITE,
    }
}

fn condition(row: &ScopeAssessment) -> String {
    let now = current_status(row.current).0;
    if row.outlook == ThreatOutlook::Unknown {
        format!("{}: {now}.", row.scope.label())
    } else {
        let outlook = outlook_status(row.outlook).0;
        format!("{}: {now}; outlook {outlook}.", row.scope.label())
    }
}

fn blocks(recap: &Recap<'_>) -> Vec<Block> {
    let mut out = Vec::new();
    if !recap.conditions.is_empty() {
        let text: Vec<String> = recap.conditions.iter().map(condition).collect();
        out.push(block("Current conditions", text.join(" ")));
    }
    if let Some(card) = recap.vulnerability {
        let what = [card.vendor.as_deref(), card.product.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let text = if what.is_empty() {
            card.cve_id.clone()
        } else {
            format!("{} in {what}", card.cve_id)
        };
        out.push(block("Vulnerability", text));
    } else if let Some(item) = recap.advisory {
        out.push(block(
            "Advisory",
            format!("{}: {}", item.advisory_id, item.title),
        ));
    }
    if let Some(patch) = recap.action {
        let mut text = format!("{} {}", patch.vendor, patch.product);
        if let Some(version) = &patch.fixed_version {
            let _ = write!(text, ": update to {version}");
        }
        if let Some(deadline) = &patch.deadline {
            let _ = write!(text, " by {deadline}");
        }
        text.push('.');
        out.push(block("Defensive action", text));
    } else if let Some(heading) = recap.guidance {
        out.push(block("Defensive action", format!("{heading}.")));
    }
    out
}

/// Every line whole, or the page fails validation.
pub(super) fn recap(p: &mut Painter, recap: &Recap<'_>) {
    let blocks = blocks(recap);
    let (lines, placed) = flow(p.fonts, &blocks, FIRST, TEXT_WIDTH);
    if placed < blocks.len() {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "recap lines",
            count: blocks.len() - placed,
        });
    }
    draw_lines(p, &lines, LEFT);
}
