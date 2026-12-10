# How comparable systems compute and word levels: research for PacketWeather CICM (as of 2026-12-10)

Scope note. This note covers how real alerting, outage, prioritisation and incident-severity systems set levels, scope reach, treat missing data and word their output. It ends with recommendations for PacketWeather's current-conditions, threat-outlook, action-urgency and blast-radius outputs. Model under test: `design/PacketWeather-v0.21/03-impact.md` and `research.md`. This note does not repeat material already in the same folder:
- `impact_methodology_calibration.md`: NCISS colour ladder and factors, NCSC categories, the BOD 26-04 decision table, EPSS v5, CVSS v4, cry-wolf literature, CAP field values.
- `status_news_telemetry.md`: Statuspage enums, the 50-incident window, IODA alert fields and the `< 0.99` threshold, Radar API details.
- `vulnerability_advisory_sources.md`: KEV fields, `forensicTriage`, CISA-ADP SSVC blocks, the NVD relay role.

Where this note touches those topics it adds only new facts or corrections.

Conventions:
- **[P]** is a primary source: the issuing body's own page, document, data or specification. **[S]** is a secondary source: press, third-party mirrors, commentary.
- **fetched** means the page was retrieved and read on 2026-12-10. **search** means the claim comes from a search-result summary and the page was not opened. **ref** means the source was cited from prior knowledge and not re-fetched.
- Every URL was accessed on 2026-12-10 unless marked otherwise.
- Requests used a generic User-Agent. No user or project identity was sent.

---

## 1. SANS ISC / DShield InfoCon

### Takeaway
InfoCon is a single global index built from a published additive points rubric of vulnerability and threat properties. It has been raised to Yellow three times in the visible history since 2017. The ISC applies it to "the condition of the Internet infrastructure", not to organisations or countries. It is a cautionary example on three counts:
- It mixes potential (RCE, wormable) with media coverage (−1 when "mainstream media … has already covered issue").
- Its Green wording, "No significant new threat known", is a statement of the ISC's knowledge, not a measurement.
- Its own operators said it was designed for worm-era, internet-wide events and fits poorly with limited, clandestine threats.

