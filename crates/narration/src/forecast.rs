//! The forecast lexicon (`production/narration/forecast-lexicon.json`): the
//! reviewed build-time rule that turns typed, published levels into weather
//! words and sky icons (docs/08 "Forecast voice").
//!
//! The file holds the phrasing; this module holds the policy it is checked
//! against, so a reviewed edit can change a phrase but not loosen a rule:
//! - each CICM level and evidence type has a ceiling class, and an entry
//!   whose class is stronger than its ceiling is rejected. Unknown and
//!   clearing are not on the strength ladder: only unknown says unknown,
//!   only recovery says clearing, and neither says anything else;
//! - each class owns its reserved words ("storm", "warning", "watch", ...),
//!   and a phrase may use only the words of its own class or of a weaker
//!   ordinary class, so a strong word never airs without its level;
//! - words that state safety or global reach ("clear", "safe", "global")
//!   are never allowed: unknown stays unknown and every storm is scoped;
//! - every level phrase names its `{scope}` and every evidence phrase its
//!   subject, so no phrase can describe the whole internet;
//! - a catalog template whose own text uses a weather word must be bound to
//!   a class here, and is checked like a phrase (`check_catalog`).

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use station_contracts::publication::{CurrentCondition, Scope, ThreatOutlook, UnknownReason};

use crate::catalog::Template;

pub const FORECAST_LEXICON_PATH: &str = "production/narration/forecast-lexicon.json";
/// The reviewed file as built into this binary.
pub const SHIPPED_FORECAST_LEXICON: &str =
    include_str!("../../../production/narration/forecast-lexicon.json");

/// A phrase class: what a weather word may claim, and the sky drawn for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkyClass {
    /// Not enough current evidence: "visibility poor".
    Unknown,
    /// No new reports, or no widespread harm established.
    Calm,
    /// Same-event evidence of recovery.
    Clearing,
    /// Published research or advisories: "a disturbance on the horizon".
    Disturbance,
    /// Observed, scoped incidents.
    Showers,
    Watch,
    Warning,
    /// Severe, only where the severe evidence gate is met.
    Storm,
}

impl SkyClass {
    pub const ALL: [SkyClass; 8] = [
        SkyClass::Unknown,
        SkyClass::Calm,
        SkyClass::Clearing,
        SkyClass::Disturbance,
        SkyClass::Showers,
        SkyClass::Watch,
        SkyClass::Warning,
        SkyClass::Storm,
    ];

    /// Strength for choosing the strongest of several facts. Unknown is the
    /// weakest so that any known fact outranks it; clearing ranks with calm.
    #[must_use]
    pub fn rank(self) -> u8 {
        match self {
            SkyClass::Unknown => 0,
            SkyClass::Calm | SkyClass::Clearing => 1,
            SkyClass::Disturbance => 2,
            SkyClass::Showers => 3,
            SkyClass::Watch => 4,
            SkyClass::Warning => 5,
            SkyClass::Storm => 6,
        }
    }

    /// Unknown and clearing state a kind of evidence, not a strength.
    fn special(self) -> bool {
        matches!(self, SkyClass::Unknown | SkyClass::Clearing)
    }

    /// Whether a phrase of this class may use a word reserved for `word`.
    fn may_use(self, word: SkyClass) -> bool {
        if self.special() || word.special() {
            self == word
        } else {
            word.rank() <= self.rank()
        }
    }

    fn reserved(self) -> &'static [&'static str] {
        match self {
            SkyClass::Unknown => &["visibility", "fog", "foggy", "hazy"],
            SkyClass::Calm => &["calm", "quiet"],
            SkyClass::Clearing => &["clearing", "improving"],
            SkyClass::Disturbance => &["disturbance", "disturbances", "unsettled"],
            SkyClass::Showers => &["scattered", "isolated", "showers"],
            SkyClass::Watch => &["watch"],
            SkyClass::Warning => &["warning", "warnings"],
            SkyClass::Storm => &["storm", "storms", "stormy", "severe"],
        }
    }
}

/// How an audience scope is named in a phrase ("a cyber watch for
/// enterprise organizations").
#[must_use]
pub fn audience(scope: Scope) -> &'static str {
    match scope {
        Scope::Consumer => "consumers",
        Scope::Enterprise => "enterprise organizations",
        Scope::Developer => "developers",
        Scope::CriticalInfrastructure => "critical infrastructure",
        Scope::InternetInfrastructure => "internet infrastructure",
        Scope::EmergingTechnology => "emerging technology",
    }
}

/// Words no phrase may use: no evidence establishes safety, and no
/// condition is global (03 "No global storm index").
const BANNED: &[&str] = &[
    "clear",
    "sunny",
    "fair",
    "safe",
    "global",
    "globally",
    "worldwide",
    "everywhere",
    "hurricane",
    "tornado",
    "emergency",
    "catastrophic",
];

