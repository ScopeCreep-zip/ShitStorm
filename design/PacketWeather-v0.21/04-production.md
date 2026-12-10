# 04 — Broadcast production and transmission

Status: design specification, not a certified or deployed broadcast system. Native widescreen historical broadcast design, deterministic local compilation, and no agent. Signal requirements are owned by production/transmission-profile.json.

## 1. Normative profile and applicability

The station adopts ITU-R BT.709-6 (HD colorimetry), ITU-R BS.1770-5 (loudness measurement), EBU R128 v5 (production loudness), EBU R128 S2 v3 (streaming loudness), EBU R103 v3 (video signal tolerances) and Twitch ingest guidance as engineering references. These recommendations are not automatically legal obligations. Twitch is an internet distribution platform; terrestrial RF, ATSC/DVB multiplex, emergency alert carriage and facility-wide SMPTE ST 2110/PTP are not assumed applicable. Before public launch, determine operator jurisdiction, audiovisual media obligations, accessibility, music and data rights; this is not legal clearance. Do not imitate official emergency alert tones, government warnings or broadcaster branding. The station's warnings identify themselves as cybersecurity information.

The machine-readable `production/transmission-profile.json` is the proposed output contract. 1920x1080 progressive 30/1 fps, square pixels, BT.709 SDR, limited range YCbCr 4:2:0 8-bit, H.264 High profile, 4.5 Mbps CBR, IDR every 60 frames, AAC-LC stereo 48 kHz 160 kbps, RTMPS with verified certificate/hostname. Production reference -23 LUFS; streaming adaptation -18 LUFS (within the EBU streaming interim range where applicable); conservative decoded true peak ceiling -2 dBTP is our target, not a Twitch mandate. Measure production and decoded output separately. Monitor integrated programme loudness, momentary/short-term levels and true peaks; target +/-1 LU on non-silent programme blocks as a project acceptance tolerance, not a claim of full R128 compliance. Do not normalize silence to noise. Codec overshoot requires verification. Prefer continuous CFR over decorative motion. Keep 5% title-safe inset as project choice, check player overlays. 1080p master is native, not stretched SD. Vertical layout is separate optional profile and requires eligibility and capacity testing.

Twitch session maximum 48h: planned rotation at 47h, at a continuity boundary where feasible; retry with capped backoff and fresh keyframe/codec configuration on connection. Twitch can introduce a viewer-visible discontinuity; do not promise gapless reconnect. No reconnect backlog replay. Consult platform guidance before release and record dated profile approval.

## 2. Component and interface architecture

| Component | Input | Output | Boundary |
|---|---|---|---|
| Publication reader | Approved immutable snapshot revision | Read-only typed product views | No raw feed content or secrets |
| Product compiler | View + policy version + as-of time | Eligible typed page payloads | No layout code from data |
| Rundown compiler | Page payloads + local flavor + history | Frame-indexed immutable rundown | No media/network access |
| Scene binder | Rundown + reviewed template pack + manifest | Validated local draw plan and audio cues | Asset IDs only |
| Compositor | Draw plan + frame index | RGBA frame | No external network |
| Audio mixer | Local PCM + sample-indexed cues | Stereo PCM | No external network |
| Media encoder/mux | Timestamped frames and PCM | H.264/AAC access units / FLV mux | No secrets or internet |
| Transmitter | Bounded encoded stream | RTMPS session | Only service holding stream key |
| Continuity supervisor | Health signals and approved fallback assets | Fallback/stop/restart requests | No arbitrary command or URL |

Use Rust for orchestration and typed contracts; use GStreamer Rust bindings as the selected initial media integration for clocking, appsrc, audio mixing, hardware/software encoders and muxing. Existing SpiritStream may provide compatible transport/encoding, contingent on current implementation review. FFmpeg is an independent verification tool and alternative media backend; avoid a child-process command line containing secrets. Select tiny-skia 0.11.4 and fontdue 0.9.3 for the initial CPU renderer; change only following measured failure and reviewed decision. GStreamer and FFmpeg include native code: isolate, pin, minimize plugin/codec set, remove unnecessary auto-discovery and network protocols. Separate encoder and transmitter even if library APIs encourage a combined pipeline. The reference script is Python solely for testing the design.

