use super::cg::{
    CELL, PERIOD, TABLE_ROWS, big_row, cell, cell_rows, period_line, period_lines, period_pair,
};
use super::chrome::{LEFT, META_PX, RIGHT, column_header};
use crate::canvas::{CREAM, GOLD, PALE_BLUE, Painter, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::text::Fonts;
use station_contracts::publication::VulnerabilityCard;

// Vulnerability board columns (R04): the identifier in a 16-cell column,
// the marks, and the KEV due date right-aligned at the body edge; the
// product takes the whole width of the rows under its identifier, so most
// entries take two rows and a board holds three.
const VULN_MARKS_X: f32 = LEFT + CELL + 24.0;
/// Rows a product may take under its identifier.
const PRODUCT_ROWS: usize = 2;

/// Vulnerability board: one aligned upper-case row per catalog entry under
/// a stable heading (R04); a page with a single entry is its detail page.
pub(super) fn vulnerabilities(p: &mut Painter, cards: &[VulnerabilityCard]) {
    match cards {
        // An entry whose detail does not fit the page is a one-row board.
        [card] if detail_lines(p.fonts, card) <= period_lines(p) => detail(p, card),
        _ => board(p, cards),
    }
}

/// Vendor and product as published, the vendor said once.
fn product(card: &VulnerabilityCard) -> String {
    card.product_label()
        .unwrap_or_else(|| "PRODUCT NOT STATED".to_string())
}

/// A card with no CVSS score: the station does not have one, which is not
/// "not applicable" (a score may exist that the station has not fetched).
const UNKNOWN_SCORE: &str = "UNKNOWN";

fn cvss_score(card: &VulnerabilityCard) -> Option<f64> {
    card.cvss_score
        .filter(|s| s.is_finite() && (0.0..=10.0).contains(s))
}

/// The written-label key for the row marks, in the column heading over
/// them, so it never meets a row.
fn mark_key(p: &mut Painter) {
    let y = super::cg::HEADER;
    let x = VULN_MARKS_X;
    p.shape(Shape::Square, x, y - 11.0, 12.0, GOLD);
    let end = p.text("KNOWN EXPLOITED", x + 22.0, y, META_PX, GOLD);
    p.shape(
        Shape::TriangleBang,
        end + 34.0,
        y - 12.0,
        14.0,
        WARNING_ORANGE,
    );
    p.text(
        "KNOWN RANSOMWARE USE",
        end + 58.0,
        y,
        META_PX,
        WARNING_ORANGE,
    );
}

/// The board's severity cell: "CVSS 9.8", "CVSS 10"; `None` without a
/// score (the detail page says UNKNOWN).
fn score_cell(card: &VulnerabilityCard) -> Option<String> {
    cvss_score(card).map(|score| {
        if score >= 10.0 {
            "CVSS 10".to_string()
        } else {
            format!("CVSS {score:.1}")
        }
    })
}

/// Whether the score is right-aligned on the product's last row (one
/// blank cell after the product) or needs a row of its own.
fn score_on_product_row(fonts: &mut Fonts, card: &VulnerabilityCard) -> bool {
    let Some(score) = score_cell(card) else {
        return true;
    };
    let lines = cell(fonts, &product(card), RIGHT - LEFT, PRODUCT_ROWS);
    let last = lines.last().map_or(0.0, |l| fonts.width(l, PERIOD.px));
    LEFT + last + super::item::PITCH + fonts.width(&score, PERIOD.px) <= RIGHT
}

/// Rows a card takes on the board: its identifier, its product, and a row
/// for its score when the product's last row has no room for it.
fn card_rows(fonts: &mut Fonts, card: &VulnerabilityCard) -> usize {
    1 + cell_rows(fonts, &product(card), RIGHT - LEFT).min(PRODUCT_ROWS)
        + usize::from(!score_on_product_row(fonts, card))
}

/// Cards of a board page whose rows fit the table; one card is its detail
/// page.
pub(super) fn fitted(fonts: &mut Fonts, cards: &[VulnerabilityCard]) -> usize {
    if cards.len() < 2 {
        return cards.len();
    }
    let mut rows = 0;
    let mut fitted = 0;
    for card in cards {
        rows += card_rows(fonts, card);
        if rows > TABLE_ROWS {
            break;
        }
        fitted += 1;
    }
    fitted.max(1)
}

/// The board in the period lettering (R04 at R08's size): each entry's
/// identifier in yellow with its marks and KEV due date, its product on
/// the rows below with its CVSS score ("CVSS 9.8") right-aligned on the
/// product's last row, or on a row of its own when the product leaves no
/// room. A card with no score has no cell; its detail page says UNKNOWN.
/// EPSS is not drawn beside a KEV listing (see `measurements`).
fn board(p: &mut Painter, cards: &[VulnerabilityCard]) {
    let px = PERIOD.px;
    column_header(p, &[("CVE AND PRODUCT", LEFT), ("KEV DUE", -RIGHT)]);
    mark_key(p);
    let mut index = 0;
    for card in cards {
        let y = big_row(index);
        // The longest CVE form is 16 characters: it fits its column whole.
        p.text_whole(&card.cve_id, LEFT, y, px, CELL, TITLE_YELLOW);
        let mut x = VULN_MARKS_X + 18.0;
        if card.kev_date_added.is_some() {
            p.shape(Shape::Square, x, y - 22.0, 18.0, GOLD);
            x += 48.0;
        }
        if card.known_ransomware_use == Some(true) {
            p.shape(Shape::TriangleBang, x, y - 22.0, 20.0, WARNING_ORANGE);
        }
        let due = card.kev_due_date.as_deref().unwrap_or("NONE");
        p.text_right(due, RIGHT, y, px, CREAM);
        let beside = score_on_product_row(p.fonts, card);
        for line in cell(p.fonts, &product(card), RIGHT - LEFT, PRODUCT_ROWS) {
            index += 1;
            p.text(&line, LEFT, big_row(index), px, WHITE);
        }
        if let Some(score) = score_cell(card) {
            if !beside {
                index += 1;
            }
            p.text_right(&score, RIGHT, big_row(index), px, PALE_BLUE);
        }
        index += 1;
    }
}

/// Lines of a detail page: the identifier, the product (at most two
/// lines) and the five measurement rows.
const PRODUCT_LINES: usize = 2;

fn detail_lines(fonts: &mut Fonts, card: &VulnerabilityCard) -> usize {
    1 + cell_rows(fonts, &product(card), RIGHT - LEFT).min(PRODUCT_LINES) + measurements(card).len()
}

/// The measurement rows: a KEV due date only beside a listing or a stated
/// date, EPSS only without a listing (a listing is exploitation observed;
/// EPSS, a prediction of it, is not shown beside it).
fn measurements(card: &VulnerabilityCard) -> Vec<(&'static str, String)> {
    let listed = card
        .kev_date_added
        .as_ref()
        .map_or_else(|| "NOT LISTED".to_string(), |d| format!("LISTED {d}"));
    let cvss = cvss_score(card).map_or_else(
        || UNKNOWN_SCORE.to_string(),
        |score| match &card.cvss_version {
            Some(version) => format!("{score:.1} V{version}"),
            None => format!("{score:.1}"),
        },
    );
    let fix = match card.fix_available {
        Some(true) => "VENDOR FIX AVAILABLE",
        Some(false) => "NO VENDOR FIX YET",
        None => "NOT ESTABLISHED",
    };
    let mut rows = vec![("KEV", listed)];
    if card.kev_date_added.is_some() || card.kev_due_date.is_some() {
        let due = card.kev_due_date.clone().unwrap_or_else(|| "NONE".into());
        rows.push(("KEV due", due));
    }
    rows.push(("CVSS", cvss));
    if card.kev_date_added.is_none() {
        rows.push(("EPSS", epss_value(card)));
    }
    rows.push(("Fix", fix.to_string()));
    rows
}

/// EPSS as "31% (92ND PCTL) 2099-01-01": probability, percentile and the
/// model's date, each when published.
fn epss_value(card: &VulnerabilityCard) -> String {
    let Some(probability) = card.epss_probability.filter(|v| v.is_finite()) else {
        return "NOT STATED".to_string();
    };
    let mut value = format!("{:.0}%", (probability * 100.0).clamp(0.0, 100.0));
    if let Some(percentile) = card.epss_percentile.filter(|v| v.is_finite()) {
        value = format!("{value} ({} PCTL)", ordinal(percentile));
    }
    if let Some(date) = &card.epss_date {
        value.push(' ');
        value.push_str(date);
    }
    value
}

/// A percentile in 0..=1 as an ordinal ("92ND").
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the percentile is clamped to 0..=100 before the cast"
)]
fn ordinal(percentile: f64) -> String {
    let n = (percentile * 100.0).clamp(0.0, 100.0).floor() as u32;
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "TH",
        (1, _) => "ST",
        (2, _) => "ND",
        (3, _) => "RD",
        _ => "TH",
    };
    format!("{n}{suffix}")
}

