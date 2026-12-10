use super::cg::{ROW_PITCH, body_bottom, measure_row, row, upper};
use super::chrome::{
    BODY_PX, HEADING_INK, LEFT, META_PX, PRIMARY_PX, RIGHT, SECONDARY_PX, TOP, column_header,
};
use crate::canvas::{CREAM, GOLD, Painter, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::text::Face::Display;
use station_contracts::publication::VulnerabilityCard;

// Vulnerability board columns (R04).
pub(super) const VULN_PRODUCT_X: f32 = 500.0;
const VULN_MARKS_X: f32 = 1190.0;
const VULN_CVSS_RIGHT: f32 = 1470.0;

/// Vulnerability board: one aligned upper-case row per catalog entry under
/// a stable heading (R04); a page with a single entry is its detail page.
pub(super) fn vulnerabilities(p: &mut Painter, cards: &[VulnerabilityCard]) {
    match cards {
        [card] => detail(p, card),
        _ => board(p, cards),
    }
}

fn product(card: &VulnerabilityCard) -> String {
    let what = [card.vendor.as_deref(), card.product.as_deref()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    if what.is_empty() {
        "PRODUCT NOT STATED".to_string()
    } else {
        // Vendor and product names stay exactly as published.
        what
    }
}

fn cvss_score(card: &VulnerabilityCard) -> Option<f64> {
    card.cvss_score
        .filter(|s| s.is_finite() && (0.0..=10.0).contains(s))
}

/// The written-label key for the row marks.
fn mark_key(p: &mut Painter) {
    // Below the last possible row and clear of a raised footer.
    let y = body_bottom(p) + if p.raise > 0.0 { 10.0 } else { 4.0 };
    p.shape(Shape::Square, LEFT + 12.0, y - 11.0, 12.0, GOLD);
    let end = p.text(Display, "KNOWN EXPLOITED", LEFT + 34.0, y, META_PX, GOLD);
    p.shape(
        Shape::TriangleBang,
        end + 46.0,
        y - 12.0,
        14.0,
        WARNING_ORANGE,
    );
    p.text(
        Display,
        "KNOWN RANSOMWARE USE",
        end + 70.0,
        y,
        META_PX,
        WARNING_ORANGE,
    );
}

fn board(p: &mut Painter, cards: &[VulnerabilityCard]) {
    column_header(
        p,
        &[
            ("CVE", LEFT),
            ("AFFECTED PRODUCT", VULN_PRODUCT_X),
            ("CVSS", -VULN_CVSS_RIGHT),
            ("KEV DUE", -RIGHT),
        ],
    );
    // Under a raised footer the rows close up so the marks key keeps its
    // own line above it.
    let lift = if p.raise > 0.0 { ROW_PITCH - 60.0 } else { 0.0 };
    for (index, card) in (0u8..).zip(cards) {
        let y = row(usize::from(index)) - f32::from(index) * lift;
        // The identifier is drawn whole at body size; the column fits the
        // longest CVE form.
        p.text(Display, &card.cve_id, LEFT, y, BODY_PX, TITLE_YELLOW);
        p.text_whole(
            Display,
            &product(card),
            VULN_PRODUCT_X,
            y,
            BODY_PX,
            VULN_MARKS_X - VULN_PRODUCT_X - 24.0,
            WHITE,
        );
        let mut x = VULN_MARKS_X + 14.0;
        if card.kev_date_added.is_some() {
            p.shape(Shape::Square, x, y - 14.0, 13.0, GOLD);
            x += 36.0;
        }
        if card.known_ransomware_use == Some(true) {
            p.shape(Shape::TriangleBang, x, y - 15.0, 15.0, WARNING_ORANGE);
        }
        let cvss = cvss_score(card).map_or_else(|| "N/A".to_string(), |s| format!("{s:.1}"));
        p.text_right(Display, &cvss, VULN_CVSS_RIGHT, y, BODY_PX, WHITE);
        let due = card.kev_due_date.as_deref().unwrap_or("NONE");
        p.text_right(Display, due, RIGHT, y, BODY_PX, CREAM);
    }
    mark_key(p);
}

/// One catalog entry (R02 measurement column): the identifier large, the
/// product as published, the description, then aligned measurements, each
/// with its attribution and date.
#[expect(
    clippy::cast_precision_loss,
    reason = "the detail page has at most six measurement rows"
)]
fn detail(p: &mut Painter, card: &VulnerabilityCard) {
    p.text(
        Display,
        &card.cve_id,
        LEFT,
        TOP + 64.0,
        PRIMARY_PX,
        TITLE_YELLOW,
    );
    let room = RIGHT - LEFT;
    let product = product(card);
    let px = p
        .fit(Display, &product, &[SECONDARY_PX, BODY_PX], room)
        .unwrap_or(BODY_PX);
    p.text_whole(Display, &product, LEFT, TOP + 124.0, px, room, WHITE);
    let name = card
        .name
        .as_deref()
        .unwrap_or("No description supplied by the source");
    let (lines, _) = p.fonts.wrap(Display, &upper(name), BODY_PX, &[room], 2);
    for (index, line) in lines.iter().enumerate() {
        p.text(
            Display,
            line,
            LEFT,
            TOP + 182.0 + index as f32 * 54.0,
            BODY_PX,
            CREAM,
        );
    }

    let listed = card
        .kev_date_added
        .as_ref()
        .map_or_else(|| "NOT LISTED".to_string(), |d| format!("LISTED {d}"));
    let due = card.kev_due_date.clone().unwrap_or_else(|| "NONE".into());
    let ransomware = match card.known_ransomware_use {
        Some(true) => "KNOWN",
        Some(false) => "NOT KNOWN",
        None => "NOT STATED",
    };
    let cvss = match cvss_score(card) {
        Some(score) => {
            let version = card
                .cvss_version
                .as_ref()
                .map(|v| format!(" v{v}"))
                .unwrap_or_default();
            let issuer = card
                .cvss_issuer
                .as_ref()
                .map(|i| format!(" BY {i}"))
                .unwrap_or_default();
            format!("{score:.1}{version}{issuer}")
        }
        None => "NOT STATED".to_string(),
    };
    let epss = match card.epss_probability.filter(|v| v.is_finite()) {
        Some(probability) => {
            let percent = (probability * 100.0).clamp(0.0, 100.0);
            match &card.epss_date {
                Some(date) => format!("{percent:.1}% ON {date}"),
                None => format!("{percent:.1}%"),
            }
        }
        None => "NOT STATED".to_string(),
    };
    let fix = match card.fix_available {
        Some(true) => "VENDOR FIX AVAILABLE",
        Some(false) => "NO VENDOR FIX YET",
        None => "NOT ESTABLISHED",
    };
    let half = LEFT.midpoint(RIGHT);
    let columns = [(LEFT, half - 40.0), (half + 40.0, RIGHT)];
    let cells: [(&str, String); 6] = [
        ("Known exploited", listed),
        ("CVSS", cvss),
        ("KEV due date", due),
        ("EPSS", epss),
        ("Ransomware use", ransomware.to_string()),
        ("Fix", fix.to_string()),
    ];
    let top = TOP + 314.0;
    p.text(
        Display,
        "MEASUREMENTS",
        LEFT,
        top - 54.0,
        META_PX,
        HEADING_INK,
    );
    for (index, (label, value)) in cells.iter().enumerate() {
        let baseline = top + (index / 2) as f32 * 68.0;
        let span = columns[index % 2];
        let mut left = span.0;
        if index == 0 && card.kev_date_added.is_some() {
            p.shape(Shape::Square, left + 12.0, baseline - 14.0, 13.0, GOLD);
            left += 36.0;
        }
        if index == 4 && card.known_ransomware_use == Some(true) {
            p.shape(
                Shape::TriangleBang,
                left + 14.0,
                baseline - 15.0,
                15.0,
                WARNING_ORANGE,
            );
            left += 40.0;
        }
        measure_row(
            p,
            label,
            value,
            (left, span.1),
            baseline,
            (HEADING_INK, WHITE),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::Fonts;
    use std::path::PathBuf;

    /// With the licensed faces the longest CVE form fits its column at body
    /// size, so the identifier is never shortened.
    #[test]
    fn a_long_cve_identifier_fits_its_column_at_body_size() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let loaded = crate::assets::load(&root);
        let mut fonts =
            Fonts::new(loaded.primary_font, loaded.accent_font).with_display(loaded.display_font);
        assert!(fonts.has_display());
        assert!(fonts.width(Display, "CVE-2099-1234567", BODY_PX) < VULN_PRODUCT_X - LEFT - 16.0);
    }
}