## 3. Data contracts and selection

A publication envelope includes snapshot ID, schema version, policy version, created/valid-until UTC timestamps, evidence revision IDs, product views and approval state. Each view is a discriminated typed union (assessment, regional series, vulnerability, patch, advisory, brief, trend, coverage, schedule, correction or local brand). Assessment view contains audience, current conditions, threat outlook, action urgency, strategic significance, potential severity, evidence coverage, observation time, confidence and source attribution. Media attention is a separate view, never an input to condition icon selection. Missing values are explicit. Scope and as-of time accompany every warning. Do not infer safety from no report. A product compiler must reject expired/retracted views and unknown enum variants, and never reconstruct raw claims. The current reference does not implement these validation gates; they are production requirements.

`production/products.json` defines the existing 17 product IDs, input view, template and candidate local icon. The catalog describes proposed interfaces; its views are not implemented yet. Map products use the locally acquired Natural Earth reference geometry in assets/maps/naturalearth-local; live measurements still require comparable, attributed data; missing map falls back to a text regional report or source-status, never fabricated radar. News uses approved short factual briefs. No arbitrary article photographs. Ranking: filter eligibility first, then urgency within approved editorial policy, then freshness, then least-recently-aired, then stable ID. Media priority is restricted to news/media products. Pin one coherent snapshot per scene; corrections/retractions invalidate queued pages and force safe replacement on the next frame boundary where feasible.

### Semantic presentation

Current conditions: severe_observed -> scoped severe observed panel; localized_incident -> localized conditions panel; no_new_reports/no_widespread_harm_established -> accurately labeled ordinary observation panel; recovering -> explicitly labeled verified recovery; unknown -> source status. Threat outlook: watch -> watch panel; scoped_warning/severe_threat_warning -> separately labeled warning panel; research_advisory -> research panel; unknown -> insufficient evidence. Urgency and strategic significance use distinct labels, not current-condition lightning. Use mosaic.notice, mosaic.advisory, mosaic.unknown, mosaic.computer and other manifest IDs as development glyphs, not authentic WeatherSTAR weather sprites. Approved future sprite families replace these via versioned theme mappings, not rules changes. Warning levels need calibrated policy before public use.

## 4. Scene grammar and composition

Template packs are local reviewed content bundled in signed Nix closures. Template format is a bounded declarative tree: fixed rectangles, gradients, text runs, sprite instances, chart primitives, map layers, clip regions, wipe/dissolve transitions. No scripting, expressions from sources, remote URLs, file paths, dynamic shader source or markup. Numeric positions and bounds validated at pack build. Resolve font ID, icon ID, palette ID and motion ID from local registry. Geometry fixed at 1920x1080 with title-safe 96px horizontal and 54px vertical. Canonical geometry: title y54–154, body y170–768, credits y780–862, captions y874–960, ticker y972–1026; content x96–1824. See production/layouts.json. A separate template variant can reserve a right-hand column, but never shrink text below tested minimum. Body target 42px, primary 60–72px, ticker 36px. Render fonts from licensed local atlas, not generated lettering; font coverage and fallback tested. Native HD gradients and borders; integer-scale historical sprites. No modern rounded cards, synthetic VHS noise or AI illustrations.

Layer order follows the composition table below. Each layer has explicit z-order, clip, lifetime and permitted overlap. Independent ticker and music timelines survive scene transitions. Emergency overlay uses a bounded region or replaces the main scene; must not cover critical captions or omit scope. Scene validation checks text shaping, glyph coverage, collision, contrast, safe area and maximum line counts. Long text paginates at word boundaries; do not silently truncate CVE IDs, qualifiers, affected versions, source names or warning scope. Reject a page that cannot be presented accurately; show source-status. Use measured reading speed (initial 150 words/minute, minimum 10 seconds per page, except 8-second ident and 5-second briefing intro) and narration duration to choose page count within slot. Overflow eligible items rotate to subsequent blocks, not squeezed into tiny type. Static clock from UTC wall clock converted to configured timezone; media timing remains monotonic.

## 5. Frame and sample timeline

