# Deploying the station

Use a dedicated, wired x86_64 Linux host. The reference deployment is NixOS. Both deployments start with a dry-run transmitter, broker networking disabled and TTS outside the default target. The on-air identity comes from `config/station.json`. [Plain systemd install](../deploy/README.md)

## Run the offline demo

From the source checkout, with Cargo and FFmpeg available, run the parser, newsroom and playout on synthetic fixtures. The script writes an MP4 and prints the temporary state path containing the publication, as-aired log and health. It uses local media output with no transmitter or stream key.

```sh
bash tools/demo.sh 60 "$PWD/demo.mp4"
```

On an x86_64 Linux Nix builder, `nixosConfigurations.demo` is the example host with the demo profile (`nix/demo.nix`): a dry-run transmitter, no network adapter and no stream credential. `station-synthetic-feed.service` spools the parser fixtures into `spool/raw/` exactly as the broker would, at boot and every 30 minutes, so the parser, newsroom and playout air data products from them. The receipts name `https://synthetic.invalid/...` and the on-air station name is "Synthetic Demo", so nothing on screen passes for live data. The fixtures are dated 2026-12-09, so later runs show their evidence as stale. Its local console logs in as root so you can inspect station health.

```sh
nix build "path:.#nixosConfigurations.demo.config.system.build.vm"
./result/bin/run-station-demo-vm
```

## Local production pod

`nixosConfigurations.pod` runs the production NixOS configuration in a Docker container on an Apple Silicon Mac, so the programme on screen is the one the host would send. It imports the same `services.station` module and the same appliance policy as the host (`nix/appliance.nix`): the same units, service users, sandboxing, `LoadCredential`, network namespaces and nftables egress rules, and the shipped release data, with the sources in `liveSources` enabled (below). Instead of dry run, the transmitter publishes to a local RTMP server standing in for the ingest, so the stream can be watched from the Mac.

```sh
tools/pod.sh up       # build the system, start the local ingest and boot the pod
tools/pod.sh watch    # ffplay rtmp://127.0.0.1:1935/live/pod-local-preview
tools/pod.sh status   # station unit states and stationctl status
tools/pod.sh logs     # follow the station units' journal
tools/pod.sh down     # stop the pod, the ingest and the builder
```

Needs only Docker Desktop. Nix runs in the official `nixos/nix` image, privileged so the build sandbox works, with `/nix` on the `station-nix` volume so builds are reused between runs. Substitutes come from `cache.nixos.org` only. Evaluation no longer reads the stream key file (see "Provision the stream key"), so `--impure` is accepted but not needed. The first `up` compiles the workspace and runs its tests, which takes several minutes. In the builder, `nix flake check path:/src` builds the aarch64 package, asset bundle, SBOM and state-access check, and evaluates every NixOS configuration and every VM test without running them. The builder has no KVM; see "Verification status" for what running a VM test there costs.

The pod is a privileged container with systemd as PID 1. Its root image is empty; the system closure comes from the `/nix` volume, and `up` keeps the built system at `/nix/var/station-pod/system` as a garbage-collector root. Station state lives on the `station-pod-state` volume and survives `down`. Remove the `station-nix`, `station-pod-secrets` and `station-pod-state` volumes to start from scratch.

The local ingest is `bluenviron/mediamtx` on an internal Docker network (`10.233.0.0/24`) shared with the pod, which has no other network. Only the ingest's RTMP port and its HLS port are published to the Mac, on `127.0.0.1:1935` and `127.0.0.1:8888`; the HLS copy (`http://127.0.0.1:8888/live/pod-local-preview/index.m3u8`) is for the browser tests below. mediamtx's WebRTC output is not used because it drops the AAC audio track. The dummy stream key `pod-local-preview` sits on the `station-pod-secrets` volume, mounted at `/run/secrets/station` in the builder and the pod, with `root:root` ownership, mode `0700` on the directory and `0600` on the file. The transmitter loads it with the production `LoadCredential=stream-key:` path. Since the key is the stream name, it also forms the watch URL.

