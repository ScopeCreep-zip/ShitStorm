# 02 — Intelligence, acquisition and editorial provenance

## Design decision
One HTTPS broker, offline typed parsers and SQLite; no web crawler, third-party aggregator daemon or runtime agent. Registry entries are candidates, not activated permissions. Default to bulk files, syndication, public REST, then authenticated REST. All sources require onboarding, rights and endpoint verification. Never turn article links into fetch requests.

## Noncommercial source selection and replacement

The station uses the [rights policy](config/rights-policy.json) and [resource selection](assets/selection.json). KEV (CC0), EPSS (free published scores with attribution), CVE (public-use grant with required notice), and GitHub Advisory Database (CC BY 4.0 covered database content) have documented reuse terms. Cloudflare Radar (CC BY-NC 4.0) is selected for regional outage annotations, HTTP traffic and aggregate routing; the fixed routes and field contracts live in `intelligence/adapter-contracts.json`. The source registry retains IODA and RIPEstat for potential complementary measurements, but they are not required for initial public output while redistribution rights are unclear. Radar does not reproduce their exact methodologies: preserve separate series identifiers, units, windows, provenance and coverage limits. Never substitute a different signal under an old provider's label. Do not infer safety from absence of a signal. Specialist and mainstream feeds remain part of the coverage design; use original factual reports, not copied article expression. Where feed terms restrict access, seek primary evidence and other lawfully accessible reporting; keep a coverage-gap record. No source is activated merely by documenting its license.

## Acquisition contracts

The [source registry](intelligence/source-registry.json) is the authoritative per-provider list of URL, poll interval, authentication, role, adapter ID, stage, rights status and enablement. [Adapter contracts](intelligence/adapter-contracts.json) define method, query parameters, response shape, field mapping, cursor, fixture, freshness and relevant primary documentation for each adapter family. Every registered source is explicitly assigned a contract. They are reviewed interface selections, not captured live responses. Unresolved interfaces are held, not guessed. The following order is authoritative: M2 structured KEV/EPSS/CVE/NVD, M3 status/advisories/OSV/dependency/news/media. No source is live-enabled. IODA, RIPE, Radar and unresolved status endpoints remain held until evidence, rights and exact response mapping are available.

Implement generic RSS/Atom with feed-rs 2.4.0 (the upstream release addresses documented dependency security issues; audit the full lock nevertheless). `feed_rs::parser::parse(reader)` receives bounded local bytes. Reject DTD/entity declarations during bounded XML preflight; permit no external resolution. Extract id, title, summary and published/updated metadata only. For official advisory feeds, a title does not qualify as confirmed exploitation or an exact remediation statement. Discovery-only until an approved evidence adapter or review supplies structured claims. Strip executable markup and control/bidi characters; do not interpret article URLs as acquisition requests.

HTTP client: reqwest ClientBuilder with rustls, explicit no automatic redirects or proxy inheritance, streaming body into bounded spool, controlled source-specific TLS and network enforcement. Broker requests use only registered methods and paths; 304, 429/503 and retry behavior defined below. Acquisition does not send arbitrary external article URLs or secrets to NLP. Exact source field mappings, formats and known unresolved items are in the adapter contract, not invented by a development agent. Use synthetic fixtures in `fixtures/acquisition/` for the offline acceptance path; replace with versioned rights-cleared captures before live activation.

## Polling and persistence
Use config/runtime-profile.json for the single common request/resource budget and intelligence/source-registry.json for per-source polling. Stream to bounded spool, not unbounded RAM; run at most one bulk import concurrently. Honor Retry-After and stricter provider quotas; conditional ETag/Last-Modified requests where available. 304 updates successful-check time, not evidence publication or observation time. No credential forwarding across origins. Failures never erase last valid observations.

