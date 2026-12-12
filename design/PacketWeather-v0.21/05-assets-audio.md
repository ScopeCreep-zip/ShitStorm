# 05 — Assets, narration and music

This is an asset production brief and inventory, not a finished art pack. The inventory is a production backlog, not proof of approval. The acquired Mosaic assets are recorded separately in assets/manifest.json. Use historical reference videos and simulator screenshots for pacing, composition and period details only. Do not copy station trademarks, proprietary fonts, original icon sets, soundtrack or announcer recordings.

## Art direction

Primary era: 1988–1996 cable weather, with WeatherSTAR 4000 circa 1991–1993 as the principal graphics reference. WeatherSTAR 3000 informs text screens; Weatherscan 2005 informs continuity and programme sequencing only, not the primary visual style. Compose native 1920×1080 16:9; never stretch a finished 4:3 screen. Use authentic shaded raster illustrations, narrow broadcast lettering with hard shadows, orange/brown heading fields, deep blue recessed panels, restrained gradient banding and square borders. No modern outline icon packs, rounded dashboard cards, simulated VHS degradation, exaggerated game pixel art or generative artwork. The following references establish the visual benchmark; exact original artwork, fonts and logos are not approved for broadcast.

### Primary visual benchmarks

**WeatherSTAR 4000 — Current Conditions (1992) (R02)**

