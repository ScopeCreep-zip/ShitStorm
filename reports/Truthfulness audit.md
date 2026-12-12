# PacketWeather truthfulness audit

**Date:** 2026-12-10, about 13:35–13:45 UTC. This was a read-only audit: nothing in the repo or the pod was changed.

## What was audited

**Live data**
- Publication revision 1078 (`/var/lib/station/publication/current.json`, created 13:35:54Z).
- `playout/as-aired.jsonl`, 1,810 rows from 04:42Z.
- `newsroom/newsroom.sqlite`, with its WAL, copied out with `docker exec … cat` and `docker cp`.
- The frames in a local capture folder (`live3/`): f001–f078, taken 13:01:07–13:11:23Z, one every 8 s, publication revisions 987–1011.

**Primary sources, fetched now with a generic User-Agent**
- CISA KEV JSON (catalogVersion 2026.12.09, released 2026-12-09T20:16:27Z, count 1,821).
- cveawg.mitre.org CVE records (14 CVEs).
- FIRST EPSS: the API, plus the bulk CSV header (`model_version:v2026.06.15, score_date:2026-12-10T12:00:21Z`).
- Cloudflare Statuspage incident `xgmf2gi54roi`.
- The MSRC update-guide API (CVE-2026-122215 and CVE-2026-142748).
- The JPCERT, CERT Polska, UK NCSC and Ubuntu notices.
- GitHub advisory GHSA-c35g-x539-955v.
- The IODA v2 events API for Tunisia.
- The articles from BleepingComputer, BBC, The Record, SecurityWeek (2) and The Hacker News (2). Dark Reading returned 403.
- The three cited OWASP cheat sheets.

Part B (the docs against the code) was done by a parallel read of `docs/08`, `docs/09`, the README, the code and the config. I re-checked these counts myself: 134 templates, 40 pod sources, 25 golden PNGs, `length_scale` 0.95, no fontdue in Cargo.lock.

---

## 1. Prioritised findings

Severity order: **on-air falsehood (A) > misattribution (M) > stale doc (D) > nit (N)**.