/// Ceiling per current-conditions key. `localized_incident_one` is the
/// single-event wording of `localized_incident`.
const CURRENT: [(&str, SkyClass); 7] = [
    ("unknown", SkyClass::Unknown),
    ("no_new_reports", SkyClass::Calm),
    ("no_widespread_harm_established", SkyClass::Calm),
    ("localized_incident", SkyClass::Showers),
    ("localized_incident_one", SkyClass::Showers),
    ("severe_observed", SkyClass::Storm),
    ("recovering", SkyClass::Clearing),
];

/// Every reason a scope can be unknown, the most specific first: the order
/// reasons are said in. Each is said in the unknown class only, with its
/// scope.
pub const UNKNOWN_ORDER: [UnknownReason; 5] = [
    UnknownReason::IncidentUnconfirmed,
    UnknownReason::Conflict,
    UnknownReason::NotMonitored,
    UnknownReason::Stale,
    UnknownReason::NoCoverage,
];

const OUTLOOK: [(&str, SkyClass); 5] = [
    ("unknown", SkyClass::Unknown),
    ("research_advisory", SkyClass::Disturbance),
    ("watch", SkyClass::Watch),
    ("scoped_warning", SkyClass::Warning),
    ("severe_threat_warning", SkyClass::Storm),
];

/// A kind of typed evidence a forecast page or the ticker phrases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// A CISA KEV listing: catalogued exploitation, a watch (docs/08).
    KevAdded,
    /// KEV's known ransomware campaign use.
    RansomwareUse,
    /// A FIRST EPSS 30-day exploitation probability.
    Epss,
    /// A published remediation deadline.
    DeadlineDue,
    /// A provider incident stating no outage of any component: the
    /// provider's own statement, which sets no condition (docs/08
    /// "Provider incidents").
    ProviderReported,
    ProviderDisruption,
    ProviderRecovering,
    ProviderResolved,
    /// KEV additions this week against last week.
    TrendRising,
    TrendEasing,
    TrendSteady,
}

impl Evidence {
    pub const ALL: [Evidence; 11] = [
        Evidence::KevAdded,
        Evidence::RansomwareUse,
        Evidence::Epss,
        Evidence::DeadlineDue,
        Evidence::ProviderReported,
        Evidence::ProviderDisruption,
        Evidence::ProviderRecovering,
        Evidence::ProviderResolved,
        Evidence::TrendRising,
        Evidence::TrendEasing,
        Evidence::TrendSteady,
    ];

    fn ceiling(self) -> SkyClass {
        match self {
            Evidence::KevAdded | Evidence::RansomwareUse | Evidence::DeadlineDue => SkyClass::Watch,
            Evidence::Epss | Evidence::TrendRising => SkyClass::Disturbance,
            Evidence::ProviderDisruption => SkyClass::Showers,
            Evidence::ProviderRecovering | Evidence::ProviderResolved => SkyClass::Clearing,
            Evidence::ProviderReported | Evidence::TrendEasing | Evidence::TrendSteady => {
                SkyClass::Calm
            }
        }
    }

    /// The slots the phrase must use, exactly.
    fn slots(self) -> &'static [&'static str] {
        match self {
            Evidence::Epss => &["percent", "subject"],
            Evidence::ProviderReported => &["statement", "subject"],
            // A comparison carries both counts (02 "report counts").
            Evidence::TrendRising | Evidence::TrendEasing => &["count", "previous"],
            Evidence::TrendSteady => &["count"],
            _ => &["subject"],
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LexiconFile {
    version: u32,
    rule_id: String,
    #[serde(rename = "note")]
    _note: String,
    classes: BTreeMap<SkyClass, SkyStyle>,
    current: BTreeMap<String, Phrase>,
    outlook: BTreeMap<String, Phrase>,
    evidence: BTreeMap<Evidence, Phrase>,
    unknown_reasons: HashMap<UnknownReason, ReasonFile>,
    catalog: BTreeMap<String, SkyClass>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReasonFile {
    class: SkyClass,
    phrase: String,
    figure: String,
}

/// An unknown reason: the phrase, and the short figure for a forecast
/// panel ("Sources disagree").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReasonPhrase {
    pub phrase: Phrase,
    pub figure: String,
}

/// How a class is drawn: the condition label and the sky icon asset, with
/// an acquired Mosaic icon to draw until the sky art exists.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkyStyle {
    pub label: String,
    pub sky: String,
    pub fallback_icon: String,
}

/// One phrase and the class it was reviewed as.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phrase {
    pub class: SkyClass,
    pub phrase: String,
}

