#!/usr/bin/env bash
set -u
for _v in $(git rev-parse --local-env-vars); do unset "$_v"; done
here=$(cd "$(dirname "$0")" && pwd)
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/heavy.sh" --label "check-range.sh $*" -- bash "$0" "$@"
. "$here/../scripts/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
windows=1 test=1 keep=0 range='' known_at='' fresh_rev=''
while [ $# -gt 0 ]; do
  a=$1; shift
  case "$a" in
    --no-windows) windows=0 ;;
    --no-test) test=0 ;;
    --keep) keep=1 ;;
    --known-at) [ $# -gt 0 ] || { echo "check-range.sh: --known-at needs a commit" >&2; exit 2; }; known_at=$1; shift ;;
    --fresh) [ $# -gt 0 ] || { echo "check-range.sh: --fresh needs a commit" >&2; exit 2; }; fresh_rev=$1; shift ;;
    -h|--help) printf '%s\n' 'usage: HAETTY_TEST_TMP=DIR tools/check-range.sh [--known-at COMMIT] [--fresh COMMIT] RANGE    (e.g. origin/main..HEAD)' 'details: docs/code/tools.md'; exit 0 ;;
    *) range=$a ;;
  esac
done
[ -n "$range" ] || { echo "usage: check-range.sh [--no-windows] [--no-test] [--keep] [--known-at COMMIT] [--fresh COMMIT] RANGE" >&2; exit 2; }
top=$(git -C "$here" rev-parse --show-toplevel) || exit 2
export CARGO_TARGET_DIR=${HAETTY_CHECK_TARGET:-${CARGO_TARGET_DIR:-$top/haetty/target}}
. "$here/machine.sh"
command -v zig > /dev/null || { echo "check-range.sh: zig is not on PATH (libghostty-vt-sys needs it)" >&2; exit 2; }
command -v cargo > /dev/null || { echo "check-range.sh: cargo is not on PATH" >&2; exit 2; }
[ $windows = 1 ] && ! rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu && {
  echo "note: x86_64-pc-windows-gnu not installed: Windows clippy skipped"; windows=0; }
commits=$(git -C "$top" rev-list --reverse "$range" -- haetty) || exit 2
for _v in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*|CLAUDE_PID|HAETTY_SESSION_ID|HAETTY_INSTANCE)='); do
  unset "${_v%=}"