| # | Sev | Finding | Evidence | Cause and files to fix |
|---|---|---|---|---|
| 1 | A | **The EPSS data on air is a day old but labelled current.** At 13:35 the station showed CVE-2026-142748 (.NET) at 9.2% (`epss_date` 2026-12-09). FIRST's 2026-12-10 file, published 12:00:21Z, gives **0.99064 (99%)**. With today's file the forecast's "highest chance" line would name .NET at 99%, not Rejetto at 55%. `source_health` still says EPSS is `current`. | DB `receipts`: a single EPSS fetch at 04:42:24Z. Live CSV: `CVE-2026-142748,0.99064`. | `poll_minutes: 1440` (`intelligence/source-registry.json:69`) starts its 24 h cycle from the pod's boot time. EPSS publishes once a day at about 12:00Z, so the station can lag by up to 24 h. Freshness uses `freshness_hours: 48`. The spoken and ticker EPSS lines carry no score date. Fix: poll aligned to the publication time, or hourly with a conditional GET (`intelligence/source-registry.json`). Say the score date on air (`production/narration/forecast-lexicon.json` `evidence.epss`, `crates/products/src/forecast.rs:243-289`). Record the lag in docs/08. |
| 2 | A | **"N/A" is shown for CVSS scores that exist.** The vulnerability board shows `N/A` for CVE-2026-145693 (Exchange; Microsoft CNA gives 9.3), CVE-2026-87887 (Acronis CNA 7.5), CVE-2026-80325/80326 (Ping, CVSS 4.0 9.3), CVE-2026-139934 and CVE-2026-61500 (VulnCheck CNA 9.3 v4 / 9.8 v3.1). "N/A" tells viewers no score applies. In fact the station never fetched the record. Unknown is being shown as not applicable. | Frames f008–f013 and f056–f058. cveawg records for each CVE. | The `cve` source is the cvelistV5 *latest release* (`intelligence/source-registry.json:117`), which carries only recently changed records, so older KEV CVEs have no CVSS. The renderer maps `None` to "N/A" (`crates/renderer/src/pages/vulnerabilities.rs:91`; the same pattern is at `crates/renderer/src/pages/trends.rs:215`). Fix: show "Not stated" or "Unknown", as the patch page does, and fetch the CVE record for every KEV card. |
| 3 | A | **One incident is called "scattered disruptions".** "Right now, scattered disruptions for enterprise organizations and internet infrastructure" (Local Forecast, 12:00:08, 13:08:05, 13:10:08). The ticker says "Scattered disruptions at Cloudflare: SSL Certificate Provisioning Delays". Within the same minute, the radar and the conditions board say "**an isolated disruption**". There is exactly one event: one Cloudflare incident, rated minor, counted under two scopes. The word is stronger than the evidence, and two pages contradict each other. | as-aired 13:10:08 vs 13:10:41. Frames f052, f070, f073. Statuspage: one incident, impact `minor`. | `crates/products/src/forecast.rs:171`: `single = … group.len() == 1 && …`. With two scopes that share one event, `single` is false and the plural `localized_incident` phrase is used. `incident_statements` (`crates/products/src/forecast.rs:219-240`) always uses `provider_disruption` = "scattered disruptions at {subject}" (`production/narration/forecast-lexicon.json:36`), and there is no singular form. Fix: count distinct events across the group, and add a singular `provider_disruption_one` to the lexicon. |
| 4 | A | **"Calm … with no new reports in monitored sources" while those sources are publishing new reports.** In the same programme hour the station aired the MSRC advisory for Windows (CVE-2026-122215) on the consumer page, three Ubuntu USNs from 03:46–08:29Z, and GitHub advisories from 01:48Z. Its own tip (12:47:08) defines the phrase as "our sources have published nothing new", which is false here. | as-aired 12:00:08, 13:10:08, 12:47:08. Publication `views.advisories`. | `QUIET` (`crates/products/src/forecast.rs:98`) and the `no_new_reports` phrase. Design 03:37 means "no observed harm in complete coverage", not "nothing published". Fix: reword to "no reported disruption" or "no new incidents" in `production/narration/forecast-lexicon.json` and the education tip in `production/narration/catalog.json`. |
| 5 | A | **The internet infrastructure scope aired as "calm" with no connectivity monitor running.** At 10:08Z (rev 642) the station said "Right now, calm for consumers, enterprise organizations, developers and internet infrastructure, with no new reports in monitored sources". At that time `ioda`, `radar`, `ripe`, `azure` and `fastly` were all `disabled`. IODA's API shows a Tunisia outage running since about 2026-12-09 00:00Z (ping-slash24 and BGP). "Complete coverage" for that scope rested only on the Cloudflare and GCP status pages. | DB `publications` rev 642: `source_health` and `conditions`. IODA events API. | `crates/newsroom/src/assess.rs:192-222`: monitors are whatever is enabled. Design 03:33 asks for a defined required-source set. Since commit 082fcc7, IODA's freshness can produce calm but its outage can never raise the scope, so "calm for internet infrastructure" can air beside "Scattered trouble in Tunisia" on the same page. Fix: require an outage-class monitor before calling `internet_infrastructure` complete, and record this in docs/08. |
| 6 | A | **The "Up next" countdown is frozen.** At 13:07:55 the page said Security on the 8s "STARTS IN 0:30"; it actually started 5 s later. The start times themselves were right: 13:08:00, 13:09:30, 13:10:00, 13:10:08 and 13:11:00 all match as-aired. | Frames f049 (13:07:31) and f052 (13:07:55) are identical. | `crates/renderer/src/pages/schedule.rs` (around lines 120–135) draws `entry.starts_in_seconds` measured from the page's start, not from the current frame time. Fix: compute the countdown per frame, or drop the column. |
| 7 | M | **A federal deadline is presented as a universal instruction.** "Due December 10: the fix-by date from CISA for CVE-2026-145693, so apply the vendor's update or mitigation before then." The defensive-action card says "REQUIREMENT: CISA … per CISA". The conditions board gives enterprise "ACTION URGENCY: ACTION REQUIRED". KEV due dates bind only U.S. federal civilian executive branch agencies (BOD 26-04). The publication stores that population (`recommendation.affected_population`), but nothing on air says it. For Exchange, KEV's own notes say the permanent update is not yet available. | as-aired 13:08:50. Frames f059–f061 and f073. KEV `requiredAction` and `notes`. | `production/narration/catalog.json:1036,1048`. `crates/newsroom/src/assess.rs:250-258`: any `Obligation::Requirement` makes the scope `Required`. Design 03:25 calls for an "affected population" and the "exact applicable action". Fix: say "the deadline CISA set for U.S. federal agencies", and don't raise urgency to Required for a requirement that is out of scope. |
| 8 | M | **CISA is credited for the Cloudflare disruption.** "Right now, an isolated disruption for enterprise organizations, going by reports from Cloudflare and CISA." CISA reported no disruption; its KEV entries feed only the outlook. The same happens in the "That forecast is from Cloudflare, CISA and 3 other sources" line, which covers the station's own derived "cyber watch". | as-aired 13:00:49, 13:10:41, 13:08:05. The claim behind `conditions.enterprise` mixes current and outlook credits. | The narration attributes once for the whole board (`crates/narration/src/compile/conditions.rs` header; `production/narration/catalog.json:56,67,184,303`, "going by reports from {sources}"). Credits merge in `crates/newsroom/src/assess.rs:261-318`. Spec 02:112, 02:167, 02:171 and 02:181: derived assessments must name PacketWeather and must not attribute "our watch" to a source. docs/08:326 does not record this departure (Part B F1). Fix: credit current-condition sentences only to current evidence, and voice derived sentences as the station's. |
| 9 | M | **Calm is credited to outlook sources.** The consumer and developer "calm/no new reports" rows are credited to CVE Program, MSRC and Ubuntu. Those are advisory (outlook) sources. The status and outage monitors that actually establish calm are dropped when the two-credit allowance is already full. | Publication `conditions[consumer].credit_ids = [cve…, msrc…]`, while `evidence_unix` comes from the monitors. | `crates/newsroom/src/assess.rs:324-327`: `credit_monitors` runs after outlook credits have used up `max_display_credits`. Fix: reserve credit room for the monitors when the condition is `NoNewReports`. |
| 10 | M | **BleepingComputer is credited with "new security updates" it didn't report.** "Patch news for Microsoft: new security updates, reported by BleepingComputer, The Record and BBC News." The BleepingComputer article is "Microsoft fixes printing issues triggered by security updates", a fix for printing problems caused by the *November* updates. BBC's piece ("Businesses told to patch systems over vulnerability in Microsoft software") is about one NCSC-flagged flaw. Only The Record covers December's Patch Tuesday. | Fetched articles. Frame f033. | The news classifier groups by vendor plus the keyword "security updates" (`crates/newsroom/src/desk/`). Fix: require the article's subject, not a keyword match, before grouping. |
| 11 | M | **BBC News is named on screen but missing from the sources line.** The headline names BBC News, but the footer lists "BleepingComputer, The Record, SecurityWeek, The Hacker News". BBC sits in `overflow_credit_ids`. | Frame f033. Publication `news[3].overflow_credit_ids`. | Page credits drop overflow credits that the headline still names (`crates/products/src/`, news page credits). Fix: any outlet named in drawn text must appear in the page credits. |
| 12 | M | **OWASP guidance is applied where it doesn't fit.** "Until the fix is installed, block the known attack path with a virtual patch in a firewall or reverse proxy" (credited to the OWASP Virtual Patching Cheat Sheet) is attached to the WhatsApp client CVE-2026-23871, a *local* Linux kernel BPF race (CVE-2026-52910, AV:L), and Acronis Backup. "Keep untrusted data out of commands, queries and code…" (Injection Prevention) is attached to the .NET Framework, Cisco SEG and BIG-IP flaws, which only the vendor can fix in its own code. The cheat sheets don't say these measures apply to such products. In the frames this text was only credited on the page ("Guidance: OWASP Cheat Sheet Series"), but it is eligible to be spoken (`vulnerabilities.action`). | Publication `vulnerabilities[*].action_claim_id`. OWASP pages: virtual patching concerns web applications via a WAF. | `crates/newsroom/src/owasp.rs:56-73` picks the first CWE entry, or a category fallback, regardless of attack vector or audience (all 361 entries are `developer`). Fix: gate virtual patching to network/web attack vectors, and skip developer-only guidance for product-user cards. |
| 13 | M | **Station advice runs on from MSRC's sentence on screen.** On screen: "THE ADVISORY COVERS CVE-2026-122215. INSTALL THE LATEST WINDOWS UPDATES FROM SETTINGS, THEN RESTART." It is drawn in one paragraph, so it reads as MSRC's text. The caption correctly says "Our advice:", and the footer says "Station advice (consumer-actions-2)", which exposes an internal library id. "Reviewed advice for home users" claims a review the unattended station does not do at run time. | Frames f025 and f029. | `crates/renderer/src/pages/` (consumer layout) and `crates/renderer/src/pages/mod.rs:222`. Fix: draw station advice as its own labelled line ("Our advice: …"), and use a credit label such as "PacketWeather advice". |
| 14 | N/A-imprecise | **The router advisory drops the product.** "On the radar for home routers: a security advisory from CERT Polska. Check the router maker's website…". The advisory covers only the SDMC NME5410_MESH router (fixed in S09.44.03.105). Every router owner is told to act, and the affected model isn't named. | Frame f029. cert.pl advisory. | The consumer title claim template (`crates/newsroom/src/advisory.rs:194-201`) puts the category in place of the product. Fix: name the product when the advisory names one. |
| 15 | A-minor | **A past-due KEV date is read as an instruction.** "Fix by December 7, according to CISA" aired on December 10 (APIM, 12:02:18). The board lists due dates 2026-12-03 and 2026-12-07 with no "passed" marker. | as-aired 12:02:18. Frames f010–f012. | `crates/narration/src/compile/items.rs:123-126` says `vulnerabilities.deadline` without comparing the date to today. Fix: "CISA's deadline passed on …". |
| 16 | N | **The news.cve caption has a grammar error.** "SecurityWeek and The Hacker News **is** reporting on CVE-2026-131530." The published claim text correctly says "are". | as-aired 13:05:00 and 13:06:05. | `production/narration/catalog.json:867` ("{source} is reporting on {cve}.") has no plural form. |
| 17 | N | **The page-level "not independently confirmed" footer covers a confirmed item.** On news page 1 the footer applies to both stories, including the Cisco item, which CISA's KEV confirms. | Frame f033. | Fix: apply `unconfirmed` per item, not per page. |
| 18 | N | **EPSS precision varies between products.** The forecast says "9.7 percent" (one decimal under 10%). The vulnerability page says "0.48 percent" (09:12:15). "55 percent" is correct (0.5532). | as-aired. | `crates/products/src/forecast.rs:270-275` vs `crates/narration/src/format.rs` `percent`. Fix: use one formatter. |
| 19 | N | **"Catalog total 1,821 additions" mislabels the total.** The total is entries in the catalog, not additions. The 14-day bars, 11 vs 5 and 1,821 are all correct. | Frame f044. | `crates/renderer/src/pages/trends.rs`. Fix: label it "1,821 listings". |
| 20 | N | **The patch page names one platform for a cross-platform advisory.** "Relief for Microsoft.AspNetCore.App.Runtime.linux-arm…". The GHSA covers 23 packages on every OS. The page shows three near-duplicate rows (linux-arm 10.0.16, linux-arm 11.0.1, linux-arm64 10.0.16). | Frames f021–f022. GHSA API. | The patch view lists one row per package; fix by collapsing to one row per advisory. |
| 21 | N | **MSRC advisories carry the revision date as the publication date.** Advisories show 16:00 UTC 9 Dec; MSRC's `releaseDate` is 2026-12-08T16:00Z. 12-09 is `latestRevisionDate`. | MSRC API. | The MSRC adapter in `crates/parsers/src/adapters/` uses the revision date. Fix: label it "updated", or use `releaseDate`. |
| 22 | N | **"Scattered trouble in Tunisia" uses a "showers" word for a single measured country signal.** docs/08:238 says measured signals raise no condition. | as-aired 13:16:30. | `production/narration/catalog.json:405,1172`. |
| 23 | N | **The IODA outage start is shown as unknown although IODA states it.** `started_unix` is null, while IODA's events give a start of 1796772000 (2026-12-09 ~00:00Z). This is conservative, not false. | IODA API. | `crates/parsers/src/adapters/ioda.rs`. |
| 24 | N | **The up-next title doesn't match what aired.** The schedule says "CURRENT CONDITIONS" at 13:10:08; the page that aired was titled "Local Forecast". | as-aired 13:10:08. | Product title vs page title. |

