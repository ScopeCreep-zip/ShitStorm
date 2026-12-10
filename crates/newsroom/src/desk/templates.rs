//! The reviewed brief templates (`production/news-briefs.json`): a
//! versioned build-time rule file, the station's authorized editorial
//! import for attributed low-risk briefs. Nothing here is decided at run
//! time by a person.

use serde::Deserialize;

use crate::error::{Error, Result};
use crate::relevance::{positions, words};

pub const BRIEF_RULES_PATH: &str = "production/news-briefs.json";
pub const SHIPPED_BRIEF_RULES: &str = include_str!("../../../../production/news-briefs.json");

#[derive(Debug, Clone, Deserialize)]
struct TemplateFile {
    topic: String,
    terms: Vec<String>,
    text: String,
}

#[derive(Debug, Clone, Deserialize)]
struct RuleFile {
    version: String,
    rule_id: String,
    templates: Vec<TemplateFile>,
    blocked_terms: Vec<String>,
    entity_stopwords: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BriefTemplate {
    pub topic: String,
    terms: Vec<Vec<String>>,
    text: String,
}

#[derive(Debug, Clone)]
pub struct BriefRules {
    pub version: String,
    pub rule_id: String,
    templates: Vec<BriefTemplate>,
    blocked: Vec<Vec<String>>,
    stopwords: Vec<String>,
}

fn phrases(list: &[String], what: &str) -> Result<Vec<Vec<String>>> {
    list.iter()
        .map(|t| {
            let w = words(t);
            if w.is_empty() {
                Err(Error::Invalid(format!(
                    "{BRIEF_RULES_PATH}: empty {what} {t:?}"
                )))
            } else {
                Ok(w)
            }
        })
        .collect()
}

impl BriefRules {
    pub fn from_json(text: &str) -> Result<Self> {
        let file: RuleFile = serde_json::from_str(text)?;
        let mut templates = Vec::new();
        for t in file.templates {
            if !(t.text.contains("{publisher}") && t.text.contains("{entity}")) {
                return Err(Error::Invalid(format!(
                    "{BRIEF_RULES_PATH}: template {:?} must name {{publisher}} and {{entity}}",
                    t.topic
                )));
            }
            templates.push(BriefTemplate {
                terms: phrases(&t.terms, "term")?,
                topic: t.topic,
                text: t.text,
            });
        }
        Ok(Self {
            version: file.version,
            rule_id: file.rule_id,
            templates,
            blocked: phrases(&file.blocked_terms, "blocked term")?,
            stopwords: file
                .entity_stopwords
                .iter()
                .map(|t| t.to_lowercase())
                .collect(),
        })
    }

    /// Why a report cannot be a template brief: a blocked term in its
    /// title or excerpt.
    pub fn blocked(&self, title: &str, excerpt: &str) -> Option<String> {
        let text = words(&format!("{title} {excerpt}"));
        self.blocked
            .iter()
            .find(|b| !positions(&text, b).is_empty())
            .map(|b| format!("high_impact:{}", b.join(" ")))
    }

    /// The first template whose topic term the title names.
    pub fn template(&self, title: &str) -> Option<&BriefTemplate> {
        let text = words(title);
        self.templates.iter().find(|t| {
            t.terms
                .iter()
                .any(|term| !positions(&text, term).is_empty())
        })
    }

    /// Whether `name` may serve as a recognised entity.
    pub fn entity_allowed(&self, name: &str) -> bool {
        let lower = name.trim().to_lowercase();
        lower.chars().filter(char::is_ascii_alphanumeric).count() >= 3
            && !self.stopwords.contains(&lower)
    }
}

impl BriefTemplate {
    /// The topic terms, each as lowercase words.
    pub(crate) fn terms(&self) -> impl Iterator<Item = &[String]> {
        self.terms.iter().map(Vec::as_slice)
    }

    pub fn fill(&self, publisher: &str, entity: &str) -> String {
        self.text
            .replace("{publisher}", publisher)
            .replace("{entity}", entity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> BriefRules {
        BriefRules::from_json(SHIPPED_BRIEF_RULES).unwrap()
    }

    #[test]
    fn high_impact_and_hedged_reports_are_blocked() {
        let r = rules();
        assert!(
            r.blocked("Critical Microsoft flaw under active exploitation", "")
                .is_some()
        );
        assert!(
            r.blocked("Nvidia blames ransomware gang's leak on supplier", "")
                .is_some()
        );
        assert_eq!(
            r.blocked("Mozilla ships Firefox security updates", ""),
            None
        );
    }

    #[test]
    fn templates_fill_publisher_and_entity() {
        let r = rules();
        let t = r
            .template("Mozilla ships Firefox security updates")
            .unwrap();
        assert_eq!(t.topic, "security update");
        // The reviewed phrasing may be restyled; the slots must be filled.
        let text = t.fill("BleepingComputer", "Firefox");
        assert!(text.contains("BleepingComputer reports"), "{text}");
        assert!(text.contains("Firefox") && !text.contains('{'), "{text}");
        assert!(r.template("Quarterly earnings beat estimates").is_none());
        assert!(!r.entity_allowed("N/A"));
        assert!(r.entity_allowed("Firefox"));
    }
}
