#!/usr/bin/env bash
set -euo pipefail
umask 077

state=$1
flag=$state/control/pause-publication
marker=$state/control/.disk-watermark-pause

if ! usage=$(LC_ALL=C df -P -- "$state" | LC_ALL=C awk '
    END {
        if ($3 !~ /^[0-9]+$/ || $4 !~ /^-?[0-9]+$/ || $3 + $4 <= 0)
            exit 1
        percent = 100 * $3 / ($3 + $4)
        printf "%.1f %s\n", percent, (percent > 85 ? "high" : percent < 80 ? "low" : "middle")
    }
'); then
    printf 'Cannot measure space on %s\n' "$state" >&2
    exit 1
fi
read -r percent level <<< "$usage"

if [[ $level == high && ! -e $flag && ! -L $flag ]]; then
    # The hard link identifies the flag even if an operator removes and recreates it.
    if [[ ! -e $marker ]]; then
        (set -o noclobber; : > "$marker")
    fi
    if ln -T -- "$marker" "$flag"; then
        printf 'Paused publication: %s is %s%% used\n' "$state" "$percent"
    elif [[ ! -e $flag && ! -L $flag ]]; then
        exit 1
    fi
elif [[ $level == low && -e $marker ]]; then
    if [[ ! -L $flag && $flag -ef $marker ]]; then
        rm -- "$flag"
        printf 'Cleared disk watermark pause: %s is %s%% used\n' "$state" "$percent"
    fi
    rm -- "$marker"
fi