### Part B: documentation (docs/08, docs/09, README)

| # | Sev | Statement (file:line) | Evidence | Fix |
|---|---|---|---|---|
| B1 | M | The forecast voice change is recorded as a "station improvement" (`docs/08-runtime-layout.md:326`, `:338`). It does not record the departure from 02:112, 02:167, 02:171 and 02:181: station assessments are now spoken as "going by reports from {sources}" and "That forecast is from {sources}". | `production/narration/catalog.json` `conditions.*` long forms and `conditions.forecast_sources`. `crates/narration/src/compile.rs:465-476`. | Record the departure and its reason in docs/08, or restore station attribution (see on-air finding 8). |
| B2 | M | `docs/08:326` gives the replaced v0.21 wording as "'{station}'s assessment, based on observations from {sources}: a threat watch is in effect for {scope}.'". | The package's `conditions.watch` is "A threat watch is in effect for {scope}." | Correct the quote. |
| B3 | D | Template counts: "131 templates" (`docs/08:56`), "131-template catalog" (`:101`), "61 package … 66 station templates" (`:105`), "133 templates, 18 families" (`:326`). | `production/narration/catalog.json` has **134** templates in 18 families: 61 shared with the package plus 73 station-only. `:177` correctly says 134. | Change to 134, 61 and 73. |
| B4 | D | C10 says the `conditions.localized` text is "{station}'s assessment, based on observations from {sources}: localized incidents affecting {scope}." (`docs/08:103`). | The catalog now has "Right now, {condition}, going by reports from {sources}." | Update. |
| B5 | D | C5 says `PRAGMA user_version`, `busy_timeout` 5000 ms and the `immutable_publication_update` trigger are "Not mapped yet" (`docs/08:83`). | `crates/newsroom/src/store.rs:141,182`. `crates/newsroom/src/store/schema.rs:89,103`. `docs/08:138` itself says schema 4 added them. | Remove "not mapped yet". |
| B6 | D | C7 says `config/dependencies.json` "records the version actually locked" (`docs/08:86`). | dependencies.json lists fontdue 0.9.5 as selected (`:332-339`), but Cargo.lock has no fontdue. It says Spleen is "not carried", but `assets/fonts/manifest.json` ships Spleen 2.3.0. Its gstreamer note cites a "docs/08 C4" that doesn't exist (`:368`). | Regenerate `config/dependencies.json`. |
| B7 | D | "36 keyless sources enabled" (`docs/09-deployment.md:59`). "Fetched all 36 enabled sources" (`docs/09:305`). | `nix/pod.nix:29-69` enables **40**, and `docs/09:38` lists 40. | Change to 40, or date the :305 run. |
| B8 | D | The pod uses "the shipped release data with every source disabled" (`docs/09:22`). | The pod overlays `liveSources` (`nix/pod.nix`, `nix/contract.nix:77-79`). | Fix the sentence. |
| B9 | D | "Sources with a working parser are switched on in `intelligence/source-registry.json` (`live_enabled`)" (`README.md:112`). | All 48 entries have `live_enabled: false`. The pod enables sources through `liveSources`, which `nix/host.nix:24` refuses. | Rewrite. |
| B10 | D | The empty ticker reads "No new reports from monitored sources. This is not an all-clear." (`docs/08:450`). | `crates/products/src/ticker.rs:153`: "Calm, with no new reports from monitored sources. No report is not the same as no risk." | Update. |
| B11 | D | "length scale 0.85" (`docs/08:319`). | `production/narration/tts-engine.json:18`: `length_scale` 0.95. | Update. |
| B12 | D | Not recorded in docs/08: the EPSS poll lag (on-air finding 1); calm for internet infrastructure without an outage monitor, and IODA freshness counting toward calm while its outages can't raise a scope (finding 5; Part B D2); and audience scope inferred from provider identity (`crates/newsroom/src/rules.rs:170-189` `STATUS_PROVIDER_SCOPES`, against spec 02:144 "scope not inferred"). | See the rows above. | Add decisions with reasons, or change the code (AGENTS.md: without a record, the code is wrong). |
| B13 | D | Unrecorded scope departures: KEV `Requirement` raises enterprise urgency to "Action required" whatever the affected population (finding 7). "N/A" is shown for unfetched CVSS (finding 2). | Code as cited above. | Record in docs/08, or fix the code. |
| B14 | N | The README parser list leaves out the status-feed (Azure, Okta, Fastly) and IODA adapters (`README.md:30`). | `crates/parsers/src/adapters/status_feed.rs`, `ioda.rs`. | Add them. |
| B15 | N | Decision numbering: there is no C2, C4 or C9, and C12 comes before C10. `docs/08:143` cites an undefined "gap C2 option b". `:138` cites "gap C5 option b", but C5 has no options. | `docs/08`. | Renumber, or fix the references. |
| B16 | N | `radar.outage` is quoted without its "Scattered trouble on the radar:" prefix (`docs/08:238`). | `production/narration/catalog.json:405`. | Quote it in full. |
| B17 | N | The golden frames are described as "one per catalog product plus empty, stale, overflow and alert-strip" (`docs/08:431`). | There are 25 PNGs: 17 products, plus local-forecast, extended-forecast and briefing-recap, plus 5 variants. | Mention the three forecast and recap frames. |
| B18 | N | The ceiling list leaves out `trend_easing` and `trend_steady`, which map to calm (`docs/08:331`). | `crates/narration/src/forecast.rs:212`. | Add them. |
| B19 | N | "Every template keeps its id, typed fields and attribution class" (`docs/08:326`). | `conditions.localized` fields changed from `[scope]` to `[condition, sources]`. | Qualify the sentence. |
| B20 | N | rustc 1.94.1 is given as the locked compiler (`docs/08:92`). | That holds for CI and `rust-toolchain.toml`. The Nix package builds with nixpkgs' newer rustc (`nix/station.nix:19,38`). | Say so. |

