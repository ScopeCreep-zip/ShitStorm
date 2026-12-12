# PacketWeather scoring model trace

Read-only trace, 2026-12-10, of the working tree on branch `v021-migration` (uncommitted edits included). No repo file other than this report was changed. `cargo test -p station-newsroom --test impact` was run once and passed (3 tests); nothing is left running.

**Reference conventions.**
- `03:n`, `02:n` and `research.md:n` are lines of `design/PacketWeather-v0.21/`.
- `v0.12 13:n` and similar are lines of the earlier packages unpacked at `scratchpad/zips/`. They are cited for intent only.
- Code paths are relative to the repo root.
- `docs/08:n` is `docs/08-runtime-layout.md`.
- The coordinator's `reports/PacketWeather design intent.md` cites v0.21 02 at lines 108, 125, 153, 157 and 182–190. In the unpacked file those passages are at **02:95, 02:112, 02:140, 02:144 and 02:169–177**. This report uses the file's actual line numbers.

---

## Part A. What the spec intends

### A1. 03-impact.md (CICM)

- **Five independent outputs, no scalar index (03:3, 03:7–13).**
  - Current conditions: realized consequences, "absence of evidence is not safety".
  - Threat outlook: needs qualified exposure, capability and threat; "research alone does not establish practical exploitation".
  - Action urgency: dated authoritative guidance, applicability and deadline. It must "distinguish recommendations from mandatory obligations".
  - Strategic significance: attributed, potential and realized kept separate, "no inference from actor identity alone".
  - Media outlook: "never a severity input".
  - Potential severity is an attribute of the outlook, not a sixth output (03:15).
  - Every label carries audience, scope, timestamp, uncertainty and evidence (03:15).
- **Blast radius (03:19–21).** Ten dimensions, each with potential and realized lists. Each value carries unit, bounds, denominator, scope, evidence, validity and confidence, and "Null is unknown". Do not sum them, do not treat popularity as exposure, and do not equate compromised with impacted. Potential dependency is not realized propagation.
- **Preparedness (03:25).** A recommendation record carries issuer, reference, timestamp, affected population, exact action, deadline, obligation type (recommendation / policy / requirement / unknown), validity and supersession. It "cannot change observed conditions". A credible hazard with uncertain feasibility gives a watch, never an assertion of exploitation. Stale or incomplete required evidence gives unknown.
- **Predicates (03:27, 03:33).**
  - Derived by versioned deterministic rules, "not accepted from publisher booleans".
  - "Complete coverage requires a defined required-source set; explicit no-broad-harm review does not prove safety."
  - Observed harm needs affirmative scope-specific consequences. Recovery needs same-event evidence.
  - Hazard, research, confirmed activity and official warning are distinct. Exposure and feasibility are established separately.
  - Every predicate expires. Conflicts block only the affected axis.
- **Rule table (03:35–41).** First eligible rule wins (policy `decision_order`, `impact-policy.json:57–75`). Preparedness is the "highest applicable current guidance urgency; no change to either weather axis". Strategic "does not alter weather".
- **Projection and aggregation (03:43).** Severe labels are projected down to scoped labels. Incidents are grouped by event and audience. Active events are ordered independently, recovery of one does not erase another, unknown coverage is shown separately, and there is no global storm index.
- **Severity grade (03:31).** Effects map to qualitative grades. Only technical, human, functional, physical and economic classes can be severe. "CVSS, KEV, EPSS, package popularity and news counts never substitute for demonstrated consequences."
- **Calibration status (03:47, 03:53–55).** The 17 cases are "review-annotated engineering fixtures, not a reconstruction of archived historical observations". There are no thresholds and no calibration claims. Public launch may use attributed facts and official advisories "without a derived severe-weather label".

### A2. 02-intelligence.md (the parts that bear on scoring)

- **02:82.** Authority per evidence type:
  - "Official vendor guidance establishes affected-version statements"
  - "KEV establishes catalogued exploitation"
  - "provider status establishes provider-reported outage"
  - "journalism is attributed reporting"
  - "Missing fields are unknown."
- **02:83.** "Do not equate media volume, CVSS, EPSS or dependency reach with realized harm."
- **02:14.** "For official advisory feeds, a title does not qualify as confirmed exploitation … Discovery-only until an approved evidence adapter or review supplies structured claims."
- **02:95.** "Surface verified provider incident statements as attributed facts." Urgent bulletin admission is controlled separately.
- **02:112.** "Every derived CICM assessment must identify PacketWeather, policy version, scope, assessment time and supporting claims. An attribution must never imply that the provider endorses our assessment."
- **02:140–149.** Claim authority:
  - KEV: "Catalog addition is not exploitation start time".
  - EPSS: "Model version and effective date".
  - CVSS: "Preserve vector and version".
  - Service disruption: "Provider claims are attributed; scope not inferred" (02:144).
- **02:159.** Choose at most two credits per claim, ranked by authority, proximity, time and id.
- **02:163.** Source selection "cannot override CICM evidence gates".
- **02:167.** "Derived CICM statements include explicit station attribution."
- **02:171.** The spoken pattern for conditions, outlook and Security on the 8s is "PacketWeather's assessment, based on observations from…".
- **02:181.** Cryptography example: "Do not … attribute our watch to either source."

### A3. Machine-readable contracts

- **`intelligence/impact-policy.json`** (identical to the design copy). Six scopes (:4–11). Output vocabularies (:12–31). Ten dimensions (:33–44). `public_severe_labels_enabled: false` (:45). `numeric_thresholds: null` (:48). `decision_order` (:57–75). `consequence_dimensions` (:77–83). `preview_severe` (:84–88). `aggregate` (:89). `effect_classes` (:90–160).
- **`intelligence/evidence-rules.json`.** The station copy differs from the design only at :8 (the outage source list adds azure, okta, stripe and fastly; docs/08 C13).
  - :3: "No free-text phrase or NLP prediction may set a CICM predicate."
  - `kev`: may set `credible_hazard`; must not set `confirmed_activity`, `observed_harm`, `coverage_complete`, `qualified_exposure` or `practical_feasibility`; fresh 24 h (:5).
  - `epss`: may set nothing; fresh 48 h (:6).
  - `vulnerability` (cve, nvd, osv, github_advisories): may set nothing; fresh 72 h (:7).
  - `outage`: may set nothing; fresh 1 h; "Incident state alone does not establish impact. Require separately structured measured consequences or reviewed evidence" (:8).
  - `news`, `traffic`, `dependency`, `media`: may set nothing (:9–12).
  - Reviewed evidence must come from a "separate authorized editorial import". It needs source URL, claim ID, scope, consequence class, interval, phase, confidence and reviewer identity (:14).
- **`intelligence/provenance-policy.json`.** `selection_order` (:4–9). `max_display_credits` 2 (:10). `derived_attribution` "PacketWeather CICM" (:13). `authority_domains` (:14–57).
- **`intelligence/source-registry.json`.** It has **no scope or audience field**: 48 entries, each with a `role`. Scope comes only from code tables (Part C). All entries are `live_enabled: false`. The pod enables 40 through `nix/pod.nix:29–70` (radar, aws, ripe, nvd, osv, deps, guardian and gdelt are not among them).
- **`contracts/impact-vector.schema.json`.**
  - Required fields: version, event_id, scope, region_id, as_of, conflicts (4 booleans), predicates, dimensions, qualified_exposure, practical_feasibility, preparedness, strategic.
  - Eight predicates are each null or `{evidence_ids, known_at, valid_until}` (:65–375). Exposure and feasibility are top-level `{value: established|not_established|unknown, …}`, not predicates.
  - `preparedness[]` requires claim_id, issuer_id, scope, action, obligation, urgency (routine / accelerated / immediate / unknown), deadline, known_at, valid_until and evidence_ids (:3938–3991).

