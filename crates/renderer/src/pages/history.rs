//! History pages (docs/08 "History pages"): one subject of one period in
//! the 4000 Almanac grammar (R08 lettering, 32 columns, at most seven
//! lines): a one-fact line naming the window, column heads, named rows
//! with right-aligned figures for this window and the prior one, and a
//! closing line. A table row keeps its label and figures on one line: a
//! label too wide for its column takes its short form (the vendor's
//! parenthetical, "HPE"; a shorter condition wording), and only then is
//! cut at a word. Rows beyond the page's lines are left to the narration's
//! leaders, never squeezed; the lines a page must keep are refused whole
//! when they do not fit.

use super::cg::{PERIOD, cell, period_line, period_lines, upper};
use super::chrome::{LEFT, thousands};
use super::item::{COLUMN, PITCH};
use crate::canvas::{CREAM, Painter, Rgb, TITLE_YELLOW, WHITE};
use station_contracts::publication::{
    ConditionTime, CurrentCondition, KevRecord, Named, Period, RecordUnit, WeekPoint,
};
use station_contracts::scene::{HistoryPage, HistorySubject};
use station_products::time;

#[cfg(test)]
mod tests;

/// Right edges of the current and prior figure columns.
const CURRENT_RIGHT: f32 = LEFT + 23.0 * PITCH;
const PRIOR_RIGHT: f32 = LEFT + COLUMN;

/// One line of a history table.
struct Row {
    label: String,
    current: Option<String>,
    prior: Option<String>,
    color: Rgb,
    /// Rows a page may leave out at its foot (the fourth vendor under a
    /// correction strip); every other row is kept or the page refused.
    optional: bool,
    /// A row under the line it belongs to starts two columns in.
    indent: bool,
    /// Shorter labels, preferred in order when the label leaves no room
    /// for the figures.
    short: Vec<String>,
}

fn row(label: impl Into<String>, color: Rgb) -> Row {
    Row {
        label: upper(&label.into()),
        current: None,
        prior: None,
        color,
        optional: false,
        indent: false,
        short: Vec::new(),
    }
}

/// A row under its heading, two columns in.
fn under(label: impl Into<String>) -> Row {
    Row {
        indent: true,
        ..row(label, WHITE)
    }
}

fn figures(label: &str, current: String, prior: Option<String>, optional: bool) -> Row {
    Row {
        label: upper(label),
        current: Some(current),
        prior,
        color: WHITE,
        optional,
        indent: false,
        short: Vec::new(),
    }
}

/// The short form a name carries in its own parenthetical: "Hewlett
/// Packard Enterprise (HPE)" is "HPE".
fn short_form(name: &str) -> Option<String> {
    let (_, inner) = name.trim_end().strip_suffix(')')?.rsplit_once(" (")?;
    (!inner.is_empty() && !inner.contains(' ')).then(|| inner.to_string())
}

/// The window as the page dates it: "10 NOV-9 DEC".
fn range(page: &HistoryPage, today: i64) -> String {
    let date = |iso: &str| super::cg::date(iso, today).unwrap_or_else(|| iso.to_string());
    format!("{}-{}", date(&page.from), date(&page.to))
}

/// The period's length as a column head ("30 DAYS"), or as the records
/// page names it ("LAST 52 WEEKS").
fn length(period: Period) -> String {
    match period {
        Period::Quarter | Period::Year => format!("{} WEEKS", period.days() / 7),
        Period::Week | Period::Month => format!("{} DAYS", period.days()),
    }
}

fn prior_cell(prior: Option<u32>) -> String {
    prior.map_or_else(|| "N/A".to_string(), |n| thousands(u64::from(n)))
}

fn named_rows(rows: &[Named]) -> Vec<Row> {
    rows.iter()
        .enumerate()
        .map(|(i, n)| Row {
            short: short_form(&n.name).into_iter().collect(),
            ..figures(
                &n.name,
                thousands(u64::from(n.current)),
                Some(prior_cell(n.prior)),
                i >= 2,
            )
        })
        .collect()
}

