use super::cg::{
    CELL, PERIOD, TABLE_ROWS, big_row, cell, cell_rows, date, period_line, period_lines,
    period_pair, upper,
};
use super::chrome::{LEFT, META_PX, RIGHT, column_header};
use crate::canvas::{CREAM, GOLD, PALE_BLUE, Painter, Shape, TITLE_YELLOW, WARNING_ORANGE, WHITE};
use crate::text::Fonts;
use station_contracts::publication::VulnerabilityCard;

// Vulnerability board columns (R04): the identifier in a 16-cell column,
// then the marks as a column of their own (known exploited, known
// ransomware use), each at one x on every row under its heading, and the
// US due date right-aligned at the body edge; the product takes the whole
// width of the rows under its identifier, so most entries take two rows
// and a board holds three.
/// Centre of the known-exploited mark, one blank cell after the identifier.
pub(crate) const EXPLOITED_X: f32 = LEFT + CELL + super::item::PITCH + 18.0;
/// Centre of the known-ransomware mark, past the exploited heading.
const RANSOMWARE_X: f32 = EXPLOITED_X + 230.0;
/// The "NEW" word, past the ransomware mark and clear of the due date.
const NEW_X: f32 = RANSOMWARE_X + 90.0;

/// Whether the catalog listed `card` on the board's own (UTC) day.
pub(crate) fn listed_today(card: &VulnerabilityCard, today_unix: i64) -> bool {
    card.kev_date_added
        .as_deref()
        .and_then(station_products::time::iso_day)
        .is_some_and(|day| day == today_unix.div_euclid(86_400))
}
/// Rows a product may take under its identifier.
const PRODUCT_ROWS: usize = 2;

/// Vulnerability board: one aligned upper-case row per catalog entry under
/// a stable heading (R04); a page with a single entry is its detail page.
pub(super) fn vulnerabilities(p: &mut Painter, cards: &[VulnerabilityCard]) {
    match cards {
        // An entry whose detail does not fit the page is a one-row board.
        [card] if detail_lines(p.fonts, card, p.today_unix) <= period_lines(p) => detail(p, card),
        _ => board(p, cards),
    }
}

/// Vendor and product as published, the vendor said once.
fn product(card: &VulnerabilityCard) -> String {
    card.product_label()
        .unwrap_or_else(|| "PRODUCT NOT STATED".to_string())
}

fn cvss_score(card: &VulnerabilityCard) -> Option<f64> {
    card.cvss_score
        .filter(|s| s.is_finite() && (0.0..=10.0).contains(s))
}

/// The marks' column headings, each mark over its written label at the
/// x its rows use, so the column reads down the board.
fn mark_key(p: &mut Painter) {
    let y = super::cg::HEADER;
    p.shape(Shape::Square, EXPLOITED_X, y - 11.0, 12.0, GOLD);
    p.text("EXPLOITED", EXPLOITED_X + 22.0, y, META_PX, GOLD);
    p.shape(
        Shape::TriangleBang,
        RANSOMWARE_X,
        y - 12.0,
        14.0,
        WARNING_ORANGE,
    );
    p.text(
        "RANSOMWARE",
        RANSOMWARE_X + 24.0,
        y,
        META_PX,
        WARNING_ORANGE,
    );
}

/// A card off the catalog: FIRST's 30-day exploitation probability in the
/// marks' slot ("31% CHANCE"), so the slot is never blank; the model date
/// is in the credits.
fn chance(card: &VulnerabilityCard) -> Option<String> {
    let probability = card.epss_probability.filter(|v| v.is_finite())?;
    Some(format!(
        "{:.0}% CHANCE",
        (probability * 100.0).clamp(0.0, 100.0)
    ))
}

/// The detail page's EPSS row (docs/08 "Vulnerability board and detail"):
/// the chance with FIRST's percentile beside it, never the percentile
/// alone ("31% CHANCE (92ND PCTL)"), and the score's date. The percentile
/// is cut to a whole number, so 0.9749 reads 97TH: at least that share of
/// scored CVEs score the same or lower.
fn epss_row(card: &VulnerabilityCard, today_unix: i64) -> Option<(String, String)> {
    let chance = chance(card)?;
    let label = match card.epss_percentile.filter(|v| v.is_finite()) {
        Some(pct) => {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to 0..=99 before the cast"
            )]
            let n = (pct * 100.0).floor().clamp(0.0, 99.0) as u32;
            let suffix = match (n % 10, n % 100) {
                (_, 11..=13) | (0 | 4..=9, _) => "TH",
                (1, _) => "ST",
                (2, _) => "ND",
                _ => "RD",
            };
            format!("{chance} ({n}{suffix} PCTL)")
        }
        None => chance,
    };
    let day = card.epss_date.as_ref().map_or_else(String::new, |d| {
        date(d, today_unix).unwrap_or_else(|| d.clone())
    });
    Some((label, day))
}