Store acquisition receipts (source, request ID, retrieval time, status, content hash, parser version), source cursor, observation revisions and transactional outbox. Unique key (source_id, native_id, content_hash); deduplicate retry deliveries. Commit observations, entity links and outbox atomically in the intelligence database. The acquisition cursor is committed separately only after a durable final batch ACK. Each trust domain owns its database; parser receives bounded bytes, not URLs or credentials. Retention and disk limits are defined in config/runtime-profile.json; see storage lifecycle below. Initial migrations are `sql/001-acquisition.sql`, `sql/001-intelligence.sql`, `sql/001-publication.sql`, `sql/001-playout.sql`. Each file applies only to its own DB with `foreign_keys=ON`, `journal_mode=WAL`, `busy_timeout=5000`, `synchronous=FULL` for cursor/publication/intelligence commits; do not attach other principals’ DBs. Set `user_version`; run forward migration in a transaction before starting services. Content IDs use SHA-256 over canonical validated record serialization (sorted keys, UTF-8, no non-finite numbers); envelope received_at is not part of record content identity. Persist outbox before ACK, use independent idempotence keys, retry until durable ACK, never advance cursor on parser-only success. SQL fixture migrations are executable; production connection permissions and complete typed value validation are still implementation tasks.

## Fusion and publication overview
1. Normalize source records into typed observation envelopes; keep source-native timestamps and units.
2. Join CVE aliases exactly; OSV package ecosystem/name/version is separate identity. Never infer all deployments are vulnerable from a package relationship.
3. Correlate incident updates by provider incident ID; cross-provider merges require explicit shared identifiers or reviewed evidence. Candidate story clustering uses normalized title tokens, entity identifiers and time window; a similarity match is not proof of common incident. Syndicated copies count as one evidence origin, not independent corroboration.
4. Store claims with source evidence, scope, validity and contradiction status. Official vendor guidance establishes affected-version statements; KEV establishes catalogued exploitation; provider status establishes provider-reported outage; journalism is attributed reporting. Missing fields are unknown.
5. Produce separate potential/realized impact, urgency, strategic significance and media outputs per CICM. Do not equate media volume, CVSS, EPSS or dependency reach with realized harm.
6. Publish immutable approved snapshots, including source IDs, expiry and policy revision. News without sufficient factual support stays discovery-only or explicitly attributed if publication rights and editorial policy allow. Products without valid data use existing continuity scenes.

## Activation gates
Verify endpoint response/schema, redirects and actual network destinations, rate limits, license and publication rights, sample fixture, failure/recovery and revision behavior. Enable one source at a time through reviewed Nix config. Broker alone can reach approved destinations; no open proxy, automatic feed discovery, arbitrary URL fetching or public ingress. Validate all redirects against a reviewed source policy and enforce OS network restrictions independently. Log only bounded metadata, never credentials. All entries in registry intentionally disabled until tested.

## Rollout and acquisition acceptance

The adapter `stage` in the registry governs rollout; no alternate milestone sequence. For each enabled source, capture a dated successful response and error response, record exact final origin, content type, field paths and provider terms/limits, then run schema and negative fixtures. Keep capture bytes in approved test storage with SHA-256, retrieval time and endpoint; if rights prohibit retention, preserve permitted field projections. Never enable based on existence of a URL alone.

| Test | Expected outcome |
|---|---|
| Repeat same complete batch | Same observation IDs; no duplicate claims; ACK is durable |
| 304 response | Update check timestamp; keep event/effective dates |
| Partial/truncated bulk response | Quarantine staged batch; prior cursor unchanged |
| Feed without publication time | Null time; discovery only, no current severity |
| Provider status incident disappears | Preserve existing status until explicit update/expiry |
| Syndicated headlines | Same evidence family only when established; unknown never corroborates |
| Source unavailable | Independent products continue; affected claim expires according to registry |
| Provider response shape changes | Reject invalid records/batch; no reinterpretation or scraped fallback |

The offline reference normalizes KEV, EPSS, CVE, NVD, RSS and Statuspage fixtures, joins CVE evidence, persists records and compiles a rundown. It is not a live adapter or a validated production publisher. Other contracts require their own captured fixtures before activation.

## References
- https://www.first.org/epss/data
- https://github.com/CVEProject/cvelistV5/blob/main/README.md
- https://nvd.nist.gov/developers/vulnerabilities
- https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/
- https://developers.cloudflare.com/radar/
- https://data.stat.ripe.net/docs/getting-started/what-is-ripestat
- https://www.cloudflarestatus.com/api
- https://www.githubstatus.com/api
- https://status.atlassian.com/api
- https://github.com/miniflux/v2
- https://securityfeeds.org/

