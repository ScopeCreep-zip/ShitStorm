# Service-status, internet-measurement, news and media-attention sources, and deterministic news handling (state as of 2026-12-09/10 UTC)

Method. "Probe" means an unauthenticated HTTP GET sent on 2026-12-09 (US time; 2026-12-10 ~06:45 UTC) with the generic User-Agent `Mozilla/5.0 (compatible; generic-feed-check/1.0)`. Probe results are cited to the endpoint URL itself. "Docs" means a primary documentation page was read. This note rechecks and extends `research_notes/Cyber weather station external research/status_telemetry_sources.md` (cited below as "prior note A") and `news_rights_and_nlp.md` ("prior note B"). Licensing is settled for this station, so terms are recorded only where they change what the adapter must emit (for example a required credit string). Design files compared: `design/PacketWeather-v0.21/intelligence/source-registry.json`, `adapter-contracts.json`, `evidence-rules.json`, `tools/newsroom_reference.py`.

## Q1. Service-status feeds: Statuspage v2 (Cloudflare, GitHub, Atlassian, npm, Stripe), Google Cloud, AWS, Azure, Okta, Fastly

### Takeaway
Five providers can share one Statuspage-v2 adapter: Cloudflare, GitHub, Atlassian (use product pages, because the umbrella page is empty), npm and Stripe (now at `www.stripestatus.com`). Their incident `status` and `impact` enums are now confirmed from Cloudflare's published OpenAPI spec. GCP has a JSON Schema but no enums. AWS, Azure, Okta and Fastly can all be polled, but each one breaks a simple rule. AWS "current" events stay listed for months, so neither presence nor absence tells you the state. Azure's feed is usually empty. Okta gives state only in free-text titles. Fastly's `pubDate` can be a future scheduled time. In every provider, "resolved" means an explicit state the provider wrote. Disappearance means nothing.

### Cited Findings

**Probe summary (2026-12-10 UTC)**

