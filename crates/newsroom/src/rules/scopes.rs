//! The reviewed audience tables: which audiences a provider incident, a
//! measured outage, a vulnerable product and an advisory concern. Part of
//! the ruleset (`RULESET_VERSION`): a change here changes what airs.

use station_contracts::publication::Scope;
use station_contracts::publication::Scope::{
    Consumer, CriticalInfrastructure, Developer, EmergingTechnology, Enterprise,
    InternetInfrastructure,
};

/// Status provider (registry source id) -> audiences every one of its
/// incidents concerns. A provider appears under `Consumer` only if the
/// public uses it directly.
const STATUS_PROVIDER_SCOPES: &[(&str, &[Scope])] = &[
    // CDN / edge networks: carry other organisations' traffic.
    ("cloudflare_status", &[InternetInfrastructure, Enterprise]),
    ("fastly", &[InternetInfrastructure, Enterprise]),
    // Hyperscale clouds: hosting for businesses and for developer workloads.
    ("gcp", &[InternetInfrastructure, Enterprise, Developer]),
    ("aws", &[InternetInfrastructure, Enterprise, Developer]),
    ("azure", &[InternetInfrastructure, Enterprise, Developer]),
    // Source hosting and CI used by engineering teams.
    ("github_status", &[Developer, Enterprise]),
    // Package registry: build and install pipelines.
    ("npm", &[Developer]),
    // Work-tracking and collaboration suite.
    ("atlassian_status", &[Enterprise, Developer]),
    // Workforce identity provider.
    ("okta", &[Enterprise]),
    // Payments: businesses integrate it, shoppers meet it at checkout, so it
    // is the one consumer-facing provider in the current registry.
    ("stripe", &[Enterprise, Consumer]),
    // AI model provider (Claude apps and API), a station addition: the one
    // emerging-technology status page whose incidents state component
    // status (docs/08 "Unmonitored audiences"). Emerging technology only:
    // to enterprises and developers it is one vendor among many.
    ("anthropic_status", &[EmergingTechnology]),
    // Siemens' industrial software cloud (Xcelerator, Insights Hub), a
    // station addition: its design and lifecycle tools serve industrial
    // enterprises; its operations services reach critical infrastructure
    // through `STATUS_COMPONENT_SCOPES` (docs/08 "Audience evidence").
    ("siemens_cloud", &[Enterprise]),
];

/// Any other status provider: the baseline mapping.
const STATUS_DEFAULT_SCOPES: &[Scope] = &[InternetInfrastructure, Enterprise];

/// Provider-specific components (phrases, see [`has_phrase`]) that add an
/// audience to an incident naming them. A provider listed here also covers
/// that audience: its fresh page joins the audience's required-source set.
const STATUS_COMPONENT_SCOPES: &[(&str, Scope, &[&str])] = &[(
    // Insights Hub (formerly MindSphere), MindConnect and the machine and
    // energy services run plant and grid operations; the CAD, PLM and parts
    // portals on the same page do not.
    "siemens_cloud",
    CriticalInfrastructure,
    &[
        "insights hub",
        "mindconnect",
        "manage mymachines",
        "energy manager",
        "performance insight",
        "analyze myperformance",
        "asset manager",
        "operator cockpit",
        "remote services",
        "iot and storage services",
        "integrated data lake",
        "factory automation",
        "motion control",
        "opcenter",
    ],
)];

/// AI products a provider names as an affected component, on any status
/// page (GitHub Copilot, Cloudflare Workers AI, Google's Vertex AI and
/// Gemini): such an incident concerns emerging technology as well. The
/// providers do not join that audience's required set, since one product
/// on a page does not speak for the audience's current conditions.
const AI_COMPONENTS: &[&str] = &[
    "copilot",
    "workers ai",
    "ai gateway",
    "vertex ai",
    "gemini",
    "openai",
    "bedrock",
    "claude",
    "rovo",
];

