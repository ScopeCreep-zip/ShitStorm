# 06 — Deployment and security

## Assurance scope

Target applicable TCASVS 5.0.2 (commit 9c05d7ae8d7a5934688f8e396444c9e0b25a2074) Level 2 controls for native services; use applicable ASVS 5.0.0 controls for network and backend behavior (including selected Level 3 availability requirements); target SCVS Level 2 for supply chain. These are engineering targets, not certification. Import official release inventories and record applicability, rationale, test evidence, reviewer and version/commit before claiming coverage. The accompanying CSV is a prioritized project control subset, not a complete OWASP checklist. References are in research.md and below.

## Assets and adversaries

Protect broadcast factual integrity and availability, host isolation, API and stream credentials, release integrity, editorial policy and operator authority. Assume a malicious or compromised source, adversarial article text, compromised dependency, local unprivileged user, compromised worker, network intermediary and operator error. Host administrator compromise is outside the isolation guarantee; treat it as an incident requiring rebuild. No offensive collection, active probing, arbitrary URL fetching or malware downloads are necessary to achieve the product goal.

| Threat | Control | Residual risk |
|---|---|---|
| Spoofed provider | TLS validation, registered identity, provenance | Legitimate provider compromise |
| Manipulated feed | Separate parser, schema, corroboration, publication gate | Coordinated false reporting |
| Repudiation | Source and policy version, revision and audit records | Privileged log alteration |
| Secret disclosure | Exclusive service identities, restricted secret storage, redacted logs | Host administrator compromise |
| Denial of service | Quotas, timeouts, bounded queues, last valid snapshots | Shared host or ISP outage |
| Elevation of privilege | OS-enforced isolation, scoped IPC, no generic commands | Kernel or runtime defects |
| Unauthorized output | Publisher owns promotion; transmit accepts only approved channel media | Trusted operator error |

## Network policy (deny by default)

| Principal | Allowed outbound | Allowed inbound | Data allowed |
|---|---|---|---|
| Acquisition broker | Registered HTTPS origins, approved DNS | Established replies; local scheduler requests | Public queries; source-specific credentials |
| Parser | No IP network | Authorized local IPC | Bounded response bodies |
| Newsroom/store/publisher | No IP network | Role-scoped local IPC | Typed observations, candidates, snapshots |
| Renderer/audio/encoder | No IP network | Authorized local IPC | Approved text, local assets, frames/audio |
| Transmitter | Approved Twitch ingest endpoints, approved DNS | Established replies; local media/control | Encoded media and stream authentication |
| Operator CLI | No external network | Local user session | Status and authorized commands |
| Update service | Approved artifact origins during maintenance only | Established replies | Signed release material |

No unsolicited public ingress; deny inbound listeners at host firewall. Enforce egress via separate service identities and OS/network policy, not solely client configuration. Approved destinations include scheme, host, port, permitted method/path and credential scope. Use managed resolution and verify destination policy at connection time; reject unexpected redirects and nonpublic addresses unless explicitly required and reviewed. Fail closed on invalid TLS; do not disable certificate checking. No secrets in URL query strings unless a provider strictly requires them and log redaction is verified. For CDNs with dynamic addresses, use a controlled broker/proxy enforcing origin identity and destination class rather than brittle static IP lists. Define explicit IPv4/IPv6 rules. Validate actual platform enforcement before enabling live providers. No network access for TTS or NLP; updates are a separate administrative action.

## Isolation and code quality

TCASVS V1.2.1–3 support a maintained, tested threat model; V2 and V4 cover deployment hardening and code quality. Apply the Rule of 2 concept: untrusted input plus memory-unsafe processing demands strong isolation. Rust does not eliminate native dependencies, unsafe blocks or driver exposure. Run parsers, codecs and rendering with limited filesystem permissions and distinct identities, no unnecessary privileges, bounded resources and no access to transmission secrets. Use OS service sandboxing where supported; verify sandbox effect with independent tests. For Linux consider systemd hardening, dedicated users, filesystem protections, network namespaces and MAC policy as appropriate; macOS requires separately validated controls. No production service should run as root. Restrict writable directories, disallow loading untrusted plugins/fonts/templates, use local pinned assets. Require review of unsafe code and FFI. Reject remotely supplied executable markup, commands, shaders and media files. Avoid shell interpolation and external process arguments controlled by feeds.

## Input and availability

ASVS 13.2.4–6 directly motivate external resource restrictions and documented connection budgets. OWASP SSRF and XXE guidance apply to acquisition and RSS parsing respectively. Disable XML external entities and DTD processing, cap nesting, fields, compressed/decompressed response sizes and records, enforce typed schema and UTF-8 normalization. Strip control characters and unsafe directional formatting where inappropriate; preserve legitimate international text. Do not fetch URLs embedded in articles. Render strings as data rather than markup. Validate at every privilege boundary, including media frame size and timestamps. Separate raw content from approved snapshots.

