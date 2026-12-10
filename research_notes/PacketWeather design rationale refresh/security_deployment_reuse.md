# PacketWeather: security, deployment and reuse basis (refresh, as of 2026-12-09)

Scope and method. Standards, NixOS/systemd practice and the Rust supply chain were checked against primary sources on 2026-12-09: GitHub API via `gh`, crates.io API, rustsec.org advisory pages, freedesktop.org man pages, nixos.org, OWASP raw markdown at pinned tags. The ScopeCreep repos were read read-only from local checkouts with `git show HEAD:` (working-tree edits were ignored), and open-sesame through the GitHub API. Nothing was built or run, and no repository was edited. "Repo" means PacketWeather at `the repository root`, branch `v021-migration`. This builds on `research_notes/Cyber weather station external research/scopecreep_repo_review.md` (cited below as "the earlier review").

## 1. OWASP standards: current versions, relevant chapters, applicability to a headless no-ingress appliance

### Takeaway
The design's pins are still current. ASVS 5.0.0 is the latest stable, TCASVS 5.0.2 is the latest release and the design pins its exact commit, and SCVS 1.0 (2020) has had no new release. For a no-ingress appliance, ASVS applies only through its outbound, configuration, file, XML, secrets and dependency requirements. TCASVS V1–V4 and V6 fit the daemon/IPC/privilege model better than ASVS. Most web chapters (V3, V6–V10, V17) do not apply.