/// Whether `phrase` (lower-case words) occurs in `text` as whole words,
/// case-insensitively: "workers ai" in "Workers AI", never "ai" in "Mail".
pub(crate) fn has_phrase(text: &str, phrase: &str) -> bool {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    let wanted: Vec<&str> = phrase.split(' ').collect();
    words
        .windows(wanted.len())
        .any(|w| w.iter().zip(&wanted).all(|(a, b)| a == b))
}

fn provider_scopes(source_id: &str) -> &'static [Scope] {
    STATUS_PROVIDER_SCOPES
        .iter()
        .find(|(id, _)| *id == source_id)
        .map_or(STATUS_DEFAULT_SCOPES, |(_, s)| *s)
}

/// The audiences a provider's page can speak for: its own and those its
/// listed components reach (`assess::monitors`).
pub fn status_coverage_scopes(source_id: &str) -> Vec<Scope> {
    let mut out = provider_scopes(source_id).to_vec();
    for (id, scope, _) in STATUS_COMPONENT_SCOPES {
        if *id == source_id && !out.contains(scope) {
            out.push(*scope);
        }
    }
    out
}

/// The audiences one incident concerns: the provider's, plus those its
/// affected components reach.
pub fn incident_scopes(source_id: &str, components: &[String]) -> Vec<Scope> {
    let mut out = provider_scopes(source_id).to_vec();
    let mut add = |scope: Scope, phrases: &[&str]| {
        if !out.contains(&scope)
            && components
                .iter()
                .any(|c| phrases.iter().any(|p| has_phrase(c, p)))
        {
            out.push(scope);
        }
    };
    for (id, scope, phrases) in STATUS_COMPONENT_SCOPES {
        if *id == source_id {
            add(*scope, phrases);
        }
    }
    add(EmergingTechnology, AI_COMPONENTS);
    out
}

/// Measured connectivity outage (entity type) -> audiences.
pub fn outage_scopes(entity_type: &str) -> &'static [Scope] {
    match entity_type {
        // Loss of connectivity for a whole geography reaches the public and
        // the businesses there as well as the network itself.
        "country" | "region" => &[InternetInfrastructure, Consumer, Enterprise],
        // One network (ASN): who depends on it is not known, so only the
        // network layer is asserted.
        _ => &[InternetInfrastructure],
    }
}

/// Whether a status provider's adapter states a phase and each affected
/// component's status, so its incidents can establish observed harm: only
/// such a provider belongs to an audience's required-source set (docs/08
/// "No new reports"). The status feeds (RSS, Atom) and Google Cloud state
/// no component status.
pub fn reports_component_status(adapter: &str) -> bool {
    adapter == "statuspage"
}

/// Vendor name (exact match after lower-casing and trimming) -> additional
/// audiences for a vulnerability. Every vulnerability is relevant to
/// `Enterprise`; this table only adds scopes. Unknown vendors add nothing.
/// Names are as the KEV catalog and CVE records spell them ("Rockwell",
/// "Meta Platforms", "Ray-Project").
const VENDOR_SCOPES: &[(Scope, &[&str])] = &[
    // Devices and software the public runs directly.
    (
        Consumer,
        &[
            "apple",
            "google",
            "mozilla",
            "samsung",
            "whatsapp",
            "meta platforms",
            "android",
            "d-link",
            "tp-link",
            "netgear",
        ],
    ),
    // Build, source-control and delivery tooling.
    (
        Developer,
        &[
            "gitlab",
            "github",
            "jetbrains",
            "jenkins",
            "atlassian",
            "docker",
            "kubernetes",
            "npm",
            "sonatype",
            "jfrog",
        ],
    ),
    // Industrial control and operational technology vendors.
    (
        CriticalInfrastructure,
        &[
            "siemens",
            "schneider electric",
            "rockwell",
            "rockwell automation",
            "mitsubishi electric",
            "abb",
            "honeywell",
            "moxa",
            "advantech",
            "delta electronics",
            "omron",
            "unitronics",
            "yokogawa",
            "emerson",
            "aveva",
            "ge vernova",
            "hitachi energy",
            "phoenix contact",
            "wago",
            "beckhoff",
            "iconics",
            "inductive automation",
            "schweitzer engineering laboratories",
            "johnson controls",
            "tridium",
            "red lion",
            "fuji electric",
        ],
    ),
    // Network edge, routing, VPN and DNS equipment.
    (
        InternetInfrastructure,
        &[
            "cisco",
            "juniper",
            "juniper networks",
            "fortinet",
            "palo alto networks",
            "f5",
            "citrix",
            "ivanti",
            "sonicwall",
            "mikrotik",
            "arista",
            "isc",
            "zyxel",
            "check point",
            "barracuda networks",
        ],
    ),
    // AI platforms, accelerators and the open-source AI application and
    // model-serving projects the KEV catalog lists.
    (
        EmergingTechnology,
        &[
            "openai",
            "anthropic",
            "nvidia",
            "hugging face",
            "langchain",
            "langflow",
            "mlflow",
            "ray-project",
            "anyscale",
            "ollama",
            "gradio",
            "vllm",
            "comfyui",
            "open webui",
        ],
    ),
];

