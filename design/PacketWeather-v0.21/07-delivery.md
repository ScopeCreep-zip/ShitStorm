# 07 — Implementation, verification and operations

One milestone sequence governs development. Do not implement from historical amendment documents or synthetic Python prototypes. M0 verifies the selected direct dependencies and locks the actual closure; the selected stack and contracts in this revision remove architecture selection from implementation. Do not invent a missing provider field, asset or version. Run the offline acceptance fixture first; held integrations use documented fallbacks. All security controls start planned.

| Milestone | Implementation | Exit evidence |
|---|---|---|
| M0 — Foundations | Verify actual Qotom hardware, inspect accessible ScopeCreep interfaces, pin Nix and OWASP inventories, define process/IPC/SQL contracts, asset rights and fixtures | Hardware inventory, ADRs, threat model, schema compatibility and rights plan |
| M1 — Offline playout | Selected tiny-skia renderer and measured Qotom acceptance, 17-family catalog, clock, scene binding, local maps/charts/ticker, fallback and golden frames; offline media file | 1080p30 timed frames, 600s clock, asset/credit layout, no network, visual approval against the [reference map](references/visual/README.md) |
| M2 — Acquisition and isolation | Broker, parsers, KEV/EPSS/CVE, SQLite/outbox, observation and provenance resolver; NixOS VM isolation | Idempotence, bounded failures, denied access, source onboarding and schema fixtures |
| M3 — Newsroom and impact | Correlation, claim authority, telemetry, news and advisory adapters, independent CICM outputs, publication and correction, historical replay and export | Evidence-qualified claims, media invariance, no hindsight, calibrated gates for severe labels |
| M4 — Media and appliance | Selected GStreamer implementation, hardware encoding, narration audition and approved local music, mixer/captions, RTMPS, health supervision, Qotom benchmarks | Measured decoded signal, voice/music rights and quality, restricted transport, recovery and 72h soak |
| M5 — Production release | Signed Nix closure, full applicable controls, rights and platform review, accessibility, public ledger, controlled test stream then operator approval | Release artifacts, verification evidence and documented residual risk; no derived severe labels unless calibrated |

M1 and M2 may overlap after M0 contracts. No live feeds before source onboarding, no public transmission before release approval, no speech/music before approval. Unsupported news stays discovery-only; factual cards and continuity allow development without pretending the entire model is implemented. No runtime agent or LLM phase.

## Implementer handoff and completion rules

1. Run `python verify-design.py` and `python tools/check-contracts.py` and `python tools/check-full-system.py`; expected offline output is in `fixtures/expected/`. These are reference acceptance tests, not Rust implementation tests. Port the behavior to Rust, preserve the schemas and re-run equivalent fixtures against the production binaries.
2. Implement the typed contracts and SQL migrations, then the offline playout/graphics path. M2 parsers start with synthetic fixture inputs only. No fixture is live evidence. Implement source onboarding separately from activation. A held source is deliberately not a request for the agent to guess an endpoint.
3. Connect the compiler to GStreamer offline, pass the actual output checks, then NixOS VM isolation, Qotom hardware checks and the remaining M3/M4 integrations. Do not fake outputs or mark unimplemented checks passed. Incompatible library versions require a documented ADR and reviewed change to pins/lock.
4. Check `config/release-gates.json` before any public output. All blocked statuses require tangible evidence. Rights, final visual/voice approval and historical calibration cannot be manufactured by code. Severe derived labels disabled regardless of synthetic test success. Public transmission is separately blocked until full release evidence.

## Hardware acceptance and resource ownership

Use `config/runtime-profile.json` for the sole hardware/limits budget. The 250 GB allocations are logical caps (40 system, 50 intelligence, 40 historical, 20 assets, 15 scratch/cache, 10 logs/publications, 75 reserve; decimal GB before formatting). Enforce high-water checks against measured free space; keep at least the intended reserve where feasible. Preserve required evidence or explicitly record loss of replay capability. Do not store continuous video locally. Keep backups off-appliance and tested. Initial 1080p30, 33.3ms frame interval, p99 render <25ms, <0.1% missed frames stable-state, <70% sustained CPU, <12 GB system memory, no sustained throttling and no unbounded growth over 72h. These are targets, not measurements. On overload shed nonessential enrichments, bulk processing and narration before reducing continuity; any change to transmission profile requires explicit review.