| Registry id | Endpoint probed | Result |
|---|---|---|
| cloudflare_status | `https://www.cloudflarestatus.com/api/v2/summary.json` | 200, 226,819 B, weak ETag, `server: Google Frontend` (not AtlassianEdge) — [endpoint](https://www.cloudflarestatus.com/api/v2/summary.json) |
| cloudflare_status | `/api/v2/incidents.json` | 200, 115 KB, 50 incidents, oldest created 2026-11-26 — [endpoint](https://www.cloudflarestatus.com/api/v2/incidents.json) |
| github_status | `/api/v2/summary.json`, `/api/v2/incidents.json` | 200; 12 components; incidents.json 299 KB, 50 incidents back to 2026-10-23 — [summary](https://www.githubstatus.com/api/v2/summary.json), [incidents](https://www.githubstatus.com/api/v2/incidents.json) |
| atlassian_status | `https://status.atlassian.com/api/v2/summary.json` | 200, 277 B, page id `0f54fx204jpt`, **0 components** — [endpoint](https://status.atlassian.com/api/v2/summary.json) |
| (Atlassian product) | `https://jira-software.status.atlassian.com/api/v2/summary.json` | 200, page id `7yh3h3y0c0x1`, 12 components, one open incident (`monitoring`, `minor`) — [endpoint](https://jira-software.status.atlassian.com/api/v2/summary.json) |
| npm | `https://status.npmjs.org/api/v2/summary.json` | 200, page id `wyvgptkd90hm`, 6 components — [endpoint](https://status.npmjs.org/api/v2/summary.json) |
| stripe | `https://www.stripestatus.com/api/v2/summary.json`, `/incidents.json` | 200; page id `d5zv7xbys5v3`; 6 components; 9 scheduled maintenances; incidents.json 50 incidents back to 2026-05-19 — [summary](https://www.stripestatus.com/api/v2/summary.json), [incidents](https://www.stripestatus.com/api/v2/incidents.json) |
| gcp | `https://status.cloud.google.com/incidents.json` | 200, 292 KB, 8 incidents, all ended, begin dates 2026-02-27 to 2026-10-20 — [endpoint](https://status.cloud.google.com/incidents.json) |
| aws | `https://health.aws.amazon.com/public/currentevents` | 200, `application/json;charset=utf-16`, 2 events — [endpoint](https://health.aws.amazon.com/public/currentevents) |
| aws | `https://status.aws.amazon.com/rss/all.rss` | 200, 38 items, newest pubDate 15 Sep 2026 — [endpoint](https://status.aws.amazon.com/rss/all.rss) |
| azure | `https://azure.status.microsoft/en-us/status/feed/` | 200, 577 B, channel only, 0 items, `lastBuildDate` = Thu, 10 Dec 2026 06:48:00 Z — [endpoint](https://azure.status.microsoft/en-us/status/feed/) |
| okta | `https://feeds.feedburner.com/OktaStatusRSS` | 200, Atom, 200 entries, newest `updated` 2026-12-07 — [endpoint](https://feeds.feedburner.com/OktaStatusRSS) |
| okta | `https://feeds.feedburner.com/OktaTrustRSS` | 200, Atom, newest entry 2025-04-30 (frozen) — [endpoint](https://feeds.feedburner.com/OktaTrustRSS) |
| fastly | `https://www.fastlystatus.com/rss/` | **200**, RSS, 44 items (prior note A got 403 on the site root); `/api/v2/summary.json` still 403 — [endpoint](https://www.fastlystatus.com/rss/) |

**Statuspage v2 semantics**
- Cloudflare publishes an OpenAPI 3.0.3 document titled "Cloudflare Status Page API v2" and described as "Drop-in compatible with the legacy cloudflarestatus.com/api/v2 API. No authentication required." So Cloudflare's page is a compatible reimplementation, not Atlassian-hosted. — [Cloudflare OpenAPI v2](https://www.cloudflarestatus.com/openapi/v2.yaml)
- The enums in that spec are: incident `impact` ∈ {none, minor, major, critical, maintenance}; incident and update `status` ∈ {investigating, identified, monitoring, resolved, postmortem, scheduled, in_progress, completed}; scheduled-maintenance `status` ∈ {scheduled, in_progress, completed}, with `impact` fixed to `maintenance`; component status ∈ {operational, degraded_performance, partial_outage, major_outage, under_maintenance}. This closes prior note A's gap on the incident impact enum. — [Cloudflare OpenAPI v2](https://www.cloudflarestatus.com/openapi/v2.yaml)
- `/api/v2/incidents.json` is documented as "50 most recent incidents, including resolved." — [Cloudflare OpenAPI v2](https://www.cloudflarestatus.com/openapi/v2.yaml)
- Observed history depth of the 50-incident window: Cloudflare about 14 days, GitHub about 45 days, Stripe about 7 months. — [Cloudflare incidents](https://www.cloudflarestatus.com/api/v2/incidents.json); [GitHub incidents](https://www.githubstatus.com/api/v2/incidents.json); [Stripe incidents](https://www.stripestatus.com/api/v2/incidents.json)
- Incident keys observed on all three: `id, name, status, impact, created_at, started_at, updated_at, monitoring_at, resolved_at, shortlink, page_id, components, incident_updates, reminder_intervals`. Update keys: `id, incident_id, status, body, created_at, display_at, updated_at, affected_components, deliver_notifications, custom_tweet, tweet_id`. Longest update `body` seen: 512 chars (Cloudflare), 1,732 (GitHub), 442 (Stripe). — same endpoints
- Different providers walk different state paths. GitHub's 50 incidents have update statuses investigating (220), monitoring (70) and resolved (50), and **no `identified`**. Cloudflare and Stripe use all four. Impact mix: GitHub minor 31, critical 10, major 8, none 1; Stripe none 45, minor 4, major 1; Cloudflare minor 46, major 2, critical 1, none 1. — same endpoints
- Hosted Statuspage responses (GitHub, npm, Stripe) carry `cache-control: max-age=10, public, s-maxage=10, stale-while-revalidate=20, stale-if-error=3600`, `server: AtlassianEdge`, an `x-statuspage-version` header and a weak ETag. Cloudflare sends an ETag but no cache-control. — probe headers from [GitHub](https://www.githubstatus.com/api/v2/summary.json), [npm](https://status.npmjs.org/api/v2/summary.json), [Stripe](https://www.stripestatus.com/api/v2/summary.json)
- Cloudflare's status site asks clients to send an identifiable User-Agent and to poll the API rather than scrape HTML. It states no numeric limit. — [Cloudflare Status API page](https://www.cloudflarestatus.com/api) (prior note A, not re-read)

**Google Cloud**
- The JSON Schema at `/incidents.schema.json` lists the properties `id, number, begin, created, end, modified, external_desc, updates, most_recent_update, status_impact, severity, affected_products, currently_affected_locations, previously_affected_locations, service_key, service_name, uri`. — [GCP incidents.schema.json](https://status.cloud.google.com/incidents.schema.json)
- Update objects have `affected_locations, created, modified, status, text, when`. Live values: `severity` ∈ {low, medium, high}; `status_impact` ∈ {SERVICE_INFORMATION, SERVICE_DISRUPTION, SERVICE_OUTAGE}; update `status` ∈ {SERVICE_DISRUPTION, AVAILABLE, SERVICE_OUTAGE, SERVICE_INFORMATION}. The same 8 incidents were present as in prior note A, and none was open. — [GCP incidents.json](https://status.cloud.google.com/incidents.json)

**AWS**
- `currentevents` (UTF-16 with BOM) held 2 events, both `status: "3"` and both "Multiple services / Region Availability" for the UAE and Bahrain regions. Their `date` values are 1772369485 and 1772430987, which fall on 1–2 March 2026. Nine months later they are still listed as current. — [AWS currentevents](https://health.aws.amazon.com/public/currentevents)
- Event-log status digits across those 2 events: 3 (21 entries), 1 (15), 2 (2), the same as prior note A. RSS titles are prefixed "Service disruption:". GUIDs look like `https://status.aws.amazon.com/#multipleservices-me-central-1_1789468030`. — [AWS all.rss](https://status.aws.amazon.com/rss/all.rss)
- AWS says the RSS format "is subject to changes" and recommends EventBridge, which needs an account. — [AWS Health Dashboard docs](https://docs.aws.amazon.com/health/latest/ug/aws-health-dashboard-status.html) (prior note A)

**Azure**
- The feed again had zero items, but `lastBuildDate` was within minutes of the probe. So `lastBuildDate` can serve as a liveness heartbeat. — [Azure feed](https://azure.status.microsoft/en-us/status/feed/)
- Azure's public page covers only broad multi-service or region impact, portal outages, and cases where affected customers cannot yet be identified. — [Azure status overview](https://learn.microsoft.com/en-us/azure/service-health/azure-status-overview) (prior note A)

**Okta**
- `OktaStatusRSS`, the feed Okta's support article names, is the current one: 200 Atom entries; newest `Resolved Service Disruption` dated 2026-12-07T16:31:46Z; `id` = `link` = `https://status.okta.com/#incident/<salesforce id>`; `content` holds the free-text body. `OktaTrustRSS` stopped in April 2025. This resolves prior note A's gap. — [OktaStatusRSS](https://feeds.feedburner.com/OktaStatusRSS); [OktaTrustRSS](https://feeds.feedburner.com/OktaTrustRSS); [Okta support article](https://support.okta.com/help/s/article/monitor-okta-health-status-using-the-rss-feed)
- State appears only as a title prefix ("Resolved Service Disruption", "Resolved Feature Disruption", "Resolved Service Degradation"). — same feeds

**Fastly**
- `/rss/` answered a generic client with RSS 2.0. Items have `title, description` (HTML with inline styles), `link` (`https://www.fastlystatus.com/incident/<n>`), `guid` (`/<incident>/<update>`), `pubDate`, `customfields`. The first item, "Rescheduled: Upcoming change to geolocation metro code values", has pubDate **Tue, 15 Dec 2026**, which is in the future. Maintenance items such as "Rome (FCO) Maintenance" also appear. — [Fastly RSS](https://www.fastlystatus.com/rss/)
- Fastly documents indicator states Normal, Informational, Maintenance, Degraded, Unavailable, and incident states Investigating, Identified, Monitoring. — [Fastly service status docs](https://www.fastly.com/documentation/guides/full-site-delivery/performance/fastlys-service-status/) (prior note A)

### Inferences
- **Resolution semantics, by provider:**
  - Statuspage: resolved only when `status` ∈ {resolved, postmortem} or `resolved_at` is non-null. `completed` closes a maintenance and is never an incident resolution.
  - GCP: resolved when `end` is present and `most_recent_update.status = AVAILABLE`.
  - Radar: resolved when `endDate` is non-null.
  - AWS: there is no trustworthy resolution signal. An event stayed in `currentevents` with status 3 for 9 months, so "present" does not mean "currently disrupted now" in any useful sense, and absence does not mean "resolved".
  - Okta: resolved only from the title prefix, which is text matching.
  - Fastly and Azure: no structured state.
- **The 50-incident window bounds the evidence.** For Cloudflare, an incident drops out of `incidents.json` within about two weeks. An adapter that misses polls for longer than the window cannot learn later how an incident ended. The incident must then stay `unknown` and must not be marked resolved. This supports the contract rule "explicitly resolved only from incident detail/history, not disappearance". The rule needs a companion: "a vanished unresolved incident becomes unknown, not resolved".
- **One adapter cannot hardcode a state path.** GitHub never uses `identified`, so any "investigating → identified → monitoring" progression is provider-specific. Stripe's `impact: none` for 90% of incidents means impact-filtered displays will hide most Stripe incidents. That is correct behaviour.
- **Atlassian:** the umbrella page carries no signal. The registry should point to product pages such as `jira-software.status.atlassian.com` (each has its own page id). Other product hosts were not probed.
- **Fastly:** `pubDate` is a scheduled start for maintenance, not a publication time. A freshness rule that rejects timestamps later than `as_of` (as `qualifies()` does) will correctly drop these items until they start. They must still never be treated as outages.

### Gaps
- Statuspage's per-incident public endpoint (for example `/api/v2/incidents/{id}.json`) was not verified on hosted pages. Atlassian's developer.statuspage.io documents the authenticated management API, not the public page API, and was not read.
- AWS numeric status codes remain undocumented (mapping 1 = impact, 2 = degradation, 3 = disruption is inferred only from matching counts).
- Azure item fields still unobserved (no items).
- No numeric rate limit found for any status feed.
- Atlassian product page hosts other than Jira Software not enumerated.

## Q2. Internet measurement: Cloudflare Radar, IODA v2, RIPEstat

### Takeaway
Radar's outage annotations, HTTP timeseries and BGP timeseries are documented in detail. They need a Bearer token. Data is CC BY-NC 4.0. A global limit of 1,200 requests per 5 minutes applies. The docs conflict on which token permission is needed. IODA's v2 OpenAPI spec turns out to be embedded in its docs page. It covers alerts, events, summaries and raw signals with explicit per-datasource units. IODA flags "critical" at very small drops (a BGP fall below 0.99 of history), so its "critical" level is not a severity word to broadcast. RIPEstat needs a `sourceapp`, allows 8 concurrent requests per IP, and asks users above 1,000 requests a day to register. Its `routing-status` call timed out twice from the probe host today.

### Cited Findings

**Cloudflare Radar**
- Outage annotations: `GET /client/v4/radar/annotations/outages`. Query parameters: `limit` (default **5**, min 0); `offset`; `dateRange` (`<n>d` up to 364d or `<n>w` up to 52w; excludes dateStart/dateEnd); `dateStart`/`dateEnd`; `dataSource` (25 values); `outageType` ∈ {NATIONWIDE, REGIONAL, NETWORK, PLATFORM}; `outageCause` (17 values: BLOCKING, CABLE_CUT, CYBERATTACK, DNS, FIRE, GOVERNMENT_DIRECTED, MAINTENANCE, MECHANICAL, MILITARY_ACTION, MISCONFIGURATION, NATURAL_DISASTER, NETWORK_PROBLEM, POWER_OUTAGE, SOFTWARE, TECHNICAL_PROBLEM, UNKNOWN, WEATHER); `location`; `asn`; `geoId`; `origin`; `tld`; `tags`; `query`; `format` (JSON/CSV). — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/)
- Annotation fields: `id`, `asns[]`, `asnsDetails[]`, `dataSource`, `description|null`, `startDate`, `endDate|null`, `entities[]`, `eventType`, `geoIds[]`, `linkedUrl|null`, `locations[]`, `locationsDetails[]`, `origins[]`, `originsDetails[]`, `outage{outageCause,outageType}|null`, `scope|null`, `tags[]`. The response schema types `outageCause` and `outageType` as plain strings. The enums come only from the query parameter definitions. — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/)
- HTTP timeseries: `aggInterval` ∈ {15m, 1h, 1d, 1w}, and overly granular requests are rejected. `normalization` request values are PERCENTAGE_CHANGE or MIN0_MAX. The `result.meta` fields are:
  - `aggInterval` (FIFTEEN_MINUTES … ONE_MONTH)
  - `confidenceInfo.level` (integer)
  - `confidenceInfo.annotations[]`, with `eventType` ∈ {GENERAL, OUTAGE, PARTIAL_PROJECTION, PIPELINE, TRAFFIC_ANOMALY} and `isInstantaneous`
  - `dateRange[]`
  - `lastUpdated`
  - `normalization` ∈ {PERCENTAGE, MIN0_MAX, MIN_MAX, RAW_VALUES, PERCENTAGE_CHANGE, ROLLING_AVERAGE, OVERLAPPED_PERCENTAGE, RATIO}
  - `units[]`

  `dateStart`/`dateEnd` are floored to 15 minutes. Series values appear as strings in the example. — [Radar HTTP timeseries reference](https://developers.cloudflare.com/api/resources/radar/subresources/http/methods/timeseries/)
- A `confidenceInfo.level` below 5 means lower confidence. — [Radar first request](https://developers.cloudflare.com/radar/get-started/first-request/)
- BGP timeseries: parameters `updateType`, `prefix`, `asn`, `aggInterval`, `dateRange`. `result.serie_0.values` are **strings** matching `^-?\d+(\.\d+)?$`. The meta object has the same `confidenceInfo` and `lastUpdated`. — [Radar BGP timeseries reference](https://developers.cloudflare.com/api/resources/radar/subresources/bgp/methods/timeseries/)
- Token permission sources conflict. The API reference pages say "User Details Read" or "User Details Write". The getting-started page says to create a Custom Token with "Account > Radar" and Read access. — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/); contradicted by [Radar first request](https://developers.cloudflare.com/radar/get-started/first-request/)
- An unauthenticated probe got HTTP 400 with an error asking for Authorization headers. — [Radar outages endpoint](https://api.cloudflare.com/client/v4/radar/annotations/outages?dateRange=7d&limit=5&format=json)
- Global Cloudflare API limit: 1,200 requests per 5 minutes per user, across dashboard, key and token. Exceeding it blocks all calls for 5 minutes with HTTP 429. `Ratelimit`, `Ratelimit-Policy` and `retry-after` headers are returned. No Radar-specific limit is listed. — [Cloudflare API rate limits](https://developers.cloudflare.com/fundamentals/api/reference/limits/)
- Licence: data from Radar API endpoints and downloads is CC BY-NC 4.0; embeddable graphs are CC BY 4.0; RouteViews-derived routing data is CC BY 4.0; questions go to radar@cloudflare.com. Per search summary only; the About page returned 403 to the fetch tool. — [Radar About](https://radar.cloudflare.com/about); [Radar developer docs](https://developers.cloudflare.com/radar/)

**IODA v2**
- The docs page at `/v2/` is a NelmioApiDoc Swagger UI with the spec embedded in the HTML (info: "IODA HTTP API", version 2.0.0). Endpoints:
  - `/v2/datasources/` and `/v2/datasources/{datasource}`
  - `/v2/entities/query` (entityType, entityCode, relatedTo, search, limit, page)
  - `/v2/outages/alerts`, `/v2/outages/events`, `/v2/outages/summary`. Common parameters: entityType, entityCode, from, until (Unix seconds), limit, page, relatedTo, ignoreMethods `<datasource>.<method>`, extendWindow (seconds). Events adds includeAlerts, format, orderBy and `overall`.
  - `/v2/signals/raw/{entityType}/{entityCode}` (from, until, datasource, sourceParams, maxPoints) and `/v2/signals/events/{entityType}/{entityCode}`
  - `/v2/topo/{entityType}`

  — [IODA API docs (embedded spec)](https://api.ioda.inetintel.cc.gatech.edu/v2/)
- Datasources and units from the API: `bgp` "Visible /24s"; `ping-slash24` "Up /24s"; `ping-slash24-loss` "Percentage of Probes Lost"; `ping-slash24-latency` "Milliseconds"; `merit-nt` "Unique Source IPs"; `gtr` and `gtr-sarima` "Traffic"; `gtr-norm` "Normalized Traffic"; `mozilla` "Percentage"; two `upstream-delay-*` series. — [IODA datasources](https://api.ioda.inetintel.cc.gatech.edu/v2/datasources/)
- Every response uses the envelope `{type, metadata{requestTime,responseTime}, requestParameters, error, perf, data, copyright}`. The copyright string is "This data is Copyright (c) 2021-2025 Georgia Tech Research Corporation. All Rights Reserved." — [IODA outages/summary](https://api.ioda.inetintel.cc.gatech.edu/v2/outages/summary?from=1796798931&until=1796885331&entityType=country&limit=3)
- Summary items: `{scores{ping-slash24.median, bgp.median, overall}, event_cnt, entity{code,name,type,attrs.fqid}}`. The default `extendWindow` echoed was 1,209,600 s (14 days). — same endpoint
- Alert items: `{datasource, entity, time, level, condition, value, historyValue, method}`. In 24 h of country alerts (95 items), the pairs were (critical, "< 0.99") 75, (normal, normal) 18 and (critical, "< 0.25") 2. One example: Ukraine `bgp` value 35,126 vs historyValue 35,492 (−1.0%) → `critical`. — [IODA outages/alerts](https://api.ioda.inetintel.cc.gatech.edu/v2/outages/alerts)
- Event items (format `codf`): `{location "asn/38176", start, duration, uncertainty, method (median|sarima), datasource, status, fraction, score, location_name, overlaps_window}`. — [IODA outages/events](https://api.ioda.inetintel.cc.gatech.edu/v2/outages/events)
- Raw signals: `{entityType, entityCode, entityName, entityFqid, datasource, subtype, from, until, step, nativeStep, values[]}`. `values` may contain `null`. Steps seen: bgp 300 s, gtr 1800 s. Without a `datasource` parameter the US query returned only `gtr`. — [IODA signals/raw](https://api.ioda.inetintel.cc.gatech.edu/v2/signals/raw/country/US)
- The IODA host resolved and answered from the probe network today. Prior note A had a DNS failure. — probes above
- No IODA data licence page was found. Contact is ioda-info@cc.gatech.edu. — [IODA brochure](https://inetintel.github.io/IODA-site-files/files/brochure2024/Download_4Pages.pdf)

**RIPEstat**
- No request limit, but users regularly over 1,000 requests a day should register. Each IP may make at most 8 concurrent requests. A `sourceapp` identifier (alphanumeric, `-`, `_`) is requested and should be registered with stat@ripe.net. The envelope has `status` (ok/error/maintenance), `status_code`, `data_call_status` (supported/deprecated/development; "PLEASE CHECK ON THIS FLAG REGULARLY"), `version`, `cached`, `process_time`, `data`. HTTP access is planned for removal. — [RIPEstat Data API docs](https://stat.ripe.net/docs/data_api)
- `bgp-update-activity?resource=AS13335` returned 200: `version` 1.5, `data_call_status: supported`, 6-hour sampling over 7 days, `announcements` counts with `withdrawals: null`. — [RIPEstat bgp-update-activity](https://stat.ripe.net/data/bgp-update-activity/data.json?resource=AS13335)
- `routing-status?resource=AS13335` timed out at 25 s and again at 30 s (with `sourceapp`) from the probe host. Prior note A had a 200 for AS3333. — [RIPEstat routing-status](https://stat.ripe.net/data/routing-status/data.json?resource=AS13335)

### Inferences
- Radar `limit` defaults to 5. The contract's explicit `limit=100` is therefore necessary, not cosmetic. Paginating a 7-day outage list every 15 minutes is far inside 1,200 requests per 5 minutes.
- Radar `confidenceInfo.annotations` inside HTTP and BGP timeseries are a second, in-band outage and pipeline signal. `PIPELINE` and `PARTIAL_PROJECTION` annotations mean the data itself is suspect. They should make the series `unknown`, not anomalous.
- The token-permission conflict should be settled at deploy time: try the least privilege that works and record which one it was in `docs/08`.
- IODA `critical` with condition `< 0.99` is a detector threshold (value below 99% of history). It is not an outage severity. The station must derive its own wording from value, historyValue and units. IODA summary `scores` are unbounded magnitudes (up to 3.9e8) and are not comparable across entities.
- Because IODA `values` can be null, null must stay "no measurement" and never become zero, matching the contract's "do not interpret missing data as stable".
- RIPEstat `routing-status` latency means a 25–30 s budget is not enough on some days. The adapter needs a longer timeout or should prefer cheaper calls.

### Gaps
- IODA's alert `level` vocabulary beyond {normal, critical} (for example "warning") was not observed. Event `status` values other than 0 and the meaning of `fraction` were not documented in the spec text extracted.
- IODA reuse terms were not found. Only the in-band "All Rights Reserved" string was.
- Radar `traffic_anomalies` was not re-read (see prior note A). Radar's About page could not be fetched directly.
- RIPEstat Service Terms and Conditions were not re-read.

## Q3. GDELT DOC 2.0 (ArtList, TimelineVolRaw)

### Takeaway
GDELT DOC 2.0 is live as of December 2026 and needs no key. Throttling remains the main operational problem. The 429 message says "one every 5 seconds", but identical 1-day TimelineVolRaw queries got 429 repeatedly over several minutes of spaced retries, while a 3-day query and an ArtList query succeeded. TimelineVolRaw returns a sparse series: intervals with no matches are left out, so a missing point is not a zero with a known denominator.

### Cited Findings
- Endpoint `https://api.gdeltproject.org/api/v2/doc/doc`. ArtList returns up to 250 records (default 75). TimelineVol gives coverage as a percentage of all monitored coverage. TimelineVolRaw gives raw counts plus `norm`, the total monitored articles per interval. `timespan` defaults to and is capped at 3 months. Resolution is 15 minutes under 72 h, hourly up to a week, daily beyond. — [GDELT blog, DOC 2.0 API debuts](https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/)
- A later GDELT post reports extending timeline search back to 1 January 2017, with non-timeline modes still limited to 3 months. Its date was not confirmed. — [GDELT blog, DOC 2.0 updates](https://blog.gdeltproject.org/doc-2-0-updates-1-5-year-searching-and-updated-mobile-interface/) (via search summary)
- Probe, `query=ransomware&mode=TimelineVolRaw&format=json&timespan=1d`: HTTP 429 three times, including with `--retry 4 --retry-delay 15`. Body: "Please limit requests to one every 5 seconds or contact [GDELT contact] for larger queries. All high-traffic users should switch to our ngrams dataset … For trend analysis, please see our daily newsletter briefings". — [GDELT DOC endpoint](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware&mode=TimelineVolRaw&format=json&timespan=1d)
- Probe, `timespan=6h`: HTTP 200 with body `{}`. — [GDELT DOC endpoint](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware&mode=TimelineVolRaw&format=json&timespan=6h)
- Probe, `timespan=3d`: HTTP 200, `{"query_details":{"title":"ransomware","date_resolution":"15m"},"timeline":[{"series":"Article Count","data":[{"date":"20261207T114500Z","value":2,"norm":2896}, … 5 points]}]}`. Only 5 of the roughly 288 fifteen-minute intervals are present. `norm` ranged from 669 to 3,965. — [GDELT DOC endpoint](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware&mode=timelinevolraw&format=json&timespan=3d)
- ArtList JSON probe (`maxrecords=5`, `sourcelang:english`): 200. Article fields are `url, url_mobile, title, seendate (YYYYMMDDTHHMMSSZ), socialimage, domain, language, sourcecountry`. There is no summary, no author, and no publisher-native ID. — [GDELT ArtList](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware%20sourcelang:english&mode=ArtList&format=json&maxrecords=5&timespan=1d)
- The GKG theme lookup lists `CYBER_ATTACK` (9,671,496 occurrences) and `WB_2457_CYBER_CRIME` (299,546). DOC queries can filter on these with `theme:`. — [GDELT GKG themes lookup](http://data.gdeltproject.org/api/v2/guides/LOOKUP-GKGTHEMES.TXT)
- GDELT terms: unlimited use including commercial, with a citation and a link to gdeltproject.org required. — [GDELT About](https://www.gdeltproject.org/about.html) (prior note B)

### Inferences
- The contract formula `ratio = 100*matched/total` with `total>0` holds only for intervals GDELT returns. For an absent interval, `matched = 0` is plausible but `norm` is unknown. Absent intervals should be recorded as "no matching coverage, denominator unknown" and left out of ratios. Filling them with zero would invent a denominator.
- The `{}` response for a 6-hour window means "empty" must be told apart from "error" by HTTP status plus envelope shape. An empty object is valid "no data", not an adapter failure.
- Throttling apparently depends on load or the query, not just spacing. A 30-minute poll needs exponential backoff and a stale state. Throttling over the 24-hour freshness window is plausible, so `media` evidence will often be `unknown`.
- `theme:CYBER_ATTACK` is a ready-made, reproducible topic filter for TimelineVolRaw that needs no hand-built keyword list. Its classifier is GDELT's own and is not under station review.
- ArtList `seendate` is GDELT's crawl time, not the publication time.

### Gaps
- No primary GDELT page states the current numeric rate limit or confirms service status in late 2026. Liveness rests on the probes.
- The reason TimelineVolRaw drops zero intervals is not documented in the pages read. It may relate to the `TIMELINESMOOTH` or zero-fill behaviour; untested.

## Q4. News feeds: current URLs, item fields, sizes, summaries

### Takeaway
All 17 trade and blog feeds in the registry answered 200 except the Guardian (403) and AP (no official feed; Flipboard only). None of the mainstream publishers has a dedicated security RSS section that was found. BBC Technology, NYT Technology and NPR Technology (1019) are the closest. Every working feed carries a `description` or `summary` of usable length, generally 90–620 characters median after HTML stripping. Several also carry full text in `content:encoded`, which the contract says must not be used.

### Cited Findings
Probe results (2026-12-10 UTC). `desc` is the median plain-text length of `description` or Atom `summary`. `content` is the median length of `content:encoded` or Atom `content`, where present. Each row cites its feed URL.

| Publisher | Feed URL | Items | desc median / max | Full content? | Notable fields |
|---|---|---|---|---|---|
| BBC News (top) | [feeds.bbci.co.uk/news/rss.xml](https://feeds.bbci.co.uk/news/rss.xml) | 34 | 125 / 192 | no | `ttl` 15; guid `…#0`, isPermaLink=false; media:thumbnail |
| BBC Technology | [feeds.bbci.co.uk/news/technology/rss.xml](https://feeds.bbci.co.uk/news/technology/rss.xml) | 21 | 95 / 145 | no | `ttl` 15; oldest item 14 Nov |
| NYT Home | [rss.nytimes.com/…/HomePage.xml](https://rss.nytimes.com/services/xml/rss/nyt/HomePage.xml) | 20 | 157 / 210 | no | dc:creator, media:credit, category; not date-ordered |
| NYT Technology | [rss.nytimes.com/…/Technology.xml](https://rss.nytimes.com/services/xml/rss/nyt/Technology.xml) | 39 | 149 / 194 | no | isPermaLink=true; rich `category` subject tags |
| NPR News | [feeds.npr.org/1001/rss.xml](https://feeds.npr.org/1001/rss.xml) | 10 | 186 / 224 | content:encoded ~700 | |
| NPR Technology | [feeds.npr.org/1019/rss.xml](https://feeds.npr.org/1019/rss.xml) | 10 | 171 / 200 | ~650 | |
| AP (Flipboard) | [flipboard.com/@associatedpress/…rss](https://flipboard.com/@associatedpress/top-stories-u7govdf1z.rss) | 29 | 300 / 302 | no | generator Flipboard; truncated to ~300 |
| AP (apnews hub) | [apnews.com/hub/technology?output=rss](https://apnews.com/hub/technology?output=rss) | — | — | — | 403 HTML |
| Guardian world / security | [theguardian.com/world/rss](https://www.theguardian.com/world/rss), [/technology/data-computer-security/rss](https://www.theguardian.com/technology/data-computer-security/rss) | — | — | — | 403 to generic client |
| Ars Technica Security | [arstechnica.com/security/feed/](https://arstechnica.com/security/feed/) | 20 | 126 / 140 | ~1,850 | spans ~1 month |
| WIRED Security | [wired.com/feed/category/security/latest/rss](https://www.wired.com/feed/category/security/latest/rss) | 20 | 191 / 202 | no | guid opaque hex, category "Security", media:keywords |
| The Register Security | [theregister.com/security/headlines.atom](https://www.theregister.com/security/headlines.atom) → `api.theregister.com/api/v1/article?…remapper=rss&query=tag:security` | 50 | 94 / 156 | ~3,450 | RSS despite `.atom`; guid `theregister.com/a/<n>`; `kicker` |
| BleepingComputer | [bleepingcomputer.com/feed/](https://www.bleepingcomputer.com/feed/) | 15 | 190 / 317 | no | category |
| KrebsOnSecurity | [krebsonsecurity.com/feed/](https://krebsonsecurity.com/feed/) | 10 | 386 / 563 | ~10,600 | spans ~7 weeks |
| The Record | [therecord.media/feed](https://therecord.media/feed) | 5 | 200 / 254 | no | only 5 items (~8.5 h) |
| CyberScoop | [cyberscoop.com/feed/](https://cyberscoop.com/feed/) | 10 | 255 / 533 | ~5,300 | wordpress post-id |
| SecurityWeek | [securityweek.com/feed/](https://www.securityweek.com/feed/) | 10 | 225 / 266 | no | |
| Dark Reading | [darkreading.com/rss.xml](https://www.darkreading.com/rss.xml) | 50 | 151 / 239 | ~20 | guid = article URL |
| The Hacker News | [feeds.feedburner.com/TheHackersNews](https://feeds.feedburner.com/TheHackersNews) | 50 | 395 / 398 | no | truncated ~400; pubDate in +0530 |
| Schneier on Security | [schneier.com/feed/atom/](https://www.schneier.com/feed/atom/) | 10 | 620 / 1,025 | ~1,650 | Atom: id, published, updated, summary, category |
| Troy Hunt | [troyhunt.com/rss/](https://www.troyhunt.com/rss/) | 15 | 252 / 300 | ~3,200 | `ttl` 60; spans ~3 months |

- Time zones vary in `pubDate`: GMT, +0000, −0500, +0100, +0530 and PDT all appear. — feeds above
- AP has had no working official RSS since 2024, per a feed-reader vendor. Reuters ended public RSS in June 2020. — [Feeder, AP](https://feeder.co/knowledge-base/rss-content/ap-news-rss-feeds/); [Feeder, Reuters](https://feeder.co/knowledge-base/rss-content/reuters-rss-feeds/) (prior note B, secondary)

### Inferences
- The registry's mainstream entries point at general top-story feeds (BBC top, NYT HomePage, NPR 1001, Guardian world). Switching to BBC Technology, NYT Technology and NPR 1019 cuts the irrelevant volume a relevance filter must reject. The Guardian has no reachable feed from a generic client, so its entry cannot activate as written.
- The Record keeps only 5 items, so a 30-minute poll is safe but a multi-hour outage of the poller loses items. The coverage-gap marker matters for this feed.
- A 240–400 character excerpt bound covers almost every `description` observed (THN ~398, AP ~302). Schneier summaries reach 1,025 characters and would be truncated.
- BBC guids carry a `#0` suffix that changes when a story is republished, per common observation; not verified here. The contract's "native ID + content hash" cursor handles this either way.

### Gaps
- No dedicated security RSS from BBC, NYT, NPR or AP was found. Whether one exists unlisted is unknown.
- Guardian feeds could not be read from this network (403). Item fields are unobserved.

## Q5. Deterministic methods: relevance filtering, clustering, entity matching, negation and uncertainty, syndication

### Takeaway
Best current practice without a model fits in five rules. (1) Relevance comes from a reviewed term list with exclusions, anchored to a controlled vocabulary: IPTC Media Topics `cyber crime` (medtop:20000086) and `cyber warfare` (medtop:20001361), or GDELT's `CYBER_ATTACK` theme. (2) Exact identifiers (CVE, KEV vendor and product) count as stronger evidence than words. (3) Near-duplicates are found with set similarity, Jaccard or MinHash-LSH. Similarity is not transitive, so links stay pairwise. (4) Negation and hedge cues are detected with scoped trigger lists in the NegEx style, not bag-of-words flags. (5) Syndicated copies are collapsed before counting "independent" reports. The design's `newsroom_reference.py` already does 2 and 3 conservatively. Its negation flag is unscoped and its cue list misses common news hedges.

### Cited Findings
- IPTC Media Topics: "a constantly updated taxonomy of over 1,200 terms with a focus on categorising text", updated at least once a year, in 13 languages. It maps to Subject Codes and to Wikidata. — [IPTC Media Topics](https://iptc.org/standards/media-topics/)
- `medtop:20000086` "cyber crime": "Criminal activities carried out by means of computers or the internet, such as hacking, phishing scams and identity theft" (modified 2023-03-31; exactMatch Wikidata Q29137). — [IPTC cyber crime](https://cv.iptc.org/newscodes/mediatopic/20000086)
- `medtop:20001361` "cyber warfare": "Cyber attacks, or suspected attacks, involving a government entity as either the sponsor or the target, or preventive measures against these types of actions". — [IPTC cyber warfare](https://cv.iptc.org/newscodes/mediatopic/20001361)
- `medtop:20000229` "computer security" was **retired** on 2023-03-31. — [IPTC computer security](https://cv.iptc.org/newscodes/mediatopic/20000229)
- GDELT GKG themes include `CYBER_ATTACK` and `WB_2457_CYBER_CRIME`. — [GDELT GKG themes lookup](http://data.gdeltproject.org/api/v2/guides/LOOKUP-GKGTHEMES.TXT)
- Event Registry (Leban, Fortuna, Brank, Grobelnik, WWW 2014) defines an event as a happening "reported in at least a few articles". It clusters articles online on TF-IDF vectors, promotes a cluster to an event once it reaches a minimum size, and merges cross-lingual clusters. — [Event Registry paper, WWW'14 companion](https://archives.iw3c2.org/www2014/proceedings/companion/p107.pdf) (via search summary)
- Broder's shingling and MinHash tie hash collisions to Jaccard similarity. Rodier and Carter (LREC 2020) adapt Broder shingling to online near-duplicate news detection with a tunable precision/recall trade-off and claim state-of-the-art F1. The abstract page gives no shingle size or threshold. — [Rodier & Carter, LREC 2020](https://aclanthology.org/2020.lrec-1.156)
- Microsoft Research's work on evolving news found near-duplication is **not transitive**, and that unweighted shingling is often inferior to weighted term selection (SimHash). — [Microsoft Research, News duplicate detection revisited](https://www.microsoft.com/en-us/research/wp-content/uploads/2013/12/NewsDuplicateDetectionRevisted.pdf) (via search summary)
- The common 0.8 Jaccard threshold is a convention. Lee et al. picked LSH parameters to hit 0.8 and checked how many pairs fall near the cutoff, as a validation step. — [Lee et al., Deduplicating training data](https://arxiv.org/pdf/2107.06499) (via search summary)
- NegEx (Chapman et al. 2001, J Biomed Inform 34:301–310) is a regex algorithm. It uses negation trigger phrases, a "pseudo-negation" list to filter false triggers, and a limited scope window. ConText extends the scope to the sentence end or a termination term. — [NegEx paper](https://www.dbmi.pitt.edu/wp-content/uploads/2022/10/A-simple-algorithm-for-identifying-negated-findings-and-diseases-in-discharge-summaries.pdf)
- The CoNLL-2010 shared task defined hedge (uncertainty) detection at sentence level (Task 1) and cue-scope resolution (Task 2), on the BioScope corpus, with 23 teams. — [Farkas et al., CoNLL-2010 overview](https://aclanthology.org/W10-3001/)
- The design's mapping keeps KEV `vendorProject` and `product` as structured fields. — `design/PacketWeather-v0.21/intelligence/adapter-contracts.json` (`kev_json.mapping`)
- The design's `discover()` does four things:
  - tokenises to `[a-z0-9]{2,}` minus 12 stop-words
  - links two items if they are within 48 h and share a CVE token or have title Jaccard ≥ 0.65
  - says "no transitive merge or independent corroboration"
  - sets `negation_or_uncertainty` from an unscoped regex over title and excerpt: `no|not|never|may|might|could|alleged|unconfirmed|suspected|potential|unknown`

  — `design/PacketWeather-v0.21/tools/newsroom_reference.py`
- Live example of a hedge outside that list: the GDELT ArtList title "UK says Iranian state actors **likely** carried out July cyberattack that disrupted a British company" (news4jax.com). — [GDELT ArtList probe](https://api.gdeltproject.org/api/v2/doc/doc?query=ransomware%20sourcelang:english&mode=ArtList&format=json&maxrecords=5&timespan=1d)

### Inferences
- **Relevance.** A deterministic filter should be a reviewed, versioned term table with these parts:
  - include terms, each tied to an IPTC Media Topic (20000086 or 20001361; do not use the retired 20000229)
  - exclusion terms for common false positives (sports "attack", "virus" in health stories, "breach of contract", "hack" as in life-hack). These are standard keyword-filter pitfalls; no source enumerated them here.
  - an identifier override: a CVE or exact KEV vendor and product match counts as relevant regardless of the words around it

  Trade feeds (BleepingComputer, Record, THN …) can be treated as relevant by source. Term filtering is needed only for general feeds.
- **Entity matching.** Match exact, case-folded, word-boundaried strings from a build-time alias table taken from KEV `vendorProject`/`product` (and CVE `affected[].vendor/product`), using Aho–Corasick or an equivalent multi-pattern matcher. Short or common product names ("Edge", "Office", "Go") need a vendor co-occurrence requirement to avoid false matches.
- **Clustering.** Token-set Jaccard on titles at 0.65 is stricter than the 0.8-on-shingles convention, but titles are short. Titles that differ by one word in an eight-word headline score about 0.78. Two outlets' independent headlines about the same event often score below 0.3. So title Jaccard detects syndication and rewrites, not "same event". Event-level grouping needs shared identifiers (CVE, KEV entity, victim organisation alias) within a time window. That is what the design already does with the CVE overlap clause. MinHash-LSH only matters at volumes far above PacketWeather's (about 300 items a day), where exact pairwise Jaccard is cheap.
- Non-transitivity justifies the design's "candidate links only; no transitive merge". Any on-air "N outlets report" count must count connected components of identifier links, not union-find over title similarity.
- **Negation and uncertainty.** The unscoped regex in `discover()` will fire on most headlines, because "not", "no" and "could" are very common. The flag then stops discriminating. A NegEx-style approach would: (a) separate negation cues (no, not, never, denies, false, debunked) from hedge cues (may, might, could, likely, reportedly, allegedly, claims, suspected, believed, apparent, unconfirmed, potential); (b) apply a pseudo-trigger list ("not only", "no longer", "could not be reached"); (c) scope each cue to the clause around the matched entity. The flag is used only to block, never to promote, so false positives are safe. They just make the flag uninformative.
- **Syndication.** Mark an item as a syndicated copy when any of these holds: the same normalised title appears across domains; a known wire host or generator is present (Flipboard for AP; GDELT `domain` with AP-format titles, such as the news4jax.com copy of an AP story); or a `source` or `author` element names a wire. Collapse copies to one origin before counting. The registry's `independence: unknown` default is right, because feed metadata rarely states origin.

### Gaps
- No public benchmark was found giving precision and recall for title-only Jaccard on security news.
- Event Registry's current production clustering (2026) is not documented publicly beyond the 2014 paper.
- No security-domain negation or hedge cue list with published accuracy was found. Cue lists above are synthesis.
- The SimHash parameters from Manku et al. (WWW 2007: 64-bit fingerprints, Hamming distance ≤ 3) are from memory and were not re-fetched.

## Q6. Editorial guidance on attribution ("X reports")

### Takeaway
Reuters and the BBC both require attributing material the outlet did not gather, by name, including rival outlets. The BBC adds that unverified material should be labelled as such and attributed, and that accuracy outranks speed. Ethics guides treat "reportedly" and "media reports" as inadequate vague attribution. An attribution template like "BleepingComputer reports …" is the consistent pattern, plus an explicit "not independently verified" where the station has no structured evidence.

### Cited Findings
- Reuters: "Accuracy means proper attribution to the source of material that is not ours … it is essential for transparency that material we did not gather ourselves is clearly attributed in stories to the source, including when that source is a rival organisation. Failure to do so may open us to charges of plagiarism." And: "Reuters aims to report the facts, not rumours. Clients rely on us to differentiate between fact and rumour." — [Reuters Handbook of Journalism (PDF), Standards and Values: Accuracy](https://www.mediareform.org.uk/wp-content/uploads/2015/12/Reuters_Handbook_of_Journalism.pdf)
- BBC Editorial Guidelines, Section 3.4. 3.4.2: "In news and current affairs content, achieving due accuracy is more important than speed." 3.4.6: "If content producers have been unable to verify material, they should usually say so and attribute the information." Also: "Material that content producers did not gather themselves should be attributed." 3.4.13: third-party material "including news providers, needs to be treated with appropriate caution, taking account of the reputation of the source. The BBC should normally only rely on an agency report if it can be substantiated by one of its journalists or if it is sourced from a reputable news agency." — [BBC Editorial Guidelines, Accuracy](https://www.bbc.co.uk/editorialguidelines/guidelines/accuracy/guidelines)
- BBC mandatory referral: "Any proposal to rely on a single unnamed source making a serious allegation" must go to Director Editorial Policy and Standards. — [BBC Editorial Guidelines, Accuracy](https://www.bbc.co.uk/editorialguidelines/guidelines/accuracy/guidelines)
- SPJ's ethics guidance lists "media reports" and "reportedly" as vague attribution and advises crediting the source directly. — [SPJ Journalist's Toolbox, Plagiarism and attribution](https://ethics.journalists.org/topics/plagiarism-and-attribution/) (via search summary)
- Suggested forms when following another outlet's story: "as reported by …" or "according to a report in …". — [Media Helping Media, attribution](https://mediahelpingmedia.org/quick-guides/attribution-in-journalism/) (via search summary)
- NPR training also argues for explicit source attribution to build trust. — [NPR Training, attribute your sources](https://www.npr.org/sections/npr-training/2025/05/28/g-s1-64301/if-you-want-people-to-trust-your-reporting-attribute-your-sources) (title via search; body not read)

### Inferences
- The two guides together give a deterministic template rule for discovery-only items: always name the publisher (registry `display_name`), use a reporting verb ("reports", "says") and never "reportedly". When no structured evidence backs the claim, add a fixed "not independently confirmed" clause. This applies BBC 3.4.6 without any human judgement at run time.
- BBC 3.4.13's agency-substantiation rule maps onto the design's split between structured evidence (KEV, vendor advisory, status page) and news. A news claim is "substantiated" only when a structured record with the same identifier exists, and then the station speaks from the structured record.
- Provider status pages are first-party sources about their own services. "GitHub reports degraded performance" is first-party attribution, but it is still not evidence of downstream impact (evidence-rules `outage.note`).

### Gaps
- The AP Stylebook's attribution entries are paywalled and were not read.
- The Reuters Handbook copy read is a 2015-era PDF mirror. The current online edition was not compared.

## Implications for PacketWeather

1. **Statuspage adapter (contract `statuspage`).**
   - Confirm the enums from Cloudflare's OpenAPI. Treat `completed` and `impact: maintenance` as maintenance, never as outage or resolution.
   - Add the rule "an unresolved incident that vanishes from the 50-item window becomes unknown". Cloudflare's window is about 14 days.
   - Do not assume the `identified` state exists (GitHub never uses it).
   - Use ETag conditional GETs. Cloudflare's 227 KB summary can be replaced by `status.json` plus `incidents/unresolved.json`.
2. **Registry fixes.**
   - stripe: adapter `statuspage`, URL and origin `https://www.stripestatus.com`.
   - npm: change activation from "endpoint discovery required"; the endpoint works.
   - atlassian_status: point at product pages such as `jira-software.status.atlassian.com`; the umbrella page has 0 components.
   - okta: `https://feeds.feedburner.com/OktaStatusRSS` (origin feeds.feedburner.com); state comes only from the title prefix.
   - fastly: `https://www.fastlystatus.com/rss/` is now reachable. Items carry future `pubDate`s for maintenance and HTML descriptions.
   - aws: `currentevents` (UTF-16) and `all.rss`. Neither presence nor absence is trustworthy; an event from March 2026 is still "current" with status 3. Treat it as discovery-only, or use it only with an explicit `event_log` timestamp inside the freshness window.
   - azure: RSS; use `lastBuildDate` as the liveness heartbeat.
3. **Radar.**
   - Keep `limit=100` (the default is 5).
   - Treat `confidenceInfo.annotations` of type PIPELINE or PARTIAL_PROJECTION as making the series unknown.
   - Parse BGP values from strings.
   - Budget against the 1,200 requests per 5 minutes global limit.
   - Settle and record in `docs/08` which token permission works: "User Details Read" per the API reference, or "Account > Radar Read" per the getting-started page.
   - On-air credit: "Cloudflare Radar, CC BY-NC 4.0", with window and transformation.
4. **IODA can leave "hold" on technical grounds.**
   - The v2 spec is embedded in `/v2/` and gives exact paths, parameters and per-datasource units.
   - Freeze `outages/alerts`, `outages/events` and `signals/raw?datasource=bgp|ping-slash24` fixtures.
   - Never voice IODA's `critical` level: it fires at a drop below 99% of history.
   - Keep `null` values as no measurement.
   - Carry the in-band copyright string as the attribution text.
5. **RIPEstat.** Send a registered `sourceapp`. Keep at most 8 concurrent requests. Allow 30 s or more for `routing-status`, or prefer lighter calls. Watch `data_call_status` for deprecation.
6. **GDELT.**
   - Keep `TimelineVolRaw`. Store only the returned intervals, with their `norm`. Treat absent intervals as "zero matches, unknown denominator" and leave them out of ratios.
   - Treat `{}` as valid empty data.
   - Expect 429s even at 30-minute spacing; use exponential backoff and a stale state.
   - Consider `theme:CYBER_ATTACK` as the reproducible topic query instead of a free keyword.
   - ArtList `seendate` is crawl time and carries no summary.
7. **Syndication feeds.**
   - Swap general feeds for section feeds: BBC `news/technology/rss.xml`, NYT `Technology.xml`, NPR `1019`.
   - Mark the Guardian (403) and AP (no official feed) as unavailable instead of activating them.
   - Allow the `api.theregister.com` redirect origin.
   - Bound the excerpt to about 400 characters. Ignore `content:encoded`, which is present on Ars, Krebs, CyberScoop, Register, NPR, Troy Hunt and Schneier.
   - Normalise the many `pubDate` time zones to UTC.
8. **`newsroom_reference.py`.**
   - Keep identifier-first linking and no transitive merge; non-transitivity is documented in the literature.
   - Treat title-Jaccard 0.65 as syndication or rewrite detection, not event identity.
   - Replace the unscoped negation regex with separate negation and hedge cue lists plus pseudo-triggers, scoped to the clause holding the entity. At minimum add `likely`, `reportedly`, `allegedly`, `claims`, `believed`, `apparent`, `denies`.
   - Add a syndication collapse step (same normalised title across domains, Flipboard/AP and wire markers) before any independence count.
   - Anchor the relevance term table to IPTC medtop:20000086 and 20001361, not the retired 20000229.
9. **Attribution template.** Every discovery-only item spoken or shown as "<Publisher> reports …", never "reportedly" or "media reports". Add a fixed "not independently confirmed" clause unless a structured record with the same identifier exists, and in that case speak from the structured record. This follows Reuters (attribute rival material by name) and BBC 3.4.6 (say when material is unverified, and attribute it) without a runtime human.