/// One catalog entry in the period lettering (R02 at R08's size): the
/// identifier, the product as published, then label and value rows for
/// the KEV listing, its due date, CVSS, EPSS and the fix; known ransomware
/// use in words beside the identifier. The description and the
/// scores' attribution are spoken, not drawn (docs/08 C12 "Page budgets").
fn detail(p: &mut Painter, card: &VulnerabilityCard) {
    let px = PERIOD.px;
    let room = RIGHT - LEFT;
    p.text_whole(&card.cve_id, LEFT, period_line(0), px, room, TITLE_YELLOW);
    if card.known_ransomware_use == Some(true) {
        const RANSOMWARE: &str = "KNOWN RANSOMWARE USE";
        let left = p.text_right(RANSOMWARE, RIGHT, period_line(0), META_PX, WARNING_ORANGE);
        p.shape(
            Shape::TriangleBang,
            left - 34.0,
            period_line(0) - 14.0,
            15.0,
            WARNING_ORANGE,
        );
    }
    let mut line = 1;
    for text in cell(p.fonts, &product(card), room, PRODUCT_LINES) {
        p.text(&text, LEFT, period_line(line), px, WHITE);
        line += 1;
    }
    let rows = measurements(card);
    // No legend mark beside a label: "LISTED" says it, and a mark flush
    // against "KEV" read as a broken character.
    for (index, (label, value)) in rows.iter().enumerate() {
        period_pair(p, label, value, period_line(line + index));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Fonts;
    use std::path::PathBuf;

    /// With the bundled face the longest CVE form fits its column in the
    /// period lettering, so the identifier is never shortened.
    #[test]
    fn a_long_cve_identifier_fits_its_column_in_the_period_lettering() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let loaded = crate::assets::load(&root);
        let mut fonts = Fonts::new(loaded.fonts);
        assert!(fonts.has_font());
        let px = crate::geometry::TEXT_PX;
        assert!(fonts.width("CVE-2099-1234567", px) <= CELL);
        assert!(fonts.width("CVE-2099-12345678", px) > CELL);
    }

    #[test]
    fn a_product_wraps_under_its_identifier_and_the_board_fits_whole_rows() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut fonts = Fonts::new(crate::assets::load(&root).fonts);
        let card = |product: &str| VulnerabilityCard {
            cve_id: "CVE-2099-0001".into(),
            product: Some(product.into()),
            ..VulnerabilityCard::default()
        };
        // 32 characters on a product row, so only a longer product takes
        // a third row.
        assert_eq!(
            card_rows(&mut fonts, &card("Example Systems Mail Relay")),
            2
        );
        assert_eq!(
            card_rows(&mut fonts, &card("Example Systems Enterprise Mail Relay")),
            3
        );
        let cards = vec![card("Example Systems Mail Relay"); 4];
        assert_eq!(fitted(&mut fonts, &cards), 3);
    }

    #[test]
    fn a_percentile_reads_as_an_ordinal() {
        assert_eq!(ordinal(0.923), "92ND");
        assert_eq!(ordinal(0.115), "11TH");
        assert_eq!(ordinal(0.01), "1ST");
        assert_eq!(ordinal(1.0), "100TH");
    }
}