**Verified true (Part B):**
- C1 (no gates), C3 (48 entries, all disabled, contract enforcement) and C6 (`BACKLOG_MAX` 8, `ACK_KEEP` 32).
- C7's crate versions against Cargo.lock, and the "not used" list. nixpkgs 4d32be5e / nixos-26.11.
- C11 (norman-medium, `approved_voice` null).
- C13: the evidence-rules diff adds only azure, okta, stripe and fastly, and the cited test `every_official_status_page_qualifies_and_a_measurement_does_not` exists.
- The IODA threshold: overall must exceed the datasource sum by a relative 1e-9 (`ioda.rs:101,130`), with a 3600 s window and a 5-minute poll.
- Spool-file safety (`O_NOFOLLOW|O_CLOEXEC|O_NONBLOCK`, fstat, owner check), and every caller goes through it.
- As-aired corrections: `AIRED_INDEX_MAX` 2048, written via temp file, fsync and rename, live pages only.
- OWASP selection rules and snapshot figures. The consumer page wording and its local-claim credit.
- The forecast class ladder and banned words. `forecast_lines` 4.
- Toolchain 1.94.1, edition 2024. UIDs, User-Agent, and the e2e pins.
- Every test file and test name cited in the docs exists.

**Not verified:**
- The "latest stable" version claims.
- The 1,646/1,641 KEV-CWE figures.
- The live-sample counts in `docs/08:213-237`.
- The CycloneDX format.