/// The board's severity cell: "CVSS 9.8", "CVSS 10"; `None` without a
/// score, here or on the detail page.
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
/// room. A card with no score has no cell and no detail row.
/// EPSS is not drawn beside a KEV listing (see `measurements`).
fn board(p: &mut Painter, cards: &[VulnerabilityCard]) {
    let px = PERIOD.px;
    column_header(p, &[("CVE AND PRODUCT", LEFT), ("US DUE", -RIGHT)]);
    mark_key(p);
    let mut index = 0;
    for card in cards {
        let y = big_row(index);
        // The longest CVE form is 16 characters: it fits its column whole.
        p.text_whole(&card.cve_id, LEFT, y, px, CELL, TITLE_YELLOW);
        if card.kev_date_added.is_some() {
            p.shape(Shape::Square, EXPLOITED_X, y - 22.0, 18.0, GOLD);
        } else if let Some(chance) = chance(card) {
            p.text(&chance, EXPLOITED_X - 18.0, y, px, PALE_BLUE);
        }
        if card.known_ransomware_use == Some(true) {
            p.shape(
                Shape::TriangleBang,
                RANSOMWARE_X,
                y - 22.0,
                20.0,
                WARNING_ORANGE,
            );
        }
        // A listing of the board's own day: the viewer sees the board move.
        if listed_today(card, p.today_unix) {
            p.text("NEW", NEW_X, y, px, TITLE_YELLOW);
        }
        // No due date, no cell: an empty label says nothing.
        if let Some(d) = &card.kev_due_date {
            let due = date(d, p.today_unix).unwrap_or_else(|| d.clone());
            p.text_right(&due, RIGHT, y, px, CREAM);
        }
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
/// lines) and the measurement rows.
const PRODUCT_LINES: usize = 2;

fn detail_lines(fonts: &mut Fonts, card: &VulnerabilityCard, today_unix: i64) -> usize {
    1 + cell_rows(fonts, &product(card), RIGHT - LEFT).min(PRODUCT_LINES)
        + measurements(card, today_unix).len()
}

/// The rows under the product, each a left part and a right part, only
/// for what is known (no empty label: an absent field is no row): the
/// impact; the listing and its US due date (a due date always says whom it
/// binds); CVSS with its version and issuer; the EPSS chance and percentile
/// only without
/// a listing (a listing is exploitation observed; EPSS, a prediction of
/// it, is not shown beside it); a stated fix, or the record's word that
/// there is none yet; CISA's action.
fn measurements(card: &VulnerabilityCard, today_unix: i64) -> Vec<(String, String)> {
    let day = |d: &String| date(d, today_unix).unwrap_or_else(|| d.clone());
    let mut rows = Vec::new();
    if let Some(impact) = &card.impact {
        rows.push((impact.clone(), String::new()));
    }
    let listed = card
        .kev_date_added
        .as_ref()
        .map(|d| format!("LISTED {}", day(d)));
    let due = card
        .kev_due_date
        .as_ref()
        .map(|d| format!("US DUE {}", day(d)));
    if listed.is_some() || due.is_some() {
        rows.push((listed.unwrap_or_default(), due.unwrap_or_default()));
    }
    if let Some(score) = cvss_score(card) {
        let cvss = match &card.cvss_version {
            Some(version) => format!("CVSS {score:.1} V{version}"),
            None => format!("CVSS {score:.1}"),
        };
        let by = card.cvss_issuer.as_ref().map_or_else(String::new, |i| {
            upper(&format!("by {}", crate::text::clean(i)))
        });
        rows.push((cvss, by));
    }
    if card.kev_date_added.is_none()
        && let Some(row) = epss_row(card, today_unix)
    {
        rows.push(row);
    }
    match card.fix_available {
        Some(true) => rows.push(("VENDOR FIX AVAILABLE".to_string(), String::new())),
        Some(false) => rows.push(("NO VENDOR FIX YET".to_string(), String::new())),
        None => {}
    }
    if let Some(action) = &card.kev_action {
        rows.push((format!("CISA: {action}"), String::new()));
    }
    rows
}

/// One catalog entry in the period lettering (R02 at R08's size): the
/// identifier, the product as published, then the impact, listing and US
/// due date, CVSS and its issuer, the EPSS chance off the catalog, the fix
/// and CISA's action; known ransomware use in words beside the identifier.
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
    let rows = measurements(card, p.today_unix);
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
    fn the_detail_page_draws_the_epss_percentile_beside_the_chance() {
        let today = 20_432 * 86_400; // 2025-12-10
        let card = |percentile: Option<f64>| VulnerabilityCard {
            cve_id: "CVE-2099-0001".into(),
            epss_probability: Some(0.312),
            epss_percentile: percentile,
            epss_date: Some("2025-12-10".into()),
            ..VulnerabilityCard::default()
        };
        let epss = |c: &VulnerabilityCard| {
            measurements(c, today)
                .into_iter()
                .find(|(label, _)| label.contains("CHANCE"))
        };
        // FIRST's percentile is cut, not rounded: 0.9749 is the 97th.
        assert_eq!(
            epss(&card(Some(0.9749))),
            Some(("31% CHANCE (97TH PCTL)".into(), "10 DEC".into()))
        );
        for (pct, form) in [
            (0.921, "92ND"),
            (0.111, "11TH"),
            (0.013, "1ST"),
            (0.233, "23RD"),
            (0.99984, "99TH"),
        ] {
            let (label, _) = epss(&card(Some(pct))).unwrap();
            assert!(label.ends_with(&format!("({form} PCTL)")), "{pct}: {label}");
        }
        // The percentile is never drawn alone; the chance can be.
        assert_eq!(epss(&card(None)).unwrap().0, "31% CHANCE");
        // Within the period line: 32 characters with one space between.
        let longest = VulnerabilityCard {
            epss_probability: Some(1.0),
            ..card(Some(0.99))
        };
        let (label, value) = epss(&longest).unwrap();
        assert!(label.len() + 1 + value.len() <= 32, "{label} {value}");
        // A listed card shows no prediction beside observed exploitation.
        let listed = VulnerabilityCard {
            kev_date_added: Some("2025-12-01".into()),
            ..card(Some(0.9749))
        };
        assert_eq!(epss(&listed), None);
    }
}
