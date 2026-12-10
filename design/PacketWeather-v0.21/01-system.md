# 01 — System and product

## Scope and design principles

## Purpose

PacketWeather is a free-to-watch, noncommercial public information station; no station monetization. Preserve every functional capability when a provider or asset has restrictive terms, using the [rights policy](config/rights-policy.json) and [selected resource catalog](assets/selection.json). Make daily cybersecurity information accessible through the comforting format of late-1980s and 1990s cable weather television. The station is an information service first, not a music station, a SOC dashboard, an exploit feed, or a live attack simulation. It should be pleasant to leave running and useful when someone tunes in for thirty seconds.

Audiences: general internet users, practitioners, and people trying to interpret mainstream reporting. Give each story a plain-language impact and, where appropriate, a practical defensive action. Avoid panic, unsupported attribution and claims that absence of telemetry means safety.

Native 1920×1080 16:9 production; historical artwork rather than a stretched SD composition. No generative art, agent, LLM-driven reporting, browser automation, active scanning, attack simulation, live chat control, public station API or streaming-music service. Conventional local NLP and TTS are allowed within typed, bounded services. The information broadcast is primary; music is incidental. No global risk score. Publicity determines coverage; evidence determines conditions; consequences determine severity; preparedness determines action; provenance establishes trust.

## Data and authority flow

```mermaid
flowchart TD
  Sources[Registered sources] --> Broker[Acquisition broker]
  Broker --> Parser[Offline parser]
  Parser --> News[Observation store and correlation]
  News --> Claims[Evidence and claim store]
  Claims --> Impact[CICM impact and independent media analysis]
  Claims --> Credit[Attribution resolver]
  Impact --> Pub[Publication authority]
  Credit --> Pub
  Pub --> Playout[Product/rundown/scene compiler]
  Pub --> Speech[Speech plan compiler]
  Pub --> Export[Public ledger export validator]
  Export --> Static[Optional separately hosted static site]
  Speech --> TTS[Offline TTS]
  Playout --> Render[Offline compositor]
  Music[Approved local music scheduler] --> Mix[Offline audio mixer]
  TTS --> Mix
  Clock[Master media clock] --> Render
  Clock --> Mix
  Render --> Encode[Offline encoder]
  Mix --> Encode
  Encode --> TX[Restricted RTMPS transmitter]
  TX --> Twitch[Twitch]
  Playout --> Ledger[As-aired ledger]
  TX --> Ledger
```

Arrows indicate bounded logical data flow, not shared privileges. Only the broker and transmitter have routine public network paths; separately authorized host maintenance/time sync may use restricted egress. Publication is the sole promotion authority. Both speech and visuals use the same immutable approved revision. The public export is mandatory; static hosting is optional and cannot access station credentials or databases.

## Component contracts

| Component | Input → output | Authority/state |
|---|---|---|
| Broker | Registered source + schedule → bounded response | Source-specific keys, cursors/receipts, approved egress |
| Parser | Bounded bytes → typed observation/error | No network/secrets, isolated processing |
| Newsroom | Observations → correlated entities, claims, metrics | Writer-owned SQLite, transactional outbox |
| CICM / media | Qualified evidence → separate assessments | Offline versioned policy, no publication authority |
| Resolver | Candidate evidence → credit selection or abstention | Claim-specific authority and revision validity |
| Publisher | Claims + assessments + credits → immutable publication | Approval, correction, expiry and public export |
| Playout | Publication + clock + local catalogs → scene cues | Read-only approved snapshots, as-aired records |
| Renderer | Typed cues + local assets → video frames | No raw feed content, external network or credentials |
| Speech/TTS | Approved speech plan → measured PCM and caption cues | No external models/network; cache confined |
| Music/mixer | Local assets and sample cues → PCM | Rights and rotation policy; no severity control |
| Encoder | Frames + PCM → timestamped encoded media | Restricted GPU device access if needed; no stream key |
| Transmitter | Encoded media + authorized control → RTMPS | Exclusive stream key and approved ingest egress |
| Operator CLI | Authenticated local session → bounded commands | Pause publication, fallback, mute, stop, inspect; no shell API |

## Internal interfaces and implementation stack