pub fn vendor_scopes(vendor: &str) -> Vec<Scope> {
    let v = vendor.trim().to_lowercase();
    let mut out = vec![Enterprise];
    for (scope, vendors) in VENDOR_SCOPES {
        if vendors.contains(&v.as_str()) && !out.contains(scope) {
            out.push(*scope);
        }
    }
    out
}

/// Products (exact name, lower-cased) the public runs whatever their
/// vendor's other lines: Microsoft's and Meta's.
const CONSUMER_PRODUCTS: &[&str] = &["windows", "whatsapp", "office", "outlook", "edge"];

/// Words in a product name that make it an AI product ("F5 AI Guardrails
/// and Red Team", "IBM Langflow", "GitHub Copilot"), whoever the vendor.
const AI_PRODUCT_WORDS: &[&str] = &[
    "ai",
    "llm",
    "gpt",
    "copilot",
    "gemini",
    "langflow",
    "langchain",
    "mlflow",
    "ollama",
    "machine learning",
];

/// The audiences of a vulnerable product: its vendor's ([`vendor_scopes`]),
/// plus consumers for a product the public runs and emerging technology
/// for an AI product.
pub fn product_scopes(vendor: &str, product: &str) -> Vec<Scope> {
    let mut out = vendor_scopes(vendor);
    let name = product.trim().to_lowercase();
    if CONSUMER_PRODUCTS.contains(&name.as_str()) && !out.contains(&Consumer) {
        out.push(Consumer);
    }
    if AI_PRODUCT_WORDS.iter().any(|w| has_phrase(product, w)) && !out.contains(&EmergingTechnology)
    {
        out.push(EmergingTechnology);
    }
    out
}

/// Where CISA files its industrial control system advisories (ICSA) and
/// its medical device ones (ICSMA) on its site: CISA's own classification
/// of the advisory, published in the feed item's link.
const CISA_ICS_PATHS: [&str; 2] = [
    "https://www.cisa.gov/news-events/ics-advisories/",
    "https://www.cisa.gov/news-events/ics-medical-advisories/",
];

