//! The reviewed consumer-advisory library (products.json consumer: an
//! "approved consumer advisory" binds category, reviewed action and
//! attribution). `production/consumer-actions.json` lists categories, each
//! with the issuers allowed to raise it, title terms, exclusion phrases and
//! the action the station gives. Only an advisory that matches a category
//! reaches the consumer product; enterprise and developer advisories stay
//! in the general advisory view and the ledger.

use serde::Deserialize;
use station_contracts::publication::{ConsumerAdvice, Credit};

use crate::error::{Error, Result};
use crate::relevance::{positions, words};

pub const CONSUMER_ACTIONS_PATH: &str = "production/consumer-actions.json";
/// The source id the library's credit carries; not a registry source.
pub const CONSUMER_ACTIONS_SOURCE_ID: &str = "consumer_actions";

/// The library as shipped; `Config::load` reads the configured copy instead.
pub const SHIPPED_ACTIONS: &str = include_str!("../../../production/consumer-actions.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CategoryFile {
    category: String,
    subject: String,
    issuers: Vec<String>,
    terms: Vec<String>,
    exclusions: Vec<String>,
    action: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct LibraryFile {
    version: String,
    library_id: String,
    #[serde(rename = "note")]
    _note: String,
    categories: Vec<CategoryFile>,
}

#[derive(Debug, Clone)]
struct Category {
    advice: ConsumerAdvice,
    subject: String,
    issuers: Vec<String>,
    terms: Vec<Vec<String>>,
    exclusions: Vec<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct ConsumerActions {
    pub version: String,
    pub library_id: String,
    categories: Vec<Category>,
}

fn phrases(list: &[String], category: &str) -> Result<Vec<Vec<String>>> {
    list.iter()
        .map(|t| {
            let w = words(t);
            if w.is_empty() {
                Err(Error::Invalid(format!(
                    "{CONSUMER_ACTIONS_PATH}: empty phrase {t:?} in {category:?}"
                )))
            } else {
                Ok(w)
            }
        })
        .collect()
}

impl ConsumerActions {
    pub fn from_json(text: &str) -> Result<Self> {
        let f: LibraryFile = serde_json::from_str(text)
            .map_err(|e| Error::Invalid(format!("{CONSUMER_ACTIONS_PATH}: {e}")))?;
        if f.version.is_empty() || f.library_id.is_empty() {
            return Err(Error::Invalid(format!(
                "{CONSUMER_ACTIONS_PATH}: version and library_id are required"
            )));
        }
        let mut categories = Vec::new();
        for c in f.categories {
            if c.category.is_empty()
                || c.subject.is_empty()
                || c.action.is_empty()
                || c.issuers.is_empty()
            {
                return Err(Error::Invalid(format!(
                    "{CONSUMER_ACTIONS_PATH}: a category needs a name, a subject, an action and issuers"
                )));
            }
            let terms = phrases(&c.terms, &c.category)?;
            if terms.is_empty() {
                return Err(Error::Invalid(format!(
                    "{CONSUMER_ACTIONS_PATH}: {:?} has no terms",
                    c.category
                )));
            }
            categories.push(Category {
                exclusions: phrases(&c.exclusions, &c.category)?,
                terms,
                issuers: c.issuers,
                subject: c.subject,
                advice: ConsumerAdvice {
                    category: c.category,
                    action: c.action,
                },
            });
        }
        Ok(ConsumerActions {
            version: f.version,
            library_id: f.library_id,
            categories,
        })
    }

    /// The credit of an action from this library: the station's own
    /// reviewed text, so no publication time and no public page.
    pub fn credit(&self) -> Credit {
        Credit {
            id: format!("{CONSUMER_ACTIONS_SOURCE_ID}:{}", self.library_id),
            source_id: CONSUMER_ACTIONS_SOURCE_ID.into(),
            display_name: format!("Station advice ({})", self.library_id),
            spoken_name: "the station".into(),
            evidence_unix: None,
            advisory_id: Some(self.library_id.clone()),
            public_url: None,
            retrospective: false,
        }
    }

    /// How the station names `category`'s devices or software on air.
    pub fn subject(&self, category: &str) -> Option<&str> {
        self.categories
            .iter()
            .find(|c| c.advice.category == category)
            .map(|c| c.subject.as_str())
    }

    /// The first category `issuer`'s advisory titled `title` belongs to.
    pub fn categorize(&self, issuer: &str, title: &str) -> Option<&ConsumerAdvice> {
        let text = words(title);
        let has = |p: &Vec<String>| !positions(&text, p).is_empty();
        self.categories
            .iter()
            .find(|c| {
                c.issuers.iter().any(|i| i == issuer)
                    && c.terms.iter().any(has)
                    && !c.exclusions.iter().any(has)
            })
            .map(|c| &c.advice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library() -> ConsumerActions {
        ConsumerActions::from_json(SHIPPED_ACTIONS).unwrap()
    }

    fn category(issuer: &str, title: &str) -> Option<String> {
        library()
            .categorize(issuer, title)
            .map(|a| a.category.clone())
    }

    #[test]
    fn consumer_products_get_a_reviewed_action() {
        let lib = library();
        let windows = lib
            .categorize(
                "msrc",
                "CVE-2026-122215 Windows Cryptographic Services Remote Code Execution Vulnerability",
            )
            .unwrap();
        assert_eq!(windows.category, "Windows");
        assert!(windows.action.contains("Windows updates"));
        assert_eq!(lib.subject("Windows"), Some("Windows PCs"));
        assert_eq!(lib.subject("Mainframe"), None);
        assert_eq!(
            category("msrc", "Chromium: CVE-2026-1531 Use after free in ANGLE").as_deref(),
            Some("Web browser")
        );
        assert_eq!(
            category(
                "jpcert",
                "Security Alert: Alert Regarding Vulnerabilities in Adobe Acrobat and Reader (APSB26-204)"
            )
            .as_deref(),
            Some("PDF reader")
        );
    }

    #[test]
    fn enterprise_and_developer_advisories_are_not_consumer() {
        for (issuer, title) in [
            (
                "msrc",
                "CVE-2026-58648 Microsoft SQL Server Denial of Service Vulnerability",
            ),
            (
                "msrc",
                "CVE-2026-70061 Windows iSCSI Remote Code Execution Vulnerability",
            ),
            (
                "msrc",
                "CVE-2026-135333 Microsoft Office SharePoint Elevation of Privilege Vulnerability",
            ),
            (
                "cert_eu",
                "2026-024: Critical Vulnerabilities in Microsoft IIS, .NET Framework and HTTP.sys",
            ),
            (
                "cert_eu",
                "2026-015: Critical Vulnerability in Multiple Atlassian Products",
            ),
            (
                "ncsc",
                "Active exploitation of vulnerability affecting Microsoft .NET Framework ASP.NET",
            ),
            (
                "cert_cc",
                "VU#100001: Cisco IOS XE web UI privilege escalation",
            ),
            (
                "github_advisories",
                "protobufjs: Unbounded recursion in Any.fromObject conversion",
            ),
            // A consumer product named by an issuer the category does not list.
            ("ubuntu", "USN-9000-1: Firefox vulnerabilities"),
        ] {
            assert_eq!(category(issuer, title), None, "{issuer}: {title}");
        }
    }

    #[test]
    fn a_category_without_terms_or_action_is_refused() {
        let text = SHIPPED_ACTIONS.replacen(
            "\"action\": \"Update your web browser and restart it.\"",
            "\"action\": \"\"",
            1,
        );
        assert!(ConsumerActions::from_json(&text).is_err());
    }
}
