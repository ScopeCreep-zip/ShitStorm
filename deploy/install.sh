#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 2 || ! $1 =~ ^[a-zA-Z0-9][a-zA-Z0-9._-]*$ ]]; then
    printf 'Usage: %s RELEASE_ID BINARY_DIRECTORY\n' "$0" >&2
    exit 2
fi
if [[ $(uname -s) != Linux || $EUID -ne 0 ]]; then
    printf 'Run this installer as root on the Linux station.\n' >&2
    exit 1
fi

release=$1
bin_dir=$2
base=/opt/station
release_dir=$base/releases/$release
deploy_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_dir=$(dirname -- "$deploy_dir")
binaries=(station-broker station-parser station-newsroom station-playout
          station-tts station-transmitter station-render stationctl)
services=(station-broker station-parser station-newsroom station-playout
          station-tts station-transmitter)
declare -A service_uids=([station-playout]=47180 [station-transmitter]=47181)
socket_group=station-playout-socket
assets=(config production intelligence assets)
units=/etc/systemd/system
nologin=/usr/sbin/nologin

if [[ -e $release_dir || -L $release_dir ]]; then
    printf 'Release already exists: %s\n' "$release_dir" >&2
    exit 1
fi

for binary in "${binaries[@]}"; do
    if [[ ! -f $bin_dir/$binary || ! -x $bin_dir/$binary ]]; then
        printf 'Missing executable: %s/%s\n' "$bin_dir" "$binary" >&2
        exit 1
    fi
done
for asset in "${assets[@]}"; do
    if [[ ! -d $repo_dir/$asset ]]; then
        printf 'Missing data directory: %s/%s\n' "$repo_dir" "$asset" >&2
        exit 1
    fi
done
if [[ ! -x $nologin ]] || ! command -v systemd-tmpfiles >/dev/null; then
    printf 'The installer requires nologin and systemd-tmpfiles.\n' >&2
    exit 1
fi

if ! getent group station >/dev/null; then
    groupadd --system station
fi
if ! getent group "$socket_group" >/dev/null; then
    groupadd --system "$socket_group"
fi
IFS=: read -r _ _ socket_gid socket_members < <(getent group "$socket_group")
if [[ -n $socket_members && $socket_members != station-playout ]] \
    || getent passwd | awk -F: -v gid="$socket_gid" '$4 == gid { found = 1 } END { exit !found }'; then
    printf 'The %s group must be reserved for station-playout supplementary access.\n' "$socket_group" >&2
    exit 1
fi

for service in "${services[@]}"; do
    expected_uid=${service_uids[$service]:-}
    if entry=$(getent passwd "$service"); then
        IFS=: read -r _ _ uid _ _ account_home account_shell <<< "$entry"
        if [[ $uid == 0 || $account_home != /nonexistent || $account_shell != "$nologin" ]] \
            || [[ $(id -gn "$service") != station ]]; then
            printf 'Existing account %s does not match the station service account.\n' "$service" >&2
            exit 1
        fi
        if [[ -n $expected_uid && $uid != "$expected_uid" ]]; then
            printf 'Existing account %s needs UID %s (see the deployment runbook).\n' "$service" "$expected_uid" >&2
            exit 1
        fi
    else
        uid_args=()
        if [[ -n $expected_uid ]]; then
            uid_args=(--uid "$expected_uid")
        fi
        useradd --system --gid station --no-create-home --home-dir /nonexistent \
            --shell "$nologin" "${uid_args[@]}" "$service"
    fi
done
usermod --append --groups "$socket_group" station-playout

install -d -m 0755 "$base/releases"
stage=$(mktemp -d "$base/releases/.install.XXXXXXXX")
cleanup() {
    if [[ -n $stage ]]; then
        rm -rf -- "$stage"
    fi
}
trap cleanup EXIT
install -d -m 0755 "$stage/bin" "$stage/share/station"
for binary in "${binaries[@]}"; do
    install -m 0755 -- "$bin_dir/$binary" "$stage/bin/$binary"
done
for asset in "${assets[@]}"; do
    cp -R -- "$repo_dir/$asset" "$stage/share/station/"
done
chmod -R a+rX,a-w -- "$stage/share/station"
chmod 0755 "$stage"

install -D -m 0644 "$deploy_dir/station-tmpfiles.conf" /etc/tmpfiles.d/station.conf
systemd-tmpfiles --create /etc/tmpfiles.d/station.conf

for service in "${services[@]}"; do
    install -m 0644 "$deploy_dir/systemd/$service.service" "$units/$service.service"
done
install -m 0644 "$deploy_dir/systemd/station.target" "$units/station.target"
for slice in station station-air station-bulk; do
    install -m 0644 "$deploy_dir/systemd/$slice.slice" "$units/$slice.slice"
done
install -D -m 0644 "$deploy_dir/systemd/10-hardening.conf" \
    "$units/station-.service.d/10-hardening.conf"
install -D -m 0644 "$deploy_dir/systemd/station-playout.service.d/20-encoding.conf" \
    "$units/station-playout.service.d/20-encoding.conf"
install -D -m 0644 "$deploy_dir/host/50-station-journal.conf" \
    /etc/systemd/journald.conf.d/50-station-journal.conf
install -D -m 0644 "$deploy_dir/host/50-station-watchdog.conf" \
    /etc/systemd/system.conf.d/50-station-watchdog.conf

mv -T -- "$stage" "$release_dir"
stage=
if [[ ! -e $base/current && ! -L $base/current ]]; then
    ln -s "releases/$release" "$base/current"
fi

systemctl daemon-reload
printf 'Installed %s. See deploy/README.md for activation.\n' "$release_dir"
