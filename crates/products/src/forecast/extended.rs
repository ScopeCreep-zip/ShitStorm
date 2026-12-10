//! The Extended Forecast (05 R03): today's sky from the stated levels, and
//! each of the next two days from the outlooks whose evidence still holds
//! that day. Published deadlines and the vendor patch calendar are figures
//! only: a deadline binds U.S. federal agencies and sets no sky (docs/08
//! "Extended Forecast").

use station_contracts::publication::{Publication, Scope, ScopeAssessment, ThreatOutlook};
use station_contracts::scene::{ExtendedForecast, ForecastPanel};
use station_narration::forecast::UNKNOWN_ORDER;
use station_narration::{ForecastLexicon, SkyClass};

use super::{WEEKDAYS, day_of, deadlines_on, patch_tuesday, plural, rows, weekday};
use crate::sourced::{Credits, has_credit};
use crate::time::{self, Zone};

/// The classes of an audience's observed condition and outlook.
fn row_classes(r: &ScopeAssessment, lexicon: &ForecastLexicon) -> [SkyClass; 2] {
    let single = r.current_event_count <= 1;
    [
        lexicon.current(r.current, single).class,
        lexicon.outlook(r.outlook).class,
    ]
}

/// The strongest of `classes`, unknown when there is none.
fn strongest(classes: impl Iterator<Item = SkyClass>) -> SkyClass {
    classes
        .max_by_key(|c| (c.rank(), *c))
        .unwrap_or(SkyClass::Unknown)
}

/// Why today is unknown, most specific reason first, as a panel figure.
fn today_reason(rows: &[ScopeAssessment], lexicon: &ForecastLexicon) -> Option<String> {
    let stated = |reason: &_| rows.iter().any(|r| r.unknown_reason == Some(*reason));
    let reason = UNKNOWN_ORDER.into_iter().find(stated);
    lexicon
        .unknown_reason(reason)
        .map(|said| said.figure.clone())
}

/// Characters on one foot row of an R03 panel at the 52 px role.
const PANEL_CHARS: usize = 17;
/// Foot rows a panel holds under its condition word, its sky stepped down.
const FOOT_ROWS: usize = 5;
/// Rows one foot item may take.
const ITEM_ROWS: usize = 3;

/// An audience's short form on a narrow panel: whole words, never
/// initials.
fn short(scope: Scope) -> &'static str {
    match scope {
        Scope::Consumer => "consumers",
        Scope::Enterprise => "enterprise",
        Scope::Developer => "developers",
        Scope::CriticalInfrastructure => "critical infra",
        Scope::InternetInfrastructure => "internet infra",
        Scope::EmergingTechnology => "emerging tech",
    }
}

/// `names` on at most `rows` panel rows: every name, else as many as fit
/// and how many more beside them ("A, B +2"); a count never stands alone.
fn named(lead: &str, names: &[String], rows: usize) -> Option<String> {
    (1..=names.len()).rev().find_map(|shown| {
        let rest = names.len() - shown;
        let more = if rest > 0 {
            format!(" +{rest}")
        } else {
            String::new()
        };
        let text = format!("{lead}{}{more}", names[..shown].join(", "));
        crate::display::lines_within(&[&text], PANEL_CHARS, rows).map(|_| text)
    })
}

/// Whom a sky is over, by name (user review of the Extended Forecast:
/// a count of audiences does not say who).
fn over(scopes: &[Scope], rows: usize) -> Option<String> {
    match scopes {
        [] => None,
        [one] => Some(format!("over {}", one.label())),
        _ if scopes.len() == Scope::ALL.len() => Some("over all audiences".into()),
        _ => {
            let names: Vec<String> = scopes.iter().map(|s| short(*s).to_string()).collect();
            named("", &names, rows)
        }
    }
}

/// The day's US federal deadlines by product ("US DUE: EXCHANGE SERVER").
fn deadline_figure(deadlines: &[station_contracts::publication::PatchItem]) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    for item in deadlines {
        if !names.contains(&item.product) {
            names.push(item.product.clone());
        }
    }
    named("US due: ", &names, 2)
}

/// Today's sky: the strongest stated level, credited to the outputs that
/// set it.
fn today(
    publication: &Publication,
    rows: &[ScopeAssessment],
    lexicon: &ForecastLexicon,
    credits: &mut Credits,
) -> (SkyClass, Vec<Scope>) {
    let class = strongest(rows.iter().flat_map(|r| row_classes(r, lexicon)));
    let mut scopes = Vec::new();
    for row in rows {
        let [current, outlook] = row_classes(row, lexicon);
        let mut setting = Vec::new();
        if current == class {
            setting.extend(row.current_credit_ids.iter().cloned());
        }
        if outlook == class {
            setting.extend(row.outlook_credit_ids.iter().cloned());
        }
        if current == class || outlook == class {
            scopes.push(row.scope);
            credits.add_ids(publication, &setting, &[]);
        }
    }
    (class, scopes)
}

