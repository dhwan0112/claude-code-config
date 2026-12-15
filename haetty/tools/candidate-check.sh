#!/usr/bin/env bash
# The Linux candidate check of a release (P1c rule): run-all, the short soak on both engines and its verdict test, the
# install test from the previous release, release.sh as a dry run, then check-range PREVIOUS..COMMIT — one after
# another, and alone: it holds every heavy slot (tools/heavy.sh) from start to end, so no gate, check-range or e2e of
# this or another session runs beside run-all (0.6.1's, the PW merge's and 0.7.0's first checks failed run-all's
# leftovers step on a check-range started beside it). The stable instance's PIDs are compared before and after.
#
#   tools/candidate-check.sh PREVIOUS-TAG COMMIT OUTDIR      e.g. haetty-v0.6.1 58298cf /tmp/…/cand
#
# OUTDIR gets steps.txt (each step, its exit code and times; the last line "CANDIDATE <commit>: PASS" or "FAIL: …")
# and one log per step. COMMIT must be the checked-out HEAD, with no change in the tree.
# Tests: CANDIDATE_CHECK_STEPS=CMD runs "CMD STEP-NAME" instead of each step (tools/test-candidate-check.sh).
set -u
[ $# = 3 ] || { sed -n '2,12p' "$0"; exit 2; }
prev=$1 commit=$2 O=$3
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here" || exit 2
if [ -z "${HAETTY_HEAVY_SLOT:-}" ]; then
  exec "$here/tools/heavy.sh" --label "candidate-check $commit" -- bash "$0" "$@"
fi
fake=${CANDIDATE_CHECK_STEPS:-}
if [ -z "$fake" ]; then
  [ "$(git rev-parse HEAD)" = "$(git rev-parse --verify -q "$commit^{commit}")" ] || { echo "HEAD is not $commit"; exit 2; }
  [ -z "$(git status --porcelain -- .)" ] || { echo "the tree has changes: the check is of $commit alone"; exit 2; }
  git rev-parse --verify -q "$prev^{commit}" > /dev/null || { echo "no $prev"; exit 2; }
fi
mkdir -p "$O" || exit 2
: > "$O/steps.txt"
say() { echo "$*" | tee -a "$O/steps.txt"; }

fds=() holders=()
release_slots() {
  local fd p i
  for fd in "${fds[@]}"; do exec {fd}>&-; done
  for p in "${holders[@]}"; do
    for ((i = 0; i < 50; i++)); do kill -0 "$p" 2>/dev/null || break; sleep 0.2; done
    kill -0 "$p" 2>/dev/null && kill -TERM "$p" 2>/dev/null
  done
}
trap release_slots EXIT
for i in $(seq 2 "${HAETTY_HEAVY_SLOTS:-2}"); do
  f=$O/hold$i
  rm -f "$f" "$f.out"; mkfifo "$f" || exit 2
  env -u HAETTY_HEAVY_SLOT "$here/tools/heavy.sh" --hold "candidate-check $commit: nothing beside it" < "$f" > "$f.out" 2>&1 &
  holders+=($!)
  exec {fd}> "$f"
  fds+=("$fd")
  t0=$(date +%s)
  until grep -q '^SLOT' "$f.out" 2>/dev/null; do
    kill -0 "${holders[-1]}" 2>/dev/null || { say "could not hold a heavy slot: $(cat "$f.out")"; exit 2; }
    [ $(( $(date +%s) - t0 )) -lt 21600 ] || { say "no free heavy slot in 6 h"; exit 2; }
    sleep 2
  done
done
say "== alone: $("$here/tools/heavy.sh" --status)"

. tools/machine.sh
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-$HAETTY_TEST_BASE}
unset HAETTY_PROXIED HAETTY_PROXY_DIR DISPLAY WAYLAND_DISPLAY CLAUDECODE CLAUDE_CODE_ENTRYPOINT CLAUDE_CODE_SESSION_ID
for v in $(env | grep -o '^HAETTY_TAB[A-Z_]*\|^HAETTY_SESSION[A-Z_]*'); do unset "$v"; done
. tools/stage/e.sh
stable() {
  local p
  for p in $(pgrep -u "$USER" -x haetty); do
    case "$(readlink "/proc/$p/exe")" in "$HOME"/.local/opt/haetty/*) echo "$p $(cut -d' ' -f22 "/proc/$p/stat")" ;; esac
  done | sort
}
stable > "$O/stable-before.txt"
failed=
step() {
  local name=$1 rc
  shift
  say "== $name $(date +%T)"
  if [ -n "$fake" ]; then "$fake" "$name" > "$O/$name.log" 2>&1; else "$@" > "$O/$name.log" 2>&1; fi
  rc=$?
  say "== $name exit $rc $(date +%T)"
  [ $rc = 0 ] || failed="$failed $name"
}
step run-all bash scripts/e2e/run-all.sh
step soak-ghostty bash scripts/e2e/soak-short.sh "$O/soak-ghostty.csv"
step soak-native env E2E_ENGINE=native bash scripts/e2e/soak-short.sh "$O/soak-native.csv"
step soak-verdict bash tools/test-soak-verdict.sh
step install bash tools/test-install-stable.sh "$prev" "$commit"
step release env -u HAETTY_TEST_TMP bash tools/release.sh "$commit" --out "$O/release"
step check-range bash tools/check-range.sh "$prev..$commit"
stable > "$O/stable-after.txt"
if cmp -s "$O/stable-before.txt" "$O/stable-after.txt"; then
  say "stable: same PIDs and start times ($(wc -l < "$O/stable-before.txt"))"
else
  say "stable: CHANGED"; failed="$failed stable"
fi
if [ -z "$failed" ]; then say "CANDIDATE $commit: PASS"; else say "CANDIDATE $commit: FAIL:$failed"; exit 1; fi
