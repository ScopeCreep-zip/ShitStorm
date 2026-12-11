//! Text-led items: official advisories, the consumer advice they carry, and
//! news headlines. Each has its spoken text and an optional screen form.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdvisoryItem {
    pub advisory_id: String,
    pub title: String,
    pub cve_ids: Vec<String>,
    pub published_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
    /// Set when the advisory matches a reviewed consumer category; only such
    /// advisories feed the consumer product.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer: Option<ConsumerAdvice>,
    /// The screen form of the title: issuer and identifiers, upper case,
    /// `\n` between lines of at most 32 characters, at most four. Set by
    /// the products compiler from typed fields; the title stays the spoken
    /// form. `None` when the typed form does not fit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
}

/// A reviewed consumer category and the action the station gives for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConsumerAdvice {
    pub category: String,
    pub action: String,
    /// The library's reviewed one-line screen form of the action, at most
    /// 32 characters ("UPDATE YOUR BROWSER").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_action: Option<String>,
    /// The product the advisory names, as the station says it: the model
    /// its title gives ("SDMC NME5410_MESH router") or the one product the
    /// category covers ("Adobe Acrobat Reader"); `None` when the advisory
    /// names neither, and the page names the category.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
}

/// A news desk headline in the legacy page shape: the brief's headline
/// claim text, so no publisher sentence airs. Kept until pages bind to
/// `Views::briefs`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewsItem {
    pub story_id: String,
    pub title: String,
    pub cve_ids: Vec<String>,
    pub published_unix: Option<i64>,
    pub credit_ids: Vec<String>,
    #[serde(default)]
    pub overflow_credit_ids: Vec<String>,
    /// The hedge rule's unconfirmed clause, said once per page (caveat line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unconfirmed: Option<String>,
    /// The screen form of the headline, as for `AdvisoryItem::display`:
    /// the headline whole, or the facts of its CVE's card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// The screen kicker over it: up to two outlets by name and the date,
    /// at most two lines ("THE HACKER NEWS AND\nBLEEPINGCOMPUTER · 10
    /// DEC"). Set with `display`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicker: Option<String>,
    /// The vendor and product of the card the screen form shows, so the
    /// narration names what the story is about. Set with `display`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product: Option<String>,
}