/// A later day's sky: the strongest outlook whose evidence is still valid
/// at the day's start, credited to its sources; unknown when none is.
fn ahead(
    publication: &Publication,
    rows: &[ScopeAssessment],
    lexicon: &ForecastLexicon,
    day_start_unix: i64,
    credits: &mut Credits,
) -> (SkyClass, Vec<Scope>) {
    let valid: Vec<&ScopeAssessment> = rows
        .iter()
        .filter(|r| {
            r.outlook != ThreatOutlook::Unknown
                && r.outlook_valid_until_unix
                    .is_some_and(|t| t > day_start_unix)
        })
        .collect();
    let class = strongest(valid.iter().map(|r| lexicon.outlook(r.outlook).class));
    let setting: Vec<&&ScopeAssessment> = valid
        .iter()
        .filter(|r| lexicon.outlook(r.outlook).class == class)
        .collect();
    for row in &setting {
        credits.add_ids(publication, &row.outlook_credit_ids, &[]);
    }
    (class, setting.iter().map(|r| r.scope).collect())
}

#[must_use]
pub fn extended_forecast(
    publication: &Publication,
    now_unix: i64,
    zone: &Zone,
) -> ExtendedForecast {
    let lexicon = ForecastLexicon::builtin();
    let (local, _) = zone.local(now_unix);
    let today_day = day_of(local);
    let rows = rows(publication);
    let panels = (0..3)
        .map(|offset| {
            let day = today_day + offset;
            let date = time::iso_date(day * 86_400);
            let deadlines = deadlines_on(publication, &date);
            let mut credits = Credits::of(publication, &deadlines);
            let mut figures = Vec::new();
            let (class, scopes) = if offset == 0 {
                let listed = publication
                    .views
                    .kev_trend
                    .as_ref()
                    .filter(|t| has_credit(publication, *t))
                    .and_then(|t| {
                        t.days
                            .iter()
                            .find(|d| d.date == date && d.complete)
                            .map(|d| (t, d))
                    });
                if let Some((trend, d)) = listed {
                    figures.push(plural(d.additions as usize, "KEV listing", "KEV listings"));
                    credits.add(publication, trend);
                }
                today(publication, &rows, lexicon, &mut credits)
            } else {
                let day_start_unix = now_unix - (local - day * 86_400);
                ahead(publication, &rows, lexicon, day_start_unix, &mut credits)
            };
            if class == SkyClass::Unknown && offset == 0 {
                // The reason leads: it is what the sky stands for.
                figures.splice(0..0, today_reason(&rows, lexicon));
            }
            if !deadlines.is_empty() {
                figures.extend(deadline_figure(&deadlines));
            } else if offset > 0 {
                figures.push("No deadlines set".into());
            }
            if patch_tuesday(day) {
                figures.push("Patch Tuesday".into());
            }
            figures.truncate(2);
            let used: usize = figures
                .iter()
                .map(|f| {
                    crate::display::lines_within(&[f], PANEL_CHARS, ITEM_ROWS)
                        .map_or(ITEM_ROWS, |l| l.lines().count())
                })
                .sum();
            let room = FOOT_ROWS.saturating_sub(used).clamp(1, ITEM_ROWS);
            let style = lexicon.style(class);
            ForecastPanel {
                day_label: WEEKDAYS[weekday(day)][..3].to_uppercase(),
                date,
                sky_icon: style.sky.clone(),
                fallback_icon: style.fallback_icon.clone(),
                condition: style.label.clone(),
                audience: (class != SkyClass::Unknown)
                    .then(|| over(&scopes, room))
                    .flatten(),
                figures,
                credit_ids: credits.ids,
            }
        })
        .collect();
    ExtendedForecast { panels }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_names_fit_or_count_only_beside_names() {
        let names = |n: &[&str]| n.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            named("US due: ", &names(&["Exchange Server"]), 2).as_deref(),
            Some("US due: Exchange Server")
        );
        assert_eq!(
            named(
                "US due: ",
                &names(&[
                    "Secure Email Gateway",
                    "BIG-IP APM",
                    "Linux Kernel",
                    ".NET Framework"
                ]),
                2
            )
            .as_deref(),
            Some("US due: Secure Email Gateway +3")
        );
        assert_eq!(
            over(
                &[
                    Scope::Enterprise,
                    Scope::Developer,
                    Scope::InternetInfrastructure
                ],
                3
            )
            .as_deref(),
            Some("enterprise, developers, internet infra")
        );
    }
}