### A4. tools/impact_model.py (offline reference, 79 lines)

- `assess()` (:10–72):
  - Evidence is active iff `known ≤ t`, `start ≤ t < end`, and evidence ids are non-empty (:13–19).
  - Severity is the highest grade among active consequence-dimension effects at high or moderate confidence; severe needs high confidence (:35–40).
  - The current chain runs :44–50 and the outlook chain :51–57.
  - Urgency and strategic are the highest values among in-scope active records (:58–63).
  - The public projection maps severe to scoped (:64–65).
- `order_scope()` (:74–79) sorts by current rank, then outlook rank, then id. Coverage is complete only if every event's is. `global_weather: None`.

### A5. Fixtures

`fixtures/historical/impact-cases.json` holds 17 cases, with status "qualitative engineering fixtures; not historical replay, measurements, or public evidence". `fixtures/expected/impact-results.json` holds the reference output. Highlights:

- Log4Shell and MOVEit are the only `severe_threat_warning` (projected to `scoped_warning`).
- CrowdStrike, WannaCry, Equifax, Stuxnet and Industroyer-2016 are `severe_observed` (projected to `localized_incident`).
- Crypto-lattice is `no_widespread_harm_established` / `research_advisory`.
- Routine-patch-cycle is `no_new_reports` / unknown, with urgency `routine`.
- Stale-data is unknown on every output.
- Recovery-of-one-incident is `recovering`.

### A6. research.md

- **research.md has no sections on NCISS, NCSC categorisation, EuRepoC, SSVC or EPSS.** They appear only as reference links at research.md:67: "These inform the design; CICM is not equivalent to their scoring systems." The substantive treatment of SSVC, EPSS, CVSS and KEV is in v0.12 13:13–17:
  - CVSS: "preserve vector and issuer", not "installed base or observed casualties".
  - EPSS: "dated per-CVE 30-day exploitation probability", not "likelihood of harm to a given population".
  - SSVC: "auditable contextual decision trees", not a "universal numeric risk score".
  - KEV: "evidence of exploitation and catalog entry date", not "current scale, onset, or continuing exploitation".
- **Cryptography calibration case (research.md:32–47).** Four separate products: research advisory; elevated watch; "No widespread harm established in reviewed evidence; coverage limits visible"; accelerated migration "using authoritative guidance". The companies' 2027 target "is their stated schedule, not a universal deadline". "Do not infer safety from the absence of public evidence."
- **Historical corpus (research.md:48–66).** These are "proposed replay annotation (not validated result)".

### A7. Earlier-zip intent that explains v0.21 rules

| v0.21 rule | Earlier passage that explains it |
|---|---|
| Provider status sets no predicate; "scope not inferred" (evidence-rules :8, 02:144) | v0.12 13:40 "Provider status confirms its own disruption, not cause or downstream victims." v0.12 19:39 (same row as 02:144). v0.12 12:89 "For a provider outage, immediately surface an attributed report if provider explicitly confirms it." In other words: an attributed fact, not an audience label. |
| `coverage_complete` needs a "defined required-source set" (03:33) | v0.12 13:50 "If no qualifying events and monitored coverage is current, use no new reports; otherwise unknown." v0.14 03:36 "Fresh coverage-qualified monitoring, no eligible new reports; not a claim of safety." v0.12 13:63 copy constraint: "no new reports in monitored sources; not safe". v0.12 13:34 "Sufficient means required evidence supports the specific claim." |
| KEV may set only `credible_hazard` | v0.12 13:16 (above). v0.12 13:56 "Current exploitation requires current evidence beyond catalog inclusion." |
| EPSS sets nothing | v0.12 13:14. v0.12 13:49 "High EPSS may inform context but is not by itself an indicator of current exploitation." v0.12 04:38 "report selected CVE probability and model date … show missing scores as unknown." v0.12 19:37 "Model version and effective date." |
| Recommendation and obligation types | v0.12 14:11 and 14:25 (verbatim ancestors of 03:11 and 03:25). |
| Derived assessments attributed to the station | v0.12 19:7 (same invariant as 02:112). |

---

## Part B. End-to-end implementation trace

### B1. Pipeline

1. **Ingest.** `crates/newsroom/src/ingest.rs` stores v2 observations and sidecars (SSVC, `kev_triage`, `weaknesses`).
2. **Eligibility.** `Deriver::new` (`crates/newsroom/src/derive.rs:181–243`) computes per-source `SourceState`:
   - **Current** when the last contact (receipt, or a 304/unchanged check) is within `staleness_limit`, which is max(class limit, 2 × poll) (`rules.rs:131–147`). That is 30 min for service status and outage sources, 2 h for KEV and news, 4 h for CVE records and advisories, 48 h for EPSS, 60 min for Radar ("aggregate telemetry").
   - Sources that are disabled and have never delivered are omitted (`derive.rs:197–199`).
   - `live` is every observation passing `resolver::check` (`resolver.rs:182–199`: known source, not superseded, not future, within `evidence_max_age` from its last receipt, not withdrawn). `evidence_max_age` (`rules.rs:152–159`) is the staleness limit for outage and traffic, 7 days for KEV, EPSS, advisories and news, 30 days for vulnerability, vendor and dependency records.
   - Irrelevant news is rejected first (`derive.rs:215–224`).
3. **Builders** (`derive.rs:729–766`):
   - `kev_state` (`derive.rs:274–321`)
   - `vulnerability_cards` (`vulns.rs:132`)
   - `patches`, which returns the recommendation inputs (`vulns.rs:401–519`)
   - `advisories`, `news_desk`, `consumer_pages`
   - `bulletins`, which returns the official evidence (`derive.rs:476–531`)
   - `incidents` and `incident_rows` (`status.rs:71–232`)
   - `outage_items` (`derive.rs:535–621`)
   - `classifier_inputs` (`assess.rs:107–189`) and then `assess` (`assess.rs:205–364`)
   - `media`, built after and apart from the assessment (`derive.rs:766–767`)
4. **Per scope** (`assess.rs:207`): the events are turned into one-predicate impact vectors (`impact/station.rs:55–80`), graded by the ported rule table (`impact/mod.rs:210–360`), and ordered (`impact/mod.rs:386–409`, `station.rs:95–131`).
5. **Claims** (`claims.rs:279–313`): one `cicm_assessment` claim per scope, of kind Derived. Its text is "PacketWeather CICM's assessment for {scope}, based on observations from {credits}: current conditions …; threat outlook …; action urgency …; strategic significance …". `derived_by` names the station and the policy version (`claims.rs:167–171`). **This text goes only to the claim store and the export. It is never spoken or drawn.**
6. **Publication** (`publish.rs:44`, `policy_version`) leads to the products (`crates/products`) and the narration (`crates/narration`).

### B2. The five outputs

