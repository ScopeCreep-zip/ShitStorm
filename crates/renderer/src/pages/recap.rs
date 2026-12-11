//! Security on the 8s recap: the briefing's items once more as a table
//! in the style of the WeatherSTAR 4000's Regional Observations (R04):
//! a gold label, a short cell with its status shape, and a short value at
//! the right, never a repeat of an earlier page. At most `TABLE_ROWS`
//! rows; a cell too long for its column is cut and refused, never set in
//! smaller type.

use super::cg::{BIG_FIRST, CELL, PERIOD, TABLE_ROWS, body_bottom, cell, date};
use super::chrome::{LEFT, RIGHT, column_header};
use super::conditions::{outlook_status, row_status};
use crate::canvas::{GOLD, PANEL_FRAME, Painter, Rgb, Shape, WHITE};
use station_contracts::publication::{
    AdvisoryItem, CurrentCondition, PatchItem, ScopeAssessment, ThreatOutlook, VulnerabilityCard,
    vendor_product,
};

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
/// Space between one entry's last row and the next entry's first.
const ENTRY_GAP: f32 = PERIOD.leading / 4.0;
/// Room a status shape takes before its value.
const MARK: f32 = 48.0;

/// The recap's rows. The vulnerability is named by its product when
/// `by_product` and the card names one, else by its CVE id.
fn rows(recap: &Recap<'_>, today_unix: i64, by_product: bool) -> Vec<Row> {
    let mut out = Vec::new();
    for condition in recap.conditions {
        // What the briefing established: an observed event, else the
        // outlook, else the observed condition; never a bare unknown
        // (products `recap` leaves an all-unknown board out).
        let observed = matches!(
            condition.current,
            CurrentCondition::LocalizedIncident
                | CurrentCondition::SevereObserved
                | CurrentCondition::Recovering
        );
        let (value, shape, color) = if !observed && condition.outlook != ThreatOutlook::Unknown {
            let (outlook, shape, color) = outlook_status(condition.outlook);
            (format!("Outlook {outlook}"), shape, color)
        } else {
            let (now, shape, color) = row_status(condition);
            (now.to_string(), shape, color)
        };
        out.push(Row {
            label: condition.scope.label().to_string(),
            status: Some((shape, color)),
            value,
        });
    }
    if let Some(card) = recap.vulnerability {
        out.push(Row {
            label: "Vulnerability".into(),
            status: None,
            value: card
                .product_label()
                .filter(|_| by_product)
                .unwrap_or_else(|| card.cve_id.clone()),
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
            value: vendor_product(Some(&patch.vendor), Some(&patch.product))
                .unwrap_or_else(|| patch.advisory_id.clone()),
        });
        // Every published deadline is a KEV due date, binding US federal
        // civilian agencies alone (BOD 26-04): labelled with whom it binds,
        // never an instruction to the viewer, in the one date form.
        if let Some(deadline) = &patch.deadline {
            let shown = date(deadline, today_unix).unwrap_or_else(|| deadline.clone());
            out.push(Row {
                label: String::new(),
                status: None,
                value: format!("US due {shown}"),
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
/// Each label and its value start on the same row, and a quarter line
/// sets one entry off from the next, so a wrapped label never reads as
/// the label of the value beside its second row.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "row counts are below TABLE_ROWS and the rule lies inside the 1920x1080 frame"
)]
pub(super) fn recap(p: &mut Painter, recap: &Recap<'_>) {
    let px = PERIOD.px;
    column_header(p, &[("RECAP", LEFT), ("NOW", VALUE_X)]);
    let set = |p: &mut Painter, by_product: bool| -> Vec<(Row, Vec<String>, Vec<String>)> {
        rows(recap, p.today_unix, by_product)
            .into_iter()
            .map(|line| {
                let value_room = RIGHT - VALUE_X - if line.status.is_some() { MARK } else { 0.0 };
                let labels = cell(p.fonts, &line.label, CELL, TABLE_ROWS);
                let values = cell(p.fonts, &line.value, value_room, TABLE_ROWS);
                (line, labels, values)
            })
            .collect()
    };
    let height = |entries: &[(Row, Vec<String>, Vec<String>)]| -> usize {
        entries
            .iter()
            .map(|(_, l, v)| l.len().max(v.len()).max(1))
            .sum()
    };
    // The vulnerability is named by its product (owner review: a bare CVE
    // id says nothing); a product too long for the table gives way to
    // the id rather than hide a row.
    let mut entries = set(p, true);
    if height(&entries) > TABLE_ROWS {
        entries = set(p, false);
    }
    // A row with no label continues the entry above it; every other entry
    // after the first is set off by a quarter line, or by a rule between
    // the rows when the table has no room for the space (under the strip).
    let starts = |(line, ..): &(Row, Vec<String>, Vec<String>)| !line.label.is_empty();
    let rows_needed = height(&entries);
    let gaps = entries.iter().skip(1).filter(|e| starts(e)).count();
    let last = BIG_FIRST + rows_needed.saturating_sub(1) as f32 * PERIOD.leading;
    let gap = if last + gaps as f32 * ENTRY_GAP <= body_bottom(p) {
        ENTRY_GAP
    } else {
        0.0
    };
    let mut index = 0;
    let mut y = BIG_FIRST;
    let mut hidden = 0;
    for entry in &entries {
        let (line, labels, values) = entry;
        let height = labels.len().max(values.len()).max(1);
        let separated = index > 0 && starts(entry);
        let top = if separated { y + gap } else { y };
        if index + height > TABLE_ROWS
            || top + (height - 1) as f32 * PERIOD.leading > body_bottom(p)
        {
            hidden += 1;
            continue;
        }
        if separated && gap == 0.0 {
            let rule_y = (top - PERIOD.leading + RULE_BELOW) as i32;
            p.rect(LEFT as i32, rule_y, (RIGHT - LEFT) as i32, 2, PANEL_FRAME);
        }
        let row_y = |n: usize| top + n as f32 * PERIOD.leading;
        for (n, label) in labels.iter().enumerate() {
            p.text(label, LEFT, row_y(n), px, GOLD);
        }
        let mut x = VALUE_X;
        if let Some((shape, color)) = line.status {
            p.shape(shape, x + 18.0, row_y(0) - 22.0, 18.0, color);
            x += MARK;
        }
        for (n, value) in values.iter().enumerate() {
            p.text(value, x, row_y(n), px, WHITE);
        }
        index += height;
        y = row_y(height);
    }
    if hidden > 0 {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "recap rows",
            count: hidden,
        });
    }
}

/// The separating rule's offset below the last baseline of the entry
/// above: clear of that row's shadow and of the next row's capitals.
const RULE_BELOW: f32 = 13.0;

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
        // On 10 December 2026.
        let rows = rows(&recap, 1_796_931_600, true);
        assert_eq!(rows[0].value, "Microsoft Exchange Server");
        assert_eq!(rows[1].value, "US due 10 DEC");
    }

    /// "VULNERABILITY CVE-2026-136858" aired on 11 December 2026: a bare
    /// identifier says nothing about what is affected.
    #[test]
    fn the_vulnerability_row_names_the_product_when_rows_allow() {
        let card = VulnerabilityCard {
            cve_id: "CVE-2026-136858".into(),
            vendor: Some("Microsoft".into()),
            product: Some("Windows".into()),
            ..VulnerabilityCard::default()
        };
        let recap = Recap {
            conditions: &[],
            vulnerability: Some(&card),
            advisory: None,
            action: None,
            guidance: None,
        };
        assert_eq!(rows(&recap, 0, true)[0].value, "Microsoft Windows");
        assert_eq!(rows(&recap, 0, false)[0].value, "CVE-2026-136858");
    }

    #[test]
    fn an_unknown_condition_recaps_its_outlook_never_a_bare_unknown() {
        let row = ScopeAssessment {
            outlook: ThreatOutlook::Watch,
            ..ScopeAssessment::unknown(station_contracts::publication::Scope::Enterprise)
        };
        let recap = Recap {
            conditions: std::slice::from_ref(&row),
            vulnerability: None,
            advisory: None,
            action: None,
            guidance: None,
        };
        let rows = rows(&recap, 0, true);
        assert_eq!(
            (rows[0].label.as_str(), rows[0].value.as_str()),
            ("Enterprise", "Outlook Watch")
        );
    }
}
