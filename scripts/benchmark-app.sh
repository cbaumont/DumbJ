#!/usr/bin/env bash
# Measures the app itself on the 10k-line Java file the budgets use.
#
# Usage: scripts/benchmark-app.sh startup|typing|scroll|memory [RUNS]
#   startup  time from main until the file is painted, the median of RUNS starts (default 10)
#   typing   time from a key until the editor has painted it, 300 keys
#   scroll   frame times while scrolling through the file
#   memory   peak memory of the app with the budgets' 1M-line project open and indexed
#
# Runs in the current graphical session; set HEADLESS=1 to use a private headless sway
# instead (frame pacing then differs from a real display). Uses target/release/dumbj and
# target/release/budgets: build them with `cargo build --release -p dumbj-app -p dumbj-bench`.
# State, config and the file live in a scratch directory, so nothing real is touched.
set -euo pipefail

kind=${1:?usage: scripts/benchmark-app.sh startup|typing|scroll|memory [RUNS]}
runs=${2:-10}
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
sway_pid=
cleanup() {
    [ -n "$sway_pid" ] && kill "$sway_pid" 2>/dev/null
    rm -rf "$work"
}
trap cleanup EXIT

if [ "${HEADLESS:-}" = 1 ]; then
    printf 'output HEADLESS-1 resolution 1600x1000 scale 1\ndefault_border none\n' >"$work/sway.conf"
    export XDG_RUNTIME_DIR="$work/run"
    mkdir -m 700 "$XDG_RUNTIME_DIR"
    env -u WAYLAND_DISPLAY -u DISPLAY WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 \
        sway -c "$work/sway.conf" >"$work/sway.log" 2>&1 &
    sway_pid=$!
    for _ in $(seq 50); do
        [ -S "$XDG_RUNTIME_DIR/wayland-1" ] && break
        sleep 0.1
    done
    export WAYLAND_DISPLAY=wayland-1
fi

export XDG_STATE_HOME="$work/state" XDG_CONFIG_HOME="$work/config" XDG_CACHE_HOME="$work/cache"
file="$work/project/Big.java"
mkdir -p "$work/project"
"$root/target/release/budgets" java-file "$file"

run() {
    env "$1=1" "$root/target/release/dumbj" "$file" 2>&1 | sed 's/\x1b\[[0-9;]*m//g' | grep "benchmark"
}

case $kind in
    startup)
        for _ in $(seq "$runs"); do
            run DUMBJ_STARTUP_BENCHMARK | sed -n 's/.*elapsed=\([0-9.]*\)ms.*/\1/p'
        done | sort -n | awk '{ times[NR] = $1 } END {
            printf "startup over %d runs: median %.1f ms, min %.1f ms, max %.1f ms\n",
                NR, times[int((NR + 1) / 2)], times[1], times[NR] }'
        ;;
    typing) run DUMBJ_TYPING_BENCHMARK ;;
    scroll) run DUMBJ_SCROLL_BENCHMARK ;;
    memory)
        project="$work/large"
        "$root/target/release/budgets" java-project "$project"
        "$root/target/release/dumbj" "$project" >"$work/log" 2>&1 &
        app=$!
        for _ in $(seq 600); do
            grep -q "project indexed" "$work/log" && break
            sleep 0.5
        done
        # Let what follows indexing (file watching, gutter icons) settle.
        sleep 5
        grep "project indexed" "$work/log" | sed 's/\x1b\[[0-9;]*m//g'
        grep -E '^Vm(HWM|RSS)' "/proc/$app/status"
        kill "$app"
        ;;
    *) echo "unknown benchmark: $kind" >&2; exit 2 ;;
esac