## Verification matrix

Unit/schema: normalization, timestamps, identity, claims, qualified evidence, stale/correction states, media invariance. Integration: complete batch commit, bounded IPC, process isolation, source limits, denied destinations, secret access, publication authority, caption/scene parity. Media: golden frames, typography/credits, source fallback, frame/sample timing, decoded BT.709/levels, loudness, true peak, A/V sync, H.264/AAC parameters, recovery and planned session rotation. Historical: point-in-time replay, ordinary-day controls, independent labels, holdout and warning duration. Deployment: NixOS VM tests, signed release acceptance, rollback/state compatibility, backup restore, emergency stop. Hardware: simultaneous realistic ingest, rendering, encoding, audio and TTS. Record ID, version, host, commit, expected/observed result, evidence and reviewer. Security matrix remains a planned subset, not compliance certification.

## Operations and incident response

Deploy on dedicated host/VM. Run services under independent supervised identities, start in dependency order, apply resource limits and restart budgets. Startup loads last valid snapshot only if within policy; otherwise show a local fallback. Transmission must not depend on console login. Use host-level time synchronization with approved egress. Operator can pause publication, force fallback, mute audio, stop transmission and inspect health without arbitrary execution.

## Health and failure behavior

| Condition | Response |
|---|---|
| One source fails | Record failure; backoff; continue other sources |
| All sources fail | Clearly labeled stale/unknown scenes and evergreen programming |
| Parser repeatedly crashes | Quarantine source, alert operator, retain bounded diagnostics |
| Database full/unavailable | Stop nonessential writes; last valid snapshot until expiry |
| Renderer or encoder fails | Supervisor restarts; independent local fallback if implemented; otherwise stop transmission rather than leak desktop |
| Audio rights/asset fails | Silence |
| Twitch disconnects | Bounded reconnect with jitter; no unlimited local recording backlog |
| Policy or credential fails | Deny affected operation; alert locally |

Collect local structured metrics: source age, failures, queue depth, publication lag, frames missed, encoding speed, reconnect count, resource consumption and disk usage. Logs contain IDs and outcomes, not full external payloads or secrets. Rotate with size/age limits. Default no third-party telemetry. Any future monitoring service requires destination and data review.

## Incident response

On suspected compromise or fabricated urgent report, stop automatic publication and switch to fallback or stop stream. Preserve bounded evidence and source/policy revisions. Isolate affected process or host, revoke relevant credentials, identify impacted broadcast revisions, issue a visible correction where appropriate, rebuild from verified artifacts and re-enable only after regression tests. Host compromise requires clean rebuild rather than trusting local state. Maintain operator runbook with contacts and recovery roles before launch.

## Release checklist

Review exact ingest transport support and encryption; no silent fallback to plaintext. Verify source and music rights, live/VOD/clip settings, Twitch format, release signature and SBOM, current threat model, applicable control evidence, rollback compatibility and backup restoration. Run controlled test stream before public launch. At 4.5 Mbps video plus 160 kbps audio budget approximately 1.51 TB per 30 days, excluding protocol overhead and acquisition traffic; verify ISP/hosting terms. Plan patch windows separately from runtime. No automatic unsigned updates.

## Observability and continuity

Measure source freshness, publication and correction latency, unknown coverage, classifier version, TTS queue/deadline/cache/voice identity, mixer/decoder state, frame drops, encoder timing, disk and transmission locally. Never feed internal station telemetry to public severity. Preserve approved captions during silent fallback, invalidate corrected clips and scenes, maintain linked as-aired and public correction records. Restore only compatible approved policies/models; discard invalidated caches.
