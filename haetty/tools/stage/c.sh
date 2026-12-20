#!/usr/bin/env bash
D="$(dirname "$0")"
. "$D/e.sh"
bash "$D/msg-check.sh" "$1" || exit 1
[ ! -f "$D/../check-protected.sh" ] || bash "$D/../check-protected.sh" --message "$1" || exit 1
gl=${HAETTY_TEST_TMP:-$HAETTY_TEST_BASE}; mkdir -p "$gl"
if [ -f scripts/gate.sh ]; then out=$(bash scripts/gate.sh 2>&1); else out=$(bash "$D/g.sh" 2>&1); fi
grep -q "^gate: .*; full output: " <<< "$out" || echo "$out" > "$gl/gate-last.log"
echo "$out" | grep -v "^test result: ok. 0 passed" | tail -40
if [ "$(echo "$out" | wc -l)" -gt 40 ]; then echo "$out" | grep -E "FAILED|panicked|GATE STEP FAILED" | head -12; fi
[ "$(echo "$out" | grep -E '^GATE fail=[0-9]+$' | tail -1)" = "GATE fail=0" ] || { echo "NOT COMMITTED"; exit 1; }
git add -A . && git commit -q -F "$1" && git log --format='%h %an <%ae> %s' -1
