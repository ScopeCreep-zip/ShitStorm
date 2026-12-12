# Handoff to SpiritStream: requirements for carrying PacketWeather to Twitch

PacketWeather (this repository) will use SpiritStream as the final hop to
Twitch. A read-only review of SpiritStream at commit `ea1c6ceb` found two
problems that block this. Both break PacketWeather's secret rule and its
design requirement (design/PacketWeather-v0.21/04-production.md: "avoid a
child-process command line containing secrets"; TLS-verified RTMPS egress).

## 1. Stream key ends up in ffmpeg's argv

`crates/media/src/ffmpeg_handler/args/group_args.rs:331-345`
(`build_target_tee_leg`) resolves the key and builds the target URL with
the key embedded (`build_url_with_key`). That URL goes into ffmpeg's tee
argument, so the key is visible in `/proc/<pid>/cmdline`, `ps` and any
process-accounting or crash log.

`crates/media/src/ffmpeg_handler/args/mod.rs:270-290`
(`resolve_stream_key`) accepts `${VAR}` and reads the key from the
environment. If the variable is missing, it logs a warning and **returns
the literal `${VAR}` text as the key**, then connects with it.

Required:
- The key must never be in argv or the environment of any process. Read
  it from a file, for example a systemd `LoadCredential=` path such as
  `$CREDENTIALS_DIRECTORY/stream-key` (mode 0400), and hand it to the
  egress without putting it on a command line. Options: an in-process
  RTMP client, or a relay that adds the key itself so the ffmpeg child
  only ever sees a key-free loopback URL.
- A missing or empty key is an error: refuse to start that target. Never
  fall back to the literal reference.
- The key never appears in logs, `Debug` output, error strings,
  telemetry or API responses.

## 2. RTMPS certificates are not verified

`crates/media/src/ffmpeg_handler/args/group_args.rs:104-120`
(`add_rtmp_options`) sets only timeout, buffer, keepalive and live
options. No `tls_verify=1` or `ca_file=` is passed, and ffmpeg's TLS
protocol does not verify peers by default. Anyone on the path can
impersonate the ingest and capture the key.

Required:
- RTMPS egress verifies the server certificate and host name against a
  pinned CA bundle (`tls_verify=1`, `ca_file=<bundle>`, `verifyhost`), or
  uses an in-process TLS client (rustls) that verifies by default.
- FFmpeg's protocol documentation (9.1) states that with the OpenSSL
  TLS backend `tls_verify=1` checks the certificate chain but not the
  host name, so ffmpeg flags alone are not enough on that backend.
  Verify the build's TLS backend, or use an in-process rustls client.
- A test against a TLS endpoint with a wrong or self-signed certificate,
  and one with a valid certificate for a different host name, must both
  fail to connect.

## 3. Interface PacketWeather needs from SpiritStream

- **Ingest.** PacketWeather playout produces FLV (H.264 1080p30 + AAC
  48 kHz, design/PacketWeather-v0.21/production/transmission-profile.json).
  Today it writes this to a Unix socket. SpiritStream listens on loopback
  RTMP/SRT. Either accept a Unix-socket or stdin FLV ingest, or confirm
  loopback RTMP on 127.0.0.1 with no external bind.
- **Copy mode.** Pass the encoded stream through without re-encoding, so
  that PacketWeather's measured loudness (-18 LUFS, -2 dBTP) and timing
  survive.
- **Unattended operation.** Headless start under systemd, automatic
  reconnect with backoff, and a status and stop interface usable from a
  CLI (PacketWeather's `stationctl`).
- **NixOS.** A NixOS module or a package that can run as its own
  unprivileged identity with only egress to the Twitch ingest allowed.