### Cited findings
- **Level definitions** [P, fetched] ([ISC InfoCon](https://isc.sans.edu/infocon.html)):
  - Green: "Everything is normal. No significant new threat known."
  - Yellow: "We are currently tracking a significant new threat … Users are advised to take immediate specific action to contain the impact."
  - Orange: "A major disruption in connectivity is imminent or in progress."
  - Red: "Loss of connectivity across a large part of the internet."
  - The level shown on 2026-12-10 was Yellow.
- **Scoring rubric** [P, fetched] (same page). "A score of 6 or greater moves Infocon up to Yellow, and 10 or greater moves us to Orange." No criterion for Red is given.
  - +2 each: Slammer-like internet-wide impact; remote arbitrary code execution; no vendor patch or effective mitigation; active exploitation.
  - +1 each: affects current up-to-date software (listed twice); widely deployed; relatively easy to exploit; PoC available; affects a Microsoft OS or Adobe application; wormable.
  - −1 each: obscure or obsolete product; requires user intervention; IDS/IPS rules available; major AV can detect and clean; mainstream media has already covered it; vendor advisory with a decent workaround.
- **Purpose and scope** [P, fetched]: "The intent of the 'Infocon' is to reflect changes in malicious traffic and the possibility of disrupted connectivity." "We do not monitor particular nations or companies." It "is intended to apply to the condition of the Internet infrastructure."
- **Hysteresis and freshness** [P, fetched]:
  - "If we change the Infocon, we try to remain at the same level for at least 24 hrs."
  - Feeds "can take up to 15 minutes to update".
  - The history is partial: "Not every single event is covered."
- **Recent history** [P, fetched]: Yellow on 21–23 October 2026 (PHP CVE-2026-109618/109619), Yellow on 10–14 December 2021 (log4j), Yellow on 12 May 2017 (WannaCry).
- **Why it stayed Green for the IE "Aurora" 0-day (2010)** [P, fetched] ([ISC diary 8005, M. Hofman, 2010-01-17](https://isc.sans.edu/diary/Why+not+Yellow/8005)):
  - "no real evidence that 'aurora' is wide spread"; "we have certainly not been inundated with reports"; "no automated tools taking advantage of the exploit".
  - The affected version was two major revisions old, workarounds and AV signatures existed, and the impact was "very very low" from an internet perspective.
  - Vendors were rating the same event Critical (McAfee) and Elevated (Symantec, Trend Micro). Global indices from different issuers disagree about the same event.
- **Self-critique** [P, fetched] ([ISC diary 12796, 2012-03-15](https://isc.sans.edu/diary/ISC+Feature+of+the+Week+Infocon/12796)): an ISC reply says "the infocon was originally designed for worm and other 'internet wide' issues … we are seeing more limited and more clandestine threats". A reader observed that "the frequency of changes in status has decreased significantly over time."

### Adopt or avoid
- **Adopt** hysteresis (a minimum dwell time before relaxing a label), and published, enumerable rules.
- **Adopt** the "we have not been inundated with reports" reasoning as a coverage statement, not a safety statement.
- **Avoid** additive points that mix potential, mitigation availability and media coverage. Media coverage as a negative weight directly contradicts 03's rule that media outlook is never a severity input.
- **Avoid** a single global level. InfoCon's own history shows it barely moves (three Yellows in nine years), so it carries almost no information for any one audience.

---

## 2. NCSC-FI "Kybersää" (Cyber Weather) and other national products

### Takeaway
NCSC-FI's monthly Cyber Weather is the closest real precedent to PacketWeather. It has three published levels, **calm / worrying / serious**, with intermediate "calm or worrying" and "worrying or serious" states. It rates six phenomenon categories separately rather than giving one index, keeps a 12-month per-category history strip, and has a separate forecast with an explicit disclaimer. Its observed side rests on incident reports made to NCSC-FI plus public reporting. It openly says report volume tracks reporting activity, for example at holidays. That is a coverage caveat PacketWeather should copy. Other national products (NCSC-NL CSBN, ANSSI Panorama, CERT-EU TLR, the Canadian NCTA) are annual or biennial strategic assessments, not current-conditions products. Canada contributes a published estimative-language scale.

### Cited findings: NCSC-FI Cyber Weather
- **Format (January 2026 edition, the first in the new layout)** [P, fetched; PDF text extracted locally] ([Cyber weather, January 2026](https://www.kyberturvallisuuskeskus.fi/sites/default/files/media/file/EN_cyber%20weather_january%202026.pdf), dated 10.3.2026):
  - Audience: "primarily targeted at those who work with information security issues at different levels of organisations".
  - Scale: "Cyber weather can be: calm, worrying, serious".
  - Sections: overview ("January was rainy"); NCSC-FI tips; "Icy shower of the month" (a featured incident); per-phenomenon panels; "Cyber weather in the past 12 months"; "Cyber weather forecast".
  - The six phenomenon categories: Data breaches and leaks; Malware; Vulnerabilities; Scams and phishing; Automation and IoT; Network performance.
  - The 12-month table assigns each category per month one of: Calm, Worrying, Serious, "calm or worrying", or "worrying or serious". The two-word states are an explicit expression of uncertainty or of variation within the month.
- **Wording of observations** [P, fetched] (same PDF):
  - Report counts: "January was calm in terms of data breach reports"; "the number of reports remained moderate".
  - Explicit negatives: "No serious disruptions were observed in public communications networks in January." On hyper-volumetric DDoS: "No such cases have yet been observed in Finland."
  - Third-party facts are attributed: "According to public reporting, the attacker may have accessed approximately 31,000 electricity contract records", with bracketed reference numbers (for example [14] for Poland's report).
- **Forecast and disclaimer** [P, fetched] (same PDF):
  - The forecast "provides a summary based on previous observations and an indicative assessment of cyber threats and their likely developments in the coming months."
  - Headline: "Worrying. The volume and severity of cyber threats remain at a typical level. However, the threat landscape can change rapidly".
  - Disclaimer: "It should not be used as the sole basis for preparedness; organisation-specific information and analysis must also be considered."
- **Coverage caveat** [P, fetched] ([Cyber Weather, July 2026](https://www.kyberturvallisuuskeskus.fi/files/media/file/Cyber%20Weather%20July%202026.pdf), dated 27/08/2026): "fewer information security incidents than in a typical month were reported to the NCSC-FI … This follows the familiar summer trend seen in previous years, as the holiday season affects reporting activity."
- **Baseline language** [P, fetched] ([Cyber Weather 2026 news page, March edition](https://kyberturvallisuuskeskus.fi/en/news/cyber-weather-2026)): "The volume and severity of cyber threats remained at a typical level in March … the cyber weather continues to be rainy." The *typical* weather in Finland is "rainy", which is not calm. The baseline is a climatology, not zero.
- **Publication lag** [P, fetched]: the January 2026 issue is dated 10 March 2026 and the July issue 27 August 2026, so reports appear about 4–8 weeks after the month. The March edition's news page is dated 4 June 2026.
- **Methodology** [gap]: no published rule maps report counts to calm, worrying or serious. The levels are an expert judgement by NCSC-FI.

### Cited findings: other national products
- **Canada, National Cyber Threat Assessment 2025–2026** [P, fetched] ([cyber.gc.ca NCTA](https://cyber.gc.ca/en/guidance/national-cyber-threat-assessment-2025-2026)):
  - Estimative scale: almost no chance 1–9%; very unlikely 10–24%; unlikely 25–39%; roughly even chance 40–59%; likely 60–74%; very likely 75–89%; almost certainly 90–99%.
  - The percentages "are not derived via statistical analysis".
  - Judgements use "we assess" or "we judge". Information cutoff: 20 September 2024. The assessment is biennial.
- **NCSC-NL / NCTV, Cybersecuritybeeld Nederland (CSBN) 2026** [S, search] ([Fieldfisher summary](https://www.fieldfisher.com/en/insights/ai-accelerates-deepens-and-broadens-the-cyber-threat); [Dutch IT Channel, 2026-11-06](https://www.dutchitchannel.nl/news/764544/nctv-cyberdreiging-door-ai-neemt-toe-digitale-weerbaarheid-van-organisaties-blijft-achter)):
  - An annual strategic assessment published by the NCTV, with the headline "AI accelerates, deepens and broadens the cyber threat".
  - It has no current-conditions levels. The report itself was not opened.
- **ANSSI, Panorama de la cybermenace 2025** [P, search] ([cyber.gouv.fr](https://cyber.gouv.fr/nous-connaitre/publications/panoramas-de-la-cybermenace/panorama-de-la-cybermenace-2025/)): an annual report published 11 March 2026. It reports 3,586 security events handled in 2025, down 18% [S, search] ([Acteurs Publics](https://acteurspublics.fr/articles/leducation-la-recherche-et-la-sante-particulierement-touchees-par-la-cybermalveillance-en-2025/)).
- **CERT-EU, Threat Landscape Report 2025** [P, search] ([CERT-EU blog](https://www.cert.europa.eu/blog/threat-landscape-report-2025)): v1 dated 8 April 2026. An annual review for Union entities that tracked 174 threat actors. It has no current-level index. Its CTI Framework, which defines how CERT-EU prioritises threats, was not read.
- **ENISA Threat Landscape 2026** exists, with a methodology updated on 18 September 2026 [P, search] ([ENISA CTL methodology](https://www.enisa.europa.eu/sites/default/files/2026-09/ENISA%20CTL%20Methodology_Updated%2018%20september%202026.pdf)). Not read.

### Adopt or avoid
- **Adopt** per-category levels with no roll-up, a per-category history strip, and the two-word intermediate states ("calm or worrying") as honest ranges.
- **Adopt** separate observation and forecast sections, the "not the sole basis" disclaimer, and the explicit note that report counts vary with reporting activity.
- **Adopt** the convention that the baseline ("typical") is not calm. This matches 03's climatology requirement.
- **Avoid** NCSC-FI's unpublished mapping. PacketWeather's rules must be deterministic and published (03).
- **Avoid** "calm" as a word for "few reports to us". NCSC-FI's calm is a report-volume judgement inside a defined reporting system. PacketWeather has no reporting system, so its calm needs a defined source set (see recommendation c).

---

## 3. Symantec ThreatCon, IBM/ISS AlertCon and other industry indices

### Takeaway
The vendor indices were DEFCON-style 1–4 global scales, set at vendor discretion from the vendor's own telemetry. The top level was almost never used. When it was, it was by accident: Symantec's erroneous ThreatCon 4 in 2007 was blamed on "product testing". Vendors disagreed with each other and with ISC about the same event. None published criteria or verification. They faded without formal retirement, surviving only as console widgets. The broader lesson comes from the US Homeland Security Advisory System: a single colour scale that is not tied to specific actions gets ignored, and in practice it can only ratchet upward.

### Cited findings
- **ThreatCon** [S, fetched] ([The Register, 2007-09-25](https://www.theregister.com/2007/09/25/symantec_internet_meltdown_false_alarm/)):
  - The scale runs from one ("all calm on the Western Front") to four ("meltdown") and is modelled on DEFCON. Symantec decided the level "based on the patterns of attacks it monitors."
  - The erroneous "DeepSight Increased ThreatCon from 1 to 4 Alert" was reverted within about an hour and blamed on product testing.
  - Symantec "has never issued a genuine ThreatCon 4". The last Level 3 was May 2004 (Sasser).
- **Conflicting history** [S, search] (eWeek via search): Level 4 for MyDoom.M in July 2004 and a Level 3 for WMF. This conflicts with The Register. Level definitions [S, search] ([ITWeb](https://www.itweb.co.za/article/symantec-raises-threatcon-to-level-three/nWJad7b8Ny8qbjO1)): Level 3 means "an isolated threat to the computing infrastructure is currently under way"; Level 4 means "extreme global network incident activity is in progress".
- **Residual widget** [P, search] ([Broadcom KB 162151](https://knowledge.broadcom.com/external/article/162151/how-do-we-turn-off-the-threatcon-indicat.html)): the KB explains how to turn off the ThreatCon indicator in the Data Center Security console. I found no formal discontinuation notice.
- **IBM X-Force (ISS) AlertCon**: a four-level indicator shown in QRadar/JSA dashboards, with level 1 "Normal threats" [P, search] ([Juniper/HPE JSA docs](https://www.juniper.net/documentation/us/en/software/jsa7.5.0/jsa/topics/concept/jsa-user-internet-threat-information-center-dashboard.html)). The page redirected and the full table was not retrieved.
- **Lessons from the US colour scale (HSAS, 2002–2011)** [S, search]:
  - Schneier: levels were vague and did not map to actions, and lowering a level was politically impossible ([Schneier, 2011](https://www.schneier.com/essays/archives/2011/01/why_terror_alert_cod.html)).
  - Heritage: the level changed 17 times in eight years and was never reduced to low or guarded ([Heritage](https://www.heritage.org/homeland-security/report/national-terrorism-threat-level-color-coded-system-not-missed)).
  - HSAS was replaced by NTAS in 2011.
  - CFR noted the resemblance of the 2016 Cyber Incident Severity Schema to HSAS ([CFR](https://www.cfr.org/articles/no-white-house-did-not-create-color-coded-alert-system-cyber)).

### Lessons for global indices
1. Discretionary single-issuer levels with unpublished criteria cannot be checked, and they disagree across vendors.
2. A top level reserved for "meltdown" is never used legitimately, so the scale collapses to one or two values.
3. Without decay rules the level only ratchets up (HSAS). With decay rules but no evidence, it sits at the bottom (InfoCon). Either way it stops carrying information.
4. Levels that are not tied to an action for a named audience get ignored.

All four support 03's ban on a global storm index.

---

## 4. Internet-outage reporting: Cloudflare Radar, IODA, ThousandEyes, Downdetector

### Takeaway
All four separate *detection* (an algorithmic anomaly) from *confirmation* (corroboration). All of them scope by named entity (country, sub-national region, ASN, provider, application) rather than by an invented headcount.
- **Cloudflare** marks an entry "verified" only after manual corroboration across several of its own datasets or third parties such as IODA. Unverified anomalies "may be false positives".
- **IODA** combines BGP, active-probing, telescope and Google-traffic signals per country, admin-1 region and ASN. Agreement between signals raises confidence multiplicatively. IODA says it "alone cannot determine the cause".
- **ThousandEyes** excludes very short or small events and does not class third-party reachability problems as the application's outage.
- **Downdetector**, by its owner's own account, "does not actually detect outages". It mirrors user complaints against a baseline and spills over onto unaffected providers.

So the provider-side signal (status page, BGP, probes) and the user-side signal (complaints) are distinct evidence types, and neither alone establishes user-facing harm for a named audience.

### Cited findings
- **Cloudflare Radar** [P, fetched] ([Radar glossary, "Internet outages"](https://developers.cloudflare.com/radar/glossary/)):
  - Outages are "notable drops in traffic"; anomalies "represent an algorithmically-observed anomalous drop".
  - A traffic drop is "an early warning signal that an Internet outage may be underway".
  - Verification: "If a given entry is marked as verified, it means that we have manually corroborated the observed drop". Corroboration can come from provider social-media or status posts, news, or IODA.
  - Scope: "Outages may be sub-national or national in geographic scope, or may impact one or more ASNs." Listed causes include power outages, cable damage, weather and government-directed shutdowns.
- **Cloudflare anomaly feed** [P, fetched] ([Cloudflare blog, 2023-09-26](https://blog.cloudflare.com/traffic-anomalies-notifications-radar/)):
  - Anomalies come from an internal detector. If manual review finds the drop in multiple Cloudflare datasets or in third-party data such as IODA, "we will mark it as verified". The API status is otherwise `UNVERIFIED`, and "Unverified anomalies may be false positives".
  - Scope type is `LOCATION` or `ASN`. Notifications cover anomalies, confirmed outages, route leaks and hijacks, per country or ASN.
- **IODA** [S/P, fetched] ([APNIC blog by the IODA team, 2024-09-11](https://blog.apnic.net/2024/09/11/ioda-internet-outage-detection-and-analysis/); written by the project team, so treated as near-primary):
  - Signals:
    - BGP visibility is "the number of /24 blocks that are seen by at least 50% of the peers at the route collectors".
    - Active probing covers IPv4 /24s in 10-minute rounds.
    - The telescope measures unsolicited background traffic.
    - Google Transparency Report data is "heavily normalized", with a lag of two hours or more.
  - Signals are computed per economy, ASN and admin-1 region.
  - Outage score: "the magnitude of the difference between the expected and observed values". When several signals drop together, "the outage scores are combined multiplicatively to reflect the much greater likelihood of the outage being genuine."
  - Caveats:
    - "IODA alone cannot determine the cause of an outage."
    - Mobile endpoints often do not answer probes, so the Pakistan 2024 shutdown was missed.
    - Seasonal variation caused missed flags before improved methods were deployed.
    - The telescope is weak where background traffic is sparse (Vanuatu).
    - "Significant outages are manually verified before public announcement."
- **IODA signal agreement is falling** [P, search] ([FOCI 2026 paper](https://www.petsymposium.org/foci/2026/foci-2026-0015.pdf)): the share of government shutdowns showing drops in all three IODA signals fell to 51.8% in 2022–2024, from over 94% in 2018–2021. "All signals agree" is becoming a weaker requirement to rely on.
- **ThousandEyes Internet Outages** [P, search; the FAQ and map pages returned 403] ([ThousandEyes outages FAQ](https://www.thousandeyes.com/outages/faq); [Network Outages docs](https://docs.thousandeyes.com/product-documentation/internet-insights/int-screens/int-network-outages)):
  - Network outages are counted in router interfaces; application outages in servers.
  - Outages under five minutes involving fewer than five servers are excluded from the public map.
  - An application outage "may be due to a third-party outside of the provider preventing reachability of the application. In that case, it would not be categorized as an 'outage' incident."
  - Node size shows scope. Detection uses network- and application-layer results from ThousandEyes agents' tests.
- **Downdetector** [S, fetched] ([The Star, 2026-11-22, republishing the NYT of 2026-11-19](https://www.thestar.com.my/tech/tech-news/2026/11/22/when-downdetector-warns-of-an-outage-some-hear-it-crying-wolf)):
  - Ookla says Downdetector "does not actually detect outages". It counts complaints and page visits and shows a spike only when complaints are "significantly higher than the base line". It no longer monitors social media.
  - An Ookla analyst: "We are a mirror of consumer perception and experience … no single data point or data source gives a complete picture."
  - Spillover: during the February 2024 AT&T outage, Verizon and T-Mobile showed spikes while operating normally.
  - AWS: "Downdetector routinely shows false positives."
  - The baseline is described as typical report volume by time of day over the previous year [S, search, third-party mirror of the help page] ([mirror](https://1-12b.pages.dev/help/guides/how-does-downdetector-determine-if-theres-an-incident)). downdetector.com itself could not be fetched.

### Adopt or avoid
- **Adopt** two-stage evidence: a detected anomaly may not raise current conditions until it is corroborated by an independent source or the provider itself.
- **Adopt** entity-typed scope (location ISO code, admin-1, ASN, provider component) with the source's own unit.
- **Adopt** a minimum-duration and minimum-extent filter, as ThousandEyes does, for audience-level conditions. Exact numbers are calibration items.
- **Adopt** the exclusion of third-party reachability from a provider's own outage.
- **Avoid** Downdetector-type complaint volume as harm evidence. At most it belongs in media/attention, which 03 already isolates.
- **Avoid** voicing IODA scores. They are unbounded magnitudes. See the earlier note.

---

## 5. Statuspage practice (Atlassian)

### Takeaway
Atlassian defines component statuses in terms of customers, but incident impact is a **computed colour label derived from component statuses**, and operators can **manually override** it.
- "Minor" covers anything from one component "slow or otherwise impacted in a minor way" to a component "completely broken for a subset of customers".
- "Critical" means every affected component is in major outage. It says nothing about consequence class.

So a provider's "minor" incident *can* include customer-facing failure for some customers (partial outage), or only slowness (degraded performance). The component status, not the impact label, is the evidence that discriminates.

### Cited findings
- **Component status definitions** [P, fetched] ([Atlassian, "What is a component"](https://support.atlassian.com/statuspage/docs/what-is-a-component/)):
  - Degraded performance: "the component is working but is slow or otherwise impacted in a minor way" (example: an unusually high amount of traffic).
  - Partial outage: "when they are completely broken for a subset of customers."
  - Major outage: "when they are completely unavailable."
- **Incident impact rules** [P, fetched] ([Atlassian, "Top-level status and incident impact calculations"](https://support.atlassian.com/statuspage/docs/top-level-status-and-incident-impact-calculations)). The rules are applied "in a if/else structure":
  - All operational → None.
  - All affected components major outage → Critical.
  - All partial outage → Major.
  - Any major outage → Major.
  - Any partial outage → Minor.
  - All or any degraded → Minor.
  - Any under maintenance → Maintenance.
  - Override: "You can override incident impact by going to the incidents tab > view incident".
  - Colours: None black, Minor yellow, Major orange, Critical red, Maintenance black. The article gives no customer-impact definitions for the impact labels.
- **Top-level page status** [P, fetched] (same article):
  - Any partial outage across two or more components → "Minor Service Outage".
  - Any major outage → "Partial System Outage".
  - The page-level wording therefore *understates*: one fully unavailable component reads as "Partial System Outage".
- **Observed practice** (earlier note, `status_news_telemetry.md`): 46 of Cloudflare's last 50 incidents were "minor", against 31 minor and 10 critical at GitHub. Providers use the scale differently.
- **The Atlassian developer Sev 1–3 scheme is separate** and should not be conflated [P, search] ([Atlassian app incident severity levels](https://developer.atlassian.com/developer-guide/app-incident-severity-levels/)).

### Answer to "does a provider minor incident imply customer-facing harm?"
Not necessarily.
- "Minor" + any component in `partial_outage` → yes, by Atlassian's definition: completely broken for a subset of customers.
- "Minor" with only `degraded_performance` → impaired service ("slow or otherwise impacted in a minor way"), which is customer-facing but low-consequence.
- "Minor" with no components attached (impact set manually) → unknown scope.
- Because impact can be overridden, the label alone is never sufficient evidence.

---

## 6. Vulnerability prioritisation: SSVC, KEV, BOD 26-04, EPSS, CVSS v4, Vulnrichment

### Takeaway
- **BOD 26-04 obligations.** Only agency assets in federal information systems are obligated. National security systems and certain DoW and IC systems are excluded, and so are contractors unless their contract says otherwise. The directive text itself says nothing to non-federal organisations.
- **What CISA tells everyone else.** That message is on the KEV catalogue page: "CISA strongly recommends all organizations review and monitor the KEV catalog" and prioritise remediation, and "strongly recommends all stakeholders include a requirement to immediately address KEV catalog vulnerabilities". The page also says BOD 26-04 binds only FCEB agencies.
- **Due dates in practice.** Live KEV data since 10 June 2026 shows due dates of exactly 3 days (160 entries: 132 with forensic triage Yes, 28 with No) or 14 days (44 entries, all forensic triage No).
- **SSVC page lag.** CISA's own SSVC page still describes the 2020-era five-value deployer tree (Track / Track* / Attend / Act). The BOD 26-04 response model (FSU / 60D / 14D / 3D / 3DF) lives on the CERT/CC SSVC site.
- **EPSS wording.** FIRST says to show EPSS as the probability, formatted as a percent and paired with the percentile, for example "15.3% (92nd)". It says not to bin it.
- **CVSS v4.** FIRST says CVSS-B "should not be used alone to assess risk".

### Cited findings
- **BOD 26-04** [P, fetched] ([CISA BOD 26-04](https://www.cisa.gov/news-events/directives/bod-26-04-prioritizing-security-updates-based-risk)):
  - Scope: "applies to agency assets in any 'federal information system'". "Unless directed by the governing procurement contract, this Directive does not apply to contractors". National security systems and certain DoW and IC systems are excluded.
  - Phases: Phase I is immediate. Phase II comes within 60 days (process update). Phase III comes within 180 days: remediate per Table 1, tag exposed assets, and report IPs. That falls on about 7 December 2026 (inference from the 10 June issue date).
  - Clock: "Whichever event occurs first starts the remediation timeline" (KEV addition, or the agency's own identification in CDM).
  - The three-day class requires that agencies "carry out a forensic triage of the asset".
  - It "supersedes and hereby revokes" BOD 22-01 and BOD 19-02. "The criteria for CISA to include a vulnerability in the KEV Catalog remain unchanged."
  - Table 1 is an image and could not be read. The decision table below is from the CERT/CC implementation.
- **BOD 26-04 decision table** [P, fetched] ([CERT/CC SSVC, CISA response model](https://certcc.github.io/SSVC/howto/cisa_response/)):
  - Inputs: In KEV, Publicly Exposed, Automatable, Technical Impact (partial/total).
  - Outcomes: FSU ("next time the vulnerable asset receives a scheduled major upgrade or rebuild"), 60D, 14D, 3D, and 3DF ("Remediate within 3 days and forensically triage the asset").
  - Every KEV row is 14D, 3D or 3DF. For example, KEV/not exposed/not automatable/partial → 14D, KEV/exposed/automatable/partial → 3D, and KEV/exposed/not automatable/total → 3DF.
  - Non-KEV rows are FSU, 60D, 14D or 3D, never 3DF.
  - The page does not address non-federal organisations.
- **KEV page** [P, fetched] ([CISA KEV](https://www.cisa.gov/known-exploited-vulnerabilities)):
  - Inclusion criteria: an assigned CVE ID; "reliable evidence that the vulnerability has been actively exploited in the wild"; and a clear remediation action.
  - Scanning, research and public PoC alone do not count as active exploitation.
  - Non-federal guidance as quoted in the takeaway. FCEB agencies are "required to remediate vulnerabilities in the KEV catalog within prescribed timeframes".
- **KEV live data** [P, fetched; computed locally] ([KEV JSON](https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json), catalogVersion 2026.12.09, 1,821 entries). For entries added on or after 2026-06-10, the pairs (dueDate − dateAdded, forensicTriage) are:
  - (3, Yes): 132
  - (3, No): 28
  - (14, No): 44
  - There is no forensic-triage "Yes" with 14 days and no other offset.

  Inference, unverified against Table 1: the catalogue due date is one per-CVE date, while BOD 26-04 outcomes also depend on per-asset exposure. The published `dueDate` therefore cannot equal every agency's deadline for every asset. Treat it as "CISA's listed federal due date", not as a universal deadline.
- **CISA SSVC page** [P, fetched] ([CISA SSVC](https://www.cisa.gov/stakeholder-specific-vulnerability-categorization-ssvc)):
  - Five values: Exploitation status, Technical impact, Automatable, Mission prevalence, Public well-being impact.
  - Track: "does not require action at this time", remediate within standard timelines.
  - Track*: "specific characteristics that may require closer monitoring for changes".
  - Attend: "requires attention from the organization's internal, supervisory-level individuals", remediate sooner than standard.
  - Act: "requires attention from … supervisory-level and leadership-level individuals", remediate as soon as possible.
  - No BOD 26-04 update and no last-updated date are shown.
- **Vulnrichment / CISA ADP** [P, fetched] ([cisagov/vulnrichment README](https://github.com/cisagov/vulnrichment)):
  - Every analysed CVE gets three SSVC decision points: Exploitation, Automatable, Technical Impact.
  - Higher-risk CVEs may get CWE and/or CVSS "where possible". CPE addition stopped on 10 December 2024. KEV entries get a KEV block.
  - "At no point will CISA overwrite the originating CNA's data". If a CNA later supplies CWE/CVSS/CPE, CISA drops its own. The flowcharts are "subject to change".
  - The ADP SSVC is CISA's assessment, attributable to CISA (role "CISA Coordinator" in the data; see the earlier note). It is not CVE-program fact.
- **EPSS communication** [P, fetched] ([FIRST, "Probability, Percentiles, and Binning"](https://www.first.org/epss/articles/prob_percentile_bins)):
  - For a single score, "that value should be the probability score (not the percentile)", shown as a percent. "The percentile should be communicated with the probability", as in "15.3% (92nd)".
  - Percentiles are relative to all scored CVEs. A subset percentile must be clearly labelled.
  - Probabilities can "dampen the significance": a 10% score means about one in ten such CVEs is expected to see exploitation activity within 30 days.
  - EPSS does not use bins. Bins are subjective cut-offs.
  - The FIRST user-guide URL returned 404 today.
- **CVSS v4** [P, fetched] ([FIRST CVSS v4.0 User Guide](https://www.first.org/cvss/v4.0/user-guide)):
  - Section "CVSS Base Score (CVSS-B) Measures Severity, not Risk": base scores "should not be used alone to assess risk".
  - Base scores should be supplemented with Environmental and Threat metrics. "The application of Environmental and Threat metrics is the responsibility of the CVSS consumer." NVD typically provides only CVSS-B.

---

## 7. Incident severity frameworks: NCISS, UK NCSC, EU NIS CG / CSIRTs, ENISA, EuRepoC

### Takeaway
New in this note: the **EU NIS Cooperation Group Cybersecurity Incident Taxonomy (2018)**, the reference for the CSIRTs network, splits severity into two fields that match PacketWeather's design closely:
- **Severity of the threat** (High / Medium / Low) is defined as "the potential impact, the risk associated with the threat".
- **Severity of the impact** (Red / Yellow / Green / White) is national, real-world disruption.

It adds **sectors impacted** and a 6-hour **outlook** (Improving / Stable / Worsening). It also says cascading effects should not change the *sector* label but raise the *impact* level. In contrast:
- The UK NCSC categories mix risk and early indications into the same ladder as realized impact. Category 6 "Localised" means an attack on an individual, or preliminary indications against an SME.
- NCISS's Potential Impact is "a best guess estimate", precomputed from users, revenue and population.
- None of these three publishes a confidence field.

### Cited findings
- **NIS CG Cybersecurity Incident Taxonomy, CG Publication 04/2018** [P, fetched; PDF text extracted locally] ([European Commission PDF](https://ec.europa.eu/information_society/newsroom/image/document/2018-30/cybersecurity_incident_taxonomy_00CD828C-F851-AFC4-0B1B416696B5F710_53646.pdf)):
  - Structure: Nature (root cause category; severity of the threat) and Impact (sectors impacted; severity of the impact; outlook).
  - Severity of the threat "is used to indicate, from a technical perspective, the potential impact, the risk associated with the threat". High, Medium and Low are each defined as potential impact. Its factors include likelihood, mitigation effort, potential damages and rate of spreading.
  - Severity of the impact covers "nationally, in the real world, for society and/or the economy … the level of disruption for the country or a large region". The scale is Red "very large impact", Yellow "large impact", Green "minor impact", White "no impact".
  - Its factors include health and safety, economy, daily-life disruption, cascading effects, and also "Media impact and coverage" and "Political impact and significance".
  - Cascading effects: "cascading effects between sectors should not be considered here" for the sector label, but would "give it a high level (red e.g.) of impact across society". Many minor incidents together may justify a higher level.
  - Outlook: "Improving – Severity of impact is expected to decrease in the next 6 hours", plus Stable and Worsening.
  - Worked example: "[system-failures (maintenance error), low; energy-electricity (power plant), red, worsening]". Low threat severity and red impact coexist.
  - The document has no "unknown" value for either severity field.
- **UK NCSC categorisation** [P, fetched] ([NCSC](https://www.ncsc.gov.uk/information/categorising-uk-cyber-incidents)). The full definitions are in the earlier note. New points:
  - Category 6 Localised: "A cyber attack on an individual, or preliminary indications of cyber activity against a small or medium-sized organisation."
  - Category 5: "A cyber attack on a small organisation, or which poses a considerable risk to a medium-sized organisation, or preliminary indications of cyber activity against a large organisation or the government."
  - The NCSC considers "the severity of the incident and its potential impact on the UK". Only the NCSC and UK law enforcement categorise.
  - There is no confidence field and no statement on re-categorisation.
- **NCISS** [P, fetched] ([CISA NCISS](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss)):
  - "Functional impact is a measure of the actual, ongoing impact to the organization."
  - Potential Impact "estimates the overall national impact resulting from a total loss of service", "calculated in advance wherever possible" from authorised users, revenue or budget, and customer base or population served. It "should be treated as a best guess estimate".
  - On confidence, the only statement is "The use of several discrete, verifiable inputs lessens the impact from any individual analytical factor".
  - It is "not currently designed to support cases where multiple correlated incidents may increase overall risk". "Severity levels in the NCISS map directly to CISS levels", and a transition is "forthcoming".
  - The 0–5 numbering in the brief is the CISS numbering (Level 5 Emergency/black … Level 0 Baseline/white) [ref, not re-fetched]. NCISS splits Baseline into Minor (blue) and Negligible (white); see the earlier note.
- **ENISA Reference Incident Classification Taxonomy (January 2018)**: based on eCSIRT.net. It is a *type* taxonomy (abusive content, malicious code, information gathering, intrusion attempts, intrusions, availability, information content security, fraud, vulnerable, …) with no severity. It is maintained on GitHub by a working group of more than 50 people [P, search] ([ENISA](https://www.enisa.europa.eu/publications/reference-incident-classification-taxonomy)). The type list also appears in the NIS CG PDF above [P, fetched].
- **EuRepoC** [P, fetched] ([EuRepoC methodology](https://eurepoc.eu/methodology/)): "Our Cyber intensity indicator measures the severity of a cyber incident" from the duration of the incident and its effects plus target criticality. The formula is published only as an image. Potential versus actual effects, unknown handling and attribution confidence are not described on the page; the codebook was not read.

### Adopt or avoid
- **Adopt** the NIS CG split of threat severity (potential) from impact severity (realized) as external validation of 03's split. Its Outlook field corresponds to PacketWeather's recovering and worsening trend.
- **Adopt** sector-impacted labels as a scope dimension.
- **Avoid** NIS CG's media and political factors in impact severity. 03 forbids them.
- **Avoid** NIS CG's lack of an Unknown value.
- **Avoid** the NCSC's "preliminary indications" in a *realized* ladder.

---

## 8. Weather-warning practice: NWS watch/warning/advisory, impact-based tags, CAP

### Takeaway
- **Warnings** are triggered by a hazard "imminent or already happening".
- **Watches** are triggered when "conditions are favorable", with occurrence or timing uncertain.
- **Advisories** cover hazards below warning criteria that "may become a nuisance".
- **Source tags** separate "RADAR INDICATED" (suggested, unconfirmed) from "OBSERVED" (confirmed by radar or reliable reports).
- **Damage tags** escalate only when a hazard is "likely ongoing". The top tier (CATASTROPHIC / EMERGENCY) is reserved for extreme cases.
- **Advisory wording.** NWS research found the word "Advisory" widely misunderstood, so NWS is replacing Advisory headlines with plain-language hazard headlines, "no earlier than calendar year 2025". I found no implementation confirmation.
- **CAP Unknown values.** CAP gives Unknown for urgency, severity and certainty, and "Past" for urgency when action is no longer required.

### Cited findings
- **Flood products** [P, fetched] ([NWS flood watch/warning](https://www.weather.gov/safety/flood-watch-warning)):
  - Warning, "Take Action!": "issued when the hazardous weather event is imminent or already happening."
  - Watch, "Be Prepared": "issued when conditions are favorable for a specific hazardous weather event to occur."
  - Advisory, "Be Aware": "issued when a specific weather event that is forecast to occur may become a nuisance."
- **Heat products** [P, fetched] ([NWS heat](https://www.weather.gov/safety/heat-ww)):
  - Extreme Heat Warning: "extremely dangerous heat conditions are expected or occurring".
  - Watch: "conditions are favorable", with timing uncertain.
  - Heat Advisory: "dangerous heat conditions that are not expected to reach warning criteria."
- **Winter products** [P, fetched] ([NWS LWX warnings defined](https://www.weather.gov/lwx/WarningsDefined)): Winter Storm Watch is "the potential for significant and hazardous winter weather within 48 hours". Warning is "occurring or imminent". The Hazardous Weather Outlook covers days 1–7.
- **Impact-based event tags** [P, fetched] ([NWS Understanding Event Tags](https://www.weather.gov/impacts/understanding)):
  - "RADAR INDICATED: A dangerous weather hazard is suggested by radar but is not confirmed."
  - "OBSERVED: Evidence of an ongoing dangerous weather hazard is confirmed by radar or reliable reports" (spotters, law enforcement, media, credible observers).
  - Base: no tag. CONSIDERABLE: "an unusually dangerous weather hazard … is likely ongoing". CATASTROPHIC: "capable of catastrophic damage and a severe threat to human life is likely ongoing", issued as "TORNADO/FLASH FLOOD EMERGENCY". DESTRUCTIVE applies to severe thunderstorms.
  - Tags marking especially serious impacts trigger Wireless Emergency Alerts [P, fetched] ([NWS impacts](https://www.weather.gov/impacts/)).
- **Hazard Simplification** [P, search/fetched]:
  - "Social science research confirmed widespread misunderstanding around the 'Advisory' term" [P, search] ([NWS Haz Simp FAQ](https://www.weather.gov/media/notification/haz_simp_faq_sheet.pdf)).
  - Plain-language headlines will start with the hazard name in capitals [P, search] (same FAQ).
  - Implementation "no earlier than calendar year 2025" [P, fetched] ([NWS LWX NoAdv](https://www.weather.gov/lwx/NoAdv)). Current status: unconfirmed.
- **CAP 1.2** [P, fetched] ([OASIS CAP 1.2](https://docs.oasis-open.org/emergency/cap/v1.2/CAP-v1.2-os.html)):
  - Urgency: Immediate, Expected ("within next hour"), Future, Past ("Responsive action is no longer required"), Unknown ("Urgency not known").
  - Severity: Extreme, Severe, Moderate, Minor ("Minimal to no known threat to life or property"), Unknown.
  - Certainty: Observed ("Determined to have occurred or to be ongoing"), Likely (p > ~50%), Possible (p ≤ ~50%), Unlikely (p ~ 0), Unknown.
  - msgType: Alert, Update, Cancel, Ack, Error.
  - responseType includes Prepare, Monitor, AllClear and None. "Assess … SHOULD NOT be used in public warning applications".
  - CAP also carries `sender`/`senderName` and per-info `audience` and `area` [ref/fetched: the audience and area definitions were fetched; sender fields are from the spec, not re-quoted].

### Mapping to PacketWeather
- **Threat outlook:**
  - "watch" means conditions are favourable or the hazard is credible (NWS watch).
  - "scoped warning" means current activity or an official warning (NWS warning: imminent or occurring).
  - "research advisory" corresponds to NWS advisory, whose name NWS itself is retiring because it confuses people. Consider a plain-language headline ("RESEARCH: …").
- **Current conditions** corresponds to CAP certainty = Observed. NWS's OBSERVED versus RADAR INDICATED split corresponds to provider-confirmed versus detector-indicated evidence.
- **CAP "Past"** must not be used when a KEV due date passes. Action is still required; only the federal deadline has elapsed.

---

## Synthesis for PacketWeather

### (a) What should set "localized incident" for an audience
**Recommendation.** Require an affirmative, provider-authored or corroborated statement that a customer-facing function failed for some users of a component mapped to that audience.
- **Statuspage:**
  - `partial_outage` or `major_outage` on a component that the reviewed registry maps to the audience qualifies. Atlassian defines these as "completely broken for a subset of customers" and "completely unavailable".
  - `degraded_performance` alone does **not** set localized incident. Atlassian defines it as "working but … slow or otherwise impacted in a minor way". Carry it as an attributed factual card ("GitHub reports degraded performance for Actions") with no condition change, and keep current conditions as they were, for example "no widespread harm established".
  - Incident `impact` must never be an input. It is derived from component statuses, can be overridden by hand, and is used inconsistently between providers (Cloudflare marks 46 of 50 as minor). Use only the component statuses attached to the incident.
  - An incident with no components attached means scope unknown, and gives a factual card only.
  - `maintenance` and `under_maintenance` never count.
  - `impact = critical` does **not** imply severe observed. It means every affected component was in major outage. 03 requires a documented consequence class for severe.
- **Other sources.** A Radar or IODA anomaly qualifies only when it is verified (Cloudflare "verified", or IODA's manual verification) *and* the scoped location or ASN is mapped to an audience, for example internet infrastructure for a country or ASN. An unverified anomaly may only show as "under investigation" coverage text.
- **Exclusions.** Third-party reachability problems are not the provider's incident (the ThousandEyes rule). Complaint volume (Downdetector) never qualifies.
- **Justification.** Every system reviewed separates detection from confirmation. The Statuspage definitions are the only ones in the chain that say "customers", and they say it at component level, not at impact level.

### (b) How to phrase and grade action urgency from KEV due dates
- **Obligation type:**
  - `requirement` only for audience "US federal civilian (FCEB) systems", citing BOD 26-04.
  - `recommendation` for every other audience, citing the KEV page: "CISA strongly recommends all organizations review and monitor the KEV catalog" and prioritise remediation.
  - Never present the due date as a general deadline.
- **On-air template:** "CISA lists [product] [CVE] as exploited in the wild. US federal civilian agencies must fix it by [date] under directive BOD 26-04. CISA strongly recommends every organisation prioritise it."
  - When `forensicTriage = Yes`, add: "Federal agencies must also check affected systems for compromise."
- **Grade by the authoritative federal timeline, not by an invented scale:**
  - 3 days with forensic triage → "act now and check for compromise".
  - 3 days → "act now".
  - 14 days → "act soon".
  - No KEV entry but a vendor-stated urgency → that vendor's wording.
  - Otherwise → routine.
  - Label each grade as derived ("PacketWeather urgency, from CISA's federal timeline") and show the source date.
- **After the due date:** say "the federal deadline passed on [date]; the flaw remains exploited". Do not use CAP "Past" and do not say "overdue" to the public.
- **Asset caveat:** BOD 26-04 outcomes depend on asset exposure (CERT/CC table), so the catalogue's single `dueDate` is "CISA's listed due date", not every agency's deadline.
- **Justification:** CISA's own split of "required" from "strongly recommends", the live 3/14 offsets, and the CISA-SSVC Track→Act language ("as soon as possible", "sooner than standard").

### (c) When "calm / no new reports" is honest
- Define coverage per audience as a named required-source set. Each source must be fresh within its own cadence, and its window must cover the interval. Examples: the Statuspage 50-incident window, KEV daily, IODA signals non-null.
- Only then emit "no new reports", and phrase it as attributed coverage: "No new incidents reported by the [N] sources we monitor for [audience] since [time]."
- "Calm" should be avoided as a public word for this state. NCSC-FI's calm rests on a national incident-reporting system and expert judgement, and even NCSC-FI notes report counts dip with reporting activity. InfoCon's Green is literally "No significant new threat known". ThousandEyes and Downdetector suppress small or short events.
- Show "unknown coverage" separately whenever any required source is stale, null or outside its window. IODA's mobile blindness and falling signal agreement are the reminder that sensors miss things.
- **Adopt NCSC-FI's baseline idea.** A typical day is not zero. "No new reports" means "no new reports in our sources", never "safe".

### (d) How to word EPSS
- Follow FIRST: give the probability as a percent with the percentile as an ordinal, and name the model and window. For example: "EPSS, a FIRST model, estimates a 15% chance that exploitation activity is seen in the next 30 days (92nd percentile)."
- Never voice the percentile alone. Never bin into high/medium/low (FIRST does not bin).
- Do not call it "risk" or "likelihood of attack on you".
- Record `model_version` (v2026.06.15) and treat the version change as a discontinuity.
- EPSS belongs on vulnerability and threat-outlook cards only, never on current conditions. It should not be voiced for KEV-listed CVEs, where exploitation is already established, because a probability there understates fact.

### (e) Scoping reach, and filling blast-radius dimensions without invented numbers
**How others scope.** Each scopes by named entities in their own units, never by inferred victim counts:
- Cloudflare: location or sub-national region, and ASN.
- IODA: economy, admin-1 region and ASN, in units of visible /24s, up /24s and normalised traffic.
- ThousandEyes: interfaces and servers.
- Statuspage: named components and "subset of customers".
- NIS CG: sectors impacted, plus national scale.
- NCSC: entity size class.
- NCISS: precomputed users, revenue and population.

**Population rules for PacketWeather.**
- **Realized direct reach:**
  - Entity list: the affected Statuspage components, verified Radar/IODA locations and ASNs.
  - Quantities only where the source publishes a unit and a denominator. Example: IODA BGP value 35,126 against historyValue 35,492 "visible /24s", stored as value, denominator and unit.
  - Statuspage `partial_outage` gives bounds of "> 0 and < all customers of component", with the quantity null. `major_outage` gives "all users of component", with the user count null.
- **Functional criticality and sector:** reviewed registry tags on the component or ASN (NIS CG sector list), with a pointer to the evidence.
- **Potential reach:** the CVE `affected` products and versions, and CSAF `product_status`. Count products, not installs. Package popularity and EPSS never count.
- **Indirect reach:** stays null unless there is same-event evidence naming a dependent entity (03).
- **Organisational scope (B0–B6):** may borrow the NCSC size rungs as labels only.
- **Outlook / persistence:** may borrow NIS CG Improving / Stable / Worsening only when the provider states it, for example a Statuspage `monitoring` update.

### (f) What to say when a provider incident is minor
- Quote the provider's component status and phase, attributed and in plain words. Do not use the word "minor", which is Atlassian's colour label, not a harm judgement. Do not use "outage" unless the component status is partial or major outage.
- Examples:
  - `degraded_performance`: "GitHub reports slower or degraded service for Actions since 14:02 UTC and is investigating."
  - `partial_outage`: "Cloudflare reports Workers is failing for some customers; it has identified the cause."
  - Resolved: "Stripe reports the issue resolved at 15:10 UTC."
- Pair this with the audience's condition label only when rule (a) is met. Otherwise the card is information, and the condition stays at its evidence-based state.
- If the provider's update text implies more than the component status (for example "all customers"), the free text is discovery-only (earlier note). Do not upgrade without a structured field.

### (g) Attributing derived assessments versus source facts
- **NWS** issues warnings in its own name as its judgement. Within the product it tags the basis (RADAR INDICATED versus OBSERVED) and names report sources (spotters, law enforcement, media).
- **ISC** publishes InfoCon as its own level with a public rubric, and explains decisions in signed diaries.
- **NCSC-FI** speaks as "we" for the weather and forecast. It attributes third-party facts ("According to public reporting …") with numbered references and adds a "not the sole basis" disclaimer.
- **Canada** uses "we assess" plus a fixed probability lexicon.

**Recommendation.**
- Derived labels are voiced as "PacketWeather's assessment" or "our [audience] conditions", with the rule version available on page.
- Every fact is voiced as "[Source] reports …" with a timestamp.
- Each label carries a basis tag modelled on NWS: REPORTED (provider-authored), OBSERVED (corroborated by an independent measurement), INDICATED (detector only, never enough for a condition change) and OFFICIAL (government guidance).
- Add a standing NCSC-FI-style line: "Not a substitute for your own systems' information."
- Never phrase CISA's, FIRST's or a provider's judgement as PacketWeather's, or the reverse.

### Gaps
- BOD 26-04 Table 1 is an image and was not read. The decision table comes from the CERT/CC implementation, and the exact KEV `dueDate` rule is inferred from data.
- I found no NCSC-FI methodology for choosing calm, worrying or serious.
- The ThousandEyes and Downdetector primary pages were blocked (403, or fetch refused). Their claims rest on search summaries and press.
- IBM AlertCon level text and the CERT-EU CTI Framework were not retrieved. The EuRepoC codebook was not read.
- The rollout status of NWS Hazard Simplification in 2025–2026 is unconfirmed.
- The CISS 0–5 level names are cited from prior knowledge and were not re-fetched.

---

## Summary of key recommendations
1. Keep the five independent outputs and no global index. ThreatCon, AlertCon, InfoCon and HSAS all collapsed into rarely-moving, unverifiable single levels.
2. Localized incident requires a Statuspage component in `partial_outage` or `major_outage` mapped to the audience, or a verified Radar/IODA outage on a mapped location or ASN.
3. `degraded_performance` alone yields an attributed factual card with no condition change.
4. Never use Statuspage incident `impact` (minor/major/critical) as evidence. It is computed from components and can be overridden by hand.
5. Separate detection from confirmation, as Cloudflare and IODA do. Unverified anomalies and complaint counts (Downdetector) never change conditions.
6. Mark KEV due dates as a BOD 26-04 `requirement` only for US federal civilian systems, and as a `recommendation` for everyone else, quoting CISA's "strongly recommends".
7. Grade urgency from CISA's timeline: 3 days with forensic triage, 3 days, 14 days. Label the grade as derived. After the due date, say "federal deadline passed", never "Past" or "overdue".
8. Emit "no new reports" only with complete, fresh coverage of a named per-audience source set, and word it as "no new reports from the sources we monitor".
9. Avoid the word "calm". Show unknown coverage separately.
10. Word EPSS as FIRST says: a percent probability of exploitation activity in 30 days plus the percentile ordinal and model version. Never bin it, and never voice it for KEV-listed CVEs.
11. Scope reach by named entities in the source's own units (component, ISO location, admin-1, ASN, visible /24s with history denominator). Use bounds with a null quantity for "subset of customers".
12. Adopt the NIS CG split of threat severity (potential) from impact severity (realized) and its Improving/Stable/Worsening outlook, minus its media and political factors.
13. Use NWS-style basis tags (REPORTED / OBSERVED / INDICATED / OFFICIAL). Hold severe tiers to confirmed, documented consequences, as NWS does for CATASTROPHIC.
14. Voice derived labels as "PacketWeather's assessment" and facts as "[Source] reports …", and add NCSC-FI's "not the sole basis" disclaimer.
15. Add hysteresis (ISC holds a level for 24 hours) and a "typical baseline" climatology (NCSC-FI's "rainy"), so ordinary days are not shown as calm or as alarms.
