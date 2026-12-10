#!/usr/bin/env bash
# Run the whole station offline on synthetic fixtures: parser -> newsroom ->
# playout -> a video file. No network, no stream key, nothing goes on air.
#
#   tools/demo.sh [seconds] [output.mp4]     encode to a file, faster than real time
#   tools/demo.sh --watch [seconds]          play it live in an ffplay window
#
# --watch runs playout in real time, exactly as on air, and pipes the encoded
# FLV (what the transmitter would send) into ffplay instead of the
# transmitter. Close the window or press q to stop.
#
# Needs cargo and ffmpeg. Music plays if tools/fetch-music.py has been run;
# narration is spoken if tools/fetch-voice.py has been run and Piper is found
# (piper-tts on PATH, or PIPER=/path/to/piper-tts). State goes in a fresh temporary directory.
set -euo pipefail

watch=false
if [ "${1:-}" = "--watch" ]; then
  watch=true
  shift
  command -v ffplay >/dev/null || { echo "--watch needs ffplay (part of ffmpeg)" >&2; exit 1; }
fi
seconds=${1:-60}
output=${2:-demo.mp4}
$watch && seconds=${1:-1800}
root=$(cd "$(dirname "$0")/.." && pwd)
state=$(mktemp -d "${TMPDIR:-/tmp}/station-demo.XXXXXX")
fixtures="$root/crates/parsers/tests/fixtures"
# The fixtures are dated 2026-12-09; air the demo as if it were that evening.
as_of=1796842800            # 2026-12-09T19:00:00Z, a block boundary
retrieved="2026-12-09T18:58:00Z"

sha() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }

stage() { # source_id adapter role fixture
  local dir="$state/spool/raw/$1" id="demo-$1" body
  mkdir -p "$dir"
  body="$dir/$id.body"
  cp "$fixtures/$4" "$body"
  cat > "$dir/$id.receipt.json" <<JSON
{"receipt_version":1,"source_id":"$1","adapter":"$2","role":"$3","receipt_id":"$id",
 "url":"https://fixture.invalid/$4","retrieved_at":"$retrieved","http_status":200,
 "content_type":null,"sha256":"$(sha "$body")","bytes":$(wc -c < "$body" | tr -d ' ')}
JSON
}

stage kev               kev_json        "exploitation evidence" kev.json
stage epss              epss_csv        "probability"           epss.csv
stage cisa              syndication     "advisory discovery"    advisories.rss.xml
stage cert_cc           syndication     "advisory discovery"    vulnotes.atom.xml
stage github_status     statuspage      "service impact"        statuspage_summary.json
stage gcp               gcp_incidents   "service impact"        gcp_incidents.json
stage radar             radar_outages   "aggregate telemetry"   radar_outages.json
stage github_advisories github_advisory "affected packages"     github_advisories.json
stage gdelt             gdelt           "media attention"       gdelt_timelinevolraw.json
# News desk: the RSS fixture read as a news publisher's feed (headlines only).
stage bleeping          syndication     "media discovery"       advisories.rss.xml

cd "$root"
cargo build --release -q -p station-parsers -p station-newsroom -p station-media -p station-narration
bin="${CARGO_TARGET_DIR:-$root/target}/release"

"$bin/station-parser" once --config "$root" --state "$state"
"$bin/station-newsroom" once --config "$root" --state "$state" --as-of "$as_of"
"$bin/station-newsroom" show --config "$root" --state "$state" || true
piper=${PIPER:-$(command -v piper-tts || true)}
if [ -n "$piper" ]; then
  # Playout queues only the sentences within its lookahead (60 s,
  # tts-engine.json) and at most 16 at once (05 "Speech cache"), so warm up
  # at successive points of the programme: each short run queues what is not
  # yet cached there, station-tts synthesizes it, until nothing new is queued.
  requests="$state/speech/requests"
  pending() { { find "$requests" -type f 2>/dev/null || true; } | wc -l | tr -d ' '; }
  forget_airing() { rm -f "$state/playout/as-aired.jsonl" "$state/playout/music-history.json"; }
  total=0
  for offset in $(seq 0 50 "$seconds"); do
    for _ in $(seq 1 16); do
      # Real-time pacing, so the planner gets to queue before the run ends.
      "$bin/station-playout" --config "$root" --state "$state" --encoder x264 \
        --start-unix "$((as_of + offset))" --duration-seconds 2 --output-file "$state/warmup.flv" \
        >"$state/warmup.log" 2>&1 || { echo "warm-up failed:" >&2; cat "$state/warmup.log" >&2; exit 1; }
      # Warm-up runs are not programme: their as-aired records would put
      # items on cooldown for the real run.
      forget_airing
      queued=$(pending)
      [ "$queued" -eq 0 ] && break
      total=$((total + queued))
      while [ "$(pending)" -gt 0 ]; do
        "$bin/station-tts" --config "$root" --state "$state" --engine "$piper" --once 2>&1 | grep -v synthesized || true
      done
    done
  done
  echo "synthesized $total sentences with $piper"
else
  echo "piper-tts not found: narration will be captions only (set PIPER=/path/to/piper-tts)"
fi

if $watch; then
  fifo="$state/watch.flv"
  mkfifo "$fifo"
  # Live-input flags from the ffplay documentation: play packets as they
  # arrive and drop late frames rather than stall.
  ffplay -hide_banner -loglevel error -window_title "PacketWeather (local, not on air)" \
    -x 1280 -y 720 -fflags nobuffer -flags low_delay -framedrop "$fifo" &
  player=$!
  # Keep synthesizing as later blocks queue their sentences.
  if [ -n "$piper" ]; then
    ( while kill -0 "$player" 2>/dev/null; do
        "$bin/station-tts" --config "$root" --state "$state" --engine "$piper" --once >/dev/null 2>&1 || true
        sleep 2
      done ) &
  fi
  trap 'kill "$player" 2>/dev/null || true' EXIT
  echo "playing live in ffplay; close the window or press q to stop"
  "$bin/station-playout" --config "$root" --state "$state" --encoder x264 \
    --start-unix "$as_of" --duration-seconds "$seconds" --output-file "$fifo" \
    2>"$state/playout.log" || true
  echo "state kept in $state (publication, as-aired log, health, playout.log)"
  exit 0
fi

"$bin/station-playout" --config "$root" --state "$state" --encoder x264 --fast \
  --start-unix "$as_of" --duration-seconds "$seconds" --output-file "$output"

echo
echo "wrote $output ($seconds s of programme)"
echo "state kept in $state (publication, as-aired log, health)"
