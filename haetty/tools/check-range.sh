#!/usr/bin/env bash
# Checks every commit of a range on its own (CLAUDE.md: every commit passes the gate alone).
#
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/check-range.sh haetty-v0.1.1..HEAD
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/check-range.sh origin/main..HEAD     # before a push
#
# For each commit of the range (oldest first) that changes `haetty/`, a temporary detached worktree in the test
# run directory runs the quick gate:
#   fmt      cargo fmt --all -- --check
#   clippy   cargo clippy --all-targets, Linux and x86_64-pc-windows-gnu, with every .rs file touched first so
#            cached warnings cannot hide (one run per target, judged on its own output)
#   test     cargo test --no-fail-fast (FAILED, panicked or a compile error fails it; every test binary runs)
#   portability  tools/check-test-portability.py, the gate's step, in a commit whose own check-range.sh runs it
#            (RULES #143; older commits are judged by the steps they had)
# A commit whose code is the same as the last one checked — it changes only Markdown or other docs under
# haetty/ — gets that commit's result ("same code as …") instead of a second run.
# Prints one line per commit — PASS, KNOWN or FAIL — and a summary; exits with the number of FAIL commits (at
# most 125). KNOWN: a pushed commit listed in tools/known-gate-failures whose failing steps are all steps listed
# there, a step test=NAME covering only that one test's failure (tools/known-gate-judge.sh; history is not
# rewritten); any other failure is FAIL. The list is read from this checkout; a change of it
# inside the range is reported (a new entry needs the user's approval, CLAUDE.md). Tag conditions: "0 failing".
# Options: --no-windows (skip the Windows clippy), --no-test (fmt and clippy only), --keep (keep worktrees).
# Builds use $HAETTY_CHECK_TARGET, else $CARGO_TARGET_DIR, else <repo>/haetty/target — the usual one, so the
# dependencies (libghostty-vt: Zig, a Ghostty checkout) are not built again; per commit only what changed is.
# Zig comes from tools/machine.sh ($HAETTY_ZIG_BIN). Writes only in the test run directory and that target
# directory; never changes a branch, the index or history.
set -u
here=$(cd "$(dirname "$0")" && pwd)
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/heavy.sh" --label "check-range.sh $*" -- bash "$0" "$@"   # at most two heavy jobs (tools/heavy.sh)
. "$here/../scripts/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
windows=1 test=1 keep=0 range=
for a in "$@"; do
  case "$a" in
    --no-windows) windows=0 ;;
    --no-test) test=0 ;;
    --keep) keep=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) range=$a ;;
  esac
done
[ -n "$range" ] || { echo "usage: check-range.sh [--no-windows] [--no-test] [--keep] RANGE" >&2; exit 2; }
top=$(git -C "$here" rev-parse --show-toplevel) || exit 2
export CARGO_TARGET_DIR=${HAETTY_CHECK_TARGET:-${CARGO_TARGET_DIR:-$top/haetty/target}}
. "$here/machine.sh"
command -v zig > /dev/null || { echo "check-range.sh: zig is not on PATH (libghostty-vt-sys needs it)" >&2; exit 2; }
command -v cargo > /dev/null || { echo "check-range.sh: cargo is not on PATH" >&2; exit 2; }
[ $windows = 1 ] && ! rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-gnu && {
  echo "note: x86_64-pc-windows-gnu not installed: Windows clippy skipped"; windows=0; }
commits=$(git -C "$top" rev-list --reverse "$range" -- haetty) || exit 2
# The environment old commits were written for (P1c, kramers 2026-11-12). A session inside Claude Code or a haetty
# tab passes its markers on; commits before K2 do not strip them in their tests. Ubuntu 26.04's uutils `cat` stops
# after the first read from a raw terminal; fixtures before 0a23bf0 use `cat`: GNU coreutils first on PATH when the
# system has them as gnu* (package gnu-coreutils).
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
# Every entry: a full hash, then steps from the five names — a malformed line is an error, never ignored.
if [ -f "$known_file" ]; then
  bad=$(grep -vE '^(#|$)' "$known_file" | awk -F'\t' '$1 !~ /^[0-9a-f]{40}$/ || $2 !~ /^(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+)(,(fmt|clippy-linux|clippy-windows|test|portability|test=[A-Za-z0-9_:]+))*$/ || NF < 5')
  [ -z "$bad" ] || { echo "check-range.sh: malformed line(s) in $known_file:" >&2; echo "$bad" >&2; exit 2; }
fi
known_steps() { [ -f "$known_file" ] && awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print $2 }' "$known_file" | paste -sd,; }
. "$here/known-gate-judge.sh"
known_fix() { awk -F'\t' -v c="$1" '!/^#/ && $1 == c { print substr($4, 1, 7) }' "$known_file"; }
[ -n "$commits" ] || { echo "no commit in $range changes haetty/"; exit 0; }
# The code of a commit: haetty/ without Markdown and docs/ (they cannot change a gate result).
code_of() { git -C "$top" ls-tree -r "$1" -- haetty | grep -vE $'\t''haetty/(docs/|.*\.md$)' | sha1sum | cut -c1-12; }
# Where the warnings or errors are (file:line), else the first message.
where() {
  local w; w=$(echo "$1" | grep -E '^ *--> ' | sort -u | head -3 | sed 's/^ *--> //' | paste -sd' ')
  [ -n "$w" ] && echo "$w" || echo "$1" | grep -m1 -E '^(warning|error)' | cut -c1-120
}
fails=0 knowns=0 n=0 last_code= last_result= last_commit= last_steps= last_failed= last_broken=0
for c in $commits; do
  n=$((n + 1))
  short=$(git -C "$top" rev-parse --short=7 "$c")
  subj=$(git -C "$top" log -1 --format=%s "$c" | cut -c1-70)
  code=$(code_of "$c")
  if [ "$code" = "$last_code" ]; then
    why=$last_result steps=$last_steps failed=$last_failed broken=$last_broken same=" (same code as $last_commit)"
  else
    same=
    wt=$HAETTY_RUN/check-$short
    haetty_guard "$wt"
    git -C "$top" worktree add -q --detach "$wt" "$c" || { echo "$short  ERROR worktree"; exit 2; }
    cd "$wt/haetty" || exit 2
    why= steps= failed= broken=0
    cargo fmt --all -- --check > "$wt.fmt.log" 2>&1 || { why="fmt: $(grep -m1 '^Diff in' "$wt.fmt.log" | cut -c1-90)"; steps=fmt; }
    if grep -q 'check-test-portability' tools/check-range.sh && ! python3 -I tools/check-test-portability.py > "$wt.port.log" 2>&1; then
      why="${why:+$why; }portability: $(grep -m1 -v '^test portability' "$wt.port.log" | cut -c1-100)"; steps="$steps portability"
    fi
    find crates -name '*.rs' -exec touch {} +
    out=$(cargo clippy --all-targets 2>&1)
    if echo "$out" | grep -qE '^(warning|error)'; then
      why="${why:+$why; }clippy linux: $(where "$out")"; steps="$steps clippy-linux"
    fi
    if [ $windows = 1 ]; then
      out=$(cargo clippy --all-targets --target x86_64-pc-windows-gnu 2>&1)
      if echo "$out" | grep -qE '^(warning|error)'; then
        why="${why:+$why; }clippy windows: $(where "$out")"; steps="$steps clippy-windows"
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
echo "TOTAL check-range $range: $n commit(s) changing haetty/, $fails failing, $knowns known"
[ $fails -gt 125 ] && fails=125
exit $fails