/// The label as drawn left of `figure_left`: the label, else its first
/// short form that fits, else the label cut at the last word that fits.
fn fitted(p: &mut Painter, r: &Row, figure_left: f32) -> String {
    let px = PERIOD.px;
    let mut fits = |text: &str| LEFT + p.measure(text, px) + PITCH <= figure_left;
    if let Some(text) = std::iter::once(&r.label).chain(&r.short).find(|t| fits(t)) {
        return text.clone();
    }
    let words: Vec<&str> = r.label.split(' ').collect();
    (1..words.len())
        .rev()
        .map(|n| words[..n].join(" "))
        .find(|t| fits(t))
        .unwrap_or_else(|| {
            let mut cut = String::new();
            for ch in r.label.chars() {
                cut.push(ch);
                if !fits(&cut) {
                    cut.pop();
                    break;
                }
            }
            cut
        })
}

/// The lines a row takes: one for a row with figures, its label fitted
/// beside them; a row without figures wraps to the column.
fn lines_of(p: &mut Painter, r: &Row) -> Vec<String> {
    let px = PERIOD.px;
    let figure_left = match (&r.current, &r.prior) {
        (Some(c), Some(_)) => CURRENT_RIGHT - p.measure(c, px).max(3.0 * PITCH),
        (Some(c), None) => PRIOR_RIGHT - p.measure(c, px),
        (None, Some(x)) => PRIOR_RIGHT - p.measure(x, px),
        (None, None) if r.indent => return cell(p.fonts, &r.label, COLUMN - 2.0 * PITCH, 2),
        (None, None) => return cell(p.fonts, &r.label, COLUMN, 2),
    };
    vec![fitted(p, r, figure_left)]
}

/// Lay the rows out on the page's lines and draw them. Optional rows go
/// from the foot of the list first when the lines run out.
fn table(p: &mut Painter, rows: Vec<Row>) {
    let room = period_lines(p);
    let laid: Vec<(Row, Vec<String>)> = rows
        .into_iter()
        .map(|r| {
            let lines = lines_of(p, &r);
            (r, lines)
        })
        .collect();
    let mut need: usize = laid.iter().map(|(_, l)| l.len()).sum();
    let mut keep = vec![true; laid.len()];
    for (index, (r, lines)) in laid.iter().enumerate().rev() {
        if need <= room {
            break;
        }
        if r.optional {
            keep[index] = false;
            need -= lines.len();
        }
    }
    if need > room {
        p.fonts.record.push(crate::validate::Issue::Hidden {
            what: "history lines",
            count: need - room,
        });
    }
    let px = PERIOD.px;
    let mut line = 0;
    for ((r, lines), kept) in laid.iter().zip(keep) {
        if !kept {
            continue;
        }
        for text in lines {
            if line < room && !text.is_empty() {
                let x = if r.indent { LEFT + 2.0 * PITCH } else { LEFT };
                p.text(text, x, period_line(line), px, r.color);
            }
            line += 1;
        }
        let y = period_line(line.saturating_sub(1).min(room.saturating_sub(1)));
        match (&r.current, &r.prior) {
            (Some(c), Some(x)) => {
                p.text_right(c, CURRENT_RIGHT, y, px, r.color);
                p.text_right(x, PRIOR_RIGHT, y, px, r.color);
            }
            (Some(c), None) | (None, Some(c)) => {
                p.text_right(c, PRIOR_RIGHT, y, px, r.color);
            }
            (None, None) => {}
        }
    }
}

/// The column heads: the subject's name column, this window, the prior.
fn heads(name: &str, period: Period) -> Row {
    Row {
        label: name.to_string(),
        current: Some(format!("{} DAYS", period.days())),
        prior: Some("PRIOR".to_string()),
        color: CREAM,
        optional: false,
        indent: false,
        short: Vec::new(),
    }
}

