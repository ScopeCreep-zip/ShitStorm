#!/usr/bin/env bash
# Report what a candidate station host can do. Read-only: it inspects the
# machine and runs a short local encode test; it changes no configuration and
# sends nothing over the network. Run it on the Linux target (OptiPlex, Qotom
# or similar), not on a development laptop.
set -u

section() { printf '\n== %s ==\n' "$1"; }
have() { command -v "$1" >/dev/null 2>&1; }

if [ "$(uname -s)" != "Linux" ]; then
  echo "probe-host: run this on the Linux station host (this is $(uname -s))." >&2
  exit 2
fi

section "System"
uname -srm
if [ -r /sys/class/dmi/id/product_name ]; then
  echo "model: $(cat /sys/class/dmi/id/sys_vendor 2>/dev/null) $(cat /sys/class/dmi/id/product_name)"
fi

section "CPU"
if have lscpu; then
  lscpu | grep -E '^(Model name|Socket|Core|Thread|CPU\(s\)|CPU max MHz)'
fi
grep -q avx2 /proc/cpuinfo && echo "avx2: yes" || echo "avx2: NO (below minimum)"

section "Memory"
awk '/MemTotal/ {printf "total: %.1f GiB\n", $2/1048576}' /proc/meminfo
if have dmidecode && [ "$(id -u)" -eq 0 ]; then
  dmidecode -t memory | grep -E '^\s+(Size|Locator|Speed):' | grep -v 'No Module'
else
  echo "(run as root with dmidecode to see DIMM slots and channel layout)"
fi

section "Storage"
have lsblk && lsblk -d -o NAME,SIZE,ROTA,TRAN,MODEL
df -h / 2>/dev/null | tail -1

section "Network"
for dev in /sys/class/net/*; do
  name=$(basename "$dev")
  [ "$name" = lo ] && continue
  echo "$name: $(cat "$dev/operstate" 2>/dev/null) $(cat "$dev/speed" 2>/dev/null || echo '?') Mb/s"
done

section "GPU and VA-API"
ls -l /dev/dri 2>/dev/null || echo "no /dev/dri (no DRM device)"
if have vainfo; then
  vainfo 2>&1 | grep -E 'Driver version|H264.*(EncSlice|EncSliceLP)' || echo "vainfo: no H.264 encode entrypoint found"
else
  echo "vainfo not installed (libva-utils)"
fi
[ -r /sys/module/i915/parameters/enable_guc ] && echo "i915.enable_guc=$(cat /sys/module/i915/parameters/enable_guc) (2 or 3 enables HuC, needed for low-power CBR)"

section "Encode test: 20 s of 1080p30 at 4.5 Mb/s"
if have ffmpeg; then
  run() {
    label=$1; shift
    start=$(date +%s.%N)
    if ffmpeg -hide_banner -loglevel error -f lavfi -i testsrc2=size=1920x1080:rate=30 -t 20 "$@" -f null - 2>/tmp/probe-encode.err; then
      end=$(date +%s.%N)
      awk -v s="$start" -v e="$end" -v l="$label" 'BEGIN {printf "%s: %.1f s for 20 s of video (%.1fx real time)\n", l, e-s, 20/(e-s)}'
    else
      echo "$label: failed ($(head -1 /tmp/probe-encode.err))"
    fi
  }
  run "x264 veryfast" -c:v libx264 -preset veryfast -profile:v high -b:v 4500k -maxrate 4500k -bufsize 9000k -g 60
  if [ -e /dev/dri/renderD128 ]; then
    run "vaapi" -vaapi_device /dev/dri/renderD128 -vf format=nv12,hwupload -c:v h264_vaapi -profile:v high -rc_mode CBR -b:v 4500k -g 60
  fi
  rm -f /tmp/probe-encode.err
else
  echo "ffmpeg not installed"
fi

section "Thermal"
for zone in /sys/class/thermal/thermal_zone*; do
  [ -r "$zone/temp" ] && echo "$(cat "$zone/type"): $(( $(cat "$zone/temp") / 1000 )) C"
done

echo
echo "Compare against config/runtime-profile.json (host.minimum). The encode test"
echo "must run comfortably faster than real time with the rest of the station idle."
