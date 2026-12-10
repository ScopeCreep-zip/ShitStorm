#!/usr/bin/env bash
# Usage: demo-feed.sh STATE_DIR FIXTURE_DIR
# Synthetic feed for the offline demo and the VM tests: spools the parser
# fixtures into spool/raw exactly as the broker would (body, then receipt,
# each renamed into place), stamped with the current time. The receipt URLs
# use the reserved .invalid domain so nothing claims to come from a provider.
set -euo pipefail
umask 077

state=$1
fixtures=$2
retrieved=$(date -u +%Y-%m-%dT%H:%M:%SZ)
stamp=$(date -u +%Y%m%dT%H%M%SZ)

stage() { # source_id adapter role fixture
    local source=$1 adapter=$2 role=$3 fixture=$4
    local dir=$state/spool/raw/$source sha bytes id
    sha=$(sha256sum -- "$fixtures/$fixture" | cut -d' ' -f1)
    bytes=$(stat -c %s -- "$fixtures/$fixture")
    id=$source-$stamp-${sha:0:16}
    mkdir -p -- "$dir"
    if [[ -e $dir/$id.receipt.json ]]; then
        return
    fi
    cp -- "$fixtures/$fixture" "$dir/$id.body.tmp"
    mv -T -- "$dir/$id.body.tmp" "$dir/$id.body"
    printf '{"receipt_version":1,"source_id":"%s","adapter":"%s","role":"%s","receipt_id":"%s","url":"https://synthetic.invalid/%s","retrieved_at":"%s","http_status":200,"content_type":null,"sha256":"%s","bytes":%s}\n' \
        "$source" "$adapter" "$role" "$id" "$fixture" "$retrieved" "$sha" "$bytes" \
        > "$dir/$id.receipt.json.tmp"
    mv -T -- "$dir/$id.receipt.json.tmp" "$dir/$id.receipt.json"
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
printf 'Spooled synthetic fixtures at %s\n' "$retrieved"
