# ShitStorm

Watch the shitstorm: an unattended cyber weather station in the style of late-1980s and 1990s cable weather channels. It runs 24/7 with no human editor, no LLM and no monetization, on a small x86-64 PC (Dell OptiPlex, Qotom or similar).

The design uses the working name PacketWeather; the on-air name is set in `config/station.json`. Start with [design/PacketWeather-v0.21/README.md](design/PacketWeather-v0.21/README.md), then [docs/08-runtime-layout.md](docs/08-runtime-layout.md) for how the code is laid out and [docs/09-deployment.md](docs/09-deployment.md) to install it.

## How it works

```
station-broker ──raw──▶ station-parser ──observations──▶ station-newsroom ──publication──▶ station-playout ──FLV──▶ station-transmitter ──RTMPS──▶ Twitch
 (only network                (no network)                   (SQLite, impact            (pages, captions,        (only process
  for feeds)                                                  rules, attribution)        speech, music, ffmpeg)    holding the key)
                                                                                              ▲
                                                                              station-tts ────┘ (offline speech, separate process)
```

Each service is its own process with its own state directory; handoffs are files renamed into place, and the media stream is a Unix socket.

## Layout

| Path | Contents |
|---|---|
| `design/PacketWeather-v0.21/` | The design baseline, verbatim from the v0.21 package (the spec) |
| `docs/` | Implementation docs: runtime layout (08) and deployment (09) |
| `config/`, `production/`, `intelligence/`, `assets/` | Contracts, source registry, product catalog, narration and music catalogs, fonts and icons |
| `contracts/`, `sql/`, `qa/results/` | v0.21 package schemas, SQLite migrations and QA results, verbatim; read by the design checks (docs/08 "v0.21 conformance") |
| `crates/contracts` | Shared types: design contracts, observations, publication, block plan, media traits |
| `crates/playout` | The ten-minute programming clock |
| `crates/acquisition` | `station-broker`: policy-bound HTTPS fetcher |
| `crates/parsers` | `station-parser`: KEV, EPSS, CVE, Statuspage, GCP, status feeds (Azure, Okta, Fastly), RSS/Atom/RDF, GHSA, OSV, IODA (countries, networks and their countries), GDELT GKG |
| `crates/newsroom` | `station-newsroom`: storage, impact model, attribution, publication, public export |
| `crates/products` | Block plan compiler: pages, fallbacks, ticker |
| `crates/renderer` | 1080p CPU renderer; `station-render` for stills and benchmarks |
| `crates/narration` | Attributed speech and captions; `station-tts` offline speech worker |
| `crates/audio` | Music library, rotation, mixer, loudness |
| `crates/media` | `station-playout`: real-time clock, ffmpeg encoder, supervision |
| `crates/transmitter` | `station-transmitter`: RTMPS publisher, dry run by default |
| `crates/stationctl` | Operator tool: check, rundown, status, stop/mute/fallback/pause |
| `flake.nix`, `nix/`, `deploy/` | NixOS module and host; plain systemd units for Debian |
| `tools/` | `demo.sh` (offline end-to-end run), `probe-host.sh` (target hardware check), `verify-design.sh` |
| `xtask/` | `cargo xtask`: repository guardrails run by CI |
| `.github/` | CI, lint and dependency-audit workflows |

## Try it

```
cargo test --workspace
tools/demo.sh 600 demo.mp4              # one full block from fixtures to video, offline
cargo run -p stationctl -- check
cargo run -p station-renderer --release --bin station-render -- sheet --out sheet/
```

Needs Rust 1.100+ and ffmpeg. On the Linux host, run `tools/probe-host.sh` first.

## Local production pod

On an Apple Silicon Mac with Docker Desktop, run the production NixOS
configuration in a container and watch what it would send:

```
tools/pod.sh up       # build in a nixos/nix container, boot the pod and a local RTMP ingest
tools/pod.sh watch    # ffplay rtmp://127.0.0.1:1935/live/pod-local-preview
tools/pod.sh status   # unit states and stationctl status; `logs` follows the journal
tools/pod.sh down
```

[docs/09-deployment.md](docs/09-deployment.md#local-production-pod) lists how the pod differs from the host.

## End-to-end broadcast tests

The station's product is the broadcast, so its end-to-end tests watch it.
WebdriverIO drives Google Chrome to a local player page that plays the pod's
stream as HLS, and the specs check the frames and audio a viewer gets against
the pod's as-aired ledger: playback, chrome and palette, the rundown against
`production/flavors.json`, captions, text on air, source-status fallbacks and
legibility at 720p, 480p and 360p. Every test saves screenshots of what it
checked under `e2e/broadcast/out/shots/`.

```
pnpm --dir e2e install --frozen-lockfile
pnpm --dir e2e test:broadcast                       # tools/pod.sh up, then every spec
STATION_E2E_NO_UP=1 pnpm --dir e2e test:broadcast   # against the pod already running
```

Needs Node 22.18+, pnpm, Docker Desktop and Google Chrome.
[docs/09-deployment.md](docs/09-deployment.md#end-to-end-broadcast-tests) has the details.

## Checks

```
cargo xtask ci            # what CI runs: fmt, clippy -D warnings, tests, guardrails
cargo xtask check --fast  # guardrails only, a few seconds (also the pre-commit hook)
```

The lint policy and guardrails follow ScopeCreep-zip/Rekindle: strict
workspace lints (clippy pedantic, every exception an `#[expect]` with a
reason), a 600-line file ceiling, cross-crate duplication and network-boundary
checks, a scan for unfinished or generated-and-unreviewed code, a byte-for-byte
check that `design/` matches the design zip, the design's own verifier, and
`cargo deny`. See [AGENTS.md](AGENTS.md) for the rules.

## Music and voice

```
python3 -I tools/fetch-music.py     # 14 tracks into production/music/tracks/
python3 -I tools/fetch-voice.py     # Piper voice into production/narration/voices/
PIPER=/path/to/piper-tts tools/demo.sh 600 demo.mp4
```

## Going live

The release registry (`intelligence/source-registry.json`) ships every source with `live_enabled: false`. On the host, go-live sets `live_enabled: true` for reviewed sources and rebuilds; the local pod enables its keyless sources through `services.station.liveSources` instead. The transmitter stays in dry run until a stream key file exists; [docs/09-deployment.md](docs/09-deployment.md) covers the key and the host.
