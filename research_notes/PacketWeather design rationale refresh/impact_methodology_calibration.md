# Cyber-incident impact methodology and historical calibration cases for PacketWeather CICM (as of 2026-12-09)

Scope note. This covers the scoring frameworks that research.md cites, the 17 historical cases plus a Patch Tuesday control, the December 2026 cryptography case, and the hazard-warning literature. Model under test: `design/PacketWeather-v0.21/03-impact.md`, `intelligence/impact-policy.json`, `fixtures/historical/impact-cases.json`, `research.md`.

Source-status convention:
- **[fetched]**: the page was retrieved and read in this session (2026-12-09).
- **[search]**: the claim comes from search-result summaries of the cited pages. The page itself was not opened.
- **[ref]**: a well-known primary source cited from prior knowledge and not re-fetched in this session. Verify it before public use.

Historical figures that are estimates are marked "(estimate)".

---

## Q1. Scoring frameworks (NCISS, NCSC, EuRepoC, SP 800-82r3, SSVC, EPSS, CVSS v4) and how they differ from CICM

### Takeaway
Every framework here does one of two jobs: it ranks for *response priority* (NCISS, NCSC categories, SSVC, BOD 26-04) or it scores *vulnerability properties or likelihood* (CVSS, EPSS). None is a public, audience-scoped description of realized conditions. CICM can take three things from them:
- NCISS's observed-activity, location and recoverability vocabulary.
- NCSC's scale-by-entity ladder, as an optional reach descriptor.
- SSVC's small, transparent, enumerable decision tables.

It should not take weighted-mean scoring, CVSS-as-severity, EPSS-as-current-harm, or category labels that mix potential and realized harm.

### Cited Findings

**CISA NCISS**
- **Priority levels.** The output is a colour-coded *priority* level, not a severity level [fetched](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss):
  - Black (Emergency): "imminent threat to wide-scale critical infrastructure services, national government stability, or lives of U.S. persons".
  - Red (Severe): likely significant impact to public health or safety, national security, economic security, foreign relations or civil liberties.
  - Orange (High): likely demonstrable impact, with public confidence added.
  - Yellow (Medium): may affect those areas.
  - Green (Low): unlikely to affect them.
  - Blue (Baseline–Minor): highly unlikely, but warrants scrutiny.
  - White (Baseline–Negligible): highly unlikely.
  - CISA says most incidents fall into Baseline. A campaign moves up one level if three or more component incidents share the same high-water mark.
- **Scoring.** A weighted arithmetic mean from 0 to 100 across eight categories: Functional Impact, Observed Activity, Location of Observed Activity, Actor Characterization, Information Impact, Recoverability, Cross-Sector Dependency and Potential Impact. Numeric weights are not published on the page. CISA says the score is "not intended to be an absolute scoring" of risk [fetched](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss).
- **Factor vocabularies** [fetched](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss):
  - Location of Observed Activity: Level 0 Unsuccessful, 1 Business DMZ, 2 Business Network, 3 Business Network Management, 4 Critical System DMZ, 5 Critical System Management, 6 Critical Systems, 7 Safety Systems, and Unknown.
  - Observed Activity: Prepare, Engage, Presence, Effect.
  - Recoverability: Regular, Supplemented, Extended, Not Recoverable.
- **Lineage and pending change.** NCISS is based on NIST SP 800-61 Rev. 2. CISA says it plans to move to a methodology "more consistent with the Cyber Incident Severity Schema (CISS)", with "details forthcoming". The reporting form was updated on 9 November 2026 [fetched](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss).

