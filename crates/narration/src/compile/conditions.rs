//! Current conditions and the strategic feature, grouped by state.
//!
//! The board has one row per audience; the narration has one sentence per
//! state, naming every audience in it, in the forecast lexicon's words
//! ("a cyber watch for enterprise organizations"). The first sentence
//! carries the attribution ("…, on evidence from …") once for the
//! whole board; the sentences after it continue that assessment. Observation (current conditions) and outlook (watches,
//! advisories, warnings) are separate sentences with separate wording.
//! The page opens with the station's forecast and every source behind it;
//! each attributed sentence then names only the sources of its own output
//! (docs/08 "Credits per output").

use station_contracts::publication::{
    CurrentCondition, Scope, ScopeAssessment, StrategicSignificance, ThreatOutlook,
};
use station_contracts::scene::Page;

use super::{Class, Ctx, Fill, Sources, scope_list};
use crate::forecast::{ForecastLexicon, Phrase, UNKNOWN_ORDER};
use crate::format::Slot;

/// Template stem per current condition, most serious first. `None` for the
/// states that are not part of the sourced assessment.
fn current_stem(c: CurrentCondition, single_event: bool) -> Option<&'static str> {
    match c {
        CurrentCondition::SevereObserved => Some("severe"),
        CurrentCondition::LocalizedIncident if single_event => Some("localized_one"),
        CurrentCondition::LocalizedIncident => Some("localized"),
        CurrentCondition::Recovering => Some("recovering"),
        CurrentCondition::NoWidespreadHarmEstablished => Some("no_harm"),
        CurrentCondition::NoNewReports | CurrentCondition::Unknown => None,
    }
}

const CURRENT_ORDER: [CurrentCondition; 4] = [
    CurrentCondition::SevereObserved,
    CurrentCondition::LocalizedIncident,
    CurrentCondition::Recovering,
    CurrentCondition::NoWidespreadHarmEstablished,
];

const OUTLOOK_ORDER: [(ThreatOutlook, &str); 4] = [
    (ThreatOutlook::SevereThreatWarning, "severe_warning"),
    (ThreatOutlook::ScopedWarning, "scoped_warning"),
    (ThreatOutlook::Watch, "watch"),
    (ThreatOutlook::ResearchAdvisory, "research_advisory"),
];

/// The union of `rows`, ordered by how many rows cite each source (ties in
/// order of first appearance).
fn most_cited(rows: &[Sources]) -> Option<Sources> {
    let mut names: Vec<(usize, &String, &String)> = Vec::new();
    for row in rows {
        for (d, s) in row.display.iter().zip(&row.spoken) {
            match names.iter_mut().find(|(_, nd, _)| *nd == d) {
                Some(entry) => entry.0 += 1,
                None => names.push((1, d, s)),
            }
        }
    }
    // A stable sort keeps first appearance among equals.
    names.sort_by_key(|n| std::cmp::Reverse(n.0));
    (!names.is_empty()).then(|| Sources {
        display: names.iter().map(|(_, d, _)| (*d).clone()).collect(),
        spoken: names.iter().map(|(_, _, s)| (*s).clone()).collect(),
    })
}

/// The forecast lexicon's phrase for one level, naming its audiences
/// (every phrase carries its scope, so no condition is said globally).
fn condition(ctx: &Ctx<'_>, entry: &Phrase, scopes: &[Scope]) -> Slot {
    let scope = scope_list(scopes, "and");
    let display = entry.fill(&[("scope", &scope.display)]);
    let spoken = ctx.lexicon.apply(&entry.fill(&[("scope", &scope.spoken)]));
    Slot { display, spoken }
}

/// One state's sentence: the attributed lead form (with the station-only
/// form as its shorter alternative) if nothing has been said yet, else the
/// continuation.
fn state_sentence(
    ctx: &mut Ctx<'_>,
    stem: &str,
    entry: &Phrase,
    scopes: &[Scope],
    sources: Option<&Sources>,
) {
    let phrase = condition(ctx, entry, scopes);
    if ctx.has_lead() {
        ctx.say_one(
            Class::Supporting,
            &format!("conditions.{stem}_cont"),
            vec![("condition", phrase)],
        );
        return;
    }
    let long = format!("conditions.{stem}");
    let short = format!("conditions.{stem}_short");
    let mut alts: Vec<Fill<'_>> = Vec::new();
    if let Some(src) = sources {
        alts.push((
            &long,
            vec![("condition", phrase.clone()), ("sources", src.slot())],
        ));
    }
    alts.push((&short, vec![("condition", phrase)]));
    ctx.say(Class::Lead, &alts);
}

