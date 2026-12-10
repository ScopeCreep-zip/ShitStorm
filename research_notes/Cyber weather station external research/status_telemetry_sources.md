# Public service-status and internet-measurement data sources (state as of 2026-12-09)

Method note: "probe" below means a single unauthenticated HTTP GET issued on 2026-12-09 with a generic client; the cited URL is the endpoint itself. "Docs" means a primary documentation or terms page was read. Anything not confirmed either way is listed under Gaps. Site-wide legal terms for the status pages themselves (Cloudflare, GitHub, Atlassian, Google, AWS, Microsoft, Okta, Stripe, Fastly, npm) were NOT read in this pass; see Gaps in the commercial-use section.

## Is each registry URL correct and live? What is the right endpoint if not?

### Takeaway
The four "onboarding" status URLs (Cloudflare, GitHub, Atlassian, GCP) and the RIPEstat URL are live and correct. Of the six "endpoint discovery required" sources, five have a usable public machine-readable feed (AWS JSON+RSS, Azure RSS, Okta Atom via FeedBurner, Stripe Statuspage v2 on a new host, npm Statuspage v2); Fastly documents only an RSS feed and its host returned 403 to a generic client. The registry is wrong or incomplete for Stripe (host moved), Radar (base path only; needs a concrete path and token), and IODA (bare URL needs time parameters; host failed DNS from one network).

### Cited Findings

Summary table (probe results, 2026-12-09):

| Registry id | Registry URL | Result | Correct machine-readable endpoint |
|---|---|---|---|
| cloudflare_status | https://www.cloudflarestatus.com/api/v2/summary.json | 200 JSON, 227 KB, ETag present | Correct. Lighter alternatives: `/api/v2/status.json`, `/api/v2/incidents/unresolved.json` |
| github_status | https://www.githubstatus.com/api/v2/summary.json | 200 JSON, 4.3 KB, `cache-control: max-age=10`, CORS `*` | Correct |
| atlassian_status | https://status.atlassian.com/api/v2/summary.json | 200 JSON, 277 bytes, zero components | Live but nearly empty (umbrella page) |
| gcp | https://status.cloud.google.com/incidents.json | 200 JSON, 292 KB, `Last-Modified` present, CORS `*` | Correct; schema at `/incidents.schema.json`, product list at `/products.json` |
| aws | https://health.aws.amazon.com/health/status | 200 HTML shell (JS app) | `https://health.aws.amazon.com/public/currentevents` (JSON, UTF-16) and `https://status.aws.amazon.com/rss/all.rss` (RSS 2.0) |
| azure | https://azure.status.microsoft/ | 200 HTML, 7.3 MB | `https://azure.status.microsoft/en-us/status/feed/` (RSS 2.0) |
| okta | https://status.okta.com/ | 200 HTML (Salesforce-hosted); `/api/v2/summary.json` returns 401 | FeedBurner Atom feed (two candidate URLs, see below) |
| stripe | https://status.stripe.com/ | 200 HTML shell; `/api/v2/summary.json` 404 | `https://www.stripestatus.com/api/v2/summary.json` (Statuspage v2) |
| fastly | https://www.fastlystatus.com/ | 403 "Invalid request blocked" to a generic client | Documented: `https://www.fastlystatus.com/rss/` (not confirmed by probe) |
| npm | https://status.npmjs.org/ | `/api/v2/summary.json` 200 JSON | `https://status.npmjs.org/api/v2/summary.json` (Statuspage v2) |
| ioda | https://api.ioda.inetintel.cc.gatech.edu/v2/outages/summary | DNS failure from local probe; 200 JSON via a second fetch path with `from`/`until` params | Same path with `from`, `until` (epoch seconds), optional `entityType`, `limit` |
| ripe | https://stat.ripe.net/data/routing-status/data.json | 200 JSON with `?resource=AS3333` | Correct but requires a `resource` parameter |
| radar | https://api.cloudflare.com/client/v4/radar/ | Base path only; `/radar/annotations/outages` returned 400 "Missing ... Authorization headers" | `/radar/annotations/outages` and `/radar/traffic_anomalies` with Bearer token |

Per-source detail:

