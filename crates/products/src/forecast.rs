//! The forecast pages (05 R08 Local Forecast and R03 Extended Forecast)
//! and the forecast-voice statements the ticker shares with them.
//!
//! Every weather word comes from the reviewed forecast lexicon
//! (`station_narration::forecast`), chosen by a typed level or evidence
//! kind; the frame added here ("not enough current observations") carries
//! no weather word. Only these futures are stated:
//! published deadlines on their date, the vendor patch calendar (second
//! Tuesday), the EPSS 30-day probability as FIRST publishes it, the
//! week-over-week KEV count, and provider incidents in their stated phase.
//! A day with nothing scheduled shows the unknown sky, never calm.

use station_contracts::publication::{
    CurrentCondition, IncidentItem, IncidentPhase, PatchItem, Publication, Scope, ScopeAssessment,
    ThreatOutlook, UnknownReason, VulnerabilityCard,
};
use station_contracts::scene::{
    ExtendedForecast, ForecastLine, ForecastPanel, ForecastPeriod, LocalForecast,
};
use station_narration::forecast::{Phrase, UNKNOWN_ORDER, audience};
use station_narration::{Evidence, ForecastLexicon, SkyClass};

use crate::sourced::{Credits, eligible, has_credit};
use crate::time::{self, Zone};

/// Names read in one list before the rest are counted.
const MAX_NAMED: usize = 3;
/// Registry ids of the sources that alone back a probability and a
/// catalog listing.
const EPSS_SOURCE: &str = "epss";
const KEV_SOURCE: &str = "kev";

/// The card credited to `source_id` alone, for a line stating only that
/// source's claim (its other claims, the action among them, are not said).
fn card_from(
    publication: &Publication,
    card: &VulnerabilityCard,
    source_id: &str,
) -> VulnerabilityCard {
    let from = |id: &&String| {
        publication
            .credit(id)
            .is_some_and(|c| c.source_id == source_id)
    };
    VulnerabilityCard {
        credit_ids: card.credit_ids.iter().filter(from).cloned().collect(),
        action_claim_id: None,
        ..card.clone()
    }
}

/// One forecast sentence before attribution: the lexicon phrase with its
/// frame, and the credits behind it.
pub(crate) struct Statement {
    pub text: String,
    pub credits: Credits,
    /// Whether the sentence rests on its sources; the ticker carries only
    /// these, each with its sources.
    attributed: bool,
}

