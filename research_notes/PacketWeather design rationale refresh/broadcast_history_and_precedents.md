# Broadcast history and software design precedents for PacketWeather (refresh as of 2026-12-09)

Scope: recheck research.md §"Historical production research" and §"Design precedents" (design/PacketWeather-v0.21/research.md, lines 5–30) against current sources, and say what each precedent implies for an offline Rust playout and newsroom. The cable-weather systems are all retired, so everything about them is historical. Repository and software facts are current as of 2026-12-09, checked with the GitHub API and the live docs. Ars Technica (arstechnica.com) and twcarchive.com refused automated fetches, so their claims are covered through secondary sources and marked as such.

## 1. How did the WeatherSTAR 4000 assemble products (flavors, durations, local insertion, cue tones, LDL, satellite data, 1988–1996 era), and what did Weatherscan and Vocal Local add?

### Takeaway
The WeatherSTAR 4000 (developed in 1988, on air from early 1990) was a headend computer. It took data carried in the TWC satellite feed and keyed locally generated screens over the national programme. Each local forecast ran a lettered "flavor": a fixed list of screens with a fixed run length. Run lengths went from 0:30 to 5:00, not the 30 s to 3 min that research.md states. Weatherscan (1998/1999–2022) turned the same headend idea into a continuous, package-based playlist. It added an intro ID, an alert crawl, a severe-weather playlist that replaced routine segments, and Vocal Local narration assembled from recorded phrases. Vocal Local began on the WeatherSTAR XL in 1998, not on the 4000. I found no reliable source for how the 4000 was cued (DTMF or otherwise).

