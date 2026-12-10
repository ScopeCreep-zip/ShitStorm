# PacketWeather — consolidated engineering baseline

ScopeCreep • 2026-12-09 • v0.21 engineering baseline (offline reference partially implemented)

A headless, agentless cybersecurity information station with authentic 1988–1996 cable-weather artwork, native widescreen production, offline speech/music and restricted Twitch transmission. This package replaces the active v0.19 documentation set. Do not combine old amendment chapters with this baseline.

## Authoritative reading order

| Document | Owns |
|---|---|
| [01 System and product](01-system.md) | Scope, service boundaries, interfaces and design decisions |
| [02 Intelligence and editorial](02-intelligence.md) | Sources, polling, data lifecycle, correlation, claim provenance and publication |
| [03 Impact model](03-impact.md) | CICM outputs, evidence gates and calibration |
| [04 Broadcast production](04-production.md) | Product catalog, schedule, scene grammar, media timing, signal profile and continuity |
| [05 Assets and audio](05-assets-audio.md) | Artwork, voice, music, rights and approval |
| [06 Deployment and security](06-deployment-security.md) | NixOS, host, runtime privileges, network, secrets, release integrity, OWASP |
| [07 Implementation and operations](07-delivery.md) | Single milestone sequence, hardware acceptance, operations and launch gates |
| [Visual reference library](references/visual/README.md) | Historical screenshots and product mapping; design-time only |
| [Research and decisions](research.md) | Prior references, historical cases and open decisions (not runtime instructions) |
| [Reconciliation report](reconciliation.md) | What changed and why; audit scope and remaining gaps |

## Start here: implementation contracts

`config/dependencies.json` and `Cargo.toml`: selected direct versions, feature sets and verified upstream release references. The direct checksum observations in the dependency manifest are not a resolved Cargo.lock or flake.lock. Neither lockfile exists. `contracts/`: typed assessment, product and IPC schemas. `intelligence/`: typed observation schema, provider-specific registry, adapter contracts, evidence/provenance and impact policy. `sql/`: four ownership-separated initial migrations. `production/`: 17 products, layout geometry/reference map, clock, exact GStreamer element/caps contract, narration/music policies. `assets/`: existing historical assets; development only. `config/release-gates.json`: mandatory blockers. All active requirements live in the seven owner documents and these contracts; `research-reference/` is historical only. Do not treat a reference fixture as production evidence.

Run `python verify-design.py` and `python tools/check-contracts.py` and `python tools/check-full-system.py` (Python with jsonschema). The offline reference in `tools/reference.py` is a synthetic end-to-end semantic fixture, not a production Rust service or audio/video renderer. Follow the single M0–M5 plan in 07-delivery.md. Read [reconciliation](reconciliation.md) for what has actually been completed and what is still blocked.

## Actual completion state

This version adds concrete schema/SQL/IPC/layout/media contracts, per-adapter mappings for 48 registry entries, exact direct dependency selections, a Nix development scaffold, and a tested offline reference flow. Still missing: real dependency locks and missing checksum evidence, live captures and rights for all enabled sources, production Rust services, NixOS runtime enforcement, final artwork/fonts/maps, approved speech and music, historical calibration and actual Qotom/Twitch conformance. No existing ScopeCreep repository changed. All sources disabled, public transmission forbidden. Do not claim implementation completion from documentation or synthetic tests.

## Full production integration

Read the impact vector contract and effect taxonomy in 03, the 11-layer geometry and product recipes in 04, and narration bindings plus voice approval and music rules in 05. The active offline references are `tools/impact_model.py` and `tools/presentation_reference.py`; the older `tools/reference.py` classifier is compatibility-only. Match `fixtures/expected/impact-results.json`, `full-production-plans.json`, `layered-rundown.json` and `cryptography-production-plan.json`. All are synthetic/annotated development fixtures; they never authorize publication. Final rendering and synthesis must be tested separately.

## Reference and offline QA handoff

Use [reference register](references/README.md) and `references/source-index.json` for provenance of earlier research; unresolved pins are blockers for any dependency or asset used in production. The offline QA artifacts are test-only, including eSpeak and the development font. `tools/newsroom_reference.py` qualifies limited structured evidence and clusters discovery text; it does not verify open-text claims. `tools/historical_reference.py` uses a manually reviewed factual projection. `tools/render_qa.py` produces development frames and a software-encoded test report, not a production renderer. See `qa/results/` for measurements and `verification.txt` for scope.

[Full requirements traceability](traceability.md). The reference register includes 472 URL records (including historical links and candidate sources, not 373 confirmed integrations).

## Noncommercial resource selection

Use [rights policy](config/rights-policy.json) and [selected resources](assets/selection.json). Do not impose a commercial-only licensing filter or remove functionality due to restricted inputs. Use documented replacement resources, preserve all products and existing creative decisions, and retain reference-only material outside deployable assets. Acquisition and validation remain distinct from selection.

## Actual resource integration in v0.19

Local Natural Earth geometry acquired, hashed and rendered in two offline map products. Exact upstream release unknown. Ten music archives have file-page revisions and published identity; three more have verified publisher download anchors, and one has a verified creator listing only. Acquisition failed DNS. Import and media inspection verified on a synthetic test only. See [geographic QA](qa/results/geography-qc.json), [music import QA](qa/results/music-import-qc.json) and [retrieval results](qa/results/music-acquisition.json). Production remains disabled.

Selected resource pins: [reference register](references/README.md) and [machine-readable resource pins](references/resource-pins.json). These supersede floating references for selected resources. Use the existing noncommercial policy; no runtime downloads.
