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
    #[serde(default)]
    exclusions: Vec<String>,
    text: String,
}

#[derive(Debug, Clone, Deserialize)]
struct RuleFile {
    version: String,
    rule_id: String,
    cve_detail: String,
    templates: Vec<TemplateFile>,
    blocked_terms: Vec<String>,
    entity_stopwords: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BriefTemplate {
    pub topic: String,
    terms: Vec<Vec<String>>,
    /// Title phrases that show the topic term is not the news (updates
    /// named as the cause of a fault, not as released).
    exclusions: Vec<Vec<String>>,
    text: String,
}

#[derive(Debug, Clone)]
pub struct BriefRules {
    pub version: String,
    pub rule_id: String,
    cve_detail: String,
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
        if !file.cve_detail.contains("{cves}") {
            return Err(Error::Invalid(format!(
                "{BRIEF_RULES_PATH}: cve_detail must name {{cves}}"
            )));
        }
        for t in file.templates {
            if !["{publisher}", "{entity}", "{detail}"]
                .iter()
                .all(|slot| t.text.contains(slot))
            {
                return Err(Error::Invalid(format!(
                    "{BRIEF_RULES_PATH}: template {:?} must name {{publisher}}, {{entity}} and {{detail}}",
                    t.topic
                )));
            }
            templates.push(BriefTemplate {
                terms: phrases(&t.terms, "term")?,
                exclusions: phrases(&t.exclusions, "exclusion")?,
                topic: t.topic,
                text: t.text,
            });
        }
        Ok(Self {
            version: file.version,
            rule_id: file.rule_id,
            cve_detail: file.cve_detail,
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

    /// The first template whose topic term the title names and none of
    /// whose exclusions it names.
    pub fn template(&self, title: &str) -> Option<&BriefTemplate> {
        let text = words(title);
        let named = |list: &[Vec<String>]| list.iter().any(|p| !positions(&text, p).is_empty());
        self.templates
            .iter()
            .find(|t| named(&t.terms) && !named(&t.exclusions))
    }

    /// The `{detail}` of a brief naming `cves` (already in the order to
    /// say them): up to two ids, the rest counted; empty without any.
    pub fn cve_detail(&self, cves: &[String]) -> String {
        let list = match cves {
            [] => return String::new(),
            [one] => one.clone(),
            [a, b] => format!("{a} and {b}"),
            [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
        };
        self.cve_detail.replace("{cves}", &list)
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

    /// The template with every slot filled; no other text is added.
    pub fn fill(&self, publisher: &str, entity: &str, detail: &str) -> String {
        self.text
            .replace("{publisher}", publisher)
            .replace("{entity}", entity)
            .replace("{detail}", detail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> BriefRules {
        BriefRules::from_json(SHIPPED_BRIEF_RULES).unwrap()
    }

    #[test]
    fn cve_detail_names_two_ids_and_counts_the_rest() {
        let r = rules();
        let ids =
            |n: usize| -> Vec<String> { (1..=n).map(|i| format!("CVE-2026-000{i}")).collect() };
        assert_eq!(r.cve_detail(&[]), "");
        assert_eq!(r.cve_detail(&ids(1)), " covering CVE-2026-0001");
        assert_eq!(
            r.cve_detail(&ids(2)),
            " covering CVE-2026-0001 and CVE-2026-0002"
        );
        assert_eq!(
            r.cve_detail(&ids(4)),
            " covering CVE-2026-0001, CVE-2026-0002 and 2 more"
        );
    }

    #[test]
    fn a_template_without_its_slots_is_refused() {
        let text = SHIPPED_BRIEF_RULES.replacen("vulnerability{detail}", "vulnerability", 1);
        assert!(BriefRules::from_json(&text).is_err());
        let text = SHIPPED_BRIEF_RULES.replacen(" covering {cves}", " covering", 1);
        assert!(BriefRules::from_json(&text).is_err());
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

    /// The live desk of 2026-12-10 aired BleepingComputer's report of a
    /// fix for printing faults caused by November's updates, and BBC's of
    /// one flaw businesses were told to patch, as "new security updates".
    #[test]
    fn only_a_report_of_released_updates_is_security_update_news() {
        let r = rules();
        let topic = |title: &str| r.template(title).map(|t| t.topic.as_str());
        for title in [
            "Microsoft fixes printing issues triggered by security updates",
            "Microsoft fixes boot issues caused by recent Windows updates",
            "Microsoft resolves SQL Server issues caused by Windows updates",
            "Microsoft confirms Bluetooth issues after December Windows updates",
        ] {
            assert_eq!(topic(title), None, "{title}");
        }
        assert_eq!(
            topic("Businesses told to patch systems over vulnerability in Microsoft software"),
            Some("vulnerability disclosure")
        );
        for title in [
            "Defenders warn of \u{2018}NemesIIS\u{2019} as Microsoft breaks another Patch Tuesday record",
            "Microsoft Patches Record 1,329 Security Flaws as Hackers Actively Exploit Two of Them",
            "SAP patches max severity flaws in Commerce Cloud, API Gateway",
        ] {
            assert_eq!(topic(title), Some("security update"), "{title}");
        }
    }

    #[test]
    fn templates_fill_publisher_and_entity() {
        let r = rules();
        let t = r
            .template("Mozilla ships Firefox security updates")
            .unwrap();
        assert_eq!(t.topic, "security update");
        // The reviewed phrasing may be restyled; the slots must be filled.
        let detail = r.cve_detail(&["CVE-2026-0001".into()]);
        let text = t.fill("BleepingComputer", "Mozilla Firefox", &detail);
        assert!(text.contains("reported by BleepingComputer"), "{text}");
        assert!(
            text.contains("Mozilla Firefox") && !text.contains('{'),
            "{text}"
        );
        assert!(text.contains("CVE-2026-0001"), "{text}");
        assert!(!text.contains("reportedly"), "{text}");
        assert!(r.template("Quarterly earnings beat estimates").is_none());
        assert!(!r.entity_allowed("N/A"));
        assert!(r.entity_allowed("Firefox"));
    }
}