The flavor file defines 600 seconds: 18,000 frames, 28,800,000 PCM samples per channel. Exactly 1,600 samples per frame at 48kHz/30fps. Frame f PTS = floor(f * 1e9 / 30) ns; duration = PTS(f+1)-PTS(f). Audio sample s PTS = floor(s * 1e9 / 48000); calculate from integer index, never repeated rounded increments. GStreamer running time is shared, with explicit buffer timestamps and base time; no wall-clock scheduling of individual frames. UTC anchors block selection at :00/:10/... and label times. NTP steps cannot rewind media time; resynchronize schedule at a safe block boundary. Discontinuities create a new media epoch and log it. Encode B-frame reordering with correct DTS and PTS; muxer must preserve decode ordering, and transport millisecond conversion must not accumulate drift.

Compile next block in advance; atomically swap immutable rundown at scheduled boundary. Within block, page boundaries and transitions consume declared frame ranges; transition overlap is included in slot duration. Security on the 8s starts at frame 14400. Feature rotation deterministic by eligible product and history. Urgent verified bulletin can preempt flexible content with a fixed maximum budget and cooldown; briefings retain their wall-clock anchor unless an explicitly approved ongoing emergency supersedes it. Retraction can immediately replace affected content. Never extend block to catch up. Every slot has same-duration fallback. Store as-aired start/end, scene/template/asset versions, evidence IDs, snapshot revision, output epoch and substitutions. Logs describe actual playout, not just planned rundown.

## 6. Audio and captions

Import reviewed licensed source recordings (including pinned MP3 archives) offline, hash and record rights including synchronization and public streaming. Convert reviewed files to 48kHz stereo PCM in build/import sandbox; measure loudness and peaks. Music playlist is deterministic weighted rotation with no-repeat policy and fixed sample-index fades. Speech assembled from local recorded phrases and/or optional offline non-agent TTS using approved text. Pre-render and validate speech before slot; if missing, use silent narration and on-screen information. Mix music, speech, station stings with explicit gain envelope (music ducking as defined by production/music/policy.json: initial -10 dB, 100 ms attack and 500 ms release; listening tests required), limiter and loudness meter. Never speed speech to fit arbitrary content. Captions derived from approved narration with cue times; burn-in caption mode baseline where platform caption transport unverified; test readability and provide textual equivalent for nonspoken warnings. No alert sirens resembling regulated emergency tones. Silence is valid fallback if licensed audio unavailable.

## 7. Data plane, timing and resource containment

RGBA frame size = 8,294,400 bytes (~7.91 MiB); at 30fps ~249 MB/s before copies. 8-bit YUV420 nominal 3,110,400 bytes/frame. Use the bounded three-frame Unix-stream copy transport specified below (24.9 MB RGBA budget), with fixed dimensions/stride/format and ownership. Shared memory or DMA requires a separate measured and reviewed change. Audio blocks 10ms = 480 samples/channel; proposed 200ms bounded PCM ring. Bounded encoded transport queue, initially <=2s; on overflow reset session at next IDR instead of growing latency or replaying stale content. Use explicit backpressure between non-real-time stages, never block frame clock on network or DB. Deadline miss duplicates last safe frame only within short bound (proposed 1s); then use separately prepared continuity frame. Silence fill maintains sample timeline. Monitor frame drops, late frames, drift, buffer occupancy, actual bitrate, keyframe interval, mux errors, encoder restart and source freshness. Local metrics only. Never expose health logs on air.

## 8. Continuity and release gates

States: BOOT -> SELF_TEST -> OFFLINE_READY -> LIVE -> DEGRADED -> RECOVERY -> LIVE or STOPPED. Production cannot enter LIVE until trusted assets, rights, policy, output profile and release checks pass. Derived severe-weather labels additionally require historical calibration; otherwise use approved attributed factual reports and official advisories. On source outage preserve last approved only until expiry then clearly labeled fallback. Renderer crash triggers independent continuity producer using approved prebuilt slate and silence/authorized bed. Encoder crash reconnect with new epoch. Transmitter failure does not stop newsroom; discard old media. Invalid output signal cannot be sent indefinitely: fallback if validated, else stop. Emergency stop revokes transmission authority and prevents automatic restart until operator reset. On crash recover no earlier stale scene; recompile at current block phase. Restart budgets prevent loops. Systemd isolation and Nix deployment remain governed by 06-deployment-security.md.

