//! Security on the 8s recap: the briefing's items once more as a table
//! in the style of the WeatherSTAR 4000's Regional Observations (R04):
//! a gold label, a short cell with its status shape, and a short value at
//! the right, never a repeat of an earlier page. At most `TABLE_ROWS`
//! rows; a cell too long for its column is cut and refused, never set in
//! smaller type.

use super::cg::{CELL, PERIOD, TABLE_ROWS, big_row, cell};
use super::chrome::{LEFT, RIGHT, column_header};
use super::conditions::current_status;
use crate::canvas::{GOLD, Painter, Rgb, Shape, WHITE};
use station_contracts::publication::{AdvisoryItem, PatchItem, ScopeAssessment, VulnerabilityCard};

/// What a recap page restates, as the contract carries it.
pub(super) struct Recap<'a> {
    pub conditions: &'a [ScopeAssessment],
    pub vulnerability: Option<&'a VulnerabilityCard>,
    pub advisory: Option<&'a AdvisoryItem>,
    pub action: Option<&'a PatchItem>,
    pub guidance: Option<&'a str>,
}

/// One table row: a gold label, and a value with an optional status shape.
struct Row {
    label: String,
    status: Option<(Shape, Rgb)>,
    value: String,
}

/// The value column starts one cell and a gap from the left.
// One character cell of gutter after the label column.
const VALUE_X: f32 = LEFT + CELL + super::item::PITCH;
/// Room a status shape takes before its value.
const MARK: f32 = 48.0;

fn rows(recap: &Recap<'_>) -> Vec<Row> {
    let mut out = Vec::new();
    for condition in recap.conditions {
        let (now, shape, color) = current_status(condition.current);
        out.push(Row {
            label: condition.scope.label().to_string(),
            status: Some((shape, color)),
            value: now.to_string(),
        });
    }
    if let Some(card) = recap.vulnerability {
        out.push(Row {
            label: "Vulnerability".into(),
            status: None,
            value: card.cve_id.clone(),
        });
    } else if let Some(item) = recap.advisory {
        out.push(Row {
            label: "Advisory".into(),
            status: None,
            value: item.advisory_id.clone(),
        });
    }
    if let Some(patch) = recap.action {
        out.push(Row {
            label: "Defensive action".into(),
            status: None,
            value: format!("{} {}", patch.vendor, patch.product),
        });
        // Every published deadline is a KEV due date, binding US federal
        // civilian agencies alone (BOD 26-04): labelled as the catalog's
        // date, never an instruction to the viewer.
        if let Some(deadline) = &patch.deadline {
            out.push(Row {
                label: String::new(),
                status: None,
                value: format!("KEV due {deadline}"),
            });
        }
    } else if let Some(heading) = recap.guidance {
        out.push(Row {
            label: "Defensive action".into(),
            status: None,
            value: heading.to_string(),
        });
    }
    out
}

/// Every cell whole and every row shown, or the page fails validation: a
/// label or value wraps onto the rows below it, up to `TABLE_ROWS` rows.
pub(super) fn recap(p: &mut Painter, recap: &Recap<'_>) {
    let px = PERIOD.px;
    column_header(p, &[("RECAP", LEFT), ("NOW", VALUE_X)]);
    let mut index = 0;
    let mut hidden = 0;
    for line in rows(recap) {
        let value_room = RIGHT - VALUE_X - if line.status.is_some() { MARK } else { 0.0 };
        let labels = cell(p.fonts, &line.label, CELL, TABLE_ROWS);
        let values = cell(p.fonts, &line.value, value_room, TABLE_ROWS);
        let height = labels.len().max(values.len()).max(1);
        if index + height > TABLE_ROWS {
            hidden += 1;
            continue;
        }
        for (n, label) in labels.iter().enumerate() {
            p.text(label, LEFT, big_row(index + n), px, GOLD);
        }
        let mut x = VALUE_X;
        if let Some((shape, color)) = line.status {
            p.shape(shape, x + 18.0, big_row(index) - 22.0, 18.0, color);
            x += MARK;
        }
        for (n, value) in values.iter().enumerate() {
            p.text(value, x, big_row(index + n), px, WHITE);
        }
        index += height;
    }
    if hidden > 0 {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "recap rows",
            count: hidden,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deadline_is_labelled_as_the_catalog_date_not_an_instruction() {
        let patch = PatchItem {
            vendor: "Microsoft".into(),
            product: "Exchange Server".into(),
            deadline: Some("2026-12-10".into()),
            ..PatchItem::default()
        };
        let recap = Recap {
            conditions: &[],
            vulnerability: None,
            advisory: None,
            action: Some(&patch),
            guidance: None,
        };
        let rows = rows(&recap);
        assert_eq!(rows[0].value, "Microsoft Exchange Server");
        assert_eq!(rows[1].value, "KEV due 2026-12-10");
    }
}