**UK NCSC incident categorisation**
- **Categories.** The framework dates from 2018 and the page was reviewed on 23 August 2023 [fetched](https://www.ncsc.gov.uk/information/categorising-uk-cyber-incidents):
  - Cat 1, National cyber emergency: sustained disruption of UK essential services or a threat to national security, with severe economic or social consequences or loss of life.
  - Cat 2, Highly significant: serious impact on central government, essential services, a large share of the population or the economy.
  - Cat 3, Significant: serious impact on a large organisation or wider/local government, *or considerable risk* to central government or essential services.
  - Cat 4, Substantial.
  - Cat 5, Moderate: includes "early indications of activity against a large organisation".
  - Cat 6, Localised: an individual, or early indications against a small or medium organisation.
  - Only the NCSC and UK law enforcement assign categories. The NCSC leads at Cat 1–3.
- **Annual Review 2025** (Sep 2024–Aug 2025): 429 incidents handled, 204 "nationally significant" (up from 89), 18 Cat 2 (up from 12), zero Cat 1 [search](https://www.infosecurity-magazine.com/news/uk-ncsc-spike-national-cyber/), [search](https://ncsc.gov.uk/news/uk-experiencing-four-nationally-significant-cyber-attacks-weekly).
- **Annual Review 2026** (Sep 2025–Aug 2026): reportedly 80 nationally significant. The definition and any method change were not confirmed [search](https://www.ncsc.gov.uk/collection/annual-review-2026/understanding-threat/incident-management).
- **No 2024 redefinition found.** I found no evidence of a redefined "2024+" category scheme. The six-category model on the NCSC page is still the published one. The "nationally significant" counts (Cat 1–3) are the main post-2024 reporting change I could locate.

**EuRepoC**
- **Inclusion.** An incident must violate confidentiality, integrity or availability, be publicly reported, and have a political dimension. Since February 2023 all incidents against critical-infrastructure entities are included regardless of initiator. Purely criminal attacks on commercial entities that political actors do not address are generally excluded [fetched](https://eurepoc.eu/methodology/).
- **Intensity indicator.** It combines duration of the incident and its effects with target criticality. The page publishes the formula only as an image.
- **Coding.** A 60-criteria codebook (v1.2 PDF linked from the page), coded by IT-forensics, political-science and international-law coders with iterative recalibration [fetched](https://eurepoc.eu/methodology/).

**NIST SP 800-82r3, Guide to OT Security (final 28 Sep 2023)**
- Extends SP 800-53 with an OT overlay. Impact categories include physical, safety, environmental and production effects alongside CIA. It uses the FIPS 199 low/moderate/high impact levels for system categorisation [ref](https://csrc.nist.gov/pubs/sp/800/82/r3/final).
- It is a security-programme guide, not an incident scale.

**CERT/CC SSVC and CISA trees**
- **Decision-point library on the SSVC site** [fetched](https://certcc.github.io/SSVC/):
  - Core: Automatable, Exploitation, Mission Impact, Public Value Added, Report Credibility, Report Public, Safety Impact, Supplier Cardinality / Contacted / Engagement / Involvement, System Exposure, Technical Impact, Value Density.
  - Compound: Human Impact, Public Safety Impact, Utility.
  - CISA-based: In KEV, Mission Prevalence, Publicly Exposed.
  - CVSS v4-based points.
  - The landing page did not state an overall SSVC version. Decision points are individually versioned (for example `ssvc:A:2.0.0`, schema 2.0.0).
- **Older CISA deployer tree (2022)** [ref](https://www.cisa.gov/stakeholder-specific-vulnerability-categorization-ssvc):
  - Inputs: Exploitation (none / PoC / active), Technical Impact (partial / total), Automatable (yes / no), Mission & Well-being (low / medium / high).
  - Outcomes: Track, Track*, Attend, Act.
- **CISA BOD 26-04 Response Model** [fetched](https://certcc.github.io/SSVC/howto/cisa_response/):
  - Four binary decision points: In KEV (`cisa:KEV:1.0.0`), Publicly Exposed (`cisa:PE:1.0.0`; "the only input about the asset"), Automatable (`ssvc:A:2.0.0`) and Technical Impact partial/total (`ssvc:TI:1.0.0`).
  - Outcomes: FSU (fix on system upgrade), 60D, 14D, 3D, and 3DF (3 days plus forensic triage for compromise).
  - The full 16-row table is published. Examples:
    - KEV, exposed, automatable, total → 3DF.
    - Not KEV, not exposed, not automatable → FSU, whatever the technical impact.
    - Not KEV, exposed, automatable, total → 3D.
- **BOD 26-04 context.** Issued 10 June 2026. It replaces BOD 19-02 and BOD 22-01 and drops Mission Prevalence and Public Well-Being in favour of asset exposure [search](https://www.securityweek.com/cisa-directs-federal-agencies-to-prioritize-security-patches-based-on-risk/), [search](https://www.securin.io/articles/ssvc-just-got-teeth-half-the-decision-was-never-in-the-cve-). These details come from secondary and vendor sources. The directive text itself was not fetched.

**FIRST EPSS**
- **Meaning.** EPSS estimates the probability that exploitation activity for a CVE is observed in the next 30 days. The percentile is the CVE's rank among all scored CVEs. The two answer different questions: the percentile tells you relative priority, not likelihood [ref](https://www.first.org/epss/user-guide), [ref](https://www.first.org/epss/model).
- **v5 release.** Empirical Security announced EPSS v5:
  - Scores all 318,000+ published CVEs.
  - "Refined probability calibration" and an improved exploit-code classifier.
  - Vendor metric 0.633 against 0.514 for v4, called a "23% improvement". The random baseline is about 0.025 [fetched](https://research.empiricalsecurity.com/research/epss-v5-is-here).
  - The release date conflicts: the blog says "June 15" with no year (context implies 2026), while a press release is dated 13 May 2026 [search](https://lifestyle.kbew98country.com/story/220743/empirical-security-releases-epss-v5/).
  - The post gives no warning about score shifts at the model change. The performance claims are vendor-reported.
- **Governance.** The EPSS SIG at FIRST "remains the main forum". Empirical Security supplies data and infrastructure [fetched](https://research.empiricalsecurity.com/research/epss-v5-is-here).

**CVSS v4.0 (FIRST, released 1 Nov 2023)**
- Metric groups: Base, Threat, Environmental, Supplemental.
- Nomenclature: CVSS-B, CVSS-BT, CVSS-BE, CVSS-BTE.
- The Supplemental group includes Safety, Automatable, Recovery, Value Density, Provider Urgency and Vulnerability Response Effort.
- FIRST states that CVSS measures severity, not risk, and that Base-only scores should be supplemented [ref](https://www.first.org/cvss/v4.0/specification-document).

### Inferences
- **NCISS and NCSC mix potential with realized harm.** NCISS has a "Potential Impact" factor inside the same weighted mean as "Functional Impact". NCSC Cat 3–5 include "considerable risk" and "early indications". Both merge prospect and fact into one label, which is exactly what CICM's split between current conditions and threat outlook avoids. CICM is right not to copy their output ladders.
- **NCISS vocabularies are worth borrowing as typed evidence attributes**, not as weighted inputs:
  - Location (up to Safety Systems) maps to physical and functional consequence context. "Unsuccessful" (Level 0) is a native representation of prevented consequences, which fits the Industroyer2 case.
  - Observed Activity (Prepare / Engage / Presence / Effect) maps to the research → watch → warning → observed progression.
  - Recoverability maps to persistence.
- **The NCSC ladder fits the B0–B6 organisational-scope descriptor.** Its rungs are individual, small, medium and large organisation, local or central government, essential services and national. It also shows that one large-organisation incident can be Cat 3, matching Equifax-type reach within one organisation.
- **BOD 26-04 suits Action urgency.** It is a published, dated, enumerable table whose outcomes are deadlines. It also shows that a mandatory regime treats asset exposure as decisive, which supports CICM's "qualified exposure must be established separately".
- **BOD 26-04 deadlines are not universal.** They apply to federal civilian agencies. CICM's obligation-type field ("requirement" for in-scope federal systems, "recommendation" otherwise) should record this.
- **EPSS is a forecast, not an observation.** Like a probability of precipitation, it must never feed current conditions. Model migrations (v4 → v5) shift scores, and 03-impact.md already requires that EPSS model versions are retained and that a migration is never read as a spike. The v5 recalibration is a live example.
- **None of these frameworks publishes verification statistics** such as precision or false-alarm rates against outcomes. EPSS's vendor metric is the exception. CICM's planned verification (precision/recall, false-warning hours) goes beyond the field.

### Gaps
- The BOD 26-04 directive text and the CISS schema could not be retrieved, so the "planned CISS alignment" for NCISS is unknown in detail.
- The EuRepoC intensity weights are not public on the methodology page. The 1.2 codebook PDF was not read.
- Whether FIRST's own site lists v5 as the current EPSS model, and the exact cut-over date, was not confirmed on first.org.
- I found no NCSC "2024+" category redefinition. If the brief refers to a specific document, it was not located.

---

## Q2. Historical case timelines

### Takeaway
The cases support CICM's core distinctions strongly:
- Exposure and popularity routinely exceeded realized harm by orders of magnitude (XZ, Heartbleed, Log4Shell).
- Severe consequences can come from small direct reach (Stuxnet, Triton, Industroyer 2016) or with no malicious actor at all (CrowdStrike).
- Indirect reach often exceeded direct reach (WannaCry/NHS, Viasat wind turbines, Colonial's fuel shortages, MOVEit's downstream custody).
- Official "prevented" claims can be contested (Industroyer2).
- Victim counts are usually after-the-fact estimates (MOVEit, SolarWinds), so live counts must stay null.

### Cited Findings (dated timelines; estimates marked)

**XZ Utils (CVE-2024-3094)**
- 2024-02-24 and 2024-03-09: backdoored xz 5.6.0 and 5.6.1 released.
- 2024-03-29: Andres Freund discloses the backdoor on oss-security [ref](https://www.openwall.com/lists/oss-security/2024/03/29/4). CISA alert the same day [ref](https://www.cisa.gov/news-events/alerts/2024/03/29/reported-supply-chain-compromise-affecting-xz-utils-data-compression-library-cve-2024-3094).
- Affected population: mainly development and rolling distributions (Fedora Rawhide / 40 pre-release, Debian testing/unstable, openSUSE Tumbleweed, Kali, Arch). Stable enterprise releases were not affected [ref](https://access.redhat.com/security/cve/cve-2024-3094).
- No public evidence of in-the-wild exploitation was reported [ref](https://www.cisa.gov/news-events/alerts/2024/03/29/reported-supply-chain-compromise-affecting-xz-utils-data-compression-library-cve-2024-3094).
- Recovery: downgrade to 5.4.x within days.

**Log4Shell (CVE-2021-44228)**
- 2021-11-24: Alibaba Cloud reports the flaw to Apache.
- 2021-12-09/10: public disclosure and patch (2.15.0).
- Cloudflare later found exploitation attempts from 2021-12-01, before disclosure [ref](https://blog.cloudflare.com/actual-cve-2021-44228-payloads-captured-in-the-wild/).
- 2021-12-17: CISA ED 22-02 [ref](https://www.cisa.gov/news-events/directives/ed-22-02-mitigate-apache-log4j-vulnerability-closed). 2021-12-22: joint advisory AA21-356A (in fixture).
- The CSRB report (July 2022) called Log4j an "endemic vulnerability". It found exploitation lower than initially feared but expected vulnerable instances to persist for a decade or longer [ref](https://www.cisa.gov/sites/default/files/publications/CSRB-Report-on-Log4-July-11-2022_508.pdf).
- Affected population: estimates only. No reliable count of compromised organisations exists.

**Heartbleed (CVE-2014-0160)**
- 2014-04-07: disclosure (OpenSSL 1.0.1–1.0.1f). Netcraft estimated about 17% of trusted-certificate HTTPS servers vulnerable (estimate, in fixture).
- Durumeric et al. (IMC 2014) measured 24–55% of the Alexa top million HTTPS sites vulnerable at disclosure. They found no evidence of exploitation before disclosure in the traffic they examined [ref](https://jhalderm.com/pub/papers/heartbleed-imc14.pdf).
- Realized harm was small and specific: the Canada Revenue Agency reported about 900 SINs stolen (April 2014) [ref](https://www.cbc.ca/news/business/heartbleed-bug-rcmp-asked-revenue-canada-to-delay-news-of-sin-thefts-1.2609192).

**CrowdStrike, 19 July 2024**
- 04:09 UTC: a faulty Falcon Channel File 291 is pushed. Reverted at 05:27 UTC [ref](https://www.crowdstrike.com/wp-content/uploads/2024/08/Channel-File-291-Incident-Root-Cause-Analysis-08.06.2024.pdf).
- Microsoft estimated 8.5 million Windows devices affected, "less than one percent" (estimate, in fixture).
- Recovery: manual remediation over days. Airline disruption lasted longer (for example, Delta's multi-day cancellations).
- No malicious actor was involved.

**WannaCry, 12 May 2017**
- 2017-03-14: MS17-010 patch released. 2017-04-14: Shadow Brokers leak EternalBlue.
- 2017-05-12: outbreak. A kill-switch domain was registered the same day.
- NAO: at least 81 of 236 NHS trusts disrupted, 595 GP practices infected, about 19,000 appointments cancelled (estimate) [ref](https://www.nao.org.uk/reports/investigation-wannacry-cyber-attack-and-the-nhs/). The DHSC later estimated the cost at about £92m (estimate) [ref](https://www.gov.uk/government/publications/securing-cyber-resilience-in-health-and-care-october-2018-update).
- 2017-12-19: the US attributes the attack to North Korea.

**Exchange 2021 (ProxyLogon / HAFNIUM)**
- 2021-01-05: vulnerabilities reported to Microsoft. Volexity observed exploitation from 2021-01-06 [ref](https://www.volexity.com/blog/2021/03/02/active-exploitation-of-microsoft-exchange-zero-day-vulnerabilities/).
- 2021-03-02: out-of-band patches (in fixture). 2021-03-03: CISA ED 21-02 [ref](https://www.cisa.gov/news-events/directives/ed-21-02-mitigate-microsoft-exchange-on-premises-product-vulnerabilities).
- Mass multi-actor exploitation in late February and March.
- 2021-04-13: the DOJ announces a court-authorised removal of web shells [ref](https://www.justice.gov/opa/pr/justice-department-announces-court-authorized-effort-disrupt-exploitation-microsoft-exchange).
- 2021-07-19: the US and allies attribute HAFNIUM to China's MSS.
- Victim counts (for example "30,000 US organisations") were press estimates.

**SolarWinds (SUNBURST)**
- March–June 2020: trojanised Orion builds distributed.
- 2020-12-08: FireEye discloses its own breach. 2020-12-13: supply-chain disclosure and CISA ED 21-01 [ref](https://www.cisa.gov/news-events/directives/ed-21-01-mitigate-solarwinds-orion-code-compromise).
- About 18,000 customers received the update (GAO, in fixture). The White House said about 9 federal agencies and about 100 companies were compromised [ref](https://www.whitehouse.gov/briefing-room/press-briefings/2021/02/17/press-briefing-by-press-secretary-jen-psaki-and-deputy-national-security-advisor-for-cyber-and-emerging-technology-anne-neuberger-february-17-2021/).
- 2021-04-15: attributed to the Russian SVR.

**Equifax**
- 2017-03-07: Apache Struts CVE-2017-5638 patch available.
- 2017-05-13 to 07-30: intrusion. 2017-07-29: detection. 2017-09-07: disclosure.
- About 147 million people affected [ref](https://www.gao.gov/products/gao-18-559). FTC/CFPB/states settlement on 2019-07-22 (in fixture).

**MOVEit (CVE-2023-34362)**
- Exploitation by Cl0p from about 2023-05-27. Progress advisory on 2023-05-31. CISA/FBI AA23-158A on 2023-06-07 (in fixture) [ref](https://www.cisa.gov/news-events/cybersecurity-advisories/aa23-158a).
- Emsisoft's running tally reached about 2,700+ organisations and about 90m+ individuals (estimate, compiled from disclosures) [ref](https://www.emsisoft.com/en/blog/44123/unpacking-the-moveit-breach-statistics-and-analysis/).
- Most victims were downstream data owners, not MOVEit operators.

**Stuxnet**
- June 2010: discovered by VirusBlokAda.
- Symantec dossier (v1.4, Feb 2011): about 100,000 infected hosts, about 60% in Iran [ref](https://docs.broadcom.com/doc/security-response-w32-stuxnet-dossier-11-en).
- ISIS estimated about 1,000 IR-1 centrifuges at Natanz were replaced around late 2009–early 2010 (estimate, causal link inferred) [ref](https://isis-online.org/isis-reports/detail/did-stuxnet-take-out-1000-centrifuges-at-the-natanz-enrichment-plant/).
- There is no official attribution by the presumed states.

**Industroyer / CRASHOVERRIDE, 17 December 2016**
- Pivnichna substation near Kyiv. Outage of about one hour affecting part of Kyiv.
- ESET published its analysis on 2017-06-12 [ref](https://www.welivesecurity.com/2017/06/12/industroyer-biggest-threat-industrial-control-systems-since-stuxnet/).
- This is distinct from the 2015-12-23 BlackEnergy outage, which affected about 225,000 customers [ref](https://www.cisa.gov/news-events/ics-alerts/ir-alert-h-16-056-01).

**Industroyer2, April 2022**
- Initial compromise in February 2022. Industroyer2 compiled on 2022-03-23.
- High-voltage substation disconnection planned for 2022-04-08 at 14:58 UTC.
- CERT-UA said "implementation of the malicious plan has so far been prevented". ESET attributes it to Sandworm with high confidence [search](https://www.welivesecurity.com/2022/04/12/industroyer2-industroyer-reloaded/), [search](https://techcrunch.com/2022/04/12/ukraine-disrupts-attempt-by-russian-hackers-to-take-down-energy-provider/).
- **Conflict:** an earlier CERT-UA alert, as reported, described two attack waves with some substation disconnections. The "fully prevented" framing is therefore contested [search](https://www.csoonline.com/article/3656954/ukraine-energy-facility-hit-by-two-waves-of-cyberattacks-by-russia-s-sandworm-group.html).

**NotPetya, 27 June 2017**
- Spread through a trojanised M.E.Doc update in Ukraine and then worldwide.
- The White House (2018-02-15) attributed it to the Russian military and called it "the most destructive and costly cyber-attack in history", with billions in damage [ref](https://trumpwhitehouse.archives.gov/briefings-statements/statement-press-secretary-25/).
- Company-reported losses include Maersk about $250–300m and Merck about $870m (estimates from company statements, widely reported).
- A total of about $10bn is a commonly cited estimate.

**Triton / TRISIS, 2017**
- Safety instrumented system (Schneider Triconex) compromised at a Saudi petrochemical plant. SIS trips caused a plant shutdown in August 2017.
- FireEye/Mandiant published on 2017-12-14 [ref](https://www.mandiant.com/resources/blog/attackers-deploy-new-ics-attack-framework-triton).
- Treasury sanctioned the Russian research institute CNIIHM on 2020-10-23 [ref](https://home.treasury.gov/news/press-releases/sm1162).
- No injuries were reported. The potential consequence was loss of life.

**Viasat KA-SAT, 24 February 2022**
- AcidRain wiper bricked "several tens of thousands" of modems in Ukraine and Europe [ref](https://news.viasat.com/blog/corporate/ka-sat-network-cyber-attack-overview).
- About 5,800 Enercon wind turbines in Germany lost remote monitoring (an indirect effect).
- 2022-05-10: EU, UK and US attribution to Russia.

**Colonial Pipeline, May 2021**
- 2021-05-07: DarkSide ransomware hits IT systems. Pipeline operations shut down proactively.
- Restart began 2021-05-12. Normal service by about 05-15.
- About 75 BTC (about $4.4m) paid. The DOJ recovered 63.7 BTC on 2021-06-07 [ref](https://www.justice.gov/opa/pr/department-justice-seizes-23-million-cryptocurrency-paid-ransomware-extortionists-darkside).
- Indirect effects: regional fuel shortages and panic buying.

**Estonia 2007**
- 2007-04-27 to about 05-18: DDoS waves after the Bronze Soldier relocation. Government, media and bank online services were disrupted.
- There is no conclusive state attribution.
- Led to the NATO CCDCOE in Tallinn (accredited in 2008) [ref](https://ccdcoe.org/about-us/).

**Patch Tuesday negative control**
- Microsoft publishes monthly security updates on the second Tuesday through the Security Update Guide [ref](https://msrc.microsoft.com/update-guide/).
- A typical month contains dozens of CVEs, often a few marked "Exploitation Detected".
- I did not fetch a specific month's release notes in this session.

### Inferences
- **Fixture annotations held up.** XZ, Log4Shell, Heartbleed, CrowdStrike, WannaCry, SolarWinds, Equifax and MOVEit are consistent with the facts above.
- **Industroyer2 needs a conflict flag.** "Prevented consequence" should carry the contested-scope note, which per policy blocks only the affected axis.
- **Labels for the five unlabelled cases:**

| Case | Current conditions | Threat outlook | Other dimensions | Strategic |
|---|---|---|---|---|
| NotPetya | severe_observed (documented cross-sector economic disruption) | – | propagation = confirmed cascading; indirect reach large | high |
| Triton | Scoped incident (process shutdown) | – | Potential physical/safety = severe; realized = limited process disruption | high |
| Viasat | Scoped essential-service disruption | – | Indirect reach = dependent entity affected (turbines); persistence = hardware replacement | high |
| Colonial | Scoped incident to severe; calibration needed | – | Realized functional = major essential-function loss (fuel supply), caused by a *precautionary* operator shutdown rather than direct OT compromise | – |
| Estonia 2007 | Scoped availability incident | – | Transient | high |

- **Colonial is a precise test.** Its essential-service consequence came from a precautionary operator shutdown, not direct OT compromise. Realized consequence must not depend on malicious technical reach alone.
- **Time matters.** Exploitation before disclosure (Log4Shell from 12-01, ProxyLogon from 01-06, MOVEit from 05-27) means live replay will show unknown or limited evidence at the start. Later labels must not leak into evaluation (03 "future evidence is inadmissible").

### Gaps
- Most [ref] URLs above were not re-fetched in this session and should be verified before any public card.
- Figures for Stuxnet's centrifuge damage, NotPetya totals, MOVEit totals and ProxyLogon counts are estimates.
- A concrete Patch Tuesday month (for example, one in 2026) with exploited-CVE counts was not retrieved.

---

## Q3. The December 2026 cryptography case

### Takeaway
The primary statements are thin and consistent:
- The government says the AI-lab discoveries "impact the security of some cryptography currently in use" but pose no "immediate and widespread threat".
- The companies say the weaknesses are in the underlying mathematics, do not affect NIST PQC standards, and are not an immediate public threat.
- No algorithm, cost or exploitation is named.

research.md's classification is supported, with three corrections:
- The 2 December industry statement has nine signatories and gives no reasons and no timeline.
- The government statement is the authoritative "official warning" record. It sets no deadline.
- The NIST IR 8547 final (October 2026) dates are the relevant authoritative schedule.

### Cited Findings
- **ONCD/NSA/CISA joint statement, 2 December 2026** (White House-hosted PDF) [fetched](https://www.whitehouse.gov/wp-content/uploads/2026/12/Encryption-Statement.pdf):
  - "Recently, American SI companies have disclosed discoveries that impact the security of some cryptography currently in use. Our current assessment, in consultation with these technology companies, is that recent SI advances do not present an immediate and widespread threat to that cryptography."
  - It calls on industry and government to "expeditiously upgrade our digital infrastructure".
  - It cites EO 14412, "Securing the Nation Against Advanced Cryptographic Attacks" (June 2026).
  - It names no algorithms and sets no deadlines.
- **NSA advisory, same date.** "Immediate Actions to Push Toward Post-Quantum" (PP-26-4956) for National Security Systems, the Defense Industrial Base and vendors.
  - Reported content: TLS 1.3, hybrid key exchange, vendor PQC support, and RSA-3072 / P-384 as base sizes for CA roots.
  - Reportedly issued ahead of the 1 January 2027 CNSA 2.0 acquisition milestone.
  - Sources: [search](https://www.bitsight.com/blog/what-the-nsa-post-quantum-pqc-advisory-means-for-security-teams), [fetched secondary](https://postquantum.com/security-pqc/anthropic-openai-cryptography-weaknesses/). The primary document was not retrieved.
- **2 December industry statement** [fetched](https://openai.com/index/joint-statement-post-quantum-cryptography/):
  - Signatories: Amazon, Anthropic, Apple, Cloudflare, Google, Meta, Microsoft, OpenAI and Oracle. One news summary listed eight and omitted Meta; the page lists nine.
  - Text: "strongly support the guidance issued by the U.S. government urging organizations to move to the algorithms in the [NIST PQC] standards", working to "accelerate the migration as soon as possible".
  - No reasons and no dates.
- **5 December OpenAI/Anthropic statement** [fetched](https://openai.com/index/joint-statement-recent-advances-cryptography/):
  - Researchers "separately found weaknesses in some of the cryptography that protects the internet". "The weaknesses are in the underlying mathematics and have always existed."
  - "These findings do not affect NIST's post-quantum standards." The findings "aren't an immediate threat to the public."
  - The weaknesses were reported promptly to the US government, with "close consultation on what to disclose and when". Access is restricted, and methods and discovery timelines are not published.
  - Migration of the companies' *own* systems is moved "from several years out to the first half of 2027 with critical systems finishing migration earlier".
  - It points to NSA steps and to strengthened model safeguards. It cites Shafi Goldwasser's commentary.
- **Separate lattice research.** Anthropic published four lattice papers on 30 November 2026: one on quantum algorithms for the module-lattice problems behind ML-KEM / ML-DSA, and three on reductions. The companies say the undisclosed weaknesses are unrelated [fetched secondary](https://postquantum.com/security-pqc/anthropic-openai-cryptography-weaknesses/), [search](https://www.coindesk.com/tech/2026/11/29/top-cryptographers-form-review-group-as-rumors-swirl-over-ai-breakthroughs-in-encryption).
- **CIRG.** A 21-cryptographer Cryptography Incident Review Group formed in late November. Its statement concluded the lattice quantum attack is far beyond practical reach against current NIST standards, and warned against delaying PQC migration [search](https://www.techzine.eu/news/security/146134/cryptography-incident-review-group-counters-ability-to-break-encryption/), [search](https://www.coindesk.com/tech/2026/11/29/top-cryptographers-form-review-group-as-rumors-swirl-over-ai-breakthroughs-in-encryption).
  - **Conflict on date:** search summaries date this statement to 30 November, while postquantum.com dates a CIRG assessment to 5 December ("galactic" scale).
- **Reported later developments (secondary; not verified at primary sources)** [fetched secondary](https://postquantum.com/security-pqc/anthropic-openai-cryptography-weaknesses/), [fetched](https://techcrunch.com/2026/12/05/openai-and-anthropic-say-newfound-cryptography-vulnerabilities-arent-an-immediate-threat/):
  - NIST reaffirmed confidence on 3 December and will publish an earlier retirement schedule.
  - The UK NCSC called the discovery new and valid but kept its 2030 highest-priority deadline.
  - Chrome plans to stop trusting ECDSA P-256 CA keys from 15 March 2027.
  - Cloudflare moved its internal deadline to the end of 2027.
  - Two FT sources said RSA-2048 is not compromised.
  - Market reaction: a crypto-asset sell-off.
  - Cloudflare CEO's posts suggested RSA/ECC might be affected (one post was deleted).
  - All of these are unverified at their primary sources.
- **NIST PQC status.**
  - FIPS 203 (ML-KEM), FIPS 204 (ML-DSA) and FIPS 205 (SLH-DSA) were finalised in August 2024 [ref](https://csrc.nist.gov/projects/post-quantum-cryptography). NIST expects ML-KEM / ML-DSA to be the foundation of most deployments [search](https://csrc.nist.gov/projects/post-quantum-cryptography).
  - NIST IR 8547 final was published 27 October 2026. Quantum-vulnerable public-key algorithms are deprecated after 2030 and disallowed after 2035. Key establishment must be quantum-resistant by 31 December 2030 and signatures by 31 December 2031 (as reported). The final removes the 2024 draft's later deprecation for RSA-3072, P-256, P-384 and Ed25519 [search](https://www.helpnetsecurity.com/2026/10/28/nist-post-quantum-cryptography-migration-roadmap/), [search](https://www.encryptionconsulting.com/nist-ir-8547-final-pqc-transition/).

### Inferences
- **Mapping to the CICM axes:**
  - The government statement is a qualifying "official warning" record for *preparedness*. Its issuer, date and text are primary, its deadline is null, and its obligation type is a recommendation. It is not evidence of current harm.
  - The NSA advisory is closer to "requirement" only for National Security Systems.
  - The companies' H1 2027 date is their own target, as research.md already says.
- **Threat outlook = watch, not warning.** Under 03's rule a severe threat warning needs established exposure, feasibility and a high-confidence severe potential consequence. Feasibility and exposure are explicitly unstated, and the government says "not immediate and widespread". Watch is the most the evidence supports.
- **Current conditions.** "No widespread harm established in reviewed evidence", with coverage limits visible. This matches research.md.
- **Strategic significance = high, with evidence.** The statement exists, there is a whole-of-government response, and the NIST schedule is being accelerated.
- **Media outlook is very high and must stay isolated.** Market sell-offs, rumours and deleted CEO posts are exactly the media-attention signals that 03 bars from the classifier.

### Gaps
- No primary NIST 3 December statement, NCSC statement, NSA PP-26-4956 text or Chrome policy page was retrieved.
- Nothing dated 7–9 December was found. Whether any algorithm has since been named is unknown.

---

## Q4. False alarms and communicating uncertainty in hazard warnings

### Takeaway
Weather-warning research finds that the "cry-wolf" effect is weaker and less direct than commonly assumed:
- Perceived false-alarm rates do not track actual rates.
- Behavioural effects are mixed.

It also supports:
- Impact-based tiers reserved for confirmed severe conditions (NWS "Catastrophic" only when reliable sources confirm).
- Separate likelihood and impact axes (WMO risk matrix).
- Explicit certainty and urgency fields with an "Unknown" value (CAP).

### Cited Findings
- **US tornado false alarms.** About 75% of US tornado warnings are commonly cited as false alarms [search](https://www.stat.berkeley.edu/~aldous/157/Papers/leclerk.pdf).
- **Trainor et al. (2015).** County false-alarm ratios did not predict *perceived* false alarms but did predict behavioural response [search](https://www.start.umd.edu/publication/cry-wolf-effect-evaluating-impact-false-alarms-public-responses-tornado-alerts).
- **Lim, Liu & Egnoto (2019).** N = 4,162: perceived and actual false-alarm ratios were uncorrelated, and actual false-alarm ratios did not predict protective action [search](https://repository.library.noaa.gov/view/noaa/52390).
- **LeClerc & Joslyn (2015).** Small false-alarm reductions did not significantly change compliance [search](https://www.stat.berkeley.edu/~aldous/157/Papers/leclerk.pdf).
- **Joslyn et al.** Separately found that explicit probabilistic information improved decisions and trust [ref](https://doi.org/10.1175/WCAS-D-11-00049.1).
- **NWS impact-based warnings** [search](https://www.weather.gov/impacts), [search](https://www.weather.gov/media/impacts/Tornado-IBW.pdf):
  - Tornado warnings carry damage-threat tags: Considerable (PDS) and Catastrophic (Tornado Emergency).
  - Catastrophic is used only "in exceedingly rare situations" when a violent tornado is confirmed by reliable sources.
  - Severe thunderstorm warnings use Base / Considerable / Destructive, with Considerable at 1.75-inch or larger hail and/or 70 mph or stronger wind.
- **WMO impact-based forecasting.** Defines a risk matrix as showing "potential severity and the likelihood of occurrence of an expected impact" and recommends developing matrices with disaster-risk agencies [search](https://etrp.wmo.int/pluginfile.php/53867/mod_resource/content/3/Glossary%20-%20IBFWS%20Course.pdf). WMO guidelines are WMO-No. 1150 [search](https://wmo.int/resources/bulletin/vol-67-2-2018/impact-based-forecasting-and-warning-weather-ready-nations).
- **Matrix flaws.** A 2025 analysis notes some operational matrices *lower* warning level as likelihood rises, and that loosely defined decisions let forecasters with identical probabilities issue different levels [search](https://arxiv.org/pdf/2502.08891).
- **CAP 1.2 (OASIS)** [ref](https://docs.oasis-open.org/emergency/cap/v1.2/CAP-v1.2-os.html):
  - Separate fields: urgency (Immediate / Expected / Future / Past / Unknown), severity (Extreme / Severe / Moderate / Minor / Unknown) and certainty (Observed / Likely / Possible / Unlikely / Unknown).
  - msgType Alert / Update / Cancel, plus effective / expires times.
  - FEMA IPAWS uses CAP 1.2 with an IPAWS profile [ref](https://www.fema.gov/emergency-managers/practitioners/integrated-public-alert-warning-system/technology-developers/common-alerting-protocol).
- **National Research Council, *Completing the Forecast* (2006).** Recommended that NWS routinely communicate forecast uncertainty [ref](https://nap.nationalacademies.org/catalog/11699/completing-the-forecast-characterizing-and-communicating-uncertainty-for-better-decisions-using).
- **NHC forecast cone.** The NHC explicitly warns that the cone shows track uncertainty only, not impact extent. It is a known misreading hazard [ref](https://www.nhc.noaa.gov/aboutcone.shtml).

### Inferences
- **"Unknown" should be its own displayed state with a reason.** CAP shows the pattern: every axis has an explicit Unknown, and "Observed" certainty is separate from "Likely" and "Possible". PacketWeather's current-conditions output maps onto Observed, and threat outlook onto Likely / Possible.
- **Reasons for unknown should be shown separately from no reports:**
  - stale evidence
  - conflicting sources
  - no coverage
  - not reviewed
  - "No new reports" is a different state with coverage complete.
- **Avoid visuals that read unknown as safe.** Do not use calm or blank icons for unknown. NWS IBW and the NHC cone both show audiences over-reading visuals.
- **Hold the top tier to confirmation.** The NWS "Catastrophic only when reliable sources confirm" rule is a direct analogue of CICM's "affirmative, high-confidence severe realized consequence" gate. It supports keeping public severe labels disabled until calibration.
- **The cry-wolf literature does not make false alarms free.** Its main lesson is that *perceived* false alarms differ from measured ones. Measure false-warning hours, which 03 already does, and communicate scope precisely.

### Gaps
- I found no research specific to cybersecurity on public warning fatigue.
- The WMO-No. 1150 text itself and the specific risk-matrix tables were not read.
- Durations for the CAP `expires` field in IPAWS practice were not reviewed.

---

### Implications for PacketWeather

Placement note: these implications belong under the Q4 inferences heading, because the notes format allows only the three per-question sections. They draw on all four questions.

1. **Keep five independent outputs and no global index.** Every reviewed framework that outputs a single ladder (NCISS, NCSC) mixes potential with realized harm ("Potential Impact" factor; "considerable risk" and "early indications" wording). The case corpus repeatedly shows the two diverging: Heartbleed, XZ and Log4Shell had large exposure and small realized harm, while Stuxnet and Triton had small reach and severe consequences.
2. **Borrow the NCISS vocabularies as typed evidence fields, not weights.**
   - Observed Activity (Prepare / Engage / Presence / Effect) is the progression for threat outlook.
   - Location 0–7 includes "Unsuccessful" (prevented consequence, for Industroyer2) and "Safety Systems" (Triton potential).
   - Recoverability (Regular … Not Recoverable) maps to persistence.
   - Do not port a weighted mean. NCISS publishes no weights and disclaims absolute scoring.
3. **Model action urgency on BOD 26-04.**
   - Store the official decision table (FSU / 60D / 14D / 3D / 3DF) as a dated recommendation record.
   - Obligation type is "requirement" only for federal civilian systems and "recommendation" for public audiences.
   - The table makes asset exposure decisive, which supports "qualified exposure established separately".
4. **EPSS and CVSS stay out of conditions.**
   - Record EPSS probability, percentile and model version.
   - Never show the percentile as a probability.
   - Treat the v4 → v5 recalibration (2026) as a model-migration event, not a threat spike.
   - CVSS v4 FIRST guidance says severity is not risk. Keep the existing "do not map CVSS to effect class" rule.
5. **The no-numeric-thresholds stance is supported.** None of the frameworks publishes outcome-verified thresholds. Case figures are mostly after-the-fact estimates:
   - MOVEit: about 2,700 organisations.
   - SolarWinds: 18,000 downloads against about 109 compromised entities.
   - WannaCry: 81 trusts and about 19,000 appointments.
   - Treat live victim counts as null/unknown, and keep "downloaded / installed / compromised / impacted" as distinct quantities (SolarWinds is the template).
6. **Severe realized consequence should require a documented consequence class.** Reach alone is not enough. The corpus supports the existing rule:
   - CrowdStrike: under 1% of devices, major functional loss, no attacker.
   - Colonial: a precautionary shutdown caused the essential-service loss.
   - Severe realized labels should rest on documented functional, physical, human or economic effects, regardless of malicious technical reach. Add Colonial as a fixture testing "operator-precautionary" consequences.
7. **Indirect reach needs its own evidence edge.** WannaCry (NHS appointments), Viasat (wind turbines), Colonial (fuel shortages) and MOVEit (downstream data owners) all had realized indirect effects larger than direct compromise. Require dated, same-event evidence per dependent entity. Never infer it from dependency edges, which matches 03.
8. **Allow conflict flags on prevention claims.** Industroyer2's "prevented" claim is contested by CERT-UA's own earlier reporting of substation disconnections. The conflict rule (block only the affected axis, here current conditions) should be exercised in that fixture.
9. **Replay must start before disclosure.** Exploitation preceded disclosure in Log4Shell (12-01 vs 12-09), ProxyLogon (01-06 vs 03-02) and MOVEit (05-27 vs 05-31). Evaluation must count those days as unknown, not as missed "no new reports", unless coverage was complete. Lead-time metrics must use publication-available evidence only.
10. **Proposed labels for the unlabelled cases** (proposals, not validated):
    - NotPetya: severe_observed (cross-sector economic), propagation confirmed.
    - Triton: localized_incident realized, severe potential physical.
    - Viasat: localized_incident realized, indirect material, strategic high.
    - Colonial: localized_incident pending calibration; candidate severe functional.
    - Estonia: localized_incident, transient, strategic high.
11. **Corrections for the cryptography case:**
    - Use the 2 December ONCD/NSA/CISA statement as the primary official record. Its text is "do not present an immediate and widespread threat", with no deadline and no named algorithms.
    - Record the 2 December industry statement as nine companies, no reasons and no dates.
    - Use NIST IR 8547 final (27 October 2026) for authoritative dates: deprecate after 2030, disallow after 2035, key-establishment and signature targets 2030/2031 (as reported).
    - Classifications research.md's table already supports:
      - Threat outlook: watch for the undisclosed weaknesses, research advisory for the lattice papers.
      - Current conditions: no widespread harm established.
      - Preparedness: elevated, as a recommendation.
      - Strategic significance: high.
    - Do not escalate on media or market activity, or on deleted executive posts.
12. **Show unknown publicly the CAP way.** Every axis gets an explicit Unknown with a reason code (stale, conflict, no coverage, not reviewed). It must be visually distinct from "No new reports" and never use a calm or clear icon. Pair the threat-outlook label with a certainty word (Observed / Likely / Possible) and an expiry time. Keep any top tier, like NWS "Catastrophic", to confirmed, reliably sourced consequences, which matches keeping `public_severe_labels_enabled: false` until calibration.
13. **Verification metrics.** Weather research shows perceived false alarms are not actual false alarms, so publish measured precision and false-warning hours once calibration starts. Scope precision (audience and region) matters more than reducing raw warning counts.
