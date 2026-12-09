#!/usr/bin/env bash
# Records top, htop, vi and mc for tests/vt_host.rs (265-APP-0167): the bytes each wrote, kept by script, and the screen tmux drew from them.
# Needs tmux, script and unshare (util-linux), top, htop, vim and mc, and root for the namespaces. Usage: tests/vt_record.sh [OUT]
set -euo pipefail
OUT=$(realpath "${1:-$(dirname "$0")/data/vt}")
for tool in tmux script unshare top htop vim mc; do command -v "$tool" >/dev/null || { echo "vt_record: $tool is missing" >&2; exit 1; }; done
mkdir -p "$OUT"
W=$(mktemp -d /tmp/vt-record.XXXXXX)
trap 'tmux -L vt-record kill-server 2>/dev/null || true; rm -rf "$W"' EXIT
mkdir -p "$W/home" "$W/files/left/src" "$W/files/right"
for i in $(seq 1 60); do printf 'Line %02d: the remote side draws, the emulator keeps cells — αβγ %s\n' "$i" "$(printf '%*s' $((i % 7)) '' | tr ' ' '*')"; done > "$W/files/notes.txt"
for f in README.md "Привет мир.txt" "世界.txt" build.sh; do echo "$f" > "$W/files/left/$f"; done
for f in a.rs b.rs c.rs; do echo "// $f" > "$W/files/left/src/$f"; done
for i in $(seq 1 30); do head -c $((i * 977)) /dev/zero > "$W/files/right/data-$i.bin"; done

# record NAME COMM 'command' [KEYS...]: run the command at 80×24, send the keys (a number waits that many seconds), stop COMM, keep both.
record() {
    local name=$1 comm=$2 cmd=$3; shift 3
    local log="$W/$name.typescript"
    tmux -L vt-record -f /dev/null new-session -d -s "$name" -x 80 -y 24 \
        "cd '$W/files' && env -i HOME='$W/home' TERM=xterm-256color LANG=C.UTF-8 PATH=/usr/bin:/bin \
         script -q -f -c \"unshare -fpu --mount-proc sh -c 'hostname vt && $cmd'\" '$log'"
    sleep 2
    for key in "$@"; do
        if [[ $key =~ ^[0-9]+$ ]]; then sleep "$key"; else tmux -L vt-record send-keys -t "$name" "$key"; sleep 0.3; fi
    done
    sleep 1
    pkill -STOP -x "$comm"
    sleep 1
    tmux -L vt-record capture-pane -p -t "$name" > "$OUT/$name.screen"
    tmux -L vt-record display-message -p -t "$name" '#{cursor_x} #{cursor_y} #{cursor_flag}' > "$OUT/$name.cursor"
    tail -c +$(( $(head -1 "$log" | wc -c) + 1 )) "$log" > "$OUT/$name.raw"
    pkill -KILL -x "$comm" || true
    tmux -L vt-record kill-session -t "$name" 2>/dev/null || true
    echo "vt_record: $name, $(wc -c < "$OUT/$name.raw") bytes"
}

record top top 'sleep 600 & sleep 600 & exec top -d 60' z x c
record htop htop 'sleep 600 & exec htop -d 600' F5
record vi vim 'exec vim -u NONE -N -i NONE notes.txt' \
    ':set number' Enter ':syntax on' Enter 40G o 'Привет, 世界: a line with wide characters' Escape ':split' Enter 12G
record mc mc 'exec mc -u left right' Down Down Tab Down
