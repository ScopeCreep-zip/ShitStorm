# Changelog

## 1.0.0 (2026-12-11)

This is the first deployable release of PacketWeather, an unattended, non-commercial 24/7 cyber-weather station in the WeatherSTAR 4000 style. It is built to the v0.21 design package (`design/PacketWeather-v0.21/`). Where the code departs from that package, `docs/08-runtime-layout.md` records the decision and the reason.

### What ships

- **Station services.**
  - broker (`station-acquisition`), parser, newsroom, playout with renderer, narration and audio, transmitter, and `stationctl`.
  - They run as sandboxed systemd units with per-service network namespaces.
- **Deployment targets.**
  - NixOS: `nixosConfigurations.station-host`, plus the `appliance-image` raw EFI image for x86_64.
  - Plain systemd hosts: `deploy/install.sh`.
  - A demo VM: `nixosConfigurations.demo`.
  - The local production pod: `tools/pod.sh`.
- **Release signing.** A push to `main` or a `v*` tag builds the station, the appliance system and the SBOM, then signs them into a binary cache (`.github/workflows/release.yml`). The workflow needs the `release` environment and its `NIX_SIGNING_KEY` secret; see `docs/09-deployment.md`, "Sign a release".

### Programme

- **Content sets the pace.** Each page airs for as long as its reading time and narration need. One pass of the running order is one block of variable length, and a product airs at most 180 s of pages in a pass.
- **Restarts.** A programme ledger resumes the scene that was on air.
- **Up next.** Every row shows the second its programme starts, taken from the station's own timeline. The page redraws whenever that timeline changes.
- **Radar.**
  - Network outages are placed in the country IODA relates them to.
  - The radar shows the wide view first, then zooms to each country.
  - Each place is said once.
- **Narration.**
  - Lines carry the facts: product, CVE, what to do and the date.
  - Deadlines read "Fix … by <date>". Sources and labels stay on screen.
- **Audio.** The music bed sits 3 LU under speech, and the duck holds between sentences.

### Sources

- **Keyless only.** Every source works without an account, key or token. All ship with `live_enabled: false` and go live through configuration.
- **GDELT.** Read from its 15-minute GKG bulk files in the public bucket.
- **IODA.** Network outages are looked up to find their country.
- **OSV.** Lookups follow GHSA and PYSEC aliases to get the package and the fixed version.
- **GitHub advisories.** Paged by modification time, with CVSS 4.0-only scores kept.
- **AWS.** Open events air.
- **CERT Polska.** CVE ranges are expanded.
- **WordPress feeds.** The "appeared first on" footer is removed.
- **EPSS.** The percentile is shown as a share beside the 30-day chance.

### Known limits

- **Fastly.** Fastly's status feed carries no open or resolved state, so its incidents are not aired (docs/08).
- **Timing tests.** Media timing tests are sensitive to load on a shared machine.
