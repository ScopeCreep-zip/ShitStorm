//! The public projections of a publication (02 "Companion public ledger").
//!
//! * The report (`current.json`, `revisions/<revision>.json`): the top-level
//!   fields `public_export_allowlist` names, nothing else. Its claims are
//!   objects in the shape of the provenance schema's claim definition.
//! * The provenance projection (`provenance/<revision>.json`): exactly the
//!   provenance schema's document.
//!
//! Built from the publication and the claims committed with it, never from
//! stored observations: no digests beyond evidence-id prefixes, no provider
//! record ids, no receipts, no file paths.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use station_contracts::publication::{CorrectionItem, Credit, Publication};

use super::safety::inert;
use crate::assess::scope_key;
use crate::claims::{ClaimKind, ClaimRecord};
use crate::config::Config;
use crate::timeutil::format_rfc3339;

pub(crate) fn time(unix: Option<i64>) -> Value {
    unix.map(format_rfc3339).map_or(Value::Null, Value::String)
}

fn credit_value(c: &Credit, evidence_id: &str) -> Value {
    let mut v = json!({
        "source_id": c.source_id,
        "display_name": c.display_name.chars().take(100).collect::<String>(),
        "spoken_name": c.spoken_name.chars().take(100).collect::<String>(),
        "evidence_id": evidence_id,
        "evidence_time": time(c.evidence_unix),
        "retrospective": c.retrospective,
    });
    if let Some(url) = &c.public_url {
        v["public_url"] = Value::String(url.clone());
    }
    v
}

/// One claim in the schema's claim shape. A credit whose evidence time is
/// unknown cannot be expressed (the schema requires a time, and none is
/// invented); its evidence stays in `evidence_ids`. `None` when an external
/// or derived claim is left with no credit at all: it airs with its on-air
/// credit but is not exported (docs/08 "Newsroom notes").
pub fn claim_value(claim: &ClaimRecord, credits: &BTreeMap<&str, &Credit>) -> Option<Value> {
    let credits: Vec<Value> = claim
        .credits
        .iter()
        .filter_map(|c| {
            let credit = credits.get(c.credit_id.as_str())?;
            credit.evidence_unix?;
            Some(credit_value(credit, &c.evidence_id))
        })
        .take(128)
        .collect();
    if (credits.is_empty() || claim.evidence_ids.is_empty()) && claim.kind != ClaimKind::Local {
        return None;
    }
    Some(json!({
        "claim_id": claim.claim_id,
        "text": claim.text,
        "kind": claim.kind.as_str(),
        // The schema's limit; the claim store keeps the full lineage.
        "evidence_ids": claim.evidence_ids.iter().take(128).collect::<Vec<_>>(),
        "credits": credits,
        "verification_status": claim.verification,
        "derived_by": claim.derived_by,
    }))
}

/// The claims in the schema's shape, each paired with its record.
fn claim_values<'c>(p: &Publication, claims: &'c [ClaimRecord]) -> Vec<(&'c ClaimRecord, Value)> {
    let credits: BTreeMap<&str, &Credit> = p.credits.iter().map(|c| (c.id.as_str(), c)).collect();
    claims
        .iter()
        .filter_map(|c| Some((c, claim_value(c, &credits)?)))
        .take(128)
        .collect()
}

/// A report claim: the schema's claim plus the claim-store columns the
/// public may check it against (subject, predicate, typed value, effective
/// interval, review rule, supersedes, contested).
fn report_claim(record: &ClaimRecord, mut claim: Value) -> Value {
    claim["subject"] = json!(record.subject);
    claim["predicate"] = json!(record.predicate);
    claim["value"] = record.value.clone();
    claim["effective_from"] = time(record.effective_from);
    claim["effective_until"] = time(record.effective_until);
    claim["rule"] = json!(record.rule);
    claim["supersedes"] = json!(record.supersedes);
    claim["contested"] = json!(record.contested);
    claim
}

pub(crate) fn correction_value(c: &CorrectionItem) -> Value {
    json!({
        "correction_id": c.correction_id, "withdrawn": c.withdrawn,
        "replacement": c.replacement, "issued": time(Some(c.issued_unix)),
        "credit_ids": c.credit_ids,
        "corrects_report_id": c.prior_publication_id,
        "corrects_revision": c.prior_revision,
        "aired": c.aired,
    })
}

/// The report headline: what the report covers and when.
pub fn headline(p: &Publication) -> String {
    format!(
        "Conditions, advisories and corrections as of {}",
        format_rfc3339(p.created_unix)
    )
}

/// The public report, cut down to the top-level fields the provenance
/// policy allow-lists.
pub fn export_projection(cfg: &Config, p: &Publication, claims: &[ClaimRecord]) -> Value {
    let v = &p.views;
    let credits: Vec<Value> = p
        .credits
        .iter()
        .map(|c| {
            json!({
                "id": c.id, "source_id": c.source_id, "display_name": c.display_name,
                "spoken_name": c.spoken_name, "evidence_time": time(c.evidence_unix),
                "advisory_id": c.advisory_id, "public_url": c.public_url,
                "retrospective": c.retrospective,
            })
        })
        .collect();
    let scopes: Vec<String> = v.conditions.iter().map(|a| scope_key(a.scope)).collect();
    let full = json!({
        "report_id": p.publication_id,
        "revision": p.revision,
        "headline": headline(p),
        "scope": scopes,
        "assessment_time": format_rfc3339(p.created_unix),
        "methodology_version": p.policy_version,
        "claims": claim_values(p, claims)
            .into_iter()
            .map(|(r, c)| report_claim(r, c))
            .collect::<Vec<_>>(),
        "credits": credits,
        "corrections": v.corrections.iter().map(correction_value).collect::<Vec<_>>(),
    });
    // Enforce the allow-list from the policy file itself.
    let mut out = Map::new();
    if let Value::Object(map) = full {
        for (key, value) in map {
            if cfg.provenance.public_export_allowlist.contains(&key) {
                out.insert(key, value);
            }
        }
    }
    inert(Value::Object(out))
}

/// The provenance projection in exactly the schema's shape.
pub fn provenance_projection(cfg: &Config, p: &Publication, claims: &[ClaimRecord]) -> Value {
    inert(json!({
        "publication_id": p.publication_id,
        "revision": p.revision,
        "policy_version": cfg.provenance.version,
        "assessment_time": format_rfc3339(p.created_unix),
        "claims": claim_values(p, claims).into_iter().map(|(_, c)| c).collect::<Vec<_>>(),
    }))
}

/// What is on air now, with an explicit stale status at `now`.
pub fn airing(p: &Publication, now: i64) -> Value {
    let stale = !p.is_current(now);
    json!({
        "report_id": p.publication_id,
        "revision": p.revision,
        "assessment_time": format_rfc3339(p.created_unix),
        "valid_until": format_rfc3339(p.valid_until_unix),
        "status_time": format_rfc3339(now),
        "status": if stale { "stale" } else { "current" },
        "stale": stale,
    })
}

/// Every correction ever issued, oldest first.
pub fn correction_archive(archive: &[CorrectionItem]) -> Value {
    inert(json!({ "corrections": archive.iter().map(correction_value).collect::<Vec<_>>() }))
}