### Cited Findings
**Versions**
- ASVS: the only 5.x tag is `v5.0.0_release` (2025-05-30). The GitHub release named "latest" (2026-12-08) is an auto-generated "Bleeding Edge" build: "should be used for testing and preview purposes only… The latest stable release is v5.0.0". The master HEAD on 2026-12-08 is `55c2dab` ("clarification for v5.0.0-3.4.1, hsts") — [ASVS releases](https://github.com/OWASP/ASVS/releases), [v5.0.0_release](https://github.com/OWASP/ASVS/releases/tag/v5.0.0_release). No ASVS 5.0.1 exists, so "5.0.x" currently means 5.0.0.
- ASVS 5.0.0 has 17 chapters. V1 Encoding and Sanitization, V2 Validation and Business Logic, V3 Web Frontend, V4 API and Web Service, V5 File Handling, V6 Authentication, V7 Session Management, V8 Authorization, V9 Self-contained Tokens, V10 OAuth/OIDC, V11 Cryptography, V12 Secure Communication, V13 Configuration, V14 Data Protection, V15 Secure Coding and Architecture, V16 Logging and Error Handling, V17 WebRTC — [ASVS 5.0/en](https://github.com/OWASP/ASVS/tree/v5.0.0_release/5.0/en).
- TCASVS releases: v5.0.0, v5.0.1 (2026-06-22) and v5.0.2 (2026-10-07). The v5.0.2 HEAD is `9c05d7ae8d`, the exact commit pinned in design 06:5 and `config/dependencies.json` `standards.TCASVS` — [TCASVS releases](https://github.com/OWASP/TCASVS/releases). Chapters: V1 Architecture and Threat Modeling, V2 Build/Deployment/Environment Hardening, V3 Data Storage and Protection, V4 Code Quality and Exploit Mitigation, V5 Cryptography, V6 Network Communication — [TCASVS 5.0/en @9c05d7a](https://github.com/OWASP/TCASVS/tree/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en). Levels per 0x03: "Level 1 — Baseline … minimum"; "Level 2 — Standard … adds defense-in-depth requirements including threat modeling, pri[vilege separation]…" — [0x03-Using-TCASVS.md](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x03-Using-TCASVS.md).
- SCVS: the only releases are `1.0.0-RC.1` (2020-04-16) and `1.0` (2020-06-25). The last repo commit is 2024-04-17. The site calls it an OWASP Labs project and names no newer version — [SCVS repo](https://github.com/OWASP/Software-Component-Verification-Standard/releases), [scvs.owasp.org](https://scvs.owasp.org/). The design's "1.0.0 baseline; inventory not downloaded" (`config/dependencies.json` `standards.SCVS`) is still accurate. I could not fetch the requirement text for V1–V6 (the site pages returned only navigation), so the exact wording of 1.1–1.4 and 2.1–2.9 cited in 06:55 was not rechecked.

**ASVS 5.0.0 requirements that apply to an outbound-only appliance** (text from [V13](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x22-V13-Configuration.md), [V15](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x24-V15-Secure-Coding-and-Architecture.md), [V12](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x21-V12-Secure-Communication.md), [V5](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x14-V5-File-Handling.md), [V1](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x10-V1-Encoding-and-Sanitization.md), [V2](https://github.com/OWASP/ASVS/blob/v5.0.0_release/5.0/en/0x11-V2-Validation-and-Business-Logic.md))
- 13.2.4 (L2): "an allowlist is used to define the external resources … for outbound requests, data loads, or file access … at the application layer, web server, firewall, or a combination". 13.2.5 (L2): server-side allowlist. 13.2.6 (L3): documented per-connection budgets: "maximum parallel connections … connection timeouts, and retry strategies". These three are the requirements design 06:41 cites.
- 15.3.2 (L2): "configured to not follow redirects unless it is intended functionality".
- 15.2.1 (L1) remediation time frames; 15.2.2 (L2) defences against resource-demanding functionality; 15.2.3 (L2) no test or dev functionality in production; 15.2.4 (L3) dependency-confusion protection; 15.2.5 (L3) sandboxing around "risky components".
- 12.3.1 (L1?) TLS for all outbound connections with no insecure fallback; 12.3.2 (L2) "TLS clients validate certificates received before communicating".
- 13.3.1–13.3.4: secrets management solution, least privilege, isolated security module (L3), expiry and rotation (L3).
- 5.2.1 (L1) size limits; 5.2.3 (L2) checks on maximum uncompressed size and file count before decompressing; 5.2.5 (L3) no symlinks inside archives.
- 1.5.1 (L1) XML parsers in restrictive mode with external entities disabled; 1.5.2 (L2) safe deserialization; 1.5.3 (L2) consistent parsing across parsers (for example URL parsers).
- 2.4.1 (L2) anti-automation and quota exhaustion, which here means honouring provider rate limits.

**TCASVS 5.0.2 requirements that match the daemon model** ([V1](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x10-V1-Architecture-and-Threat-Modeling.md), [V2](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x11-V2-Build-Deployment-and-Environment-Hardening.md), [V3](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x12-V3-Data-Storage-and-Protection.md), [V4](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x13-V4-Code-Quality-and-Exploit-Mitigation.md), [V6](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x15-V6-Network-Communication.md))
- V1.1.1–1.1.5 and V1.2.1–1.2.4: threat model, versioned in the repo, with "boundaries … between processes of different privilege levels". V1.2.3 (L3) validates the model against the implementation. V1.3.1: documents "the privilege separation model … what IPC mechanisms connect them". V1.3.4: documents the update trust chain, "rollback capabilities, and how partial or failed updates are handled".
- V2.1.1 (L1): CI/CD "producing reproducible artifacts". V2.1.5 (L1): SBOM including transitive dependencies, updated each release. V2.1.7 (L2): signed binaries with an HSM-protected key. V2.3.3 (L1): update signatures checked "using a trust anchor independent of the downloaded package". V2.3.4 (L2): update download fails closed.
- V2.4.1 (L1) minimum privileges and minimal IPC surface; V2.4.2 (L1) "Rule of 2"; V2.4.3 filesystem permissions; V2.4.4 daemons under dedicated accounts, "not as … root"; V2.4.6 sandboxing for components handling untrusted input; V2.4.7 (L2) IPC objects "use restrictive security descriptors".
- V3.2.1 (L1): no plaintext secrets in binaries or config files. V3.5.4 (L2): "inter-process communication of sensitive data … uses authenticated, encrypted channels rather than world-readable shared files or environment variables".
- V4.1.2 no shell with untrusted input; V4.1.7 validate all IPC data; V4.3.4 do not "deserialize data from unauthenticated or integrity-unverified IPC sources … well-defined schema with strict typ[ing]"; V4.6.6/V4.6.7 mutation and coverage-guided fuzzing of "all file parsers, protocol handlers, and IPC interfaces".
- V6.1.1/V6.1.2 (L1) TLS ≥1.2 with no downgrade; V6.3.1 credentials never in plaintext on the wire.

**OWASP cheat sheets**
- SSRF, "Case 1" (fixed allow-list): exact-match host allow-list; "build the request yourself", taking scheme/port/path from code; "disable the support for the following of the redirection"; network-layer egress restriction. DNS: "Domain allowlisting alone does not prevent DNS rebinding". Resolve, check every A/AAAA address, then "bind the connection to a validated address", keeping the hostname for SNI and certificate checks; apply the same to retries. The block-list for Case 2 includes NAT64 and IPv4-mapped IPv6 — [SSRF Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)
- XXE: "Disable document type definitions (DTDs) whenever possible … Reject DOCTYPE declarations"; a resolver "does not limit internal entity expansion". No Rust-specific guidance — [XXE Prevention Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/XML_External_Entity_Prevention_Cheat_Sheet.html)
- Input validation: validate syntax and semantics; allowlist, not "recognize every malicious string"; "Validate data from internal APIs, partner feeds, queues, and stored records when it crosses a trust boundary"; "Apply request size limits before buffering or parsing input"; "Normalization is not sanitization" — [Input Validation Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Input_Validation_Cheat_Sheet.html)
- Secrets management: "environment variables risk exposure through process listing"; rotation by risk and "immediately upon suspected compromise"; secrets "never be logged"; in CI "let the deployed service fetch its own" and prefer short-lived OIDC tokens — [Secrets Management Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html)

### Inferences
- ASVS chapters that do not apply (no inbound HTTP, browser or user accounts): V3, V4 (except as a client), V6–V10 and V17. V16 (logging) applies to journald output. V14 applies to the stream key and provider tokens.
- The design's "TCASVS L2 + selected ASVS + SCVS L2" scoping (06:5) still fits. TCASVS V1.3.1, V2.4.7, V3.5.4 and V4.3.4 are the controls the spool decision (C6) must answer explicitly (see §4).
- The repo already meets several requirements in code: the broker uses `max_redirects(0)` plus a per-source redirect allow-list and a public-address check on every hop (`crates/acquisition/src/client.rs:5-12, 193, 249-260, 381-452`), which covers ASVS 15.3.2 and SSRF Case 1. The parser sets `allow_dtd: false` and `nodes_limit` (`crates/parsers/src/adapters/syndication.rs:148-151`), which covers ASVS 1.5.1 and the XXE cheat sheet.
- Gap against the SSRF sheet: in `client.rs` I did not confirm whether the connection is bound to the validated IP (resolve once, check, connect to that IP), as opposed to a second resolver lookup inside ureq. The resolver-level check at line 193 ("Applies to every hop, so a redirect or a DNS answer…") suggests a custom resolver, but this needs a code read.

### Gaps
- SCVS requirement text (V1–V6) could not be retrieved this session.
- ASVS 12.3.1's level was truncated in my extract.
- OWASP has not announced an ASVS 5.0.1 date; I found nothing reliable on one.

## 2. NixOS 26.11 hardening and deployment practice

### Takeaway
NixOS 26.11 "Zokor" was released 2026-12-03 with security support to 2027-06-30, and 26.05 reaches EOL on 2026-12-31. The systemd primitives the repo relies on are documented in systemd 262. Three caveats matter: `RestrictAddressFamilies=` affects only `socket()`; `IPAddressAllow/Deny=` matches IPs, not hostnames; `DynamicUser=` recycles UIDs and gives poor fit with shared spool ACLs. The repo already uses static per-service users, `LoadCredential`, sops-nix, nftables per-namespace egress, `require-sigs` and no auto-upgrade, which matches current practice. It does not yet use `ProtectProc=`, `PrivateUsers=` or `NFTSet=`, and its SBOM is CycloneDX 1.5 rather than closure-level sbomnix/bombon output.

### Cited Findings
**Release**
- "This release will receive bugfixes and security updates for seven months (up until 2027-06-30)". 26.05 "will reach its end-of-life … after 2026-12-31"; release date Thu Dec 03 2026; 135 modules added — [NixOS 26.11 announcement](https://nixos.org/blog/announcements/2026/nixos-2611/). Secondary coverage reports Linux 7.3, Nix 2.35 and `networking.firewall.checkReversePath` now defaulting to loose; one outlet dates the release 2026-11-28, which conflicts with the official 12-03 — [linuxiac](https://linuxiac.com/nixos-26-11-released/), [commandlinux](https://commandlinux.com/news/nixos-26-11-zokor-released-with-gnome-51-kde-plasma-6-8-gcc-16-and-linux-7-3/). The reverse-path default is unverified against the official notes.
- The repo pins `github:NixOS/nixpkgs/nixos-26.11` (`flake.nix:5`), and `config/dependencies.json` records rev `3fa8acbc070d…` (release 26.11.743).

**systemd.exec / resource-control (systemd 262)**
- `DynamicUser=` implies `ProtectSystem=strict`, `NoNewPrivileges=`, `RemoveIPC=` and `RestrictSUIDSGID=`. "UID/GIDs are recycled after a unit is terminated". With `StateDirectory=`, state lives under `/var/lib/private`. The page advises against `BindPaths=` and against passing directory fds over AF_UNIX to share files — [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html)
- `LoadCredential=`: data is read-only, "backed by non-swappable memory where possible", and accessible only to the unit's user and root, at `$CREDENTIALS_DIRECTORY`. Environment variables "are not suitable for passing secrets" because they are exposed over D-Bus and inherited — [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html)
- `ProtectSystem=strict` makes the whole tree read-only except the API filesystems, with `ReadWritePaths=` as exceptions, and "cannot ensure protection in all cases". The read-only options "do not affect the ability for programs to connect to and communicate with AF_UNIX sockets" — same page.
- `RestrictAddressFamilies=` "restricts access to the socket(2) system call only". Inherited or socket-activated sockets and `socketpair()` are unaffected — same page.
- `PrivateNetwork=` gives a namespace with loopback only and cuts off abstract AF_UNIX and netlink, but "filesystem AF_UNIX sockets stay reachable". `NetworkNamespacePath=` (since v242) joins a named namespace and overrides PrivateNetwork — same page.
- `ProtectProc=invisible` hides other users' processes in /proc. It needs `User=` or `DynamicUser=`, is bypassed by CAP_SYS_PTRACE, and is ineffective on kernels without per-mount hidepid — same page.
- `SystemCallFilter=@system-service` is "a reasonable set of system calls used by common system services". `MemoryDenyWriteExecute=` is incompatible with JITs and should be paired with `InaccessiblePaths=/dev/shm` and `SystemCallFilter=~memfd_create` — same page.
- `IPAddressAllow/Deny=` (since v235) filters AF_INET/AF_INET6 by address and prefix. It is combined with parent slices and silently ineffective without cgroup eBPF. It has no hostname or DNS awareness. `SocketBindAllow/Deny=` (v249); `RestrictNetworkInterfaces=` (v250; "lo" not special). `NFTSet=` (v255) inserts the unit's cgroup, user or group IDs into pre-existing nftables sets; system services only; refilled by `daemon-reload` after a firewall reload — [systemd.resource-control](https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control.html)

**Repo state against this practice**
- Unit template: static `User = name`, `NoNewPrivileges`, `ProtectSystem=strict`, `PrivateNetwork`, `PrivateDevices` (except GPU playout), `PrivateIPC`, `ProtectKernel*`, `RestrictNamespaces`, `MemoryDenyWriteExecute = !playout` (VA-API JIT), `SystemCallFilter=@system-service`, `SystemCallArchitectures=native`, empty `CapabilityBoundingSet`, `UMask=0077`, `LimitCORE=0`, `InaccessiblePaths` including the Nix daemon socket and D-Bus, `RestrictAddressFamilies` AF_UNIX (+INET for online units), and `IPAddressDeny=any` for offline units — `nix/module.nix:165-232`. Assertions on effective settings: `nix/module.nix:260-273`; documented in `docs/09-deployment.md:148`.
- No `ProtectProc`, `ProcSubset`, `PrivateUsers` or `DynamicUser` appear in `nix/*.nix` (grep).
- Egress: per-namespace `table inet station_egress` with `policy drop` on input and output, explicit drops of private and special IPv4/IPv6 ranges, DNS only to configured resolvers, a single TCP port to the endpoint, and a separate `station_timesync` table — `nix/network.nix:41-75, 142-152`. An assertion requires IPv6 and the nftables backend (`nix/network.nix:206-207`).
- Credentials: `LoadCredential = "stream-key:${cfg.streamKeyFile}"` and per-source broker credentials (`nix/credentials.nix:97-100`). Optional sops-nix with a root-only age key at `/var/lib/sops-nix/key.txt` (`nix/credentials.nix:48-122`).
- Nix trust: `require-sigs = true`, `trusted-public-keys` forced to cache.nixos.org plus release keys, `trusted-users`/`allowed-users` = root only (`nix/appliance.nix:31-37`); `system.autoUpgrade.enable = false` (`nix/appliance.nix:64`).

**Secrets tooling**
- sops-nix (HEAD `c60841d`, 2026-12-05, no versioned releases) decrypts at activation into `/run/secrets` → `/run/secrets.d/N` with atomic swap. It supports age (including keys derived from SSH Ed25519 host keys), per-secret `owner/group/mode`, `restartUnits`/`reloadUnits` and templates. A string path for the sops file keeps it out of the store. Post-quantum age keys (`age-keygen -pq`, `age1pq1…`) are documented, and "a secret that also has a classical recipient is not post-quantum safe". The README does not mention `LoadCredential` — [sops-nix](https://github.com/Mic92/sops-nix)
- agenix 0.18.0 (2026-09-27) decrypts at activation, uses SSH public keys as recipients, one `.age` file per secret, and has `age.secrets.<name>.path` — [agenix](https://github.com/ryantm/agenix). The page I fetched did not cover templating or owner/mode details.

**VM tests, SBOM, signing, upgrades**
- sbomnix v1.10.0 (2026-11-10; HEAD 2026-12-09) provides `sbomnix` (CycloneDX and SPDX 2.3), `nixgraph`, `vulnxscan` and `provenance` (SLSA v1.0). The runtime closure is the default and `--buildtime` uses the evaluation-only closure — [sbomnix](https://github.com/tiiuae/sbomnix)
- bombon 0.4.0 (2025-10-09; HEAD 2026-12-01) emits CycloneDX v1.7 and targets BSI TR-03183 v2.1.0. Vendored Rust crates are covered only through `bombon.passthruVendoredSbom.rust`, which reads a `cargo-cyclonedx` SBOM. Build-time dependencies are excluded unless `includeBuildtimeDependencies` is set — [bombon](https://github.com/nikstur/bombon)
- The repo's `packages.sbom` runs `cargo cyclonedx … --spec-version 1.5` plus Nix closure inventories with NAR hashes (`nix/sbom.nix:26-42`; `docs/09-deployment.md:125`).
- `system.autoUpgrade` on the nixos-26.11 branch has `operation` ("switch"|"boot"), `flake`, `flags`, `dates`, `allowReboot` (reboot only "if the new generation uses a different kernel, kernel modules or initrd"), `rebootWindow`, `randomizedDelaySec`, `fixedRandomDelay`, `persistent` and `runGarbageCollection`. None of these options adds a health check or automatic rollback — [auto-upgrade.nix @ nixos-26.11](https://github.com/NixOS/nixpkgs/blob/nixos-26.11/nixos/modules/tasks/auto-upgrade.nix)
- The repo's VM tests are `vm-boot`, `vm-isolation`, `vm-continuity` and `vm-restore` on x86_64; aarch64 only evaluates them (`docs/09-deployment.md:128, 307`).

### Inferences
- `DynamicUser=` is the wrong tool for spool producers and consumers. Spool directories are shared across units through ACLs (`nix/state-access.nix`), and UID recycling plus `/var/lib/private` indirection conflict with stable ACL entries. Static users, as the repo has them, match design 06:76 ("separate named static identities for cross-service sockets"). DynamicUser stays suitable for self-contained helpers; the pod's socat relay already uses one (`docs/09-deployment.md:43`).
- `RestrictAddressFamilies=AF_UNIX` alone does not stop a unit connecting to a pathname socket it can see. The repo relies on `InaccessiblePaths` for the Nix daemon, D-Bus, nscd, user runtime, sshd and systemd private sockets (`nix/module.nix:191-208`), which is the right complement.
- Cheap additions available in systemd 262: `ProtectProc=invisible` + `ProcSubset=pid` (the transmitter's /proc is then hidden from other station users), `RestrictFileSystems=`, `SocketBindDeny=any` on all units (no unit listens on IP), and `RestrictNetworkInterfaces=` inside the online namespaces. `PrivateUsers=` needs testing with ACL-shared state and the GPU group.
- `NFTSet=` is an alternative to namespaces for per-service egress: match the cgroup in host nftables. The repo's network-namespace approach is stronger (no host routing table is visible), so NFTSet is useful only as a second, host-side layer.
- An unattended station could use `system.autoUpgrade` with `operation = "boot"` and `allowReboot` inside a window. Because the module has no health gate, the design's "failed health gate rolls back" (06:107) would need a custom post-activation check unit that runs `nixos-rebuild switch --rollback` or sets the boot default. The repo keeps auto-upgrade off and does upgrades as a reviewed administrative action (06:74, "A later security update is a reviewed lock change"). With 26.05 EOL on 2026-12-31 and 26.11 EOL on 2027-06-30, a 27.05 migration must be planned by mid-2027.
- sbomnix `--buildtime` or bombon would close the design's SCVS/V2.1.5 gap for native libraries (FFmpeg configuration, fonts) better than `cargo-cyclonedx` 1.5 alone. CycloneDX 1.5 is two minor versions behind bombon's 1.7.

### Gaps
- Official 26.11 release notes for systemd version, kernel and firewall defaults were not retrieved; the announcement page does not list them. The systemd man page served is v262, but which systemd nixos-26.11 ships was not confirmed.
- The NixOS wiki autoUpgrade page returned 403. The Postfix overview returned 402.
- `/run/secrets` being ramfs is not stated in the sops-nix README extract.

## 3. Rust supply chain: tools, advisories, locked vs latest versions, ureq vs reqwest, roxmltree vs feed-rs, rustls, rustc

### Takeaway
The lockfile is current for the security-relevant crates. ureq 3.6.0, rustls 0.23.48, rustls-webpki 0.103.17, roxmltree 0.21.2, zip 9.9.0 and rusqlite 0.43.0 are all at latest, and every 2026 RustSec advisory against rustls, rustls-webpki and zip is patched at the locked versions. The one documented ignore is RUSTSEC-2026-0192 (ttf-parser unmaintained). Three crates are behind: jiff (exact pin `=0.2.24` vs 1.1.1), tiny-skia (0.11.4 vs 0.12.0) and symphonia (0.5.5 vs 0.6.1). The toolchain is pinned at rustc 1.94.1, while the latest stable is 1.100.1 and the design's `minimum_rustc` is 1.96.1, which is an unrecorded design–code disagreement.

### Cited Findings
**Locked vs latest (crates.io API, 2026-12-09; locked from `Cargo.lock`)**

| Crate | Locked | Latest stable (date) | Note |
|---|---|---|---|
| ureq | 3.6.0 | 3.6.0 (2026-12-05) | current |
| rustls | 0.23.48 | 0.23.48 (2026-12-03) | current; 0.24 in dev/alpha |
| rustls-webpki | 0.103.17 | 0.103.17 (2026-11-29) | current |
| webpki-roots | 1.0.12 | 1.0.12 | current |
| aws-lc-rs / ring | 1.19.0 / 0.17.14 | 1.19.0 / 0.17.14 | current |
| roxmltree | 0.21.2 | 0.21.2 (2026-10-24) | current |
| rusqlite | 0.43.0 | 0.43.0 (2026-11-15) | current |
| zip | 9.9.0 | 9.9.0 (2026-11-28) | current |
| flate2 | 1.1.11 | 1.1.11 | current |
| serde_json | 1.0.157 | 1.0.157 (2026-12-07) | current |
| time | 0.3.55 | 0.3.55 | current |
| fontdue | 0.9.5 | 0.9.5 | current |
| jiff | 0.2.24 (`=0.2.24` pin) | 1.1.1 (2026-12-09) | major behind |
| tiny-skia | 0.11.4 | 0.12.0 (2026-02-02) | minor behind |
| symphonia | 0.5.5 | 0.6.1 (2026-08-13) | minor behind |

Sources: [crates.io API](https://crates.io/api/v1/crates/ureq) (same endpoint per crate); `Cargo.lock`; direct requirements in `crates/*/Cargo.toml` (jiff exact pin, tiny-skia `0.11.4`, symphonia `0.5.4`).

**Tools**
- cargo-deny 0.22.3 (2026-12-03), cargo-audit 0.23.0 (2026-11-10), cargo-vet 0.10.4 (2026-12-08) — [crates.io](https://crates.io/crates/cargo-deny), [cargo-audit](https://crates.io/crates/cargo-audit), [cargo-vet](https://crates.io/crates/cargo-vet).
- Repo `deny.toml`: `yanked = "deny"`; one ignore, RUSTSEC-2026-0192 (fontdue → ttf-parser, reason "parses only bundled, hash-pinned fonts"); bans on openssl, openssl-sys and native-tls; `unknown-registry`/`unknown-git = "deny"` (`deny.toml:7-30`). There is no `supply-chain/` (cargo-vet) directory in the repo; SpiritStream, Springtale and Rekindle have one.

**RustSec advisories (2026) for the main crates** (all patched at the locked versions)
- rustls: RUSTSEC-2026-0285, TLS 1.3 handshake messages accepted across encryption-level boundaries (patched ≥0.23.45, 2026-09-14). RUSTSEC-2026-0346, `Debug` impls expose TLS secrets. RUSTSEC-2026-0347, ECH-rejection data leak. RUSTSEC-2026-0348, Brotli certificate decompression allocating up to 1 GiB before authentication. RUSTSEC-2026-0349, unauthenticated ServerHello downgrading later connections to classical key exchange. 0346–0349 were published 2026-10-14 and patched in ≥0.23.46 — [rustsec rustls](https://rustsec.org/packages/rustls.html), [RUSTSEC-2026-0348](https://rustsec.org/advisories/RUSTSEC-2026-0348.html)
- rustls-webpki: RUSTSEC-2026-0049 (CRL distribution-point matching, ≥0.103.10), -0098/-0099 (name constraints, ≥0.103.12), -0104 (reachable panic in CRL parsing, ≥0.103.13), -0382 ("may accept distrusted intermediates", 2026-10-20, ≥0.103.16) — [rustsec rustls-webpki](https://rustsec.org/packages/rustls-webpki.html)
- zip: RUSTSEC-2026-0367/-0368/-0369/-0429/-0545/-0546/-0547 (SUID preservation, symlink escapes, AES MAC not checked on short data, legacy decoders preallocating the declared size; patched ≥9.0.0) and -0548 (`ZipStreamReader` local-header vs central-directory names, ≥9.0.5) — [rustsec zip](https://rustsec.org/packages/zip.html)
- ttf-parser: RUSTSEC-2026-0192, "unmaintained", no patched version (2026-06-28) — [advisory](https://rustsec.org/advisories/RUSTSEC-2026-0192.html)
- ureq, roxmltree, feed-rs, reqwest, flate2: no advisories listed on rustsec.org package pages (checked 2026-12-09) — [ureq](https://rustsec.org/packages/ureq.html), [roxmltree](https://rustsec.org/packages/roxmltree.html), [feed-rs](https://rustsec.org/packages/feed-rs.html), [reqwest](https://rustsec.org/packages/reqwest.html)
- quick-xml (feed-rs's XML backend): RUSTSEC-2026-0194 (quadratic duplicate-attribute check) and -0195 (unbounded namespace allocation in `NsReader`, memory-exhaustion DoS), both patched ≥0.41.0 — [rustsec quick-xml](https://rustsec.org/packages/quick-xml.html)
- tokio (reqwest's runtime): RUSTSEC-2026-0384 (Interval race on 1.54.0) and -0386 (`AsyncFd` I/O safety) — [rustsec tokio](https://rustsec.org/packages/tokio.html)

**ureq vs reqwest**
- ureq 3.6.0 normal dependencies (all features listed): `ureq-proto`, rustls ^0.23.48, `rustls-platform-verifier`, `webpki-roots`, flate2, brotli-decompressor, cookie_store, `native-tls` (optional), and others. No tokio or hyper — [crates.io deps](https://crates.io/api/v1/crates/ureq/3.6.0/dependencies). The ureq HEAD of 2026-12-08 is "Forward plain-HTTP requests through HTTP proxies" — [ureq commits](https://github.com/algesten/ureq/commits). ureq's default config reads proxy settings from the environment, and the repo disables that with `.proxy(None)` (`crates/acquisition/src/client.rs:7, 259`).
- reqwest 0.13.5 (2026-09-08) is the latest; it pulls hyper and tokio. hyper's advisories are historical (2016–2022) — [rustsec hyper](https://rustsec.org/packages/hyper.html).

**roxmltree vs feed-rs**
- roxmltree 0.21.2. HEAD 2026-11-14: "Do not resolve general entity references to parameter entities" (entity-handling hardening; no advisory) — [roxmltree commits](https://github.com/RazrFalcon/roxmltree/commits). The repo sets `allow_dtd: false` (`crates/parsers/src/adapters/syndication.rs:149`).
- feed-rs 3.1.0 (2026-11-26) depends on quick-xml ^0.42.0, ammonia ^4.2.5 (HTML sanitizer), regex, url, uuid, jiff ^1, mediatype and siphasher — [crates.io deps](https://crates.io/api/v1/crates/feed-rs/3.1.0/dependencies), [feed-rs releases](https://github.com/feed-rs/feed-rs/releases).

**rustc**
- Latest stable is rustc 1.100.1 (20ddd0171, 2026-11-25); channel manifest date 2026-11-27 — [channel-rust-stable.toml](https://static.rust-lang.org/dist/channel-rust-stable.toml). The repo's `rust-toolchain.toml:2` says `channel = "1.94.1"`. Design `config/dependencies.json` `rust.minimum_rustc` is "1.96.1", and design 06:74 says "minimum 1.96.1 selected due to feed-rs".

### Inferences
- The ureq choice (docs/08:86) is supported by the evidence: a smaller dependency tree with no async runtime, rustls at the same patched version, and no advisories. Its environment proxy default is a trap the repo already closes. Keep `default-features = false` so `native-tls`, cookies and `rustls-platform-verifier` stay out (`native-tls` is also banned in `deny.toml`).
- The roxmltree choice (docs/08:87) is also supported. feed-rs's 2026 risk came through quick-xml (two DoS advisories, fixed in 0.41). feed-rs adds ammonia and regex, which a data-only parser does not need. The design's reason for rustc ≥1.96.1 was feed-rs, and it no longer applies; the toolchain floor should be set by the actual crates. Still, 1.94.1 is six releases behind latest, and docs/08 C7 says the station "tracks the newest stable release of every dependency". Under AGENTS.md ("the code is wrong unless docs/08 records the decision"), this needs either a toolchain bump or a docs/08 entry.
- `jiff = "=0.2.24"` is an exact pin on a superseded major version. Because it carries the tz database (`docs/09-deployment.md:156`), an old pin means stale time-zone rules. This is a correctness issue rather than a security one.
- The ttf-parser ignore is reasonable only while fonts are hash-pinned. A move to skrifa (or fontdue's successor) removes it.
- Adopting cargo-vet with imported audit sets, as Springtale does, would close the SCVS-style "review dependency changes" control (06:55) with tooling.

### Gaps
- `cargo deny` / `cargo audit` were not executed this session, so "patched" means a version comparison against the advisory ranges.
- Whether the repo's ureq features exclude `rustls-platform-verifier` and brotli was not read in full (`crates/acquisition/Cargo.toml` shows `default-features = false`; the feature list was truncated).

## 4. File spool vs Unix-socket IPC between privilege-separated services

### Takeaway
The spool has strong prior art (Maildir and the Postfix/qmail queue designs) and matches the design's guarantees through atomic rename, single-writer directories, ACL-based peer identity, bounded backlog and idempotent consumers. Its weaknesses: no kernel-attested peer identity per message (any process with write access to the directory is "the broker"), polling latency, inode and disk exhaustion as the DoS surface, and race classes around symlinks and `.tmp` names. Unix sockets give `SO_PEERCRED` and backpressure, but they add a framing parser and connection state at every trust boundary. TCASVS V3.5.4 and V4.3.4 are satisfied by the spool only if directory ACLs are tight and every record is schema-validated, which the repo does.

### Cited Findings
- Repo decision C6: "A file spool replaces the AF_UNIX JSON IPC … Bounded messages: one fetch body per spool file, at most 8 unconsumed per source … Idempotence on `(source_id, record_id, digest)`. Durable acknowledgement: the parser's verdict in `spool/acks/` … Peer checks come from directory ownership and filesystem ACLs instead of `SO_PEERCRED` … A socket protocol would add a framing parser between trust domains for no extra property. The one socket left is the media stream to the transmitter." (`docs/08-runtime-layout.md:84`). Write-to-tmp + rename, delete only after durable commit, one writer per directory (`docs/08-runtime-layout.md:37`); backlog limit and `spool_backlog` failure (`:223`); rejected/quarantine retention (`:228-231`). The design's own text asks for "permission-controlled Unix sockets with peer identity checks and bounded messages; do not rely on AF_UNIX alone" (06:91).
- Kernel facts that bear on the choice: systemd's filesystem protections "do not affect the ability … to connect to … AF_UNIX sockets", while pathname sockets remain reachable inside `PrivateNetwork` — [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html). A spool directory, by contrast, is governed purely by `ReadOnlyPaths`/`ReadWritePaths`/`InaccessiblePaths` plus POSIX permissions (`nix/module.nix:209-215`).
- TCASVS V2.4.7: IPC objects must "use restrictive security descriptors". V3.5.4: sensitive IPC must use "authenticated, encrypted channels rather than world-readable shared files or environment variables". V4.3.4: no deserialization "from unauthenticated or integrity-unverified IPC sources … well-defined schema with strict typ[ing]" — [TCASVS V2](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x11-V2-Build-Deployment-and-Environment-Hardening.md), [V3](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x12-V3-Data-Storage-and-Protection.md), [V4](https://github.com/OWASP/TCASVS/blob/9c05d7ae8d7a5934688f8e396444c9e0b25a2074/5.0/en/0x13-V4-Code-Quality-and-Exploit-Mitigation.md)
- `DynamicUser=` warning against sharing files across units and passing directory fds over AF_UNIX — [systemd.exec](https://www.freedesktop.org/software/systemd/man/latest/systemd.exec.html)
- Socket prior art in the reviewed repos: open-sesame `core-ipc` and Rekindle `rekindle-ipc` (postcard frames over a Unix socket, `SO_PEERCRED` bound into a Noise IK prologue, length checked before allocation, 16 MiB cap). Springtale's `LocalTransport` (0600 socket, length-delimited JSON, no peer-credential check seen) — earlier review §Rekindle, §open-sesame, §Springtale; Rekindle `crates/rekindle-ipc/src/lib.rs:9` ("Adapted from `open-sesame/core-ipc`"), `:37` (`#![forbid(unsafe_code)]`).
- Spool prior art: Maildir (tmp→new by rename, unique names, no locking) and Postfix (maildrop/incoming/active queues with mutually distrusting processes). I could not fetch either primary page this session (cr.yp.to returned a parse error, postfix.org returned 402), so this rests on general knowledge and is unverified here.

### Inferences
Trade-offs (my synthesis):

| Property | File spool (repo) | Unix socket + SO_PEERCRED |
|---|---|---|
| Peer identity | Directory owner/ACL; per-file `st_uid` can be checked but is not kernel-attested at read time | Kernel-attested UID/PID per connection |
| Parser surface at the boundary | The record format only (JSON/JSONL, schema-validated) | Framing + record format + connection state machine |
| Crash and restart | Survives reboot; replay is idempotent; no reconnect logic | Needs reconnect, in-flight loss handling, and an ack protocol on top |
| Backpressure | Counted backlog (8/source) and disk quotas; producer must check | Natural (blocking writes / bounded channel) |
| DoS surface | Disk/inode exhaustion, many small files; handled by ENOSPC policy (`docs/08:131`) and retention | Memory per connection, slow-loris readers |
| Races | Symlink/hardlink planting, `.tmp` reuse, TOCTOU on rename; mitigated by single writer, `O_NOFOLLOW`, 0077 umask | Socket path squatting before bind; mitigated by RuntimeDirectory |
| Latency | Polling or inotify; seconds is fine for feeds | Sub-millisecond |
| Audit and forensics | Files are evidence; `spool/rejected` retained | Needs explicit logging |
| Media (30 fps FLV) | Unsuitable | Suitable; the repo keeps a socket here |

- For PacketWeather's data path (minutes-scale feeds, evidence retention, crash-safe replay), the spool is the better fit, and C6's "no extra property" claim holds if three conditions are met: (a) each spool directory is writable by exactly one service user; (b) consumers open with `O_NOFOLLOW` and check the file owner and type (regular file, expected uid); (c) every record is fully validated, as V4.3.4 requires. Condition (a) is enforced via `nix/state-access.nix` and the check in `docs/09-deployment.md:133`. I did not verify (b) in code.
- What the spool cannot do and the socket could: attest which process wrote a given file. Under the design's adversary model ("compromised worker"), a compromised broker can write anything into `spool/raw/`, and so could a socket-connected broker. The parser's schema checks and quarantine are the real defence either way.
- The media socket to the transmitter is the one boundary where design 06:91 applies directly. Its peer check (socket mode/ACL, ideally plus `SO_PEERCRED` uid == playout) should be verified.

### Gaps
- No primary-source page for Maildir/Postfix was retrieved this session.
- I did not read the spool reader code for `O_NOFOLLOW` and owner checks, or the transmitter socket's peer check.

## 5. ScopeCreep repos: current state, reuse value and risks

### Takeaway
None of the four should become a runtime dependency. PacketWeather already has its own rustls RTMPS client that reads the key from `$CREDENTIALS_DIRECTORY` and refuses `--stream-key` on argv, so SpiritStream's two blocking defects (key in ffmpeg argv, unverified RTMPS) matter only if SpiritStream is adopted as the final hop, as `docs/handoff-spiritstream.md` proposes. Both defects are still present at SpiritStream's local HEAD `ea1c6ceb` (2026-12-09). The transferable value is patterns: open-sesame's sandbox and unit hardening (GPL-3.0), Springtale's supply-chain and fetch-policy conventions (MIT), and Rekindle's lifecycle and IPC lower layers (MIT/Apache).

### Cited Findings
**SpiritStream** (local `a local SpiritStream checkout`, branch `1.2.5-clean-up`, HEAD `ea1c6ceb` 2026-12-09 "refactor(api): axum 0.8 and utoipa 5"; 405 commits ahead of `origin/main`. GitHub `main` is still `edaf1919` of 2026-02-24, and the local HEAD is not on any remote-tracking branch, so it is effectively unpublished. There are 82 uncommitted working-tree changes.)
- Now a Cargo workspace (`crates/{models,traits,api,safety,secrets,media,integrations,core,studio-obs,platforms,daemon-client,mcp,test-support,transport-http,transport-cli,transport-veilid}`), licence `GPL-3.0-only`, `unsafe_code = "deny"`, `undocumented_unsafe_blocks = "deny"`, `rust-version = "1.81"`, toolchain 1.94.1 (`Cargo.toml:38`, `rust-toolchain.toml`). The recent commits clear RustSec advisories, pin cargo-deny and add a panic-free parser gate (`git log` 999e918a, 9230fccb). `deny.toml` and `supply-chain/` are present. There are no `*.nix` or `.service` files tracked; deployment is `deploy/{compose,docker,helm}`.
- Key in argv, still present: `build_target_tee_leg` resolves the key and calls `PlatformDirectory::build_url_with_key(…, &resolved_key)`, then formats it into the `tee` leg — `crates/media/src/ffmpeg_handler/args/group_args.rs:326-345` @ea1c6ceb.
- Silent fallback, still present: `resolve_stream_key` returns `key.to_string()` (the literal `${VAR}`) when the variable is missing, after only a `log::warn!` — `crates/media/src/ffmpeg_handler/args/mod.rs:270-290` @ea1c6ceb.
- RTMPS unverified, still present: `add_rtmp_options` appends only `timeout`, `rtmp_buffer`, `tcp_keepalive` and `rtmp_live`. There is no `tls_verify` or `ca_file` anywhere in the file — `group_args.rs:96-125` @ea1c6ceb (grep for `tls_verify|ca_file|verifyhost` returned nothing).
- Secrets now have a `SecretStore` with `encrypted_file_store.rs`, `os_store.rs`, `root_key.rs` and `file_resealer.rs` (`crates/secrets/src/secret_store/`) plus xtask boundary checks (`xtask/src/boundaries/secret_store_*.rs`).

**Springtale** (local `main` = GitHub HEAD `c984eec`, 2026-09-06/07; no new commits since the earlier review; MIT)
- Unchanged from the earlier review: capability manifest + `CapabilityChecker`, `safe_http` (rustls-only, 30 s/5 s timeouts, follows up to 5 redirects), host-only allow-list with no body cap and no per-hop redirect recheck, `RateLimiter`/`CircuitBreaker`, cron/backoff scheduler, and strong supply-chain conventions (deny.toml bans, cargo-vet imports, VEX per ignore, 12 workflows, fuzz targets) — earlier review §Springtale. Its `CapabilityChecker` has an `Interactive` approval policy, which conflicts with PacketWeather's no-human-at-runtime rule.

**Rekindle** (local branch `wt/route-import-reuse`, HEAD `bee5978be` 2026-12-09 "WIP cut 1 … (local only, not for push)"; `origin/main` `4077056` 2026-11-27 "Licence: LICENSE-APACHE's notice filled in"; licence `MIT OR Apache-2.0` on both)
- `rekindle-ipc` still says "Adapted from `open-sesame/core-ipc`" (`crates/rekindle-ipc/src/lib.rs:9`) and is `#![forbid(unsafe_code)]` (`:37`). It now has `media_channel.rs`, `noise_resolver.rs`, `host_api.rs` and `event_router.rs` with test files (git ls-files). The earlier review's licence-provenance question (GPL-3.0-only origin, permissive distribution) is unresolved; the 2026-11-27 licence commit fills in the Apache notice but makes no statement on provenance.
- `rekindle-lifecycle` (task scopes with `shutdown(deadline)`, FSM) is still the cleanest permissive candidate — earlier review §Rekindle.

**open-sesame** (GitHub; HEAD `3b2113c456` 2026-12-03 "chore(release): 1.27.1"; latest release v1.27.1; GPL-3.0-only — [releases](https://github.com/ScopeCreep-zip/open-sesame/releases))
- No change since the earlier review: Landlock (ABI ≤10, best effort with gap reporting) then seccomp kill-on-violation from declared capabilities, AF_UNIX-only seccomp, sd_notify/watchdog, hardened user units (`ProtectSystem=strict`, `RestrictAddressFamilies=AF_UNIX`, `WatchdogSec=30`), memfd_secret allocator, and a Home Manager module but no NixOS module. The shipped units have no `LoadCredential` — earlier review §open-sesame.

**PacketWeather's own transmitter (for comparison)**
- Reads `$CREDENTIALS_DIRECTORY/stream-key` (`crates/transmitter/src/key.rs:13-14`), requires mode 0600 or stricter (`crates/transmitter/src/main.rs:32-33`), and rejects `--stream-key`/`--key` with "the stream key cannot be passed on the command line" (`main.rs:120-122`). It uses an in-process RTMP client over a rustls `ClientConfig` (`crates/transmitter/src/rtmp.rs:17, 517-527`; `tls.rs`).

### Inferences
- **SpiritStream reuse value: low, and negative as a final hop until fixed.** The handoff's requirements (`docs/handoff-spiritstream.md:22-47`) remain unmet at `ea1c6ceb`. ffmpeg's RTMPS also offers no way to pass the key except inside the URL. A compliant SpiritStream hop would therefore need either a key-free loopback relay that injects the key itself, or an in-process RTMP client, which is what PacketWeather already has. On current evidence, the cheaper path is to keep PacketWeather's transmitter as the final hop and treat SpiritStream as an optional multi-destination fan-out downstream of a local ingest, outside the key's trust domain. The `${VAR}`-literal fallback also breaks the repo's "no silent fallbacks" rule. Licence: GPL-3.0-only, so copy nothing unless PacketWeather is GPL. Process separation over a socket is aggregation (earlier review).
- **Springtale: medium value as conventions (MIT, copyable).** Take `deny.toml` structure, cargo-vet import sets, VEX-per-ignore and fuzz-target ideas (URL allow-list, IPC frame). PacketWeather's broker already exceeds `safe_http` on redirects, body caps and public-IP checks. Do not take `Interactive` capability approval.
- **Rekindle: low to medium value.** `rekindle-lifecycle` patterns (bounded shutdown, structured task scopes) fit a long-running unattended station. `rekindle-ipc` is relevant only if the media socket gets a framed control channel, and the licence provenance should be confirmed with the maintainers first. The default branch is churning (local-only WIP commits).
- **open-sesame: high value as a design reference, nil as code unless GPL.** Its per-daemon Landlock+seccomp derivation from declared capabilities goes further than systemd's `SystemCallFilter=@system-service`. For the parser (the Rule-of-2 hotspot: untrusted input, native deps such as zip and flate2), an in-process Landlock layer, built with the permissive `landlock` crate, would add defence in depth beyond the unit sandbox. The syscall `Supervisor` approach is a good way to derive a tight per-unit `SystemCallFilter` allow-list.
- **Cross-cutting risk:** all four repos change fast. SpiritStream's and Rekindle's working HEADs are local and unpublished, so any reuse must pin a published commit. All flakes depend on the third-party `konductor` flake (earlier review); PacketWeather's direct nixpkgs input avoids that.

### Gaps
- open-sesame was not re-read beyond releases and HEAD; findings rest on the earlier review at the same commit `3b2113c`.
- I did not check whether SpiritStream's uncommitted changes (82 files, including `ffmpeg_handler/relay/spawn.rs`) touch key handling, because only committed HEAD was reviewed.
- Rekindle `origin/main` vs the earlier review's default branch (`codex/communities-merge-cli-claude-remote` @207a582) was not diffed.

## Implications for PacketWeather

1. **Standards pins stand.** ASVS 5.0.0, TCASVS 5.0.2 @9c05d7a and SCVS 1.0 are all current. Map controls to TCASVS V1.3.1, V2.4.1/2.4.2/2.4.6/2.4.7, V3.5.4, V4.1.7/4.3.4/4.6.6, V6.1.x, and ASVS 13.2.4–6, 15.3.2, 12.3.2, 5.2.1/5.2.3/5.2.5, 1.5.1/1.5.3 and 13.3.x. Mark ASVS V3, V4 (server), V6–V10 and V17 not applicable. Do not cite the ASVS "Bleeding Edge" release.
2. **Record the spool's security argument against TCASVS.** C6 (docs/08:84) should name V2.4.7 (directory ACLs as the "security descriptor"), V3.5.4 (spool data is not sensitive; credentials never pass through it) and V4.3.4 (owner-checked files plus full schema validation). Verify in code that spool readers use `O_NOFOLLOW` and check the owner and regular-file type. Verify that the transmitter's media socket enforces the playout UID (design 06:91).
3. **Systemd additions to evaluate:** `ProtectProc=invisible` + `ProcSubset=pid`, `SocketBindDeny=any`, `RestrictFileSystems=`, and `RestrictNetworkInterfaces=` in the online namespaces. Keep static users and do not adopt `DynamicUser` for spool participants. Test `PrivateUsers=` before adopting it. `NFTSet=` is at most a second, host-side egress layer.
4. **Upgrades:** keep `system.autoUpgrade` off, or if unattended patching is wanted, use `operation = "boot"` within a window plus a custom health-check unit that rolls back. nixpkgs offers no health-gated rollback. Plan the 27.05 move before 26.11 EOL on 2027-06-30.
5. **SBOM:** add sbomnix (runtime and `--buildtime`, plus `provenance` for SLSA v1.0) or bombon (CycloneDX 1.7, with `passthruVendoredSbom.rust`) over the appliance closure. Consider moving `cargo-cyclonedx` output from spec 1.5 to the newest the tool supports.
6. **Supply chain:** the lockfile is current and patched for rustls, rustls-webpki, zip, ureq and roxmltree. Fix or record three things: (a) rustc 1.94.1 vs design minimum 1.96.1 vs latest 1.100.1 (a design–code disagreement with no docs/08 entry); (b) `jiff =0.2.24` vs 1.1.1 (stale tzdb); (c) tiny-skia 0.11.4 → 0.12.0 and symphonia 0.5.5 → 0.6.1 under C7's "track newest stable" policy. Consider adding cargo-vet. Keep the RUSTSEC-2026-0192 ignore tied to hash-pinned fonts.
7. **ureq and roxmltree stand,** on dependency-surface and advisory-history grounds. Keep `.proxy(None)`, `max_redirects(0)` and `allow_dtd: false` as tested invariants. Confirm the broker connects to the validated IP rather than re-resolving (SSRF cheat sheet, DNS rebinding).
8. **ScopeCreep:** do not route the stream through SpiritStream until it reads the key from a file without argv exposure, fails closed on a missing key, and verifies RTMPS certificates. None of these is fixed at `ea1c6ceb`. PacketWeather's own rustls transmitter already meets all three. Borrow conventions from Springtale (MIT) and lifecycle patterns from Rekindle (MIT/Apache, pending IPC provenance). Use open-sesame (GPL-3.0-only) as the design reference for a Landlock+seccomp layer in the parser and broker, implemented with the permissive `landlock`/`seccompiler` crates rather than copied code.
