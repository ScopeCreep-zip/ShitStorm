//! The history pages of the trends product (docs/08 "History pages"): the
//! period introduced once ("a look back at the past week", the spoken
//! retrospective label), each page's figures said in the order shown,
//! and the source named in each sentence.

use station_contracts::publication::{ConditionTime, KevRecord, Named, Period, RecordUnit};
use station_contracts::scene::{HistoryPage, HistorySubject, Page, PageBody, Scene};

use super::{Class, Ctx, NAME_CHARS};
use crate::format::{self, Slot};

fn is_history(page: &Page) -> bool {
    matches!(page.body, PageBody::History { .. })
}

fn slot(text: &str) -> Slot {
    Slot {
        display: text.to_string(),
        spoken: text.to_string(),
    }
}

/// A period as a listener says it: "past week", "past year", not "last
/// 364 days".
pub(super) fn span(period: Period) -> Slot {
    slot(&format!("past {}", period.noun()))
}

/// Tenths of a day as shown ("2.1") and said ("two point one").
fn days(tenths: u32) -> Slot {
    let display = format!("{}.{}", tenths / 10, tenths % 10);
    Slot {
        spoken: format!(
            "{} point {}",
            format::number_words(u64::from(tenths / 10)),
            format::number_words(u64::from(tenths % 10))
        ),
        display,
    }
}

/// Recorded days with their noun: "1 day", "3 days".
fn recorded(n: u32) -> Slot {
    let count = format::count(u64::from(n));
    let noun = if n == 1 { "day" } else { "days" };
    Slot {
        display: format!("{} {noun}", count.display),
        spoken: format!("{} {noun}", count.spoken),
    }
}

/// The condition as the board labels it, lower case for a sentence;
/// "not published" for time no publication held.
fn held_label(t: &ConditionTime) -> &'static str {
    use station_contracts::publication::CurrentCondition as C;
    match t.condition {
        None => "not published",
        Some(C::NoNewReports) => "no new reports",
        Some(C::NoWidespreadHarmEstablished) => "no widespread harm established",
        Some(C::LocalizedIncident) => "localized incident",
        Some(C::SevereObserved) => "severe observed",
        Some(C::Recovering) => "verified recovery",
        Some(C::Unknown) => "unknown",
    }
}

/// When a record was set, as the page names it.
fn record_when(r: &KevRecord) -> Option<Slot> {
    match r.unit {
        RecordUnit::Week => {
            let date = format::date(&r.start, 0)?;
            Some(Slot {
                display: format!("the week of {}", date.display),
                spoken: format!("the week of {}", date.spoken),
            })
        }
        RecordUnit::Month => format::month_year(&r.start),
        RecordUnit::Year => {
            let (y, _, _) = format::parse_date(&r.start)?;
            Some(Slot {
                display: y.to_string(),
                spoken: format::year_words(y),
            })
        }
    }
}

/// "Mitel led with 5, then Microsoft with 4."
fn leaders(ctx: &mut Ctx<'_>, class: Class, rows: &[Named]) {
    let Some((lead, rest)) = rows.split_first() else {
        return;
    };
    let Some(vendor) = ctx.text(&lead.name, NAME_CHARS) else {
        return;
    };
    let then = rest
        .first()
        .and_then(|n| {
            Some((
                ctx.text(&n.name, NAME_CHARS)?,
                format::count(u64::from(n.current)),
            ))
        })
        .map_or_else(
            || slot(""),
            |(name, n)| Slot {
                display: format!(", then {} with {}", name.display, n.display),
                spoken: format!(", then {} with {}", name.spoken, n.spoken),
            },
        );
    ctx.say_one(
        class,
        "trends.history.vendor",
        vec![
            ("vendor", vendor),
            ("count", format::count(u64::from(lead.current))),
            ("rest", then),
        ],
    );
}

pub(super) fn history_units(ctx: &mut Ctx<'_>, scene: &Scene, index: usize, h: &HistoryPage) {
    let page = &scene.pages[index];
    if !scene.pages[..index].iter().any(is_history) {
        ctx.say_one(
            Class::Intro,
            "trends.history.intro",
            vec![("period", slot(h.period.noun()))],
        );
    }
    let window = span(h.period);
    let source = ctx.item_sources(page, &page.credit_ids);
    match (&h.subject, source) {
        (HistorySubject::Vendors { total, rows, .. }, Some(src)) => {
            // The week's total is the chart's own, just said there.
            let chart_said = h.period == Period::Week
                && scene.pages.iter().any(
                    |p| matches!(&p.body, PageBody::Trend { trend } if trend.last_7_days == *total),
                );
            let said = chart_said
                || ctx.say_one(
                    Class::Lead,
                    "trends.kev",
                    vec![
                        ("source", src.slot()),
                        ("count", format::count(u64::from(*total))),
                        ("span", window),
                    ],
                );
            // The prior total is not on the page, so it is not said. The
            // ransomware share stays on screen only: said, it left the
            // period no time for a second subject (docs/08 "History pages").
            if said {
                let class = if chart_said {
                    Class::Lead
                } else {
                    Class::Supporting
                };
                leaders(ctx, class, rows);
            }
        }
        (HistorySubject::Deadlines { total, rows, .. }, Some(src)) => {
            if let Some(lead) = rows.first()
                && let Some(vendor) = ctx.text(&lead.name, NAME_CHARS)
            {
                ctx.say_one(
                    Class::Lead,
                    "trends.history.due",
                    vec![
                        ("count", format::count(u64::from(*total))),
                        ("span", window),
                        ("vendor", vendor),
                        ("n", format::count(u64::from(lead.current))),
                        ("source", src.slot()),
                    ],
                );
            }
        }
        // The period's own unit, listed last ("most in a year"), is said;
        // the week record above it stays on screen in a 60 s slot.
        (HistorySubject::Records { records, .. }, Some(src)) => {
            if let Some(r) = records.last()
                && let Some(when) = record_when(r)
            {
                ctx.say_one(
                    Class::Lead,
                    "trends.history.record",
                    vec![
                        ("source", src.slot()),
                        ("unit", slot(r.unit.noun())),
                        ("count", format::count(u64::from(r.count))),
                        ("when", when),
                    ],
                );
            }
        }
        (HistorySubject::Chart { total, .. }, Some(src)) => {
            ctx.say_one(
                Class::Lead,
                "trends.kev",
                vec![
                    ("source", src.slot()),
                    ("count", format::count(u64::from(*total))),
                    ("span", window),
                ],
            );
        }
        (
            HistorySubject::Station {
                scope,
                recorded_days,
                from,
                held,
                ..
            },
            _,
        ) => match held.first() {
            Some(top) if *recorded_days > 0 => {
                ctx.say_one(
                    Class::Lead,
                    "trends.history.conditions",
                    vec![
                        ("days", recorded(*recorded_days)),
                        ("audience", slot(&scope.label().to_lowercase())),
                        ("held", days(top.tenths)),
                        ("condition", slot(held_label(top))),
                    ],
                );
            }
            _ => {
                if let Some(date) = format::date(from, 0) {
                    ctx.say_one(
                        Class::Lead,
                        "trends.history.records_begin",
                        vec![("date", date)],
                    );
                }
            }
        },
        // A catalog page whose credit does not resolve says nothing.
        (_, None) => {}
    }
}
