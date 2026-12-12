# Requirements traceability

| Domain | Owner | Contract/evidence | State |
|---|---|---|---|
| Acquisition and source rights | 02-intelligence.md | intelligence/adapter-contracts.json | Six synthetic fixtures; live sources disabled |
| Evidence/NLP | 02-intelligence.md | tools/newsroom_reference.py | Limited structured qualification; free-text verification incomplete |
| CICM and historical calibration | 03-impact.md | tools/impact_model.py | Annotated fixtures; historical source projection only |
| Provenance | 02-intelligence.md | intelligence/provenance-policy.json | Reference tests; runtime integration pending |
| Graphics layers and transitions | 04-production.md | production/layouts.json | 35 development raster pages; actual final artwork pending |
| Voice and pronunciation | 05-assets-audio.md | production/narration/catalog.json | eSpeak timing test only; approved voice pending |
| Local music and licensing | 05-assets-audio.md | production/music/catalog.json | 14 candidates retained; 10 archive identities pinned; importer tested with synthetic audio; remote retrieval blocked |
| Transmission and timing | 04-production.md | qa/results/media-qc.json | 20s software encoded preview; not full profile |
| Nix and Qotom | 06-deployment-security.md | config/runtime-profile.json | Unbuilt; hardware tests pending |
| Security standards | 06-deployment-security.md | security-controls.csv | Planned controls, not compliance |
| Historical visual references | 05-assets-audio.md | references/visual/manifest.json | Remote references, not licensed runtime assets |
| Continuity and launch | 07-delivery.md | config/release-gates.json | Release blocked |
| Research and upstream pins | research.md | references/source-index.json | URL recovery and some version identifiers; most content pins unresolved |

## Noncommercial resource coverage

The eleven entries in `assets/selection.json` preserve functionality and identify substitutions; `config/rights-policy.json` controls eligibility. Selection is distinct from acquired/approved status. All original 17 product families remain mandatory.

Geography: `production/geography.json`, `assets/maps/naturalearth-local/manifest.json`, `tools/geography_reference.py`, `qa/results/geography-qc.json` — acquired geometry and offline scope render verified, live data and production release unverified.