/// Advisory issuer (registry source id) and the advisory's link ->
/// audiences, for the research-advisory level of the threat outlook only.
pub fn advisory_scopes(source_id: &str, url: Option<&str>) -> &'static [Scope] {
    match source_id {
        // CISA's industrial control system advisories address the
        // operators of those systems (docs/08 "Unmonitored audiences").
        "cisa" if url.is_some_and(|u| CISA_ICS_PATHS.iter().any(|p| u.starts_with(p))) => {
            &[CriticalInfrastructure, Enterprise]
        }
        // Industrial product CERT.
        "siemens" => &[CriticalInfrastructure, Enterprise],
        // Desktop and server platform vendor.
        "msrc" => &[Enterprise, Consumer],
        // Server and developer distribution.
        "ubuntu" => &[Enterprise, Developer],
        // Package ecosystems.
        "github_advisories" | "osv" => &[Developer],
        // National CERTs and everything else: organisational defenders.
        _ => &[Enterprise],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cisa_ics_advisory_reaches_critical_infrastructure_and_an_alert_does_not() {
        // Live links of 10 December 2026.
        let ics = "https://www.cisa.gov/news-events/ics-advisories/icsa-26-344-04";
        let medical = "https://www.cisa.gov/news-events/ics-medical-advisories/icsma-26-344-01";
        let alert = "https://www.cisa.gov/news-events/alerts/2026/12/10/cisa-adds-four-known-exploited-vulnerabilities-catalog";
        for url in [ics, medical] {
            assert!(advisory_scopes("cisa", Some(url)).contains(&CriticalInfrastructure));
        }
        assert!(!advisory_scopes("cisa", Some(alert)).contains(&CriticalInfrastructure));
        assert!(!advisory_scopes("cisa", None).contains(&CriticalInfrastructure));
        // The path is CISA's, not another issuer's copy of it.
        assert!(!advisory_scopes("cert_eu", Some(ics)).contains(&CriticalInfrastructure));
    }

    #[test]
    fn an_ai_product_concerns_emerging_technology_whoever_its_vendor() {
        // KEV entries of 9 December 2026 and earlier.
        let guardrails = product_scopes("F5", "AI Guardrails and Red Team");
        assert!(guardrails.contains(&EmergingTechnology));
        assert!(
            guardrails.contains(&InternetInfrastructure),
            "F5 stays edge equipment"
        );
        assert!(product_scopes("IBM", "Langflow").contains(&EmergingTechnology));
        assert!(product_scopes("Ray-Project", "Ray").contains(&EmergingTechnology));
        // "AI" only as a whole word.
        assert!(!product_scopes("Exim", "Mail Transfer Agent (MTA)").contains(&EmergingTechnology));
        assert!(!product_scopes("Microsoft", "Exchange Server").contains(&EmergingTechnology));
    }

    #[test]
    fn products_the_public_runs_concern_consumers() {
        assert!(product_scopes("Meta Platforms", "WhatsApp").contains(&Consumer));
        assert!(product_scopes("Microsoft", "Windows").contains(&Consumer));
        assert!(!product_scopes("Microsoft", "Exchange Server").contains(&Consumer));
        assert!(product_scopes("Rockwell", "FactoryTalk").contains(&CriticalInfrastructure));
    }

    #[test]
    fn an_incident_reaches_the_audiences_of_its_components() {
        let named = |c: &[&str]| c.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        // Live Siemens Service components of 10 December 2026.
        let ops = incident_scopes("siemens_cloud", &named(&["Insights Hub OEE"]));
        assert!(ops.contains(&CriticalInfrastructure));
        let parts = incident_scopes("siemens_cloud", &named(&["PartQuest Portal"]));
        assert_eq!(
            parts,
            [Enterprise],
            "a parts portal is not plant operations"
        );
        // AI products on any page; the provider's own audiences stay.
        let copilot = incident_scopes("github_status", &named(&["Copilot"]));
        assert!(copilot.contains(&EmergingTechnology) && copilot.contains(&Developer));
        let gemini = incident_scopes("gcp", &named(&["Vertex Gemini API"]));
        assert!(gemini.contains(&EmergingTechnology));
        assert!(
            !incident_scopes("github_status", &named(&["Actions"])).contains(&EmergingTechnology)
        );
        // Coverage: Siemens' page speaks for critical infrastructure, an AI
        // component alone does not make GitHub an AI monitor.
        assert!(status_coverage_scopes("siemens_cloud").contains(&CriticalInfrastructure));
        assert!(!status_coverage_scopes("github_status").contains(&EmergingTechnology));
    }
}
