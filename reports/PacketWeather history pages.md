# PacketWeather history pages

Status: design spec, 10 Dec 2026. Nothing here is implemented yet. Products and renderer are being changed by other work right now, so build this after those changes land.

The request: "history pages that show information from the past week, month, quarter and year."

## Summary

- **Where they go.** History pages are station pages inside the existing `trends` product ("Weekly trends", the 60 s rotating feature). There is no new product, slot or rotation entry. The design fixes 17 products and the five feature modes, and `verify-design.py` asserts both. It already binds `trends` to a history view (`analytics.history`) and asks that historical features be labelled as retrospective.
- **What stays.** The current 14-day KEV chart stays as it is, as the first page of every trends airing. After it, each airing shows **one period**: past week, month, quarter or year. The period is the one that aired least recently, which is the rule the feature rotation already uses.
- **What a period shows.** A period airs as two or three one-subject pages in the 4000 Almanac grammar: a label-and-value table that compares this period with the prior one and names who led it. Records pages use "MOST KEV LISTINGS IN A WEEK" phrasing. Subject pages cover catalog listings by vendor, US agency deadlines that fell due, provider incidents, IODA-measured outages, news-coverage share and the station's own condition record.
- **Data.**
  - The KEV catalog carries its own dated history back to 3 Nov 2021. That history is already in the newsroom database, because every catalog member is stored with `date_added`, vendor, product, due date and the ransomware flag. All four periods and their prior periods can air honestly from the first day.
  - IODA, Statuspage `incidents.json` and the GDELT timeline can be backfilled with credit, to the depths given in "Data and retention" below.
  - The station's own condition record starts on 10 Dec 2026 and cannot be backfilled. Until it fills, its pages say "STATION RECORDS BEGIN 10 DEC 2026" and how many days are recorded.
- **Storage.** The design's "daily aggregates, 365 days" retention target (02:99, `config/runtime-profile.json` `daily_aggregates_target`) becomes a real table. docs/08:319 currently records it as not built.

## 1. Design fit

### What the design fixes

- `production/products.json` has exactly 17 products, and `verify-design.py:24` asserts `feature_rotation == {media, trends, regional, education, strategic}` ([verify-design.py](../design/PacketWeather-v0.21/verify-design.py), [flavors.json:81-87](../design/PacketWeather-v0.21/production/flavors.json)). Strategic outlook set the precedent: it is "a mode of the rotating feature, not a new slot" ([04-production.md:151](../design/PacketWeather-v0.21/04-production.md), `feature_mode_note` in flavors.json). A "history" product or rotation mode would break the asserted design. History therefore lives inside an existing product.
- The `trends` product ([products.json:268-286](../design/PacketWeather-v0.21/production/products.json)):
  - title "Weekly trends"
  - input "historical approved observations"
  - template `trend.chart`
  - 60 s
  - view `kev.weekly`
  - payload `trend`
  - fallback `source-status`
- The layout `trends` ([layouts.json:631-660](../design/PacketWeather-v0.21/production/layouts.json)) is `mode: chart`, `items_per_page: 1`, with recipe title "HISTORICAL TRENDS" and fields `metric, unit, points[].at, points[].value, points[].claim_id`.
- The `trend` payload ([product-page.schema.json:668-720](../design/PacketWeather-v0.21/contracts/product-page.schema.json)) is `{metric ≤80, unit ≤40, points ≤96 of {at, value|null, claim_id}}`. A null value is a gap. 96 points hold 52 weekly or 30 daily points.
- The design binds `trends` to the view **`analytics.history`** ([research-reference/production/engine-bindings.json:86-90](../design/PacketWeather-v0.21/research-reference/production/engine-bindings.json)). The product is already meant to be the station's history product, not only a 7-day count.
- Attribution for "Historical trends and education": "Dataset/reference, interval; retrospective label", with the spoken pattern "A subsequent investigation by … found…" ([02-intelligence.md:175](../design/PacketWeather-v0.21/02-intelligence.md)).
- v0.12 gives the intent:
  - "Weekly outlook | Historical trends and announced events | 60 s | Historical data labeled as such" (v0.12 `01-product.md:26`).
  - "Historical features label retrospective evidence" (`01-product.md:51`).
  - "KEV alone is historical evidence, not proof of ongoing activity" (`13-impact-conditions.md:32`).
  - "Retain dated historical facts after freshness expires but do not use them as current-state indicators" (`13-impact-conditions.md:56`).
- Narration catalog ([catalog.json:376-400](../design/PacketWeather-v0.21/production/narration/catalog.json)):
  - `trends.intro` "Now, a look at recent trends."
  - `trends.kev` "The catalog recorded {count} additions during the last {days} days." The window is already a parameter, which suits periods of 7, 30, 91 and 364 days.
  - `trends.caveat` "Catalog additions do not represent the number of attacks."

  The station catalog (C10, docs/08:133) words these as `trends.kev` "{source} logged {count} new known exploited listings over the last {days} days." plus `trends.previous`.
- Metric rules ([02-intelligence.md:84-86](../design/PacketWeather-v0.21/02-intelligence.md)):
  - KEV daily additions are counted per UTC calendar day from a "complete fresh catalog; otherwise unknown".
  - KEV change is "report counts, percent only when prior >0, comparison periods labeled".
  - "No global threat index; no invented attack count, global exploitation rate or forecast" (02:80).
- Chart pages "use measured time points, units and missing gaps" ([04-production.md:137](../design/PacketWeather-v0.21/04-production.md)).
- Retention ([02-intelligence.md:99](../design/PacketWeather-v0.21/02-intelligence.md)): "normalized facts target 90 days, daily aggregates 365 days, publication ledger 90 days".

