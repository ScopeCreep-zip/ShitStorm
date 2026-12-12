//! The claim store's records (02 "Identity and evidence": a claim has
//! subject, predicate, typed value, evidence ids, attribution, effective
//! interval, review state and supersedes id) and the contest rule.
//!
//! One claim per published item, built after derivation from the item, its
//! credits and its lineage, plus one contested claim per withheld field.
//! The review state is the automated rule that produced the claim; there is
//! no human review step. A claim supersedes the newest earlier claim with the
//! same subject and predicate when its value or evidence differs.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde_json::{Value, json};
use station_contracts::publication::{Credit, Views};

use crate::config::Config;
use crate::lineage::{Lineage, LineageBook};
use crate::rules;
use crate::store::{Prior, StoredObservation};
use crate::timeutil::format_rfc3339;
use crate::util::sha256_hex;

mod drafts;

pub(crate) use drafts::ClaimDraft;
pub use drafts::ids_by_key;

/// `kind` in the provenance schema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClaimKind {
    External,
    Derived,
    /// The station's own statement with no external evidence, such as an
    /// assessment that is unknown for want of evidence.
    Local,
}

impl ClaimKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ClaimKind::External => "external",
            ClaimKind::Derived => "derived",
            ClaimKind::Local => "local",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClaimRecord {
    pub claim_id: String,
    /// The published item's ledger id (`vulnerability:<CVE>`, ...); shared
    /// by an item's claim and its contested-field claims.
    pub item_key: String,
    pub subject: String,
    pub predicate: String,
    pub value: Value,
    /// One sentence, built from typed fields by a fixed template.
    pub text: String,
    pub kind: ClaimKind,
    /// `confirmed`, `attributed`, `disputed` or `derived`.
    pub verification: &'static str,
    /// Public evidence ids of every eligible observation.
    pub evidence_ids: Vec<String>,
    /// Display credits first, then overflow credits, each with the public
    /// evidence id it credits.
    pub credits: Vec<ClaimCredit>,
    /// For derived claims: who derived it, under which policy, for which
    /// scope and when (02 "Purpose and invariants").
    pub derived_by: Option<String>,
    /// Effective interval `[from, until)`.
    pub effective_from: Option<i64>,
    pub effective_until: Option<i64>,
    /// Review state: the automated rule that produced the claim.
    pub rule: String,
    pub supersedes: Option<String>,
    pub contested: bool,
    /// Independent origin families behind the claim.
    pub origins: usize,
}

/// A credit on a claim and the evidence it credits. A credit with no single
/// observation behind it (a catalog total, fresh monitoring) names itself.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClaimCredit {
    pub credit_id: String,
    pub evidence_id: String,
}

/// Values for one field from several observations. When two origin families
/// (registry `publisher_group`) state different values, the field is
/// contested: returns one (evidence, value) per family, best first. Copies
/// within one family never contest each other.
pub(crate) fn contest<'a>(
    cfg: &Config,
    values: &[(&'a StoredObservation, String)],
) -> Option<Vec<(&'a StoredObservation, String)>> {
    let mut families: BTreeSet<String> = BTreeSet::new();
    let mut sides = Vec::new();
    for (o, value) in values {
        let family = cfg.source(&o.obs.source_id).map_or_else(
            || o.obs.source_id.clone(),
            |s| s.attribution.publisher_group.clone(),
        );
        if families.insert(family) {
            sides.push((*o, value.clone()));
        }
    }
    let distinct: BTreeSet<&String> = sides.iter().map(|(_, v)| v).collect();
    (distinct.len() > 1).then_some(sides)
}

struct Builder<'a> {
    cfg: &'a Config,
    as_of: i64,
    credits: BTreeMap<&'a str, &'a Credit>,
    lineage: &'a LineageBook,
    prior: &'a Prior,
    out: Vec<ClaimRecord>,
}

