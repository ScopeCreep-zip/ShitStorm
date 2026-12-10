#!/usr/bin/env bash
# Usage: station-sqlite-restore.sh BACKUP STATE_DIR [AGE_IDENTITY_FILE]
# Restores a newsroom backup (plain, or *.age with the identity) into a fresh
# state directory whose station units are stopped. Run as root.
set -euo pipefail
umask 077

backup=$1
state=$2
identity=${3:-}
target=$state/newsroom/newsroom.sqlite

if [[ -e $target || -e $target-wal || -e $target-shm ]]; then
    printf 'Refusing to replace an existing database at %s\n' "$target" >&2
    exit 1
fi
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT

if [[ $backup == *.age ]]; then
    if [[ -z $identity ]]; then
        printf 'An encrypted backup needs the age identity file\n' >&2
        exit 2
    fi
    age --decrypt --identity "$identity" --output "$work/backup.sqlite" -- "$backup"
else
    cp -- "$backup" "$work/backup.sqlite"
fi

sqlite3 -batch -bail "$work/restored.sqlite" ".restore $work/backup.sqlite"
result=$(sqlite3 -readonly -batch -bail "$work/restored.sqlite" 'PRAGMA integrity_check;')
if [[ $result != ok ]]; then
    printf 'Integrity check failed for %s: %s\n' "$backup" "$result" >&2
    exit 1
fi
install -o station-newsroom -g station -m 0600 -- "$work/restored.sqlite" "$target"
printf 'Restored %s to %s (integrity ok)\n' "$backup" "$target"