---

## 2. Fact-check log (on-air statements against primary sources)

| # | What aired (time or frame) | Source checked | Verdict | Cause if wrong |
|---|---|---|---|---|
| 1 | CVE-2026-142748, Microsoft .NET Framework, KEV added 2026-12-09, due 2026-12-12 (f009) | CISA KEV | True | |
| 2 | CVE-2026-52910 Linux Kernel, added 12-09, due 12-12 | KEV | True | |
| 3 | CVE-2026-131530 Cisco Secure Email Gateway, added 12-09, due 12-12 | KEV | True | |
| 4 | CVE-2026-145717 F5 BIG-IP APM, added 12-09, due 12-12 | KEV | True | |
| 5 | CVE-2026-145693 Microsoft Exchange Server, added 12-07, due 12-10 | KEV | True | |
| 6 | CVE-2026-87887 Acronis Backup, due 12-17; CVE-2026-23871 WhatsApp and CVE-2026-144435 F5, due 12-23; CVE-2026-80325/80326 PingIDM, added 12-04, due 12-07; CVE-2026-61500 Rejetto, due 12-03; TYPO3 CMS, due 12-14 | KEV | True | |
| 7 | No row flagged "Known ransomware use" | KEV `knownRansomwareCampaignUse` = "Unknown" for all 13 | True (unknown kept unknown) | |
| 8 | CVSS 9.8 for CVE-2026-142748 | cveawg: Microsoft CNA, v3.1 9.8 | True (the vector carries temporal E:U, but the base score is right) | |
| 9 | CVSS 7.8 for CVE-2026-52910 | Linux CNA 7.8; a Red Hat ADP 6.4 also exists | True (the CNA score is shown and the ADP not mentioned; acceptable) | |
| 10 | CVSS 6.5 for CVE-2026-131530 | Cisco CNA 6.5 | True | |
| 11 | CVSS 9.3 for CVE-2026-145717 and 8.5 for CVE-2026-144435 | F5 CNA, v4.0 (v3.1 gives 9.8 and 6.5) | True, but the board shows no CVSS version (nit) | |
| 12 | CVSS 3.5 for CVE-2026-23871 | Meta CNA 3.5 | True | |
| 13 | CVSS "N/A" for 145693, 87887, 80325, 80326, 139934, 61500 | cveawg: 9.3, 7.5, 9.3, …, 9.3 / 9.8 | **False** | Finding 2 |
| 14 | "A 55 percent chance of exploitation for Rejetto HTTP File Server (HFS) over the next 30 days – FIRST EPSS" (ticker, f002) | EPSS 0.5532 on 2026-12-09, model v2026.06.15. The 12-10 file also has 0.5532. | True for that CVE, but **stale ranking**: on 12-10, .NET is 99% (finding 1). It also names the product rather than the CVE (nit). | Finding 1 |
| 15 | EPSS 9.2% for .NET (publication) and "9.7 percent" for APIM (12:02:18) | EPSS 12-09: 0.09176 and 0.09728. 12-10: .NET 0.99064. | True for 12-09, **stale** for 12-10 after 12:00 | Finding 1 |
| 16 | "CISA logged 11 new known exploited listings over the last 7 days … 5 in the 7 days before"; catalog 1,821; daily bars 11-26…12-09 (f044) | KEV `dateAdded` counts: Dec 3–9 = 11, Nov 26–Dec 2 = 5, count 1,821 | True (labelling nit, finding 19) | |
| 17 | Radar: Cloudflare, "SSL Certificate Provisioning Delays", Disruption, Minor, updated 12:42 (f002) | Statuspage: name matches, `impact: minor`, `status: identified`, `updated_at` 12:42:43Z, created 11:53:04Z | True | |
| 18 | "Scattered disruptions at Cloudflare" (ticker) and "scattered disruptions for enterprise organizations and internet infrastructure" | One minor incident | **Imprecise/overstated** | Finding 3 |
| 19 | "Microsoft MSRC has posted an advisory covering CVE-2026-122215"; "On the radar for Windows PCs" | MSRC: "Windows Cryptographic Services RCE", Critical, released 12-08, revised 12-09 | True (the published date is the revision date; nit 21) | |
| 20 | "On the radar for Adobe Acrobat Reader: a security advisory from JPCERT/CC"; "Update Adobe Acrobat Reader from its Help menu" (station advice) | JPCERT at260038 (APSB26-204), which itself says Help > Check for Updates | True | |
| 21 | "On the radar for home routers: a security advisory from CERT Polska" | cert.pl: SDMC NME5410_MESH only; fixed in S09.44.03.105 | Imprecise: product omitted | Finding 14 |
| 22 | "SecurityWeek and The Hacker News is reporting on CVE-2026-131530" | Both articles exist and name CVE-2026-131530 | True (grammar nit 16) | |
| 23 | "The Hacker News is reporting on CVE-2026-144435" (12:05:34) | THN article names 144435 and 145717 | True | |
| 24 | "Dark Reading is reporting on CVE-2026-142748" | Dark Reading returned 403. Its URL slug is about "NemesIIS", and The Record ties NemesIIS to CVE-2026-142748. | Unverifiable (probably true) | |
| 25 | "Patch news for Microsoft: new security updates, reported by BleepingComputer, The Record and BBC News" | BleepingComputer: a fix for printing issues. BBC: one NCSC-flagged vulnerability. The Record: Patch Tuesday record. | **Misattribution** for BleepingComputer, imprecise for BBC | Finding 10 |
| 26 | "Patch news for Siemens: new security updates, reported by SecurityWeek" | SecurityWeek: "Siemens has published 13 new advisories covering 30 vulnerabilities" | True | |
| 27 | Advisory list: UK NCSC "Active exploitation of vulnerability affecting Microsoft .NET Framework ASP.NET" (CVE-2026-142748) | NCSC page: title and CVE match | True | |
| 28 | GHSA-c35g-x539-955v: fixed 10.0.16 / 11.0.1, published 01:48 UTC 10 Dec, CVE-2026-133298 (f021) | GitHub API: published 01:48:27Z, first patched 10.0.16 and 11.0.1 | True (one platform named, nit 20) | |
| 29 | Extended Forecast: THU 1 patch deadline, FRI none, SAT 4 deadlines (f016) | KEV due dates: 12-10 = 1, 12-11 = 0, 12-12 = 4 | True ("Visibility poor" on a day with known-zero deadlines is a style choice) | |
| 30 | "Due December 10: the fix-by date from CISA … so apply the vendor's update or mitigation before then" | KEV: the date is right, but it binds U.S. FCEB agencies (BOD 26-04), and the Exchange update is not yet available | **Misattribution of scope** | Finding 7 |
| 31 | "Fix by December 7, according to CISA" (aired 12-10) | KEV due 2026-12-07 | Date true, but presented as current | Finding 15 |
| 32 | "Right now, an isolated disruption … going by reports from Cloudflare and CISA" | CISA reported no disruption | **Misattribution** | Finding 8 |
| 33 | "Right now, calm for consumers and developers, with no new reports in monitored sources" | New MSRC, Ubuntu and GitHub advisories in monitored sources | **False as worded** | Finding 4 |
| 34 | "Calm for … internet infrastructure" (10:08) | IODA: Tunisia outage ongoing since 12-09; IODA, Radar and RIPE disabled | **Calm with no outage monitor** | Finding 5 |
| 35 | "Scattered trouble in Tunisia: IODA measures a connectivity disruption" (13:16:30) | IODA events: TN ping-slash24 and BGP outages, ongoing | True (word strength nit 22) | |
| 36 | OWASP guidance, Injection Prevention: "Keep untrusted data out of commands, queries and code…" | The cheat sheet's Rule #2 says "Use a safe API" / parameterize | True as a paraphrase, misapplied to vendor products | Finding 12 |
| 37 | OWASP Virtual Patching: "block the known attack path with a virtual patch in a firewall or reverse proxy" | The cheat sheet covers interim WAF patching for web apps | True as a paraphrase, misapplied (kernel LPE, WhatsApp) | Finding 12 |
| 38 | OWASP SSRF: "allow-listed destinations, block internal and cloud metadata addresses" (F5 SSRF) | The cheat sheet covers allow-lists and the metadata services (IMDS) | True and well-matched | |
| 39 | Up next: 13:08:00 / 13:09:30 / 13:10:00 / 13:10:08 / 13:11:00 (f049) | as-aired start times | True | |
| 40 | Up next "STARTS IN 0:30" at 13:07:55 (f052) | Actual: 0:05 | **False** | Finding 6 |
| 41 | "As of 20:16 UTC 9 Dec 2026" on the vulnerability and patch pages | KEV `dateReleased` 2026-12-09T20:16:27Z | True | |
| 42 | "As of 04:42 UTC 10 Dec 2026" on trends | `kev@1796877743` fetch time | True (the fetch time, not the catalog date; acceptable) | |
| 43 | "As of 12:42 UTC" on the radar, conditions and Local Forecast | Cloudflare update 12:42:43Z | True | |
| 44 | "N of M monitored sources are reporting current data" (04:42–09:19 source-status fallbacks) | DB receipts at startup | Consistent with the receipts; not individually re-derived | |

