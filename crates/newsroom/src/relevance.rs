//! The cybersecurity relevance gate for news headlines (01 "Purpose": a
//! cybersecurity information service; 02: syndication is discovery, and news
//! without sufficient factual support stays discovery-only; 06: classical,
//! bounded, deterministic text rules).
//!
//! The rule is `intelligence/news-relevance.json`, versioned and reviewed. A
//! headline is admitted when it carries an exact security signal: a CVE or
//! GHSA id, a listed term or phrase on whole-word boundaries that is not part
//! of a listed exclusion phrase, or an outage term together with a named
//! internet service. Headlines from a publisher the rule marks as
//! security-scoped are admitted on that scope unless the only matches are
//! inside exclusion phrases. Everything else stays a discovery observation,
//! rejected as `not_security_relevant`.

use serde::Deserialize;

use crate::error::{Error, Result};

pub const RELEVANCE_PATH: &str = "intelligence/news-relevance.json";

/// The rule as shipped; `Config::load` reads the configured copy instead.
pub const SHIPPED_RULE: &str = include_str!("../../../intelligence/news-relevance.json");

/// Rejection code for a headline the rule does not admit.
pub const NOT_RELEVANT: &str = "not_security_relevant";

#[derive(Debug, Clone, Deserialize)]
struct ServiceOutage {
    terms: Vec<String>,
    services: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct RuleFile {
    version: String,
    rule_id: String,
    security_scoped_publishers: Vec<String>,
    terms: Vec<String>,
    exclusions: Vec<String>,
    service_outage: ServiceOutage,
}

/// A term as a sequence of lowercase words.
type Phrase = Vec<String>;

#[derive(Debug, Clone)]
pub struct NewsRelevance {
    pub version: String,
    pub rule_id: String,
    scoped: Vec<String>,
    terms: Vec<(String, Phrase)>,
    exclusions: Vec<Phrase>,
    outage_terms: Vec<(String, Phrase)>,
    services: Vec<(String, Phrase)>,
}

/// Why a headline was admitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// A CVE or GHSA identifier.
    Identifier(String),
    /// A listed term or phrase.
    Term(String),
    /// An outage term with a named service.
    ServiceOutage(String, String),
    /// The publisher is security-scoped and nothing excluded the headline.
    PublisherScope(String),
}

impl Signal {
    /// `<kind>:<match>`, recorded with the admitted item.
    pub fn describe(&self) -> String {
        match self {
            Signal::Identifier(id) => format!("identifier:{id}"),
            Signal::Term(t) => format!("term:{t}"),
            Signal::ServiceOutage(t, s) => format!("service_outage:{t}+{s}"),
            Signal::PublisherScope(p) => format!("publisher_scope:{p}"),
        }
    }
}

/// Lowercase words: letters and digits only, everything else breaks.
pub(crate) fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn phrases(list: &[String]) -> Result<Vec<(String, Phrase)>> {
    list.iter()
        .map(|t| {
            let w = words(t);
            if w.is_empty() {
                Err(Error::Invalid(format!(
                    "{RELEVANCE_PATH}: empty term {t:?}"
                )))
            } else {
                Ok((t.clone(), w))
            }
        })
        .collect()
}

/// Start positions where `phrase` occurs in `text`.
pub(crate) fn positions(text: &[String], phrase: &[String]) -> Vec<usize> {
    if phrase.len() > text.len() {
        return Vec::new();
    }
    (0..=text.len() - phrase.len())
        .filter(|&i| text[i..i + phrase.len()] == *phrase)
        .collect()
}

fn is_identifier(word: &str) -> bool {
    let upper = word.to_uppercase();
    let parts: Vec<&str> = upper.split('-').collect();
    match parts.as_slice() {
        ["CVE", year, seq] => {
            year.len() == 4
                && seq.len() >= 4
                && year.chars().chain(seq.chars()).all(|c| c.is_ascii_digit())
        }
        ["GHSA", a, b, c] => [a, b, c]
            .iter()
            .all(|p| p.len() == 4 && p.chars().all(|ch| ch.is_ascii_alphanumeric())),
        _ => false,
    }
}

impl NewsRelevance {
    /// The listed security and outage terms, each as lowercase words: the
    /// anchors the news desk scopes negation and hedge cues to.
    pub(crate) fn security_terms(&self) -> impl Iterator<Item = &[String]> {
        self.terms
            .iter()
            .chain(&self.outage_terms)
            .map(|(_, p)| p.as_slice())
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let f: RuleFile = serde_json::from_str(text)
            .map_err(|e| Error::Invalid(format!("{RELEVANCE_PATH}: {e}")))?;
        if f.version.is_empty() || f.rule_id.is_empty() || f.terms.is_empty() {
            return Err(Error::Invalid(format!(
                "{RELEVANCE_PATH}: version, rule_id and terms are required"
            )));
        }
        Ok(NewsRelevance {
            version: f.version,
            rule_id: f.rule_id,
            scoped: f.security_scoped_publishers,
            terms: phrases(&f.terms)?,
            exclusions: phrases(&f.exclusions)?
                .into_iter()
                .map(|(_, p)| p)
                .collect(),
            outage_terms: phrases(&f.service_outage.terms)?,
            services: phrases(&f.service_outage.services)?,
        })
    }