| Output | Computed? | Code | Where it airs |
|---|---|---|---|
| Current conditions | Yes, per scope | `assess.rs:209–242`, `labels()` :371–445 | Conditions board, a sky/mark plus "Events observed" (`crates/renderer/src/pages/conditions.rs:196–203`). Board narration "Right now, …" (`crates/narration/src/compile/conditions.rs:124–161`). Local Forecast lines (`crates/products/src/forecast.rs:161–194`). Extended Forecast today panel (`forecast.rs:455–462`, `:476–548`). Ticker (`forecast.rs:552`). Briefing recap. Calm radar (only when internet infrastructure is `no_new_reports`, docs/08:444). |
| Threat outlook | Yes, per scope | same, `outlook_events` :499–535 | Board "Threat outlook" and "Outlook events" rows. "Looking ahead, …" in the board narration and the Local Forecast. Today's Extended Forecast sky. |
| Action urgency | Yes, but as an **obligation level** (Required / Recommended / Unknown), not the spec's urgency (routine / accelerated / immediate) | `assess.rs:245–259`. Enum in `crates/contracts/src/publication.rs:208–216` | Board row "ACTION URGENCY: ACTION REQUIRED / ACTION RECOMMENDED / UNKNOWN" (`renderer/src/pages/conditions.rs:75–81, :202`). Not spoken by the board narration. Deadlines are spoken separately on the patch and vulnerability pages and in the defensive-action part. |
| Strategic significance | Hard-coded `Unknown` | `assess.rs:352–354` | Board row "STRATEGIC: UNKNOWN". The strategic feature (`crates/products/src/views.rs:136–160`) never has rows, so it always falls back. |
| Media outlook | Separate view, never a classifier input | `derive.rs:766–767`; `ClassifierInputs` has no media field (`assess.rs:79–104`) | Media product (`media.share` "{source} measures {topic} at {percent} percent of monitored news coverage."). Correct per 03:13. |
| Potential severity (attribute) | Always `None` | `assess.rs:347–350` | Not shown. |

### B3. Predicates: what sets each, against evidence-rules

The rule table sees exactly one predicate per vector (`station.rs:55–80`). Each is valid for the instant `[as_of, as_of+1)`, so freshness is decided entirely upstream.

| Predicate | Set in code by | Freshness | Scopes | evidence-rules | Difference | docs/08 |
|---|---|---|---|---|---|---|
| `coverage_complete` | No current event in the scope, no held incident, and **every** monitor of the scope Current (`assess.rs:218–222, :236, :392–398`). Monitors are enabled ServiceStatus sources mapped to the scope, plus every Outage-class source (IODA, RIPE) for internet infrastructure, consumer and enterprise (`assess.rs:192–202`, `rules.rs:215`). | Source contact within 30 min (a 304 counts, `derive.rs:192–194`) | Any scope with at least one monitor. **Critical infrastructure and emerging technology have none, so they are never calm.** | No rule may set it; KEV must not. | The required-source set is implicit. It is whatever is enabled and mapped. It includes Fastly, whose incidents can never air (all `unknown` state, docs/08:234), and IODA, whose signals can never raise a scope (`derive.rs:576`, docs/08:238). It excludes Radar, whose outages do raise scopes. Advisory, KEV and CVE sources are not part of it. | Recorded at :143 and :444 ("only while every monitor feeding that audience is current"). The required-set definition, Fastly and IODA are **not recorded** (truth audit B12). |
| `review_no_broad_harm` | **Never set** | — | — | Requires reviewed evidence with reviewer identity (:14) | Matches the spec. "No widespread harm established" can never air. | Not stated explicitly. |
| `observed_harm` | (a) A status-provider incident in investigating or identified state (`status.rs:29–36`, `:198–200`) whose latest statement is within 1 h (`evidence.rs:73–96`, dated by `update_at` :81–84), still listed, and eligible (`status.rs:139–159`), from the 9 sources in the outage list. (b) **Any ongoing Radar outage** (role aggregate telemetry, not measured) (`derive.rs:571–576, :751–762`). | (a) 1 h from the provider's statement. (b) Radar source contact within 60 min plus `evidence_max_age`. Radar is **not** checked against evidence-rules. | (a) `STATUS_PROVIDER_SCOPES` (`rules.rs:170–199`). (b) `outage_scopes` (`rules.rs:202–211`): a country or region gives internet infrastructure, consumer and enterprise; an ASN gives internet infrastructure. | outage: may set **nothing**; "Incident state alone does not establish impact" (:8). Radar is not in the outage source list. | (a) Sets a predicate that the rules forbid, and infers audiences from provider identity (against 02:144 and v0.12 13:40). (b) Radar sets it through a path outside evidence-rules and infers consumer/enterprise reach from geography. | (a) Recorded with a reason at :143–144 ("Station improvement … kept"). (b) Only mentioned in passing at :238 ("a provider-reported or Radar outage still counts"); no reason given relative to evidence-rules. Radar is not in the pod today. |
| `recovery` | The same incident in `monitoring` phase (`status.rs:32`, `:199`) | Same 1 h rule | Provider scopes | outage: may set nothing | Same-event evidence, so this satisfies 03:33. A provider-stated phase is used as the improvement evidence. | :143 |
| `research` | (a) Any vulnerability record (CVE/GHSA) whose `item_time` is within 7 days (`assess.rs:141–169`, `rules.rs:63`). `item_time` **falls back to first receipt for undated records** (`derive.rs:260–262`). (b) Any dated advisory within `advisory_lifetime`: 3 days for national CERTs, 1 day for the rest (`assess.rs:170–184`, `rules.rs:45–50`). Only used while the KEV catalog is present and fresh (`assess.rs:520–524`). | 7 d, 1 d or 3 d; evidence-rules' 72 h for vulnerability is not used | (a) Enterprise plus the vendor scopes of affected vendors. (b) `advisory_source_scopes` (`rules.rs:302–315`) | vulnerability: may set **nothing** (:7). Advisory is not a rule kind; 02:14 says syndicated advisories are "discovery-only". | The predicate is set from records the rules say set nothing. The window differs from 72 h. Undated CVE records can count by receipt time. | Recorded at :143, :147 and :148. :147's own reasoning ("evidence-rules lets a vulnerability record set nothing") contradicts setting research. **Questionable.** |
| `credible_hazard` | A KEV entry whose `dateAdded` is within 7 days, from the primary catalog while it is present and fresh (`assess.rs:123–138`, `rules.rs:61`). The `watches` list (SSVC) is **never populated** (`assess.rs:89–90, :119`). | Catalog contact within 2 h; addition within 7 days | `vendor_scopes(vendor)` (always includes Enterprise) | kev: may set `credible_hazard` (fresh 24 h) | Permitted predicate. The 7-day addition window against `fresh_hours: 24` is not reconciled. The `watches` field and its comment ("SSVC proof-of-concept…") are dead code. | The watch-not-warning rule is recorded at :147. The 7-day window is not recorded against :5. |
| `confirmed_activity` | **Never set** | — | — | KEV must not set it | Matches. "Current exploitation requires current evidence beyond catalog inclusion" (v0.12 13:56). | :147 |
| `official_warning` | A CISA advisory whose **title** contains "Emergency Directive" (`rules.rs:323–324`, `derive.rs:484–531`) | `BULLETIN_LIFETIME` 24 h (`rules.rs:66`) | Enterprise | No rule permits it | A title match sets a predicate; 02:14 says "a title does not qualify as confirmed exploitation". This is a warning rather than exploitation, so the conflict is partial. | :143, :147 (the build-time reviewed rule, "gap C2 option b", a decision that is not defined anywhere in docs/08; truth audit B15) |
| `qualified_exposure` | Always `{value: "unknown", evidence_ids: []}` (`station.rs:71–72`) | — | — | KEV must not set it | No source supplies it. | :249 |
| `practical_feasibility` | Always unknown (same place) | — | — | KEV must not set it | Same. | :249 |

