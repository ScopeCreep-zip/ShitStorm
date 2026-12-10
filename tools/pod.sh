#!/usr/bin/env bash
# Run the production NixOS configuration (nixosConfigurations.pod) in Docker on
# an Apple Silicon Mac, publishing to a local RTMP stand-in for the ingest.
# See docs/09-deployment.md "Local production pod".
set -euo pipefail

usage() {
    cat >&2 <<'EOF'
usage: tools/pod.sh up|down|logs|status|watch

  up      build the pod's NixOS system in the Nix builder container, then start
          the local ingest stand-in and the pod
  down    stop and remove the pod, the ingest and the builder (volumes are kept)
  logs    follow the journal of the station units
  status  show the station unit states and `stationctl status`
  watch   play the programme from the local ingest with ffplay
EOF
    exit 2
}

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

nix_image=nixos/nix:2.36.0
ingest_image=bluenviron/mediamtx:1.22.1
root_image=station-pod-root:1

builder=station-nix-builder
pod=station-pod
ingest=station-pod-ingest
network=station-pod-net
subnet=10.233.0.0/24
# Outbound internet for the broker's live fetches. The pod's own nftables
# policy admits only the broker and transmitter namespaces, each on its port.
egress_network=station-pod-egress
egress_subnet=10.234.0.0/24
pod_ip=10.233.0.2
# Must match services.station.localIngest in nix/pod.nix.
ingest_ip=10.233.0.10
ingest_app=live

nix_volume=station-nix
secrets_volume=station-pod-secrets
state_volume=station-pod-state
# A dummy key: it only names the stream path on the local stand-in.
stream_key='pod-local-preview'
system_link=/nix/var/station-pod/system
watch_url=rtmp://127.0.0.1:1935/$ingest_app/$stream_key
# The same stream as HLS, for a browser: the end-to-end tests play it in
# Chrome (e2e/broadcast). WebRTC would drop the AAC audio track.
hls_url=http://127.0.0.1:8888/$ingest_app/$stream_key/index.m3u8

pod_path=/run/current-system/sw/bin

log() {
    printf 'pod: %s\n' "$*" >&2
}

exists() {
    docker container inspect "$1" >/dev/null 2>&1
}

running() {
    [[ $(docker container inspect --format '{{.State.Running}}' "$1" 2>/dev/null) == true ]]
}

in_pod() {
    docker exec --env "PATH=$pod_path" "$pod" "$@"
}

ensure_volumes() {
    local volume
    for volume in "$nix_volume" "$secrets_volume" "$state_volume"; do
        docker volume inspect "$volume" >/dev/null 2>&1 || docker volume create "$volume" >/dev/null
    done
    # Provisioned like production: root-owned 0700 directory, 0600 file.
    printf '%s\n' "$stream_key" | docker run --rm --interactive \
        --volume "$secrets_volume:/secrets" "$nix_image" sh -euc '
            chown root:root /secrets
            chmod 0700 /secrets
            if [ ! -s /secrets/stream-key ]; then
                umask 077
                cat > /secrets/stream-key.new
                mv /secrets/stream-key.new /secrets/stream-key
            fi'
}

ensure_builder() {
    if running "$builder"; then
        return
    fi
    exists "$builder" && docker rm --force "$builder" >/dev/null
    log "starting the Nix builder container"
    # Privileged for the Nix build sandbox's namespaces. The tmpfs hides the
    # Cargo target directory from the path: flake source copy.
    docker run --detach --privileged --name "$builder" \
        --volume "$nix_volume:/nix" \
        --volume "$secrets_volume:/run/secrets/station:ro" \
        --volume "$repo:/src" \
        --tmpfs /src/target \
        --env NIX_CONFIG=$'experimental-features = nix-command flakes\nsandbox = true\nmax-jobs = auto\ncores = 0' \
        --workdir /src \
        "$nix_image" sleep infinity >/dev/null
}

build_system() {
    log "building nixosConfigurations.pod (first run compiles the workspace)"
    # --impure: live evaluation checks that the stream key file exists.
    docker exec "$builder" nix build --impure --print-build-logs \
        --out-link "$system_link" \
        "path:/src#nixosConfigurations.pod.config.system.build.toplevel"
}