- Cloudflare's status site documents these unauthenticated endpoints: `/api/v2/summary.json`, `/api/v2/status.json`, `/api/v2/components.json`, `/api/v2/incidents/unresolved.json`, `/api/v2/incidents.json`, `/api/v2/scheduled-maintenances/{upcoming,active}.json`, `/api/v2/scheduled-maintenances.json`, plus `/api/v3/incidents.{rss,atom}` and `/api/v3/maintenance.{rss,atom}`, and an OpenAPI spec at `/openapi/v2.yaml`. — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)
- The same page says no authentication is needed, that automated HTML requests may be rate limited or blocked, that requests without an identifiable User-Agent face "more aggressive rate limiting", and recommends polling the API rather than scraping HTML. No numeric limit is given. — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)
- Cloudflare's summary.json is large (227 KB; 487 components, 2 open incidents, 25 scheduled maintenances at probe time) and returned an ETag, so conditional GETs are possible. — [Cloudflare summary.json](https://www.cloudflarestatus.com/api/v2/summary.json)
- GitHub's summary.json returned page id `kctbh9vrtdwd`, 12 components, and `cache-control: max-age=10, public, s-maxage=10, stale-while-revalidate=20, stale-if-error=3600`. — [GitHub summary.json](https://www.githubstatus.com/api/v2/summary.json)
- Atlassian's summary.json returned page id `0f54fx204jpt`, name "Atlassian", status indicator `none`, and an empty `components` array (response was only 277 bytes). — [Atlassian summary.json](https://status.atlassian.com/api/v2/summary.json)
- npm's status site is Statuspage-hosted: page id `wyvgptkd90hm`, 6 components, same 10-second cache header as GitHub. — [npm summary.json](https://status.npmjs.org/api/v2/summary.json)
- Stripe: `https://status.stripe.com/current/atom.xml` now 301-redirects to `https://www.stripestatus.com/history.atom`, and `https://www.stripestatus.com/api/v2/summary.json` returns Statuspage-shaped JSON (page id `d5zv7xbys5v3`, page.url `https://www.stripestatus.com`, 6 components, 16 scheduled maintenances). — [Stripe summary.json](https://www.stripestatus.com/api/v2/summary.json)
- Stripe's legacy `https://status.stripe.com/current` still answers 200 JSON but is frozen: body `time` is "February 09, 2024" and `Last-Modified` is 9 Feb 2024. It must not be used. — [status.stripe.com/current](https://status.stripe.com/current)
- GCP publishes a JSON Schema for the incident feed (draft-07, title "Incidents") beside the feed. — [incidents.schema.json](https://status.cloud.google.com/incidents.schema.json)
- GCP's incidents.json held only 8 incidents at probe time (begin dates 2026-02-27 to 2026-10-20), all with an `end` value and `most_recent_update.status = AVAILABLE`; it is a rolling history, not an "open incidents" list. — [GCP incidents.json](https://status.cloud.google.com/incidents.json)
- AWS: the registry page is an HTML shell whose meta tags name `https://status.aws.amazon.com` as the status endpoint. `https://status.aws.amazon.com/data.json` redirects to `https://health.aws.amazon.com/public/currentevents`, which returns a JSON array encoded UTF-16 big-endian with BOM (content-type `application/json;charset=utf-16`). — [AWS currentevents](https://health.aws.amazon.com/public/currentevents)
- AWS: `https://status.aws.amazon.com/rss/all.rss` is live RSS 2.0 with `<ttl>5</ttl>`, ETag and Last-Modified; 38 items at probe time. — [AWS all.rss](https://status.aws.amazon.com/rss/all.rss)
- AWS docs: the public Service health page needs no sign-in and shows only public events; "Although an RSS feed is available for health events, the format is subject to changes. So, scraping the RSS feed might not provide all the relevant data"; AWS recommends EventBridge for programmatic ingestion (which requires an AWS account). — [AWS Health Dashboard docs](https://docs.aws.amazon.com/health/latest/ug/aws-health-dashboard-status.html)
- Azure: Microsoft Learn links the RSS feed as `https://azure.status.microsoft/status/feed/`. The `/en-us/status/feed/` form returned 200 `text/xml` RSS 2.0 with `Cache-Control: public, max-age=60`; it contained a channel and zero items at probe time. `https://rssfeed.azure.status.microsoft/en-us/status/feed/` returned the identical 577-byte body. — [Azure status overview](https://learn.microsoft.com/en-us/azure/service-health/azure-status-overview); [Azure feed](https://azure.status.microsoft/en-us/status/feed/)
- Azure's public status page only carries three scenarios: broad multi-service/region impact, issues blocking access to the portal or Service Health, and broad impact where affected customers cannot yet be identified. Most communications go only to affected customers via Service Health. — [Azure status overview](https://learn.microsoft.com/en-us/azure/service-health/azure-status-overview)
- Okta: an Okta support article gives the direct feed as `https://feeds.feedburner.com/OktaStatusRSS` and says it is XML that an external tool must poll, with no credentials. — [Okta support article](https://support.okta.com/help/s/article/monitor-okta-health-status-using-the-rss-feed)
- Okta: a second FeedBurner feed, `https://feeds.feedburner.com/OktaTrustRSS`, is Atom 1.0 titled "Okta Status" with feed id `http://status.okta.com/services/xml/OktaTrustRSS`; its feed-level `updated` was 2025-05-09 and newest entry 2025-04-30 when read. Entries have `title`, `updated`, `link`, `id`, `content`; no category element. — [OktaTrustRSS](https://feeds.feedburner.com/OktaTrustRSS)
- Okta: status.okta.com is not Statuspage-compatible; `/api/v2/summary.json` returned 401 with a Salesforce-style login redirect. — [status.okta.com](https://status.okta.com/api/v2/summary.json)
- Fastly: official docs list the status page `https://www.fastlystatus.com/`, the RSS feed `https://www.fastlystatus.com/rss/`, and incident history at `/incidents/`. No JSON API is documented. — [Fastly service status docs](https://www.fastly.com/documentation/guides/full-site-delivery/performance/fastlys-service-status/)
- Fastly: the root and `/api/v2/summary.json` both returned 403 with body "Invalid request blocked (v1)" to a generic non-browser client; `status.fastly.com` redirects to `www.fastlystatus.com`. — [fastlystatus.com](https://www.fastlystatus.com/)
- IODA: `GET /v2/outages/summary?from=<epoch>&until=<epoch>&entityType=country&limit=3` returned JSON with top-level keys `type`, `metadata`, `requestParameters`, `error`, `perf`, `data`, `copyright`. — [IODA API](https://api.ioda.inetintel.cc.gatech.edu/v2/)
- RIPEstat: `routing-status` returned 200 with `cache-control: max-age=299`, `data_call_status: supported`, version 3.4. — [RIPEstat routing-status](https://stat.ripe.net/data/routing-status/data.json?resource=AS3333)
- Radar: the outages endpoint is `GET https://api.cloudflare.com/client/v4/radar/annotations/outages`; traffic anomalies is `GET https://api.cloudflare.com/client/v4/radar/traffic_anomalies`. Both need `Authorization: Bearer <token>` with "User Details Read" or "User Details Write" permission. — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/); [Radar traffic anomalies API reference](https://developers.cloudflare.com/api/resources/radar/subresources/traffic_anomalies/methods/get/)

### Inferences
- The registry's `allowed_origin` for Stripe (`https://status.stripe.com`) would block the working feed; it needs to be `https://www.stripestatus.com`. Similarly AWS needs both `health.aws.amazon.com` and `status.aws.amazon.com`, and Okta's only documented feed lives on `feeds.feedburner.com`, a third-party host.
- Stripe, npm, GitHub, Atlassian and Cloudflare can share one Statuspage-v2 adapter. Cloudflare's page may be a compatible reimplementation rather than Atlassian-hosted (it serves `/api/v3/*` feeds and its own OpenAPI spec, and lacks the 10-second cache header the others send), so the adapter should not assume identical headers.
- The Atlassian umbrella page exposes no components, so a top-level indicator of `none` there says little about individual Atlassian products; product-level pages would be needed for anything specific.
- Polling Cloudflare's 227 KB summary every 5 minutes is wasteful; `status.json` plus `incidents/unresolved.json` with ETag revalidation carries the same disruption signal.
- A 5-minute poll interval is comfortably inside every observed cache hint (10 s Statuspage, 60 s Azure, 5 min AWS RSS ttl, 299 s RIPEstat).
- AWS `currentevents` must be decoded as UTF-16; a UTF-8 JSON parser will fail on it.
- The Azure feed being empty at probe time is consistent with "no qualifying public incident", but it means an empty feed cannot be distinguished from a broken one without a liveness check on `lastBuildDate`.

### Gaps
- Fastly: could not confirm that `https://www.fastlystatus.com/rss/` responds to an automated client, nor inspect its format. The site blocked a generic client; no attempt was made to disguise the client. Whether Fastly permits automated polling of the feed is unknown.
- Okta: could not determine which FeedBurner feed (`OktaStatusRSS` per the support article, or `OktaTrustRSS`) is current. `OktaTrustRSS` looked stale (last entry April 2025) but Okta may simply have had no later public incidents on it; `OktaStatusRSS` was not fetched.
- IODA: the API host failed DNS resolution from the local machine while resolving through a second fetch path. Cause not established (local resolver vs. intermittent). Needs a re-test from the production network.
- IODA: the human-readable API documentation page renders client-side and could not be read, so the full endpoint list (`/v2/outages/alerts`, `/v2/outages/events`, `/v2/signals/raw/...`, `/v2/entities/query`) is NOT verified here beyond `/v2/outages/summary`.
- AWS: `currentevents` is not documented by AWS; it is the data source the dashboard itself loads. Stability is unknown. A history endpoint and a services list are referenced in the page's meta tags (S3 buckets) but were not fetched.
- No numeric rate limits were found for any status feed (Statuspage-hosted pages, GCP, AWS, Azure, Okta, Stripe).
- RIPE Atlas API endpoints were not examined.

## What status/impact/severity enumerations does each feed expose that could deterministically map to "provider-reported disruption", "recovering/monitoring", "resolved"?

### Takeaway
Statuspage-v2 feeds (Cloudflare, GitHub, Atlassian, npm, Stripe) give the cleanest deterministic mapping via incident `status` (investigating/identified → disruption, monitoring → recovering, resolved/postmortem → resolved) plus `impact`. GCP and AWS expose usable but less documented enumerations; Azure, Okta and Fastly feeds are free-text RSS/Atom with no structured status field confirmed.

### Cited Findings

Statuspage v2 (Cloudflare, GitHub, Atlassian, npm, Stripe):
- Top-level `status.indicator` is documented as "none, minor, major, or critical". — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)
- Component `status` is documented as "operational, degraded_performance, partial_outage, major_outage, or under_maintenance". — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)
- Unresolved incidents are those in "investigating, identified, or monitoring"; closed incidents are in a "resolved or postmortem state". Active maintenance is "in_progress or verifying"; upcoming maintenance is "scheduled". — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)
- Observed live values: indicator `minor` with description "Partially Degraded Service"; incident `(status, impact)` pairs `(identified, minor)`; scheduled maintenances carry `impact: "maintenance"` and `status: "scheduled"`; component statuses seen were `operational`, `under_maintenance`, `partial_outage`, `degraded_performance`. — [Cloudflare summary.json](https://www.cloudflarestatus.com/api/v2/summary.json)
- Incident object keys observed: `id`, `name`, `status`, `impact`, `created_at`, `started_at`, `updated_at`, `monitoring_at`, `resolved_at`, `shortlink`, `page_id`, `components`, `incident_updates`; scheduled maintenances add `scheduled_for`, `scheduled_until`. Each `incident_updates` entry has `status`, `body`, `created_at`, `display_at`, `updated_at`, `affected_components`. — [Cloudflare summary.json](https://www.cloudflarestatus.com/api/v2/summary.json)
- Stripe's feed showed a scheduled maintenance with status `in_progress` and impact `maintenance`. — [Stripe summary.json](https://www.stripestatus.com/api/v2/summary.json)

Google Cloud:
- Incident keys: `id` (stable), `number` (deprecated), `begin`, `end`, `created`, `modified`, `external_desc`, `updates[]`, `most_recent_update`, `status_impact`, `severity`, `affected_products[]` (`id` stable, `title` unstable, `current_title`), `currently_affected_locations[]`, `previously_affected_locations[]`, `service_key`/`service_name` (deprecated), `uri`. — [incidents.schema.json](https://status.cloud.google.com/incidents.schema.json)
- The schema types `severity`, `status_impact` and update `status` as plain strings with no JSON `enum`; the only hint is the description "The severity of this incident (high, medium)". — [incidents.schema.json](https://status.cloud.google.com/incidents.schema.json)
- Values observed in the live feed: `severity` ∈ {`low`, `medium`, `high`}; `status_impact` ∈ {`SERVICE_INFORMATION`, `SERVICE_DISRUPTION`, `SERVICE_OUTAGE`}; update `status` ∈ {`SERVICE_INFORMATION`, `SERVICE_DISRUPTION`, `SERVICE_OUTAGE`, `AVAILABLE`}. Note `low` appears live although the schema description mentions only high and medium. — [GCP incidents.json](https://status.cloud.google.com/incidents.json)

AWS:
- `currentevents` items have keys `arn`, `date` (epoch seconds as string), `region_name`, `status` (string digit), `service`, `service_name`, `summary`, `event_log[]` (`message`, `status`, `summary`, `timestamp`), `impacted_services{}` (per service: `service_name`, `current`, `max`), `impacted_service_status_changes[]` (`service`, `service_name`, `previous_status`, `current_status`, `timestamp` in ms). — [AWS currentevents](https://health.aws.amazon.com/public/currentevents)
- Status digits observed: `0` (as `previous_status`), `1`, `2`, `3`. — [AWS currentevents](https://health.aws.amazon.com/public/currentevents)
- RSS item titles are prefixed with a text label; labels observed were "Service impact", "Service degradation", "Service disruption". GUIDs take the form `https://status.aws.amazon.com/#<service>-<region>_<epoch>`. — [AWS all.rss](https://status.aws.amazon.com/rss/all.rss)
- AWS docs describe event severity on the dashboard with words "such as Impacted or Degraded" and do not document numeric codes. — [AWS Health Dashboard docs](https://docs.aws.amazon.com/health/latest/ug/aws-health-dashboard-status.html)

Azure, Okta, Fastly:
- Azure's feed is plain RSS 2.0 (channel title "Azure Status"); with zero items present, no item-level fields could be observed. — [Azure feed](https://azure.status.microsoft/en-us/status/feed/)
- Okta's Atom entries carry state only in the free-text title, e.g. "Resolved Service Disruption"; there is no category or status element. — [OktaTrustRSS](https://feeds.feedburner.com/OktaTrustRSS)
- Fastly documents status indicator states Normal, Informational, Maintenance, Degraded, Unavailable, and incident states Investigating, Identified, Monitoring (page lists no "Resolved" term). — [Fastly service status docs](https://www.fastly.com/documentation/guides/full-site-delivery/performance/fastlys-service-status/)

Measurement sources:
- IODA summary items have `entity` (`code`, `name`, `type`, `attrs.fqid`), `event_cnt`, and `scores` keyed by datasource: observed `bgp.median`, `ping-slash24.median`, `overall`. Scores are numeric magnitudes, not categorical states. — [IODA API](https://api.ioda.inetintel.cc.gatech.edu/v2/)
- IODA's three historical signal families are BGP (about 500 RouteViews and RIPE RIS monitors), active probing of routable IPv4 /24 blocks, and unsolicited traffic at a network telescope. — [CAIDA IODA project page](https://www.caida.org/projects/ioda/)
- Radar outage annotations expose `outage.outageType` ∈ {`NATIONWIDE`, `REGIONAL`, `NETWORK`, `PLATFORM`} and `outage.outageCause` ∈ {`BLOCKING`, `CABLE_CUT`, `CYBERATTACK`, `DNS`, `FIRE`, `GOVERNMENT_DIRECTED`, `MAINTENANCE`, `MECHANICAL`, `MILITARY_ACTION`, `MISCONFIGURATION`, `NATURAL_DISASTER`, `NETWORK_PROBLEM`, `POWER_OUTAGE`, `SOFTWARE`, `TECHNICAL_PROBLEM`, `UNKNOWN`, `WEATHER`}, with `startDate`, nullable `endDate`, `scope`, `linkedUrl`, `description`, `asns`, `locations`, `dataSource`, `eventType`, `tags`. — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/)
- Radar traffic anomalies expose `status` (filter values `VERIFIED`, `UNVERIFIED`; response description also lists `TP`), `type` ∈ {`LOCATION`, `AS`, `ORIGIN`}, `startDate`, `endDate`, `outageId` (null unless confirmed as a published outage), `visibleInDataSources`. — [Radar traffic anomalies API reference](https://developers.cloudflare.com/api/resources/radar/subresources/traffic_anomalies/methods/get/)
- RIPEstat `routing-status` returns `visibility.v4/v6` (`ris_peers_seeing`, `total_ris_peers`), `announced_space`, `observed_neighbours`, `first_seen`, `last_seen`, and notes that results exclude routes seen by fewer than 10 RIS full-feed peers. — [RIPEstat routing-status](https://stat.ripe.net/data/routing-status/data.json?resource=AS3333)

### Inferences
Proposed deterministic mapping (my synthesis; only the enumerations are sourced):

| Feed | "Provider-reported disruption" | "Recovering / monitoring" | "Resolved" |
|---|---|---|---|
| Statuspage v2 | incident `status` ∈ {investigating, identified} and `impact` ∈ {minor, major, critical} | incident `status` = monitoring | `status` ∈ {resolved, postmortem} or `resolved_at` non-null |
| GCP | no `end`, and `most_recent_update.status` ∈ {SERVICE_DISRUPTION, SERVICE_OUTAGE} | no categorical state; not derivable without parsing text | `end` present or `most_recent_update.status` = AVAILABLE |
| AWS JSON | item present with `status` ∈ {1, 2, 3} | not exposed | item absent from currentevents, or status returns to 0 |
| Radar outages | annotation with `endDate` null | not exposed | `endDate` non-null |

- Statuspage `impact: "none"` incidents and `impact: "maintenance"` entries should be excluded from "disruption"; `scheduled_maintenances` is a separate array and should never be voiced as an outage.
- AWS numeric mapping is an inference from matching counts in simultaneous probes: 21 event-log entries with status 3 vs 21 RSS items titled "Service disruption"; 15 with status 1 vs 15 "Service impact"; 2 with status 2 vs 2 "Service degradation". So 1 ≈ impact/informational, 2 ≈ degradation, 3 ≈ disruption, 0 ≈ normal. This is undocumented and should be treated as provisional.
- GCP has no "monitoring" state, and AWS has none either, so a three-state on-air vocabulary can only be fully populated from Statuspage-style feeds; for GCP/AWS the middle state must be omitted rather than guessed.
- GCP `SERVICE_INFORMATION` should not be voiced as a disruption.
- Okta, Azure and Fastly feeds would need title/body text matching (e.g. the word "Resolved" in an Okta title), which is not deterministic in the sense the Statuspage enum is. They are weaker candidates for unattended speech.
- IODA scores and RIPEstat visibility counts are continuous measurements; any "outage" label derived from them is the broadcaster's own threshold, not a provider-reported state, and should be worded as an observation.
- Radar traffic anomalies with `status: UNVERIFIED` are unconfirmed signals; only `VERIFIED` anomalies or published outage annotations are suitable for stating as fact.

### Gaps
- Statuspage incident `impact` enum (none/minor/major/critical, plus `maintenance`) is confirmed only by observed values (`minor`, `maintenance`) and by the documented indicator enum; the page does not enumerate incident impact explicitly. The OpenAPI spec at `/openapi/v2.yaml` was not read.
- GCP enum completeness is unknown: the schema declares no enum, and only 8 incidents were sampled. Other values may exist.
- AWS numeric status codes have no official documentation located.
- IODA alert levels (normal/warning/critical) and the alerts/events endpoint fields could not be verified; the documentation site did not render.
- Azure feed item structure could not be observed (no items present).
- Fastly feed fields could not be observed (403).

## Which sources prohibit commercial/monetized reuse or require permission, and what is the documented contact/permission route?

### Takeaway
All three measurement sources restrict a monetized stream: RIPEstat and RIPE Atlas require prior permission from the RIPE NCC for commercial use (and RIPEstat forbids redistribution), Cloudflare Radar API data is CC BY-NC 4.0, and IODA's API marks its data "All Rights Reserved" with no public licence found. The registry's assumption that IODA is CC BY-NC 4.0 could not be confirmed. Terms for the provider status pages were not reviewed in this pass.

### Cited Findings

RIPEstat:
- Art. 3.1: the service is "available for purposes such as network analysis, network monitoring and debugging and research". — [RIPEstat Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripestat-service-terms-and-conditions)
- Art. 3.3: "Use of the RIPEstat Service for commercial purposes, such as by providing paid services" requires written permission from the RIPE NCC, as does incorporating the data into commercial products. — [RIPEstat Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripestat-service-terms-and-conditions)
- Art. 3.3: "A User may not re-package, compile, re-distribute the RIPEstat Service and any (or all) of the RIPEstat Data." — [RIPEstat Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripestat-service-terms-and-conditions)
- Art. 3.2: when publishing research results "the User must also attribute the RIPE NCC and the source of the RIPEstat Data", and notify stat@ripe.net. — [RIPEstat Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripestat-service-terms-and-conditions)
- Art. 5: best-effort availability, no liability for inaccuracies; terms "may be subject to change without prior notice". No effective date is shown. — [RIPEstat Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripestat-service-terms-and-conditions)
- Usage rules: "The system limits the usage to 8 concurrent ... requests coming from one IP address"; no daily cap, but "please register if you plan to regularly do more than 1000 requests/day"; regular users should add a `sourceapp` parameter and email stat@ripe.net with the identifier and a contact. — [RIPEstat Data API docs](https://stat.ripe.net/docs/02.data-api/)
- Routing-related data calls listed: Routing Status, Routing History, BGP State, BGP Update Activity, BGP Updates, BGPlay, Visibility, AS Routing Consistency, Prefix Routing Consistency. — [RIPEstat Data API docs](https://stat.ripe.net/docs/02.data-api/)

RIPE Atlas:
- Art. 4.5: "Any commercial use of the RIPE Atlas Data is subject to prior permission by the RIPE NCC." Users must "make responsible use of the RIPE Atlas Data in line with the purposes of the RIPE Atlas Service". Contact given for research results: atlas@ripe.net. — [RIPE Atlas Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripe-atlas-service-terms-and-conditions/)
- Art. 4.1/4.2: RIPE NCC publishes Atlas data and probe hosts agree their data may be public. No attribution clause for Atlas data was found in the terms. — [RIPE Atlas Service Terms and Conditions](https://www.ripe.net/about-us/legal/ripe-atlas-service-terms-and-conditions/)

Cloudflare Radar:
- "Data available via Radar API endpoints is made available under the CC BY-NC 4.0 license." The API is described as free. — [Cloudflare Radar docs](https://developers.cloudflare.com/radar/)
- Radar endpoints require an API token (Bearer) with User Details Read or Write permission. — [Radar outages API reference](https://developers.cloudflare.com/api/resources/radar/subresources/annotations/subresources/outages/methods/get/)
- Cloudflare's general API limit is "1,200 requests per five minute period per user", cumulative across dashboard, API key and API token; exceeding it blocks all calls for five minutes with HTTP 429. Responses carry `Ratelimit`, `Ratelimit-Policy` and (when limited) `retry-after` headers. — [Cloudflare API rate limits](https://developers.cloudflare.com/fundamentals/api/reference/limits/)

IODA:
- Every API response carries the field `copyright`: "This data is Copyright (c) 2021-2025 Georgia Tech Research Corporation. All Rights Reserved." There is no licence field. — [IODA API](https://api.ioda.inetintel.cc.gatech.edu/v2/)
- The IODA API software licence permits copying, modifying and distributing "for academic research and education purposes"; other uses require permission from UC San Diego's Office of Innovation and Commercialization (invent@ucsd.edu, (858) 534-5815) for the original CAIDA code and Georgia Tech's Office of Technology Licensing (techlicensing@gtrc.gatech.edu, 404.385.8066) for Georgia Tech portions. This licence covers the software, not explicitly the data. — [ioda-api LICENSE](https://github.com/InetIntel/ioda-api/blob/main/LICENSE)
- IODA moved from ioda.caida.org to Georgia Tech in August 2021 (PI Alberto Dainotti). The CAIDA project page states no data-use terms. — [CAIDA IODA project page](https://www.caida.org/projects/ioda/)

AWS / Azure (operational cautions rather than licence terms):
- AWS warns that the RSS format "is subject to changes" and steers programmatic users to EventBridge. — [AWS Health Dashboard docs](https://docs.aws.amazon.com/health/latest/ug/aws-health-dashboard-status.html)
- Cloudflare's status site may rate limit or block automated HTML requests and asks for an identifiable User-Agent. — [Cloudflare Status API page](https://www.cloudflarestatus.com/api)

### Inferences
- A monetized Twitch stream is commercial use on any ordinary reading. RIPEstat is the most restrictive of the set: it needs written permission for commercial use AND separately bars redistribution of the data, so on-air display of RIPEstat-derived figures needs explicit written clearance covering both points. The documented channel is stat@ripe.net (the address the terms and docs both name).
- For RIPE Atlas the permission route is the RIPE NCC; atlas@ripe.net is the only address the terms name, though it is given for research notifications rather than explicitly for licensing.
- For Radar, CC BY-NC 4.0 does not itself offer a commercial path; a separate grant from Cloudflare would be required. No Cloudflare page naming a permission contact was found, so the registry's "obtain commercial permission" has no verified route yet.
- IODA is stricter than the registry assumes. "All Rights Reserved" with no published data licence means there is no standing permission at all, commercial or otherwise, beyond whatever the operator tolerates for its public API. The most defensible route is a written request to the IODA team at Georgia Tech, with techlicensing@gtrc.gatech.edu as the only documented licensing contact (documented for the software). The CC BY-NC 4.0 label may have been conflated with Radar's.
- The registry's "rights hold" status for `ripe` and `radar` is supported by the primary terms; `ioda` should be moved to the same hold rather than "onboarding".
- Provider status pages report facts about the provider's own service; whether reading those facts aloud with attribution is restricted depends on each site's terms of use, which were not reviewed. The registry's "review required" flag should stay in place for all of them.
- Using FeedBurner for Okta adds Google's feed-hosting terms as another layer.

### Gaps
- Not reviewed: website terms of use governing automated access, redistribution and public display for cloudflarestatus.com, githubstatus.com, status.atlassian.com (and Atlassian's Statuspage terms), status.cloud.google.com, AWS site terms, Microsoft terms of use, Okta, Stripe, Fastly and npm. No finding either way on whether they permit commercial display. This is the largest open item.
- Trademark/branding rules for showing or speaking provider names and logos on a monetized stream were not researched.
- IODA: no terms-of-use, acknowledgement or contact page could be read (the site renders client-side). Whether a CC BY-NC 4.0 statement exists anywhere on the IODA site is unconfirmed; the only primary evidence found is the "All Rights Reserved" notice. A project contact email was not verified.
- Radar: no documented contact or process for commercial licensing was found; the Radar "about" page returned 403. Radar-specific rate limits (as opposed to the global API limit) were not found. Whether the CC BY-NC licence stated for API data also governs the Radar Outage Center web pages was not checked.
- RIPE NCC: no published fee schedule, form or turnaround for commercial-use permission was found.
- RIPE Atlas API rate limits and key requirements were not established.

## Are there alternative openly licensed outage/connectivity datasets suitable for commercial display, and what are their terms?

### Takeaway
Of the alternatives checked, only Measurement Lab is clearly usable commercially (CC0 1.0, no restrictions), but it is performance-test data rather than an outage feed. OONI, a commonly suggested alternative, is CC BY-NC-SA 4.0 and therefore not suitable for a monetized stream without permission. No openly licensed, commercially usable, ready-made outage feed was identified.

### Cited Findings
- M-Lab data is released under CC0 1.0 Universal ("No Rights Reserved"), available to the public with no usage restrictions; M-Lab requests citation naming the data set, date range and URL, e.g. "The M-Lab NDT Data Set 2009-02-11–2015-12-21". — [M-Lab data page](https://www.measurementlab.net/data/)
- The OONI Data License "applies to all published OONI data" (OONI Probe data on api.ooni.io and explorer.ooni.io). — [OONI license repository, data directory](https://github.com/ooni/license/tree/master/data)
- The OONI data licence text reads: "This work is licensed under a Creative Commons Attribution-NonCommercial-ShareAlike 4.0 International License." — [OONI data LICENSE.md](https://raw.githubusercontent.com/ooni/license/master/data/LICENSE.md)
- OONI's data policy page points to that repository for the data licence and names the API at `https://api.ooni.io/`. — [OONI data policy](https://ooni.org/about/data-policy/)
- IODA's BGP signal is itself derived from RouteViews and RIPE RIS monitors (about 500), i.e. the underlying raw BGP collections are separate public projects. — [CAIDA IODA project page](https://www.caida.org/projects/ioda/)

### Inferences
- M-Lab could support commercially displayable statements about measured throughput or latency by country or network, but turning it into an "outage" signal requires the broadcaster's own analysis (and BigQuery access), so it is not a drop-in replacement for IODA or Radar.
- OONI measures censorship and blocking, not general connectivity, and its NC plus ShareAlike terms make it a worse fit than Radar for a monetized stream.
- The realistic openly usable route to a routing-level signal is to compute it directly from raw BGP collector data (RouteViews, RIPE RIS) rather than from IODA or RIPEstat, subject to those projects' own terms, which were not checked here. Note RIPE RIS is a RIPE NCC service and may carry restrictions similar to RIPEstat.
- Given that every measurement source examined is NC or permission-gated, the provider status feeds are the only part of the registry that could plausibly go live before permissions are negotiated, and even those await a terms review.

### Gaps
- Not checked: terms for RouteViews, RIPE RIS raw data, CAIDA datasets, Internet Society Pulse, Kentik, ThousandEyes, NetBlocks, Censys, or the Google Transparency Report traffic data. No claim is made about any of them.
- No source was found offering a ready-made outage/connectivity feed under CC BY, CC0 or an equivalent licence that permits commercial display.
- Whether OONI or Cloudflare grant commercial exceptions on request is unknown.
