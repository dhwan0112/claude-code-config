#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
allowed='^(scripts/test-guard\.sh|scripts/mem-peak\.sh|tools/overnight-soak-linux\.sh):'
found=$( { git grep -nE '(^|[;&|(]|then|do)[[:space:]]*wait([[:space:]]|$|;)' -- '*.sh'; git ls-files --others --exclude-standard -- '*.sh' | xargs -r grep -nHE '(^|[;&|(]|then|do)[[:space:]]*wait([[:space:]]|$|;)'; } | grep -vE "$allowed" | grep -vE '^[^:]+:[0-9]+:[[:space:]]*#')
if [ -n "$found" ]; then
  echo "$found"
  echo "a bare wait has no time limit: use haetty_reap SECONDS PID… (scripts/test-guard.sh)"
  exit 1
fi
echo "waits: none without a time limit"