ensure_root_image() {
    if docker image inspect "$root_image" >/dev/null 2>&1; then
        return
    fi
    log "creating the empty root image; the system comes from the /nix volume"
    docker exec "$builder" sh -euc '
        root=$(mktemp -d)
        mkdir -p "$root/etc" "$root/nix" "$root/root" "$root/var" \
            "$root/dev" "$root/proc" "$root/sys" "$root/run" "$root/tmp"
        tar -C "$root" -cf - .' |
        docker import \
            --change "ENTRYPOINT [\"$system_link/init\"]" \
            --change 'STOPSIGNAL SIGRTMIN+3' \
            - "$root_image" >/dev/null
}

ensure_network() {
    docker network inspect "$network" >/dev/null 2>&1 ||
        docker network create --internal --subnet "$subnet" "$network" >/dev/null
    docker network inspect "$egress_network" >/dev/null 2>&1 ||
        docker network create --subnet "$egress_subnet" "$egress_network" >/dev/null
}

start_ingest() {
    exists "$ingest" && docker rm --force "$ingest" >/dev/null
    log "starting the local ingest stand-in at $ingest_ip"
    # The default bridge carries only the ports published to the Mac's
    # loopback (RTMP, and HLS for the browser tests); the pod reaches the
    # ingest on the internal network. HLS is plain fMP4, not low-latency:
    # mediamtx's low-latency variant holds back only 0.5 s (2.5 parts of
    # 0.2 s) against one independent part per 2 s GOP, and Safari's native
    # player stalls at every segment boundary on it.
    docker run --detach --name "$ingest" \
        --publish 127.0.0.1:1935:1935 \
        --publish 127.0.0.1:8888:8888 \
        --env MTX_RTSP=no --env MTX_WEBRTC=no --env MTX_SRT=no --env MTX_MOQ=no \
        --env MTX_HLSVARIANT=fmp4 \
        "$ingest_image" >/dev/null
    docker network connect --ip "$ingest_ip" "$network" "$ingest"
}

start_pod() {
    exists "$pod" && docker rm --force "$pod" >/dev/null
    log "booting the pod"
    # Both networks are attached before init starts; the default route is the
    # egress network's, since the internal one has no gateway.
    docker create --name "$pod" --hostname "$pod" \
        --privileged --cgroupns private \
        --network "$network" --ip "$pod_ip" \
        --sysctl net.ipv6.conf.all.disable_ipv6=0 \
        --sysctl net.ipv6.conf.default.disable_ipv6=0 \
        --tmpfs /run:exec,mode=0755 --tmpfs /tmp:mode=1777 \
        --volume "$nix_volume:/nix" \
        --volume "$secrets_volume:/run/secrets/station:ro" \
        --volume "$state_volume:/var/lib/station" \
        --env container=docker \
        "$root_image" >/dev/null
    docker network connect "$egress_network" "$pod"
    docker start "$pod" >/dev/null
    local state=""
    for _ in $(seq 120); do
        state=$(in_pod systemctl is-system-running 2>/dev/null || true)
        case $state in
        running | degraded) break ;;
        esac
        sleep 2
    done
    log "system state: ${state:-unknown}"
}

case ${1:-} in
up)
    ensure_volumes
    ensure_builder
    build_system
    ensure_root_image
    ensure_network
    start_ingest
    start_pod
    log "watch with: tools/pod.sh watch   (ffplay $watch_url)"
    log "HLS for a browser: $hls_url"
    ;;
down)
    for container in "$pod" "$ingest" "$builder"; do
        if exists "$container"; then
            docker rm --force "$container" >/dev/null
            log "removed $container"
        fi
    done
    for net in "$network" "$egress_network"; do
        if docker network inspect "$net" >/dev/null 2>&1; then
            docker network rm "$net" >/dev/null
        fi
    done
    ;;
logs)
    in_pod journalctl --follow --lines 100 --unit 'station-*'
    ;;
status)
    in_pod systemctl list-units --all --no-pager 'station-*'
    in_pod stationctl status --state /var/lib/station --root /etc/station/data
    ;;
watch)
    ffplay=$(command -v ffplay || echo /opt/homebrew/bin/ffplay)
    # The live-input flags tools/demo.sh --watch uses: play packets as they
    # arrive and drop late frames rather than stall the picture.
    exec "$ffplay" -hide_banner -window_title "PacketWeather (local pod, not on air)" \
        -x 1280 -y 720 -fflags nobuffer -flags low_delay -framedrop "$watch_url"
    ;;
*)
    usage
    ;;
esac
