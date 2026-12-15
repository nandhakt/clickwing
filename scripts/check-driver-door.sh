#!/bin/bash
# Rule 1: no code path reaches the driver without passing the gate. Only the driver wrapper
# (core/src/driver/) and the session (core/src/session.rs, core/src/session/) may call it.
# Fails if any other source file names the driver's module, its binary or its folder variable,
# or if the core starts a process anywhere but the wrapper and the Claude Code engine. Test code
# included. scripts/embed-helpers.sh is exempt: it copies the driver into the app and signs it,
# and never runs it.
set -euo pipefail
cd "$(dirname "$0")/.."
allowed='^(core/src/driver/|core/src/session\.rs$|core/src/session/)'
files=$(git ls-files --cached --others --exclude-standard -- '*.rs' '*.swift' '*.sh' '*.py' '*.js' \
  | grep -Ev "$allowed" | grep -Ev '^scripts/(check-driver-door|embed-helpers)\.sh$' || true)
bad=0
check() {  # pattern, files, why
  local hits
  hits=$(printf '%s\n' $2 | xargs grep -nE "$1" 2>/dev/null || true)
  if [ -n "$hits" ]; then echo "$hits"; echo "^ $3"; bad=1; fi
}
check 'agent-desktop|AGENT_DESKTOP' "$files" "names the driver outside core/src/driver/"
check '(crate|super)::driver\b|\bdriver::' "$files" "uses the driver module outside the session"
# The Claude Code engine starts the person's `claude`; it is still checked for the driver above.
check 'Command::new|process::Command' \
  "$(printf '%s\n' $files | grep '^core/' | grep -v '^core/src/engines/claude_code/' || true)" \
  "the core starts a process outside core/src/driver/ and the Claude Code engine"
[ "$bad" = 0 ] && echo "driver door: only the wrapper and the session reach the driver"
exit "$bad"