| Gate | Evidence / project acceptance target |
|---|---|
| Format | ffprobe confirms dimensions, CFR, SAR, codec/profile, pixel format and color tags; decode verifies correct range and BT.709 test ramp, not tags alone |
| Signal | Calibrated test patterns and independent waveform/gamut checks against R103; no unintended clipping |
| Audio | BS.1770-compatible meter on PCM and decoded AAC; -23 master/-18 stream targets, peak <= -2 dBTP distribution, silence exempt from integrated loudness target |
| Sync | Flash/click fixture at start/end and across transitions; proposed absolute A/V offset <= one frame (33.3ms) and no cumulative drift over 72h |
| GOP and rate | Inspect packet/frame timestamps and IDR cadence; CBR/VBV buffer behavior independently measured over rolling windows; Twitch test ingest |
| Readability | Human review encoded 1080/720/480/360p on phone and TV; no cropped titles or obscured captions; verify flash safety, color-independent warning labels |
| Continuity | 72h soak including 47h reconnect; fault inject source, renderer, audio, disk and transmission outages; record dropped frames and recovery time |
| Security | Enforce asset hash, license and approval, no network in production stages, bounded buffers, malformed snapshot rejection, secret isolation, TLS destination validation, emergency stop |
| Editorial | Scope, freshness, evidence, no media-driven severity, correction and uncertainty display; no uncalibrated severe warnings |
| Legal | Jurisdiction review, rights clearance, Twitch policy and accessibility review before public launch |

No numerical acceptance threshold above is claimed as a regulatory requirement except where explicitly sourced; this is a project profile to test. No production conformance is claimed from the reference compiler.

## Implementation sequence

See 07-delivery.md for the single milestone plan. Historical reference code is not a production scheduler or evidence validator.

## Sources

- ITU-R BT.709-6: https://www.itu.int/rec/R-REC-BT.709/en
- ITU-R BS.1770-5: https://www.itu.int/rec/R-REC-BS.1770/en
- EBU R128: https://tech.ebu.ch/publications/r128/
- EBU R128 S2: https://tech.ebu.ch/publications/r128s2
- EBU R103: https://tech.ebu.ch/publications/r103
- Twitch broadcasting guidelines: https://help.twitch.tv/s/article/broadcasting-guidelines
- Twitch secure ingest endpoint reference: https://dev.twitch.tv/docs/video-broadcast/reference/ingest
- GStreamer clock and synchronization design: https://gstreamer.freedesktop.org/documentation/application-development/advanced/clocks.html

## Programming clock and flavors

Use six ten-minute blocks per hour; the following template repeats starting at minutes 00, 10, 20, 30, 40 and 50. Security on the 8s starts exactly at :08/:18/:28/:38/:48/:58. All durations include transitions. Each 90-second briefing ends 30 seconds before the next block. `production/flavors.json` is the authoritative proposed clock; the table below is its readable projection. Each slot has a same-duration fallback; no missing data shortens a block. Durations are design choices, not historical timing claims.

| Offset | Duration | Product |
|---|---:|---|
| 00:00 | 8 s | Station ID |
| 00:08 | 52 s | Current conditions |
| 01:00 | 60 s | Internet radar |
| 02:00 | 60 s | Vulnerability board |
| 03:00 | 60 s | Patch outlook |
| 04:00 | 60 s | Consumer advisory |
| 05:00 | 90 s | News desk |
| 06:30 | 60 s | Rotating feature (media outlook / trends / regional conditions / education / strategic outlook) |
| 07:30 | 30 s | Up next |
| 08:00 | 90 s | Security on the 8s |
| 09:30 | 30 s | Station continuity / evergreen tip |

Briefing sub-flavor: 5 s intro, 20 s current conditions, 25 s vulnerability/advisory, 25 s defensive action, 15 s recap. For empty lists substitute explicit source-status or evergreen guidance; do not loop invented news. Preemption: approved urgent notices may update the dedicated alert layer immediately at a frame boundary; full bulletin takes the next eligible boundary, max 30 s before returning to clock, and must not cross a fixed anchor unless a separately approved override is set. On recovery calculate the current slot from UTC schedule epoch; skip expired cues; do not replay the entire block. Monotonic clock drives animation, wall-clock UTC drives anchors; resynchronize at a boundary after clock steps. At 30 fps every second is 30 frames; use integer frame counts and audio sample timestamps, not repeated sleep calls.