done
if [ -x /usr/bin/gnucat ] && [ "$(readlink -f "$(command -v cat)")" != /usr/bin/gnucat ]; then
  gnubin=$HAETTY_RUN/gnubin; mkdir -p "$gnubin"
  for _f in /usr/bin/gnu*; do _n=${_f#/usr/bin/gnu}; [ -n "$_n" ] && ln -sf "$_f" "$gnubin/$_n"; done
  export PATH=$gnubin:$PATH
  echo "note: GNU coreutils first on PATH ($gnubin), session markers removed"
fi
known_file=$here/known-gate-failures
if [ -n "$known_at" ]; then
  known_blob=$(git -C "$top" rev-parse --verify -q "$known_at^{commit}") || { echo "check-range.sh: --known-at: no commit $known_at" >&2; exit 2; }
  known_file=$HAETTY_RUN/known-gate-failures.at-$known_blob
  git -C "$here/.." show "$known_blob:./tools/known-gate-failures" > "$known_file" 2>/dev/null || { echo "check-range.sh: $known_at has no tools/known-gate-failures" >&2; exit 2; }
  echo "note: the known list is $known_at's own, not the one beside this script"
fi
if [ -f "$known_file" ]; then
  bad=$(grep -vE '^(#|$)' "$known_file" | awk -F'\t' '$1 !~ /^[0-9a-f]{40}$/ || $2 !~ /^(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+)(,(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+))*$/ || NF < 5')
  [ -z "$bad" ] || { echo "check-range.sh: malformed line(s) in $known_file:" >&2; echo "$bad" >&2; exit 2; }
fi
known_steps() { [ -f "$known_file" ] && awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print $2 }' "$known_file" | paste -sd,; }
. "$here/known-gate-judge.sh"
known_fix() { awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print substr($4, 1, 7) }' "$known_file"; }
[ -n "$commits" ] || { echo "no commit in $range changes haetty/"; exit 0; }
code_of() { git -C "$top" ls-tree -r "$1" -- haetty | grep -vE $'\t''haetty/(docs/|.*\.md$)' | sha1sum | cut -c1-12; }
where() {
  local w; w=$(echo "$1" | grep -E '^ *--> ' | sort -u | head -3 | sed 's/^ *--> //' | paste -sd' ')
  [ -n "$w" ] && echo "$w" || echo "$1" | grep -m1 -E '^(warning|error)' | cut -c1-120
}
code_fresh=
if [ -n "$fresh_rev" ]; then
  fresh_full=$(git -C "$top" rev-parse --verify -q "$fresh_rev^{commit}") || { echo "check-range.sh: --fresh: no commit $fresh_rev" >&2; exit 2; }
  code_fresh=$(code_of "$fresh_full")
fi
store=${HAETTY_CHECK_STORE:-$HAETTY_WORK/check-store}
use_store=1
store_tools=$(printf '%s\n' "$(rustc -V 2>&1 && echo ok)" "$(cargo -V 2>&1 && echo ok)" "$(zig version 2>&1 && echo ok)")
[ "$(printf '%s\n' "$store_tools" | grep -c '^ok$')" = 3 ] || { use_store=0; echo "note: a toolchain version could not be read: the result store is not used"; }
store_base=$(printf '%s\n' "$store_tools" "check-range=$(sha256sum < "$here/check-range.sh")" "judge=$(sha256sum < "$here/known-gate-judge.sh")" "guard=$(sha256sum < "$here/../scripts/test-guard.sh")" "windows=$windows test=$test" "host=$(hostname)")
store_key() { printf '%s\ncode=%s\n' "$store_base" "$1" | sha256sum | cut -d' ' -f1; }
store_load() {
  local f=$store/$1 line n=0 hdr=0 key='' sc='' sd='' steps=x broken=x failed=x
  [ -f "$f" ] && [ ! -L "$f" ] || return 1
  while IFS= read -r line; do
    n=$((n + 1))
    case "$n:$line" in
      1:"haetty-check-store 1") hdr=1 ;;
      2:key=*) key=${line#key=} ;;
      3:commit=*) sc=${line#commit=} ;;
      4:date=*) sd=${line#date=} ;;
      5:steps=*) steps=${line#steps=} ;;
      6:broken=*) broken=${line#broken=} ;;
      7:failed=*) failed=${line#failed=} ;;
      *) return 1 ;;
    esac
  done < "$f"
  [ "$n" = 7 ] && [ $hdr = 1 ] && [ "$key" = "$1" ] && [ -z "$steps" ] && [ "$broken" = 0 ] && [ -z "$failed" ] || return 1
  [[ "$sc" =~ ^[0-9a-f]{7,40}$ ]] && [[ "$sd" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || return 1
  s_commit=$sc s_date=$sd
}
store_save() {
  local tmp
  [ $use_store = 1 ] || return 0
  mkdir -p "$store" 2>/dev/null && tmp=$(mktemp "$store/.tmp.XXXXXX" 2>/dev/null) || return 0
  printf 'haetty-check-store 1\nkey=%s\ncommit=%s\ndate=%s\nsteps=%s\nbroken=%s\nfailed=%s\n' "$1" "$2" "$(date +%F)" "$(echo $3)" "$4" "$(printf '%s\n' "$5" | paste -sd,)" > "$tmp" \
    && mv -f "$tmp" "$store/$1" || rm -f "$tmp"
}
fails=0 knowns=0 reused=0 n=0 last_code='' last_result='' last_commit='' last_steps='' last_failed='' last_broken=0
for c in $commits; do
  n=$((n + 1))
  short=$(git -C "$top" rev-parse --short=7 "$c")
  subj=$(git -C "$top" log -1 --format=%s "$c" | cut -c1-70)
  code=$(code_of "$c")
  run=0
  if [ "$code" = "$last_code" ]; then
    why=$last_result steps=$last_steps failed=$last_failed broken=$last_broken same=" (same code as $last_commit)"
  else
    same='' key=''
    [ $use_store = 1 ] && key=$(store_key "$code")
    if [ -n "$key" ] && [ "$code" != "$code_fresh" ] && store_load "$key"; then
      reused=$((reused + 1))
      why='' steps='' failed='' broken=0 same=" (stored: checked $s_date as $s_commit)"
      last_code=$code last_result='' last_commit=$short last_steps='' last_failed='' last_broken=0
    else
      run=1
    fi
  fi
  if [ $run = 1 ]; then
    wt=$HAETTY_RUN/check-$short
    haetty_guard "$wt"
    git -C "$top" worktree add -q --detach "$wt" "$c" || { echo "$short  ERROR worktree"; exit 2; }
    cd "$wt/haetty" || exit 2
    why='' steps='' failed='' broken=0
    cargo fmt --all -- --check > "$wt.fmt.log" 2>&1 || { why="fmt: $(grep -m1 '^Diff in' "$wt.fmt.log" | cut -c1-90) (output: $wt.fmt.log)"; steps=fmt; }
    if grep -q 'check-test-portability' tools/check-range.sh && ! python3 -I tools/check-test-portability.py > "$wt.port.log" 2>&1; then
      why="${why:+$why; }portability: $(grep -m1 -v '^test portability' "$wt.port.log" | cut -c1-100)"; steps="$steps portability"
    fi
    find crates -name '*.rs' -exec touch {} +
    out=$(cargo clippy --all-targets 2>&1)
    if echo "$out" | grep -qE '^(warning|error)'; then
      echo "$out" > "$wt.clippy-linux.log"
      why="${why:+$why; }clippy linux: $(where "$out") (output: $wt.clippy-linux.log)"; steps="$steps clippy-linux"
    fi
    if [ $windows = 1 ]; then
      out=$(cargo clippy --all-targets --target x86_64-pc-windows-gnu 2>&1)
      if echo "$out" | grep -qE '^(warning|error)'; then
        echo "$out" > "$wt.clippy-windows.log"
        why="${why:+$why; }clippy windows: $(where "$out") (output: $wt.clippy-windows.log)"; steps="$steps clippy-windows"
      fi
    fi
    if [ $test = 1 ]; then
      out=$(cargo test --no-fail-fast 2>&1)
      if echo "$out" | grep -qE 'FAILED|panicked|^error(\[|:)' || ! echo "$out" | grep -q '^test result'; then
        failed=$(echo "$out" | sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' | sort -u)
        { echo "$out" | grep -qE '^error(\[|: could not compile)' || ! echo "$out" | grep -q '^test result'; } && broken=1
        echo "$out" > "$wt.test.log"
        why="${why:+$why; }test: $(echo "$out" | grep -E '^test .* FAILED|^error' | head -3 | paste -sd' ' | cut -c1-160) (output: $wt.test.log)"
        steps="$steps test"
      fi
    fi
    cd "$top" || exit 2
    [ $keep = 1 ] || git -C "$top" worktree remove --force "$wt"
    last_code=$code last_result=$why last_commit=$short last_steps=$steps last_failed=$failed last_broken=$broken
    [ -z "$key" ] || store_save "$key" "$short" "$steps" "$broken" "$failed"
  fi
  listed=$(known_steps "$c")
  if [ -z "$steps" ]; then
    result="PASS$same${listed:+ (listed in known-gate-failures, passes now)}"
  else
    unlisted=$(known_unlisted "$listed" "$steps" "$failed" "$broken" | xargs)
    if [ -n "$listed" ] && [ -z "$unlisted" ]; then
      result="KNOWN — $why$same (known-gate-failures; fixed in $(known_fix "$c"))"; knowns=$((knowns + 1))
    else
      result="FAIL — $why$same${listed:+ (listed for $listed only; also failing:$unlisted)}"; fails=$((fails + 1))
    fi
  fi
  printf '%s  %-72s %s\n' "$short" "$subj" "$result"
done
git -C "$top" worktree prune
changed=$(git -C "$top" log --format=%h "$range" -- haetty/tools/known-gate-failures | paste -sd' ')
[ -z "$changed" ] || echo "NOTE: tools/known-gate-failures changed in this range ($changed): every new entry needs the user's approval (CLAUDE.md)"
echo "TOTAL check-range $range: $n commit(s) changing haetty/, $fails failing, $knowns known, $reused from the store"
[ $fails -gt 125 ] && fails=125
exit $fails