### Recommended structure

**Precedent.** The station already maps pages the design does not name onto design products: the Local Forecast and Extended Forecast are station pages of the conditions and patch products (docs/08 "Forecast pages", line 520). History pages follow that precedent inside `trends`.

**One trends airing (60 s):**

1. **The 14-day KEV chart.** It is unchanged: the design's `kev.weekly`, today's `KevTrend` and `pages/trends.rs` `trend_chart`. It is the part that already works and matches the visual reference ("stepped bars with labeled units, dates and source").
2. **Two or three period pages for one period.** The period is week, month, quarter or year, chosen as the least recently aired (ties go in that order). This is the same rule as docs/08:518 "Feature rotation", kept in `AiredHistory` under a key per period.

**Why this split:**

- At about 150 words a minute, with a 10 s page minimum (docs/08:515), the intro and the chart page need about 18 s with their three sentences (`trends.kev`, `trends.previous`, `trends.caveat`). That leaves about 40 s, which is three pages of one period.
- Showing all four periods in one airing would give each period a single page and cost every period its names.
- The trends mode airs about once in five blocks when all modes are eligible, about every 50 minutes. With one period per airing, each period returns about every 3 hours 20 minutes.
- Pages that do not fit rotate to later airings by the existing page-sizing rule ("the rest rotate to later blocks", docs/08:515).

**Eligibility does not change.** Trends is eligible while the KEV trend is publishable (fresh, complete catalog). History pages never make trends eligible on their own, because a mode needs "content of its own".

**Fallback does not change.** With no fresh complete catalog, trends falls back to source status as it does today. A period page whose metric is unknown is left out, never drawn as zero.

### What docs/08 must record (one entry under "Scoring decisions" or a new "History pages" section)

1. **Product mapping.** History pages are station pages of `trends`, with no new product, slot or rotation mode. The reasons are `verify-design.py:24` and the 17-product assertion, the `analytics.history` binding, 02:175 and v0.12 `01-product.md:26`.
2. **Periods.** Each period is a rolling window of completed UTC days, with an equal prior window:

   | Period | Window |
   |---|---|
   | Week | 7 days |
   | Month | 30 days |
   | Quarter | 91 days (13 weeks) |
   | Year | 364 days (52 weeks) |

   - Rolling windows keep the current and prior windows the same length, which "KEV change" needs. Calendar months differ by up to three days.
   - 91 and 364 days divide into whole weeks, so the quarter and year charts have whole weekly bars.
   - The page states the exact dates, so "past year" is never vaguer than the screen.
3. **Records.** Records use calendar units: ISO weeks starting Monday, calendar months, quarters and years, all UTC. A record needs a name such as "WEEK OF 7 MAR 2022". The KEV catalog's launch batch on 3 Nov 2021 is excluded and stated (see section 4).
4. **Daily aggregates.**
   - Built as `daily_aggregates` and kept `daily_aggregates_target` days (365). `RetentionDays` reads the field.
   - The "not built" line at docs/08:319 is removed.
   - A consequence: station-accrued metrics never show a prior-year comparison. That would need 728 days, and the design target is 365.
5. **Backfill.**
   - Which endpoints are read once for history, and their completeness rule: a window is complete only when the source's oldest returned record is older than the window start.
   - docs/08:321 changes. Statuspage incident history is now read, but only `created_at`, `resolved_at` and `impact`.
6. **Exclusions.** EPSS and CVE-volume metrics stay off the history pages, for the reasons in section 4.
7. **Narration.** The history templates added to the station catalog, with their `authorization`.

## 2. Period analogue: what the 4000 and Weatherscan did

From [weatherstar_product_structure.md](../research_notes/PacketWeather%20on%20air%20information%20design/weatherstar_product_structure.md):