The selected implementation is Rust 2024, Tokio, Serde, SQLite/rusqlite, tiny-skia CPU compositor, fontdue for a licensed English-language font atlas, GStreamer (Rust bindings) for media, Piper 1.9.0 for the initial speech backend, and NixOS 26.11 on the Qotom. No alternate renderer or media framework is in the first implementation path. A change requires measured failure against the hardware budget and an explicit ADR; do not make silent substitutions. SpiritStream/other ScopeCreep reuse is deferred until current source is available, not a blocking dependency. Voice selection and artwork approval remain gates, not developer discretion. Versions and verification status are in [config/dependencies.json](config/dependencies.json); Cargo.toml declares exact direct version selections. The actual dependency closure is not yet resolved. Do not deploy from floating inputs.

### Crate ownership

| Crate | Public entrypoints / responsibility | Allowed dependencies |
|---|---|---|
| `contracts` | Wire structs, schema-derived domain enums, clocks and validation | serde, serde_json, time |
| `acquisition` | `poll(source_id, cursor) -> receipt`, spool, schedule and broker | reqwest, tokio, sha2, url, rusqlite |
| `parser` | `normalize(source_id, bytes) -> batch` | feed-rs, quick-xml, csv, flate2, zip, serde_json; no network client |
| `intelligence` | `commit_batch`, `derive_claims`, `assess`, `resolve_credits` | rusqlite, contracts; no HTTP |
| `publisher` | `approve`, `invalidate`, `export` | rusqlite, contracts, sha2 |
| `playout` | `compile_block(as_of, publication_set, history) -> cues` | contracts, rusqlite |
| `graphics` | `bind(page) -> draw_plan`, `render(frame_index) -> RGBA` | tiny-skia, fontdue, contracts |
| `audio` | `compile_speech`, `schedule_music`, `mix(sample_index)` | contracts, GStreamer for decode/resample; Piper isolated separately |
| `media` | `encode(video,pcm) -> FLV chunks`, `transmit(chunks)` | gstreamer, gstreamer-app; distinct binaries and identities |
| `stationctl` | status, fallback, mute, stop, explicit reset | contracts, tokio IPC |

Only `contracts` scaffold exists today. Add crates as milestones progress, using workspace version declarations rather than separate dependency resolution. No public network listener. The initial renderer supports the English broadcast profile, measured advances, bounded word wrapping, and rejects unsupported glyph sequences into approved shorter text or fallback. Do not claim general multilingual shaping.

### Internal IPC

The request/reply envelope is [contracts/ipc.schema.json](contracts/ipc.schema.json). AF_UNIX stream sockets; 4-byte big-endian unsigned JSON byte length, followed by UTF-8 bytes; maximum 1,048,576 bytes, no zero-length frame. Read length first, reject before allocation, deadline 5s for control messages. Unknown fields/version/op reject and close; one outstanding request per connection. Peer UID and socket ACL are independently checked; authorization is per listener and operation, never from a caller-supplied role. Requests use 128-bit random IDs; retries of state-changing operations use durable idempotency keys. Only parser may submit normalized batches, only approved consumers may read publications, only playout submits render cues, and only authenticated local operator may stop/reset transmission. Separate control-plane health channels from media. No arbitrary file paths, URLs, executable strings, shell, SQL or FDs accepted from source data.

Bulk batches are bounded chunks (max 128 records and 1 MiB); durable batch staging keyed by batch ID/chunk index, contiguous sequence from zero, final marker, atomic final publication into observation store. Repeated same-content chunks acknowledge idempotently; conflicting duplicates quarantine. Cursor commit occurs in acquisition only after durable final ACK; recovery replays batch ID, not arbitrary fetches. Other control messages follow same envelope. Large video/PCM data never uses JSON: see 04-production.md for fixed binary buffers. The wire schemas cover initial control operations; actual Unix socket implementation and ACL tests remain required.

See the research record for project-specific reuse leads and all open engineering decisions.

## Integration ownership

The typed observation store and evidence evaluator (02) supply qualified per-event/audience vectors to CICM (03). The publisher binds independent condition/outlook/action/strategic/media claims to their evidence and a single revision. The product compiler (04) selects typed pages; the scene binder produces the layer plan, semantic assets, source credits and matching narration cue (05). The scheduler owns integer frames/samples; graphics and speech are consumers, never editorial authorities. The music director owns independent track rotation and credits. The encoder and transmitter operate only on synchronized media under deployment controls (06). The full offline fixture chain is exercised by `tools/check-full-system.py`; evidence derivation, actual rendering and audio are still implementation tasks.