**Conflicts** are always `false` in station vectors (`station.rs:75`). So `UnknownReason::Conflict` and the "sources disagree" phrase can never be produced from the rule table (`assess.rs:41–42`, `station.rs:117–120`).

**Held incidents.** An open incident that has gone quiet or vanished pushes its provider's scopes into `unconfirmed` (`status.rs:149–159`). That forces `Unknown` unless a localized incident is shown (`assess.rs:416–418`). This is a station rule, recorded at :143, :145 and :149.

### B4. Scopes: source to audience

The registry has no scope field. Every mapping is in `crates/newsroom/src/rules.rs`:

| Table | Mapping | Justification in comments | Assessment |
|---|---|---|---|
| `STATUS_PROVIDER_SCOPES` :170–189 | cloudflare and fastly: internet infrastructure, enterprise. gcp, aws and azure: internet infrastructure, enterprise, developer. github: developer, enterprise. npm: developer. atlassian: enterprise, developer. okta: enterprise. **stripe: enterprise, consumer**. Default: internet infrastructure, enterprise. | Product category ("CDN carries other organisations' traffic", "shoppers meet it at checkout") | This is the "scope inferred from provider identity" that 02:144 and v0.12 19:39 forbid. Any incident, including a minor one on one component (such as SSL provisioning), labels 2–3 whole audiences. Provider rating and components are ignored (B5). Not recorded (truth audit B12). |
| `outage_scopes` :202–211 | country or region: internet infrastructure, consumer, enterprise. ASN: internet infrastructure. | "Loss of connectivity for a whole geography reaches the public and businesses" | Reach is inferred without a measurement of consequences. Applies to Radar only (IODA is excluded as measured). |
| `OUTAGE_SOURCE_SCOPES` :215 | Every Outage-class source monitors internet infrastructure, consumer and enterprise | Coverage | IODA freshness counts toward calm for consumer and enterprise, but IODA can never raise either. |
| `VENDOR_SCOPES` / `vendor_scopes` :220–298 | Everything gets **enterprise**. Exact vendor names add consumer (apple, google, mozilla, samsung, whatsapp, android, d-link, tp-link, netgear), developer, critical infrastructure (ICS vendors), internet infrastructure (network edge) and emerging technology (AI). | Category lists | "Applicability" here is a vendor-name lookup, not an affected population. Microsoft is not consumer, so Windows KEVs are enterprise only. |
| `advisory_source_scopes` :302–315 | siemens: critical infrastructure, enterprise. msrc: enterprise, consumer. ubuntu: enterprise, developer. github_advisories and osv: developer. Everything else: enterprise. | Issuer category | Used for research only. |
| `BULLETIN_ALLOW_LIST` :323–324 | cisa "Emergency Directive": enterprise | "bind federal civilian agencies' networks: organisational defenders" | Federal agencies are folded into enterprise. |
| KEV guidance | Always `[Enterprise]` (`vulns.rs:378`, `:471`) | BOD 26-04 | See B7. |

**What the audiences mean in code.**
- **Enterprise** is the catch-all: every vulnerability, every national-CERT advisory, every KEV deadline, almost every provider. In effect it means "anyone with an IT department".
- **Consumer** means a Stripe incident, a country-level Radar outage, an MSRC advisory, or a KEV or CVE record whose vendor is on the 9-name consumer list.
- **Critical infrastructure** and **emerging technology** have no monitors. Current conditions are therefore always `unknown`/no coverage, and only research or watch outlooks reach them, by vendor name.

### B5. Blast radius

**Not one of the ten dimensions is ever populated.** Every station vector carries `"dimensions": super::Dimensions::default()` (`impact/station.rs:76`), which is empty potential and realized lists for all ten. Exposure and feasibility are "unknown" (:71–72). docs/08:249 records it: "blast-radius dimensions, dependency edges and exposure qualifiers: no source in the registry supplies them". What follows from that:

1. `potential_severity` and `realized_severity` are always `"unknown"` in every `ImpactResult` (`impact/mod.rs:236–246`). `assess.rs:350` publishes `potential_severity: None` regardless.
2. **Severity comes only from the predicate type.** `observed_harm` always grades `localized_incident` and `credible_hazard` always grades `watch`. Ten users or ten million make no difference.
3. **`severe_observed` and `severe_threat_warning` are unreachable twice over.** The rule branch needs `realized == "severe"` or `potential == "severe"` (`impact/mod.rs:256`, `:278–283`), which empty dimensions cannot give. The public gate also projects them away (`impact/mod.rs:310–316`; `assess.rs:24–30, :69–75`; policy :45). So "storm" never airs (docs/08:331).
4. **Provider severity labels are not used for scoring.** The Statuspage `impact` (`minor` / `major` / `critical`) is carried in `observed_impact` and becomes `IncidentItem.provider_severity` (`status.rs:39–46, :185`). It is used only for:
   - display and speech ("rates as major")
   - product ranking: a major or critical disruption is "urgent" (docs/08:447)
   - corrections when the rating is revised (`status.rs:218`, docs/08:164)

   It sets no predicate and no dimension (docs/08:189). A minor incident and a critical one produce the same audience-wide `localized_incident`.
5. **Components** (`status.rs:186–192`) are shown only. They never narrow the scope.
6. **Radar outage type** ("nationwide") is used only to choose `entity_type` (`derive.rs:146–157`), which then picks the scopes.
7. Intent check: the coordinator's intent doc (§5) notes that empty dimensions are the designed conservative default. The defect is not the absence of severity. It is that **reach is still asserted through the scope tables** (B4), which is exactly what the dimensions were meant to hold as evidence.

### B6. Coverage and calm

What "complete coverage" means in code is described in B3 row 1. In the pod's current configuration (`nix/pod.nix:29–70`), with every enabled source Current, the effective required sets are:

| Scope | Monitors that must all be current |
|---|---|
| consumer | stripe, ioda |
| enterprise | cloudflare_status, fastly, gcp, azure, github_status, atlassian_status, okta, stripe, ioda |
| developer | gcp, azure, github_status, npm, atlassian_status |
| internet_infrastructure | cloudflare_status, fastly, gcp, azure, ioda |
| critical_infrastructure | none, so never calm |
| emerging_technology | none, so never calm |

The set changes whenever a source is switched on or off. Truth audit finding 5: before IODA was enabled, internet infrastructure was called calm on the Cloudflare and GCP status pages alone.

**Exact conditions for "calm / no new reports" to air:** the scope has at least one monitor; every monitor's last contact is within its staleness limit; no current observed-harm or recovery event exists for the scope; and no held (quiet or vanished) incident maps to it (`assess.rs:218–238, :392–398, :416–418`). Advisories, KEV additions, CVE records, IODA signals and news do **not** prevent it.

Where it airs:
- Board narration: `conditions.no_new_reports`, "{condition}, with no new reports in the sources {station} monitors." (catalog.json:147). With the lexicon this reads "calm for consumers, with no new reports in the sources PacketWeather monitors."
- Local Forecast: "Right now, calm for …, with no new reports in monitored sources" (`forecast.rs:101, :179–181`).
- Ticker empty line: "Calm, with no new reports from monitored sources. No report is not the same as no risk."
- Calm radar: "CALM: NO OUTAGES REPORTED BY <monitors>" (docs/08:444).
- Extended Forecast: today's sky is CALM if no other audience is stronger.