- **Almanac.** Sunrise and sunset for today and tomorrow, plus moon phases, all computed on the unit, so it "never expired". It replaced "Regional Information" on 20 Feb 1991 ([Wikipedia](https://en.wikipedia.org/wiki/WeatherStar); [TWC Classics timeline](https://twcclassics.com/information/weatherstar-4000-timeline.html)).
  - ws4kp lays it out as a label-and-value table: two days × (sunrise, sunset), then four moon phases with dates ([ws4kp almanac.mjs](https://github.com/netbymatt/ws4kp/blob/main/server/scripts/modules/almanac.mjs)).
  - The grammar: a dated column header, labelled rows, aligned values, no prose.
  - The official STAR 4000 product guide (section G) confirms that the 4000 Almanac had **no** records, normals or monthly precipitation ([STAR 4000 product guide](https://cg-wiki.org/_media/twc/star4000_prod_gde.pdf)).
  - Records ("record high, with year") come from the climate almanac grammar of NWS stations. One example is the [Cornell NRCC almanac](https://www.nrcc.cornell.edu/wxstation/almanac/almanac.html), which gives each record with its date and states the station's period of record. PacketWeather borrows that grammar: the record, its date, and "records from <date>".
- **30 Day Outlook (R09, 1991).** Title "Outlook", the period centred ("NOVEMBER"), a blank row, then a 32-column body: "TEMPERATURES ARE EXPECTED TO BE / NEAR NORMAL…" ([R09](https://twcclassics.com/view.php?file=4k-30-day-outlook91)).
  - This is a forecast. **Do not borrow it for history.** Its "near normal" is a climatology the station does not have (docs/08:317, "Climatology … numeric_thresholds is null"). A history page never says "normal", "above normal" or "expected".
- **LDL month-to-date.** The text LDL "showed only current observations and month-to-date precipitation". Each line is one fact: `JULY PRECIPITATION: 0.75 IN` (R07).
  - The grammar: a named calendar period, a colon, a value with its unit.

**What PacketWeather borrows:**

| 4000 element | History-page form |
|---|---|
| Almanac label/value table with dated header | One-subject table: header names the period and its dates; rows are named vendors, providers or countries with the figure for this period and the prior one |
| Record high with its year | "MOST KEV LISTINGS IN A WEEK" with the count and "WEEK OF 7 MAR 2022" |
| Normal | **Not borrowed.** The prior period is shown as "PRIOR 30 DAYS", never as "normal". The station has no climatology. |
| Period centred over body (R09) | Period as the title's context line, as "Cyber" is today (docs/08:120, context over product): "Past Month" over "Historical Trends" |
| LDL `JULY PRECIPITATION: 0.75 IN` | The one-fact line grammar for the first body line: `3 DEC-9 DEC: 11 KEV LISTINGS` |

## 3. Data and retention

### What the station keeps today

The schema and pruning live in `crates/newsroom/src/store.rs`. The rules are in docs/08 "Newsroom notes" (lines 186-202) and `config/runtime-profile.json` `retention_days`.

| Store | Retention | History value |
|---|---|---|
| `observations` | `normalized_observations_target` 90 days by `last_received_unix`, except evidence cited by a retained publication (`store.rs:494-520`) | **KEV:** every catalog member is re-received on each fetch, so the whole catalog (back to 3 Nov 2021) is always present with `date_added`, `vendor`, `product`, `due_date`, `ransomware_use` (`crates/contracts/src/observation.rs:89-100`). **Outages (Statuspage), traffic (IODA), media (GDELT):** 90 days. **EPSS:** 7 days for CVEs a card can show, otherwise the newest only (`store.rs:276-295`). |
| `publications` | `publication_ledger_target` 90 days by `created_unix` | Each revision's per-audience `CurrentCondition` and validity interval: the only source for the station's own condition record |
| `claims`, `publication_claims` | while a retained publication carries them | Retrospective wording and credits |
| `corrections` | never pruned (append-only) | Corrections history |
| `playout/as-aired.jsonl` | Append-only file. docs/08 states no rotation. | What actually aired (items drawn, evidence ids, `store.rs` not involved) |
| daily aggregates | **not built** (docs/08:319) | None yet |

**How far back real station history goes.** The pod started on 10 Dec 2026, so today the station holds less than one day of its own publications. The current KEV trend has 14 completed days only because it is computed from the catalog's own dates, not from station records.

**Retention has a consequence.** Publications and non-KEV observations are pruned at 90 days, so quarter and year windows for those metrics need the daily aggregates. Without them the station would lose the data before the window filled.

### Sources with their own dated history

These were checked live on 10 Dec 2026 with a generic client and no project details. The registry endpoints are in `intelligence/source-registry.json`, and every source ships `live_enabled: false`.

**CISA KEV.**

- **Endpoint:** [known_exploited_vulnerabilities.json](https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json), already the registered `kev` source. The [schema](https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities_schema.json) is dated 09-02-2026.
- **Fields:** `dateAdded`, `dueDate`, `vendorProject`, `product`, `knownRansomwareCampaignUse`.
- **Depth:** 1,825 entries, `dateAdded` from 2021-11-03 to 2026-12-10.
  - Per year: 311 (2021), 555 (2022), 187 (2023), 186 (2024), 245 (2025), 341 (2026 to date).
  - 287 entries carry the launch date of 3 Nov 2021.
  - Ransomware flags: Known 364, Unknown 1,461.
- **Licence:** [CC0 1.0](https://www.cisa.gov/sites/default/files/licenses/kev/license.txt), which does not cover the CISA logo or DHS seal. On-air credit is a station rule, not a licence term.
- **Change history:** the [cisagov/kev-data](https://github.com/cisagov/kev-data) git history is the only change record. KEV has no revision log, so a ransomware flag's change date is known only from that history.
- **Backfill:** none is needed. The catalog the station already holds is the history.

**IODA.**

- **Endpoints:** `https://api.ioda.inetintel.cc.gatech.edu/v2/outages/events`, and `…/outages/alerts`.
  - Parameters: `from`/`until` (Unix s), `entityType=country`, `entityCode`, `datasource`, `limit`, `page`.
  - Event fields: location, start, duration, method, datasource, score.
- **Depth:** country alerts are present from April 2022. Queries for 2021 and January 2022 came back empty. A 364-day year window and its prior window (from December 2024) are inside that depth.
- **Rate limit:** none published. Unfiltered queries took 3-5 s and some failed.
  - Backfill one country-filtered month at a time, serially.
  - A failed page leaves the window incomplete. It is never counted as zero.
- **Credit:** responses carry "Copyright (c) 2021-2025 Georgia Tech Research Corporation". Credit IODA, Internet Intelligence Research Lab, Georgia Tech ([CAIDA/IODA](https://www.caida.org/projects/ioda/)).

**Statuspage incidents.**

- **Endpoint:** `GET /api/v2/incidents.json` returns "the 50 most recent incidents" ([githubstatus.com/api](https://www.githubstatus.com/api)). It has no paging and no date parameters. The design already names it for resolved history ([adapter-contracts.json:113](../design/PacketWeather-v0.21/intelligence/adapter-contracts.json)).
- **Depth:** GitHub's 50 incidents reached back to 26 Oct 2026, about 6 weeks. Quieter providers reach further.
- **Fields:** `created_at`, `started_at`, `resolved_at`, `impact`, `incident_updates[].affected_components[{old_status,new_status}]`.
- **Component durations cannot be derived honestly.**
  - 201 component entries in the sample were `operational→operational`.
  - `components[]` holds the component's current status.
  - Hours therefore mean `resolved_at − started_at` of the incident, as the provider declared it.
- **Coverage rule:** a provider's window is complete only when its oldest returned incident started before the window start. After the backfill, the station's polling keeps the aggregates going.
- **Other providers:**
  - GCP's `incidents.json` carries begin and end dates and is treated the same way.
  - AWS, Azure, Okta and Fastly publish RSS without durable history and accrue only.

**GDELT DOC 2.0.**

- **Endpoint:** [`/api/v2/doc/doc`](https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/) with `mode=timelinevolraw`, which gives matched counts and the `norm` total. That is the registry's mode.
- **Window:** `STARTDATETIME`/`ENDDATETIME` "must be within the last 3 months".
- **Rate limit:** about one request per 5 s; 429 otherwise ([GDELT note](https://blog.gdeltproject.org/?p=15416)).
- **Backfill depth:**
  - Week and month backfill fully, and so does the month's prior window.
  - The quarter backfills only if the API accepts the 91-day start on that day. Otherwise it accrues.
  - Anything older (prior quarter, year) accrues in the daily aggregates. BigQuery GKG is out of scope: it needs credentials and a different query model.
- **Terms:** use "must include a citation to the GDELT Project and a link" ([about](https://www.gdeltproject.org/about.html)). The public ledger carries the link; on air it is the credit "GDELT PROJECT".

**EPSS** (for completeness; not used on history pages, see section 4).

- **API:** [api.first.org/data/v1/epss](https://api.first.org/epss) `date=` from 2021-04-14. `scope=time-series` returns 30 days only.
- **Daily files:** `https://epss.empiricalsecurity.com/epss_scores-YYYY-MM-DD.csv.gz`.
- **Model changes** (from the file headers): v2022.01.01 (4 Feb 2022), v2023.03.01 (7 Mar 2023), v2025.03.14 (17 Mar 2025), v2026.06.15 (15 Jun 2026). The past year spans a model change, which is one more reason to keep EPSS off history pages.

**NVD / CVE** (not used; see section 4).

- **NVD API 2.0:** `pubStartDate`/`pubEndDate` limited to 120 days per call, 2,000 results per page, and 5 requests per 30 s without a key, 50 with one ([start-here](https://nvd.nist.gov/developers/start-here)).
- **Bulk:** [cvelistV5](https://github.com/CVEProject/cvelistV5) publishes a daily full-baseline zip. Its known date errors in pre-2023 and May-June 2024 records are another reason to stay out.

**The station's own history** (cannot be backfilled):

- publications and conditions from 10 Dec 2026
- `playout/as-aired.jsonl` from the same day

## 4. Metrics per period

Every metric below has the following, carried in the page's claim as 02:167 requires for derived metrics ("calculation version, denominator, units, window and input evidence"):

- a definition
- a unit
- a window: the period's completed UTC days, and its prior window of equal length
- a caveat that airs as the footer note or as a spoken line

### Defined metrics

**M1. KEV listings by vendor.**

- **Definition:** distinct CVEs whose `dateAdded` falls in the window, grouped by `vendorProject`.
- **Unit:** listings.
- **On screen:** the window total, then the top four vendors by count (ties by name), each with this window and the prior window.
- **Caveat:** "CATALOG LISTINGS ARE NOT ATTACKS." (the design's `trends.caveat`, as the footer note).
- **Source:** the current complete catalog, so the counts reflect today's catalog.
- **Second caveat** (narration only, when it applies): "CISA has removed {n} entries since…". This airs only if removals are known from the newsroom's own withdrawal tombstones. Otherwise nothing is said.

**M2. Ransomware-linked listings.**

- **Definition:** of M1's listings, those with `knownRansomwareCampaignUse = "Known"`.
- **Unit:** listings. It is shown as "2 OF 48", never as a bare percentage (02:85 "report counts").
- **Caveat:** "AS FLAGGED IN TODAY'S CATALOG." CISA can change Unknown to Known after listing, so a past window's share is today's flag on past listings, not the share as it stood at the time. Recent windows also read low because flags arrive late. Today's catalog shows 2 of 48 for the last 30 days, against 31 of 349 for the last 52 weeks. So the page never compares the ransomware share across periods. It shows this window's "k OF n" only.

**M3. US agency deadlines that fell due.**

- **Definition:** listings whose `dueDate` falls in the window, grouped by vendor.
- **Unit:** listings.
- **Label:** "US AGENCY DEADLINES" (the on-air rule: every deadline is prefixed "US AGENCIES" or "US"). BOD 22-01 binds federal civilian agencies only.
- **Caveat:** "A DEADLINE IS NOT PROOF OF PATCHING." The station has no evidence of who patched.
- **Never shown:** "missed", "overdue" or any compliance claim.

**M4. Provider incidents.**

- **Definition:** incidents a monitored provider created on its status page in the window, from `incidents.json` (backfill) and then from the daily aggregates. Grouped by provider (the registry's trusted display name).
- **Measures:**
  - count
  - hours open, the sum of (`resolved_at` or as-of) − `started_at`, clipped to the window
  - the provider's own `impact` (`none`, `minor`, `major`, `critical`)
- **Unit:** incidents; hours.
- **Caveats:**
  - "HOURS FROM OPENED TO RESOLVED." These are not outage hours. An incident can be open while service works.
  - Providers decide what they post.
- **"Hours of partial or major outage" is not a metric.** Component-level status time is not in the incident list (docs/08:321 and the source notes below). Airing it would mean inventing durations.
- **Coverage:** only providers whose feed carries dated history (Statuspage and GCP). The RSS-only providers (AWS, Azure, Okta, Fastly) count from the day the station started monitoring them.

**M5. Measured country outages.**

- **Definition:** IODA outage events for country entities that overlap the window, grouped by country (the registry's geography name).
- **Unit:** events; hours (event duration clipped to the window).
- **Caveat:** "MEASURED CONNECTIVITY DROPS; NO CAUSE IS STATED." This follows 02:93 "Never infer geopolitical attribution or cause from connectivity data", and docs/08:305: IODA is a measured signal, never an audience's evidence.
- **Never shown:** an attack verb, an arrow or a severity word.

**M6. Station condition record.**

- **Definition:** for each audience, the time in the window during which a valid PacketWeather publication held each `CurrentCondition`. A publication holds from its `created_unix` until the next revision's `created_unix` or its own `valid_until_unix`, whichever comes first.
- **Unit:** days, to one decimal (0.1 day is 2.4 hours).
- **Labels:** the literal board labels (`renderer/src/pages/conditions.rs:20-32`): "No new reports", "No widespread harm established", "Localized incident", "Severe observed", "Verified recovery", "Unknown".
- **"NOT PUBLISHED"** is a separate row for time with no valid publication (the station down, paused or expired). It is never merged into Unknown.
- **Caveat:** "PACKETWEATHER'S OWN ASSESSMENTS." This is the current-condition axis only. The outlook axis is never summed, because it is prospective.
- **Not backfillable.** Re-running CICM on past evidence would be hindsight (v0.12 `13-impact-conditions.md:79`: replay only evidence available at each cutoff), and it would present conditions the station never published.

**M7. News-coverage share.**

- **Definition:** for each monitored GDELT query, Σ matched ÷ Σ total × 100 over the window's bins. This is 02:91 "sum matched articles / sum monitored articles … not average of percentages". The query's registry name names it.
- **Unit:** percent of indexed articles, always with "OF [N] ARTICLES" in narration.
- **Caveat:** "NEWS COVERAGE IS NOT A MEASURE OF TECHNICAL SEVERITY." (the station's media caveat).
- **Comparable only** for the same query and the same index.

**M8. Records.**

- **Definition:** the calendar unit with the highest M1 total since records start.
  - Units: ISO week, month, quarter, year (UTC).
  - Shown with its leading vendor and the latest completed unit's value.
- **Records start** after the catalog's launch batch. The catalog opened on 3 Nov 2021 with its launch set, which was the backlog, not a week of additions. Records therefore run from the first full ISO week after launch, and the page says so: "RECORDS FROM 8 NOV 2021".
- A station record (M6) gets records only once a full calendar unit is recorded.

### Data available per period today (10 Dec 2026)

| Metric | Week | Month | Quarter | Year | Prior period | Source |
|---|---|---|---|---|---|---|
| M1 KEV by vendor | yes | yes | yes | yes | yes, all periods | catalog, in the DB now |
| M2 ransomware-linked | yes | yes | yes | yes | yes | catalog |
| M3 deadlines fell due | yes | yes | yes | yes | yes | catalog |
| M8 records | yes | yes | yes | yes | n/a | catalog |
| M4 provider incidents | yes (backfill) | yes for most providers. GitHub's 50 incidents reach 26 Oct, which covers the month but not its prior window. | accrues (complete 11 Mar 2027), unless a quiet provider's 50 incidents reach back far enough | accrues (9 Dec 2027) | same rule on the prior window | incidents.json, then aggregates |
| M5 IODA outages | yes (backfill) | yes | yes | yes | yes. Data starts April 2022. | IODA events API |
| M7 coverage share | yes (backfill) | yes | yes (DOC API 3-month lookback) | accrues: complete from 9 Dec 2027 | week and month yes; quarter accrues to Jun 2027 | GDELT timeline, then aggregates |
| M6 station record | accrues: complete 17 Dec 2026 | 9 Jan 2027 | 11 Mar 2027 | 9 Dec 2027 | each prior window completes one window later; year prior never (365-day retention) | publications, then aggregates |

**Until a window is complete:**

- A source-backed metric with partial coverage states its coverage on the page: "GITHUB: COVERS FROM 2 OCT". It does not scale or fill in.
- A station metric shows what is recorded, with "RECORDED 3 OF 7 DAYS", and no comparison until the prior window is complete too.
- With nothing recorded, the page is two lines: "STATION RECORDS BEGIN" and "10 DEC 2026". It stays in the rotation, so the date is said, but it is never the only period page.

### Considered and left out

- **EPSS.**
  - It is a forecast ("probability of exploitation in the next 30 days"). Airing past forecasts on a history page is "history presented as a prediction" in reverse, a prediction presented as history.
  - 02:88 forbids averaging probabilities across CVEs, so no period summary exists that obeys the rule.
  - Model versions change (v4 on 17 Mar 2025, see below), and 14:68 says "never interpret a model migration as a threat spike".
  - EPSS stays on vulnerability cards.
- **CVE or NVD publication volume.**
  - The count measures CNA output, not vulnerabilities or risk, and a named form ("most records: assigner X") rewards bulk assigners.
  - The station ingests CVE deltas, not the corpus.
  - NVD's 120-day range and rate limits make a year's backfill a long job for little meaning.
  - It is not built. If wanted later, the cvelistV5 bulk release is the honest source.
- **Daily-record extremes** ("fewest listings in a week: 0") are left out. They name nothing.

## 5. Page designs

**The grid.** 32 characters × 7 lines, six under a correction strip, in R08 lettering ([on-air information design](PacketWeather%20on%20air%20information%20design.md), "Keep the 32×7 grid").

**Page parts.** Each page has:

- a two-line title: period over "Historical Trends", the recipe title (layouts.json:653)
- one subject
- a footer note of 43 characters at most, carrying the caveat
- one or two credit lines: issuer, then "RETRIEVED 10 DEC 2026" or the interval

**Fitting names.** A name that does not fit its label column takes its row alone and its figures move to the next row, as the conditions REPORTS rule does. No name is cut or abbreviated beyond the registry's display name. The catalog's longest `vendorProject` is 32 characters ("Hewlett Packard Enterprise (HPE)"), so this rule is needed in practice. The KEV figures are real, computed from the catalog retrieved on 10 Dec 2026 over completed UTC days. Bracketed values are illustrative.

### Page order per period

Pages are listed in priority order. Pages after the first rotate by least recently aired within the period.

| Period | Page 1 (always) | Then, rotating |
|---|---|---|
| Week | KEV by vendor table (M1-M2) | US deadlines (M3), provider incidents (M4), IODA (M5), station record (M6, one audience a page, audiences rotate), coverage (M7), records: weeks (M8) |
| Month | KEV by vendor table | same set, plus records: months |
| Quarter | KEV by vendor table | same set, plus a 13-point weekly chart of listings (design `trend` payload) |
| Year | KEV by vendor table | same set, plus a 52-point weekly chart (design `trend` payload, 52 ≤ 96 points) and records: years |

### KEV by vendor: the Almanac table (month shown)

```
Past Month / Historical Trends
--------------------------------
10 NOV-9 DEC: 48 KEV LISTINGS
VENDOR          30 DAYS  PRIOR
MITEL                 5      0
MICROSOFT             4      1
CISCO                 3      2
DANFOSS               3      0
RANSOMWARE-LINKED: 2 OF 48
--------------------------------
note:   CATALOG LISTINGS ARE NOT ATTACKS.
credit: CISA KEV CATALOG
        RETRIEVED 10 DEC 2026 18:00 UTC
```

- Line 1 uses the LDL one-fact grammar.
- Lines 2-6 are the Almanac label/value table: named vendors, this window, the prior window of equal length.
- No percentages and no arrows.
- Narration (station catalog: the two existing templates plus three new ones):
  - `trends.kev` (existing): "The CISA catalog logged 48 new known exploited listings over the last 30 days."
  - `trends.previous` (existing): "That compares with 34 in the 30 days before, according to CISA."
  - `history.vendor` (new): "Mitel led with 5, then Microsoft with 4."
  - `history.ransomware` (new): "CISA marks 2 of the 48 as used in ransomware campaigns."
  - `trends.caveat` (existing): "Catalog listings are not a count of attacks."

### Records (year shown)

```
Past Year / Historical Trends
--------------------------------
KEV RECORDS FROM 8 NOV 2021
MOST LISTINGS IN A WEEK
  95, WEEK OF 28 FEB 2022
MOST IN A YEAR
  2022: 555 LISTINGS
LAST 52 WEEKS: 349
  MICROSOFT LED WITH 44
--------------------------------
note:   CATALOG OPENED 3 NOV 2021.
credit: CISA KEV CATALOG
        RETRIEVED 10 DEC 2026 18:00 UTC
```

- Narration (`history.record`, new): "The most listings CISA added in one week remains 95, in the week of the twenty-eighth of February 2022."
- The figures are from the 10 Dec 2026 catalog. The week record (Cisco 38, Microsoft 27 of the 95) and the month record (March 2022, 226) are real records, not launch-batch artefacts.

### Year chart (design `trend` payload)

- Payload: metric "KEV listings per week", unit "listings", 52 points, each `at` the week's first day, `value` null for a week without a complete count.
- Rendered with the existing `trend_chart` grammar: stepped bars, value axis zero/half/peak, N/A gaps.
- Weekly labels are thinned to month initials under the axis, because 52 date labels do not fit.
- The summary row reads "LAST 52 WEEKS 349", "PRIOR 52 WEEKS 244", "CATALOG TOTAL 1,825" (figures from the 10 Dec 2026 catalog).

### US agency deadlines that fell due (week shown)

```
Past Week / Historical Trends
--------------------------------
US AGENCY DEADLINES 3-9 DEC
VENDOR          7 DAYS   PRIOR
PING IDENTITY         2      0
MICROSOFT             1      0
REJETTO               1      0
ALL VENDORS           6     18
--------------------------------
note:   A DEADLINE IS NOT PROOF OF PATCHING.
credit: CISA KEV CATALOG, BOD 22-01
        RETRIEVED 10 DEC 2026 18:00 UTC
```

- Narration (`history.due`, new): "Deadlines for U.S. federal agencies fell due on 6 catalog listings over the last 7 days, Ping Identity the most with 2, according to CISA."

### Provider incidents (month shown)

```
Past Month / Historical Trends
--------------------------------
STATUS PAGE INCIDENTS
PROVIDER     INCIDENTS   HOURS
GITHUB               4    31.5
CLOUDFLARE           3     6.0
ATLASSIAN            1     2.2
MAJOR OR CRITICAL: GITHUB 1
--------------------------------
note:   HOURS FROM OPENED TO RESOLVED.
credit: GITHUB, CLOUDFLARE, ATLASSIAN
        STATUS PAGES, 10 NOV-9 DEC
```

- Narration (`history.incidents`, new): "GitHub's status page recorded 4 incidents over the last 30 days, open for 31 and a half hours in all."
- With partial depth the header row reads "GITHUB: COVERS FROM [2 OCT]" and that provider's prior column reads "N/A".

### Measured country outages (quarter shown)

```
Past Quarter / Historical Trends
--------------------------------
IODA MEASURED OUTAGES
COUNTRY        EVENTS    HOURS
[IRAN]             [6]    [88]
[PAKISTAN]         [4]    [21]
[CUBA]             [2]    [30]
11 SEP-9 DEC, 91 DAYS
--------------------------------
note:   NO CAUSE IS STATED OR IMPLIED.
credit: IODA, GEORGIA TECH
        11 SEP-9 DEC 2026
```

- Narration (`history.outages`, new): "Connectivity measurements from IODA recorded [6] outage events in [Iran] over the last 91 days."

### Station condition record (week shown, one audience)

Partway through the first week:

```
Past Week / Historical Trends
--------------------------------
CONSUMERS: STATION RECORD
RECORDED 3 OF 7 DAYS
NO NEW REPORTS        2.1 DAYS
LOCALIZED INCIDENT    0.4 DAYS
UNKNOWN               0.3 DAYS
NOT PUBLISHED         0.2 DAYS
--------------------------------
note:   PACKETWEATHER'S OWN ASSESSMENTS.
credit: PACKETWEATHER
        FROM 10 DEC 2026
```

Before a full day is recorded:

```
CONSUMERS: STATION RECORD
STATION RECORDS BEGIN
10 DEC 2026
```

- Narration:
  - `history.conditions` (new): "PacketWeather's own record: over the last 3 days, consumers spent 2.1 days at no new reports."
  - `history.records_begin` (new, fixed): "Station records begin on the tenth of December, 2026."
- The station credit is the station identity. 02 forbids fabricated external credits for local content.
- "No widespread harm established" is 30 characters, so its figure takes the next row.

### News-coverage share (month shown)

```
Past Month / Historical Trends
--------------------------------
NEWS COVERAGE SHARE
QUERY          30 DAYS   PRIOR
RANSOMWARE        0.41%  0.38%
DATA BREACH       0.22%  0.25%
SHARE OF INDEXED ARTICLES
--------------------------------
note:   COVERAGE IS NOT TECHNICAL SEVERITY.
credit: GDELT PROJECT DOC 2.0
        10 NOV-9 DEC 2026
```

- The query names and shares are illustrative.
- Narration (`history.coverage`, new): "Media coverage measured by the GDELT Project: ransomware made up 0.41 percent of [N] indexed articles over the last 30 days."

### Narration additions (station catalog, `production/narration/catalog.json`, class `trends`)

| id | Text | authorization |
|---|---|---|
| `history.intro` | "Now, a look back at the past {period}." | reviewed_local |
| `history.vendor` | "{vendor} led with {count}{rest}." | approved_claim_required |
| `history.ransomware` | "{source} marks {known} of the {count} as used in ransomware campaigns." | approved_claim_required |
| `history.due` | "Deadlines for U.S. federal agencies fell due on {count} catalog listings over the last {days} days, {vendor} the most with {n}, according to {source}." | approved_claim_required |
| `history.incidents` | "{provider}'s status page recorded {count} incidents over the last {days} days, open for {hours} hours in all." | approved_claim_required |
| `history.outages` | "Connectivity measurements from {source} recorded {count} outage events in {country} over the last {days} days." | approved_claim_required |
| `history.conditions` | "PacketWeather's own record: over the last {days} days, {audience} spent {held} days at {condition}." | approved_claim_required |
| `history.coverage` | "Media coverage measured by {source}: {query} made up {share} percent of {total} indexed articles over the last {days} days." | approved_claim_required |
| `history.record` | "The most listings {source} added in one {unit} remains {count}, in the {unit} of {date}." | approved_claim_required |
| `history.records_begin` | "Station records begin on the tenth of December, 2026." | reviewed_local |
| `history.retrospective` | "This is a record of the past, not a forecast." | reviewed_local |

- The airing's last period page closes with `history.retrospective`, the retrospective label of 02:175.
- `trends.intro` stays for the chart page. `history.intro` introduces the period pages.
- Every `{source}` is the trusted spoken name from the registry. Numbers come from typed claim fields, never from page text (C10).

## 6. What never airs

- **Extrapolation.** No projected period totals, no "on pace for", and no partial windows scaled to full ones. A partial window says how much it covers.
- **Invented baselines.** No "normal", "average week" or "typical", and no climatology. The only comparison is the prior window of equal length, labelled with its length. A percent change is shown only when the prior value is above 0 (02:85), and is never needed when both counts are shown.
- **Counts without names.** Every count sits next to the vendor, provider, country, query or audience it belongs to. A total ("48 KEV LISTINGS") is the named metric of a table whose rows name its leaders. There are no "others" or "N vendors" rows.
- **History presented as a prediction.**
  - No history page uses forecast-lexicon outlook words (watch, outlook, expected, likely).
  - No page sets or influences a condition. Aggregates are never inputs to CICM, as 13:56 requires ("do not use them as current-state indicators").
  - The retrospective label airs every time.
- **Others:**
  - EPSS on history pages
  - "missed" or "overdue" deadlines
  - outage cause or attribution
  - "outage hours" from incident durations
  - a station condition record reconstructed for days before 10 Dec 2026
  - zero drawn for an unknown day

## Implementation checklist by crate

Products and renderer work waits until the in-flight edits there have landed.

**contracts** (`crates/contracts`)

- [ ] `publication/history.rs`:
  - `HistoryView { periods: Vec<PeriodHistory>, records: Vec<Record>, station_from: String, credit_ids }`
  - `PeriodHistory { period: Period, from, to, prior_from, prior_to, kev: KevHistory, due: Vec<Named>, incidents: Option<IncidentHistory>, outages: Option<OutageHistory>, coverage: Option<CoverageHistory>, conditions: Option<ConditionHistory> }`
  - Every count is a `Named { name, current, prior: Option<u32>, claim_id }`.
  - Coverage-limited fields carry `covers_from`.
  - `deny_unknown_fields` and serde round-trip tests.
- [ ] `Publication.views.history: Option<HistoryView>`.
- [ ] `scene.rs`: `PageBody::History { period, subject }`, with one variant per subject page. The year and quarter charts reuse the design `trend` payload shape (metric, unit, points with null gaps).

**newsroom: aggregation and storage** (`crates/newsroom`)

- [ ] Schema 5: `daily_aggregates(day TEXT, metric TEXT, subject TEXT, value REAL, unit TEXT, complete INTEGER, origin TEXT CHECK(origin IN ('station','backfill')), source_id TEXT, computed_unix INTEGER, calc_version INTEGER, PRIMARY KEY(day, metric, subject))`.
  - Rows are written once per completed UTC day, after the day ends and the day's sources have reported.
  - A backfilled day is replaced only by a later complete retrieval, logged.
- [ ] `config.rs`: `RetentionDays.daily_aggregates_target`. In `store.rs` `prune`, delete aggregates older than it.
- [ ] Aggregators:
  - M4: from outage observations and backfilled incidents, per provider and day: incidents created, hours open clipped, max impact.
  - M5: from IODA events, per country and day: events, hours.
  - M6: from `publications`, per audience, condition and day: hours, plus "not published" hours.
  - M7: from media observations, per query and day: matched, total.
- [ ] `derive.rs`: `history(&KevState, aggregates, as_of) -> Option<HistoryView>`.
  - KEV metrics (M1-M3, M8) are computed from catalog members like `kev_trend` (`derive.rs:339`), only when the catalog is fresh and complete.
  - Each period gets lineage and claims (`claims.rs`, as `kev_trend` at `claims.rs:553`), with the calculation version, window and denominator.
- [ ] Tests: KEV window and prior counts; launch-batch exclusion from records; ransomware share as "k of n"; a window is partial when the oldest source record is newer than the window start; condition hours stop at `valid_until` and count gaps as not published; an aggregate past retention is pruned; aggregates never reach CICM inputs.

**acquisition backfill** (`crates/acquisition`, broker only; `crates/parsers`)

- [ ] Registry fetch fields for history endpoints (all `live_enabled: false` as shipped):
  - Statuspage `GET /api/v2/incidents.json` for each Statuspage provider. This is already named in `adapter-contracts.json:113` as the resolved-history path.
  - GCP `incidents.json` (already the registered endpoint).
  - IODA `outages/events` with `from`/`until`.
  - GDELT `TimelineVolRaw` with an explicit window for backfill.
- [ ] A one-time backfill job per source, run by the broker at start when the source has no aggregate history, then daily. Cursors are in `acquisition/cursors.json`. Rate limits are as in section 3. The User-Agent is the broker's existing generic one.
- [ ] Parsers:
  - Statuspage incident list to `Outage` with `created_at`, `resolved_at` and `impact` added.
  - IODA event to `Traffic` (or a new `OutageEvent` payload) with start and duration.
  - Untrusted-input crates keep their panic denies.
- [ ] Parser fixtures from saved responses, with tests for truncated lists (exactly 50 incidents means coverage is limited).

**products** (`crates/products`)

- [ ] `views.rs` `trend()`: after the existing chart draft, append the chosen period's drafts. The chart draft is unchanged.
- [ ] `feature.rs` or `rotation.rs`: period choice by least recently aired (`AiredHistory` key `trends.period.<p>`), ties in the order week, month, quarter, year. The subject pages after page 1 rotate the same way.
- [ ] Display lines on the 32-column grid (`limits.rs` budgets): names with figures moved to the next row when too long, "N/A" for unknown prior, "COVERS FROM", "RECORDED k OF n DAYS", "STATION RECORDS BEGIN / 10 DEC 2026".
- [ ] Credits: two lines, issuer then retrieval time or interval. Station pages are credited to PACKETWEATHER only.
- [ ] Tests: the period rotates across airings; the chart page stays first; a partial window never shows a prior column; no draft has a count without a name; a page with an unknown metric is left out.

**renderer** (`crates/renderer`)

- [ ] `pages/history.rs`, a new file so `pages/trends.rs` stays under the 600-line limit:
  - the label/value table (Almanac) in R08 lettering with right-aligned figure columns
  - the records layout
  - the chart for 13 and 52 weekly points, reusing `trend_chart`'s bars, gaps and axis
  - month-initial labels for 52 points
- [ ] Title: period over "Historical Trends", context over product (docs/08:120).
- [ ] Footer notes within 43 characters, as listed above.
- [ ] Goldens for one page per subject and period, the "STATION RECORDS BEGIN" page, a partial-coverage page and a correction-strip (six-line) case. Run admission (`Renderer::validate`) over the longest real vendor, provider and country names.

**narration** (`crates/narration`)

- [ ] Add the eleven `history.*` templates to `production/narration/catalog.json` with their bindings. `compile/records.rs` speaks the period pages in visible order, then `history.retrospective`.
- [ ] Dates are spoken as on screen, numbers from typed fields, and the source is named in each sentence.
- [ ] Tests: every displayed name is spoken in the displayed order; no undisplayed figure is spoken; the retrospective line closes the period; the page length stays within the slot at the voice's natural pace.

**docs** (`docs/08-runtime-layout.md`)

- [ ] Record the seven decisions listed in section 1, remove the "Daily aggregates … not built" line, and change the Statuspage update-history line.

**stationctl / xtask**

- [ ] `stationctl check`: every `history.*` template is bound, and `daily_aggregates_target` is read.
- [ ] `cargo xtask ci` passes, including check-design: `products.json` still has 17 products and the rotation is unchanged.