## Graphics composition and layout

Compose directly at 1920×1080 in 16:9. Use a flexible set of fixed HD scene layouts, with full-width content or an optional sidebar; no mandatory 4:3 master or pillarboxing. Title-safe inset 5% (96 px horizontal, 54 px vertical). Initial typography targets: main headline 72 px, primary condition 60 px, secondary 48 px, body 42 px, ticker 36 px, metadata 30 px; verify actual encoded output at 1080/720/480/360p and paginate rather than shrink indefinitely.

| z | Layer | Lifetime |
|---:|---|---|
| 0 | Background gradient / approved loop | Theme |
| 10 | Panel chrome and decorative texture | Template |
| 20 | Map, chart, table, or headline content | Scene |
| 30 | Icons, legend and local labels | Scene |
| 40 | Scene title and provenance | Scene |
| 50 | Sidebar summary and next-up | Block |
| 60 | Station bug and clock | Persistent |
| 70 | LDL ticker | Persistent |
| 75 | Caption band | Speech / approved textual equivalent |
| 80 | Alert/correction strip | Policy controlled |
| 90 | Full-screen approved bulletin | Exceptional; replaces routine content |

Clock, ticker and station bug do not reset at every transition. Use separate layer timelines. All transition definitions are trusted local code or bounded declarative data (cut and opaque wipe (other motion types require a reviewed contract)); no external scripts. Bind data at cue preparation; swap whole snapshots at safe boundaries. Allow only specific live fields (clock, ticker, alert) to change mid-scene. Preserve text contrast, avoid flashing, and provide reduced-motion theme. Text shaping, glyph fallback, Unicode direction handling, line breaking and fixed minimum type sizes need explicit tests. Paginate rather than shrink indefinitely; keep source and action visible. Charts use explicit axes, units, missing gaps and source windows; maps use offline geometry and legends. Radar animation replays time-binned observations, with UTC timestamps, not decorative fake attacks.

### Selected rendering implementation

Use tiny-skia 0.11.4 `Pixmap::new(1920,1080)`, `fill_rect`, `draw_pixmap`, local `LinearGradient` and clip masks. Cache static background/chrome and glyph rasters; draw only dirty dynamic regions (clock 1Hz, ticker each frame, scene transition over 15 frames). Opaque premultiplied RGBA8 output, row stride 7680, 8,294,400 bytes. Use fontdue 0.9.3 `Font::from_bytes`, `rasterize`/metrics and layout advances; use approved font bytes from asset manifest. Reject unsupported glyphs and text that cannot fit; never ask an external font service. Development font approval is distinct from final historical typography. At scene start measure actual text in pixels using roles and wrap by whole words. Use no font substitution from the OS at runtime. Integer nearest-neighbor bitmap sprite scaling; no AI assets. Palette, safe areas, font sizes and exact rectangles live in layouts.json.

`production/layouts.json` is the canonical geometry, palette, 11 layer definitions, semantic icon bindings and all 17 product recipes. `tools/presentation_reference.py` compiles a typed product plus its immutable publication into page-specific drawing nodes sorted by z. Nodes carry rectangles, clip, lifetime, role and claim IDs; sprites carry manifest ID, SHA-256 and integer scale. The development symbols are the existing Mosaic assets, not final weather illustrations. The condition and outlook axes select separate semantic styles; a watch cannot use the observed-severe graphic. For assessment, show current conditions and outlook on separate pages, then applicable preparedness and strategic statements. Vulnerability/patch detail groups preserve separate fact types. Chart pages use measured time points, units and missing gaps; map products use an attributed text fallback until licensed geometry exists. The feature router covers media, trends, regional, education and strategic. Credits are limited to two source/date lines; split or defer rather than omit required attribution. The 15-frame wipe swaps facts and credits together at midpoint, with no speech in transition; corrections cut. Clock, ticker and music timelines persist. Reserved optional sidebar and alert overlays have explicit z and clipping but are not rendered by the offline reference. All layouts require actual glyph-fit, visual review and encoded readability testing before approval.

