# PacketWeather implementation handoff

Read README, then the seven owner documents. This is v0.21 only; do not merge older requirements from research-reference. The normative machine-readable contracts are listed in README. If a contract and its owner document disagree, stop that specific task and document the discrepancy rather than silently inventing an interface. No runtime LLM or agent, no unrestricted browsing, no automatic production activation.

## First checkpoint (offline)

Run `python verify-design.py` and `python tools/check-contracts.py` and `python tools/check-full-system.py` with Python and jsonschema installed. Inspect `fixtures/expected/offline-rundown.json`. The fixture is synthetic and may never be transmitted publicly. Implement the corresponding Rust types and semantic flow before enabling network services; require the Rust output to match the fixture's semantics. The Python reference is not production code and its small XML parser is not an ingestion implementation.

## Build checkpoint

On the connected Linux build runner, resolve and commit actual Cargo.lock and flake.lock using the selected direct dependencies and NixOS release family. Check versions/features, checksums, licenses and security advisories. Record exact Nix revision, narHash, rustc version, closure package versions and dependency evidence in config/dependencies.json. If resolution fails or a version is vulnerable, record the exact problem and propose a reviewed change; never substitute a version silently. Build with locked dependencies. The bootstrap flake and Rust scaffold have not been compiled here.

## Implementation order

Use M0–M5 in 07-delivery.md; do not start live ingest or transmission to demonstrate progress. Implement acquisition against local fixtures, typed IPC and owned SQLite migrations; then deterministic editorial/publication flow; then offline layout/renderer, audio and media; then isolated host deployment and provider onboarding. A source may be enabled only after its specific contract, actual response fixture, rights and origin are verified. No automatic HTML crawling or runtime model downloading. The chosen CPU renderer and GStreamer pipeline are initial implementation targets, not benchmarks. Piper is the selected speech backend; no voice approved. No final art or music approval implied by asset manifests.

## Completion and change control

Each task must record tests actually executed, observed results and unresolved blockers. Never mark a production control or release gate passed based on schema checks, synthetic fixtures, or a proposed Nix unit. Keep config/release-gates.json closed until required evidence exists. Update owner documents and canonical contracts together and rerun both offline checks. Do not invent missing provider fields, license grants, measurements or artifact hashes. Keep unavailable data unknown, never safe by default.

## Full production integration

Read the impact vector contract and effect taxonomy in 03, the 11-layer geometry and product recipes in 04, and narration bindings plus voice approval and music rules in 05. The active offline references are `tools/impact_model.py` and `tools/presentation_reference.py`; the older `tools/reference.py` classifier is compatibility-only. Match `fixtures/expected/impact-results.json`, `full-production-plans.json`, `layered-rundown.json` and `cryptography-production-plan.json`. All are synthetic/annotated development fixtures; they never authorize publication. Final rendering and synthesis must be tested separately.

## Reference and offline QA handoff

Use [reference register](references/README.md) and `references/source-index.json` for provenance of earlier research; unresolved pins are blockers for any dependency or asset used in production. The offline QA artifacts are test-only, including eSpeak and the development font. `tools/newsroom_reference.py` qualifies limited structured evidence and clusters discovery text; it does not verify open-text claims. `tools/historical_reference.py` uses a manually reviewed factual projection. `tools/render_qa.py` produces development frames and a software-encoded test report, not a production renderer. See `qa/results/` for measurements and `verification.txt` for scope.

## Noncommercial resource selection

Use [rights policy](config/rights-policy.json) and [selected resources](assets/selection.json). Do not impose a commercial-only licensing filter or remove functionality due to restricted inputs. Use documented replacement resources, preserve all products and existing creative decisions, and retain reference-only material outside deployable assets. Acquisition and validation remain distinct from selection.

Selected resource pins: [reference register](references/README.md) and [machine-readable resource pins](references/resource-pins.json). These supersede floating references for selected resources. Use the existing noncommercial policy; no runtime downloads.