impl Builder<'_> {
    /// Display names of an item's credits, in credit order.
    fn names(&self, ids: &[String]) -> String {
        let names: Vec<&str> = ids
            .iter()
            .filter_map(|id| self.credits.get(id.as_str()))
            .map(|c| c.display_name.as_str())
            .collect();
        names.join(" and ")
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one call per item kind supplies every column of the claim row"
    )]
    fn push(
        &mut self,
        item_key: &str,
        subject: &str,
        predicate: &str,
        value: Value,
        text: &str,
        kind: ClaimKind,
        credit_ids: Vec<String>,
        contested: bool,
        scope: Option<&str>,
    ) {
        let empty = Lineage::default();
        let lineage = self.lineage.get(item_key).unwrap_or(&empty);
        let evidence_ids: Vec<String> = lineage.evidence_ids.iter().cloned().collect();
        // A derived statement with no observation behind it (an assessment
        // left unknown, or "no new reports" resting on monitoring receipts
        // alone) is the station's own statement.
        let kind = if kind == ClaimKind::Derived && evidence_ids.is_empty() {
            ClaimKind::Local
        } else {
            kind
        };
        let verification = match (contested, kind, lineage.authoritative) {
            (true, _, _) => "disputed",
            (false, ClaimKind::Derived, _) => "derived",
            (false, ClaimKind::Local, _) => "local",
            (false, ClaimKind::External, true) => "confirmed",
            (false, ClaimKind::External, false) => "attributed",
        };
        let derived_by = (kind == ClaimKind::Derived).then(|| {
            format!(
                "{}; policy {}; scope {}; assessed {}",
                self.cfg.provenance.derived_attribution,
                self.cfg.policy_version(),
                scope.unwrap_or("all monitored sources"),
                format_rfc3339(self.as_of)
            )
        });
        let digest = sha256_hex(
            format!(
                "{subject}\u{1f}{predicate}\u{1f}{value}\u{1f}{}",
                evidence_ids.join(",")
            )
            .as_bytes(),
        );
        let claim_id = format!("claim-{}", &digest[..16]);
        let supersedes = self
            .prior
            .claims
            .get(&(subject.to_string(), predicate.to_string()))
            .filter(|id| **id != claim_id)
            .cloned();
        let credits = credit_ids
            .into_iter()
            .map(|credit_id| ClaimCredit {
                evidence_id: lineage
                    .credit_evidence
                    .get(&credit_id)
                    .cloned()
                    .unwrap_or_else(|| credit_id.clone()),
                credit_id,
            })
            .collect();
        let mut text: String = text.chars().take(1000).collect();
        if text.is_empty() {
            text = subject.to_string();
        }
        self.out.push(ClaimRecord {
            claim_id,
            item_key: item_key.to_string(),
            subject: subject.to_string(),
            predicate: predicate.to_string(),
            value,
            text,
            kind,
            verification,
            evidence_ids,
            credits,
            derived_by,
            effective_from: lineage.evidence_unix,
            effective_until: lineage.expires_unix,
            rule: format!("{}:{predicate}", rules::RULESET_VERSION),
            supersedes,
            contested,
            origins: lineage.origins,
        });
    }
}

fn joined(a: &[String], b: &[String]) -> Vec<String> {
    a.iter().chain(b).cloned().collect()
}

fn opt<T: std::fmt::Display>(v: Option<T>) -> String {
    v.map_or_else(|| "unknown".to_string(), |v| v.to_string())
}

fn label<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
        .unwrap_or_default()
}

/// Every claim of a derivation.
pub(crate) fn claims(
    cfg: &Config,
    views: &Views,
    drafts: &[ClaimDraft],
    credits: &[Credit],
    lineage: &LineageBook,
    prior: &Prior,
    as_of: i64,
) -> Vec<ClaimRecord> {
    let mut b = Builder {
        cfg,
        as_of,
        credits: credits.iter().map(|c| (c.id.as_str(), c)).collect(),
        lineage,
        prior,
        out: Vec::new(),
    };
    b.security(views);
    b.publications(views);
    b.services(views);
    for d in drafts {
        b.push(
            &d.key,
            &d.key,
            d.predicate,
            d.value.clone(),
            &d.text,
            d.kind,
            d.credit_ids.clone(),
            false,
            None,
        );
    }
    b.out
}