Resource limits are owned by config/runtime-profile.json; provider-specific stricter limits may be approved in the source registry. Stream frames have fixed negotiated dimensions and format. No unbounded retries, logs, storage or IPC queues. Apply backpressure or discard superseded data. Availability is not permission to bypass validation.

## Credentials and IPC

Keep provider keys in broker-scoped platform-backed storage and stream key in transmitter-scoped storage. No credential return in IPC, environment dumps, crash reports, command line arguments or broadcast text; assess the actual encoder/transmitter interface for exposure. Use authenticated local principals, explicit operation allowlists and authorization checks, socket filesystem ACLs and peer identity checks as supported. Encryption on local IPC depends on threat model; do not substitute encryption for access control. Rotate credentials after suspected exposure; document revocation and restart behavior. Avoid inventing cryptographic primitives.

## Editorial and speech boundary

Publication authority is separate from ingestion. A valid schema is not proof of truth. No runtime LLM or agent. Classical NLP yields candidate claims; offline TTS receives only approved text. Require evidence and applicable review for serious unconfirmed allegations. Treat source text as data. No arbitrary model paths, executable markup, credentials, network or tool access. Protect provenance, correction/expiry invalidation, caption semantics and public export. Verify model and voice rights, digests and resource limits.

## Supply chain and lifecycle

SCVS inventory 1.1–1.4 and SBOM 2.1–2.9 inform build inventories, automated SBOM creation, signing/verification and risk review. Include actual shipped native libraries, FFmpeg configuration, fonts, model/connector artifacts, and frontend packages if present. Pin toolchains and lockfiles, use controlled builds, review dependency changes, verify signed artifacts and provenance, document licenses and remediation deadlines. CI has minimal credentials and no production stream key. Separate release signing from untrusted pull request execution. Use NixOS/Nix as the deployment baseline; verify build reproducibility and runtime isolation. Record exceptions with expiry and owner. Security review is repeated on new destinations, IPC operations, dependencies, rendering or inference changes.

## NixOS appliance and release engineering

ScopeCreep • Proposed, not implemented or tested

## Decision and scope
NixOS is the reference production appliance (bare metal or VM); Nix on Linux and macOS is supported for development, not claimed to offer equivalent isolation. No container orchestrator, browser, agent, or desktop login is required. Native 1080p30 production and offline assets remain unchanged. Hardware encoding and GPU access must pass a hardware-specific review; CPU rendering is the initial isolation baseline. Use a currently supported pinned NixOS release and update it through reviewed lockfile changes. Use the selected Qotom reference host; renderer choice awaits benchmarks.

## Operator experience
Ship a flake exposing packages.default, packages.assets, an appliance image, apps.default (administrative CLI), devShells.default, nixosModules.default, nixosConfigurations.demo and checks. The demo must boot with synthetic data, no credentials and no internet. Production imports the module into a host-specific flake with hardware configuration and secrets provisioned separately. A published image is a later release artifact, not currently available. Installation requires explicit activation, source policy and stream credential provisioning. Broadcasting defaults off; local preview is safe by default.

On an existing NixOS host, the intended workflow is `nix flake check`, `nixos-rebuild build --flake .#station`, `sudo nixos-rebuild test --flake .#station`, then `sudo nixos-rebuild switch --flake .#station` after health verification. Run checks on the supported Linux build runner. These commands illustrate the planned host interface; a bootstrap development flake exists; the production host configuration does not. For one host prefer native NixOS tooling. Evaluate pinned deploy-rs only when remote deployment is needed; its connectivity rollback is not an application health check. Restrict management to local console or explicitly enabled private management network.

## Module contract
Expose station name/timezone/theme, enabled source IDs, 1920x1080/30 production profile, local asset package, schedule, optional hardware profile, transmission endpoint ID, runtime credential file, data retention and resource budgets. Module assertions reject live transmission without a credential reference or reviewed endpoint, arbitrary remote assets, agent execution, public administration and disabled isolation in production. Secrets are runtime paths represented as strings, not Nix path literals or derivation inputs. Keep machine-specific hardware, disk layout and management configuration outside the reusable application module.

## Reproducible engineering bootstrap

NixOS 26.11 is selected (released 2026-12-03, security maintenance through 2027-06-30). `flake.nix` is a development bootstrap, not a production image; no `flake.lock` exists because Nix is unavailable and external binary fetching is blocked here. On a connected build runner, resolve once with `nix flake lock`, verify `nix flake metadata --json`, record actual nixpkgs rev and narHash into dependencies.json, and commit reviewed lock. Then `nix develop --no-write-lock-file`, check `rustc -Vv` (minimum 1.96.1 selected due to feed-rs), `cargo generate-lockfile` after adding selected crates, `cargo test --locked`, `nix flake check --no-write-lock-file`. Cargo.lock must cover all actual crate dependencies before deployment; never invent checksums or use dummy fetch hashes. `cargo audit` and `cargo deny` over real lock, native closure inventory, plugin and voice versions, SBOM, release signing and rights gates remain mandatory. Lock is a build result, not a design document. A later security update is a reviewed lock change, not automatic dependency replacement.

