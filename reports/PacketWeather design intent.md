# PacketWeather design intent, read across every design package

Read 2026-12-10 from the four packages in the repository root: v0.12 (`docs-and-assets`, 19 chapters), v0.13 and v0.14 (`consolidated`, seven owner documents), and v0.21 (`resource-pins`, unpacked at `design/PacketWeather-v0.21/`). v0.21 is the spec. The earlier packages are its lineage: v0.21's `reconciliation.md` says v0.16 "restores the full project decisions" that v0.15 had reduced, and much v0.21 text is v0.12 text carried forward verbatim. Where v0.21 is terse, the earlier chapter that introduced the rule explains why it exists. Earlier packages are cited for intent only, never as requirements v0.21 dropped.

## 1. What the station is for

> "Make daily cybersecurity information accessible through the comforting format of … cable weather television. The station is an information service first … It should be pleasant to leave running and useful when someone tunes in for thirty seconds." (v0.12 01 §Purpose; v0.21 01 line 7)

> "Give each story a plain-language impact and, where appropriate, a practical defensive action. Avoid panic, unsupported attribution and claims that absence of telemetry means safety." (v0.12 01; v0.21 01 line 9)

The guiding sentence appears in v0.12 ch19, v0.21 01 line 11 and v0.21 02:112:

> "Publicity determines coverage; evidence determines conditions; consequences determine severity; preparedness determines action; provenance establishes trust."

Each clause names one output and the only thing allowed to move it:

| What | Set only by | Never set by |
|---|---|---|
| What gets airtime (coverage) | publicity, media attention | — |
| Current conditions (the weather) | affirmative evidence of realized consequences | media volume, CVSS, EPSS, KEV, actor identity, potential reach |
| How bad (severity) | demonstrated consequences | reach alone, strategic importance, popularity |
| What to do (action urgency) | dated authoritative guidance with its applicability and obligation type | weather, media |
| Why to believe it (trust) | named provenance on every claim | recency alone |

## 2. The weather metaphor, as the packages define it

v0.12 01 "Condition language" first defined the metaphor:

> "Do not create a global threat score. Each indicator has its own measurement, population, baseline, observation period and coverage. Clear means no elevated observations in that specific dataset, not no threats. Watch means credible emerging concern; warning means independently supported active risk or a relevant official alert. A disruption label refers to a verified service/connectivity incident. Unknown, stale and insufficient coverage are distinct from clear."

v0.12 ch13 (CICM 0.6) grounds it in NWS impact-based warnings ("hazard, source, impact, scope and observed vs indicated distinctions", not "literal meteorological thresholds") and binds each state to copy constraints:

| State | Copy constraint (v0.12 13 §Broadcast binding) |
|---|---|
| unknown | "insufficient/current observations unavailable" |
| no_new_reports | "no new reports in monitored sources; not safe" |
| research_advisory | "research/patch outlook; potential vs actual" |
| watch | "credible indicators; affected scope" |
| scoped_warning | "confirmed exploitation; observed impact not implied" |
| localized_incident | "verified harm, affected scope" |
| severe_observed | "verified severe/widespread consequences" |

The spec's own narration catalog (`production/narration/catalog.json`) shows the intended register. It is restrained, factual and attributed:
- "Widespread harm has not been established in the available observations."
- "An incident has been confirmed in {scope}."
- "There is not enough current evidence to assess conditions for {scope}."
- "A threat watch is in effect for {scope}."
- "{cve} has been added to the known exploited vulnerabilities catalog."
- "The estimated probability of exploitation in the next thirty days is {percent} percent."
- "The published remediation deadline is {date}."
- "{source} has confirmed a service disruption affecting {scope}."
- "The reported extent of the incident has not been independently established."
- "Catalog additions do not represent the number of attacks."
- "News coverage is not a measure of technical severity."

No template says "action required", "everyone", "calm" (as a judgement) or "safe".

## 3. Five independent outputs, never a global score

From v0.12 ch14 to v0.21 03: current conditions, threat outlook, action urgency, strategic significance and media outlook. Potential severity is an attribute of the outlook, not a sixth output. v0.13 reconciliation explains the history: v0.12 ch13 had a generic condition set and an "ordinal B4 threshold". v0.13 replaced it with "independent potential/realized dimensions … no calibrated numeric thresholds".

The examples that justify the separation (v0.21 03 line 15):
- "A preparedness advisory can be urgent without observed harm."
- "Severe observed harm need not imply malicious activity or broad organizational reach."
- "A strategically important event need not produce a global storm."

## 4. What each evidence type is allowed to mean

