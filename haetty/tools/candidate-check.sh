#!/usr/bin/env bash
set -u
for _v in $(git rev-parse --local-env-vars); do unset "$_v"; done
orig=("$@")
mode=--tip-only
[ "${1:-}" != --every-commit ] || { mode=''; shift; }
[ $# = 3 ] || { printf '%s\n' 'usage: tools/candidate-check.sh [--every-commit] PREVIOUS-TAG COMMIT OUTDIR    (e.g. haetty-v0.9.0 147fbb4 /var/tmp/…/cand)' '  default: check-range builds only COMMIT and bisects if it fails; --every-commit builds each commit of the range' 'details: docs/code/tools.md'; exit 2; }
prev=$1 commit=$2 O=$3
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here" || exit 2
if [ -z "${HAETTY_HEAVY_SLOT:-}" ]; then
  exec "$here/tools/heavy.sh" --label "candidate-check $commit" -- bash "$0" "${orig[@]}"
fi
fake=${CANDIDATE_CHECK_STEPS:-}
cfull=$(git rev-parse --verify -q "$commit^{commit}") || { echo "no commit $commit"; exit 2; }
for f in tools/known-gate-failures tools/known-gate-judge.sh tools/check-range.sh; do
  git cat-file -e "$cfull:./$f" 2>/dev/null || { echo "$commit has no $f"; exit 2; }
  cmp -s <(git show "$cfull:./$f") "$f" || { echo "refusing: $f beside this script differs from $commit's: check out $commit and run its script"; exit 2; }
done
if [ -z "$fake" ]; then
  [ "$(git rev-parse HEAD)" = "$cfull" ] || { echo "HEAD is not $commit"; exit 2; }
  [ -z "$(git status --porcelain -- .)" ] || { echo "the tree has changes: the check is of $commit alone"; exit 2; }
  git rev-parse --verify -q "$prev^{commit}" > /dev/null || { echo "no $prev"; exit 2; }
fi
mkdir -p "$O" || exit 2
: > "$O/steps.txt"
say() { echo "$*" | tee -a "$O/steps.txt"; }
if [ -n "$mode" ]; then say "== check-range: tip-only (full checks on $commit alone, light checks and stored results on the rest, a bisection if the tip fails; --every-commit builds each commit)"; else say "== check-range: every commit"; fi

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
export HAETTY_PROJ=$here
. tools/stage/e.sh
cd "$here" || exit 2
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
  if [ -n "$fake" ]; then "$fake" "$name" "$@" > "$O/$name.log" 2>&1; else "$@" > "$O/$name.log" 2>&1; fi
  rc=$?
  say "== $name exit $rc $(date +%T)"
  [ $rc = 0 ] || failed="$failed $name"
}
step run-all bash scripts/e2e/run-all.sh
step soak-ghostty env E2E_ENGINE=ghostty bash scripts/e2e/soak-short.sh "$O/soak-ghostty.csv"
step soak-native env E2E_ENGINE=native bash scripts/e2e/soak-short.sh "$O/soak-native.csv"
step soak-verdict bash tools/test-soak-verdict.sh
step install bash tools/test-install-stable.sh "$prev" "$commit"
step release env -u HAETTY_TEST_TMP bash tools/release.sh "$commit" --out "$O/release"
step check-range bash tools/check-range.sh --known-at "$cfull" --fresh "$cfull" $mode "$prev..$commit"
stable > "$O/stable-after.txt"
if cmp -s "$O/stable-before.txt" "$O/stable-after.txt"; then
  say "stable: same PIDs and start times ($(wc -l < "$O/stable-before.txt"))"
else
  say "stable: CHANGED"; failed="$failed stable"
fi
one_asset() {
  local n
  n=$(find "$O/release" -maxdepth 1 -type f -name "$1" 2>/dev/null | wc -l)
  [ "$n" = 1 ] && find "$O/release" -maxdepth 1 -type f -name "$1" -printf '%f\n'
}
rm -f "$O/release/candidate-pass.txt"
if [ -z "$failed" ]; then
  lt=$(one_asset 'haetty-*-x86_64-linux.tar.gz') && wz=$(one_asset 'haetty-*-x86_64-windows.zip') || failed="$failed release-assets"
fi
if [ -z "$failed" ]; then
  { echo "candidate $cfull passed $(date -u +%Y-%m-%dT%H:%M:%SZ)"; (cd "$O/release" && sha256sum "$lt" "$wz"); } > "$O/release/candidate-pass.txt.new" \
    && mv "$O/release/candidate-pass.txt.new" "$O/release/candidate-pass.txt" || failed="$failed pass-record"
fi
if [ -z "$failed" ]; then say "CANDIDATE $commit: PASS"; else say "CANDIDATE $commit: FAIL:$failed"; exit 1; fi
