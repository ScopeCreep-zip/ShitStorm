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

/// A screen line holds this many characters (the renderer's text pages,
/// docs/08 "Display forms").
const DISPLAY_ACTION_CHARS: usize = 32;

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
    /// The action's one-line screen form: upper case, at most
    /// `DISPLAY_ACTION_CHARS`.
    display_action: String,
    /// Name the model a title states instead of the whole category.
    #[serde(default)]
    name_model: bool,
    /// The action for the model a title names, with `{model}` for it: the
    /// category's action speaks to every owner, this one to the product's.
    #[serde(default)]
    model_action: Option<String>,
    /// The subject is one product ("Adobe Acrobat Reader"), so the page
    /// names it rather than the category.
    #[serde(default)]
    subject_is_product: bool,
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
    name_model: bool,
    model_action: Option<String>,
    subject_is_product: bool,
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
            let shown = c.display_action.chars().count();
            if shown == 0
                || shown > DISPLAY_ACTION_CHARS
                || c.display_action != c.display_action.to_uppercase()
            {
                return Err(Error::Invalid(format!(
                    "{CONSUMER_ACTIONS_PATH}: {:?}: display_action must be upper case, 1 to {DISPLAY_ACTION_CHARS} characters",
                    c.category
                )));
            }
            if c.model_action
                .as_ref()
                .is_some_and(|a| !c.name_model || a.matches("{model}").count() != 1)
            {
                return Err(Error::Invalid(format!(
                    "{CONSUMER_ACTIONS_PATH}: {:?}: model_action needs name_model and one {{model}}",
                    c.category
                )));
            }
            categories.push(Category {
                exclusions: phrases(&c.exclusions, &c.category)?,
                terms,
                name_model: c.name_model,
                model_action: c.model_action,
                subject_is_product: c.subject_is_product,
                issuers: c.issuers,
                subject: c.subject,
                advice: ConsumerAdvice {
                    category: c.category,
                    action: c.action,
                    display_action: Some(c.display_action),
                    product: None,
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
            display_name: "PacketWeather advice".into(),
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

    /// The model `title` names for a `name_model` category: the words
    /// before a one-word category term, back to a preposition, an article,
    /// a CVE id or punctuation (at most four), one of them with a digit,
    /// followed by the term as written ("Vulnerabilities in SDMC
    /// NME5410_MESH router software" -> "SDMC NME5410_MESH router"). A
    /// title that names no model ("Vulnerability in home routers") gives
    /// `None`, and the page keeps the category's subject.
    pub fn model(&self, category: &str, title: &str) -> Option<String> {
        const STOP: &[&str] = &[
            "in",
            "for",
            "of",
            "on",
            "affecting",
            "regarding",
            "the",
            "a",
            "an",
            "and",
            "multiple",
        ];
        let c = self
            .categories
            .iter()
            .find(|c| c.advice.category == category && c.name_model)?;
        let tokens: Vec<&str> = title.split_whitespace().collect();
        let core = |t: &str| {
            t.trim_matches(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                .to_string()
        };
        let at = tokens.iter().position(|t| {
            let lower = core(t).to_lowercase();
            c.terms
                .iter()
                .any(|term| term.len() == 1 && term[0] == lower)
        })?;
        let mut model = Vec::new();
        for t in tokens[..at].iter().rev().take(4) {
            let word = core(t);
            let lower = word.to_lowercase();
            if word.is_empty()
                || t.ends_with([':', ',', ';', ')'])
                || STOP.contains(&lower.as_str())
                || lower.starts_with("cve")
            {
                break;
            }
            model.push(word);
        }
        if !model
            .iter()
            .any(|w| w.chars().any(|ch| ch.is_ascii_digit()))
        {
            return None;
        }
        model.reverse();
        model.push(core(tokens[at]));
        Some(model.join(" "))
    }

    /// The first category `issuer`'s advisory titled `title` belongs to,
    /// with the action for the model the title names when the category has
    /// one: the product's own action wins over the category's (docs/08
    /// "Consumer page").
    pub fn categorize(&self, issuer: &str, title: &str) -> Option<ConsumerAdvice> {
        let text = words(title);
        let has = |p: &Vec<String>| !positions(&text, p).is_empty();
        let c = self.categories.iter().find(|c| {
            c.issuers.iter().any(|i| i == issuer)
                && c.terms.iter().any(has)
                && !c.exclusions.iter().any(has)
        })?;
        let mut advice = c.advice.clone();
        let model = self.model(&advice.category, title);
        if let Some(action) = &c.model_action
            && let Some(model) = &model
        {
            advice.action = action.replace("{model}", model);
        }
        advice.product = model.or_else(|| c.subject_is_product.then(|| c.subject.clone()));
        Some(advice)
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

    /// The live CERT Polska advisory of 2026-12-08 covers one router model;
    /// the page aired "On the radar for home routers", telling every router
    /// owner to act and naming none.
    #[test]
    fn a_router_advisory_keeps_the_model_it_names() {
        let lib = library();
        let title = "Vulnerabilities in SDMC NME5410_MESH router software";
        assert_eq!(category("cert_pl", title).as_deref(), Some("Home router"));
        assert_eq!(
            lib.model("Home router", title).as_deref(),
            Some("SDMC NME5410_MESH router")
        );
        assert_eq!(
            lib.model(
                "Home router",
                "Vulnerability in TP-Link Archer AX21 routers"
            )
            .as_deref(),
            Some("TP-Link Archer AX21 routers")
        );
        // The product's own action, not every router owner's.
        assert_eq!(
            lib.categorize("cert_pl", title).unwrap().action,
            "Check the maker's website or app for a firmware update for the SDMC NME5410_MESH router and install it."
        );
        assert_eq!(
            lib.categorize("cert_pl", "Vulnerability in home routers")
                .unwrap()
                .action,
            "Check the router maker's website or app for a firmware update and install it."
        );
        // No model in the title, or a category that names none: no model.
        assert_eq!(
            lib.model("Home router", "Vulnerability in home routers"),
            None
        );
        assert_eq!(
            lib.model(
                "Windows",
                "CVE-2026-122215 Windows Cryptographic Services Remote Code Execution Vulnerability"
            ),
            None
        );
    }

    /// The page names the product: the model a router title gives, the
    /// one product a single-product category covers, and nothing for a
    /// category of many products or a router title without a model.
    #[test]
    fn the_advice_names_the_product_the_advisory_covers() {
        let lib = library();
        let product = |issuer: &str, title: &str| lib.categorize(issuer, title).unwrap().product;
        assert_eq!(
            product(
                "cert_pl",
                "Vulnerabilities in SDMC NME5410_MESH router software"
            )
            .as_deref(),
            Some("SDMC NME5410_MESH router")
        );
        assert_eq!(
            product(
                "jpcert",
                "Security Alert: Alert Regarding Vulnerabilities in Adobe Acrobat and Reader (APSB26-204)"
            )
            .as_deref(),
            Some("Adobe Acrobat Reader")
        );
        assert_eq!(product("cert_pl", "Vulnerability in home routers"), None);
        assert_eq!(
            product("msrc", "Chromium: CVE-2026-1531 Use after free in ANGLE"),
            None
        );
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

    #[test]
    fn a_screen_action_must_fit_one_upper_case_line() {
        let shipped = "\"display_action\": \"UPDATE YOUR WEB BROWSER\"";
        for bad in [
            "UPDATE YOUR WEB BROWSER AND RESTART IT",
            "Update your web browser",
            "",
        ] {
            let text =
                SHIPPED_ACTIONS.replacen(shipped, &format!("\"display_action\": \"{bad}\""), 1);
            assert!(ConsumerActions::from_json(&text).is_err(), "{bad:?}");
        }
        let browser =
            library().categorize("msrc", "Chromium: CVE-2026-1531 Use after free in ANGLE");
        assert_eq!(
            browser.and_then(|a| a.display_action).as_deref(),
            Some("UPDATE YOUR WEB BROWSER")
        );
    }
}
