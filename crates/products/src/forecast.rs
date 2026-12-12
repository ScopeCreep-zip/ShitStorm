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
//!
//! Each line is credited to the output it states alone: a current
//! condition to its `current_credit_ids`, an outlook to its
//! `outlook_credit_ids` (docs/08 "Credits per output").

use station_contracts::publication::{
    CurrentCondition, IncidentItem, IncidentPhase, PatchItem, Publication, Scope, ScopeAssessment,
    ThreatOutlook, UnknownReason, VulnerabilityCard,
};
use station_contracts::scene::{ForecastLine, ForecastPeriod, LocalForecast};
use station_narration::forecast::{Phrase, UNKNOWN_ORDER, audience};
use station_narration::{Evidence, ForecastLexicon, single_event};

use crate::sourced::{Credits, eligible, has_credit};
use crate::time::{self, Zone};

mod banner;
mod display;
mod extended;
mod ticker;

pub use extended::extended_forecast;
pub(crate) use ticker::{incident_ticker_text, kev_ticker, ticker_statements};

/// Products one deadline sentence names; more go to the next sentence,
/// each whole (docs/08 "Names, not counts").
const MAX_NAMED: usize = 3;
/// Registry ids of the sources that alone back a probability and a
/// catalog listing.
const EPSS_SOURCE: &str = "epss";
const KEV_SOURCE: &str = "kev";
/// Every published deadline is a KEV due date, which binds US federal
/// civilian agencies alone (BOD 26-04), so a panel never shows it bare.
const FEDERAL_DEADLINE: (&str, &str) = ("US federal deadline", "US federal deadlines");

/// Which output of a row a line states.
#[derive(Clone, Copy)]
enum Axis {
    Current,
    Outlook,
    /// An audience with neither: the row's own credits, if any.
    Row,
}

impl Axis {
    fn ids(self, row: &ScopeAssessment) -> &[String] {
        match self {
            Axis::Current => &row.current_credit_ids,
            Axis::Outlook => &row.outlook_credit_ids,
            Axis::Row => &row.credit_ids,
        }
    }
}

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
    /// The R08 screen form (`display` module).
    display: Option<String>,
}

