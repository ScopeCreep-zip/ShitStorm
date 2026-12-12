# 03 — Cyber Impact and Conditions Model (CICM)

Status: evidence model agreed as design intent; thresholds and production decision engine uncalibrated. Machine-readable contract: `intelligence/impact-policy.json`. There are five independent assessment outputs, not a scalar or global severity index. Media processing is separate from the classifier.

## Independent outputs

| Output | Meaning | Evidence requirement |
|---|---|---|
| Current conditions | Realized consequences in a defined scope | Current, affirmative impact evidence; absence of evidence is not safety |
| Threat outlook | Credible prospective harm and current exploitation | Qualified exposure, capability and threat evidence; research alone does not establish practical exploitation |
| Action urgency | Recommended response and timing | Dated authoritative guidance, applicability and deadline; distinguish recommendations from mandatory obligations |
| Strategic significance | Consequences or enduring implications for national capabilities, essential services and international security | Attributed evidence, separate potential and realized claims; no inference from actor identity alone |
| Media outlook | Attention and editorial relevance | Independent coverage measurements; never a severity input |

Potential severity remains a separate attribute of threat outlook. A preparedness advisory can be urgent without observed harm. Severe observed harm need not imply malicious activity or broad organizational reach. A strategically important event need not produce a global storm. Explicitly label the affected audience, geographic scope where justified, timestamp, uncertainty and evidence.

## Multidimensional blast radius

Store independent potential and realized assessments of technical harm (CIA), direct reach, indirect reach, human consequences, functional criticality, physical consequences, economic consequences, strategic consequences, propagation, and persistence. Each value carries unit, bounds, denominator where meaningful, scope, evidence identifiers, validity interval and confidence. Null is unknown. Do not sum ordinal dimensions, treat package popularity as exposure, or count compromised entities as equivalent to all impacted entities. B0–B6 remains only an optional organizational-scope descriptor. Severe local physical or human consequences may justify a scoped severe incident despite low device or organization count; numerical thresholds are calibration tasks, not established standards.

Dependency edges distinguish software, infrastructure, identity, operational, data custody, distribution and financial relationships. Each edge has dated provenance and a separately qualified applicability predicate. Potential dependency does not establish realized propagation. Bound traversal; deduplicate entities and avoid inferred victim counts. No external scanning.

## Preparedness contract and decision flow

A recommendation record contains issuer, source reference, publication timestamp, affected population, exact applicable action, deadline (nullable), obligation type (recommendation, policy, requirement, unknown), validity and supersession. An evidence-qualified recommendation is independently eligible for the patch/strategic outlook; it cannot change observed conditions. A credible emerging hazard with uncertain practical feasibility may trigger a watch, never an assertion of active exploitation. Explicitly separate observed harm, exploitation, research and strategic implications. Stale or incomplete required evidence yields unknown; historical strategic facts may remain eligible for historical programming without keeping current warnings active.

Production predicates must be derived by versioned deterministic rules from evidence records, not accepted from publisher booleans. No numeric severity threshold is yet approved. The former reference classifier is retained only as a historical experiment; do not port its ordinal thresholds. No public derived severe labels until historical calibration and review.

## Evidence and decision rules

The active contract is `contracts/impact-vector.schema.json`, with the effect taxonomy and ordered rules in `intelligence/impact-policy.json`. `tools/impact_model.py` is the offline reference. The earlier assessment-input schema and classifier in `tools/reference.py` are compatibility fixtures only; do not port their reduced model. Each event and audience gets its own vector. Every dimension contains potential and realized lists, each with a reviewed effect class, confidence, evidence identifiers, validity interval and optional bounded quantity with units and denominator. Effects map to qualitative grades, not summed weights. Only technical, human, functional, physical and economic consequence classes may qualify as severe; reach, strategic significance, propagation and persistence contextualize consequences but cannot alone create a severe icon. Essential-service context is not itself service loss. CVSS, KEV, EPSS, package popularity and news counts never substitute for demonstrated consequences.

Construct predicates from qualified evidence, never publisher booleans. Complete coverage requires a defined required-source set; explicit no-broad-harm review does not prove safety. Observed harm requires affirmative scope-specific consequences. Recovery requires same-event evidence of improvement. Credible hazard, research, current confirmed activity and official warnings are distinct; qualified exposure and practical feasibility must be established separately. Every predicate expires; future evidence is inadmissible. Conflicts block only the affected axis. Preparedness and strategic records have independent scope, evidence and validity.

| Axis | First eligible rule wins |
|---|---|
| Current conditions | Conflict → unknown; affirmative observed harm plus high-confidence severe realized consequence → severe observed; affirmative recovery → recovering; other observed harm → scoped incident; explicit review → no widespread harm established; complete coverage → no new reports; otherwise unknown. |
| Threat outlook | Conflict → unknown; confirmed current activity or official warning plus credible hazard, established exposure and feasibility, high-confidence severe potential consequence → severe threat warning; current activity or official warning → scoped warning; credible hazard → watch; research → research advisory; otherwise unknown. |
| Preparedness | Highest applicable current guidance urgency; no change to either weather axis. |
| Strategic significance | Highest applicable current strategic assessment; does not alter weather. |
| Media outlook | Separate attention measurements; no classifier input. |

Preview labels are development-only. Public projection downgrades derived severe labels to scoped labels pending calibration; it never authorizes publication or implies limited reach. Preserve sourced facts about severe consequences regardless. Group incidents by event and audience, order active scoped events independently, do not let recovery of one erase another. Unknown coverage is displayed separately. No global storm index.

### Historical engineering fixtures

`fixtures/historical/impact-cases.json` retains 17 annotated cases and source notes; `fixtures/expected/impact-results.json` records actual reference outputs. XZ illustrates constrained affected versions despite systemic potential; Log4Shell illustrates exposure plus exploitation; Heartbleed separates potential from realized; CrowdStrike and WannaCry illustrate functional and indirect impact; SolarWinds and MOVEit distinguish distribution and data custody from harm; Equifax illustrates population reach within one organization; Exchange changes over time; Stuxnet and Industroyer demonstrate narrow physical scope, major consequences and strategic importance; Industroyer2 distinguishes prevented consequences; cryptographic research and undisclosed findings separate strategic significance and accelerated preparedness from current conditions. Routine patch cycles, stale evidence and independent recovery test false-alarm prevention. These are review-annotated engineering fixtures, not a reconstruction of archived historical observations. No numerical thresholds or empirical calibration claims.

The cryptography example is deliberately four independent pages: current consequences, threat watch, action guidance, strategic outlook. It is not a severe observed warning merely because its potential reach is systemic. See `fixtures/expected/cryptography-production-plan.json` for the synthetic classifier-to-presentation integration.

## Climatology and verification

Establish provider-, sector-, time-of-day- and day-of-week-specific baselines, with ordinary days sampled independently of major incidents. Retain EPSS model versions; never interpret a model migration as a threat spike. Anomaly detection informs research prioritization, not consequence severity. Replay only evidence published and available by cutoff; later reports supply evaluation labels. Track warning precision/recall, false-warning hours, scope accuracy, lead time, recovery accuracy, abstention and evidence coverage. Split event families and dates between calibration and holdout. Require independent reviewer agreement and published limitations before production. No calibrated thresholds or historical performance claims yet.

Historical cases and methodology references are in research.md. Public launch may use attributed factual cards and official advisories without a derived severe-weather label; calibrated classification is a separate release gate.
