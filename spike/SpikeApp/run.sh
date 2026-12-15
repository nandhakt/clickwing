#!/bin/bash
# Phase 0 throwaway. Runs the signed SpikeApp and prints its report. Results: docs/PHASE0.md, Manual checks.
#   run.sh        the grant test: opens FixtureApp, then SpikeApp snapshots and clicks it
#   run.sh tap    the key test: SpikeApp counts key presses for 20 seconds
# The apps are looked for beside this script first (a copy in /Users/Shared), then in build/.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
[ -d "$HERE/SpikeApp.app" ] && APPS="$HERE" || APPS="$(cd "$HERE/../.." && pwd)/build"
R="${TMPDIR:-/tmp/}clickwing-spike-report.txt"; rm -f "$R"
if [ "${1:-}" = tap ]; then
  echo "Starting. When this says GO: press Escape twice quickly, type a few letters, move the pointer."
  open -n "$APPS/SpikeApp.app" --args "$R" tap
  for _ in $(seq 1 20); do grep -q '^listening' "$R" 2>/dev/null && break; sleep 0.5; done
  echo "GO (20 seconds)"
else
  pgrep -x -u "$(id -u)" FixtureApp >/dev/null || { open -n -g "$APPS/FixtureApp.app"; sleep 2; }
  open -n "$APPS/SpikeApp.app" --args "$R"
fi
for _ in $(seq 1 40); do grep -q '== done' "$R" 2>/dev/null && break; sleep 1; done
cat "$R"