The briefing is a fixed 5/20/25/25/15-second sequence: intro, current conditions, vulnerability/advisory, action, recap. Each phase has an explicit local fallback. Other products allocate whole reading groups across their assigned frames; overflow claim IDs are deferred for rotation. `fixtures/expected/full-production-plans.json` demonstrates all 17 families; `layered-rundown.json` preserves the 600-second programming clock. The draw plans are not raster frames. Actual runtime must validate geometry and text, derive per-frame motion, composite the pixels and synchronize measured narration. No external scripts or asset paths.

### Frame/audio transport and GStreamer integration

Select GStreamer Rust 0.24.2 with gstreamer-app 0.24.2, system GStreamer plugins from locked nixpkgs. Exact plugin property/caps contract is `production/media-pipeline.json`. Start with offline appsrc to filesink; then VA hardware path and separately isolated transmitter. Build elements via `gst::ElementFactory::make`, set reviewed properties before PLAYING, check all links and negotiated caps, use `gst_app::AppSrc::push_buffer`, set PTS and duration explicitly. Do not construct pipeline strings from source content. CPU fallback x264 is test-only until benchmark and approval. Do not choose alternate encoders automatically. Verify H.264 actual IDR cadence, color conversion, peak/loudness and bitrate independently; caps alone are not proof.

Initial frame transport: Unix stream socket with a fixed 32-byte header (magic `PWV1`/`PWA1`, u32 big-endian payload length, u64 epoch, u64 first frame/sample index, u32 count, u32 reserved=0). Video count=1, payload exactly 8,294,400 bytes opaque RGBA8. Audio count=480 sample frames, payload exactly 3840 bytes stereo interleaved F32LE. Reject incorrect sizes or nonmonotonic indices; no source paths. Socket queues bounded in producer/consumer (3 video frames, 20 PCM blocks). A single writer per socket. Use bounded copy transport first; migrate to reviewed shared memory only after measured bandwidth failure, preserving header/timing contract. Encoder owns stream mux; transmitter gets fresh FLV header/config + ordered tags, bounded by 2 seconds and 2 MiB; on overflow close epoch and request fresh IDR/session, no stale replay. Only transmitter sees stream key. For reconnect rebuild FLV mux and encoder epoch without resetting program clock. Receiver rejects incomplete FLV tag framing; transmitter has no database/artwork access. GStreamer bus ERROR/EOS triggers continuity or stop; no implicit downgrade to RTMP. Exact host TLS behavior must pass mock endpoint and certificate tests before live output.

## Product binding and admission

Visual appearance is governed by [05 Assets and audio](05-assets-audio.md) and its [product-specific visual reference map](references/visual/README.md). References are not runtime assets or golden test frames.

`production/products.json` is the sole catalog of all 17 families, views, template IDs, payload types, provisional icons and fallback. `production/flavors.json` owns slot offsets. Strategic outlook is a mode of the rotating feature, not a new slot. Rank eligible records by urgency within scope, latest material revision, least recently aired and stable ID; routine cooldown initially 20 min. Deduplicate canonical event IDs; news attention may influence news rotation only. Reject expired, unsupported or unlicensed claims before compilation. Default fallbacks in the catalog: continuity (local station), source-status (explicit missing/unknown), evergreen (approved attributed safety guidance or local continuity). Credit IDs and publication revision are mandatory for sourced facts. Any missing required approved asset uses prevalidated local text-only continuity; acquired Mosaic art is development-only until approved.

The page contract is `contracts/product-page.schema.json`; `production/layouts.json` defines native geometry, modes, per-template fields, historical reference IDs and fallback. SceneCue includes the schema-valid page, stable cue ID, product/template revision, publication ID/revision, frame start/duration, transition, audio cue IDs, evidence/credit references, expiry and fallback. The page carries only local trusted labels or approved claim IDs; scene binder resolves claims against the exact publication revision and refuses missing/expired/corrected claims. No independently invented text. Audio, captions and visuals share that publication revision. Corrected or expired cues may not be replayed. Narration admission requires measured PCM duration within assigned interval, approval and valid evidence. Master clock never waits for TTS.
