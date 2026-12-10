#!/usr/bin/env bash
# Run the design package's own verify-design.py against this repository's
# contracts: assembles the package layout (verbatim docs and references from
# design/, contracts from the repo) in a temporary directory.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
spec=$(find "$root/design" -mindepth 1 -maxdepth 1 -type d -name 'PacketWeather-v*' | sort -V | tail -1)
work=$(mktemp -d "${TMPDIR:-/tmp}/verify-design.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp -R "$root"/config "$root"/intelligence "$root"/production "$root"/assets "$root"/security-controls.csv "$work"/
cp "$spec"/*.md "$spec"/verify-design.py "$work"/
cp -R "$spec"/references "$work"/
# Downloaded media is not part of the design contract.
rm -rf "$work"/production/music/tracks "$work"/production/narration/voices
echo "verifying against $(basename "$spec")"
(cd "$work" && python3 -I verify-design.py)
