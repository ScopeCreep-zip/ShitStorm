//! The on-air information design (reports "PacketWeather on air
//! information design"): the Local Forecast's R08 banner and the
//! vulnerability board's marks column, measured on drawn frames.

use super::common::{NOW, count_color, dump, frame, ink, pixel, renderer, single_page_plan};
use station_contracts::publication::{Scope, ThreatOutlook, VulnerabilityCard};
use station_contracts::scene::{
    ForecastAlert, ForecastLine, ForecastPeriod, LocalForecast, PageBody,
};
use station_renderer::canvas::GOLD;
use station_renderer::{PANEL_BOTTOM, PANEL_TOP, SAFE_LEFT, SAFE_RIGHT};

/// The panel's text margins and the period cell pitch (docs/08 C12).
const LEFT: i32 = 128;
const RIGHT: i32 = 1792;
const PITCH: i32 = 45;

/// Ink in a region counted row by row: the panel's ground is a vertical
/// gradient, so each row has its own ground colour.
pub(super) fn row_ink(frame: &[u8], x0: i32, x1: i32, y0: i32, y1: i32) -> usize {
    (y0..y1).map(|y| ink(frame, x0, x1, y, y + 1)).sum()
}

/// Top rows of the lettered bands across the body, in order.
fn bands(frame: &[u8], x0: i32, x1: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut start = None;
    for y in PANEL_TOP + 8..PANEL_BOTTOM - 8 {
        let lettered = ink(frame, x0, x1, y, y + 1) > 6;
        match (lettered, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                out.push((s, y));
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// The banner: an asterisk at each of the panel's text margins on each of
/// its rows (R08's columns 1 and 32), the text centred between them, then
/// a blank row before the period's paragraph.
#[test]
fn the_watch_banner_is_framed_in_asterisks_and_set_off_by_a_blank_row() {
    let forecast = LocalForecast {
        periods: vec![ForecastPeriod {
            label: "Tonight".into(),
            lines: vec![ForecastLine {
                text: "Looking ahead, a disturbance on the horizon for consumers.".into(),
                credit_ids: vec!["kev".into()],
                evidence_ids: vec![],
                display: Some("DISTURBANCE ON THE\nHORIZON...CONSUMERS".into()),
            }],
        }],
        alert: Some(ForecastAlert {
            outlook: ThreatOutlook::Watch,
            scopes: vec![
                Scope::Enterprise,
                Scope::Developer,
                Scope::InternetInfrastructure,
            ],
            valid_until_unix: NOW + 7 * 86_400,
            text: "Looking ahead, a cyber watch, until December 17.".into(),
            display:
                "CYBER WATCH FOR ENTERPRISE,\nDEVELOPERS AND INTERNET\nINFRASTRUCTURE UNTIL 17 DEC"
                    .into(),
            credit_ids: vec!["kev".into()],
            evidence_ids: vec![],
        }),
    };
    let plan = single_page_plan(
        "Local Forecast",
        PageBody::LocalForecast { forecast },
        &["CISA"],
        None,
    );
    let drawn = frame(&mut renderer(), &plan, 150, None, NOW);
    dump("information-banner", &drawn);
    let rows = bands(&drawn, SAFE_LEFT + 16, SAFE_RIGHT - 16);
    assert!(rows.len() >= 5, "{rows:?}");
    // Inked columns of a row band, left to right: a pixel off the panel's
    // ground, which is one colour along each row.
    #[expect(clippy::cast_sign_loss, reason = "frame coordinates are positive")]
    let at = |x: i32, y: i32| pixel(&drawn, x as usize, y as usize);
    let inked = |top: i32, bottom: i32| -> Vec<i32> {
        (SAFE_LEFT + 16..SAFE_RIGHT - 16)
            .filter(|&x| (top..bottom).any(|y| at(x, y) != at(LEFT - 12, y)))
            .collect()
    };
    for &(top, bottom) in &rows[..3] {
        let xs = inked(top, bottom);
        let (first, last) = (xs[0], xs[xs.len() - 1]);
        // The asterisks sit at the panel's text margins.
        assert!(
            (first - LEFT).abs() <= 8,
            "left asterisk at {first}, row {top}"
        );
        assert!(
            (last - RIGHT).abs() <= 8,
            "right asterisk at {last}, row {top}"
        );
        // The text is centred between them: equal clear runs each side.
        let gaps: Vec<(i32, i32)> = xs
            .windows(2)
            .filter(|w| w[1] - w[0] > PITCH / 2)
            .map(|w| (w[0], w[1]))
            .collect();
        let (left_gap, right_gap) = (gaps[0], gaps[gaps.len() - 1]);
        let (l, r) = (left_gap.1 - left_gap.0, right_gap.1 - right_gap.0);
        assert!(
            (l - r).abs() <= PITCH,
            "off centre at {top}: {l} px left, {r} px right"
        );
    }
    // Banner rows at the period leading; then a blank row.
    let pitch = rows[1].0 - rows[0].0;
    let gap = rows[3].0 - rows[2].0;
    assert!(
        gap >= pitch * 2 - 4,
        "no blank row: pitch {pitch}, gap {gap}"
    );
    // The body is not framed: nothing at the right margin under the banner.
    assert!(row_ink(&drawn, RIGHT - PITCH, RIGHT + 4, rows[3].0, rows[3].1) < 6);
}

fn card(id: &str, product: &str) -> VulnerabilityCard {
    VulnerabilityCard {
        cve_id: id.into(),
        vendor: Some("Example".into()),
        product: Some(product.into()),
        kev_date_added: Some("2026-12-10".into()),
        kev_due_date: Some("2026-12-13".into()),
        cvss_score: Some(9.1),
        ..VulnerabilityCard::default()
    }
}

/// The known-exploited marks are a column: every row's mark starts at one
/// x whatever the identifier's length, and the heading's mark sits within
/// it.
#[test]
fn the_exploited_marks_share_one_column_under_their_heading() {
    let cards = vec![
        card("CVE-2026-136858", "Relay"),
        card("CVE-2026-52910", "Gateway"),
        card("CVE-2026-1", "Router"),
    ];
    let plan = single_page_plan(
        "Vulnerability board",
        PageBody::Vulnerabilities { cards },
        &["CISA"],
        None,
    );
    let drawn = frame(&mut renderer(), &plan, 150, None, NOW);
    dump("information-board", &drawn);
    // The marks' column, past the 16-cell identifier.
    let (x0, x1) = (LEFT + 16 * PITCH, LEFT + 16 * PITCH + 140);
    let mut marks: Vec<(i32, i32)> = Vec::new();
    let mut band: Option<(i32, i32)> = None;
    for y in PANEL_TOP..PANEL_BOTTOM {
        let left = (x0..x1).find(|&x| count_color(&drawn, x, x + 1, y, y + 1, GOLD) > 0);
        match (left, band) {
            (Some(l), None) => band = Some((y, l)),
            (Some(l), Some((top, m))) => band = Some((top, m.min(l))),
            (None, Some(b)) => {
                marks.push(b);
                band = None;
            }
            (None, None) => {}
        }
    }
    assert_eq!(marks.len(), 4, "the heading and three rows: {marks:?}");
    let (heading, rows) = marks.split_first().unwrap();
    let left = rows[0].1;
    assert!(rows.iter().all(|r| (r.1 - left).abs() <= 1), "{rows:?}");
    assert!(
        heading.1 >= left && heading.1 <= left + 36,
        "heading mark at {} is not over the column at {left}",
        heading.1
    );
}