impl Phrase {
    /// The phrase with each `{name}` replaced by its value.
    #[must_use]
    pub fn fill(&self, values: &[(&str, &str)]) -> String {
        let mut out = self.phrase.clone();
        for (name, value) in values {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct ForecastLexicon {
    pub version: u32,
    pub rule_id: String,
    /// SHA-256 of the file: part of the speech template version.
    pub digest: String,
    styles: BTreeMap<SkyClass, SkyStyle>,
    current: BTreeMap<&'static str, Phrase>,
    outlook: BTreeMap<&'static str, Phrase>,
    evidence: BTreeMap<Evidence, Phrase>,
    unknown_reasons: HashMap<UnknownReason, ReasonPhrase>,
    catalog: BTreeMap<String, SkyClass>,
}

static SHIPPED: LazyLock<ForecastLexicon> = LazyLock::new(|| {
    #[expect(
        clippy::expect_used,
        reason = "The shipped lexicon is compiled in and validated by the forecast_lexicon tests"
    )]
    ForecastLexicon::from_bytes(SHIPPED_FORECAST_LEXICON.as_bytes())
        .expect("shipped forecast lexicon validates")
});

/// Lower-case words of `text`, with `{slot}` references removed.
fn words(text: &str) -> Vec<String> {
    let mut literal = String::new();
    let mut depth = false;
    for c in text.chars() {
        match c {
            '{' => depth = true,
            '}' => depth = false,
            _ if !depth => literal.push(c),
            _ => {}
        }
    }
    literal
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Slot names used in `phrase`, sorted and deduplicated.
fn slots(phrase: &str) -> Vec<String> {
    let mut out: Vec<String> = phrase
        .split('{')
        .skip(1)
        .filter_map(|rest| rest.split_once('}').map(|(name, _)| name.to_string()))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// Problems with `text` said under `class` (`None`: text bound to no
/// class, such as a frame or an unbound template, may use no weather word).
#[must_use]
pub fn word_problems(text: &str, class: Option<SkyClass>) -> Vec<String> {
    let mut problems = Vec::new();
    for word in words(text) {
        if BANNED.contains(&word.as_str()) {
            problems.push(format!("uses `{word}`, which no evidence can support"));
            continue;
        }
        for owner in SkyClass::ALL {
            if owner.reserved().contains(&word.as_str()) && !class.is_some_and(|c| c.may_use(owner))
            {
                problems.push(format!(
                    "uses `{word}`, reserved for {owner:?}, under {}",
                    class.map_or("no class".to_string(), |c| format!("{c:?}"))
                ));
            }
        }
    }
    problems
}

fn within(class: SkyClass, ceiling: SkyClass) -> bool {
    if class.special() || ceiling.special() {
        class == ceiling
    } else {
        class.rank() <= ceiling.rank()
    }
}

fn level_entries(
    what: &str,
    table: &[(&'static str, SkyClass)],
    mut raw: BTreeMap<String, Phrase>,
    errors: &mut Vec<String>,
) -> BTreeMap<&'static str, Phrase> {
    let mut out = BTreeMap::new();
    for (key, ceiling) in table {
        let Some(entry) = raw.remove(*key) else {
            errors.push(format!("{what}.{key}: missing"));
            continue;
        };
        check_entry(
            &format!("{what}.{key}"),
            &entry,
            *ceiling,
            &["scope"],
            errors,
        );
        out.insert(*key, entry);
    }
    for key in raw.keys() {
        errors.push(format!("{what}.{key}: not a level"));
    }
    out
}

fn check_entry(
    name: &str,
    entry: &Phrase,
    ceiling: SkyClass,
    wanted: &[&str],
    errors: &mut Vec<String>,
) {
    if !within(entry.class, ceiling) {
        errors.push(format!(
            "{name}: class {:?} is stronger than or outside the allowed {ceiling:?}",
            entry.class
        ));
    }
    let used = slots(&entry.phrase);
    if used != wanted {
        errors.push(format!("{name}: slots {used:?}, wanted {wanted:?}"));
    }
    if entry.phrase.matches('{').count() != wanted.len() {
        errors.push(format!("{name}: each slot is used once"));
    }
    for p in word_problems(&entry.phrase, Some(entry.class)) {
        errors.push(format!("{name}: {p}"));
    }
}

impl ForecastLexicon {
    /// The lexicon built into this binary.
    #[must_use]
    pub fn builtin() -> &'static ForecastLexicon {
        &SHIPPED
    }

    /// Parse and validate. Every problem is reported.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Vec<String>> {
        let file: LexiconFile =
            serde_json::from_slice(bytes).map_err(|e| vec![format!("forecast lexicon: {e}")])?;
        let mut errors = Vec::new();
        let styles = file.classes;
        for class in SkyClass::ALL {
            let Some(style) = styles.get(&class) else {
                errors.push(format!("classes.{class:?}: missing"));
                continue;
            };
            for p in word_problems(&style.label, Some(class)) {
                errors.push(format!("classes.{class:?}.label: {p}"));
            }
            if !style.sky.starts_with("sky.") || !style.fallback_icon.starts_with("mosaic.") {
                errors.push(format!(
                    "classes.{class:?}: sky must be a sky.* id and fallback_icon a mosaic.* id"
                ));
            }
        }
        let current = level_entries("current", &CURRENT, file.current, &mut errors);
        let outlook = level_entries("outlook", &OUTLOOK, file.outlook, &mut errors);
        let mut evidence = BTreeMap::new();
        for kind in Evidence::ALL {
            let Some(entry) = file.evidence.get(&kind) else {
                errors.push(format!("evidence.{kind:?}: missing"));
                continue;
            };
            let name = format!("evidence.{kind:?}");
            check_entry(&name, entry, kind.ceiling(), kind.slots(), &mut errors);
            evidence.insert(kind, entry.clone());
        }
        let mut raw_reasons = file.unknown_reasons;
        let mut unknown_reasons = HashMap::new();
        for key in UNKNOWN_ORDER {
            let name = format!("unknown_reasons.{key:?}");
            let Some(reason) = raw_reasons.remove(&key) else {
                errors.push(format!("{name}: missing"));
                continue;
            };
            let entry = Phrase {
                class: reason.class,
                phrase: reason.phrase,
            };
            check_entry(&name, &entry, SkyClass::Unknown, &["scope"], &mut errors);
            for p in word_problems(&reason.figure, Some(SkyClass::Unknown)) {
                errors.push(format!("{name}.figure: {p}"));
            }
            unknown_reasons.insert(
                key,
                ReasonPhrase {
                    phrase: entry,
                    figure: reason.figure,
                },
            );
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(ForecastLexicon {
            unknown_reasons,
            version: file.version,
            rule_id: file.rule_id,
            digest: station_contracts::observation::lower_hex(&Sha256::digest(bytes)),
            styles,
            current,
            outlook,
            evidence,
            catalog: file.catalog,
        })
    }

    #[must_use]
    pub fn style(&self, class: SkyClass) -> &SkyStyle {
        &self.styles[&class]
    }

    /// The phrase for a current condition; `single_event` picks the
    /// one-incident wording of a localized incident.
    #[must_use]
    pub fn current(&self, condition: CurrentCondition, single_event: bool) -> &Phrase {
        let key = match condition {
            CurrentCondition::Unknown => "unknown",
            CurrentCondition::NoNewReports => "no_new_reports",
            CurrentCondition::NoWidespreadHarmEstablished => "no_widespread_harm_established",
            CurrentCondition::LocalizedIncident if single_event => "localized_incident_one",
            CurrentCondition::LocalizedIncident => "localized_incident",
            CurrentCondition::SevereObserved => "severe_observed",
            CurrentCondition::Recovering => "recovering",
        };
        &self.current[key]
    }

    /// Why a scope is unknown, said with its reason; `None` when the
    /// publication states no reason (the generic `current.unknown` phrase
    /// applies).
    #[must_use]
    pub fn unknown_reason(&self, reason: Option<UnknownReason>) -> Option<&ReasonPhrase> {
        reason.map(|r| &self.unknown_reasons[&r])
    }

    #[must_use]
    pub fn outlook(&self, outlook: ThreatOutlook) -> &Phrase {
        let key = match outlook {
            ThreatOutlook::Unknown => "unknown",
            ThreatOutlook::ResearchAdvisory => "research_advisory",
            ThreatOutlook::Watch => "watch",
            ThreatOutlook::ScopedWarning => "scoped_warning",
            ThreatOutlook::SevereThreatWarning => "severe_threat_warning",
        };
        &self.outlook[key]
    }

    #[must_use]
    pub fn evidence(&self, kind: Evidence) -> &Phrase {
        &self.evidence[&kind]
    }

    /// The class a catalog template is bound to, if any.
    #[must_use]
    pub fn binding(&self, template_id: &str) -> Option<SkyClass> {
        self.catalog.get(template_id).copied()
    }

    /// Ids bound in the lexicon, for checking them against a catalog.
    pub fn bound_ids(&self) -> impl Iterator<Item = &str> {
        self.catalog.keys().map(String::as_str)
    }

    /// Every catalog template whose own text uses a weather word must be
    /// bound to a class that allows the word.
    pub fn check_catalog<'t>(&self, templates: impl Iterator<Item = &'t Template>) -> Vec<String> {
        templates
            .flat_map(|t| {
                word_problems(&t.text, self.binding(&t.id))
                    .into_iter()
                    .map(move |p| format!("{}: {p} (forecast lexicon)", t.id))
            })
            .collect()
    }
}