## Canonical observation envelope

See `intelligence/observation.schema.json`. One immutable observation per source record revision, with event/published/observed/received timestamps kept distinct. `observed_at` means provider measurement time, not polling time. Unknown timestamps are null, never invented. Source identifiers and source revision are bounded strings; evidence uses immutable digest and source record ID. Payload is a closed tagged union in Rust with source-specific validation. The version-2 schema has a closed payload shape for each kind, including dependency relationships. Validate with date/time formats; preserve nulls, original bounds and units; additionally reject inverted windows, duplicate IDs, non-finite numeric values, counts exceeding denominators, and unknown source/kind pairings. Raw material stored only if redistribution/retention rights allow; otherwise record digest, safe extracted facts and attribution. Do not store credentials, exploit payloads or personal data.

### Identity and evidence

- Vulnerability identity: canonical CVE ID; do not merge different CVEs because product names match. Maintain namespaced product aliases and vendor advisory many-to-many links. CPE and vendor version ranges are not interchangeable; report only explicit vendor statements.
- Outage identity: provider event ID; cross-provider candidate grouping only when same geographic level, overlapping interval (>=50% of shorter interval) and same phenomenon. Different ASNs in a country are not automatically one event. Grouping does not prove common cause.
- News identity: canonical source ID first, then normalized URL (strip known tracking parameters only), then exact normalized title hash for duplicate candidates. Use token similarity as a candidate review signal only; exact CVE/entity references allow deterministic story linking. Do not automatically merge unrelated claims with similar wording. Syndication group based on known wire credit or matching article identity; unknown origin cannot count as independent corroboration.
- A claim has subject, predicate, typed value, evidence IDs, source attribution, effective interval, review state and supersedes ID. Authority is predicate-specific: KEV confirms catalog inclusion, vendor confirms its own patch, NVD supplies attributed severity, FIRST supplies its probability. News does not override primary observations. Contradictions remain separate and are explicitly marked contested. Missing evidence is unknown, not false.

## Time model and materialized views

UTC storage, half-open intervals [start,end), monotonic clock for playout. KEV dateAdded is day precision; use calendar day buckets, never pretend a midnight timestamp is exploitation time. EPSS day precision similarly. Every view is evaluated against an explicit `as_of`, input generation vector and ruleset version. Per-source completeness cursor advances only on a complete validated batch; a stalled source cannot block unrelated domains. For time series, proposed allowed lateness 30m; initial view may be provisional until provider completeness/cursor and window close. Late observations revise historical windows and current views only if still eligible; no automatic replay of expired news. A correction supersedes prior published claims and links to as-aired records. Store the source effective time and the time knowledge became available, so replay can reconstruct only what was known at the time.

## Metrics and conditions

No global threat index; no invented attack count, global exploitation rate or forecast. Use explicit products:

| View | Computation and unit | Required evidence / fallback |
|---|---|---|
| KEV daily additions | count distinct CVE with dateAdded in UTC calendar day; rolling 7-day count over seven completed days | complete fresh catalog; otherwise unknown |
| KEV change | current completed 7 days minus preceding 7 days; report counts, percent only when prior >0 | complete catalog, comparison periods labeled |
| Vulnerability card | join CVE + freshest applicable vendor revision + latest EPSS date + KEV membership | each field independently nullable; absence from KEV is not absence of exploitation |
| EPSS change | score today minus score seven days earlier, percentage points; compare only compatible model versions | both scores and date; no probability averaging across CVEs |
| Patch outlook | official future release dates or published fixed versions only | vendor attribution; never imply universal update availability |
| Outage map | provider-reported outage event or normalized series with original units; choropleth by observed geography | coverage, interval, attribution; unknown regions hatched; no attack arrows |
| Traffic trend | provider normalization preserved; no mixing raw counts and percentages | unit, sampling, confidence annotation and comparison window |
| Media attention | sum matched articles / sum monitored articles *100 over same fixed query and bins (not average of percentages) | denominator >0 and complete comparable coverage; not public opinion or incidence |
| News clusters | count distinct deterministic story IDs in monitored source set | label monitored sample, syndication limitations |