impl Statement {
    /// The sentence on a forecast page, its sources left to the page.
    fn line(self) -> ForecastLine {
        ForecastLine {
            text: format!("{}.", self.text),
            credit_ids: self.credits.ids,
            evidence_ids: self.credits.evidence,
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// "a", "a and b", "a, b and c"; past `cap` names, "a, b, c and 2 other
/// <kind>s".
fn list(names: &[String], cap: usize, kind: (&str, &str)) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        _ if names.len() > cap => {
            let rest = names.len() - cap;
            let kind = if rest == 1 { kind.0 } else { kind.1 };
            format!("{} and {rest} other {kind}", names[..cap].join(", "))
        }
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// Time cues opening a line about what is observed now and the outlook.
const NOW: &str = "Right now, ";
const AHEAD: &str = "Looking ahead, ";
const QUIET: &str = ", with no new reports in monitored sources";

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// "Vendor Product", without doubling a vendor the product already names.
fn product_name(vendor: Option<&str>, product: Option<&str>) -> Option<String> {
    match (vendor.map(str::trim), product.map(str::trim)) {
        (Some(v), Some(p)) if p.to_lowercase().starts_with(&v.to_lowercase()) => Some(p.into()),
        (Some(v), Some(p)) => Some(format!("{v} {p}")),
        (None, Some(p)) => Some(p.into()),
        _ => None,
    }
}

/// Every audience, credited rows as published and the rest unknown. An
/// uncredited row is kept only when it states nothing (unknown, with the
/// publication's reason).
pub(crate) fn rows(publication: &Publication) -> Vec<ScopeAssessment> {
    Scope::ALL
        .iter()
        .map(|scope| {
            publication
                .views
                .conditions
                .iter()
                .find(|r| r.scope == *scope && (has_credit(publication, *r) || unassessed(r)))
                .cloned()
                .unwrap_or_else(|| ScopeAssessment::unknown(*scope))
        })
        .collect()
}

/// One sentence naming every audience in `group` (all six fit), opened by
/// `lead` and credited to their rows; `None` for an empty group.
fn group_statement(
    publication: &Publication,
    group: &[&ScopeAssessment],
    (lead, phrase, frame): (&str, &Phrase, &str),
    attributed: bool,
) -> Option<Statement> {
    let names: Vec<String> = group.iter().map(|r| audience(r.scope).into()).collect();
    let scope = list(&names, Scope::ALL.len(), ("audience", "audiences"));
    let owned: Vec<ScopeAssessment> = group.iter().map(|r| (*r).clone()).collect();
    (!group.is_empty()).then(|| Statement {
        text: capitalized(&format!(
            "{lead}{}{frame}",
            phrase.fill(&[("scope", &scope)])
        )),
        credits: Credits::of(publication, &owned),
        attributed,
    })
}

/// The conditions as a forecaster gives them: what is observed now
/// (strongest first, the quiet audiences last), then the outlook (strongest
/// first), each line opened by its time cue so an audience that is calm now
/// and under a watch ahead never reads as both at once; then the audiences
/// with neither, whose line holds for both. No audience is left out.
fn condition_statements(publication: &Publication, lexicon: &ForecastLexicon) -> Vec<Statement> {
    let rows = rows(publication);
    let mut out = Vec::new();
    for state in [
        CurrentCondition::SevereObserved,
        CurrentCondition::LocalizedIncident,
        CurrentCondition::Recovering,
        CurrentCondition::NoWidespreadHarmEstablished,
        CurrentCondition::NoNewReports,
    ] {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.current == state).collect();
        // "Calm" is said only with "no new reports" and stays off the ticker.
        let quiet = state == CurrentCondition::NoNewReports;
        let single = !quiet && group.len() == 1 && group[0].current_event_count <= 1;
        let frame = if quiet { QUIET } else { "" };
        let phrase = (NOW, lexicon.current(state, single), frame);
        out.extend(group_statement(publication, &group, phrase, !quiet));
    }
    for state in [
        ThreatOutlook::SevereThreatWarning,
        ThreatOutlook::ScopedWarning,
        ThreatOutlook::Watch,
        ThreatOutlook::ResearchAdvisory,
    ] {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.outlook == state).collect();
        let phrase = (AHEAD, lexicon.outlook(state), "");
        out.extend(group_statement(publication, &group, phrase, true));
    }
    let reasons = UNKNOWN_ORDER.map(Some).into_iter().chain([None]);
    out.extend(reasons.filter_map(|reason| unknown_statement(publication, &rows, reason, lexicon)));
    out
}

/// An audience with neither a condition nor an outlook.
fn unassessed(row: &ScopeAssessment) -> bool {
    row.current == CurrentCondition::Unknown && row.outlook == ThreatOutlook::Unknown
}

/// The audiences with neither a condition nor an outlook for `reason`,
/// said with that reason, or generically when the publication gives none.
fn unknown_statement(
    publication: &Publication,
    rows: &[ScopeAssessment],
    reason: Option<UnknownReason>,
    lexicon: &ForecastLexicon,
) -> Option<Statement> {
    let group: Vec<&ScopeAssessment> = rows
        .iter()
        .filter(|r| unassessed(r) && r.unknown_reason == reason)
        .collect();
    let phrase = match lexicon.unknown_reason(reason) {
        Some(said) => ("", &said.phrase, ""),
        None => (
            "",
            lexicon.current(CurrentCondition::Unknown, false),
            ": not enough current observations",
        ),
    };
    group_statement(publication, &group, phrase, false)
}

fn incident_statements(publication: &Publication, lexicon: &ForecastLexicon) -> Vec<Statement> {
    eligible(publication, &publication.views.incidents)
        .into_iter()
        .map(|item: IncidentItem| {
            let kind = match item.phase {
                IncidentPhase::Disruption => Evidence::ProviderDisruption,
                IncidentPhase::Recovering => Evidence::ProviderRecovering,
                IncidentPhase::Resolved => Evidence::ProviderResolved,
            };
            let text = lexicon
                .evidence(kind)
                .fill(&[("subject", item.provider.trim())]);
            Statement {
                text: capitalized(&text),
                credits: Credits::of(publication, std::slice::from_ref(&item)),
                attributed: true,
            }
        })
        .collect()
}

/// The highest EPSS probability among cards scored by the most common EPSS
/// model version: probabilities are compared only within one model (03
/// "Climatology"). Credited to the EPSS source alone.
fn chance_statement(publication: &Publication, lexicon: &ForecastLexicon) -> Option<Statement> {
    let cards: Vec<VulnerabilityCard> = eligible(publication, &publication.views.vulnerabilities)
        .into_iter()
        .filter(|c| c.epss_probability.is_some() && c.epss_model_version.is_some())
        .collect();
    let mut versions: Vec<&str> = cards
        .iter()
        .filter_map(|c| c.epss_model_version.as_deref())
        .collect();
    versions.sort_unstable();
    let model = versions
        .iter()
        .max_by_key(|v| (versions.iter().filter(|w| w == v).count(), **v))?;
    let card = cards
        .iter()
        .filter(|c| c.epss_model_version.as_deref() == Some(model))
        .max_by(|a, b| {
            a.epss_probability
                .unwrap_or(0.0)
                .total_cmp(&b.epss_probability.unwrap_or(0.0))
                .then(b.cve_id.cmp(&a.cve_id))
        })?;
    let probability = card.epss_probability?;
    if !(0.0..=1.0).contains(&probability) {
        return None;
    }
    let percent = probability * 100.0;
    let percent = if percent >= 10.0 {
        format!("{percent:.0}")
    } else {
        format!("{percent:.1}")
    };
    let subject = product_name(card.vendor.as_deref(), card.product.as_deref())
        .unwrap_or_else(|| card.cve_id.clone());
    let epss_only = card_from(publication, card, EPSS_SOURCE);
    if epss_only.credit_ids.is_empty() {
        return None;
    }
    let text = lexicon
        .evidence(Evidence::Epss)
        .fill(&[("percent", &percent), ("subject", &subject)]);
    Some(Statement {
        text: capitalized(&text),
        credits: Credits::of(publication, std::slice::from_ref(&epss_only)),
        attributed: true,
    })
}

fn trend_statement(publication: &Publication, lexicon: &ForecastLexicon) -> Option<Statement> {
    let trend = publication
        .views
        .kev_trend
        .as_ref()
        .filter(|t| has_credit(publication, *t))?;
    let kind = match trend.last_7_days.cmp(&trend.previous_7_days) {
        std::cmp::Ordering::Greater => Evidence::TrendRising,
        std::cmp::Ordering::Less => Evidence::TrendEasing,
        std::cmp::Ordering::Equal => Evidence::TrendSteady,
    };
    let text = lexicon
        .evidence(kind)
        .fill(&[("count", &trend.last_7_days.to_string())]);
    Some(Statement {
        text: capitalized(&text),
        credits: Credits::of(publication, std::slice::from_ref(trend)),
        attributed: true,
    })
}

/// Published remediation deadlines falling on `date`, one per advisory.
fn deadlines_on(publication: &Publication, date: &str) -> Vec<PatchItem> {
    let mut items: Vec<PatchItem> = eligible(publication, &publication.views.patches)
        .into_iter()
        .filter(|i| i.deadline.as_deref() == Some(date))
        .collect();
    items.sort_by(|a, b| a.advisory_id.cmp(&b.advisory_id));
    items.dedup_by(|a, b| a.advisory_id == b.advisory_id);
    items
}

fn deadline_statement(
    publication: &Publication,
    lexicon: &ForecastLexicon,
    date: &str,
) -> Option<Statement> {
    let items = deadlines_on(publication, date);
    if items.is_empty() {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    for item in &items {
        if let Some(name) = product_name(Some(&item.vendor), Some(&item.product))
            && !names.contains(&name)
        {
            names.push(name);
        }
    }
    let text = lexicon
        .evidence(Evidence::DeadlineDue)
        .fill(&[("subject", &list(&names, MAX_NAMED, ("product", "products")))]);
    Some(Statement {
        text: capitalized(&text),
        credits: Credits::of(publication, &items),
        attributed: true,
    })
}

/// Days since the epoch of local midnight on the day of `local_unix`.
fn day_of(local_unix: i64) -> i64 {
    local_unix.div_euclid(86_400)
}

fn weekday(day: i64) -> usize {
    // 1970-01-01 was a Thursday; index 0 is Sunday.
    #[expect(clippy::cast_possible_truncation, reason = "rem_euclid(7) is in 0..7")]
    let index = (day + 4).rem_euclid(7) as usize;
    index
}

const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The vendor patch calendar: the second Tuesday of the month.
fn patch_tuesday(day: i64) -> bool {
    let (_, _, dom) = time::ymd(day * 86_400);
    weekday(day) == 2 && (8..=14).contains(&dom)
}

/// The vendor calendar entry, stated as a scheduled date only.
fn calendar_statement(day: i64) -> Option<Statement> {
    patch_tuesday(day).then(|| Statement {
        text: "Patch Tuesday, the scheduled monthly vendor update day".into(),
        credits: Credits::default(),
        attributed: false,
    })
}

/// The Local Forecast: the current period's conditions, incidents, the
/// EPSS chance and the weekly trend; then the deadlines and calendar for
/// tonight and tomorrow. Periods with nothing to say are left out.
#[must_use]
pub fn local_forecast(publication: &Publication, now_unix: i64, zone: &Zone) -> LocalForecast {
    let lexicon = ForecastLexicon::builtin();
    let (local, _) = zone.local(now_unix);
    let (hour, _, _) = time::hms(local);
    let today = day_of(local);
    let first = match hour {
        5..=11 => "This morning",
        12..=16 => "This afternoon",
        17..=20 => "This evening",
        _ => "Tonight",
    };
    let date = |day: i64| time::iso_date(day * 86_400);
    let mut now = condition_statements(publication, lexicon);
    now.extend(incident_statements(publication, lexicon));
    now.extend(chance_statement(publication, lexicon));
    now.extend(trend_statement(publication, lexicon));
    let mut periods = vec![(first.to_string(), now)];
    let tomorrow = |day: i64| -> Vec<Statement> {
        deadline_statement(publication, lexicon, &date(day))
            .into_iter()
            .chain(calendar_statement(day))
            .collect()
    };
    if first == "Tonight" {
        periods[0]
            .1
            .extend(deadline_statement(publication, lexicon, &date(today)));
        periods.push(("Tomorrow".into(), tomorrow(today + 1)));
        periods.push((WEEKDAYS[weekday(today + 2)].into(), tomorrow(today + 2)));
    } else {
        let tonight = deadline_statement(publication, lexicon, &date(today))
            .into_iter()
            .collect();
        periods.push(("Tonight".into(), tonight));
        periods.push(("Tomorrow".into(), tomorrow(today + 1)));
    }
    LocalForecast {
        periods: periods
            .into_iter()
            .filter(|(_, lines)| !lines.is_empty())
            .map(|(label, lines)| ForecastPeriod {
                label,
                lines: lines.into_iter().map(Statement::line).collect(),
            })
            .collect(),
    }
}

/// The classes of an audience's observed condition and outlook.
fn row_classes(r: &ScopeAssessment, lexicon: &ForecastLexicon) -> [SkyClass; 2] {
    let single = r.current_event_count <= 1;
    [
        lexicon.current(r.current, single).class,
        lexicon.outlook(r.outlook).class,
    ]
}

/// The strongest class among the audiences' stated levels.
fn today_class(publication: &Publication, lexicon: &ForecastLexicon) -> SkyClass {
    rows(publication)
        .iter()
        .flat_map(|r| row_classes(r, lexicon))
        .max_by_key(|c| (c.rank(), *c))
        .unwrap_or(SkyClass::Unknown)
}

/// Why today is unknown, most specific reason first, as a panel figure.
fn today_reason(publication: &Publication, lexicon: &ForecastLexicon) -> Option<String> {
    let rows = rows(publication);
    let stated = |reason: &_| rows.iter().any(|r| r.unknown_reason == Some(*reason));
    let reason = UNKNOWN_ORDER.into_iter().find(stated);
    lexicon
        .unknown_reason(reason)
        .map(|said| said.figure.clone())
}

/// The Extended Forecast: today's sky from the stated levels, then the next
/// two days from what is scheduled on them.
#[must_use]
pub fn extended_forecast(
    publication: &Publication,
    now_unix: i64,
    zone: &Zone,
) -> ExtendedForecast {
    let lexicon = ForecastLexicon::builtin();
    let (local, _) = zone.local(now_unix);
    let today = day_of(local);
    let panels = (0..3)
        .map(|offset| {
            let day = today + offset;
            let date = time::iso_date(day * 86_400);
            let deadlines = deadlines_on(publication, &date);
            let mut credits = Credits::of(publication, &deadlines);
            let mut figures = Vec::new();
            let class = if offset == 0 {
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
                // Today's sky is credited to the audiences that set it.
                let class = today_class(publication, lexicon);
                for row in rows(publication)
                    .iter()
                    .filter(|r| row_classes(r, lexicon).contains(&class))
                {
                    credits.add(publication, row);
                }
                if class == SkyClass::Unknown {
                    // The reason leads: it is what the sky stands for.
                    figures.splice(0..0, today_reason(publication, lexicon));
                }
                class
            } else if deadlines.is_empty() {
                SkyClass::Unknown
            } else {
                lexicon.evidence(Evidence::DeadlineDue).class
            };
            if !deadlines.is_empty() {
                figures.push(plural(deadlines.len(), "patch deadline", "patch deadlines"));
            } else if offset > 0 {
                figures.push("No deadlines set".into());
            }
            if patch_tuesday(day) {
                figures.push("Patch Tuesday".into());
            }
            figures.truncate(2);
            let style = lexicon.style(class);
            ForecastPanel {
                day_label: WEEKDAYS[weekday(day)][..3].to_uppercase(),
                date,
                sky_icon: style.sky.clone(),
                fallback_icon: style.fallback_icon.clone(),
                condition: style.label.clone(),
                figures,
                credit_ids: credits.ids,
            }
        })
        .collect();
    ExtendedForecast { panels }
}

/// The forecast statements for the lower display line: conditions first,
/// then the unknown audiences with their reasons, the EPSS chance and the
/// trend, each with its credits.
pub(crate) fn ticker_statements(publication: &Publication) -> Vec<(String, Credits)> {
    let lexicon = ForecastLexicon::builtin();
    let mut out: Vec<Statement> = condition_statements(publication, lexicon)
        .into_iter()
        .filter(|s| s.attributed)
        .collect();
    // An audience is unknown on the ticker only with a stated reason.
    let rows = rows(publication);
    let reasons = UNKNOWN_ORDER.map(|r| unknown_statement(publication, &rows, Some(r), lexicon));
    out.extend(reasons.into_iter().flatten());
    out.extend(chance_statement(publication, lexicon));
    out.extend(trend_statement(publication, lexicon));
    out.into_iter()
        .map(|s| (format!("{}.", s.text), s.credits))
        .collect()
}

/// A KEV listing on the lower display line, in the lexicon's words,
/// credited to the catalog alone (the card's other credits back other
/// claims).
pub(crate) fn kev_ticker(publication: &Publication, card: &VulnerabilityCard) -> (String, Credits) {
    let lexicon = ForecastLexicon::builtin();
    let subject = product_name(card.vendor.as_deref(), card.product.as_deref())
        .unwrap_or_else(|| card.cve_id.clone());
    let watch = capitalized(
        &lexicon
            .evidence(Evidence::KevAdded)
            .fill(&[("subject", &subject)]),
    );
    let text = match card.kev_date_added.as_deref() {
        Some(date) => format!("{watch}: {} listed as known exploited {date}.", card.cve_id),
        None => format!("{watch}: {} listed as known exploited.", card.cve_id),
    };
    let catalog_only = card_from(publication, card, KEV_SOURCE);
    (
        text,
        Credits::of(publication, std::slice::from_ref(&catalog_only)),
    )
}

/// A provider incident on the lower display line: the lexicon phrase for
/// its stated phase, then the provider's own title.
pub(crate) fn incident_ticker_text(item: &IncidentItem) -> String {
    let lexicon = ForecastLexicon::builtin();
    let kind = match item.phase {
        IncidentPhase::Disruption => Evidence::ProviderDisruption,
        IncidentPhase::Recovering => Evidence::ProviderRecovering,
        IncidentPhase::Resolved => Evidence::ProviderResolved,
    };
    let phrase = lexicon
        .evidence(kind)
        .fill(&[("subject", item.provider.trim())]);
    format!("{}: {}", capitalized(&phrase), item.title.trim())
}
