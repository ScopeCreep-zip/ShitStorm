//! Current conditions and the strategic feature, grouped by state.
//!
//! The board has one row per audience; the narration has one sentence per
//! state, naming every audience in it. The first sentence carries the
//! attribution ("{station}'s assessment, based on observations from …")
//! once for the whole board; the sentences after it continue that
//! assessment. Observation (current conditions) and outlook (watches,
//! advisories, warnings) are separate sentences with separate wording.

use station_contracts::publication::{
    CurrentCondition, Scope, ScopeAssessment, StrategicSignificance, ThreatOutlook,
};
use station_contracts::scene::Page;

use super::{Class, Ctx, Fill, Sources, scope_list};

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
    names.sort_by(|a, b| b.0.cmp(&a.0));
    (!names.is_empty()).then(|| Sources {
        display: names.iter().map(|(_, d, _)| (*d).clone()).collect(),
        spoken: names.iter().map(|(_, _, s)| (*s).clone()).collect(),
    })
}

/// One state's sentence: the attributed lead form (with the station-only
/// form as its shorter alternative) if nothing has been said yet, else the
/// continuation.
fn state_sentence(ctx: &mut Ctx<'_>, stem: &str, scopes: &[Scope], sources: Option<&Sources>) {
    let scope = scope_list(scopes, "and");
    if ctx.has_lead() {
        ctx.say_one(
            Class::Supporting,
            &format!("conditions.{stem}_cont"),
            vec![("scope", scope)],
        );
        return;
    }
    let long = format!("conditions.{stem}");
    let short = format!("conditions.{stem}_short");
    let mut alts: Vec<Fill<'_>> = Vec::new();
    if let Some(src) = sources {
        alts.push((
            &long,
            vec![("scope", scope.clone()), ("sources", src.slot())],
        ));
    }
    alts.push((&short, vec![("scope", scope)]));
    ctx.say(Class::Lead, &alts);
}

pub(super) fn conditions_units(ctx: &mut Ctx<'_>, page: &Page, rows: &[ScopeAssessment]) {
    // One attribution for the whole assessment: every source behind a row
    // with a stated condition or outlook, those behind the most rows named
    // first. Any unresolvable row credit leaves only the station-attributed
    // forms.
    let assessed: Vec<&ScopeAssessment> = rows
        .iter()
        .filter(|r| current_stem(r.current, false).is_some() || r.outlook != ThreatOutlook::Unknown)
        .collect();
    let per_row: Option<Vec<Sources>> = assessed
        .iter()
        .map(|r| ctx.item_sources(page, &r.credit_ids))
        .collect();
    let sources = per_row.and_then(|rows| most_cited(&rows));
    let sources = sources.as_ref();

    for state in CURRENT_ORDER {
        let group: Vec<&ScopeAssessment> = rows.iter().filter(|r| r.current == state).collect();
        if group.is_empty() {
            continue;
        }
        let single = group.len() == 1 && group[0].current_event_count <= 1;
        let scopes: Vec<Scope> = group.iter().map(|r| r.scope).collect();
        if let Some(stem) = current_stem(state, single) {
            state_sentence(ctx, stem, &scopes, sources);
        }
    }
    for (state, stem) in OUTLOOK_ORDER {
        let scopes: Vec<Scope> = rows
            .iter()
            .filter(|r| r.outlook == state)
            .map(|r| r.scope)
            .collect();
        if !scopes.is_empty() {
            state_sentence(ctx, stem, &scopes, sources);
        }
    }
    let quiet: Vec<Scope> = rows
        .iter()
        .filter(|r| r.current == CurrentCondition::NoNewReports)
        .map(|r| r.scope)
        .collect();
    if !quiet.is_empty() {
        let class = lead_or_supporting(ctx);
        ctx.say_one(
            class,
            "conditions.no_new_reports",
            vec![("scope", scope_list(&quiet, "and"))],
        );
    }
    // No assessment is claimed for an audience with neither a condition
    // nor an outlook.
    let unknown: Vec<Scope> = rows
        .iter()
        .filter(|r| r.current == CurrentCondition::Unknown && r.outlook == ThreatOutlook::Unknown)
        .map(|r| r.scope)
        .collect();
    if !unknown.is_empty() {
        let class = lead_or_supporting(ctx);
        ctx.say_one(
            class,
            "conditions.unknown",
            vec![("scope", scope_list(&unknown, "or"))],
        );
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
