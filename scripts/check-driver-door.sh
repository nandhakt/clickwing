#!/bin/bash
# Rule 1: no code path reaches the driver without passing the gate. Only the driver wrapper
# (core/src/driver/) and the session (core/src/session.rs, core/src/session/) may call it.
# Fails if any other source file names the driver's module, its binary or its folder variable,
# or if the core starts a process anywhere but the wrapper. Test code included.
# spike/ is phase 0's archive, which predates the gate; it is never built or shipped.
set -euo pipefail
cd "$(dirname "$0")/.."
allowed='^(core/src/driver/|core/src/session\.rs$|core/src/session/)'
files=$(git ls-files --cached --others --exclude-standard -- '*.rs' '*.swift' '*.sh' '*.py' '*.js' \
  | grep -Ev "$allowed" | grep -Ev '^spike/' | grep -v '^scripts/check-driver-door\.sh$' || true)
bad=0
check() {  # pattern, files, why
  local hits
  hits=$(printf '%s\n' $2 | xargs grep -nE "$1" 2>/dev/null || true)
  if [ -n "$hits" ]; then echo "$hits"; echo "^ $3"; bad=1; fi
}
check 'agent-desktop|AGENT_DESKTOP' "$files" "names the driver outside core/src/driver/"
check '(crate|super)::driver\b|\bdriver::' "$files" "uses the driver module outside the session"
check 'Command::new|process::Command' "$(printf '%s\n' $files | grep '^core/' || true)" \
  "the core starts a process outside core/src/driver/"
[ "$bad" = 0 ] && echo "driver door: only the wrapper and the session reach the driver"
exit "$bad"