The supplied `nix/modules/offline-worker.nix` is an unexecuted offline unit constructor with no default workers; it is not sufficient for networked units, shared IPC ACLs or GPU access. Do not enable a production station from this module. Use separate named static identities for cross-service sockets; dynamic identities in the constructor are suitable only for self-contained workers until shared ACL policy is implemented. No credentials in Nix store or service args. Production services remain off until config/release-gates.json is satisfied with real evidence.

## Repository layout
```
flake.nix
flake.lock
nix/packages/{station,assets}.nix
nix/modules/{default,services,network,credentials}.nix
nix/profiles/{demo,production}.nix
nix/hosts/example.nix
nix/tests/{boot,isolation,continuity,upgrade}.nix
nix/images/appliance.nix
```

## Runtime authority
Use individual service identities for fetch broker, parsers, editorial, publisher, playout, renderer, audio, encoder and transmitter. Combine processes only where the threat model shows identical privileges. The parser sees bounded raw records; publisher alone can approve snapshots; renderer sees only snapshots and local approved assets; transmitter receives encoded frames and its own credential. Use permission-controlled Unix sockets with peer identity checks and bounded messages; do not rely on AF_UNIX alone. No service may access the Nix daemon, systemd management socket, SSH agent, unrelated state or signing keys. No service runs as root. No live asset fetching. External data never controls production templates or network policy.

Use systemd mount and network namespaces, ProtectSystem=strict, ProtectHome, NoNewPrivileges, empty capabilities, PrivateTmp, restricted devices, UMask=0077 and explicit writable state directories. Offline units use PrivateNetwork and AF_UNIX only; exclude unnecessary inherited sockets. Restrict filesystem views and accessible IPC paths; read-only system mounts alone do not prevent connecting to sockets. GPU/encoder units get only required device nodes; do not assume PrivateDevices works with hardware encoding. Use cgroup memory, CPU and task limits with measured headroom; set restart/backoff and start limits. Treat systemd-analyze security as a review aid rather than proof. Add explicit tests for each unit's effective access.

## Operating-system network enforcement
Default deny unsolicited inbound traffic; management ingress is opt-in. Acquisition broker uses controlled DNS and TLS with hostname/certificate verification and reviewed source-specific destination/method policy. Enforce separate network namespaces and nftables paths for acquisition and transmission; production services have no IP network. Validate redirects and destination changes against policy; no arbitrary URLs from feeds. Transmission uses an approved encrypted Twitch ingest endpoint and no general web access. Host OS time synchronization and maintenance traffic are separately scoped and documented. Updates come from the deployment authority; runtime units cannot fetch updates. Do not equate DNS names with static IP firewall rules; document CDN/shared-IP limitations. Denied policy changes must not fall back to unrestricted networking. Test IPv4 and IPv6, DNS, local IPC and access to management endpoints independently.

## Runtime secret provisioning
Default integration: sops-nix with per-host age identity, encrypted files in a private operator configuration repository, root-only decryption keys and per-service runtime credentials. Alternatively support existing administrator-provisioned protected files. Use systemd LoadCredential where appropriate; applications read their credential directory, never pass stream keys in command-line URLs or environment variables. Review media library interfaces before enabling live transmission. Redact logs, crash reports and diagnostics. Rotate Twitch and provider credentials independently; never restore revoked credentials during rollback. Protect recovery keys separately; no signing or deployment keys on ordinary runtime services.

## Release pipeline
1. Review source, flake.lock, Cargo.lock, dependency changes and asset provenance. Reject unapproved artwork and runtime remote dependencies.
2. Build in an isolated Linux runner, without production credentials. Sandbox normal builds; explicitly control network-enabled fixed-output fetches. Pin all dependencies and fetch hashes. Rebuild selected releases independently and compare outputs; Nix alone does not guarantee bit reproducibility.
3. Run unit tests, parser tests, NixOS VM integration checks, dependency/KEV triage and license review. Inventory the application and host closures, native libraries and assets; produce SBOM and provenance linked to commit and output hashes.
4. Approve release in a protected signing stage. Sign Nix cache paths and release manifest; protect signing identity separately from untrusted PR builds. Pin trusted cache keys out of band. Keep require-sigs enabled, no trusted=true bypass, root-only trusted-users, restricted allowed-users and no automatic flake config acceptance. Content-addressed paths have different signature semantics; verify approved release identity independently.
5. Transfer approved closure from trusted cache or controller. Production does not build arbitrary Git HEAD or update its lockfile. Verify manifest, compatibility, approved release identity and rollback policy before privileged activation. Retain known-good generations and corresponding closures.
6. Activate staging/demo first, verify actual frame/audio output, source freshness, policy and process health, then activate production at a continuity boundary. A failed health gate rolls back application and configuration; preserve logs. Reboot-dependent OS upgrades have a separately scheduled window. Single host cannot guarantee gapless updates.