That is 44 rows covering more than 60 individual facts: **9 false or overstated, 6 misattributed, 4 imprecise, 1 unverifiable**, and the rest true.

## 3. Systemic risks found

- **Stale data shown as current.** EPSS is polled once a day from the pod's boot time, not from FIRST's 12:00Z publication time (finding 1). Past-due KEV dates are read as instructions (finding 15). KEV, MSRC and CISA show `last_success` 04:42 because later polls return 304, which is correct.
- **Timezone and date.** All times are labelled UTC and were correct. "This afternoon" means afternoon in UTC (`crates/products/src/forecast.rs:398`), which is parochial but labelled. MSRC shows the revision date as the publication date (nit 21).
- **Rounding.** EPSS formats disagree between products (nit 18). The 55% rounding is correct.
- **Pluralisation.** "is reporting" after two outlets (nit 16). "Scattered disruptions" for one event (finding 3).
- **Station content credited to sources.** CISA credited for the disruption and for the station's derived watch (finding 8). Calm credited to advisory sources (finding 9). Consumer advice runs into the MSRC sentence on screen (finding 13). OWASP credited for guidance it doesn't support for those products (finding 12).
- **Weather words stronger than the evidence.** "Scattered" for one incident (finding 3). "Scattered trouble" for a single measured country signal (nit 22). "Action required" for enterprise, from a federal-only requirement (finding 7).
- **Calm while a monitor is down.** Internet infrastructure was called calm with every outage monitor disabled (finding 5).
- **Missing credits.** BBC News is named in the headline but absent from the sources line (finding 11).
- **Truncation that changes meaning.** The router model is dropped (finding 14). One NuGet platform stands in for 23 packages (nit 20).
- **Revision churn.** Revisions 987 to 1011 in ten minutes, and 611 `revision_takeover` substitutions in the log. This is not false in itself, but it means pages can change content mid-page.