**"No widespread harm established"** can never air, because `review_no_broad_harm` is never set.

This matches the 03:37 rule order. It does not meet "defined required-source set" (03:33) or "coverage-qualified monitoring" (v0.14 03:36): no per-scope list exists as reviewed data, and monitors that cannot raise a scope still certify calm for it. The wording "no new reports in monitored sources" is literally false while monitored advisory sources are publishing (truth audit finding 4). The spec's own copy for the state is "no new reports in monitored sources; not safe" (v0.12 13:63), so the ambiguity is the spec's (open question Q2).

**Held truth-fix patch.** `scratchpad/held/finding3-5-assess.patch` and `finding3-predicate-derive.patch` propose setting `review_no_broad_harm` automatically when the scope has new non-harm reports. That would contradict evidence-rules :14 ("reviewed evidence … reviewer identity") and 03:33 ("explicit review"). Treat it as questionable before it lands.

### B7. Action urgency

**Recommendation records** (`crates/contracts/src/publication.rs:391–413`): issuer, reference, published_unix, affected_population, action, summary, deadline, obligation, supersedes, valid_until_unix. There is **no urgency field and no applicability predicate**. Validity exists. Supersession exists for vendor records.

**KEV** (`vulns.rs:317–346`):
- obligation `Requirement`
- `affected_population` "U.S. federal civilian executive branch agencies (CISA BOD 26-04)" (`rules.rs:332–333`)
- deadline is the catalog `dueDate`, never computed
- `action` is the whole `requiredAction`
- summary (`rules.rs:341–352`): "CISA requires U.S. federal agencies to apply the vendor fix or mitigations by Dec 10.", or "…'s deadline … passed on …". docs/08:168 still quotes the older "Apply the vendor fix or mitigations by Dec 10, per CISA." The doc is stale.

**Classifier input.** `(vec![Enterprise], Requirement, kev_obs)` for:
- every KEV member whose due date is today or later and that no vendor item covers (`vulns.rs:349–399`, push :378)
- every vendor fix item whose CVE has a KEV due date in the future (:468–472)

Vendor fix statements dated within 14 days push `(vendor_scopes(vendor), Recommendation, obs)` (:465–467).

**Urgency per scope** (`assess.rs:245–259`): `Required` if any applicable record is a Requirement, `Recommended` if there are any records, otherwise `Unknown`.

What this does:
- **"ACTION REQUIRED" on the enterprise board** (`renderer/src/pages/conditions.rs:79, :202`) comes from any KEV entry with a future due date. Every KEV addition gets a due date 3 or 14 days out (docs/08:151), so enterprise reads ACTION REQUIRED essentially every day there has been an addition in the last two weeks.
- The obligation type is right **for the federal population**. But the scope it is applied to is enterprise, and the stored `affected_population` is not shown on the board. Truth audit finding 7.
- The spec says "distinguish recommendations from mandatory obligations" (03:11) and "is their stated schedule, not a universal deadline" (research.md:36). The code distinguishes the two in the record, but the board flattens "mandatory for US federal agencies" into "required for enterprise organizations".
- Deadline sentences in narration now say whose date it is: "CISA set December 12 as the fix-by date for US federal civilian agencies" (catalog `vulnerabilities.deadline`, `patch.kev`, `briefing.action_*`; docs/08:341). That part follows the intent.
- The spec's urgency scale (routine / accelerated / immediate, schema `preparedness[].urgency`) is not produced. "Highest applicable current guidance urgency" (03:39) becomes "strongest obligation".
- KEV guidance does not check catalog freshness (`kev_only_patches` uses `kev.members` regardless of `kev.fresh`).
- Recorded at docs/08:151 with the BOD reason. Treated as **recorded but questionable** (scope versus population).
- **A deadline also drives a weather icon.** Extended Forecast days 2–3 take the `deadline_due` class, which is **WATCH** (`forecast.rs:520–524`; lexicon `deadline_due` class watch). A preparedness record therefore puts a "WATCH" sky on a future day, against 03:39 "no change to either weather axis". The same evidence class (`DeadlineDue`, ceiling watch, `narration/src/forecast.rs:208`) phrases deadlines as "a US federal patch deadline for …".

### B8. EPSS, CVSS and SSVC

| Field | Where it is used | Effect on labels |
|---|---|---|
| EPSS | Card fields `epss_probability`, `epss_date`, `epss_model_version`, `epss_change_7d` (`vulns.rs:199–205`). Card **ordering** among non-KEV CVEs (`vulns.rs:143–163`). Local Forecast and ticker "chance" line (`products/src/forecast.rs:249–295`). Vulnerability narration (catalog `vulnerabilities.epss` / `epss_lead`). | **None.** No path from EPSS into `assess.rs`. It does choose which cards air (ranking only). |
| CVSS | Card score, version, issuer, vector, withheld when contested (docs/08:152, 160). Board column (`renderer/src/pages/vulnerabilities.rs:35–40`). Narration `items.rs:79`. | None |
| SSVC | Sidecar to `card.ssvc` (`vulns.rs:198, :234–248`), shown and credited (docs/08:206) | None. The `watches` list meant for SSVC is empty (B3). |

**How EPSS is phrased.**
- Lexicon `evidence.epss` (forecast-lexicon.json:34), class `disturbance` (label "UNSETTLED", ceiling disturbance, `narration/src/forecast.rs:209`): "a {percent} percent chance of exploitation for {subject} over the next 30 days".
- Local Forecast and ticker: "A 55 percent chance of exploitation for Rejetto HTTP File Server (HFS) over the next 30 days", credited to FIRST EPSS only at page level ("That forecast is from …") or by the ticker's source suffix.
- Card narration: "{source} puts the chance of exploitation at {percent} percent over the next thirty days."
- The design catalog's text is "The **estimated** probability of exploitation in the next thirty days is {percent} percent." (design `production/narration/catalog.json`, `vulnerabilities.epss`).

**Fact or level?** It is a **number stated as a fact about the product**, not a level. The model's estimate status ("estimated") is dropped, along with the model version and score date that 02:142 and v0.12 04:38 require. The subject is the product name rather than the CVE, and the line is chosen as the maximum among cards of the most common model (`forecast.rs:249–270`). The lexicon gives it a weather class (disturbance) but no label: EPSS does not move any sky, because `today_class` uses only the rows (`forecast.rs:455–462`). It is a forecast-voice framing of a probability.

### B9. Aggregation

- **Per event, per scope.** Each harm or recovery event, each outlook flag (deduplicated by tag and id, `assess.rs:499–535`) and the optional coverage event is one vector (`assess.rs:381–402`).
- **Current label:** the first event after `order_scope`, which sorts by current rank, then outlook rank, then id (`station.rs:106–110`, `impact/mod.rs:386–409`). An observed incident therefore beats recovering, recovering beats calm, and recovery of one event never clears another. This satisfies 03:43 and policy :89.
- **Outlook label:** the maximum over events (`station.rs:111–116`). `outlook_event_count` is the number of events at that label (:123–127).
- **`current_event_count`:** the number of evidence observations behind the shown current label (`assess.rs:355`, `:419–423`).
- **"Scattered" against "isolated"** (`narration/src/events.rs:14–31`): a group of scope rows is one event iff no row has more than one event and every row's `current_credit_ids` are identical. Lexicon: `localized_incident` is "scattered disruptions for {scope}" and `localized_incident_one` is "an isolated disruption for {scope}". Fixed 2026-12-10 (docs/08:340, truth audit finding 3). The Extended Forecast uses only `current_event_count <= 1` (`forecast.rs:446–452`).
- **The "most significant event"** exists per scope, but **one event is fanned out to 2–3 scope rows** by the provider tables. The board and forecast then name every audience. "Don't duplicate affected counts across scopes" (v0.12 13) is honoured only through the single-event wording.
- **Global icon.** The Extended Forecast's today panel takes the strongest class across **all** audiences and both axes (`forecast.rs:455–462`). The result is one unscoped sky label for the day, such as "WATCH". This sits uneasily with "no global icon" (policy :89) and "No global storm index" (03:43). docs/08:336 records the panel design, but not this tension.