impl Statement {
    /// The sentence on a forecast page, its sources left to the page.
    fn line(self) -> ForecastLine {
        ForecastLine {
            text: format!("{}.", self.text),
            credit_ids: self.credits.ids,
            evidence_ids: self.credits.evidence,
            display: self.display,
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// "a", "a and b", "a, b and c": every name, never a count of the rest
/// (docs/08 "Names, not counts").
fn list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// Time cues opening a line about what is observed now and the outlook.
const NOW: &str = "Right now, ";
const AHEAD: &str = "Looking ahead, ";
const QUIET: &str = ", with no new reports in monitored sources";

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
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
/// `lead` and credited to the rows' `axis` output; `None` for an empty
/// group.
fn group_statement(
    publication: &Publication,
    group: &[&ScopeAssessment],
    (lead, phrase, frame): (&str, &Phrase, &str),
    (axis, attributed): (Axis, bool),
) -> Option<Statement> {
    let names: Vec<String> = group.iter().map(|r| audience(r.scope).into()).collect();
    let scope = list(&names);
    let owned: Vec<ScopeAssessment> = group
        .iter()
        .map(|r| ScopeAssessment {
            credit_ids: axis.ids(r).to_vec(),
            ..(*r).clone()
        })
        .collect();
    let scopes: Vec<Scope> = group.iter().map(|r| r.scope).collect();
    (!group.is_empty()).then(|| Statement {
        text: capitalized(&format!(
            "{lead}{}{frame}",
            phrase.fill(&[("scope", &scope)])
        )),
        credits: Credits::of(publication, &owned),
        attributed,
        display: display::fragment(
            &display::level_words(phrase),
            &display::evidence_words(phrase).map_or_else(
                || display::audiences(&scopes),
                |from| format!("{}...{from}", display::audiences(&scopes)),
            ),
        ),
    })
}

/// What is observed now, as a forecaster gives it: the conditions
/// (strongest first, the quiet audiences last), each line opened by its
/// time cue so an audience that is calm now and under a watch ahead never
/// reads as both at once; then the audiences with neither, whose line
/// holds for both. With `outlook_statements`, no audience is left out.
fn current_statements(publication: &Publication, lexicon: &ForecastLexicon) -> Vec<Statement> {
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
        // "Calm" is said only with "no new reports" and stays off the
        // ticker; "scattered" needs two events, not two audiences.
        let quiet = state == CurrentCondition::NoNewReports;
        let single = !quiet && single_event(&group);
        let frame = if quiet { QUIET } else { "" };
        let phrase = (NOW, lexicon.current(state, single), frame);
        out.extend(group_statement(
            publication,
            &group,
            phrase,
            (Axis::Current, !quiet),
        ));
    }
    let reasons = UNKNOWN_ORDER.map(Some).into_iter().chain([None]);
    out.extend(reasons.filter_map(|reason| unknown_statement(publication, &rows, reason, lexicon)));
    out
}

/// The outlook, strongest first, each line opened by its time cue, with
/// the level it states.
fn outlook_statements(
    publication: &Publication,
    lexicon: &ForecastLexicon,
) -> Vec<(ThreatOutlook, Statement)> {
    let rows = rows(publication);
    let mut out = Vec::new();
    for state in [
        ThreatOutlook::SevereThreatWarning,
        ThreatOutlook::ScopedWarning,
        ThreatOutlook::Watch,
        ThreatOutlook::ResearchAdvisory,
    ] {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.outlook == state).collect();
        let phrase = (AHEAD, lexicon.outlook(state), "");
        out.extend(
            group_statement(publication, &group, phrase, (Axis::Outlook, true)).map(|s| (state, s)),
        );
    }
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
    group_statement(publication, &group, phrase, (Axis::Row, false))
}

fn incident_statements(publication: &Publication, lexicon: &ForecastLexicon) -> Vec<Statement> {
    eligible(publication, &publication.views.incidents)
        .into_iter()
        .map(|item: IncidentItem| {
            let kind = incident_kind(&item);
            let display = (kind != Evidence::ProviderReported)
                .then(|| {
                    let level = display::level_words(lexicon.evidence(kind));
                    display::fragment(&level, &item.provider)
                })
                .flatten();
            Statement {
                text: capitalized(&incident_phrase(&item, lexicon)),
                credits: Credits::of(publication, std::slice::from_ref(&item)),
                attributed: true,
                display,
            }
        })
        .collect()
}

/// An open incident is a disruption only when the provider states a
/// component in partial or major outage; otherwise it is the provider's
/// report, which sets no condition (docs/08 "Provider incidents").
fn incident_kind(item: &IncidentItem) -> Evidence {
    match item.phase {
        IncidentPhase::Disruption if item.component_states.iter().any(|c| c.status.is_outage()) => {
            Evidence::ProviderDisruption
        }
        IncidentPhase::Disruption => Evidence::ProviderReported,
        IncidentPhase::Recovering => Evidence::ProviderRecovering,
        IncidentPhase::Resolved => Evidence::ProviderResolved,
    }
}

/// The lexicon phrase for one provider incident in its stated phase.
fn incident_phrase(item: &IncidentItem, lexicon: &ForecastLexicon) -> String {
    let kind = incident_kind(item);
    let phrase = lexicon.evidence(kind);
    if kind == Evidence::ProviderReported {
        phrase.fill(&[
            ("subject", item.provider.trim()),
            ("statement", item.title.trim()),
        ])
    } else {
        phrase.fill(&[("subject", item.provider.trim())])
    }
}

/// The highest EPSS probability among cards scored by the most common EPSS
/// model version: probabilities are compared only within one model (03
/// "Climatology"). Credited to the EPSS source alone. A catalogued CVE is
/// known exploited, so its probability is not stated (docs/08 "EPSS").
fn chance_statement(publication: &Publication, lexicon: &ForecastLexicon) -> Option<Statement> {
    let cards: Vec<VulnerabilityCard> = eligible(publication, &publication.views.vulnerabilities)
        .into_iter()
        .filter(|c| {
            c.epss_probability.is_some()
                && c.epss_model_version.is_some()
                && c.kev_date_added.is_none()
        })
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
        display: display::fragment(&format!("{percent}% exploit chance"), &subject),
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
    let text = lexicon.evidence(kind).fill(&[
        ("count", &trend.last_7_days.to_string()),
        ("previous", &trend.previous_7_days.to_string()),
    ]);
    // In the sentence's words, not the catalog's abbreviation (docs/08
    // "Broadcast wording").
    let count = format!(
        "{} listed as exploited",
        plural(trend.last_7_days as usize, "flaw", "flaws")
    );
    Some(Statement {
        text: capitalized(&text),
        credits: Credits::of(publication, std::slice::from_ref(trend)),
        attributed: true,
        display: display::fragment(
            &count,
            &format!("this week, {} last week", trend.previous_7_days),
        ),
    })
}

/// Published remediation deadlines falling on `date`, one per advisory.
pub(super) fn deadlines_on(publication: &Publication, date: &str) -> Vec<PatchItem> {
    let mut items: Vec<PatchItem> = eligible(publication, &publication.views.patches)
        .into_iter()
        .filter(|i| i.deadline.as_deref() == Some(date))
        .collect();
    items.sort_by(|a, b| a.advisory_id.cmp(&b.advisory_id));
    items.dedup_by(|a, b| a.advisory_id == b.advisory_id);
    items
}

/// The deadlines falling on `date`, every product named: up to
/// `MAX_NAMED` a sentence, each sentence whole and credited to its own
/// items.
fn deadline_statements(
    publication: &Publication,
    lexicon: &ForecastLexicon,
    date: &str,
) -> Vec<Statement> {
    let mut named: Vec<(String, Vec<PatchItem>)> = Vec::new();
    for item in deadlines_on(publication, date) {
        let Some(name) = product_name(Some(&item.vendor), Some(&item.product)) else {
            continue;
        };
        match named.iter_mut().find(|(n, _)| *n == name) {
            Some((_, items)) => items.push(item),
            None => named.push((name, vec![item])),
        }
    }
    named
        .chunks(MAX_NAMED)
        .map(|chunk| {
            let names: Vec<String> = chunk.iter().map(|(n, _)| n.clone()).collect();
            let items: Vec<PatchItem> = chunk.iter().flat_map(|(_, i)| i.clone()).collect();
            let subject = list(&names);
            let text = lexicon
                .evidence(Evidence::DeadlineDue)
                .fill(&[("subject", &subject)]);
            Statement {
                text: capitalized(&text),
                credits: Credits::of(publication, &items),
                attributed: true,
                display: display::fragment(FEDERAL_DEADLINE.0, &subject),
            }
        })
        .collect()
}

/// Days since the epoch of local midnight on the day of `local_unix`.
pub(super) fn day_of(local_unix: i64) -> i64 {
    local_unix.div_euclid(86_400)
}

pub(super) fn weekday(day: i64) -> usize {
    // 1970-01-01 was a Thursday; index 0 is Sunday.
    #[expect(clippy::cast_possible_truncation, reason = "rem_euclid(7) is in 0..7")]
    let index = (day + 4).rem_euclid(7) as usize;
    index
}

pub(super) const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The vendor patch calendar: the second Tuesday of the month.
pub(super) fn patch_tuesday(day: i64) -> bool {
    let (_, _, dom) = time::ymd(day * 86_400);
    weekday(day) == 2 && (8..=14).contains(&dom)
}

/// The vendor calendar entry, stated as a scheduled date only.
fn calendar_statement(day: i64) -> Option<Statement> {
    patch_tuesday(day).then(|| Statement {
        text: "Patch Tuesday, the scheduled monthly vendor update day".into(),
        credits: Credits::default(),
        attributed: false,
        display: Some("PATCH TUESDAY".into()),
    })
}

/// The Local Forecast: the current period's conditions, incidents, the
/// EPSS chance and the weekly trend; then the deadlines and calendar for
/// tonight and tomorrow. Periods with nothing to say are left out.
#[must_use]
pub fn local_forecast(publication: &Publication, now_unix: i64, zone: &Zone) -> LocalForecast {
    local_forecast_split(publication, now_unix, zone).0
}

/// The Local Forecast and how many of its leading lines say what holds
/// now (conditions, unknown audiences, incidents); the rest look ahead
/// (outlooks, the EPSS chance, the trend, deadlines and the calendar) and
/// air with the Extended Forecast (docs/08 "Local Forecast by axis").
pub(crate) fn local_forecast_split(
    publication: &Publication,
    now_unix: i64,
    zone: &Zone,
) -> (LocalForecast, usize) {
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
    let mut now = current_statements(publication, lexicon);
    now.extend(incident_statements(publication, lexicon));
    let current = now.len();
    let mut outlooks = outlook_statements(publication, lexicon);
    let banner = banner::take(&rows(publication), &mut outlooks, now_unix, zone);
    now.extend(outlooks.into_iter().map(|(_, s)| s));
    now.extend(chance_statement(publication, lexicon));
    now.extend(trend_statement(publication, lexicon));
    let mut periods = vec![(first.to_string(), now)];
    let tomorrow = |day: i64| -> Vec<Statement> {
        deadline_statements(publication, lexicon, &date(day))
            .into_iter()
            .chain(calendar_statement(day))
            .collect()
    };
    if first == "Tonight" {
        periods[0]
            .1
            .extend(deadline_statements(publication, lexicon, &date(today)));
        periods.push(("Tomorrow".into(), tomorrow(today + 1)));
        periods.push((WEEKDAYS[weekday(today + 2)].into(), tomorrow(today + 2)));
    } else {
        let tonight = deadline_statements(publication, lexicon, &date(today));
        periods.push(("Tonight".into(), tonight));
        periods.push(("Tomorrow".into(), tomorrow(today + 1)));
    }
    // A banner needs a body under it: with no other line ahead, its line
    // stays in the body and there is no banner.
    let lines: usize = periods.iter().map(|(_, l)| l.len()).sum();
    let alert = match banner {
        Some((_, statement)) if lines == current => {
            periods[0].1.push(statement);
            None
        }
        banner => banner.map(|(alert, _)| alert),
    };
    let forecast = LocalForecast {
        alert,
        periods: periods
            .into_iter()
            .filter(|(_, lines)| !lines.is_empty())
            .map(|(label, lines)| ForecastPeriod {
                label,
                lines: lines.into_iter().map(Statement::line).collect(),
            })
            .collect(),
    };
    (forecast, current)
}
