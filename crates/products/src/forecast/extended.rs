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

/// Characters on one foot row of an R03 panel at the 52 px role: 16, as
/// the renderer measured a 17-character row ("TEAMCITY AND MORE") wider
/// than the panel.
const PANEL_CHARS: usize = 16;
/// Foot rows a panel holds under its condition word, its sky stepped down.
const FOOT_ROWS: usize = 5;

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

/// Whom a sky is over, every audience by name (user review of the
/// Extended Forecast: a count of audiences, or "and more", does not say
/// who).
fn over(scopes: &[Scope]) -> Option<String> {
    match scopes {
        [] => None,
        [one] => Some(format!("over {}", one.label())),
        _ if scopes.len() == Scope::ALL.len() => Some("over all audiences".into()),
        _ => Some(
            scopes
                .iter()
                .map(|s| short(*s))
                .collect::<Vec<_>>()
                .join(", "),
        ),
    }
}

/// The figure of a day with US federal deadlines: no names and no count,
/// since the patch outlook that follows opens on the nearest deadline and
/// names every product and its date within the hour (docs/08 "Names, not
/// counts", "Pages per slot").
const DEADLINES_FIGURE: &str = "US deadlines";

/// Foot rows `text` takes on a panel.
fn foot_rows(text: &str) -> usize {
    crate::display::lines_within(&[text], PANEL_CHARS, FOOT_ROWS)
        .map_or(FOOT_ROWS + 1, |l| l.lines().count())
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
                figures.push(DEADLINES_FIGURE.into());
            } else if offset > 0 {
                figures.push("No deadlines set".into());
            }
            if patch_tuesday(day) {
                figures.push("Patch Tuesday".into());
            }
            figures.truncate(2);
            // Every audience airs; a figure gives way to them, the last
            // first, as each figure's matter has its own page.
            let audience = (class != SkyClass::Unknown)
                .then(|| over(&scopes))
                .flatten();
            let audience_rows = audience.as_deref().map_or(0, foot_rows);
            while audience_rows + figures.iter().map(|f| foot_rows(f)).sum::<usize>() > FOOT_ROWS {
                if figures.pop().is_none() {
                    break;
                }
            }
            let style = lexicon.style(class);
            ForecastPanel {
                day_label: WEEKDAYS[weekday(day)][..3].to_uppercase(),
                date,
                sky_icon: style.sky.clone(),
                fallback_icon: style.fallback_icon.clone(),
                condition: style.label.clone(),
                audience,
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
    fn a_panel_names_every_audience_never_a_count_or_and_more() {
        let text = over(&[
            Scope::Enterprise,
            Scope::Developer,
            Scope::InternetInfrastructure,
            Scope::CriticalInfrastructure,
            Scope::EmergingTechnology,
        ])
        .unwrap();
        assert_eq!(
            text,
            "enterprise, developers, internet infra, critical infra, emerging tech"
        );
        assert!(foot_rows(&text) <= FOOT_ROWS, "{text}");
        assert_eq!(over(&Scope::ALL).as_deref(), Some("over all audiences"));
    }
}