CICM is the only weather classification model (03-impact.md). Surface verified provider incident statements as attributed facts; telemetry confirmation and recovery thresholds are provisional and must be calibrated against provider cadence. Urgent bulletin admission is separately controlled by the production policy. Never infer geopolitical attribution or cause from connectivity data.

## Storage and transaction model

SQLite, separate writer-owned files by trust boundary: acquisition inbox (batch receipts/cursors), newsroom (observations, claims, entities, metrics, outbox), playout (snapshots and as-aired). Use WAL on local filesystem, foreign keys, busy timeout, bounded queues; one write owner per database. Read access via typed IPC, not shared writable files. In a single transaction commit observation revisions, updated view versions and an outbox message. Sender retries until receiver acknowledges durable insert; receiver deduplicates message ID. At-least-once delivery with idempotent application, not exactly-once transport. A failed parse never advances cursor. Retention uses config/runtime-profile.json: raw spool up to 1 day where allowed, normalized facts target 90 days, daily aggregates 365 days, publication ledger 90 days, subject to rights and capacity. Preserve evidence referenced by retained snapshots or explicitly mark replay unavailable. Backup/restore and migration compatibility per 06-deployment-security.md.

## Freshness and completeness

Poll intervals live only in the registry. Provider contact, data completeness and claim validity are independent. Proposed freshness targets for onboarding: KEV successful validated catalog within 2h, NVD sync lag within 4h, EPSS dataset age within 48h, official advisories within source-specific 2–4h sync lag, IODA series within 30min, traffic within 60min, media within 2h sync lag. These are engineering hypotheses, not live validity proof. Explicit provider event status and observation time govern incident claims; date-stamped historical facts remain eligible for historical products. Require a reviewed per-source validity/expiry rule before activation. Missing scope, denominator or observation interval causes abstention.

## NVD incremental cursor detail

Freeze end time at cycle start, begin at last committed end minus an initial 10-minute overlap, split windows into provider-supported ranges (previous design assumes at most 120 days; verify on onboarding), paginate to completion, commit only after entire window validated. Reconcile periodically.


## Purpose and invariants

Publicity determines coverage; evidence determines conditions; consequences determine severity; preparedness determines action; provenance establishes trust. Every externally sourced factual claim must have an eligible evidence reference before publication. Every derived CICM assessment must identify PacketWeather, policy version, scope, assessment time and supporting claims. An attribution must never imply that the provider endorses our assessment. No agent, networked NLP, or runtime browsing is introduced. This chapter supersedes any earlier publication contract that permits unattributed factual assertions.

## Reference guidance

