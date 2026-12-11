#!/usr/bin/env bash
# Run the design package's own checks against this repository's contracts.
# The package layout is assembled in a temporary directory: verbatim docs,
# references, tools and fixtures from design/, contracts from the repo. Then:
#   verify-design.py        static consistency and Markdown links
#   tools/check-contracts.py   schemas, SQL migrations, offline golden rundown
#   tools/check-full-system.py impact cases and production plans
# check-full-system rewrites fixtures/expected, so the regenerated files are
# compared with the spec's copies afterwards; any difference fails.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
spec=$(find "$root/design" -mindepth 1 -maxdepth 1 -type d -name 'PacketWeather-v*' | sort -V | tail -1)
work=$(mktemp -d "${TMPDIR:-/tmp}/verify-design.XXXXXX")
trap 'rm -rf "$work"' EXIT

# -I keeps the user's site-packages and the working directory off sys.path,
# so the package tools import only the standard library, the interpreter's
# own packages and tools/ (added explicitly below).
if ! python3 -I -c 'import jsonschema, rfc3339_validator, PIL' 2>/dev/null; then
  echo "python3 needs jsonschema, rfc3339-validator and pillow (nix develop provides them)" >&2
  exit 1
fi

cp -R "$root"/config "$root"/intelligence "$root"/production "$root"/assets \
  "$root"/contracts "$root"/sql "$root"/qa "$root"/security-controls.csv "$work"/
cp "$spec"/*.md "$spec"/verify-design.py "$work"/
# The release-gate and rights files exist only for the package's verifier
# (docs/08 C1): the repository carries no gate or licence configuration.
cp "$spec"/config/release-gates.json "$spec"/config/rights-policy.json "$work"/config/
cp -R "$spec"/references "$spec"/tools "$spec"/fixtures "$work"/
# Downloaded media is not part of the design contract.
rm -rf "$work"/production/music/tracks "$work"/production/narration/voices
# The package verifier checks the design's 48 candidate sources, 14
# music candidates and five feature modes; the station's own additions
# (`station_addition`, docs/08 "Unmonitored audiences", "Music library"
# and "History feature") leave its copies of the registry, the music
# catalog and the clock.
python3 -I - "$work" <<'PY'
import json, os, sys
for rel, key in (("intelligence/source-registry.json", "sources"),
                 ("production/music/catalog.json", "tracks"),
                 ("production/flavors.json", "feature_rotation")):
    path = os.path.join(sys.argv[1], rel)
    with open(path, encoding="utf-8") as f:
        doc = json.load(f)
    doc[key] = [e for e in doc[key]
                if not (isinstance(e, dict) and "station_addition" in e)]
    with open(path, "w", encoding="utf-8") as f:
        json.dump(doc, f, indent=2, ensure_ascii=False)
PY

run() {
  echo "== $1"
  (cd "$work" && python3 -I -c '
import os, runpy, sys
root, script = os.getcwd(), sys.argv[1]
sys.path.insert(0, os.path.join(root, "tools"))
sys.argv = [os.path.join(root, script)]
runpy.run_path(sys.argv[0], run_name="__main__")
' "$1")
}

echo "verifying against $(basename "$spec")"
run verify-design.py
run tools/check-contracts.py
run tools/check-full-system.py

# The station's narration catalog and pronunciation lexicon differ from the
# package on purpose (docs/08 "v0.21 conformance", C10): the station name is a
# `{station}` field, every sourced sentence names its source, and the lexicon
# speaks "8s" as "Eights". Those two files change the spoken text, speech
# estimates and scene digests of exactly these regenerated fixtures:
narration_fixtures=(cryptography-production-plan.json full-production-plans.json layered-rundown.json)
excludes=()
for f in "${narration_fixtures[@]}"; do excludes+=(-x "$f"); done
echo "== fixtures/expected against $(basename "$spec"), station narration"
diff -r "${excludes[@]}" "$spec"/fixtures/expected "$work"/fixtures/expected
# With the package's own narration files every regenerated fixture must match,
# so the other contracts cannot drift behind the narration difference.
cp "$spec"/production/narration/catalog.json "$spec"/production/narration/pronunciation.json \
  "$work"/production/narration/
run tools/check-full-system.py
echo "== fixtures/expected against $(basename "$spec"), package narration"
diff -r "$spec"/fixtures/expected "$work"/fixtures/expected
echo "no fixture drift"
