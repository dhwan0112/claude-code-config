#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
scan() {
  {
    git grep -nE "$1" -- "$2"
    git ls-files --others --exclude-standard -- "$2" | xargs -r grep -nHE "$1"
  } | grep -vE '^[^:]+:[0-9]+:[[:space:]]*#'
}
allowed='^(scripts/test-guard\.sh|scripts/mem-peak\.sh|tools/overnight-soak-linux\.sh):'
found=$(scan '(^|[;&|(]|then|do)[[:space:]]*wait([[:space:]]|$|;)' '*.sh' | grep -vE "$allowed")
if [ -n "$found" ]; then
  echo "$found"
  echo "a bare wait has no time limit: use haetty_reap SECONDS PID… (scripts/test-guard.sh)"
  exit 1
fi
never='\.WaitForExit\([[:space:]]*\)|\.WaitOne\([[:space:]]*\)|Start-Process[^|;]*[[:space:]]-Wait([[:space:]]|$)|Receive-Job[^|;]*[[:space:]]-Wait([[:space:]]|$)'
found=$(
  scan "$never" '*.ps1'
  scan '(Wait-Process|Wait-Job)([[:space:]]|$)' '*.ps1' | grep -vE '(Wait-Process|Wait-Job)[^|;]*-Timeout'
)
if [ -n "$found" ]; then
  echo "$found"
  echo "a wait without a time limit: use Wait-HaettyProcess -Seconds N (scripts/test-guard.ps1), .WaitForExit(MS) or -Timeout"
  exit 1
fi
echo "waits: none without a time limit"