fn vendors(p: &mut Painter, page: &HistoryPage, subject: (u32, Option<u32>, &[Named], u32)) {
    let (total, prior_total, rows, ransomware) = subject;
    let span = range(page, p.today_unix);
    let mut lines = vec![
        row(
            format!("{} known exploited listings", thousands(u64::from(total))),
            TITLE_YELLOW,
        ),
        row(span, TITLE_YELLOW),
    ];
    if total > 0 {
        lines.push(heads("VENDOR", page.period));
        lines.extend(named_rows(rows));
        lines.push(row(
            format!("Ransomware-linked: {ransomware} of {total}"),
            CREAM,
        ));
    } else if let Some(prior) = prior_total {
        lines.push(row(
            format!("Prior {} days: {prior}", page.period.days()),
            CREAM,
        ));
    }
    table(p, lines);
}

fn deadlines(p: &mut Painter, page: &HistoryPage, subject: (u32, Option<u32>, &[Named])) {
    let (total, prior_total, rows) = subject;
    let span = range(page, p.today_unix);
    let fact = format!("US agency deadlines {span}");
    let mut lines = vec![row(fact, TITLE_YELLOW), heads("VENDOR", page.period)];
    lines.extend(named_rows(rows));
    lines.push(figures(
        "All vendors",
        thousands(u64::from(total)),
        Some(prior_cell(prior_total)),
        false,
    ));
    // The total closes the table: keep it, leave a vendor out instead.
    if let Some(last) = lines.last_mut() {
        last.color = CREAM;
    }
    table(p, lines);
}

/// "95, WEEK OF 28 FEB 2022", "MAR 2022: 226 LISTINGS", "2022: 555
/// LISTINGS".
fn record_line(r: &KevRecord, today: i64) -> String {
    let start = time::iso_day(&r.start).map_or(0, |d| d * 86_400);
    let full = time::day_month_year(start).to_uppercase();
    match r.unit {
        RecordUnit::Week => format!(
            "{}, week of {}",
            thousands(u64::from(r.count)),
            super::cg::date(&r.start, today).unwrap_or(full)
        ),
        RecordUnit::Month => {
            let month = full.split_once(' ').map_or(full.as_str(), |(_, m)| m);
            format!("{month}: {} listings", thousands(u64::from(r.count)))
        }
        RecordUnit::Year => {
            let year = full.rsplit(' ').next().unwrap_or_default();
            format!("{year}: {} listings", thousands(u64::from(r.count)))
        }
    }
}

fn records(
    p: &mut Painter,
    page: &HistoryPage,
    subject: (&[KevRecord], u32, Option<&Named>),
) -> Option<String> {
    let (list, total, leader) = subject;
    let first = list.first()?;
    let today = p.today_unix;
    let from = super::cg::date(&first.records_from, today).unwrap_or_default();
    // Two title rows, broken before the date rather than inside it.
    let mut lines = vec![
        row("Known exploited records", TITLE_YELLOW),
        row(format!("since {from}"), TITLE_YELLOW),
    ];
    for (i, r) in list.iter().enumerate() {
        let head = if i == 0 {
            format!("Most listings in a {}", r.unit.noun())
        } else {
            format!("Most in a {}", r.unit.noun())
        };
        lines.push(row(head, CREAM));
        lines.push(under(record_line(r, today)));
    }
    // The window's figures close the page when lines allow; the records
    // are the subject and stay.
    lines.push(Row {
        optional: true,
        ..row(
            format!(
                "Last {}: {} listings",
                length(page.period).to_lowercase(),
                thousands(u64::from(total))
            ),
            CREAM,
        )
    });
    if let Some(n) = leader {
        let mut led = under(format!("{} led with {}", n.name, n.current));
        led.optional = true;
        lines.push(led);
    }
    table(p, lines);
    let launch = super::cg::date(&first.launch, today).unwrap_or_default();
    Some(format!("Catalog opened {launch}."))
}