/// The sources of one output (`axis`) across `group`, those behind the
/// most rows first; `None` if any credit is unresolvable.
fn axis_sources(
    ctx: &Ctx<'_>,
    page: &Page,
    group: &[&ScopeAssessment],
    axis: fn(&ScopeAssessment) -> &[String],
) -> Option<Sources> {
    let per_row: Option<Vec<Sources>> = group
        .iter()
        .filter(|r| !axis(r).is_empty())
        .map(|r| ctx.item_sources(page, axis(r)))
        .collect();
    per_row.and_then(|rows| most_cited(&rows))
}

pub(super) fn conditions_units(ctx: &mut Ctx<'_>, page: &Page, rows: &[ScopeAssessment]) {
    // The page opens with every source behind a row with a stated condition
    // or outlook; an unresolvable credit leaves it unsaid.
    let assessed: Vec<&ScopeAssessment> = rows
        .iter()
        .filter(|r| r.current != CurrentCondition::Unknown || r.outlook != ThreatOutlook::Unknown)
        .collect();
    if let Some(all) = axis_sources(ctx, page, &assessed, |r| &r.credit_ids) {
        let slots = vec![("sources", all.slot())];
        ctx.say_one(Class::Opener, "conditions.forecast_sources", slots);
    }
    let lexicon = ForecastLexicon::builtin();

    for state in CURRENT_ORDER {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.current == state).collect();
        if group.is_empty() {
            continue;
        }
        // The count is of events, not audiences: one incident counted by
        // two audiences is still one disruption.
        let single = crate::events::single_event(&group);
        let scopes: Vec<Scope> = group.iter().map(|r| r.scope).collect();
        if let Some(stem) = current_stem(state, single) {
            let sources = axis_sources(ctx, page, &group, |r| &r.current_credit_ids);
            state_sentence(
                ctx,
                stem,
                lexicon.current(state, single),
                &scopes,
                sources.as_ref(),
            );
        }
    }
    for (state, stem) in OUTLOOK_ORDER {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.outlook == state).collect();
        let scopes: Vec<Scope> = group.iter().map(|r| r.scope).collect();
        if !scopes.is_empty() {
            let sources = axis_sources(ctx, page, &group, |r| &r.outlook_credit_ids);
            state_sentence(ctx, stem, lexicon.outlook(state), &scopes, sources.as_ref());
        }
    }
    let quiet: Vec<Scope> = rows
        .iter()
        .filter(|r| r.current == CurrentCondition::NoNewReports)
        .map(|r| r.scope)
        .collect();
    if !quiet.is_empty() {
        let class = lead_or_supporting(ctx);
        let entry = lexicon.current(CurrentCondition::NoNewReports, false);
        let phrase = condition(ctx, entry, &quiet);
        ctx.say_one(
            class,
            "conditions.no_new_reports",
            vec![("condition", phrase)],
        );
    }
    // No assessment is claimed for an audience with neither a condition
    // nor an outlook; one sentence per stated reason, and the generic one
    // where the publication gives none.
    for reason in UNKNOWN_ORDER.map(Some).into_iter().chain([None]) {
        let unknown: Vec<Scope> = rows
            .iter()
            .filter(|r| {
                r.current == CurrentCondition::Unknown
                    && r.outlook == ThreatOutlook::Unknown
                    && r.unknown_reason == reason
            })
            .map(|r| r.scope)
            .collect();
        if unknown.is_empty() {
            continue;
        }
        let class = lead_or_supporting(ctx);
        let (id, entry) = match lexicon.unknown_reason(reason) {
            Some(said) => ("conditions.unknown_reason", &said.phrase),
            None => (
                "conditions.unknown",
                lexicon.current(CurrentCondition::Unknown, false),
            ),
        };
        let phrase = condition(ctx, entry, &unknown);
        ctx.say_one(class, id, vec![("condition", phrase)]);
    }
}

/// A sentence that stands alone leads a board with nothing else on it, and
/// otherwise is a detail dropped before the assessment it follows.
fn lead_or_supporting(ctx: &Ctx<'_>) -> Class {
    if ctx.has_lead() {
        Class::Supporting
    } else {
        Class::Lead
    }
}

/// The strategic feature speaks the strategic assessment only; current
/// conditions and threat outlook belong to the conditions board.
pub(super) fn strategic_units(ctx: &mut Ctx<'_>, rows: &[ScopeAssessment]) {
    for (state, id) in [
        (
            StrategicSignificance::Realized,
            "feature.strategic_realized",
        ),
        (
            StrategicSignificance::Potential,
            "feature.strategic_potential",
        ),
    ] {
        let scopes: Vec<Scope> = rows
            .iter()
            .filter(|r| r.strategic_significance == state)
            .map(|r| r.scope)
            .collect();
        if !scopes.is_empty() {
            ctx.say_one(Class::Lead, id, vec![("scope", scope_list(&scopes, "and"))]);
        }
    }
}
