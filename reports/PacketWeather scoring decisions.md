# PacketWeather scoring decisions, 2026-12-10

Decided from three inputs:
- **Design intent** across every package: `reports/PacketWeather design intent.md`.
- **The code trace:** `reports/Scoring model trace.md`, 33 divergences (#n below) and 12 open questions (Qn).
- **Comparable systems:** `research_notes/PacketWeather design rationale refresh/comparable_scoring_systems.md`.

Each decision is recorded in docs/08 when it lands, with its reason. Settled project rules still apply. The build-time reviewed rule files are the "separate authorized editorial import" (docs/08 gap C2, the user's decision), there is no human at run time, and there are no licence gates.

## D1. Provider incidents and current conditions (#1, #3, Q3)

Statuspage's incident impact (minor/major/critical) is not evidence. Atlassian computes it from component statuses, staff can override it by hand, and 46 of Cloudflare's last 50 incidents were rated "minor". The component statuses carry the meaning (Atlassian):
- **Partial outage:** "completely broken for a subset of customers".
- **Major outage:** "completely unavailable".
- **Degraded performance:** "working but is slow or otherwise impacted in a minor way".

That is the "separately structured measured consequence" the evidence-rules outage note asks for.

- **Observed harm:** set only by a current, fresh incident with at least one affected component in `partial_outage` or `major_outage`. The air line names the provider and the component ("an isolated disruption over enterprise networks: Cloudflare reports a partial outage of its API").
- **Degraded performance only, or no component status:** the incident airs as Cloudflare's own attributed statement on the news, radar and ticker ("Cloudflare reports slow certificate issuance"). It sets no condition. It does block "no new reports", because a provider is reporting something. With complete coverage the row becomes `review_no_broad_harm`, so "no widespread disruption established", with the provider's statement beside it. The station's reviewed rule is the review (C2). This is the cryptography case's own usage (03 fixtures). The calm word is still allowed, at the calm ceiling, but never "no disruptions reported".
- **Parser:** carry each affected component's status from the Statuspage incident payload in a typed observation extension (`Facts`). The free-text `observed_impact` stays null. Verify the field against a captured response before relying on it. If a provider's feed gives no component status (status_feed RSS, GCP), its incidents are degraded-or-unknown under this rule and never set observed harm.
- **Monitoring and resolved phases:** unchanged. Recovery is still the same-event phase.

## D2. Audience for a provider (#2, Q4)

Keep the reviewed provider-to-audience table (`rules::status_provider_scopes`). The board needs a row, and the table is a reviewed build-time rule. Record the departure from 02:144 "scope not inferred" in docs/08: the table records whose customers the provider serves, it is not evidence that the audience is affected, and every line names the provider and component, so no wider reach is claimed. A component-level table is not added, which keeps the change small.

## D3. "No new reports" and its required-source set (#5, #6, Q1, Q2)

- **Required set for an audience:** the reviewed status providers mapped to it that are enabled in the deployment and whose adapter can produce observed harm (a parseable phase plus component status). Measurement-only sources (IODA) and sources whose state never parses are excluded. The set must hold at least one source, and every member must be fresh.
- **No set:** critical infrastructure and emerging technology stay unknown with reason "not covered by monitored sources". That is honest, and NCSC-FI makes the same coverage admission.
- **What counts as a report:** a report of disruption, so the harm axis only. Advisories and KEV entries are outlook evidence and do not block calm.
- **Wording:** keep "Calm, with no disruptions reported by monitored sources" (docs/08) and the footer "No report is not the same as no risk." "Calm" stays because NCSC-FI's Cyber Weather uses calm / worrying / serious and the user asked for the full weather metaphor.
- **Rejected: holding a level for 24 h, as SANS InfoCon does.** It contradicts "every predicate expires" and would keep stale labels on air.

## D4. Radar outages (#4)

Radar is not in the pod. Cloudflare marks an outage annotation verified only after manual corroboration. Keep verified annotations as observed harm with their country's scopes, and record the rule in docs/08. Unverified traffic anomalies never set a predicate.

## D5. Research and undated records (#7, #8, Q7)

- **Keep `research`** from dated advisories and CVE records. Without it, a "research advisory" can never be produced, since nothing in the spec sets it. Record a clear reason in docs/08, replacing the self-contradicting one.
- **Fix (bug #8):** undated records never count; dating them by when we received them is wrong (02:43).

## D6. KEV hazard window (#9, Q8)

Keep a "credible hazard" for a KEV addition within 7 days, only while the catalogue snapshot is fresh (fetched within 24 h; evidence-rules `fresh_hours`). Record it in docs/08 and correct the doc's false claim that the 7-day window comes from evidence-rules. It is a station rule: the 24 h is read as snapshot validity, because a hazard listed yesterday is no less credible today.

## D7. Official warning from an Emergency Directive (#10)

Keep it. An Emergency Directive in CISA's own feed is a typed document class, not free text. Record the reason.

## D8. Dead and unreachable code (#11, #12, #33)

- Remove the never-filled SSVC `watches` input.
- Conflict detection: record in docs/08 that no source pair yet yields contradictory structured claims, so `Conflict` cannot occur. Keep the variant: it is in the spec contract.
- Add a test that the runtime's and the spec's impact-policy copies are equal.

## D9. Action urgency and KEV deadlines (#15–#18, Q5, Q6)

- **Two records per KEV due date.**
  - The first is a `requirement` for U.S. federal civilian agency systems (BOD 26-04). Its population is shown and spoken.
  - The second is a `recommendation` for enterprise, citing CISA's "strongly recommends all organizations" text on the KEV page.
- **Enterprise board:** reads "ACTION RECOMMENDED", never "ACTION REQUIRED".
- **Spoken:** "CISA set a December 13 deadline for federal agencies and strongly recommends every organization fix it."
- **After the date:** "federal deadline passed Dec 10", never "overdue".
- **Urgency is our grade, from CISA's own timeline.**
  - Due 3 days after listing → `immediate`.
  - Due 14 days after listing → `accelerated`.
  - A vendor fix with no deadline → `routine`.

  The grade is labelled as the station's and never moves the weather.
- **Fix (bug #17):** KEV guidance is dropped while the catalogue is stale.
- **Applicability:** a recommendation names its product, and its audience comes from the reviewed vendor table. It is never "always enterprise" without a product.

## D10. Extended Forecast skies (#19, #20, Q10)

- **Deadlines no longer set a sky.** Days 2–3 carry the current outlook class only while its evidence is still valid that day; otherwise they show the unknown sky. Dated items (deadlines, Patch Tuesday) appear as text. This follows 03:39 and 05's "not an invented multi-day prediction".
- **Each panel names the audience its sky belongs to** ("OVER ENTERPRISE"), so no sky is global.

## D11. Credits and the station's voice (#21–#24, Q9)

- Keep current-conditions, outlook and urgency credits per axis in the publication, not merged per row.
- Each spoken or shown line carries only its own axis's credits. CISA never backs a Cloudflare disruption.
- Derived lines are the station's. Each conditions, Local Forecast and briefing page opens its assessment with the station's name: "PacketWeather's forecast, based on observations from …". Lines that follow stay in the weather register and credit their own evidence ("Cloudflare reports …").
- Replace "going by reports from …" in derived long forms.

## D12. EPSS (#25, #26)

- **Wording:** "FIRST estimates a 31 percent chance of exploitation activity in the next 30 days", with the model date on screen and the percentile beside the percentage, never alone. EPSS is never put into low/medium/high bins.
- **Not voiced for KEV-listed CVEs:** exploitation is already catalogued.
- **Card ordering by EPSS:** keep it (a ranking, not a label).

## D13. OWASP and consumer advice (#27, #28)

- **OWASP guidance:** each entry gets an applicability class (web application, server software, operating system, mobile app, network device and so on), taken from the reviewed vendor/product table. Unknown or mismatched class means no OWASP line, so no virtual patch for a kernel or a phone app.
- **Consumer actions:** the product-specific action is preferred when the category does not fit the product.

## D14. Weather words (paused item)

The ladder stays as docs/08 records it. It matches the v0.12 13 bindings and NWS-style observed vs indicated use. "Scattered" needs two or more distinct current events; one event is "isolated" (the mechanical fix already in progress).

## Rejected recommendations

- Dropping "calm" (see D3).
- A 24 h level hold (see D3).
- A "typical day" baseline. 03 "Climatology" requires calibrated baselines, which do not exist yet, and inventing one would be an uncalibrated claim.