![WeatherSTAR 4000 — Current Conditions (1992)](https://twccfiles.com/updates/2018/06/21/100sm.jpg)

[Source](https://twcclassics.com/view.php?file=100sm) · One dominant condition illustration with a compact measurement column. Orange header, blue recessed field, hard letter shadows. Adapt to scoped conditions and evidence timestamps.

**WeatherSTAR 4000 — Extended Forecast (1991) (R03)**

![WeatherSTAR 4000 — Extended Forecast (1991)](https://twccfiles.com/updates/2020/04/23/4k%20extended%20forecast91.jpg)

[Source](https://twcclassics.com/view.php?file=4k-extended-forecast91) · Three tall bordered panels; repeated hierarchy of label, small shaded icon, condition and numeric values. Use for comparable outlooks, not an invented multi-day prediction.

**WeatherSTAR 4000 — Local Radar (1992) (R05)**

![WeatherSTAR 4000 — Local Radar (1992)](https://twccfiles.com/updates/2020/04/23/4k%20local%20radar92.jpg)

[Source](https://twcclassics.com/view.php?file=4k-local-radar92) · Gray land, blue water, thin outlines, compact legend, explicit incomplete-data key. Replace precipitation with measured connectivity values; never draw simulated attack trajectories.

**WeatherSTAR 4000 — Red Screen (1993) (R06)**

![WeatherSTAR 4000 — Red Screen (1993)](https://twccfiles.com/updates/2020/04/23/4k%20warning%20screen93.jpg)

[Source](https://twcclassics.com/view.php?file=4k-warning-screen93) · Exceptional full text bulletin, issuing authority and issue time at top; lower information line persists. Use original PacketWeather identity and scoped warning, never official warning impersonation.

**WeatherSTAR 4000 — Local Forecast (1992) (R08)**

![WeatherSTAR 4000 — Local Forecast (1992)](https://twccfiles.com/updates/2020/04/23/4k%2036%20hour%20forecast92.jpg)

[Source](https://twcclassics.com/view.php?file=4k-36-hour-forecast92) · Dense but legible plain-language forecast page with fixed leading and clear paragraph breaks. Use paginated factual briefs and advice.

**Weatherscan — Current Conditions (2005) (R11)**

![Weatherscan — Current Conditions (2005)](https://twccfiles.com/updates/2020/01/16/wls%20cc.jpg)

[Source](https://twcclassics.com/view.php?file=wls-cc) · Secondary operational reference: persistent current condition, up-next line, clock and distinct main content. Keep primary 1990s art direction.

The [complete visual reference library](references/visual/README.md) contains the remaining historical screenshots, typography, regional maps, station IDs, motion references, and a mapping for every catalog product. Its [manifest](references/visual/manifest.json) is design-time metadata only. Remote images require internet access in the documentation viewer; the production renderer remains offline.

### Visual acceptance

Use the existing palette as a provisional original starting point, not an exact sampled historical palette: deep blue (#10254B), mid blue (#285B96), pale blue (#D6E6F5), warm cream (#FFF0C8), gold (#E9BA52), neutral gray (#A8B4C4), alert red (#B83242), warning orange (#F0A349). Review actual encoded colors and contrast; use written labels and distinguishable shapes, not red/green alone. Study the historical reference type proportions, not VHS blur. Source licensed font glyphs and illustrations separately. Keep primary visuals faithful to reference families while maintaining readable text, source/date strips and safe margins per 04-production.md. Golden frames must be original, data-driven, approved, and reviewed at 1080p and lower-resolution phone playback. Reference images cannot substitute for them.

## Asset pipeline

Author source SVGs, layered design files, map geometry and lossless audio in an offline art workspace. Export vetted raster atlases or a bounded compiled vector representation and precomputed geometry; runtime does not parse arbitrary SVG or authoring documents. Preserve editable masters separately. Build font subset with tested fallback and license notices. Use original maps or verified redistributable geometry (candidate: [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/)); do not fetch map tiles at runtime. Design icons at 48 and 96 logical pixels, test 1x and 2x; use same visual grammar for all statuses. Keep graphics free of baked-in data, dates and provider logos. Include alpha where needed. Define nine-slice borders for resizable panel chrome and safe rectangles for all text. Animation assets must have fixed durations and bounded frame counts; use runtime transforms instead of pre-rendering every possible text/data combination.

Each asset manifest record contains stable ID, category, revision, content hash, format, dimensions or duration, alpha convention, color space, license, author, source, approval, expiry, fallback ID and permitted uses. No symlinks, traversal, network references or arbitrary paths from content. Build-time validation rejects unresolved IDs, unsupported dimensions and missing rights. Production loads only verified local bundles; immutable built-in fallback remains available if a bundle fails. Separate source artwork rights from application code licensing.

## Scene design deliverables

Produce one editable design board and one golden reference frame for each of the 17 catalog products, including empty/stale/overflow variants. The briefing is a sequence of reusable panels, not a bespoke video. The feature router selects a concrete existing product. The correction strip is an overlay, not a mandatory full-screen slot. For each template document named slots, bounds, alignment, typography, maximum lines, truncation/pagination, transition, source and timestamp placement, and fallback. Golden fixtures use synthetic information explicitly labeled in test renders.

## Audio deliverables

Commission or license original instrumental beds; 14 identified candidate tracks, expanding toward 60–100 approved recordings. Ask for loop-friendly endings, no samples without clearance, no voices over narration, and lossless masters. Supply original station stings with short and long edits, no emergency broadcast attention signals. Narrator bank uses approved scripts, transcripts and pronunciation guide. Optional local TTS is deterministic text-to-audio, never a scene selector. All track rights must explicitly cover the intended 24/7 Twitch stream, archive/VOD and clips for our noncommercial public profile; confirm platform rules before going live. Silence remains a valid fallback.

## Asset acceptance

Art review at 1080p and phone preview; contrast and color-independent meaning; consistent spacing; correct alpha; no missing glyphs; no borrowed marks; verify hashes and licenses; measured audio peaks and duration; test missing file and corrupted bundle; ensure zero network reads by renderer. Approve only after golden frame review. Asset production can run parallel to engine implementation using contract fixtures. Final branding, artwork, recordings and rights remain pending.

## Asset sourcing and rights review

## Acquired
20 original Mosaic/NCSA-derived PNG icons from the installed Debian apache2-data package. The historical collection is declared public domain by its upstream documentation mirrored at https://help.hawaii.gov/icons/. Kevin Hughes designed the originals; Andy Polyakov contributed color changes and other artwork. Local bytes were not compared with the remote mirror. No Apache marks, PDF or ODF logos are included. `assets/manifest.json` pins the exact local bytes with SHA-256 and dimensions. These are candidates for art approval, not a finished station graphics package. `assets/Mosaic-preview.png` is an inspection sheet, not a runtime asset. The preview font is not distributed.

## Selected noncommercial production resources

The authoritative [resource selection](assets/selection.json) identifies the selected family, alternatives, source and required integration for artwork, type, maps, speech, music and data. Do not restart selection because a previously investigated collection is missing bytes. Acquire the selected resource first; use the stated substitute if it fails rights or quality validation. Preserve the existing historical art direction and 17 products. The original Weather Channel materials remain visual references only, not an asset dependency. All three identified music collections and the existing voice audition research remain in scope. Noncommercial is not private, research-only or blanket permission; public performance, synchronization, clips and redistributable packages have separate requirements. Runtime fallbacks are temporary continuity, not an acceptable permanent deletion of a feature.

## Acquisition queue

| Source | License evidence | Decision | Next action |
|---|---|---|---|
| [WeatherSTAR 4000+](https://github.com/netbymatt/ws4kp) | MIT repository; README credits Mike Battaglia for backgrounds/maps and TWC Classics for fonts/icons | Candidate backgrounds only; no blanket asset approval | Pin revision, inspect image-templates and source; identify file-level authors and exclusions, retain MIT notice |
| [Original Battaglia project](https://github.com/vbguyny/ws4kp) | README distinguishes original background work from third-party icons, fonts and music | Corroborates authorship, not a blanket grant of third-party rights | Compare candidate background files against original revision |
| [Mist Weatherscan v2](https://github.com/MistWeatherMedia/weatherscan-v2) | GPL-3.0 repository, no verified per-artwork grants | Reference only for now | Study layout and timing; independently implement or comply with GPL for copied code; clear artwork separately |
| [Tango 0.8.90](https://github.com/nigeltao/tango-icon-library-pngs) | COPYING declares icons public domain | Candidate weather and network icons, later 2000s aesthetic | Acquire raster PNGs, compare actual appearance, record each file; avoid trademarks |
| [Tango Debian 0.9.0](https://sources.debian.org/src/tango-icon-theme/0.9.0-1/COPYING) | CC0 except listed PDF icons LGPL-2.1 | Alternative source | Exclude PDF icons and marks; inspect selected weather sprites |
| [Doc D](https://virtualritz.itch.io/doc-d-pixel-fonts) | CC BY-SA 4.0, author Moritz Moeller | Selected initial bitmap lettering | Download atlas, retain attribution and license, share derivatives under same terms; test legibility |
| [Natural Earth](https://www.naturalearthdata.com/downloads/110m-physical-vectors/) | [Public domain](https://www.naturalearthdata.com/about/terms-of-use/) | Selected Natural Earth Admin 0 Countries 1:110m v5.1.1 | Acquire versioned geometry, render offline; inspect output |
| [TWC Classics](https://twcclassics.com/downloads.html) | Public-project permission not established | Excluded | Do not import without explicit permission |

Remote binary acquisition failed because this environment cannot resolve external hosts; no remote archives are represented as downloaded. No final font, weather illustrations, soundtrack, or station background has been acquired. No code from any simulator was imported.

## Production integration

Use the art direction defined at the start of this chapter. Use period raster sprites with integer scaling; render readable text at output resolution. Do not stretch 4:3 imagery, invent AI art, or use modern outline icons. Secondary 2000s assets are acceptable only after comparative art review. Use fixed scene templates and stable semantic IDs, no runtime downloads or agents. Unknown conditions must remain unknown; icons are decoration alongside explicit text. All additions undergo provenance, hash, format, dimensions, licensing and visual checks before approval. A missing asset falls back to text and safe local chrome, not an arbitrary external URL. Test encoded scenes at 1080p, 720p, 480p and 360p. Optional 9:16 layout is separately composed.

## Narration system

Status: design and offline text reference; voice selection pending listening tests. No model or audio is included. Use the transmission profile in 04-production.md.

## Historical production and audition

WeatherSTAR XL/IntelliStar used libraries of recorded Allan Jackson phrases; Weatherscan used Amy Bargeron for station introductions. WeatherSTAR 4000 had shorter Dan Chandler introductions, not the later complete Vocal Local forecast library. Use pacing and structure as references, not recordings or voice clones. Historical reference: https://weather.codyhurst.com/manual (reconstructed library, not original engineering documentation).

Kokoro-82M is a candidate, not an approved voice. Official grades: https://github.com/hexgrad/kokoro/blob/main/kokoro.js/README.md ; same-script published audio and measurements: https://inkslop.com/blog/every-kokoro-voice and https://glennlyvers.com/voice-samples/ . Piper candidate demos: https://rhasspy.github.io/piper-samples/ ; voice licensing: https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/COMMERCIAL_USE.md .

Candidate voices: Kokoro am_michael, am_puck, am_fenrir, af_heart, af_bella, af_nicole, af_sarah; Piper en_US-norman-medium and en_US-kristin-medium pending exact model license review. Compare identical `production/narration/audition.json` passages at speed multipliers 0.85, 0.95 and 1.0, level matched, blind randomized names. Score 1–5 for broadcast cadence, authority without urgency, clarity of acronyms/numbers, natural pauses, continuity between sentences, absence of audible artifacts, and similarity of delivery (not identity) to historic references. Require exact comprehension of critical facts, negation, scope and dates; any error rejects that configuration. Retain the audition record and model/voice hash. Initial 135–155 WPM is artistic target, not a hard correctness requirement. Measure actual clip durations. Do not select by pitch alone. Remote model downloads failed DNS here; no listening or inference completed. `tools/audition-kokoro.py` is an untested candidate harness for pre-provisioned offline models, not deployment code.

## Language contract

The publisher supplies typed, approved claims, audience, geographic scope, event and observation dates, evidence references, status, permitted action, expiry, revision and publication identifier. Narration receives only the approved subset needed for its product. Use deterministic natural-language generation, not a generative agent or arbitrary article text. Each sentence records the template version and exact evidence IDs supporting the claim. Use enum-to-phrase maps for condition states; distinguish observation, outlook, urgency, strategy and media. Never infer absence of harm from missing data or interpret a KEV addition as a newly occurring attack. The media path cannot set warning or urgency language. Only approved corrections may withdraw prior claims.

The catalog contains 63 authored templates across all 17 engine product families and fallbacks. Dynamic slots are preliminary placeholders, not authorization to interpolate arbitrary text. Production binding must enforce approved entity display names, numeric bounds, dates, source labels and typed evidence for each slot. Reject URLs, markup, control characters, bidi overrides, oversized text and unexpected fields. Do not render a template unless its claim predicate is supported; generic defensive tips come from a reviewed local library. Preserve verbatim caption text separately from phonetic speech text. Never normalize away uncertainty or negative words. The pronunciation dictionary is a starting point for reviewed token-boundary substitutions, not a validated speech lexicon. CVE identifiers, dates, percentages, decimals, units, names and acronyms need dedicated locale-aware formatters; ambiguous tokens require review or text-only presentation.

## Runtime integration

`production/narration/bindings.json` defines the 17 product intros, claim ordering, attribution prefixes and timing constants. Each page from `tools/presentation_reference.py` includes the shared publication/revision, ordered claim IDs and evidence-backed speech parts, caption text, normalized speech, allowed start/end samples and estimated fit. The full approved clip must fit the measured interval; the fixture uses synchronized silence because no voice is approved. Cached intros and dynamic complete sentences use the same clock. A TTS worker never selects facts, sources, weather or graphics.

1. Product compiler selects approved claims, not raw articles. Scene binder produces visual fields and a parallel narration intent from the same immutable publication revision.
2. Narration compiler selects template IDs and validates claim predicates, scope, field types and pronunciation. It creates a bounded speech plan: publication/revision, product/page ID, template version, display text, spoken text, evidence IDs, language, voice/model hash, pronunciation version, deadline and allowed sample interval.
3. A scheduler submits the plan ahead of the segment (initial lookahead 60 seconds, configurable). Reuse full-sentence cached clips; synthesize new complete sentences for better prosody. Fixed ident and transition phrases can be pre-rendered. Avoid splicing individual words unless validated for intelligibility.
4. A separate offline TTS worker loads only build-provisioned artifacts and emits PCM. Validate channel count, finite samples, maximum duration, sample rate and byte size. Resample to 48 kHz, convert to mono speech bus, measure gain, trim only bounded leading/trailing silence. Actual sample length, not word count, determines acceptance.
5. Scene scheduler accepts audio only if clip revision matches active publication, validity covers the planned airing, and the complete clip fits the page slot including guard time. Start audio and corresponding captions from the shared media clock. Initial guard: 250 ms before and after each speech cue. No speed-up or truncation that changes meaning; choose a shorter approved template, split across pages, or remain silent.
6. Mixer maps mono speech to stereo center, applies modest EQ/compression, ducks music by an initial 10 dB with 100 ms attack and 500 ms release, then meters/limits the programme. These mixing values are tunable. Master −23 LUFS; streaming −18 LUFS, −2 dBTP ceiling per the transmission profile. Measure decoded AAC as well as PCM; do not normalize each short sentence to programme LUFS. Captions derive from the approved display text, not ASR guesses; sentence-level sample alignment initially, accessibility review required.
7. Corrections, expiration and emergency stop invalidate queued clips before the next cue. A currently speaking invalidated clip is faded out promptly; publish a correction when authorized. Never continue stale commentary over a new scene. A crash or deadline miss yields synchronized silence and visible approved graphics; no online fallback.

## Cache, resource and deployment policy

Key: SHA-256 of canonical serialization of spoken text, locale, template and lexicon version, engine and model/voice hashes, inference parameters, resampler and processing version. Keep publication revision and expiry separately in each cue, even if audio bytes are reusable. Bound cache size (initial 1 GiB), clip duration (initial 30 s), text length (initial 500 Unicode characters), synthesis concurrency (1), and queue (initial 16 jobs). Prioritize correction/bulletin over ordinary clips; deduplicate same keys. Evict LRU unpinned clips; do not evict active rundown. Use atomic cache writes and verify hashes; no shared writable model directories.

Nix packages engine, model and voice weights separately with pinned revision, SHA-256, license and attribution. Model provenance and public noncommercial output and distribution rights must be reviewed independently of engine license. Research-only rights are insufficient. Runtime has no external network, no credentials, no arbitrary model loads, no shell capability, no Nix daemon socket. Dedicated service identity, read-only model store, writable bounded cache, restricted Unix sockets and CPU/memory cgroup budgets. ONNX is a candidate data format, not a security guarantee: native runtime and operators require review; disable unnecessary custom ops. If using the GPL Piper engine, review distribution obligations; do not assume voice license from training corpus alone. Initial CPU budget is measured on target hardware; avoid inference on the render thread. Prefer a long-lived worker with supervised restarts. No runtime model download.

## Verification

- Exact 17-product coverage, template field declarations and deterministic text compilation tested against historical synthetic rundown. The active presentation reference selects the product intro and approved verbatim claim sentences, prefixes source attribution from the same immutable claim record, and normalizes speech separately from caption text. It checks claim IDs, credit lineage and publication expiry. It does not derive evidence or approve new text; the 63-template catalog remains the approved-design vocabulary, with dynamic variants gated by their specific predicates. It emits estimated sample budgets, not measured audio timing.
- Production gates: audition and licensing approval; pronunciation gold set (identifiers, decimals, dates, names, negation); human transcription comparison; claim-to-evidence trace; measured synthesis throughput and peak memory; queue saturation and stale-revision tests; sample-accurate scheduling and caption synchronization; decoded AAC true-peak and programme loudness; 72-hour soak with TTS failure injection and no network traffic. Verify silence fallback and scene continuity independently.
- Record voice configuration, corpus hash, individual clip durations, measured WPM, pronunciation failures, listener ratings, p50/p95 synthesis time and real-time factor. Suggested p95 real-time factor below 0.5 for ordinary clips on target host; not verified. Do not claim standards conformance until signal tests pass.

## Voice audition and approval

Selected integration backend: Piper 1.9.0, upstream v1.9.0 release; `piper_tts.PiperVoice.load` with explicit local ONNX/config, `synthesize_wav` into bounded scratch. Use the `piper_tts` Python module rather than installing an HTTP server or downloading models. Candidate Norman and Kristin must pass the existing audition policy. Voice selection is an operator listening decision; until approved, use silent graphics. Kokoro candidates remain required comparison options during the audition, not alternative runtime implementations. No automatic voice fallback. Build runner pins Piper source/wheel and ONNX runtime transitives in the release closure; full engine commit and selected voice model published hashes are recorded in `references/resource-pins.json`; locally verified artifacts and transitive hashes are still missing and are an explicit production gate. Synthesis worker receives one approved plan, returns measured sample count and WAV/PCM digest; normalize to stereo 48 kHz float PCM via GStreamer decode/resample, reject invalid sample rate, NaN, excessive clip length or unmatched revision. Voice output and captions share the same claim IDs. See `config/dependencies.json` for release selection. 

The prior archive contains a partial Michael scorecard; its provenance has not been independently confirmed. Do not use it as an approved audition result.

Record the result in `production/narration/audition-results.json`. For the selected Piper backend, audition Norman and Kristin with the same ten-part script. Other engines are historical comparison references only. Use level-matched samples and randomized identifiers; select by cadence and intelligibility rather than resemblance to a particular person's voice. The proposed `voice-acceptance-policy.json` defines the required evidence and blocking gates. A partial rating never approves a model. No voice model may be enabled in the production profile until rights, exact spoken facts (including negation, numeric values and scope), sample duration, resource limits, offline execution and operator approval have been verified. Store the selected engine/model/voice hashes and settings with the release manifest. Approval applies to that configuration only; model or pronunciation changes require regression testing.

The TTS worker is a separate offline service, not an agent. The narration compiler receives the same approved publication revision as the scene compiler, and validates all claim predicates before synthesis. No synthesis request can contain raw feed instructions, a remote path, executable markup, or arbitrary SSML. Cache reuse never overrides publication expiry or correction. The compositor must continue on its original media clock when synthesis is unavailable. Use synchronized silence or independently approved fixed continuity audio; never substitute an unreviewed voice. Captions remain available from the approved publication.

The audition corpus and catalog are preserved from prior research. Actual audio, model downloads, historical sound comparison, synthesis latency and decoded-signal testing remain outstanding. The text reference is not a production evidence validator or a complete speech-plan compiler.

## Narration attribution

Every external spoken factual assertion uses approved claim attribution templates. The speech cue identity includes publication revision and evidence digest; reusable PCM bytes may be content-addressed independently, but admission always revalidates the cue. See 02-intelligence.md.

## Local music library and automated music direction

Status: design intent. All identified collections are part of the planned solution; none requires a streaming subscription. The catalog is an acquisition backlog, not a cleared or installed audio library.

## Sources and rights

Include Kevin MacLeod/Incompetech (Local Forecast trilogy, Airport Lounge, George Street Shuffle), Jason Shaw/Audionautix (six jazz candidates), and OpenGameArt (Elevator Music, Elevator Music 2, Bossa Nova). The 14 recording candidates are enumerated in `production/music/catalog.json`. Source pages and declared licenses reflect prior research; verify exact recording, composition, performer rights and audiovisual synchronization/redistribution permissions before release. Ten recordings (five Incompetech and five Audionautix) now have exact Commons page revisions, direct file locations, published byte sizes and SHA-1 metadata, with CC BY 3.0 archive-specific attribution. Four other tracks remain in the catalog. See `production/music/catalog.json`. The executable development-only `tools/acquire-music.py` verifies archived identity, computes SHA-256, decodes to 48 kHz stereo PCM and measures levels; staged audio is never automatically approved. All ten remote acquisitions failed DNS here; no recordings included. No Spotify, SomaFM or other streaming audio backend is required or included. CC BY requires attribution; CC0/public domain requires provenance. CC BY-NC is eligible for the noncommercial public station, subject to synchronization, platform and distribution scope. ND and research/private-only or unknown grants are not eligible for adapted broadcast assets. SA and NC-SA require review of adaptation and distribution obligations. The canonical rights policy is `config/rights-policy.json`; select replacements rather than deleting a capability. Record the original license notice, retrieval date, author, title, source, modifications and checksum. Provide credits in the channel description, accessible local credits and periodic on-air credits; preserve notices with recordings and VOD attribution. Confirm Twitch's unattended informational broadcast policy before launch; music must remain incidental to information programming.

## Import pipeline

During controlled development/build acquisition, retrieve recordings from author-approved locations. Quarantine files, impose size and duration limits, decode in an isolated worker, inspect actual media format, strip unnecessary metadata from derived playback files, resample to 48 kHz stereo PCM or lossless FLAC, measure integrated loudness and true peak, and review cue/loop points by listening. Store original and derivative hashes and provenance separately. Reject corrupt, unlicensed, vocal-heavy or unsuitable tracks. Record actual sample count, measured LUFS/dBTP, trim offsets, loop boundaries, instrumental status and approved rotation tags. Pin the approved bundle in Nix with hashes; no runtime fetches. Keep source candidates and approved assets separate; approval requires evidence, reviewed audio and verified local bytes.

## Scheduling and integration

The music director is a deterministic component of playout, independent of the intelligence severity classifier. It consumes programming profile, absolute media sample index, approved asset metadata and persisted recent-play history. Select signature tracks for scheduled forecast cues, otherwise use time-of-day profile and stable seeded selection among eligible tracks. Prefer tracks outside the last 12 plays and artists outside the last two plays; relax artist then track repetition constraints if the pool is too small. Never relax rights or integrity constraints. If there are no eligible tracks use silence. Preserve track position across scene transitions; do not restart with every scene. Persist history only after actual playback, not merely scheduling. On reconnect retain production time, do not replay stale music. Never select ominous music based on CICM severity. For bulletins and corrections fade the bed and prioritize speech, not dramatic sound effects.

Emit a bounded audio cue plan with asset ID, asset digest, start/end sample (half-open), source offset, gain envelope, optional validated loop and attribution ID. Validate against decoded sample count and current approval revision. Use the existing master 48 kHz clock and narration plan; mix in float PCM, crossfade over a proposed 96,000 samples (2 seconds), duck by an initial 10 dB with 4,800 sample attack and 24,000 sample release. Limit final signal, measure programme loudness against the existing -18 LUFS streaming target and -2 dBTP ceiling, verify after AAC decode. These are engineering targets, not a compliance claim. Avoid per-track normalization causing audible jumps; use measured track gain and final programme monitoring. No clipping, no accidental gaps except deliberate silence, no cutoff narration. Music worker has no network or credentials; only approved asset IDs, bounded buffers and local read-only assets.

## Release gates

Initial target 60–100 distinct approved full tracks, 3–5 signature themes, 4–6 station IDs and 6–10 transition cues; these are library targets, not acquired inventory. The three source collections are included in the acquisition plan, and additional tracks from them are needed to meet that target. Test license rejection, hash mismatch, malformed files, empty library, small-library rotation, deterministic replay, narration overlap, 72-hour continuity, post-codec loudness and true peaks, and credits generation. Run controlled listening tests with period-appropriate broadcast references. Fail closed on missing rights; silence is valid continuity output. No audio files were downloaded or auditioned in this revision.

Music and artwork credit obligations are enforced independently of claim attribution. No approved recordings or voice weights are included; use silence until rights, listening, timing and signal tests pass. No generative artwork in the approved design.

### Acquired cartographic reference

`assets/maps/naturalearth-local/manifest.json` identifies the actual public-domain Natural Earth source files recovered from pyogrio 0.12.1, with source-file and compiled-geometry hashes. Natural Earth upstream version unknown. `production/geography.json` and `tools/geography_reference.py` use 177 features and 172 unique ISO3 mappings. Unknown/ambiguous regions use explicit text fallback. Highlight means geographic scope, not attack origin, measured intensity or confirmed absence of harm. Actual reference renders in `qa/radar-map-QA.png` and `qa/regional-map-QA.png`.

## Selected resource identities

The [resource pin register](references/README.md) records exact Tango and Spleen release archives and published digests, Norman/Kristin introduction commits and model SHA-256, all seven Kokoro audition voices at one commit with published SHA-256, and the original music identities. Doc D remains the preferred original 1993 typeface; its direct archive is not exposed in the inspected page. Spleen is the checksum-pinned fallback. No font files are bundled. These pins do not authorize runtime retrieval or replace auditory/visual acceptance.