### Cited Findings
**Flavors (TWC Classics, fan archive and the main secondary source)**
- TWC Classics defines a flavor as "a set of screens shown during a local forecast". Flavors are lettered A–N, and each lists a run length and its screens — [TWC Classics flavor archive](https://twcclassics.com/information/weatherstar-4000-flavors.html)
- Run lengths observed: 0:30, 0:50, 1:00, 1:30, 2:00, 3:00 and 5:00. Flavor N (Jan–Jul 1990) ran 5:00. Flavor J ran 3:00 with about ten screens (30 Day Outlook, Travel Cities Forecast, Extended Forecast). Flavor I ran 0:30 (Current Conditions, Latest Observations, Regional Observations) — [TWC Classics](https://twcclassics.com/information/weatherstar-4000-flavors.html)
- The archive splits flavors into seven dated eras: Jan–Jul 1990; Jul 1990–Feb 1991; Feb 1991–Nov 1992; Nov 1992–Jul 1995; Mar–Oct 1995; Nov 1995–2002; 2002 onward. Flavors were added and dropped with dates (for example, F was "Dropped by March 31, 1992"). Local Radar replaced Current Radar from Nov 1992. A "Local Update" screen appeared in 1995 — [TWC Classics](https://twcclassics.com/information/weatherstar-4000-flavors.html)
- Two 2:00 variants are labelled "Used in 1996, with local commercial" and "…without local commercial". The same flavor slot existed in two forms depending on whether a local ad was inserted — [TWC Classics](https://twcclassics.com/information/weatherstar-4000-flavors.html)
- The TWC Classics page does not describe the cue system or how flavors were triggered — [TWC Classics](https://twcclassics.com/information/weatherstar-4000-flavors.html)

**Hardware lineage, data delivery and dates (Wikipedia, a secondary source)**
- Weather Star I (1982, built by Compuvid) received TWC and NWS data through the vertical blanking interval (VBI) and a satellite subcarrier. It keyed text over the national feed — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)
- Weather Star III/3000: 1986 to December 2004, text-only. It was retired when its FCC waiver on aural alert tones expired on 2004-12-31 — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)
- WeatherSTAR 4000: developed in 1988 and introduced in early 1990, by Applied Microelectronics Institute (now Amirix). It was the first model with graphics. Radar was added in 1990 and a 90-minute radar loop in fall 1992. Dan Chandler's narration ran until 1995. Retired with the end of the analog satellite feed on 2014-06-26. An HD homage aired in TWC's "Retro 8s LIVE" from June to 2023-11-03 — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)
- WeatherSTAR units are "programmed to cue the local forecast segments and Lower Display Line (LDL) at given times". Data arrived in a stream inside the TWC satellite video feed (VBI) — search summary of [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/Weather_Star_4000) and [Local on the 8s](https://en.wikipedia.org/wiki/Local_on_the_8s)
- WeatherStar Jr. (1994, Wegener, $500) used 3000 products with the 4000 typeface. WeatherSTAR XL (fall 1998, SGI/IRIX, $6,500) was the first unit with Vocal Local (narrator Allen Jackson). Its LDL gained daypart and three-day forecasts — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)
- IntelliStar: February 2003 on Weatherscan, 2004 domestic rollout. The LDL added air quality, travel, traffic and almanac data. Domestic use ended 2015-11-16. IntelliStar 2 (2010) was the first HD unit, with narration by Jim Cantore — [Wikipedia: WeatherStar](https://en.wikipedia.org/wiki/WeatherStar)

**Cue tones**
- The general definition: a DTMF or subaudible cue tone traditionally prompts automation to insert local commercials — [Wikipedia: Cue tone](https://en.wikipedia.org/wiki/Cue_tone)
- I found no source confirming that the WeatherSTAR 4000 used DTMF cue tones. Fan-wiki sources describe time-programmed cueing — [WeatherStar 4000 fandom wiki](https://weatherchannel.fandom.com/wiki/WeatherStar_4000). The twcarchive.com page returned HTTP 403 — [TWC Archive](https://www.twcarchive.com/wiki/Weather_Star_4000)

**Weatherscan (Wikipedia, a secondary source)**
- National launch 1998-07-28 on TCI digital cable. Localized from 1999-03-31. IntelliStar from 2003-02-28. Shutdown announced September 2022 with a 2022-12-09 target; it ended 2022-12-12 — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Each loop opened with an intro naming the network, the cable provider and the forecast city, then ran a playlist of segments (conditions, forecasts, almanac, radar). Affiliates could add packages such as traffic, travel or golf on top of the default Core package — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Tornado, severe thunderstorm and flash flood warnings triggered an emergency playlist that suspended most regular segments until the warning expired. A lower-third crawl carried NWS and SPC products, coloured red for warnings, yellow for watches and orange for advisories — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Local insertion: affiliates could run one-minute "Local Avails" every ten minutes, plus Local Ad Sales text crawls — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Amy Bargeron voiced Vocal Local. Routine narration was removed on 2015-11-10, and Cantore alert narration was kept for FCC compliance. Aging first-generation IntelliStar hardware was one reason for the shutdown — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- The Ars Technica 2022 article ([link](https://arstechnica.com/information-technology/2022/10/after-23-years-weather-channels-iconic-computerized-channel-is-shutting-down/)) could not be fetched ("unable to fetch from arstechnica.com"). Its content is not re-verified here.

**Vocal Local**
- Vocal Local consisted of "individually recorded weather conditions and phrases, read out systematically to mirror the on screen forecast". It premiered on the XL with Allen Jackson. The 2004 IntelliStar got a larger set able to narrate all segments. A revision on 2005-05-03 changed "Your" to "Our" throughout. Weatherscan used a separate Bargeron set — search summary of [TWC Archive: Vocal Local](https://twcarchive.com/wiki/Vocal_Local) and [TWC Archive: IntelliStar](https://twcarchive.com/wiki/IntelliStar) (fan wiki, not primary)

### Inferences
- research.md's "roughly 30 seconds to three minutes" should read "30 seconds to five minutes (5:00 only in early 1990; 1:00–2:00 typical after 1995)". This rests on the TWC Classics table.
- The design's "1988–1996 era" is fair for the look, but the 4000 was not on air before early 1990. 1988–1989 visuals were WeatherSTAR 3000 text screens. 05-assets-audio.md's choice of the 4000 c. 1991–1993 as the principal reference matches the period with radar and graphical regional maps.
- 05-assets-audio.md spells the narrator "Allan Jackson". Wikipedia and TWC Archive spell it "Allen Jackson". Only the research notes need fixing; the design zip is read-only.
- "Cue tones" in research.md should be softened to "time-programmed cues". Nothing citable establishes DTMF triggering for the 4000.
- The "with/without local commercial" pair of variants, and Weatherscan's one-minute local avail in every ten minutes, are both a fixed block that keeps a reserved, optional slot. That matches PacketWeather's 600-second block with a fixed "Security on the 8s" slot (04-production.md §Programming clock).

### Gaps
- No primary TWC engineering document on 4000 cueing, the data protocol (the VBI format) or LDL scheduling was found. All historical sources are fan archives or Wikipedia.
- The Ars Technica 2022 text and twcarchive.com pages could not be fetched (fetch refused or 403).

## 2. What do TWC Classics, ws4kp, weatherscan-v2, intellistar-1 and the Accessible Weather Center manual currently document? Licences and asset caveats

### Takeaway
All four modern projects are fan recreations in browser JS. ws4kp (MIT, v8.2.4, active) is the most rigorous, and it still states that it does not implement flavors. The Mist projects are GPL-3.0, depend on proprietary weather and map APIs with keys committed in the config, and model Weatherscan's package and severe-package playlist explicitly. The Accessible Weather Center rebuilds Vocal Local as runtime clip stitching, rates each clip's reconstruction confidence, and falls back to the screen reader when no clip fits. None of these projects grants rights to TWC artwork, fonts, music or voices.

### Cited Findings
**ws4kp (github.com/netbymatt/ws4kp)**
- MIT licence. Not archived. Last push 2026-12-06. Latest tag v8.2.4, committed 2026-11-22. About 2.1k stars — GitHub API, [repo](https://github.com/netbymatt/ws4kp)
- Aims to "bring back the feel of the 90s" rather than exactly emulate the hardware. Uses the NOAA/NWS Weather API (US only). Future Radar uses HRRR — [README](https://github.com/netbymatt/ws4kp)
- Two deployment modes. The recommended server mode is a Node caching proxy with request deduplication, caching and logging. Static mode has every browser call the services directly. Displays are drawn in the browser — [README](https://github.com/netbymatt/ws4kp)
- "Flavors are not present in this simulation". The display order is fixed, and displays are toggled with checkboxes — [README](https://github.com/netbymatt/ws4kp)
- Assets: fonts and icons credited to TWCClassics and named artists. Background graphics described as created from scratch. The original TWC music was replaced with AI-generated tracks. Not affiliated with TWC and not for life-threatening weather — [README](https://github.com/netbymatt/ws4kp). 05-assets-audio.md (line 84) records that the README credits Mike Battaglia for backgrounds and maps; the current README wording should be rechecked before relying on either attribution.
- Kiosk mode (`&kiosk=true`). Environment variables prefixed `WSQS_` become default query parameters — [README](https://github.com/netbymatt/ws4kp)

**weatherscan-v2 (github.com/MistWeatherMedia/weatherscan-v2)**
- GPL-3.0 (GitHub licence detection). Last push 2026-10-21. No releases or tags. The README also says "© Mist Weather Media 2026" — GitHub API and [README](https://github.com/MistWeatherMedia/weatherscan-v2)
- Node server on port 3000, configured in `main/configs/yourConfig.json`. The traffic segment needs a HERE.com key, and "leaving it blank will erase the traffic segment from your lineup cleanly". This confirms research.md's "configurable segment omission when the data provider is unavailable" — [README](https://github.com/MistWeatherMedia/weatherscan-v2)
- The config models the playlist as `packageSettings` (forecast, health, travel, airport, golf, international and others) and `severePackageSettings` (severeA, severeB), with an LBar crawl and ticker and narration and music toggles — [yourConfig.json](https://github.com/MistWeatherMedia/weatherscan-v2/blob/main/main/configs/yourConfig.json)
- Asset and API caveat: the committed config contains a weather.com API key and a Mapbox token, and uses weather.com location IDs. The project depends on proprietary TWC and IBM data services, and its narrations and music mimic TWC originals — [yourConfig.json](https://github.com/MistWeatherMedia/weatherscan-v2/blob/main/main/configs/yourConfig.json) (keys deliberately not reproduced here)

**intellistar-1 (github.com/MistWeatherMedia/intellistar-1)**
- GPL-3.0. Last push 2026-10-26. No releases. Recreates "Local On The 8s" as seen in 2007–2008. A mapbox.com key is required for radar — GitHub API and [README](https://github.com/MistWeatherMedia/intellistar-1)

**Accessible Weather Center manual (weather.codyhurst.com/manual)**
- A fan recreation of the WeatherStar, IntelliStar and Weatherscan eras, built for screen-reader and keyboard users. Describes itself as "a reconstruction, sourced from broadcast stills and airchecks" — [manual](https://weather.codyhurst.com/manual)
- Narrators are "libraries of recorded voice clips, stitched together at runtime into sentences". Each clip carries a confidence rating (confirmed, likely or guess), with a strictness setting for matching. When no suitable clip exists, the screen reader speaks the content, so no information is lost — [manual](https://weather.codyhurst.com/manual)
- Up to 18 scenes. Each holds for its narration plus a delay, with a minimum based on 180 words per minute. Scenes with no content (for example, Alerts when none are active) are skipped. Music pools match each era and duck under narration — [manual](https://weather.codyhurst.com/manual)
- Data from api.weather.gov, RainViewer, FAA, SPC, NOAA, USGS and others. The media library (about 1.3 GB) is downloaded separately and checksum-verified. Clips were "reconstructed from fan archives". The footer reads "© 2026 Cody Hurst. Free to use.", with no named licence. Says "current as of version 0.18.0" while the site banner shows 0.19.1 — [manual](https://weather.codyhurst.com/manual)

**TWC Classics**
- The flavor archive (above) and the image pages behind references/visual R01–R12 (for example [view.php?file=100sm](https://twcclassics.com/view.php?file=100sm)) are the main period sources. references/visual/README.md already records that rebroadcast permission is not asserted.

### Inferences
- research.md's description of ws4kp ("README explicitly notes it does not implement historic flavors") is still accurate at v8.2.4.
- ws4kp's server mode (caching proxy, request deduplication) is closer to PacketWeather's broker than its browser rendering is. The adoptable idea is still "product adapters, not browser-side fetching".
- The Mist configs show the Weatherscan model in code: a normal package list, plus a severe package list that replaces it, plus a persistent crawl. GPL-3.0 code and the API-key dependency mean PacketWeather should study the structure, not copy code.
- The Accessible Weather Center's clip confidence ratings and lossless fallback match PacketWeather's rules that unknown stays unknown and every utterance has a textual equivalent (caption band at z 75).

### Gaps
- Licences are as GitHub detects them. LICENSE file texts were not read in full.
- TWC Classics' own terms of use for fonts and icons were not fetched.

## 3. CasparCG, Sofie 26.x, Apache Beam, Prometheus, OCSF: current versions, docs, and concrete implications

### Takeaway
All five are active. Current versions: CasparCG Server 2.5.1 (2026-09-16), Sofie 26.9.x (docs 26.09.0; research.md links 26.03), Beam 2.78.0 (2026-11-02), Prometheus 3.16.0 (2026-11-05; the 3.13 line still gets patches), OCSF schema 1.10 (2026-11-20). Each contributes one mechanism, not a runtime: a fixed layer stack (CasparCG), a target-state timeline with frozen instances (Sofie), event-time completeness (Beam), ordered and offset rule evaluation with hold times (Prometheus), and index-only observables (OCSF).

### Cited Findings
**CasparCG**
- Latest stable is v2.5.1-stable (2026-09-16). v2.5.0 shipped 2025-12-10 — GitHub API, [CasparCG/server releases](https://github.com/CasparCG/server/releases)
- Pipeline: producers "read, render and play content… into a buffer called a layer". The mixer transforms and composites layers. Consumers send frames to outputs. Control is over AMCP — [CasparCG server wiki](https://casparcg.com/docs/wiki/server/)
- Up to 9,999 layers per channel. "The bottom-most layer is layer 0 and layer 9999 is the top-most." Loading into an occupied layer replaces its contents. Fill and key are output separately. Premultiplied alpha is assumed, with straight alpha since 2.0.4 — [CasparCG channels](https://casparcg.com/docs/wiki/server/channels)

**Sofie**
- Tags run up to v26.9.3. The docs version selector shows 26.09.0 as the latest numbered release. research.md links 26.03 — GitHub API and [Sofie concepts & architecture](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/)
- Hierarchy: Playlist (goes on air, owns the playhead), then Rundown (tied to a Show Style), then Segment, Part and Piece, plus AdLibs and Buckets — [Sofie docs](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/)
- Blueprints are JS plug-ins at three levels: System, Studio and Show Style. Show Style blueprints generate Baselines, Segments, Parts, Pieces and Timelines — [Sofie docs](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/)
- Before playing, a Part is copied into a PartInstance. This protects Next and On Air from upstream edits and records the as-played state — [Sofie docs](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/)
- The timeline is "a collection of timeline-objects, that together form a 'target state'". TSR compares the target state with each device's tracked state and queues the commands that close the gap. Blueprints describe only what should be on screen, and cleanup is the gateway's job — [Sofie docs](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/)

**Apache Beam**
- Latest v2.78.0 (2026-11-02) — GitHub API, [apache/beam releases](https://github.com/apache/beam/releases)
- Event time is "the timestamp on the data element itself". Processing time is "the clock on the system processing the element". A watermark is "a guess as to when all data in a certain window is expected to have arrived". Late data arrives after the watermark has passed the end of its window. A window expires when the watermark passes its end plus the allowed lateness. Triggers can emit early results and late refinements — [Beam basics](https://beam.apache.org/documentation/basics/)

**Prometheus**
- Latest stable is v3.16.0 (2026-11-05). v3.17.0-rc.1 came out 2026-12-08. The 3.13.x branch keeps getting patches (v3.13.7 on 2026-12-09) — GitHub API, [prometheus/prometheus releases](https://github.com/prometheus/prometheus/releases). Whether 3.13 is formally an LTS line was not verified.
- Rule groups have `interval`, `limit` (if exceeded, all of the rule's series are discarded and the evaluation counts as an error), `query_offset` (evaluate in the past so delayed metrics have arrived) and `labels`. Rules in a group run sequentially at the same evaluation time. A run that overruns causes later runs to be skipped (`rule_group_iterations_missed_total`) — [recording rules](https://prometheus.io/docs/prometheus/latest/configuration/recording_rules/)
- Alerting rules have `for` (time spent pending before firing) and `keep_firing_for` (hold after the condition clears). `promtool check rules` validates offline. SIGHUP reloads only if every file is well-formed — [recording rules](https://prometheus.io/docs/prometheus/latest/configuration/recording_rules/), [alerting rules](https://prometheus.io/docs/prometheus/latest/configuration/alerting_rules/)

**OCSF**
- Schema release 1.10 (2026-11-20). 1.9.0 came out 2026-08-03 — GitHub API, [ocsf/ocsf-schema releases](https://github.com/ocsf/ocsf-schema/releases)
- "Observables are not intended to store new information. They should reference data that already exists elsewhere in the event… an optional query optimization." `type_id` is int32. Only 0 (Unknown) and 99 (Other) have special meaning. There are six ways to define them (dictionary type, dictionary attribute, object, class attribute, object attribute, attribute path). The article was written August 2024 and updated October 2025 — [Defining and Using Observables](https://github.com/ocsf/ocsf-docs/blob/main/articles/defining-and-using-observables.md)

### Inferences (offline Rust playout and newsroom)
- **CasparCG to the renderer.** A fixed, numbered z-stack (04-production.md: z 0 background … 70 LDL … 90 bulletin), where loading a layer replaces that layer, is the right model. Keep producers (scene binders) separate from the compositor and the consumer (the GStreamer appsrc). Fix the alpha convention per asset (05 already records an alpha convention per manifest record). AMCP shows what not to build: a network control protocol. PacketWeather's control should stay typed local IPC.
- **Sofie to the rundown compiler.** Compile typed product data with blueprint-like Rust functions into an immutable target-state timeline. Freeze the airing block, as with PartInstance, so newsroom revisions cannot change what is on air. That is what "compile next block, atomically swap at the boundary" already does. Have the continuity supervisor diff target state against actual state rather than replay commands, so recovery after a restart is "resolve current frame, emit the gap". Do not adopt Meteor, MongoDB or uploaded JS blueprints: they contradict "no runtime code loading".
- **Beam to newsroom snapshots.** Each source gets an event-time watermark (expected completeness). Products are windows. Late evidence produces a new revision of the window, which is the correction path, never a silent overwrite. Past allowed lateness, data is recorded but does not reopen the published window. All of this fits in one process with SQLite. No runner or cluster is needed.
- **Prometheus to health and policy gates.** `query_offset` corresponds to evaluating products only after source latency has passed. `for` and `keep_firing_for` give hysteresis for DEGRADED/LIVE transitions and alert-level holds, so a level does not flap. A `limit` that discards the whole result when exceeded is a pattern for bounded crawl and list sizes. Offline rule checking (`promtool check rules`) is a model for `stationctl check` on policy files. Keep operational metrics out of public intelligence, as research.md already says.
- **OCSF to the evidence store.** Use OCSF-style observables only as a secondary index (CVE, domain, ASN, vendor and product references pointing back into existing evidence records), with 0 for Unknown kept explicit. Do not model news claims or aggregate measurements as OCSF event classes. This confirms research.md.

### Gaps
- Sofie's device-failure and reconnect behaviour is not on the concepts page. The TSR docs were not read.
- The CasparCG 2.5.x release notes were not read.

## 4. Newer precedents (2024–2026): automated data-driven broadcast, ambient channels, newsroom provenance

### Takeaway
Commercial automated weather has moved to FAST streaming: Local Now, The Weather Company's ReelSphere, AccuWeather Now and Fox Weather. Public material describes their automation only in marketing terms. On provenance, the big change is C2PA 2.3 (December 2025), which added live video streaming, plus IPTC's Verified News Publishers list. France Télévisions has signed its daily news broadcasts since September 2025. W3C PROV is unchanged since 2013 but remains the generic provenance model.

### Cited Findings
- Local Now is an OTT service owned by The Weather Group. It uses TWC infrastructure and reportedly runs with three staff (Roku launch 2016-03-04) — search summary of [Wikipedia: Local Now](https://en.wikipedia.org/wiki/Local_Now)
- The Weather Company markets ReelSphere as automated, geo-targeted weather content for FAST platforms — [ReelSphere](https://www.weathercompany.com/product/reelsphere/), [Why Weather on FAST whitepaper (Oct 2024)](https://www.weathercompany.com/wp-content/uploads/2024/10/Why-Weather-on-FAST-whitepaper-FINAL.pdf). In October 2026 it unveiled an AI-based forecast product for local TV stations — [TheDesk, 2026-10](https://thedesk.net/2026/10/the-weather-company-unveils-ai-based-forecast-product-for-local-tv-stations/) (headline only; article not read)
- AccuWeather Now FAST channel on Vizio WatchFree+ — [TV Technology](https://www.tvtechnology.com/news/accuweather-launches-its-fast-channel-on-vizio-watch-free) (date not confirmed). Fox Weather expanded to SiriusXM in June 2026 — [NewscastStudio, 2026-06-01](https://www.newscaststudio.com/2026/06/01/siriusxm-fox-weather-deal/)
- Market context: a MarketsandMarkets projection puts the playout automation and channel-in-a-box market at $9.16B by 2031, with FAST the fastest-growing segment. This is a vendor-research claim — [Yahoo Finance syndication](https://finance.yahoo.com/media-advertising/articles/playout-automation-channel-box-market-140100400.html)
- Research: DATAREEL (arXiv 2604.25220, 2026) generates animated data-driven video stories automatically — [arXiv](https://arxiv.org/pdf/2604.25220) (abstract-level only)
- C2PA 2.3 (December 2025) added live video streaming (§19), with a per-segment Manifest Box method and a Verifiable Segment Info method over fragmented MP4, referencing ISO/IEC 23009-9. It also added temporal ranges with undefined end times for live streams. Since 2.1, a manifest must include `c2pa.created` or `c2pa.opened`. 2.0 removed W3C Verifiable Credentials and the IPTC/Exif assertions in favour of `c2pa.metadata`, and allowed only X.509 signing. The spec site links versions up to 2.5 — [C2PA 2.3 spec](https://spec.c2pa.org/specifications/specifications/2.3/specs/C2PA_Specification.html). The GitHub release tag for 2.3 is dated 2026-01-11 — [c2pa-org/specifications](https://github.com/c2pa-org/specifications/releases)
- The Rust reference implementation c2pa-rs is at 0.92.6 (2026-12-09) — GitHub API, [contentauth/c2pa-rs](https://github.com/contentauth/c2pa-rs/releases)
- IPTC Digital Source Type vocabulary: `trainedAlgorithmicMedia` is now displayed as "Created using Generative AI". The composite term is displayed as "Edited using Generative AI". `compositeSynthetic` remains for mixed composites. The IDs are unchanged — [IPTC news](https://iptc.org/news/new-digital-source-type-term-added-to-support-inpainting-outpainting-in-generative-ai/), [cv.iptc.org](https://cv.iptc.org/newscodes/digitalsourcetype/)
- The IPTC Verified News Publishers list certifies publisher identity, "not the truth of the content". France Télévisions has signed its daily news broadcasts with a listed C2PA certificate since September 2025. The BBC trialled C2PA on stories checked by BBC Verify. Exiftool 13.40 (2025-10-24) supports the new provenance properties — [IPTC media provenance](https://iptc.org/media-provenance/), [IPTC verified publishers](https://www.iptc.org/news/iptc-c2pa-verified-news-publishers), [IPTC BBC tag](https://iptc.org/news/tag/bbc/)
- W3C PROV-O has been a W3C Recommendation since 2013, with Entity, Activity and Agent and relations such as wasDerivedFrom, wasGeneratedBy and wasAttributedTo — [PROV-O](https://www.w3.org/TR/prov-o/) (historical, stable; no newer W3C provenance revision found)

### Inferences
- No 2024–2026 project I found does what PacketWeather does: an unattended, fully offline-compiled channel with evidence-gated claims. The FAST weather services are proprietary and ad-funded, so they are context, not models.
- C2PA live-stream signing is now specified and has a Rust SDK, but Twitch ingest (RTMP/FLV) does not carry fMP4 manifests to viewers. Signing the archived publication snapshots and VOD renditions is technically possible, while signing the live Twitch output is not. That is an inference to verify, not a finding.
- PROV's Entity/Activity/Agent model maps directly onto evidence revision (entity), compile or approval (activity) and source or station (agent). It is a good vocabulary for exporting the existing claim-to-evidence trace without adopting an RDF store.

### Gaps
- No public technical detail on how Local Now or ReelSphere schedule or assemble automated segments.
- C2PA 2.4 and 2.5 contents were not read. The spec site lists them, but the GitHub releases stop at 2.3.
- No public precedent found for "ambient information channels" as a named genre in 2024–2026.

## 5. Implications for PacketWeather architecture

### Takeaway
The historical systems and the modern precedents point to the same architecture the design package already describes: a fixed-length block clock with lettered sub-arrangements, a persistent LDL and crawl on its own timeline, a severe playlist that preempts routine content, recorded or cached sentence assembly with a textual fallback, and an immutable, compiled target-state rundown fed by watermark-aware newsroom windows. The refresh mostly corrects facts. Nothing found argues for changing the architecture.

### Cited Findings (basis)
- Flavors were fixed screen lists with fixed durations of 0:30–5:00, dated and versioned over time — [TWC Classics](https://twcclassics.com/information/weatherstar-4000-flavors.html)
- Weatherscan: intro ID, then a package playlist, a persistent colour-coded crawl, an emergency playlist that suspends routine segments, and one-minute avails every ten minutes — [Wikipedia: Weatherscan](https://en.wikipedia.org/wiki/Weatherscan)
- Segments are omitted cleanly when a provider is missing (weatherscan-v2), and empty scenes are skipped (Accessible Weather Center) — [weatherscan-v2 README](https://github.com/MistWeatherMedia/weatherscan-v2), [AWC manual](https://weather.codyhurst.com/manual)
- PartInstance freezing and target-state diffing — [Sofie](https://sofie-automation.github.io/sofie-core/docs/user-guide/concepts-and-architecture/). Ordered layers 0..N — [CasparCG](https://casparcg.com/docs/wiki/server/channels). Watermarks and late data — [Beam](https://beam.apache.org/documentation/basics/). `query_offset`, `for` and `keep_firing_for` — [Prometheus](https://prometheus.io/docs/prometheus/latest/configuration/recording_rules/). Observables index only — [OCSF](https://github.com/ocsf/ocsf-docs/blob/main/articles/defining-and-using-observables.md)

### Inferences (recommendations)
1. **Flavors as versioned data.** Keep `production/flavors.json` as the only source of slot offsets, and give each flavor an ID and an effective-date revision, as the TWC Classics eras do. Treat "with/without local avail" as two variants of one slot rather than conditional logic in the compiler.
2. **Preemption.** Model the exceptional bulletin as a Weatherscan-style severe playlist that replaces routine content at block or page boundaries, while the LDL, clock and bug keep running (z 70 and above persist). This already matches 04-production.md z 90.
3. **Omission is explicit.** When a source is unavailable, substitute an explicit source-status or evergreen page, as the design already requires, rather than collapsing the slot as weatherscan-v2 does. Block timing stays fixed (18,000 frames), and viewers see that data is unknown, not that it is absent.
4. **Narration.** Vocal Local and the AWC confirm that sentence assembly from a closed set of templates is the historically faithful method. PacketWeather's template catalog plus full-sentence clip cache (05-assets-audio.md steps 2–3) is the modern equivalent. Add a per-template provenance or confidence field only if it gates something: no speculative fields. The caption band is the lossless fallback, as with the AWC screen-reader fallback.
5. **Rundown compiler (Sofie).** The compiled block is the frozen instance. The continuity supervisor resolves the current frame from the rundown and the wall clock on restart and diffs against output state. No runtime blueprint loading.
6. **Newsroom windows (Beam).** Give each source a watermark (expected completeness and latency) and each product an allowed lateness. Late data creates a revision, which is the correction path. Record the watermark in the publication envelope so "coverage limits visible" is computed, not asserted.
7. **Health (Prometheus).** Use evaluation offset, a pending duration and a hold duration for state transitions. Use a discard-all limit for bounded lists. Keep validation offline (`stationctl check`) as the equivalent of `promtool check rules`.
8. **Index (OCSF).** Keep observables as a derived index over evidence, with `type_id` 0 kept as Unknown. Do not adopt OCSF event classes for claims.
9. **Provenance export (optional, research only).** PROV-O terms could describe the existing claim-to-evidence trace. C2PA could sign archived snapshots or VODs, but not the live Twitch stream as far as found. Neither should be implemented without a consumer (AGENTS.md "no speculative code").
10. **Corrections to research.md content (record in docs/08, since design/ is read-only).** Flavor durations are 0:30–5:00. The 4000 debuted in early 1990 (developed in 1988). Vocal Local began on the XL in 1998. "Cue tones" for the 4000 are unsourced, so use "time-programmed cues". The Sofie docs link should move from 26.03 to 26.09.0. The narrator's name is spelled "Allen Jackson" in the secondary sources. The ws4kp asset credits should be rechecked against the current README.
11. **Assets.** None of the recreations licenses TWC fonts, icons, music or voices. ws4kp is MIT for code only, and the Mist projects are GPL-3.0 with proprietary API dependencies. Keep them reference-only, as references/visual/README.md and 05-assets-audio.md already do.

### Gaps
- No primary TWC or Amirix engineering documentation was found, so all historical mechanics remain secondary-sourced.
- Whether Twitch can carry or preserve any C2PA metadata was not researched.
