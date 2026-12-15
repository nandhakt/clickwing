#!/bin/bash
# Phase 0, decision 4: build and run the in-process driver benchmark, then the same
# steps through the CLI, and list what each left on disk.
# Needs: Accessibility for the terminal that runs it, and build/FixtureApp.app.
# Usage: spike/ffi/run.sh [runs] [auto-wait-ms]
set -euo pipefail
cd "$(dirname "$0")/../.."
RUNS=${1:-20}; WAIT=${2:--1}
VER=$(awk '$1=="version"{print $2}' third_party/agent-desktop.lock)
ROOT=build/agent-desktop/$VER
FFI=$ROOT/ffi-aarch64/agent-desktop-ffi-$VER-aarch64-apple-darwin
CLI=$PWD/$ROOT/aarch64/agent-desktop
OUT=build/phase0/ffi; mkdir -p "$OUT"

# The library must be the pinned one.
want=$(awk '$1=="aarch64" && $2=="libagent_desktop_ffi.dylib"{print $3}' third_party/agent-desktop.lock)
got=$(shasum -a 256 "$FFI/lib/libagent_desktop_ffi.dylib" | cut -d' ' -f1)
[ "$want" = "$got" ] || { echo "libagent_desktop_ffi.dylib does not match the lock"; exit 1; }

clang -O2 -Wall -I "$FFI/include" spike/ffi/bench.c -L "$FFI/lib" -lagent_desktop_ffi \
  -Wl,-rpath,"$PWD/$FFI/lib" -o "$OUT/bench"

open -g build/FixtureApp.app; sleep 1

for mode in ffi cli; do
  home=$(mktemp -d "$PWD/$OUT/home-$mode.XXXX"); chmod 700 "$home"
  echo "== $mode, state root $home"
  if [ $mode = ffi ]; then
    AGENT_DESKTOP_HOME=$home "$OUT/bench" "$RUNS" "$WAIT"
  else
    AGENT_DESKTOP_HOME=$home node spike/ffi/cli-bench.mjs "$CLI" "$RUNS"
  fi
  echo "-- left on disk:"
  (cd "$home" && find . -type f | sed 's/[a-z0-9]\{10,\}/<id>/g' | sort | uniq -c)
  echo "-- files that hold a control label from the fixture:"
  grep -rl "Swap in 3 s" "$home" | wc -l
  rm -rf "$home"
done
