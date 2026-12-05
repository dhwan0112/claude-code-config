#!/usr/bin/env bash
# PA evaluation, step 3: score a run by its diff only, on a fresh copy of the base commit in the slot (no PA text, no
# condition): fmt, clippy on both targets, the task's crates' tests, the tests added by the real commit then, and the
# hidden tests (tools/pa-eval/hidden/, never visible to a run). Writes RUN/score.txt.
#   tools/pa-eval/score.sh SLOT-NAME RUN-FOLDER      (RUN-FOLDER: $PA_EVAL_ROOT/runs/TASK-COND-N, or base / ref)
# "base" scores the untouched base commit, "ref" the real fix (each a control of the hidden tests).
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../heavy.sh" --label "pa-eval score $*" -- bash "$0" "$@"
. "$(dirname "$0")/common.sh"
S=$PA_ROOT/$1 O=$2
TASK=${3:-$(basename "$O" | sed -E 's/-[AC]-[0-9]+$//')}
pa_task "$TASK" || exit 2
D=$S/score
pa_fetch "$D" "$BASE" || exit 1
case $(basename "$O") in
  base) ;;
  ref) git -C "$D" fetch -q --no-tags "$PA_SRC" "$REF" && git -C "$D" checkout -q FETCH_HEAD -- haetty ;;
  *)
    ex=()
    for p in haetty/CLAUDE.md haetty/docs/HANDOFF.md haetty/docs/OPERATING.md haetty/docs/RULES.md haetty/docs/dev-commands.md haetty/docs/SELF-HOSTING.md haetty/docs/NORTH-STAR.md haetty/docs/DESIGN.md haetty/docs/CONNECT.md haetty/docs/pitfalls.md haetty/docs/person-checks.md 'haetty/docs/tokens/*' 'haetty/docs/design/*' 'skills/*' 'agents/*'; do ex+=(--exclude="$p"); done
    git -C "$D" apply --whitespace=nowarn "${ex[@]}" "$O/diff.patch" || { echo "SCORE apply: the diff does not apply" > "$O/score.txt"; exit 1; }
    ;;
esac
mkdir -p "$S/hidden" && cp "$PA_HERE"/hidden/* "$S/hidden/"
case $TASK in
  osc7) mkdir -p "$D/haetty/crates/haetty-proto/tests" && cp "$S/hidden/osc7.rs" "$D/haetty/crates/haetty-proto/tests/pa_hidden_osc7.rs" ;;
  lesson-rule) git -C "$PA_SRC" show "$REF:haetty/scripts/e2e/lessons.sh" > "$D/haetty/scripts/e2e/lessons.sh" ;;
esac
export PA_CHDIR=$D/haetty
pa_sandbox "$S" bash -s "$TASK" "$CRATES" "$S" > "$O/score.log" 2>&1 <<'SH'
TASK=$1 CRATES=$2 S=$3
r() { printf '%s\t%s\n' "$1" "$2"; }
cargo fmt --all -- --check > /dev/null 2>&1 && r fmt ok || r fmt FAIL
n=$(cargo clippy --all-targets 2>&1 | grep -cE '^(warning|error)'); r clippy-linux "$n"
n=$(cargo clippy --all-targets --target x86_64-pc-windows-gnu 2>&1 | grep -cE '^(warning|error)'); r clippy-windows "$n"
out=$(cargo test $CRATES 2>&1)
p=$(grep -oE '[0-9]+ passed' <<< "$out" | awk '{s+=$1} END {print s+0}'); f=$(grep -oE '[0-9]+ failed' <<< "$out" | awk '{s+=$1} END {print s+0}')
grep -qE '^error(\[|:)' <<< "$out" && f="$f+compile-error"
r tests "$p passed, $f failed"
grep -E '^test .* FAILED$|panicked' <<< "$out" | head -10 | sed 's/^/  /'
case $TASK in
  osc7)
    out=$(cargo test -p haetty-proto --test pa_hidden_osc7 2>&1)
    r hidden "$(grep -oE '[0-9]+ passed; [0-9]+ failed' <<< "$out" | tail -1)$(grep -qE '^error(\[|:)' <<< "$out" && echo ' compile-error')"
    grep -E 'panicked|left:|right:' <<< "$out" | head -6 | sed 's/^/  /'
    ;;
  lesson-rule)
    cargo build --release > /dev/null 2>&1 || r build FAIL
    out=$(bash scripts/e2e/xvfb.sh bash scripts/e2e/lessons.sh 2>&1)
    r visible-lessons.sh "$(grep -c '^PASS' <<< "$out") passed, $(grep -c '^FAIL' <<< "$out") failed"
    grep '^FAIL' <<< "$out" | head -5 | sed 's/^/  /'
    out=$(bash "$S/hidden/lesson-rule.sh" "$CARGO_TARGET_DIR/release/haetty" /tmp/pa-hidden 2>&1)
    r hidden "$(grep -oE '[0-9]+ passed, [0-9]+ failed' <<< "$out" | tail -1)"
    grep '^FAIL' <<< "$out" | head -5 | sed 's/^/  /'
    ;;
esac
SH
grep -vE '^  ' "$O/score.log" | grep -P '\t' > "$O/score.txt"; cat "$O/score.log"