`intelligence/evidence-rules.json` is the machine statement. The v0.12 chapters say why.

| Evidence | May set | Intent (sources) |
|---|---|---|
| KEV listing | `credible_hazard` only, so a watch at most | "evidence of exploitation and catalog entry date"; do not infer "current scale, onset, or continuing exploitation" (v0.12 13 table). "Current exploitation requires current evidence beyond catalog inclusion" (v0.12 13). "Catalog addition is not exploitation start time" (v0.21 02:140). It must not set confirmed activity, so it can never reach scoped warning. |
| EPSS | nothing | "dated per-CVE 30-day exploitation probability", not "likelihood of harm to a given population" (v0.12 13). "High EPSS may inform context but is not by itself an indicator of current exploitation" (v0.12 13). Report "selected CVE probability and model date … show missing scores as unknown" (v0.12 04). Worked phrasing: "EPSS: 24% estimated probability of exploitation in next 30 days (Jan 2 model data)" (v0.12 12). "A stale EPSS feed suppresses current probability, not KEV evidence" (v0.12 12). |
| CVSS | nothing | "vulnerable and subsequent-system impacts; preserve vector and issuer", not "installed base or observed casualties" (v0.12 13). "Do not map CVSS to effect class" (impact-policy). "Never infer exploitability from severity alone" (v0.12 04). |
| Vendor/CVE/NVD/OSV record | nothing | attributed affected-version and severity facts |
| Provider status incident | nothing in the reference; the station sets `observed_harm` (docs/08) | "Provider status confirms its own disruption, not cause or downstream victims" (v0.12 13). "For a provider outage, immediately surface an attributed report if provider explicitly confirms it" (v0.12 12). "Surface verified provider incident statements as attributed facts" (v0.21 02:95). "Incident state alone does not establish impact. Require separately structured measured consequences or reviewed evidence" (evidence-rules outage note). "Provider claims are attributed; scope not inferred" (v0.21 02:144). |
| Official bulletin | `official_warning`, so a scoped warning | "warning means independently supported active risk or a relevant official alert" (v0.12 01) |
| News | nothing; discovery and attributed reporting only | "A news article is not an independent incident measurement" (v0.12 13). Single-source journalism "may be shown as attributed reporting" (v0.12 04). |
| Media volume | nothing, ever | "changing media volume cannot change weather" (v0.12 13 acceptance invariant) |
| Traffic and connectivity | nothing alone | "A drop in traffic is not proof of malicious activity" |

## 5. Blast radius

v0.12 ch13 started with seven axes: magnitude, reach B0–B6, exposure, propagation, realization, persistence and evidence. ch14 and v0.21 03 replaced magnitude and reach with ten potential and realized dimensions. These are technical harm, direct reach, indirect reach, human, functional criticality, physical, economic, strategic, propagation and persistence. Each value carries "unit, bounds, denominator …, scope, evidence identifiers, validity interval and confidence. Null is unknown."

Intent, in the packages' own words:
- Reach contextualises; it never creates severity. "Only technical, human, functional, physical and economic consequence classes may qualify as severe; reach, strategic significance, propagation and persistence … cannot alone create a severe icon." (v0.21 03)
- "Never convert package downloads into affected users." (v0.12 13) "Do not … treat package popularity as exposure, or count compromised entities as equivalent to all impacted entities." (v0.21 03)
- "Severe local physical or human consequences may justify a scoped severe incident despite low device or organization count." The CrowdStrike case reads "small share of devices, large operational consequences".
- Effect classes come from "current, attributable, reviewed evidence of the named effect … do not infer them from a feed headline or from population size alone" (impact-policy `effect_semantics.qualification`).
- Dependency edges: "Potential dependency does not establish realized propagation." There is no inferred victim count.
- No numeric thresholds exist yet. Severe labels are projected away until historical calibration (`public_severe_labels_enabled: false`).

So the station populating no dimensions is not by itself a defect. The reference fixtures leave them empty too (`structured-evidence.json`). Without reviewed effect records, severity cannot rise above the predicate's own grade, and that is the intended conservative behaviour. Blast radius matters on air in a different way: the station must never state or imply a reach it has no evidence for, and that includes naming an audience as affected.

## 6. Audiences (scope)

The six scopes are consumer, enterprise, developer, critical infrastructure, internet infrastructure and emerging technology. "An event may have multiple independently assessed scopes; don't duplicate affected counts across scopes" (v0.12 13). "Explicitly label the affected audience, geographic scope where justified" (v0.21 03). "Scope and as-of time accompany every warning" (v0.21 04).

The intent: an audience label means the evidence bears on that audience. It does not mean the audience is affected wholesale. "Provider claims are attributed; scope not inferred."