## State and recovery
Keep SQLite, approved snapshots, scheduling journal and logs outside the Nix store in private state directories. Use bounded retention and disk quotas. Back up SQLite with a consistent backup mechanism, not a naive copy of a live WAL database. Encrypt sensitive backups; test restore on a separate host. NixOS generation rollback does not roll back /var state; require backward-compatible schema migrations or tested coordinated restore. Keep prior compatible asset and snapshot formats. Revocation and security minimum versions override convenience rollback. Recovery target: restore last known good on-air output within 5 minutes after ordinary service failure (proposed; measure). Optional warm standby requires separate host identity and explicit single-transmitter fencing; not MVP.

## Host hardening
Dedicated host/VM, minimal installed services, no public SSH by default, password authentication disabled if SSH enabled, reviewed admin keys, local emergency stop, encrypted persistent storage where appropriate, firmware and OS patching. For UEFI x86 hardware consider Lanzaboote Secure Boot with protected keys and recovery procedure; Secure Boot does not by itself protect mutable storage or establish runtime integrity. TPM-based unattended unlock trades physical security for availability; choose by deployment threat model. No host GPU access from unrelated services. On macOS use a separate VM for Linux isolation testing; hardware acceleration passthrough is not assumed.

## Verification and release gates
NixOS VM tests use synthetic feed server and local mock ingest (no live keys). Verify offline boot, deny network for each production identity, approved acquisition only, blocked unexpected destinations, no unauthorized IPC or credential reads, no Nix daemon access, bounded malformed data handling, continuity on provider loss, service crash recovery, reboot recovery, signed release acceptance/rejection, backup restore and migration/rollback. Verify network policy externally as well as inside the guest. Hardware-specific test checks encoded 1080p30 output, CPU/GPU/memory, temperature and restart behavior; run 72-hour soak and planned session rollover. Test emergency stop and verify no further outbound media. Require evidence in security-controls.csv before production approval. No tests have been executed yet.

## Primary references
- NixOS manual: https://nixos.org/manual/nixos/stable/
- Nix configuration and trust: https://nix.dev/manual/nix/2.35/command-ref/conf-file
- NixOS VM testing: https://nix.dev/tutorials/nixos/integration-testing-using-virtual-machines.html
- systemd execution sandbox: https://www.freedesktop.org/software/systemd/man/latest/systemd.exec
- systemd resource controls: https://www.freedesktop.org/software/systemd/man/latest/systemd.resource-control
- sops-nix: https://github.com/Mic92/sops-nix
- deploy-rs: https://github.com/serokell/deploy-rs
- Lanzaboote: https://github.com/nix-community/lanzaboote
- OWASP SCVS: https://scvs.owasp.org/ ; ASVS: https://asvs.owasp.org/ ; TCASVS: https://github.com/OWASP/TCASVS

These controls extend the earlier project security matrix; exact upstream requirement IDs still require a pinned applicability review. No compliance claim.

## Hardware and deployment profile

Reference target: the user's Qotom Q7500UG6-P V1.2, expected Core i7-7500U (2C/4T), 16 GB DDR4, user-confirmed 250 GB primary SSD and visible 16 GB mSATA module. Verify CPU, storage topology, SSD health, actual usable bytes, Intel HD 620/VA-API encode support, firmware/microcode, UEFI Secure Boot and TPM, thermal behavior and watchdog/power recovery locally. Do not assume TPM or firmware maintenance is available. Use wired Ethernet, dedicated VLAN and restricted management; extra physical NICs are optional, not security boundaries. Disable unused Wi-Fi/ports. NixOS headless x86-64, builds elsewhere, one horizontal stream, bounded data retention, no continuous recording. `config/runtime-profile.json` owns budgets and acceptance targets. Use 250 GB disk, not a 1 TB purchase requirement. Prioritize playout/encoding with cgroups and bound bulk ingestion and single TTS worker. No host upgrade until benchmark indicates need.

## Additional service enforcement

Offline TTS, music decoder, CICM, claim resolver and export validator are restricted principals within the established trust domains. No Nix daemon or management socket access. Nix packages pin model/voice/asset hashes and licenses; TTS defaults disabled until approved. Site deployment is separate and has no access to station runtime or stream key.