The pod fetches live data. The release registry (`intelligence/source-registry.json`) ships every source with `live_enabled: false`, and the production host keeps it that way: `nix/host.nix` asserts `services.station.liveSources` empty. `nix/pod.nix` sets `brokerNetwork = true` and lists in `liveSources` every source the broker can fetch without a key; the station never runs on an account, API key or token (docs/08 "Keyless sources"). Each has a parser in `crates/parsers` and an endpoint marked `verified` or `documented`, or a per-record `lookup` (NVD, OSV), and needs no token. The data build writes a copy of the registry with `live_enabled: true` for exactly those IDs, and evaluation rejects an ID that fails any of those conditions. The enabled set is `kev`, `epss`, `cve`, `nvd` and `osv` (per-card lookups; NVD one request each 6 s), `github_advisories` (`cve` and `github_advisories` run unauthenticated: GitHub allows 60 requests an hour), `cisa`, `cert_eu`, `ncsc`, `cert_cc`, `cert_pl`, `jpcert`, `msrc`, `ubuntu`, `siemens`, `sans`, `cloudflare_status`, `github_status`, `atlassian_status`, `gcp`, `azure`, `okta`, `stripe`, `fastly`, `npm`, `anthropic_status` and `siemens_cloud` (station additions, docs/08 "Unmonitored audiences" and "Audience evidence"), `aws` (the Health Dashboard RSS), `ioda` and `ioda_asn` (the hour ending at each poll, by country and by network; `ioda_asn` is a station addition replacing Cloudflare Radar, docs/08 "Keyless sources"), `bleeping`, `krebs`, `record`, `cyberscoop`, `securityweek`, `darkreading`, `thn`, `ars`, `wired`, `register`, `schneier`, `troyhunt`, `bbc`, `npr`, `guardian`, `nyt`, `ap` and `gdelt_gkg` (GDELT's 15-minute GKG files, a station addition replacing the DOC API source `gdelt`, docs/08 "GDELT bulk files"). Left off: `radar` (retired: its API needs an account token), `gdelt` (retired: the DOC API refuses the station's address), `ripe` (every data call needs a named resource) and `deps` (per package version; its advisories are OSV's). `tools/pod.sh` attaches the pod to a second, non-internal Docker network (`station-pod-egress`, `10.234.0.0/24`) for the default route. The ingest stays on the internal network. Inside the pod, the broker namespace has the host's policy: public addresses on TCP 443, plus DNS to the listed resolvers. Every other unit stays without a network. Requests carry the broker's generic `User-Agent: station-broker/<version>` (`station-broker/1.0.0`).

The transmitter accepts only ingests from its packaged catalog, and plain RTMP only to a loopback address with `--allow-insecure-local`. The pod-only `services.station.localIngest` option (default off; `nix/host.nix` asserts it off) makes these changes and nothing else:

- The transmitter gets a copy of the release data whose `config/transmission.json` has one extra entry, `local-ingest` = `rtmp://127.0.0.1:1935/live`, and runs with `--ingest local-ingest --allow-insecure-local`.
- `station-local-ingest-relay.service` runs socat as a dynamic user inside the transmitter's network namespace. It brings up the namespace's loopback, which a new namespace leaves down and the host transmitter never uses. It listens on that namespace's `127.0.0.1:1935` and connects to the ingest at `10.233.0.10:1935`.
- The namespace firewall accepts loopback TCP on port 1935. Both the namespace and host forward chains accept TCP to exactly `10.233.0.10:1935` ahead of the private-destination drops. Every other rule is unchanged.

The pod differs from the host where a container or this Mac cannot match it:

| Host setting | Pod | Reason |
|---|---|---|
| `x86_64-linux` | `aarch64-linux` | Apple Silicon. The release logic is the same; native code is built for another CPU. |
| `encoder = "x264"` default, VA-API on approval | x264 | No VA-API device in Docker Desktop. `auto` would also fall back to x264. |
| systemd-boot, root and EFI filesystems, `boot.tmp.useTmpfs` | `boot.isContainer`, Docker `--tmpfs /run` and `/tmp` | Docker provides the root filesystem and mounts. |
| Kernel parameters, module blacklist, `enableIntelGuC`, Intel microcode, `hardware.graphics` and `intel-media-driver`, `libva-utils` | absent | The pod shares the Docker VM's kernel and has no Intel GPU. |
| systemd-timesyncd and the `station_timesync` egress table | off | A container cannot set the clock; the pod uses the Docker VM's. The time-sync firewall is not exercised. |
| `RuntimeWatchdogSec = 30s` | set, without effect | No hardware watchdog in a container. Watchdog recovery is not exercised. |
| DHCP, resolvconf | off | Docker assigns `eth0` before init and bind-mounts `/etc/resolv.conf`, `/etc/hosts` and `/etc/hostname`; activation logs that it cannot replace the last two. |
| Dry-run transmitter | live to the local ingest | Shows the stream exactly as it would be sent. |
| RTMPS to the catalog's public ingest on `ingestPort` | plain RTMP via the loopback relay | No TLS ingest is available locally. The TLS client path and public-destination rules are not exercised. |
| Registry as released, every source disabled | 41 keyless sources enabled, broker network on | The pod shows the programme with live data (see above). |
| `dnsResolvers` unset (dry run) | `9.9.9.9` | The broker and the transmitter namespaces both need a resolver. The broker resolves feed hosts through it over the egress network. |
| Host isolation | privileged container | Unit sandboxing, namespaces and nftables run inside the pod, but the pod itself is not a security boundary towards the Mac. |

The voice and music files are untracked release assets under `production/`. The package's `path:` source includes them, and the build checks each against its pinned SHA-256 (the model digest in `production/narration/tts-engine.json`, the track digests in `production/music/catalog.json`). A missing or altered file fails the build, so fetch them first with `tools/fetch-voice.py` and `tools/fetch-music.py`. The music library is 78 tracks, about 630 MB (docs/08 "Music library"); the Incompetech files arrive at roughly 200 kB/s, so a first `tools/fetch-music.py` run takes about half an hour. `station-tts` runs Piper from nixpkgs (`services.station.ttsEngine`, default `piper-tts`) through `--engine`. `nix/appliance.nix` sets `services.station.enableTts`, so the host and the pod both start the TTS worker with the station: 05 makes narration part of the programme.

## End-to-end broadcast tests

`e2e/broadcast/` is a WebdriverIO suite modelled on Rekindle's real-app tests. A viewer "opens the app" by playing the stream, so the suite does the same: headless Google Chrome (`/Applications/Google Chrome.app`; WebdriverIO fetches the matching chromedriver) plays the pod's HLS stream in `player.html` with hls.js 1.7.5 served from `node_modules` by a local static server, never a CDN. The specs read the frames by screenshotting the `<video>` element at 1920x1080, read text with tesseract.js 7.0.0 and the `eng` 4.0.0_best_int model from `@tesseract.js-data/eng` 1.0.0. The model is checked against a pinned SHA-256 before use and read from disk, so a run makes no network request. Programme time comes from the on-air clock, read by OCR, and the expected content comes from the pod itself: `playout/as-aired.jsonl` and `publication/current.json`, read with `docker exec station-pod /run/current-system/sw/bin/cat`.

```sh
pnpm --dir e2e install --frozen-lockfile
pnpm --dir e2e test:broadcast                                  # tools/pod.sh up, then every spec
STATION_E2E_NO_UP=1 pnpm --dir e2e test:broadcast              # against the pod already running
STATION_E2E_FULL_BLOCK=1 STATION_E2E_NO_UP=1 pnpm --dir e2e exec wdio run broadcast/wdio.conf.ts --spec broadcast/specs/rundown.e2e.ts
```

| Spec | Checks |
|---|---|
| `stream` | 1920x1080 video, 30 s with no stall over 1 s, dropped frames, audio track present and above -50 dBFS RMS, glass-to-glass latency |
| `chrome` | Orange-to-brown title band, running UTC clock, station bug name, moving ticker, 05 palette, nothing drawn outside title-safe |
| `rundown` | Every 5 s for 3 minutes (a whole block with `STATION_E2E_FULL_BLOCK=1`): the title on screen is the ledger's page, and the ledger's pages sit on the `production/flavors.json` clock |
| `captions` | Caption text is whole sentences from the ledger's captions, at least 30 px tall, inside the caption band and clear of the ticker |
| `onair-text` | No operator status, health, debug text, file paths or URLs on air |
| `fallback` | Source-status pages name each source their product depends on, with a status; the briefing keeps its 5/20/25/25/15 s parts and repeats no page |
| `legibility` | Title and panel body still read at 1280x720, 854x480 and 640x360 |

The launcher runs `tools/pod.sh up` unless `STATION_E2E_NO_UP=1`, waits for the HLS playlist to carry media, and tears nothing down. Each test saves the frames it checked to `e2e/broadcast/out/shots/<spec>/<test>/`, with an `index.json` giving the test, UTC time, product and commit. A failure also keeps the frame, the station units' journal and the as-aired tail in `e2e/broadcast/out/keep/<run>/`. Both are git-ignored. The full suite takes about half an hour, because `fallback` waits for the next source-status slot and the next briefing.

## Probe the actual host

Install FFmpeg, libva utilities and the usual Linux hardware tools on the candidate host. Run the probe as an unprivileged operator on the target host. Compare its output with [the runtime profile](../config/runtime-profile.json). The minimum is two physical cores, four threads with AVX2, 16 GB RAM, a 250 GB SSD and wired Ethernet.

```sh
bash tools/probe-host.sh
```

Then check rendering against the profile's `render_p99_ms_target` (25 ms) with the installed release:

```sh
stationctl bench --root /etc/station/data
```

`stationctl bench` runs `station-render bench` (the binary next to `stationctl`, or `--render <path>`; `--frames <n>` to shorten it), prints its report, and exits non-zero if the p99 frame time is above the target, if the renderer fails or reports no p99, or if the renderer is a debug build. CI runs the same command on each change as a regression gate (`render-acceptance`); only a run on the target host is acceptance evidence. On an Apple Silicon development Mac a 600-frame run measured p99 3.3 ms and the full 18,000-frame block p99 3.4 ms (p99.9 17.4 ms, six frames over 33.3 ms).

Choose `x264` initially. Use `vaapi` or `auto` after confirming the actual H.264 CBR encode and testing access from the playout service. Those modes grant playout the `render` group with a closed device policy and read/write access to one render node. Set `services.station.renderDevice` to change the default `/dev/dri/renderD128`. NixOS passes the same path to FFmpeg and systemd. The short probe measures encoding with the rest of the station idle. Run the M4 simultaneous workload and 72-hour soak before approving the host.

## Build and install on NixOS

The flake tracks the NixOS 26.11 release branch. `flake.lock` pins nixpkgs `4d32be5e` (2026-12-08), locked in the pod's Nix builder; commit it. Review later lockfile updates with the other release inputs. Run these commands from a source tree containing all deployment files. The explicit `path:.` form includes files in a working tree before they are tracked. Keep runtime secrets and private state outside that tree. [NixOS 26.11 release](https://nixos.org/blog/announcements/2026/nixos-2611/)

```sh
nix flake lock path:.
nix flake check "path:."
nix build "path:.#station"
nix run path:. -- --help
```

The package builds for `x86_64-linux` (production) and `aarch64-linux` (the local pod) against `Cargo.lock`, runs the workspace tests with FFmpeg, verifies the pinned voice, music, font, map and icon digests, and installs the release data under `share/station`. The default app runs `stationctl`. The example host requires Nix store signatures, trusts only the `cache.nixos.org-1` key and the keys in `services.station.releasePublicKeys`, keeps `trusted-users` and `allowed-users` to root (no other account, station identities included, can use the Nix daemon) and leaves flakes disabled, so no flake can supply Nix configuration. Use `nix develop path:.` on x86_64 Linux or Apple Silicon macOS for the development shell. [Nix signature settings](https://nix.dev/manual/nix/2.35/command-ref/conf-file.html#conf-require-sigs)

The flake's outputs, per Linux system unless noted:

| Output | What it is |
|---|---|
| `packages.default`, `packages.station` | Binaries and release data (`nix/station.nix`). |
| `packages.assets` | The release data alone (`nix/assets.nix`): `share/station/`, the renderer manifests, music catalog, TTS engine and asset inventory under `manifests/`, the pinned digests it checked, and `SHA256SUMS` of every file. |
| `packages.sbom` | CycloneDX 1.5 JSON for every workspace crate and its Cargo dependencies (`cargo-cyclonedx` from nixpkgs, run offline against the vendored lockfile), the Nix closure inventories with NAR hashes of the station package and of the appliance system (`station-host` on x86_64, `pod` on aarch64), and the asset digests. |
| `packages.appliance-image` (x86_64) | A raw EFI disk image of `station-host` (`system.build.images.raw-efi`). It boots a dry-run station; provisioning is unchanged. Building it needs an x86_64 builder with KVM. |
| `apps.default` | `stationctl`. |
| `checks` | The package, asset bundle, SBOM and the state-access check (below) on both systems; on x86_64 also the NixOS VM tests `vm-boot`, `vm-isolation`, `vm-continuity` and `vm-restore`. On aarch64, `vm-tests-evaluate` evaluates the same tests without running them. |
| `legacyPackages.<system>.vmTests.<name>` | Each VM test on its own, for any builder with `nixos-test` support. |
| `nixosModules.default` | The station module, with sops-nix imported for the optional secret integration. |
| `nixosConfigurations` | `station-host` (example host), `pod` (local production pod), `demo` (synthetic data, no network). |

`checks.<system>.state-access` compares `nix/state-access.nix`, the single table of which state directories each unit reads and writes, with three things: the state paths each crate names in shipped code (it must lie inside or above a directory granted to every unit that links that crate), the evaluated units' `ReadWritePaths`/`ReadOnlyPaths` and tmpfiles owners and ACLs (no grant missing, none beyond the table), and the Debian units under `deploy/systemd/`. It caught the parser writing `spool/acks/`, `spool/quarantine/` and `parsers/` without a grant, and the broker reading `spool/acks/` without one. systemd makes each `ReadWritePaths` entry its own bind mount, and `rename(2)` between two of them fails with `EXDEV` even on one filesystem; the boot VM test caught the parser failing to move rejected bodies out of `spool/raw/` that way. The parser and the newsroom, which move files between spool directories, therefore get `spool` as one writable mount (`mounts` in the table); the directory owners and ACLs still confine each to its own spool directories.

Import `nixosModules.station` into the host's NixOS configuration, or adapt `nixosConfigurations.station-host` from [the host example](../nix/host.nix). Replace the disk and EFI placeholders with the generated hardware configuration before installing or rebooting. Keep SSH off until a key-only administrator and an explicitly restricted management interface are configured. The example uses local console administration, a default-deny inbound firewall and deliberate rebuilds for security updates.

Keep `services.station.dryRun = true` and `services.station.brokerNetwork = false` for installation and first startup. Set `services.station.ntpServers` to the site's approved NTP servers as literal IPv4 or IPv6 addresses. The host output firewall allows the timesyncd service account to send only UDP to port 123 on those addresses. An empty list blocks all timesyncd IP egress. NixOS loads the policy before starting timesyncd and clears its fallback NTP list. On the target, build and test the adapted host configuration before switching to it.

```sh
nixos-rebuild build --flake "path:.#station-host"
sudo nixos-rebuild test --flake "path:.#station-host"
sudo systemctl start station.target
timedatectl show -p NTPSynchronized --value
```

On a fresh machine, use the adapted host configuration with `nixos-install --flake "path:.#station-host"` from the installer after preparing and mounting the host's filesystems. On an existing machine, use `sudo nixos-rebuild switch --flake "path:.#station-host"` after the dry-run checks pass. Both paths use systemd-timesyncd by default. Confirm synchronization to approved UTC time sources, watchdog support and successful power recovery on the target hardware.

The module requires `networking.firewall.enable = true` and `services.openssh.openFirewall = false`. On every station process unit it asserts `PrivateNetwork=true` (the online broker and transmitter join their assigned namespace through `NetworkNamespacePath`), `ProtectSystem=strict`, `ProtectHome`, `NoNewPrivileges`, `User=` the unit's own account (never root), an empty `CapabilityBoundingSet`, `UMask=0077`, `RestrictAddressFamilies=AF_UNIX` (plus `AF_INET`/`AF_INET6` for the two online units) and `IPAddressDeny=any` on every unit without network. It also asserts that each unit's `ExecStart` is exactly the station package's binary with the module's arguments, and that the TTS engine package provides the program named in `production/narration/tts-engine.json`: no unit runs anything but the station package, FFmpeg and the reviewed speech engine. The module requires a Nix package for the station and checks the bundled renderer manifests, music catalog and TTS engine for local, package-relative asset paths. If you supply a replacement package, review its installed manifests and run `stationctl check --root <release-data-dir>` against its own data.

### Module options

Beyond the options named elsewhere in this guide (`encoder`, `renderDevice`, `dryRun`, `ingest`, `ingestPort`, `streamKeyFile`, `brokerNetwork`, `brokerCredentialFiles`, `dnsResolvers`, `ntpServers`, `enableTts`, `ttsEngine`, `stateDir`):

| Option | Effect |
|---|---|
| `name`, `timezone` | Written to `config/station.json` in a copy of the release data that every unit runs with; null keeps the packaged value. `timezone` is an IANA zone name (packaged default `UTC`); the on-air clock shows local time and the zone abbreviation. Evaluation checks only the name's form; the data build then renders one frame with it, and the renderer resolves the zone against its compiled-in database (jiff-tzdb, pinned by `Cargo.lock`), so an unknown zone fails the build rather than the switched system. |
| `schedule` | A replacement `production/flavors.json`; the build runs `stationctl check` against the copy and fails on any contract problem. |
| `productionProfile` | Read-only `1920x1080/30`. Evaluation fails if `production/transmission-profile.json` or the schedule's `fps` disagree. |
| `ingest` | Checked at evaluation against the IDs in `config/transmission.json`; the entry must use the profile's `transport` (`rtmps`) on `ingestPort`. |
| `managementInterface` | The only interface on which the firewall admits SSH. Enabling `services.openssh` without it, or opening the SSH port on all interfaces, fails evaluation. |
| `resources.<unit>.{memoryHigh,memoryMax,cpuWeight,ioWeight,tasksMax}` | Per-unit budgets ("Overload shedding" below). The parser's `memoryMax` defaults to `parser_memory_mib_initial` from the runtime profile. |
| `retention.backupCopies`, `retention.journal` | Newsroom backups kept (7) and journald `MaxRetentionSec` (`14day`). |
| `backup.ageRecipients` | age recipients for encrypted backups ("Check disk usage and test a restore"). |
| `sops.{enable,file,ageKeyFile,brokerSources}` | sops-nix provisioning of the credentials ("Provision the stream key"). |
| `releasePublicKeys` (`nix/appliance.nix`) | Release signing keys the host trusts ("Sign a release"). |

There is no theme option: no binary reads a theme, and the art direction is fixed by 05 and the renderer. Enabled sources stay in the packaged registry (`live_enabled`), as described under "Provision the stream key and go live".

### Overload shedding

07 asks that nonessential enrichment, bulk processing and narration be shed before continuity. `nix/resources.nix` does it with cgroups; `deploy/systemd/` carries the same values for Debian.

- Playout and the transmitter run in `station-air.slice` (`CPUWeight=1000`, `IOWeight=1000`, `MemoryLow` = the sum of their `MemoryMax`, 4608M). The broker, parser, newsroom, TTS and the maintenance units run in `station-bulk.slice` (`CPUWeight=100`, `IOWeight=100`, `MemoryMax` = the sum of its units' `MemoryMax`, 2816M). Both are children of `station.slice`, whose `MemoryHigh` is the runtime profile's 12 GB system memory target.
- Under CPU or disk contention the air slice gets ten times the bulk slice's share; within a slice the unit weights (playout 400, transmitter 300, newsroom 100, broker and parser 50, TTS 25) apply.
- Every unit has `MemoryHigh` below `MemoryMax` (evaluation enforces it), so a growing unit is throttled and reclaimed before it is killed, and the air slice's `MemoryLow` keeps its pages from being reclaimed for bulk work.
- If the kernel must kill, `OOMScoreAdjust` orders it: TTS (900), broker and parser (800), newsroom (500), then playout (-800) and the transmitter (-900) last.

The figures other than the parser cap and the 12 GB target are initial allocations; measure them on the target under the M4 simultaneous workload.

## Check dry-run health

```sh
sudo systemctl status station-playout.service station-transmitter.service
sudo cat /var/lib/station/playout/health.json
sudo cat /var/lib/station/run/transmitter-health.json
sudo journalctl -b -u station-playout.service -u station-transmitter.service --no-pager
sudo journalctl -b -u station-broker.service -u station-parser.service -u station-newsroom.service --no-pager
sudo stationctl status --state /var/lib/station --root /etc/station/data
```

`stationctl status` reports, from local files only: the publication's revision, lag since it was created and validity (`unknown` when it has no `valid_until_unix`), and `export/airing.json`; per source from `acquisition/cursors.json`, the age of the last success, consecutive failures, the last failure and any backoff; queue depths (raw receipts and checks per source, observations, rejected, quarantined, speech requests; a directory that cannot be read shows `unknown`, not 0); playout and transmitter health; frames rendered and late against the profile's `missed_frame_fraction_max` (playout's health file has no render percentile); quarantined sources; state-volume usage; and the control flags. `--root` names the release data, here the installed package's `share/station`, for the frame budget.

On Debian, use `/opt/station/current/bin/stationctl` in operator commands. Run `stationctl check --root <release-data-dir>` against the directory holding the deployed configuration and production assets. Use `station-render frame`, `sheet` or `bench` from the shell when needed.

Check that both health files advance, playout airs fallback media with empty input, and the transmitter consumes the local stream with zero external connections. Check for stale publications, encoder failures and restart loops. Playout runs FFmpeg by absolute path under the `@system-service` syscall filter with `ENOSYS` for blocked calls so libraries can use fallback paths. The playout unit sets `MemoryDenyWriteExecute=false` because the VA-API driver JIT needs to make generated code executable. Check x264 in dry-run on the target.

The recovery settings are five seconds between restarts and at most five starts per 120 seconds. Investigate the cause before using `systemctl reset-failed` and starting a unit again. The parser cap comes from the runtime profile. Measure the other initial resource limits under load. [Delivery](../design/PacketWeather-v0.21/07-delivery.md)

Replace `/var/lib/station` in the commands if the NixOS state directory is configured elsewhere. The state filesystem needs POSIX ACL support. The broker writes `acquisition/` and feeds `spool/raw/`. The parser consumes raw receipts, writes its verdicts to `spool/acks/` (which the broker reads), moves failing sources to `spool/quarantine/` and keeps its failure counts in `parsers/`; the newsroom consumes `spool/observations/`. Both can write to `spool/rejected/`. Playout reads `publication/current.json` and `speech/cache/`, and writes `playout/`, `aired/` (the aired-items index, which only the newsroom may read) and `speech/requests/`. The newsroom reads `aired/items.json`. TTS reads and removes handled requests and writes `speech/cache/` and `speech/work/`. Confirm the readers can access newly published files and remove handled requests and spool entries under the actual units. TTS starts with the station (`services.station.enableTts`, set in `nix/appliance.nix`).

The transmitter listens at `run/transmitter/transmit.sock` with mode `0660`. Its setgid directory assigns the socket to `station-playout-socket`, whose sole member is `station-playout`. The transmitter also checks the connecting peer against its own UID and playout's configured UID, `47180`. The transmitter uses UID `47181`. Confirm the socket group and mode and that other service accounts cannot traverse the directory. Compatibility links expose `run/transmit.sock` and `run/transmitter-health.json`.

## Upgrade an earlier deployment

Stop `station.target` and back up state and unit files before migrating. If either media account exists with a different UID, check that the new UIDs are free, migrate the accounts, and update ownership and named ACLs on their existing state. Clear the old transmitter-directory ACLs with `setfacl -b -k` so the new socket group controls traversal. Update the ACLs on existing raw source directories to give `station-parser` read, write and search access and ensure it can read queued raw files. Fresh source directories inherit their ACLs.

If `speech/requests` is the old symlink to `../playout/speech-requests`, remove the link and move its queue directory to `speech/requests`. Apply the new tmpfiles rules and give TTS read access to any queued request files created before the change. Remove the old `run/transmit.sock` link if it points into `run/playout/` so tmpfiles can create the new link. Verify the effective paths and permissions before starting the target.

## Provision the stream key and go live

Use a root-only runtime path such as `/run/secrets/station/stream-key`. A root-managed secret provisioner can recreate it on each boot. Order the live transmitter after the provisioning service. For a manually managed persistent file use a root-only directory outside the source tree and store. Require `root:root` ownership, mode `0700` on the containing directory and `0600` on the file. For example, when an existing protected input file is available:

```sh
sudo install -d -o root -g root -m 0700 /run/secrets/station
sudo install -o root -g root -m 0600 /path/to/protected-input /run/secrets/station/stream-key
```

Pass only the quoted path string to `services.station.streamKeyFile`. Evaluation checks that it is an absolute runtime path outside the store, not that the file exists: a key that sops-nix or another provisioner writes at activation does not exist on the evaluation machine. The transmitter unit checks instead, every time it starts. With `dryRun = false`, `LoadCredential` fails the unit if the file is missing (status `243/CREDENTIALS`), and an `ExecStartPre` fails it with `the stream-key credential is missing or empty` in the journal if the file is empty. After five failed starts in 120 seconds the unit stays `failed`, which `systemctl --failed` and `stationctl status` (no transmitter health) show. It never falls back to dry run or skips its start silently. Use a provisioning dependency for boot-time decryption.

To provision with sops-nix instead (06 "Runtime secret provisioning"), keep the encrypted file in the private operator configuration and set:

```nix
services.station.sops = {
  enable = true;
  file = ./secrets/station.yaml;          # sops-encrypted; only ciphertext enters the store
  brokerSources = [ "cve" ];               # tokens under station/broker/<source-id>
};
```

The file holds `station: { stream-key: ..., broker: { <source-id>: ... } }`. sops-nix decrypts it at activation with the root-only host identity at `services.station.sops.ageKeyFile` (default `/var/lib/sops-nix/key.txt`) into `/run/secrets/station/stream-key` and `/run/secrets/station/broker/<source-id>`, root-owned, mode `0400`, and the module points `streamKeyFile` and `brokerCredentialFiles` at those paths, so the units still load them with `LoadCredential`. A changed secret restarts the transmitter or broker. Rotation is a new ciphertext and a rebuild; never restore a revoked key from an old generation. Never put key bytes in the Nix store, arguments, environment, URLs, shell history or logs. The live transmitter unit uses `LoadCredential=stream-key:<file>` and the application reads `$CREDENTIALS_DIRECTORY/stream-key`. For rotation, provision the replacement atomically, restart the transmitter to reload it and revoke the old key.

Before enabling broker networking or live ingest on NixOS, set `services.station.dnsResolvers` to one to three approved public resolver IPs. The associated `station-broker-netns.service` or `station-transmitter-netns.service` installs the namespace firewall before connecting its veth to the host. Each network-enabled unit requires its setup service and joins the namespace under `/run/netns`. The host forwards and masquerades IPv4 and IPv6 traffic from the veth links. Reserve `172.31.251.0/30`, `172.31.251.4/30`, `fd42:7374:6174:10::/126` and `fd42:7374:6174:20::/126` on the host. Keep network managers from configuring `st-broker` and `st-tx`. If the uplink relies on kernel IPv6 Router Advertisements, configure its `accept_ra=2` when forwarding is enabled.

Each namespace allows TCP and UDP DNS on port 53 to the configured resolvers. The broker can connect to public TCP 443 and the transmitter to the public TCP port set by `services.station.ingestPort`, which defaults to 443. Set that option to the port in the reviewed endpoint catalog. Both firewalls count and drop other traffic, including traffic to private, CGNAT, loopback and link-local destinations. The packet rules constrain addresses and ports. Endpoint identity and TLS verification rely on the application and reviewed source and ingest configuration. Use a controlled gateway where destination identity must also be enforced outside the application on shared CDN addresses. Validate allowed and denied IPv4 and IPv6 destinations, DNS and TLS on the target.

```sh
sudo ip netns exec station-broker nft list table inet station_egress
sudo ip netns exec station-transmitter nft list table inet station_egress
sudo nft list table inet station_netns
sudo nft list table inet station_timesync
```

For the broker, set `live_enabled: true` only for reviewed entries in `intelligence/source-registry.json`, rebuild the release, and set `services.station.brokerNetwork = true`. This replaces `services.station.enabledSources`. For a source that uses a token, set `services.station.brokerCredentialFiles.<source-id>` to the protected runtime file path. Each file holds a single-line token, and systemd loads it under that source ID in the broker's `CREDENTIALS_DIRECTORY`.

After ingest approval, set `services.station.ingest` to the reviewed ID, `services.station.streamKeyFile` to the provisioned runtime path, and `services.station.dryRun = false`. Activate from the console. Remove the stop flag only when transmission is authorized, and start the transmitter if the flag held it. Run a controlled ingest test, then verify health, decoded output and the journal before public launch. [Deployment security](../design/PacketWeather-v0.21/06-deployment-security.md) · [Delivery](../design/PacketWeather-v0.21/07-delivery.md)

## Stop or roll back

Set the persistent stop flag and stop the transmitter under systemd. The transmitter checks the flag at startup and while running.

```sh
sudo stationctl stop --state /var/lib/station
sudo systemctl stop station-transmitter.service
sudo systemctl show -p ActiveState station-transmitter.service
```

Verify that outbound media ceased at the ingest. To stop the entire pipeline, run `sudo systemctl stop station.target`. Leave the flag in place during incident response or rollback. Run `sudo stationctl resume --state /var/lib/station` when ready for an authorized restart, then start the required units.

Before an upgrade, back up mutable state, including a consistent SQLite backup and the associated publication snapshots. On NixOS use `sudo nixos-rebuild switch --rollback` for the previous compatible generation, or choose the approved generation in the boot menu. Restore compatible state from backup when required by schema changes. The OS generation switch leaves `/var/lib/station` in place. On Debian, restore the previous compatible release pointer and unit configuration as described in [the install guide](../deploy/README.md). Verify in dry-run before resuming. Preserve revocations and remove any obsolete credential from the active provisioning configuration.

## Check disk usage and test a restore

On NixOS, `station-disk-watermark.timer` checks the state volume every minute. Above 85% used, it creates `control/pause-publication` if absent and logs the pause. Below 80%, it clears a flag only when it still shares an inode with the script's marker, `control/.disk-watermark-pause`. To take manual ownership of an active automatic pause, stop the timer and wait for any running check to finish, remove the marker while leaving the pause flag in place, then restart the timer.

The watermark check runs as its own account, `station-watermark`, with write access to `control/` only (an ACL appended by the module); it needs no other privilege.

`station-sqlite-backup.timer` runs daily and catches up after downtime. It uses SQLite's `.backup` command to take a consistent copy of `newsroom/newsroom.sqlite` under `state/backup/` and keeps the `services.station.retention.backupCopies` newest (default 7). Set `services.station.backup.ageRecipients` to the age public keys of the off-appliance restore identities: each copy is then encrypted with `age` and named `newsroom-<UTC stamp>.sqlite.age`, and the plaintext copy exists only while it is encrypted. Both classic (`age1...`) and post-quantum (`age1pq1...`, `age-keygen`'s default since age 1.4) recipients are accepted. Keep the identities off the appliance. Without recipients the copies are plaintext and must not leave the appliance unencrypted. Copy backups and their associated publication snapshots to approved off-appliance storage.

```sh
sudo systemctl list-timers station-disk-watermark.timer station-sqlite-backup.timer
sudo systemctl start station-sqlite-backup.service
sudo journalctl -u station-disk-watermark.service -u station-sqlite-backup.service
```

On a separate test host with the station units stopped and a fresh state directory created by tmpfiles, `deploy/station-sqlite-restore.sh` decrypts the backup (with the age identity for `.age` files), restores it with SQLite's `.restore` into a private working file, requires `PRAGMA integrity_check` to return `ok`, refuses to replace an existing database, and installs the result as `newsroom/newsroom.sqlite` owned by `station-newsroom:station`, mode `0600`.

```sh
sudo bash deploy/station-sqlite-restore.sh newsroom-<stamp>.sqlite.age /var/lib/station /path/to/restore-identity.txt
sudo systemctl start station-newsroom.service
```

On start the newsroom rewrites `publication/` and `export/` from the database. Restore the matching publication snapshots if you need the exact revision files, then confirm in dry-run that the newsroom reads the database and publishes from it. `nix/tests/restore.nix` runs this sequence, including a tampered backup that must be refused.

## Sign a release

`.github/workflows/release.yml` signs releases (06 "Release pipeline", step 4). It runs only on pushes to `main` and to `v*` tags, never on pull requests, so pull-request code never sees the key. The key is the repository secret `NIX_SIGNING_KEY`: the repository is private and its organization's plan has no environment secrets for private repositories. On a plan that has them, move the secret to an environment `release` with required reviewers, restricted to protected branches and tags, and add `environment: release` to the job. The job builds the station package, the `station-host` system and the SBOM from source with `cache.nixos.org` substitutes only (no shared CI cache), and writes `release-manifest.json` (commit, ref and `nix path-info` of every path, NAR hashes included) into the store. It then writes the key to a mode-`0600` file in the runner's temporary directory, removed when the step ends. It signs the whole closure and the manifest with `nix store sign --recursive`, verifies the signatures against the derived public key, copies everything to a `file://` binary cache with `secret-key=` (Nix's `secret-key-files` mechanism), and uploads that cache as the `release-cache` artifact together with the public key.

Create the key pair once, on an administrator machine with Docker and an authenticated `gh`:

```sh
tools/make-release-key.sh station-release-1
```

The script generates the pair with Nix in a throwaway container, sets `NIX_SIGNING_KEY` from the secret file on stdin (never in argv, the environment or any output), keeps one backup at `~/station-release-key/station-release-1.sec` (mode `0600` in a `0700` directory) and prints only the public key. It refuses to reuse a key name whose backup exists. Move the backup to the protected recovery store and delete it from the machine; the secret is kept nowhere else; no runtime unit or appliance ever holds it. Pin the public key out of band in the host flake with `services.station.releasePublicKeys`; `nix/host.nix` pins `station-release-1:MUImVLi6KxUnkm2PJ8LeeaOoUt3P7gXWTZckC4rln4g=`. The appliance keeps `require-sigs`, so it accepts only paths signed by `cache.nixos.org-1` or the release key. Rotate by adding the new public key, releasing with the new key, then removing the old one; revoke by removing it from `releasePublicKeys` and rebuilding.

## Acquire release audio assets

`tools/fetch-voice.py` verifies the pinned SHA-256 for both the Piper model and its config before replacing either file. Unpinned voice IDs are refused. `tools/fetch-music.py` verifies downloaded bytes against the catalog's existing digest, preserves those pins, and records a digest on first acquisition when the track has none. Both tools report mismatches and preserve the affected local assets.

## Verification status

The local production pod has been built and run on an Apple Silicon Mac (Docker Desktop, aarch64). It is built from the current tree, and the package build runs the workspace tests. In the pod, every `station.target` unit was active. The transmitter published to the local ingest, and `ffprobe` from the Mac read 1920x1080 H.264 High at 30 fps with AAC-LC 48 kHz stereo. Inside the pod, the newsroom's own network namespace had no route to the ingest or any public address. As `station-newsroom` it could read neither the stream-key source file nor the transmitter's credential. The transmitter namespace connected only to the ingest's address and port. Piper synthesized speech under the TTS unit's syscall filter and `MemoryDenyWriteExecute`.

With live sources enabled (see "Local production pod"), the broker's first poll fetched all 36 sources enabled at the time, plus the five Statuspage incident feeds. Within two minutes the newsroom had published revision 13 with 12 known-exploited vulnerability cards, 12 patch deadlines, 10 advisories and 10 news headlines. One body was rejected: AP, `invalid_field`. Frames taken from the stream showed this data on air in the patch outlook, consumer advisory, news desk and weekly trends products.

In the builder, `nix flake check --no-build --all-systems` evaluates every output, including the x86_64 VM tests and the appliance image. The aarch64 asset bundle, SBOM and state-access check were built there. The builder has no KVM, so VM tests run there under QEMU TCG, against an already-built package, with the station units ordered after the test backdoor. Without that ordering, a TCG boot can exceed the test driver's fixed 300 s wait for its shell. The boot test passed in 296 s: the VM finished booting at 117 s, playout was live 60 s later, and synthetic data, quarantine and the playout restart each took under 40 s. That run found two real faults, both fixed: the parser could not move rejected bodies between spool bind mounts (`EXDEV`), and the appliance's `accept-flake-config` setting made `nix.conf` fail validation. The isolation, restore and continuity tests evaluate. They have not yet passed a complete run after those fixes. The continuity test's broker cannot complete TLS to the test feed, because it trusts only bundled web PKI roots. That test therefore checks that the broker reaches the feed and fails closed, not that it ingests the feed. Still to be validated on the appropriate hosts: the x86_64 build and VM tests with KVM, the appliance image, live RTMPS and public egress from the host, time-sync egress, VA-API, the watchdog, Linux unit installation on Debian, rollback, reboot recovery and the 72-hour soak.