impl Builder<'_> {
    fn security(&mut self, views: &Views) {
        for a in &views.conditions {
            let scope = label(&a.scope).replace(' ', "_");
            let key = format!("conditions:{scope}");
            let text = format!(
                "{}'s assessment for {}, based on observations from {}: current conditions {}; threat outlook {}; action urgency {}; strategic significance {}.",
                self.cfg.provenance.derived_attribution,
                a.scope.label(),
                if a.credit_ids.is_empty() {
                    "no current source".to_string()
                } else {
                    self.names(&a.credit_ids)
                },
                label(&a.current),
                label(&a.outlook),
                label(&a.action_urgency),
                label(&a.strategic_significance),
            );
            let value = json!({"current": a.current, "outlook": a.outlook,
                "potential_severity": a.potential_severity, "action_urgency": a.action_urgency,
                "strategic_significance": a.strategic_significance,
                "urgency_grade": a.urgency_grade,
                "current_event_count": a.current_event_count,
                "outlook_event_count": a.outlook_event_count});
            let ids = joined(&a.credit_ids, &a.overflow_credit_ids);
            self.push(
                &key,
                &key,
                "cicm_assessment",
                value,
                &text,
                ClaimKind::Derived,
                ids,
                false,
                Some(&scope),
            );
        }
        for c in &views.vulnerabilities {
            let key = format!("vulnerability:{}", c.cve_id);
            let mut parts = vec![format!(
                "{}: {}",
                c.cve_id,
                c.name.clone().unwrap_or_else(|| "vulnerability".into())
            )];
            if let Some(d) = &c.kev_date_added {
                parts.push(format!(
                    "added to the Known Exploited Vulnerabilities catalog {d}"
                ));
            }
            if let (Some(score), Some(version)) = (c.cvss_score, &c.cvss_version) {
                // The vector stays in the claim's value; a statement says
                // the score in words (docs/08 "Corrections cover aired
                // claims").
                parts.push(format!(
                    "CVSS {version} base score {score} from {}",
                    opt(c.cvss_issuer.as_deref())
                ));
            }
            if let Some(p) = c.epss_probability {
                parts.push(format!(
                    "EPSS probability {p} on {} (model {})",
                    opt(c.epss_date.as_deref()),
                    opt(c.epss_model_version.as_deref())
                ));
            }
            match c.fix_available {
                Some(true) => parts.push("vendor fix available".into()),
                Some(false) => parts.push("no vendor fix available".into()),
                None => {}
            }
            let text = format!(
                "{}; according to {}.",
                parts.join("; "),
                self.names(&c.credit_ids)
            );
            let value = json!({"vendor": c.vendor, "product": c.product,
                "kev_date_added": c.kev_date_added, "kev_due_date": c.kev_due_date,
                "known_ransomware_use": c.known_ransomware_use, "cvss_score": c.cvss_score,
                "cvss_version": c.cvss_version, "cvss_vector": c.cvss_vector,
                "cvss_issuer": c.cvss_issuer, "epss_probability": c.epss_probability,
                "epss_date": c.epss_date, "epss_model_version": c.epss_model_version,
                "epss_change_7d_percentage_points": c.epss_change_7d, "fix_available": c.fix_available});
            let ids = joined(&c.credit_ids, &c.overflow_credit_ids);
            let contested = !c.withheld.is_empty();
            self.push(
                &key,
                &c.cve_id,
                "vulnerability_card",
                value,
                &text,
                ClaimKind::External,
                ids,
                contested,
                None,
            );
            for w in &c.withheld {
                let alternatives: Vec<String> = w
                    .alternatives
                    .iter()
                    .map(|a| {
                        let who = self
                            .credits
                            .get(a.credit_id.as_str())
                            .map_or("unknown", |c| c.display_name.as_str());
                        format!("{who}: {}", a.value)
                    })
                    .collect();
                let text = format!(
                    "{} {} is disputed and withheld; {}.",
                    c.cve_id,
                    w.field.replace('_', " "),
                    alternatives.join("; ")
                );
                let ids = w.alternatives.iter().map(|a| a.credit_id.clone()).collect();
                let value = json!({"alternatives": w.alternatives});
                self.push(
                    &key,
                    &c.cve_id,
                    &w.field,
                    value,
                    &text,
                    ClaimKind::External,
                    ids,
                    true,
                    None,
                );
            }
        }
    }

    fn publications(&mut self, views: &Views) {
        for i in &views.patches {
            let key = format!("patch:{}:{}", i.advisory_id, i.product);
            let mut text = format!("{} {}: advisory {}", i.vendor, i.product, i.advisory_id);
            if let Some(f) = &i.fixed_version {
                let _ = write!(text, ", fixed in {f}");
            }
            // The catalog's due date binds U.S. federal agencies alone
            // (`rules::KEV_DEADLINE_POPULATION`); a passed one is said so.
            if let Some(d) = &i.deadline {
                let passed = crate::timeutil::parse_date(d)
                    .is_some_and(|day| day < crate::timeutil::day_of(self.as_of));
                let _ = write!(
                    text,
                    ", U.S. federal remediation deadline {d}{}",
                    if passed { " (passed)" } else { "" }
                );
            }
            let _ = write!(text, "; according to {}.", self.names(&i.credit_ids));
            let value = json!({"vendor": i.vendor, "product": i.product, "cve_ids": i.cve_ids,
                "fixed_version": i.fixed_version, "deadline": i.deadline,
                "recommendation": i.recommendation,
                "organization_recommendation": i.organization_recommendation});
            self.push(
                &key,
                &key,
                "patch",
                value,
                &text,
                ClaimKind::External,
                i.credit_ids.clone(),
                false,
                None,
            );
        }
        for i in &views.advisories {
            let key = format!("advisory:{}", i.advisory_id);
            let text = format!(
                "According to an advisory from {}: {}",
                self.names(&i.credit_ids),
                i.title
            );
            let value = json!({"title": i.title, "cve_ids": i.cve_ids, "published": i.published_unix.map(format_rfc3339)});
            let ids = joined(&i.credit_ids, &i.overflow_credit_ids);
            self.push(
                &key,
                &key,
                "advisory",
                value,
                &text,
                ClaimKind::External,
                ids,
                false,
                None,
            );
        }
    }

    fn services(&mut self, views: &Views) {
        for i in &views.incidents {
            let key = format!("incident:{}:{}", i.provider, i.incident_id);
            let text = match &i.provider_severity {
                Some(severity) => format!(
                    "{} reports {} ({} by its own rating): {}",
                    i.provider,
                    label(&i.phase),
                    label(severity),
                    i.title
                ),
                None => format!("{} reports {}: {}", i.provider, label(&i.phase), i.title),
            };
            let value = json!({"phase": i.phase, "provider_severity": i.provider_severity,
                "components": i.components, "started": i.started_unix.map(format_rfc3339),
                "updated": i.updated_unix.map(format_rfc3339)});
            let ids = joined(&i.credit_ids, &i.overflow_credit_ids);
            self.push(
                &key,
                &key,
                "service_status",
                value,
                &text,
                ClaimKind::External,
                ids,
                false,
                None,
            );
        }
        for i in &views.outages {
            let key = format!("outage:{}", i.event_id);
            let names = self.names(&i.credit_ids);
            let (place, code) = (&i.entity_name, &i.entity_code);
            let state = if i.ongoing { "an ongoing" } else { "an ended" };
            let text = if i.measured_by.is_some() {
                format!("{names} measures a connectivity drop in {place} ({code}).")
            } else {
                format!(
                    "Connectivity observations from {names} indicate {state} outage in {place} ({code})."
                )
            };
            let value = json!({"entity_type": i.entity_type, "entity_code": i.entity_code,
                "scope": i.scope, "cause": i.cause, "ongoing": i.ongoing,
                "measured_by": i.measured_by,
                "coverage": i.coverage, "units": i.units,
                "started": i.started_unix.map(format_rfc3339), "ended": i.ended_unix.map(format_rfc3339)});
            let ids = joined(&i.credit_ids, &i.overflow_credit_ids);
            self.push(
                &key,
                &key,
                "connectivity_outage",
                value,
                &text,
                ClaimKind::External,
                ids,
                false,
                None,
            );
        }
        for i in &views.media {
            let key = format!("media:{}", i.query_id);
            let text = format!(
                "Media coverage measured by {}: {} of {} monitored articles matched {} between {} and {}.",
                self.names(&i.credit_ids),
                i.matched,
                i.total,
                i.label,
                format_rfc3339(i.window_start_unix),
                format_rfc3339(i.window_end_unix)
            );
            let value = json!({"matched": i.matched, "total": i.total,
                "window_start": format_rfc3339(i.window_start_unix),
                "window_end": format_rfc3339(i.window_end_unix)});
            self.push(
                &key,
                &key,
                "media_attention",
                value,
                &text,
                ClaimKind::Derived,
                i.credit_ids.clone(),
                false,
                None,
            );
        }
        if let Some(t) = &views.kev_trend {
            let text = format!(
                "Known Exploited Vulnerabilities catalog additions from {}: {} in the last seven completed UTC days, {} in the seven days before.",
                self.names(&t.credit_ids),
                t.last_7_days,
                t.previous_7_days
            );
            let value = json!({"days": t.days, "last_7_days": t.last_7_days,
                "previous_7_days": t.previous_7_days, "catalog_total": t.catalog_total});
            self.push(
                "kev_trend",
                "kev_trend",
                "kev_additions",
                value,
                &text,
                ClaimKind::Derived,
                t.credit_ids.clone(),
                false,
                None,
            );
        }
        for i in &views.bulletins {
            let key = format!("bulletin:{}", i.bulletin_id);
            let text = format!(
                "{}: {}",
                i.issuer
                    .clone()
                    .unwrap_or_else(|| self.names(&i.credit_ids)),
                i.headline
            );
            let value = json!({"headline": i.headline, "scope": i.scope,
                "issued": i.issued_unix.map(format_rfc3339), "expires": format_rfc3339(i.expires_unix)});
            let scope = i.scope.map(|s| label(&s).replace(' ', "_"));
            self.push(
                &key,
                &key,
                "bulletin",
                value,
                &text,
                ClaimKind::External,
                i.credit_ids.clone(),
                false,
                scope.as_deref(),
            );
        }
    }
}
