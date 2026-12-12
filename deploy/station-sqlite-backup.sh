#!/usr/bin/env bash
# Usage: station-sqlite-backup.sh STATE_DIR COPIES_KEPT [AGE_RECIPIENTS_FILE]
# With a recipients file each copy is age-encrypted and named *.sqlite.age.
set -euo pipefail
umask 077

state=$1
keep=$2
recipients=${3:-}
database=$state/newsroom/newsroom.sqlite
if [[ ! $keep =~ ^[1-9][0-9]*$ ]]; then
    printf 'Copies kept must be a positive integer, not %s\n' "$keep" >&2
    exit 2
fi
cd -- "$state/backup"

stamp=$(date -u +%Y%m%dT%H%M%S.%N)
temp=$(mktemp .newsroom.XXXXXXXX)
trap 'rm -f -- "$temp" "$temp.age"' EXIT
sqlite3 -readonly -batch -bail -cmd '.timeout 10000' "$database" ".backup $temp"
if [[ -n $recipients ]]; then
    age --encrypt --recipients-file "$recipients" --output "$temp.age" "$temp"
    mv -T -- "$temp.age" "newsroom-$stamp.sqlite.age"
else
    mv -T -- "$temp" "newsroom-$stamp.sqlite"
fi

export LC_ALL=C
shopt -s nullglob
backups=(newsroom-*)
if (( ${#backups[@]} > keep )); then
    rm -- "${backups[@]:0:${#backups[@]}-keep}"
fi