### B10. Attribution: why "going by reports from Cloudflare and CISA"

**The chain:**

1. **`assess.rs:261–324` merges the credits of three outputs into one row list, `credit_ids`.**
   - With both current and outlook evidence, `each = 1`: one credit for the current evidence (Cloudflare incident, Domain ServiceImpact) and one for the outlook evidence (a KEV watch, Domain KnownExploitation, credited to CISA) (:262–302).
   - Any room left goes to urgency guidance, where the KEV requirement is again CISA (:303–324).
   - "No new reports" credits the monitors only if room remains (:330–334), so calm can end up credited to outlook sources (truth audit finding 9).
   - `current_credit_ids` (:293–298, :333–336) records the current axis on its own. **It is used only by `single_event`**, never for attribution.
2. **Board narration unions the credits of every assessed row** (`narration/src/compile/conditions.rs:112–121`, `most_cited` :48–64). It attaches that union to the **first** sentence spoken (:96–104), which is the current-conditions sentence, because current states are iterated first (:124–136). The result: "Right now, an isolated disruption for enterprise organizations, going by reports from Cloudflare and CISA." CISA's contribution is the outlook watch, or the enterprise KEV deadline, of the same or another row.
3. **The Local Forecast** credits each line with its rows' `credit_ids` (`products/src/forecast.rs:137–155`; `Sourced for ScopeAssessment` returns `credit_ids`, `products/src/sourced.rs:69–72`). It closes with "That forecast is from {sources}" over the union of all lines (`narration/src/compile.rs:487`; docs/08:338).
4. **The station's derived nature is not spoken.** The long forms say "going by reports from {sources}" with no station name (catalog `conditions.localized_one`, `watch` and others, e.g. :64, :116, :310). Only the short fallbacks say "{station} sees …". The 02:171 pattern "PacketWeather's assessment, based on observations from…" survives only in the claim-store text (`claims.rs:283–290`). That breaks 02:112 ("must identify PacketWeather") and 02:167. Saying the station's watch is "going by reports from CISA" also reads as CISA endorsing it (02:112 last sentence; 02:181 "do not attribute our watch to either source").
5. docs/08:326 and :335 record the voice change as a "station improvement". They do not record the departure from 02:112, 02:167 and 02:171 (truth audit B1). docs/08:326 also misquotes the package wording (truth audit B2).

**Item level** (incidents, cards, patches, advisories): credits come from the item's own evidence through the resolver (`resolver.rs`, ranking per docs/08:158). These are correct per 02:159.

### B11. OWASP and consumer actions

- **OWASP** (`crates/newsroom/src/owasp.rs:58–80, :129–152`; docs/08:256–303):
  - Take the first CWE on the card, in catalog order, that has guidance, and use its **first entry regardless of scope**. Only if no CWE matches, fall back to the first matching category (known_exploited gives Virtual Patching, ICS gives Network Segmentation, …), using the entry whose audience matches `vendor_scopes`.
  - The result is a Local claim credited to OWASP, spoken as "What to do: {action}, says OWASP."
  - No package specifies on-air OWASP lines. The 2026-12-10 decision to ignore scope is recorded at docs/08:303, with the reason that CWE advice is "advice to whoever builds the affected product".
  - On a viewer-facing card that reason does not hold: injection-prevention advice is attached to vendor binaries, and virtual patching to a kernel local privilege escalation (truth audit finding 12). A held patch, `finding7-owasp-applicability.patch`, exists.
- **Consumer actions** (`crates/newsroom/src/consumer.rs`; `production/consumer-actions.json`, library `consumer-actions-2`):
  - An advisory reaches the consumer page only if its issuer is allowed for a category and its title contains a category term with no exclusion phrase (Windows, web browser, Office, PDF reader, phone or tablet, home router).
  - The action is the category's reviewed sentence, a Local claim spoken as "Our advice: {action}." The issuer is credited only for the title and body claims (docs/08:176–177).
  - Applicability works by category, not product: one SDMC router advisory becomes "home routers" plus "check the router maker's website" (truth audit finding 14).

### B12. Calibration: the 17 cases

`crates/newsroom/tests/impact.rs:22–50` runs every case's `input` through the Rust `assess` and compares the whole JSON with `impact-results.json`, including `input_digest`. It also asserts that the projection is unauthorized and never "severe", and that removing preparedness and strategic entries leaves the preview unchanged. `:52–77` checks recovery ordering and duplicate-revision rejection. `:79–86` checks that a reversed interval is an error. **All pass** (run 2026-12-10).

| What this proves | What it does not prove |
|---|---|
| The Rust rule table is a faithful port of `tools/impact_model.py` for these 17 vectors: same labels, severities, urgency, strategic values, reasons and digests | That the station's **evidence-to-vector mapping** (`station.rs`, `assess.rs`, `status.rs`, `vulns.rs`) is right. No test feeds live-shaped observations through to a vector and compares against an annotated case. |
| Ordering and recovery semantics | That production vectors resemble the cases. Production vectors have empty dimensions, unknown exposure, one predicate, no preparedness and no strategic entries. Most of what the fixtures exercise (effects, severe branches, urgency, strategy) is unreachable at runtime. |
| Projection gate | Any empirical calibration. 03:47 and the fixture status say explicitly that these are not historical replay. |
| — | That runtime uses the same policy file. The test reads `design/…/impact-policy.json`; runtime reads `intelligence/impact-policy.json`. The two are byte-identical today, but nothing pins that. |

---

## Part C. Deliverables

### (1) How PacketWeather decides what to say

PacketWeather reads public feeds: CISA's exploited-vulnerability list (KEV), FIRST's exploitation probabilities (EPSS), CVE records, vendor and CERT advisories, provider status pages, and IODA connectivity measurements. It keeps everything with its source and time. It then judges six audiences separately: home users (consumer), organisations (enterprise), developers, critical infrastructure, internet infrastructure and emerging technology. For each audience it answers a few separate questions. It never adds them up into one score.

**What is happening right now (current conditions).** If a provider's own status page says it is investigating or has identified an incident, and has said so within the last hour, the station counts it as a disruption for the audiences it associates with that provider. Cloudflare, for example, maps to organisations and internet infrastructure. The map is a fixed table in the code, not something the provider says. When the provider moves to "monitoring", the station says conditions are clearing. When a provider's incident goes quiet without being resolved, the station says it cannot see clearly ("visibility poor") rather than calling it fixed. When every status page and connectivity monitor watching an audience has answered recently and none reports an incident, the station says "calm, with no new reports". This means "our monitors report nothing", not "safe". If any of those monitors is out of date, or none exists (critical infrastructure and emerging technology have none), the station says visibility is poor. It never says "severe": that label is switched off until the model is calibrated, and the station has no data on how many people or systems are affected.