Use [Reuters Standards and Values](https://www.reutersagency.com/en/about/standards-values/), [AP News Values](https://www.ap.org/about/news-values-and-principles/), and [BBC Editorial Guidelines](https://www.bbc.com/editorialguidelines/) as editorial references. [W3C PROV](https://www.w3.org/TR/prov-overview/) informs entity/activity/agent lineage, [IPTC NewsML-G2](https://iptc.org/standards/newsml-g2/) informs news revision and metadata handling, and [IPTC Media Topics](https://iptc.org/standards/media-topics/) informs categorization. These are design references, not claims of conformance. Attribution does not confer redistribution rights.

## Data flow and ownership

```mermaid
flowchart TD
  A[Registered source and acquisition receipt] --> B[Normalized observation revision]
  B --> C[Evidence and attributed claims]
  C --> D[Deterministic attribution resolver]
  D --> E[Approved publication revision]
  E --> F[Scene compiler]
  E --> G[Narration compiler]
  E --> H[Public export validator]
  F --> I[As-aired ledger]
  G --> I
  H --> J[Separate static site]
```

The newsroom owns claim and evidence records; the publisher owns immutable publication revisions; the playout service owns as-aired events. Graphics and speech receive only approved publication projections, never raw feeds. Use existing SQLite ownership boundaries and transactional outboxes. Store evidence references by source ID, record ID and revision, not mutable URLs alone. The receipt includes a content digest, acquisition time and original locator; the evidence record includes a bounded excerpt or structured field locator where retention rights permit. An unavailable original remains identified, but its continued eligibility depends on the claim's freshness policy. Never publish confidential acquisition headers, tokens or internal file paths.

## Claim-specific authority

| Claim | Preferred evidence | Qualification |
|---|---|---|
| Known exploitation | CISA KEV, CERT, firsthand incident evidence | Catalog addition is not exploitation start time |
| Affected versions and mitigation | Vendor/CNA advisory, OSV | Preserve exact version context |
| Exploitation probability | FIRST EPSS | Model version and effective date |
| CVSS severity | Named scoring authority | Preserve vector and version |
| Service disruption | Provider status and independent telemetry | Provider claims are attributed; scope not inferred |
| Affected population | Regulator, audited disclosure, investigation | Units, lower/upper bound and denominator |
| Cryptographic research | Original research and competent independent authority | Distinguish theoretical and practical findings |
| Strategic consequences | Official records and corroborated investigative reporting | Attribution and uncertainty explicit |
| Historical impact | Contemporary evidence and retrospective investigations | Label hindsight; no future leakage during replay |
| Media attention | GDELT and monitored publisher feeds | Never treated as evidence of severity |

A registry identity identifies the publisher, not necessarily the origin of each claim. Syndication, press-release repetitions, and common upstream reporting share an evidence family. Unknown independence does not count as corroboration. Feed summaries are discovery or attributed reporting, not automatically verified facts. Source authority does not establish truth; disagreements and interests remain visible.

## Resolver contract

Inputs: claim ID/type, scope, event or observation interval, publication cutoff, candidate evidence revisions, rights decision, validity/withdrawal state, authority rank for the claim, evidence proximity, independence family and policy version. Registry supplies trusted publisher name and pronunciation; feed content cannot assign them. Candidate rank is reviewed metadata, never a publisher-supplied score.

1. Reject missing/unknown registry identities, unapproved rights, future knowledge, withdrawn/superseded revisions, evidence outside its validity interval or claim scope, and unsupported assertions. For historical replay the cutoff is simulated time; contemporary historical features may use later evidence explicitly labeled retrospective.
2. Separate supporting, opposing and context-only evidence. Do not silently drop material disagreement: mark disputed and publish attributed alternatives only, or abstain. A new revision may replace an older one only within the same claim/scope and source lineage.
3. Rank eligible supporting evidence by claim-specific authority, firsthand proximity, then relevant evidence time (not ingestion time), then stable evidence ID. Preserve the full lineage; choose at most two short credits by default and additional sources on an overflow page or ledger. Never omit necessary qualifying evidence to fit a layout.
4. Independent corroboration is the number of known distinct origin families, not article count. Required corroboration is set per claim class and consequence by editorial policy. One official source may support an explicitly attributed statement about its own advisory; that does not verify broader consequences.
5. Emit the approved claim, selected credit records, all eligible evidence IDs, rejected evidence reasons, confidence/verification status and policy version. If evidence is insufficient, withhold the assertion and use a source-status or uncertainty scene. A 304 response does not refresh evidence validity.

No numerical reputation score is used. Authority tiers in the machine-readable policy are proposed onboarding guidance; every provider remains subject to rights and endpoint review. Source selection cannot override CICM evidence gates or change weather severity merely because more coverage exists.

## Publication, rendering and narration

Use a common `publication_id` and `revision` for both compilers. A claim-level credit has source ID, trusted display/spoken names, original publication or measurement time, advisory identifier when applicable, sanitized public locator, and retrospective flag. Derived metrics include calculation version, denominator, units, window and input evidence. Derived CICM statements include explicit station attribution.

| Product family | On-screen attribution | Spoken pattern |
|---|---|---|
| Conditions, outlook, Security on the 8s | Evidence sources, as-of time, PacketWeather CICM | “PacketWeather's assessment, based on observations from…” |
| Advisory, patch, vulnerability, urgent bulletin | Issuer, date, advisory/CVE ID | “According to an advisory from…” |
| Radar and regional conditions | Measurement provider, interval, coverage | “Connectivity observations from … indicate…” |
| News and media outlook | Publisher/date or coverage dataset/window | “Reuters reports…” / “Media coverage measured by…” |
| Historical trends and education | Dataset/reference, interval; retrospective label | “A subsequent investigation by … found…” |
| Correction | Original claim, issuer, corrected time | “A correction to an earlier PacketWeather report…” |
| Local station ID, upcoming and continuity | Station identity; no fabricated external credits | Local station phrasing |

Credit labels use the existing period-style title-safe lower display line, source strip or dedicated source page. Render native HD text; retain readable credit size at 360p/480p and on TVs; if credits overflow, paginate or shorten the approved claim, not shrink indefinitely. Full references remain in the ledger. Narration uses typed attribution templates and approved names, never reads URLs aloud. Factual speech and captions use the same claim revision. If a clip cannot fit, use shorter approved attribution or omit speech; never air an unattributed spoken claim. Music and artwork credit obligations remain independently tracked and displayed according to their licenses.

Example (illustrative December 2026 cryptography reference, not live): “According to the Australian Signals Directorate's December second assessment, practical consequences from the published lattice research have not been established for deployed systems.” A separate sentence attributes the December fifth joint statement to OpenAI and Anthropic. “PacketWeather assesses the separate undisclosed findings as an elevated threat watch.” Do not merge the two discoveries or attribute our watch to either source. See research.md for the preserved assessment.

## Corrections and as-aired evidence ledger

A revision or withdrawal marks dependent claims invalid for new publication. Transactionally invalidate pending scenes, ticker entries, source pages and speech caches using publication revision and evidence digest. At the next safe frame boundary remove affected material; a correction may preempt flexible programming. If already aired, retain immutable as-aired metadata and issue a new correction linked to the prior publication. Do not rewrite history. Track actual emitted frame/sample ranges, publication and policy versions, exact displayed and spoken text, chosen credits, evidence IDs, asset/template versions, correction lineage and transmission status. Distinguish compiled, emitted locally and acknowledged transmission; do not claim viewer reception. Protect integrity with append-only application permissions and periodic signed/checksummed checkpoints with independently protected keys; hashes alone do not authenticate original sources. Retention and deletion follow source rights and privacy policy.

## Companion public ledger

Required publication export; optional separate static site hosting. Generate public-only JSON/HTML and RSS/Atom/JSON Feed from an allowlisted projection: report ID, revision, headline, claim text, scope, assessment time, approved credits, public source locators, corrections and methodology version. Provide currently airing (with timestamp and explicit stale status), daily archive, advisory index, history, corrections, methodology and asset/music credits. Export atomically to a staging directory; validate schema, escaping, link schemes and secret scanning before deployment. No raw publisher bodies unless rights permit, no internal IDs that disclose infrastructure, credentials, private logs, source receipts or administrative endpoints. URLs are inert text in broadcast; site links are escaped HTTPS links with safe attributes. QR codes may only encode the station's configured public ledger origin and report ID; never a feed-supplied URL. The station need not have site deployment credentials: separate publisher/deployment authority consumes approved exports. No public station ingress. If site unavailable, on-air credit remains mandatory. Archive corrections are append-only and visibly linked.

## Verification and release gates

See the active provenance policy/schema, security matrix and quarantined synthetic fixtures. Test exact identity mapping, same-origin syndicated duplicates, unknown independence, stale/future/withdrawn evidence, disagreement, primary versus recent derivative evidence, historical cutoff, no eligible evidence, credit overflow, source-name sanitization, matched visual/speech revision, correction invalidation, export secret exclusion and music credits. Actual encoder output and accessibility must be checked before release. Reference fixtures are synthetic and validate resolver mechanics only; NLP extraction, rights verification, production integration, full historical calibration and Nix isolation remain outstanding.

The active impact handoff is `contracts/impact-vector.schema.json`; the evaluator must derive evidence-qualified predicates and effect records as specified in 03, never accept them from feed content. The publication binds separately scoped claims to source IDs and immutable revision; the page binder and narration consume exactly that revision. Media remains a separate attention channel.