    /// The first signal that admits `title` from `source_id`, if any.
    pub fn admit(&self, source_id: &str, title: &str, cve_ids: &[String]) -> Option<Signal> {
        let raw: Vec<&str> = title
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .collect();
        if let Some(id) = raw.iter().find(|w| is_identifier(w)) {
            return Some(Signal::Identifier(id.to_uppercase()));
        }
        if let Some(id) = cve_ids.iter().find(|c| is_identifier(c)) {
            return Some(Signal::Identifier(id.to_uppercase()));
        }
        let text = words(title);
        // Word positions covered by an exclusion phrase.
        let mut excluded = vec![false; text.len()];
        for ex in &self.exclusions {
            for start in positions(&text, ex) {
                excluded[start..start + ex.len()].fill(true);
            }
        }
        let found = |list: &[(String, Phrase)]| {
            list.iter().find_map(|(label, p)| {
                positions(&text, p)
                    .into_iter()
                    .any(|s| !excluded[s..s + p.len()].iter().all(|&e| e))
                    .then(|| label.clone())
            })
        };
        if let Some(term) = found(&self.terms) {
            return Some(Signal::Term(term));
        }
        if let (Some(outage), Some(service)) = (found(&self.outage_terms), found(&self.services)) {
            return Some(Signal::ServiceOutage(outage, service));
        }
        let only_excluded = excluded.iter().any(|&e| e);
        (self.scoped.iter().any(|p| p == source_id) && !only_excluded)
            .then(|| Signal::PublisherScope(source_id.to_string()))
    }

    /// `<rule_id>@<version>:<signal>`, recorded with each admitted item.
    pub fn stamp(&self, signal: &Signal) -> String {
        format!("{}@{}:{}", self.rule_id, self.version, signal.describe())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> NewsRelevance {
        NewsRelevance::from_json(SHIPPED_RULE).unwrap()
    }

    #[test]
    fn general_news_is_rejected_and_security_news_admitted() {
        let r = rule();
        for title in [
            "Trump\u{2019}s Attorney General Pushes New York to Accept Federal Agents to Combat Subway Crime",
            "Global Warming Surpassed a Grim Marker in November",
            "Every pregnant woman in England to have named midwife in maternity overhaul",
            "House passes bill that would ban lawmakers from buying stocks",
            "Nvidia cuts Jensen Huang's pay to $1 and warns of potential fines after alleged China spy scandal",
        ] {
            assert_eq!(r.admit("bbc", title, &[]), None, "{title}");
        }
        for (title, signal) in [
            (
                "Australian minister likens cyberattacks to wildfires: manageable but inevitable",
                "term:cyberattacks",
            ),
            (
                "Critical Fortinet flaw CVE-2026-12345 under attack",
                "identifier:CVE-2026-12345",
            ),
            (
                "Hospital chain hit by ransomware, patients diverted",
                "term:ransomware",
            ),
            ("Chinese zero-day used against telecoms", "term:zero day"),
            (
                "Cloudflare outage takes down thousands of sites",
                "service_outage:outage+cloudflare",
            ),
        ] {
            assert_eq!(
                r.admit("nyt", title, &[]).map(|s| s.describe()).as_deref(),
                Some(signal),
                "{title}"
            );
        }
    }

    #[test]
    fn false_friends_are_not_security_signals() {
        let r = rule();
        for title in [
            "Winter virus season: what pregnant women should know",
            "Retailer sued for breach of contract over unpaid invoices",
            "How to plant a pumpkin patch this spring",
            "Elbow patch jackets are back in fashion",
            "Ten life hacks for a tidier kitchen",
            "Power outage leaves thousands without heat",
            "Charity warns of sexual exploitation of vulnerable children",
        ] {
            assert_eq!(r.admit("bbc", title, &[]), None, "{title}");
        }
        // A security-scoped publisher passes on its scope, but not when the
        // only match is a false friend.
        assert_eq!(
            r.admit("krebs", "Weekly round-up", &[]),
            Some(Signal::PublisherScope("krebs".into()))
        );
        assert_eq!(
            r.admit("krebs", "Breach of contract claims filed", &[]),
            None
        );
        assert_eq!(r.admit("bbc", "Weekly round-up", &[]), None);
    }

    #[test]
    fn the_stamp_names_rule_version_and_signal() {
        let r = rule();
        let s = r.admit("bbc", "Phishing wave hits councils", &[]).unwrap();
        assert_eq!(r.stamp(&s), "news-relevance-1@1:term:phishing");
    }
}