**What might happen (threat outlook).** A vulnerability CISA added to KEV in the last week is a "cyber watch" for the audiences linked to its vendor. A CISA Emergency Directive is a "cyber warning" for organisations. A new advisory or CVE record is "a disturbance on the horizon". Exploitation probability (EPSS) and severity scores (CVSS) are shown and quoted, but they never change these levels.

**What to do (action urgency).** If CISA has set a fix-by date that has not passed, the organisations row reads "Action required". That date binds US federal civilian agencies; the spoken sentences say so, the board does not. If a vendor has published a fix, the row reads "Action recommended". Deadlines never change the weather, except that the Extended Forecast shows a watch icon on days with a federal deadline.

**Strategic significance** is always "unknown", because no feed supplies it. **Media attention** is measured separately and never affects anything else.

**How it is said.** Lines use a weather voice: calm, a disturbance, a watch, a warning, an isolated disruption or scattered disruptions, clearing, visibility poor. A fixed vocabulary file chooses the words, and the code refuses words that are stronger than the evidence. Each line names its sources. Today, though, the station's own judgement is voiced as "going by reports from …", and the credits of different questions are pooled, so a provider's outage can be credited to CISA as well.

### (2) Divergences between spec intent and implementation

Classes: **RJ** recorded and justified; **RQ** recorded but questionable; **U** unrecorded; **B** bug.

| # | Divergence | Code | Spec reference (with explaining earlier passage) | docs/08 | Class |
|---|---|---|---|---|---|
| 1 | Provider status incident sets `observed_harm` | `status.rs:136, :198–200`; `impact/station.rs:3–4` | evidence-rules :8 (outage may set nothing; "Incident state alone does not establish impact"); 03:33; v0.12 13:40 "confirms its own disruption, not cause or downstream victims"; v0.12 12:89 "surface an attributed report" | :143–144 | RQ |
| 2 | Audience inferred from provider identity (`STATUS_PROVIDER_SCOPES`) | `rules.rs:170–199` | 02:144 "scope not inferred" (v0.12 19:39); 03:15 | not recorded (truth audit B12) | U |
| 3 | Provider rating (minor/major/critical) and components ignored for scope and level; a minor single-component incident labels 2–3 whole audiences | `status.rs:39–46, :185–192` | evidence-rules :8 "Require separately structured measured consequences"; 03:19 | :189 records display-only use, not the consequence | RQ |
| 4 | Radar outages set `observed_harm` outside evidence-rules (not in the outage source list, no `qualifies` call), and infer consumer/enterprise reach from "country" | `derive.rs:571–576, :751–762`; `rules.rs:202–211` | evidence-rules :8, :10 ("A drop in traffic is not proof…"); 02:173 "Connectivity observations from … indicate" | :238 in passing only | U |
| 5 | Required-source set for `coverage_complete` is implicit (enabled and mapped monitors). It includes monitors that cannot raise the scope (IODA, Fastly with unparseable state) and excludes Radar. | `assess.rs:192–202, :218–222`; `rules.rs:215` | 03:33 "defined required-source set"; v0.14 03:36 "coverage-qualified monitoring"; v0.12 13:50 | :143, :444 (rule only) | RQ (definition) / U (IODA, Fastly) |
| 6 | "No new reports in monitored sources" airs while monitored advisory sources publish | `forecast.rs:101`; catalog :147 | 03:37; v0.12 13:63 "no new reports in monitored sources; not safe" | — | U (also Q2) |
| 7 | `research` set from CVE/GHSA records and syndicated advisories | `assess.rs:141–184` | evidence-rules :7 (vulnerability may set nothing); 02:14 (advisory feeds discovery-only) | :147 (self-contradicting reason), :148 | RQ |
| 8 | Undated vulnerability records count toward research by first receipt | `assess.rs:142`; `derive.rs:260–262` | 02:43 "Feed without publication time: … discovery only, no current severity"; 02:103 | not recorded (:148 covers advisories and news only) | B |
| 9 | KEV `credible_hazard` window 7 days of `dateAdded` against `fresh_hours: 24` | `assess.rs:127–138`; `rules.rs:61` | evidence-rules :5; 02:77 day precision | :146 claims per-kind freshness comes from evidence-rules (only news and outage do) | U |
| 10 | `official_warning` from a title match ("Emergency Directive") | `rules.rs:323–324`; `derive.rs:484–531` | 02:14 "a title does not qualify"; 03:27 deterministic rules from evidence records | :143, :147 ("gap C2 option b", undefined) | RQ |
| 11 | `watches` (SSVC) input is never populated; stale comment on `warnings` | `assess.rs:86–90, :119` | AGENTS.md "No speculative code" | — | B (dead code) |
| 12 | Conflicts always false, so `UnknownReason::Conflict` is unreachable | `station.rs:75`; `assess.rs:41–42` | 03:33 "Conflicts block only the affected axis"; 02:158 | not recorded | U |
| 13 | Blast-radius dimensions, exposure and feasibility always empty or unknown | `station.rs:71–77` | 03:19, 03:31 | :249 | RJ (no source supplies them; severe gated anyway) |
| 14 | Strategic always Unknown; potential severity always None | `assess.rs:347–354` | 03:12, 03:15 | :151, :156 | RJ |
| 15 | Action urgency is an obligation level (Required/Recommended), not the urgency scale (routine/accelerated/immediate) | `publication.rs:208–216`; `assess.rs:245–259` | 03:11, 03:39; schema `preparedness[].urgency` | :151 states the values, not the departure | RQ |
| 16 | KEV due date gives `Requirement` scoped to **enterprise**, so the board shows "ACTION REQUIRED" for all organisations almost permanently; `affected_population` not shown | `vulns.rs:378, :471`; `renderer/src/pages/conditions.rs:79, :202` | 03:11 "distinguish recommendations from mandatory obligations"; research.md:36 "not a universal deadline"; v0.12 14:25 | :151 | RQ |
| 17 | KEV guidance not gated on catalog freshness | `vulns.rs:349–399` | 03:25 "Stale … evidence yields unknown" | — | B |
| 18 | Recommendation records lack applicability; "applicable" means a vendor-name lookup or always enterprise | `vulns.rs:465–472`; `rules.rs:289–298` | 03:11 "applicability"; 03:25 "exact applicable action" | — | U |
| 19 | A deadline (preparedness) sets a WATCH sky on Extended Forecast days 2–3 | `products/src/forecast.rs:520–524`; lexicon `deadline_due` | 03:39 "no change to either weather axis" | :334 describes the panels, not the axis rule | U |
| 20 | Today's Extended Forecast sky is the strongest class over all audiences and both axes, an unscoped label | `products/src/forecast.rs:455–462` | policy :89 "no global icon"; 03:43 | :336 | RQ |
| 21 | Current, outlook and urgency credits merged into one `credit_ids` per row; calm credited to outlook sources when room runs out | `assess.rs:261–334` | 02:159 (credits per claim); 02:112 | — (truth audit 8, 9) | B |
| 22 | Board narration attaches the union of all rows' credits to the first (current) sentence, giving "…disruption …, going by reports from Cloudflare and CISA" | `narration/src/compile/conditions.rs:112–136` | 02:112, 02:167, 02:181 | — | B |
| 23 | Local Forecast lines credited with the row's merged credits; "That forecast is from …" over the union | `products/src/forecast.rs:137–155`; `sourced.rs:69–72`; `narration/src/compile.rs:487` | 02:112, 02:171 | :338 (page-level attribution recorded; the mixing is not) | RQ / B |
| 24 | Derived assessments are not voiced as the station's ("going by reports from …" instead of "PacketWeather's assessment, based on observations from …") | catalog `conditions.*` long forms | 02:112, 02:167, 02:171; v0.12 19:7 | :326, :335 as a "station improvement"; departure not recorded (truth audit B1) | RQ |
| 25 | EPSS spoken as a bare "N percent chance" (no "estimated", no model version or date), the maximum card chosen, product named instead of CVE | lexicon :34; catalog `vulnerabilities.epss`; `products/src/forecast.rs:249–295` | 02:142 "Model version and effective date"; v0.12 04:38; v0.12 13:14; design catalog "The estimated probability…" | :334 | RQ |
| 26 | EPSS orders vulnerability cards (which CVEs air) | `vulns.rs:143–163` | 02:83 (labels only; ranking is not a label) | — | RJ-ish (not a severity input; note only) |
| 27 | OWASP CWE line applied regardless of product class or audience | `owasp.rs:58–80` | No spec line; v0.21 01:9 "where appropriate, a practical defensive action" | :303 | RQ |
| 28 | Consumer action chosen by category, not the advisory's product | `consumer.rs`; `advisory.rs:194–201` | 03:25 "exact applicable action" | :176–177 | RQ |
| 29 | `outage.sources` extended with azure, okta, stripe and fastly | `intelligence/evidence-rules.json:8` | design evidence-rules :8 | C13 :109 | RJ (same evidence class), but it widens #1 |
| 30 | Research suppressed while the KEV catalog is stale | `assess.rs:520–524` | 03:43 independence of axes | :155 | RJ |
| 31 | Held (quiet) incident forces scope unknown | `assess.rs:416–418`; `status.rs:149–159` | 02:44 "Preserve existing status until explicit update/expiry"; policy :53 "no recovery inferred from silence" | :145, :149 | RJ |
| 32 | docs/08:168 quotes an old KEV summary sentence | `rules.rs:341–352` | — | stale | B (doc) |
| 33 | Runtime and test read different copies of impact-policy (identical today, unpinned) | `tests/impact.rs:18–20`; `config.rs` | 03:31 | — | U (low) |

