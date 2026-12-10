# Debian and other systemd Linux hosts

Use a dedicated x86_64 Linux host with cgroup v2, systemd 252 or later and a local POSIX ACL-capable state filesystem. Install FFmpeg, SQLite runtime libraries, CA certificates and time synchronization. On an Intel VA-API host also install libva utilities and the appropriate Intel media driver. Check the [deployment runbook](../docs/09-deployment.md) for the host probe, dry-run checks and release gates.

## Build and stage

Build on Linux with an edition 2024-capable Rust toolchain, using the same reviewed checkout for binaries and data. Debian's system Rust toolchain may be older than the workspace requires.

```sh
cargo build --locked --release --workspace --bins
sudo bash deploy/install.sh RELEASE_ID target/release
```

Use a unique release ID from the approved build. The installer creates the daemon accounts, state directories and ACLs, and root-owned releases under `/opt/station/releases/`. Playout and the transmitter use UIDs `47180` and `47181`, respectively. On first install the installer links `/opt/station/current` to the staged release. Later invocations stage the binaries and data and update the shipped unit files while preserving the active release pointer and operator drop-ins.

For an upgrade from the earlier layout, follow the [state and account migration](../docs/09-deployment.md#upgrade-an-earlier-deployment). Remove any locally installed copies of the retired `station-render.service` and `stationctl.service` and their drop-ins after backing up the unit configuration.

Configure the host firewall to deny unsolicited IPv4 and IPv6 inbound connections. Use a local console or private management network with key-only SSH and root login disabled. Enable time sync using the host's approved time sources, for example with `systemd-timesyncd` installed and `sudo timedatectl set-ntp true`. The installer sets journal retention and a 30-second hardware watchdog. Verify watchdog compatibility before rebooting, and remove or override its host drop-in if a different supervisor owns the watchdog. Reboot under supervision to apply the manager and journal settings.

## Start in dry-run

Before enabling the target, review `systemctl cat` for any inherited operator overrides and confirm that the transmitter still uses `--dry-run` and no credential. Verify the installed units, then start the dry-run target:

```sh
sudo systemd-analyze verify /etc/systemd/system/station*.service /etc/systemd/system/station.target
sudo systemctl start station.target
```

Check both health files and the journal as described in the runbook. After a successful dry-run, `sudo systemctl enable station.target` enables unattended startup. The broker is offline by default. Enable the TTS worker only with approved offline assets using `sudo systemctl add-wants station.target station-tts.service` and `sudo systemctl start station-tts.service`. Run `station-render` and `stationctl` from `/opt/station/current/bin/`.

## Apply reviewed live settings

Follow the runbook to provision the protected credential, build and verify each network namespace, and run the emergency stop before editing. Prefer `sudo systemctl edit station-transmitter.service` to keep operator settings separate. Replace the ingest ID placeholder with a reviewed endpoint ID. A missing or empty key fails the unit and logs why, rather than skipping the start or falling back to dry run.

```ini
[Unit]
Wants=network-online.target
After=network-online.target

[Service]
PrivateNetwork=no
NetworkNamespacePath=/run/netns/station-transmitter
IPAddressDeny=
RestrictAddressFamilies=
RestrictAddressFamilies=AF_UNIX AF_INET AF_INET6
LoadCredential=stream-key:/run/secrets/station/stream-key
ExecStartPre=/bin/sh -c 'test -s %d/stream-key || { echo "station-transmitter: the stream-key credential is missing or empty; live transmission refuses to start" >&2; exit 1; }'
ExecStart=
ExecStart=/opt/station/current/bin/station-transmitter --config /opt/station/current/share/station --state /var/lib/station --socket /var/lib/station/run/transmitter/transmit.sock --socket-mode 660 --peer-uid 47180 --health-file /var/lib/station/run/transmitter/transmitter-health.json --ingest REVIEWED_INGEST_ID
```

For approved broker sources, stage a release with `live_enabled: true` on the reviewed entries in `intelligence/source-registry.json`. Use the same network directives in a broker-only drop-in with `NetworkNamespacePath=/run/netns/station-broker`. For each source that needs a token, add `LoadCredential=SOURCE_ID:/run/secrets/station/SOURCE_ID` under `[Service]`, replacing `SOURCE_ID` with the registry ID. The broker finds the token via `CREDENTIALS_DIRECTORY` and uses the shipped `ExecStart`. Add dependencies on the local service that sets up each namespace and its egress restrictions. Reload systemd and verify the effective units before releasing the stop flag. Restart the broker if its policy changed, and start the transmitter only after explicit authorization.

The playout unit uses x264 and a private device namespace. After confirming VA-API on the actual machine, a playout-only drop-in can replace `--encoder x264` with `--encoder vaapi` or `--encoder auto` in its `ExecStart` and set:

```ini
[Service]
PrivateDevices=no
SupplementaryGroups=render
DevicePolicy=closed
DeviceAllow=/dev/dri/renderD128 rw
```

For another render node, set the same path in `DeviceAllow` and add it to `ExecStart` with `--vaapi-device`. Check the render group and device access under the actual unit. Keep the transmitter stop flag in place during smoke tests or a change of encoder.

## Change or roll back a release

Stop the broadcast as in the runbook, then stop `station.target`. Restore the approved unit files and drop-ins for the chosen release, keeping the configuration in dry-run while validating it. Confirm state compatibility or restore a consistent backup separately. To repoint the release symlink while the units are stopped:

```sh
sudo ln -sT releases/RELEASE_ID /opt/station/current.next
sudo mv -Tf /opt/station/current.next /opt/station/current
sudo systemctl daemon-reload
```

Start the dry-run target and verify it before resuming transmission. Restore policy and assets along with the binaries, and preserve credential revocations.
