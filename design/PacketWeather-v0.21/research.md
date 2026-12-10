# Research, rationale and unresolved decisions

Informative only. References retained from prior research; this consolidation did not reverify external links or historical facts. Use dated primary evidence before public reporting.

## Historical production research

WeatherSTAR combined externally supplied observations with locally programmed visual products, timed cues and the lower display line. Historical flavor tables show multiple predefined arrangements with fixed durations (roughly 30 seconds to three minutes); the same products recur in different orders. Weatherscan ran a continuous localized playlist with opening identification, persistent information and alert crawls. Later STAR systems used Vocal Local, assembling recordings rather than inventing speech. CasparCG provides a modern architectural analogy: producers render individual layers, a mixer transforms and composites them, and consumers deliver the result. We are adapting these mechanisms, not reproducing proprietary artwork or claiming access to original production manuals.

| Reference | What to inspect / adopt |
|---|---|
| [TWC Classics flavor archive](https://twcclassics.com/information/weatherstar-4000-flavors.html) | Product ordering and duration variation across eras |
| [WeatherSTAR history](https://en.wikipedia.org/wiki/WeatherStar) | Local insertion, data distribution and programmed cues; secondary source |
| [Weatherscan history](https://en.wikipedia.org/wiki/Weatherscan) | Continuous loops, intros, crawl and Vocal Local; secondary source |
| [Ars Technica, 2022](https://arstechnica.com/information-technology/2022/10/after-23-years-weather-channels-iconic-computerized-channel-is-shutting-down/) | Locally installed continuous computerized service |
| [WeatherSTAR 4000+](https://github.com/netbymatt/ws4kp) | Modern data-driven products; README explicitly notes it does not implement historic flavors |
| [Weatherscan v2 simulator](https://github.com/MistWeatherMedia/weatherscan-v2) | Configurable segment omission when data provider unavailable; inspect design, not asset rights |
| [IntelliStar recreation](https://github.com/MistWeatherMedia/intellistar-1) | Study presentation and map composition |
| [Accessible Weather Center manual](https://weather.codyhurst.com/manual) | Reconstructed voice clip libraries and runtime sentence assembly; not authoritative original documentation |
| [CasparCG server](https://www.casparcg.com/docs/wiki/server/) | Producer/mixer/consumer separation |
| [CasparCG channels](https://casparcg.com/docs/wiki/server/channels) | Layered fill/alpha and fixed layer order |

## Design precedents

- [WeatherSTAR 4000+](https://github.com/netbymatt/ws4kp): product-specific weather data to screen conversion. Adopt product adapters, not browser-side fetching.
- [Sofie 26.03 architecture](https://sofie-automation.github.io/sofie-core/docs/26.03.0/user-guide/concepts-and-architecture/): rundown hierarchy, show styles and state-based playout. Adopt typed blueprints compiled to a timeline, not its entire runtime.
- [Apache Beam model](https://beam.apache.org/documentation/basics/): event time, processing time, watermarks and late data. Adopt per-source completeness and window revisions, not a distributed processing cluster.
- [Prometheus alerting](https://prometheus.io/docs/prometheus/latest/configuration/alerting_rules/) and [recording rules](https://prometheus.io/docs/prometheus/latest/configuration/recording_rules/): precomputed views and persistence before changing state. Keep operational health metrics separate from public intelligence.
- [OCSF observables](https://github.com/ocsf/ocsf-docs/blob/main/articles/defining-and-using-observables.md): typed entity references for indexing. Do not force news, probabilities and aggregate measurements into endpoint security-event classes.
- [IODA](https://www.caida.org/projects/ioda/): independent types of connectivity measurements combined into outage inference. Use provider-produced aggregate measurements, not active scans by this station.
- [GDELT DOC](https://blog.gdeltproject.org/gdelt-doc-2-0-api-debuts/): separate normalized media attention from raw coverage volume.

## Calibration case: cryptography, 2026-12-09

Separate the published lattice research from the undisclosed weaknesses announced jointly by OpenAI and Anthropic on December 5. Their statement says the discoveries are separate, do not affect NIST post-quantum standards, and are not an immediate public threat. The December 2 joint industry statement supports accelerated migration. The December 5 statement describes the two companies' migration target as the first half of 2027, with critical systems earlier. This is their stated schedule, not a universal deadline. Practical cost, affected deployment counts, exploitation and realized harm are not established by these statements. Do not infer safety from the absence of public evidence.

| Product | Proposed classification as of cutoff |
|---|---|
| Published lattice research | Research advisory; high strategic interest; practical harm not established |
| Undisclosed classical cryptography weaknesses | Elevated threat watch; potentially systemic reach, qualified exposure unknown |
| Current conditions | No widespread harm established in reviewed evidence; coverage limits visible |
| Preparedness | Accelerated migration for applicable organizations, using authoritative guidance |
| Consumer bulletin | No new specific consumer emergency established by reviewed statements |

This is a qualitative assessment and synthetic reference fixture, not a live measured condition or independently validated cryptographic finding. Reassess upon new evidence, not headlines. Escalate only if practical feasibility and applicable exposure or observed exploitation/harm satisfy scoped policy gates. A corporate announcement alone never demonstrates compromise.

Primary sources: [December 5 joint statement](https://openai.com/index/joint-statement-recent-advances-cryptography/), [December 2 industry statement](https://openai.com/index/joint-statement-post-quantum-cryptography/). No independent technical verification of undisclosed findings is possible from these statements.

## Historical calibration corpus

| Case | Challenge / proposed replay annotation (not validated result) |
|---|---|
| XZ Utils | Broad ecosystem popularity vs narrow affected releases; urgent scoped mitigation |
| Log4Shell | Broad applicable exposure and evolving exploitation; distinguish warning from damage |
| Heartbleed | Large potential confidentiality exposure; actual compromise uncertain |
| CrowdStrike 2024 | Small share of devices, large operational consequences; no malicious prerequisite |
| WannaCry | Direct infection vs indirect healthcare interruption |
| Exchange 2021 | Changing exploitation, exposure and recovery timelines |
| SolarWinds | Distribution vs installation vs subsequent compromise |
| Equifax | Single breached organization, large human reach and persistent harm |
| MOVEit | Downstream data custody |
| Stuxnet | Narrow technical target, realized physical harm, enduring strategic significance; exact geopolitical consequences uncertain |
| Industroyer 2016 | Scoped essential-service disruption with strategic context |
| Industroyer2 2022 | Prevented intended disruption; potential harm and strategic significance not realized blackout |
| NotPetya, Triton, Viasat, Colonial Pipeline, Estonia 2007 | Further research corpus; no labels assigned yet |
| Routine patch cycles and highly publicized research | Negative controls and false-warning hours |

References for methodology: [CISA NCISS](https://www.cisa.gov/topics/cyber-threats-and-response/incident-response/cisa-national-cyber-incident-scoring-system-nciss), [UK NCSC incident categorization](https://www.ncsc.gov.uk/information/categorising-uk-cyber-incidents), [EuRepoC](https://eurepoc.eu/methodology/), [NIST OT security](https://csrc.nist.gov/pubs/sp/800/82/r3/final), [SSVC](https://certcc.github.io/SSVC/), [EPSS](https://www.first.org/epss/data). These inform the design; CICM is not equivalent to their scoring systems.

## Sources and evidence

OWASP and music policy references checked 2026-12-08; repository links are prior investigation references, not newly verified source audits. Selected releases and their verification state are recorded in config/dependencies.json; missing upstream bytes/hashes are explicit release blockers. The links below allow implementation agents to verify the authoritative wording rather than relying on summaries.

- ASVS 5.0.0 stable: https://asvs.owasp.org/ and https://asvs.owasp.org/downloads/ ; configuration requirements: https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x22-V13-Configuration.md (working branch; verify against release).
- TCASVS 5.0.2: https://github.com/OWASP/TCASVS ; architecture: https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x10-V1-Architecture-and-Threat-Modeling.md ; applicability: https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x03-Using-TCASVS.md . Use release, not floating main, for formal assessment.
- SCVS: https://scvs.owasp.org/scvs/using-scvs/ ; inventory https://scvs.owasp.org/scvs/v1-inventory/ ; SBOM https://scvs.owasp.org/scvs/v2-software-bill-of-materials/ .
- OWASP implementation guidance: https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html ; https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html ; https://cheatsheetseries.owasp.org/cheatsheets/Input_Validation_Cheat_Sheet.html ; https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html ; https://genai.owasp.org/ .
- Twitch music policy: https://legal.twitch.com/legal/music/ ; Spotify developer policy: https://developer.spotify.com/business/documentation/policy . SomaFM rights require direct confirmation before any integration.
- ScopeCreep: https://github.com/ScopeCreep-zip/SpiritStream ; https://github.com/ScopeCreep-zip/Springtale ; https://github.com/ScopeCreep-zip/Rekindle ; https://github.com/ScopeCreep-zip/open-sesame . Current SpiritStream branch/framework inaccessible in prior review. No claims of verified reuse or runtime control efficacy.
- Visual reference: https://github.com/netbymatt/ws4kp ; https://weatherstar.dev/ . Original visual design required.
- Historical renderer research (not active alternatives): https://github.com/RazrFalcon/tiny-skia ; https://github.com/linebender/vello ; https://slint.dev/ .

## ScopeCreep reuse and open decisions

SpiritStream media/transport and potential rendering infrastructure, Springtale scheduling/capability patterns, Rekindle daemon/IPC and Open Sesame platform isolation remain candidates; no current source audit or verified reusable interface. Use existing code only after source, rights and security assessment.

| Decision | Current status / required evidence |
|---|---|
| Native renderer | tiny-skia selected; Qotom benchmark required; alternatives require ADR |
| Media backend | GStreamer selected; SpiritStream reuse deferred; FFmpeg independent QC only |
| Production host | Qotom selected for initial tests; firmware, disk, thermal and encode verification pending |
| TTS | Piper 1.9.0 selected backend; no approved voice; controlled audition required |
| Artwork | 20 historical raster development assets; final weather sprites, type, maps and branding unresolved |
| Music | 14 cataloged recordings, no files acquired; rights and listening pending |
| Data | 48 disabled candidates, live endpoint/rights/limits review, population evidence gaps |
| CICM | Independent outputs agreed; numerical thresholds, extraction and historical calibration unresolved |
| OWASP and release | Pin inventories and complete verification, Twitch format/rights and applicable jurisdiction review |
| Project branding and licensing | PacketWeather working name, distribution license and monetization decisions open |

## Consolidated reference register

See [reference register](references/README.md) and `references/source-index.json`. Earlier archive URLs are preserved with provenance, not silently promoted to verified pins.