### (3) Open questions where the spec is ambiguous

1. **Q1. What is the "defined required-source set"?** 03:33 names the concept without defining it per scope. Is it reviewed data (a list per audience), or "all enabled monitors"? Must a member be able to raise the scope it certifies (IODA, Fastly)? Critical infrastructure and emerging technology have no candidate monitors at all.
2. **Q2. What counts as a "report" for "no new reports"?** 03:37 and v0.14 03:36 ("no eligible new reports") point to reports of harm. The on-air copy "no new reports in monitored sources" (v0.12 13:63) reads as reports of anything. Is a new advisory or KEV entry a report that blocks calm, or only an outlook input?
3. **Q3. Can provider status ever establish `observed_harm`?** The outage note asks for "separately structured measured consequences or reviewed evidence". Is a Statuspage `impact: major/critical` plus a component status such a structured consequence, and if so for which audience? Or is provider status only ever an attributed fact (v0.12 12:89), leaving the audience row at `no_new_reports` or unknown?
4. **Q4. Audience mapping for a provider.** Given "scope not inferred" (02:144), how may a provider incident be tied to any of the six audiences at all? By a reviewed per-provider table (a build-time "reviewed rule", as docs/08 argues), or only by statements in the incident itself?
5. **Q5. Obligation and scope.** A requirement binding US federal agencies: is the right representation a `requirement` record scoped to enterprise with `affected_population`, or a `recommendation` for enterprise and a `requirement` for an unlisted federal population? The six scopes have no "government" audience.
6. **Q6. Urgency scale.** The schema has `preparedness[].urgency` (routine / accelerated / immediate) but nothing in the spec maps a KEV due date or a vendor fix to those values.
7. **Q7. Research from advisories.** Is a dated CERT or vendor advisory "research" (03:38) or discovery-only (02:14)? evidence-rules has no advisory kind.
8. **Q8. KEV freshness.** Is `fresh_hours: 24` the validity of catalog membership, of the catalog snapshot, or of a new addition as a hazard?
9. **Q9. Derived-statement voice.** 02:171 gives the spoken pattern, but the station adopted a weather register. Does a weather-voiced line that names PacketWeather once per page satisfy 02:112, or must each derived line carry it?
10. **Q10. Unscoped daily sky.** Is an Extended Forecast panel (one sky per day) compatible with "no global icon", given that every phrase is scoped but the panel label is not?
11. **Q11. EPSS phrasing.** Must the model date and version be spoken or only shown? Is "chance" acceptable for an "estimated probability"?
12. **Q12. `review_no_broad_harm`.** Can an unattended station ever set it? evidence-rules :14 needs reviewer identity. The held patch would set it automatically.

---

## Summary

1. Data flows from feeds to observations, then `derive.rs` builds views. `assess.rs` turns each event into one-predicate impact vectors, `impact/` (a verified port of `impact_model.py`) grades them, and narration and products phrase the result.
2. Computed: current conditions, threat outlook, action urgency (as an obligation level), and media (kept separate). Strategic significance and potential severity are hard-coded unknown.
3. Predicates set: `observed_harm` (provider incidents, Radar outages), `recovery` (monitoring phase), `credible_hazard` (KEV within 7 d), `official_warning` (CISA "Emergency Directive" title), `research` (CVE/GHSA records and advisories), and `coverage_complete` (all mapped monitors fresh).
4. Never set: `review_no_broad_harm`, `confirmed_activity`, exposure and feasibility. Conflicts are always false.
5. evidence-rules lets only KEV set a predicate (`credible_hazard`). The station also sets four others from evidence it says may set nothing; status, research and bulletins are recorded in docs/08, Radar effectively is not.
6. All ten blast-radius dimensions are `Dimensions::default()`. Severity comes only from the predicate type, severe is unreachable, and provider minor/major/critical ratings and components are display-only.
7. Audiences come from hard-coded tables (provider, vendor, issuer, geography). That is the "scope inferred" 02:144 forbids, and it is unrecorded. "Enterprise" is the catch-all.
8. "Calm" requires every enabled monitor mapped to the scope to be fresh and no incident in progress. The set is implicit and includes monitors that cannot raise the scope. Critical infrastructure and emerging technology are never calm.
9. "No widespread harm established" can never air.
10. "ACTION REQUIRED" on the enterprise board comes from any future KEV due date (`Requirement`, scoped enterprise). The federal-only population is stored but not shown on the board.
11. EPSS, CVSS and SSVC never move a label. EPSS is spoken as a bare "N percent chance", without "estimated" or model date, and it orders the cards.
12. A deadline puts a WATCH sky on future Extended Forecast days, and today's panel is one unscoped sky across all audiences.
13. "Going by reports from Cloudflare and CISA" happens because `assess.rs:261–334` merges current, outlook and urgency credits, and `conditions.rs:112–136` attaches the union of all rows to the first (current) sentence. Station attribution is not spoken.
14. The 17 calibration cases pass the Rust port byte for byte. That proves the rule table, not the evidence-to-vector mapping or any calibration.
15. The divergence table lists 33 items (6 RJ, 13 RQ, 8 U, 6 B; rows 5 and 23 straddle two classes), each with file:line and spec plus earlier-zip citations. There are 12 open questions, chief among them the required-source set and what provider status may establish.