/// Month initials under the first week of each month (52 bars), or every
/// week's date (13 bars).
fn chart(
    p: &mut Painter,
    page: &HistoryPage,
    points: &[WeekPoint],
    (total, prior, catalog): (u32, Option<u32>, u32),
) {
    p.text(
        "KNOWN EXPLOITED LISTINGS PER WEEK",
        LEFT,
        super::chrome::TOP + 34.0,
        super::chrome::SMALL_PX,
        CREAM,
    );
    let weekly = points.len() <= 13;
    let mut last_month = String::new();
    let slots: Vec<(Option<String>, Option<u32>)> = points
        .iter()
        .map(|w| {
            let date = super::cg::date(&w.at, p.today_unix).unwrap_or_default();
            let month = date.split(' ').nth(1).unwrap_or_default().to_string();
            let label = if weekly {
                Some(date)
            } else if month != last_month {
                month.chars().next().map(String::from)
            } else {
                None
            };
            last_month = month;
            (label, w.value)
        })
        .collect();
    super::trends::bars(p, &slots);
    let last = format!("LAST {}", length(page.period));
    let before = format!("PRIOR {}", length(page.period));
    // A prior window the catalog does not cover is left out, never zero.
    let mut figures = vec![(last.as_str(), total)];
    if let Some(prior) = prior {
        figures.push((before.as_str(), prior));
    }
    figures.push(("CATALOG TOTAL", catalog));
    super::trends::summary(p, &figures, "LISTINGS");
}

/// The board's label for a held condition (`conditions::current_status`).
fn held_label(t: &ConditionTime) -> &'static str {
    match t.condition {
        None => "Not published",
        Some(c) => super::conditions::current_status(c).0,
    }
}

/// A shorter wording where the board's label leaves no room for the days.
fn held_short(t: &ConditionTime) -> Option<&'static str> {
    (t.condition == Some(CurrentCondition::NoWidespreadHarmEstablished)).then_some("No wide harm")
}

fn station(p: &mut Painter, scope_label: &str, subject: (u32, u32, &str, &[ConditionTime])) {
    let (recorded, window, from, held) = subject;
    let mut lines = vec![row(format!("{scope_label}: station record"), TITLE_YELLOW)];
    if recorded == 0 {
        let start = time::iso_day(from).map_or(0, |d| d * 86_400);
        lines.push(row("Station records begin", CREAM));
        lines.push(row(time::day_month_year(start), WHITE));
    } else {
        lines.push(row(format!("Recorded {recorded} of {window} days"), CREAM));
        for t in held {
            lines.push(Row {
                label: upper(held_label(t)),
                current: Some(format!("{}.{} DAYS", t.tenths / 10, t.tenths % 10)),
                prior: None,
                color: WHITE,
                optional: false,
                indent: false,
                short: held_short(t).map(upper).into_iter().collect(),
            });
        }
    }
    table(p, lines);
}

/// Draw a history page; returns its footer note (at most 43 characters).
pub(super) fn history(p: &mut Painter, page: &HistoryPage, credit: Option<&String>) -> String {
    match &page.subject {
        HistorySubject::Vendors {
            total,
            prior_total,
            rows,
            ransomware,
        } => {
            vendors(p, page, (*total, *prior_total, rows, *ransomware));
            "Catalog listings are not attacks.".into()
        }
        HistorySubject::Deadlines {
            total,
            prior_total,
            rows,
        } => {
            deadlines(p, page, (*total, *prior_total, rows));
            "A deadline is not proof of patching.".into()
        }
        HistorySubject::Records {
            records: list,
            total,
            leader,
        } => records(p, page, (list, *total, leader.as_ref()))
            .unwrap_or_else(|| "Catalog listings are not attacks.".into()),
        HistorySubject::Chart {
            points,
            total,
            prior_total,
            catalog_total,
        } => {
            chart(p, page, points, (*total, *prior_total, *catalog_total));
            "Catalog listings are not attacks.".into()
        }
        HistorySubject::Station {
            scope,
            recorded_days,
            window_days,
            from,
            held,
        } => {
            station(p, scope.label(), (*recorded_days, *window_days, from, held));
            // The footer's capitals keep a mixed-case token as it is, so
            // the possessive is capitalised here ("PACKETWEATHER's" aired
            // on 11 December 2026).
            let station = credit.map_or_else(|| "The station".to_string(), |c| c.to_uppercase());
            format!("{station}'S OWN ASSESSMENTS.")
        }
    }
}