## 7. When the station may sound reassuring

- "No new reports" requires "fresh coverage-qualified monitoring, no eligible new reports; not a claim of safety" (v0.14 03). Spec rule: "Complete coverage requires a defined required-source set" (v0.21 03 line 33). "If no qualifying events and monitored coverage is current, use no new reports; otherwise unknown. Do not label the internet safe." (v0.12 13)
- "No widespread harm established" needs "explicit review", which "does not prove safety". The cryptography case uses it for "Current conditions: No widespread harm established in reviewed evidence; coverage limits visible".
- "Clear means no elevated observations in that specific dataset, not no threats." (v0.12 01)
- "A lack of new articles does not establish containment." (v0.12 13) "No recovery inferred from silence." (impact-policy)

## 8. Action urgency

The recommendation record holds "issuer, source reference, publication timestamp, affected population, exact applicable action, deadline (nullable), obligation type (recommendation, policy, requirement, unknown), validity and supersession" (v0.21 03 line 25). Rules:
- "distinguish recommendations from mandatory obligations" (03 table);
- "Highest applicable current guidance urgency; no change to either weather axis";
- the cryptography case: the companies' 2027 target "is their stated schedule, not a universal deadline". The same logic covers a KEV due date. It is CISA's deadline for the population it binds, stated as "The published remediation deadline is {date}" with its issuer, not a deadline for every viewer.

## 9. Attribution: who says what

"Every derived CICM assessment must identify PacketWeather, policy version, scope, assessment time and supporting claims. An attribution must never imply that the provider endorses our assessment." (v0.12 19; v0.21 02:112)

| Product | Spoken pattern (v0.21 02:169–177) |
|---|---|
| Conditions, outlook, Security on the 8s | "PacketWeather's assessment, based on observations from…" |
| Advisory, patch, vulnerability, bulletin | "According to an advisory from…" |
| Radar and regional | "Connectivity observations from … indicate…" |
| News, media | "Reuters reports…" / "Media coverage measured by…" |
| Local station ID, continuity | Station identity; "no fabricated external credits" |

The fixtures' derived claim reads "PacketWeather historical assessment: severe observed consequences, not evidence of malicious activity." Its credit is the evidence source (Microsoft) and `derived_by` names the station. The cryptography example: "PacketWeather assesses the separate undisclosed findings as an elevated threat watch. Do not merge the two discoveries or attribute our watch to either source."

## 10. What this means for the paused fixes (provisional)

These follow from intent alone. They will be checked against the code trace and the comparable-systems research before any change lands.

1. **Scope credit and derived attribution (#5).** Intent is explicit. Weather lines are the station's assessment ("PacketWeather's assessment, based on observations from X"). The credits for an axis are that axis's own evidence. CISA's KEV entry backs the outlook, never a Cloudflare disruption. The fix is to separate credits per axis and voice the line as the station's, not to rewrite the scoring.
2. **Provider incident → "localized incident" (#3 and the scope question).** This is the largest departure. The reference sets no predicate from provider status. The spec says incident state alone does not establish impact, and scope is not inferred. docs/08 records the station's choice to count a provider incident as observed harm for that provider's audiences. Intent allows the incident to air prominently as an attributed fact ("Cloudflare reports delays issuing SSL certificates"). It does not support turning a minor component incident into an audience-wide condition. Statuspage impact and component status may be the structured "measured consequences" the outage note asks for. That decision waits for the research on what Statuspage levels mean.
3. **"Calm, no new reports" (#3).** Allowed only when a defined required-source set for that audience is fresh and has no eligible event. The trace will show whether our "all monitors feeding an audience are current" is a defined required set, and whether advisory and KEV publication counts as a "report".
4. **KEV deadlines and enterprise urgency (#4).** KEV may set only `credible_hazard`, so a watch at most, never "action required". The due date is CISA's for the agencies it binds. Air it as "The published remediation deadline is {date}", credited to CISA, with obligation type `requirement` for U.S. federal civilian agencies and `recommendation` for everyone else. It never moves the weather.
5. **OWASP applicability (#7).** No package specifies OWASP lines on air. They are station guidance (local station phrasing, "Our advice"). Intent ("where appropriate, a practical defensive action"; "Do not render a template unless its claim predicate is supported") means advice must fit the affected product's class. A virtual patch is web-application advice, so it doesn't fit a kernel or a phone app.
6. **Weather-word strength.** The current lexicon ladder matches v0.12 13's bindings. "Scattered" needs more than one event, and "localized/isolated" fits one. Re-check it against NWS usage in the research.
