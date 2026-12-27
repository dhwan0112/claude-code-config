#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_GATE_MARKS HAETTY_COMMIT_MODE
haetty_guard_init HAETTY_TEST_TMP || exit 3
unset GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL CARGO_TARGET_DIR
r=$HAETTY_RUN/repo
export HOME=$HAETTY_RUN/home FAKE_LOG=$HAETTY_RUN/fake.log HAETTY_REPO=$r HAETTY_WTROOT=$HAETTY_RUN/wt
export HAETTY_WORK=$HAETTY_RUN/work HAETTY_TEST_BASE=$HAETTY_RUN/tmp HAETTY_TEST_TMP=$HAETTY_RUN/tmp HAETTY_DROPBOX=
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1 TMPDIR=$HAETTY_RUN/tmp
mkdir -p "$HOME" "$HAETTY_RUN/fake" "$HAETTY_TEST_TMP"
printf '#!/usr/bin/env bash\necho "cargo $*" >> "$FAKE_LOG"\necho "test result: ok. 1 passed; 0 failed; 0 ignored"\n' > "$HAETTY_RUN/fake/cargo"
chmod +x "$HAETTY_RUN/fake/cargo"
export PATH=$HAETTY_RUN/fake:$PATH
git init -q -b main "$r"
git -C "$r" config user.name t
git -C "$r" config user.email t@example.invalid
h=$r/haetty
mkdir -p "$h/tools/stage" "$h/tools/hooks" "$h/scripts" "$h/docs" "$h/crates/haetty-daemon/src" "$h/crates/haetty-cc/src"
cp "$here/stage/c.sh" "$here/stage/e.sh" "$here/stage/gatemark.sh" "$here/stage/msg-check.sh" "$here/stage/stage.sh" "$here/stage/doc-tests.tsv" "$h/tools/stage/"
cp "$here/machine.sh" "$here/check-protected.sh" "$here/protected-paths" "$h/tools/"
cp "$here/hooks/protected.sh" "$h/tools/hooks/"
printf '#!/usr/bin/env bash\necho push >> "$FAKE_LOG"\n' > "$h/tools/stage/push.sh"
printf '#!/usr/bin/env bash\necho pre-commit >> "$FAKE_LOG"\n' > "$h/tools/hooks/pre-commit.sh"
printf '#!/usr/bin/env bash\necho check-exec >> "$FAKE_LOG"\n' > "$h/tools/check-exec.sh"
printf '#!/usr/bin/env bash\necho check-comments >> "$FAKE_LOG"\n' > "$h/tools/check-comments.sh"
printf 'import os\nw = os.path.isdir(os.path.join(os.environ["HAETTY_WTROOT"], os.environ.get("FAKE_STAGE", "-")))\nopen(os.environ["FAKE_LOG"], "a").write("check-docs worktree=%%s\\n" %% ("yes" if w else "no"))\n' > "$h/tools/check-docs.py"
printf '#!/usr/bin/env bash\necho gate >> "$FAKE_LOG"\necho "GATE fail=${FAKE_GATE:-0}"\n' > "$h/scripts/gate.sh"
printf '# haetty handoff\n\n## 1. Current state\n\n- start\n' > "$h/docs/HANDOFF.md"
printf '| 1 | x |\n' > "$h/docs/RULES.md"
printf 'notes\n' > "$h/docs/notes.md"
printf 'fn a() {}\n' > "$h/crates/haetty-daemon/src/a.rs"
printf 'fn b() {}\n' > "$h/crates/haetty-cc/src/b.rs"
git -C "$r" add -A
git -C "$r" commit -q -m "Start"
pass=0 fail=0
ok() { pass=$((pass + 1)); echo "PASS $1"; }
bad() { fail=$((fail + 1)); echo "FAIL $1"; sed 's/^/  | /' "$HAETTY_RUN/out.txt" | tail -12; echo "  | log: $(tr '\n' ';' < "$FAKE_LOG")"; }
logs() { if grep -q -- "$2" "$FAKE_LOG"; then ok "$1"; else bad "$1"; fi; }
nolog() { if grep -q -- "$2" "$FAKE_LOG"; then bad "$1"; else ok "$1"; fi; }
is() { if [ "$2" = "$3" ]; then ok "$1"; else bad "$1: '$2', wanted '$3'"; fi; }
msg=$HAETTY_RUN/msg.txt
stage() { : > "$FAKE_LOG"; FAKE_STAGE=$2 bash "$h/tools/stage/stage.sh" "$@" > "$HAETTY_RUN/out.txt" 2>&1; }
cc() { : > "$FAKE_LOG"; printf '%s\n' "$1" > "$msg"; (cd "$2" && bash "$h/tools/stage/c.sh" "$msg") > "$HAETTY_RUN/out.txt" 2>&1; }
change() { printf '%s\n' "$3" >> "$1/$2"; }

stage start s1 "rest"
w=$HAETTY_WTROOT/s1
logs "start: the worktree exists when the in-progress line is checked" "check-docs worktree=yes"
nolog "start: the in-progress line (documents only) runs no gate" "^gate"
is "start: main has the in-progress commit" "$(git -C "$r" log -1 --format=%s main)" "HANDOFF: in progress - stage s1"
is "start: the new branch includes it" "$(git -C "$w" rev-parse HEAD)" "$(git -C "$r" rev-parse main)"
logs "start: the push comes after" "^push"
[ "$(sed -n '$p' "$FAKE_LOG")" = push ] && ok "start: the push is the last step" || bad "start: the push is the last step"

change "$w/haetty" docs/notes.md more
cc "Notes" "$w/haetty"
logs "a documents commit runs the document checks" "check-docs"
nolog "a documents commit runs no gate" "^gate"
nolog "a documents commit runs no cargo test" "^cargo"
is "a documents commit is made" "$(git -C "$w" log -1 --format=%s)" "Notes"

change "$w/haetty" docs/RULES.md "| 2 | y |"
cc "Rules" "$w/haetty"
logs "a documents commit that a test reads runs that test" "cargo test --no-fail-fast -p haetty-cc lessons::"

change "$w/haetty" crates/haetty-daemon/src/a.rs "fn c() {}"
cc "Code" "$w/haetty"
logs "a code commit on a stage branch runs the changed crate's tests" "cargo test --no-fail-fast -p haetty-daemon"
nolog "...and not another crate's" "-p haetty-cc"
nolog "...and no gate" "^gate"
logs "...and the pre-commit checks" "pre-commit"
is "a light commit is made" "$(git -C "$w" log -1 --format=%s)" "Code"

before=$(git -C "$r" rev-parse main)
stage finish
grep -q "NOT FINISHED: no full gate" "$HAETTY_RUN/out.txt" && ok "finish names the missing gate" || bad "finish names the missing gate"
is "finish without a gate pass leaves main" "$(git -C "$r" rev-parse main)" "$before"

FAKE_GATE=1 stage gate
logs "a failing gate is run" "^gate"
is "a failing gate records no pass" "$(find "$HAETTY_WORK/gate-pass" -type f 2> /dev/null | wc -l)" 0
stage finish
is "finish after a failing gate leaves main" "$(git -C "$r" rev-parse main)" "$before"

stage gate
grep -q "gate pass recorded" "$HAETTY_RUN/out.txt" && ok "a passing gate records its pass" || bad "a passing gate records its pass"
tip=$(git -C "$w" rev-parse HEAD)
stage finish
is "finish after the gate fast-forwards main to the tip" "$(git -C "$r" rev-parse main)" "$tip"
logs "finish pushes" "^push"
[ ! -d "$w" ] && ok "finish removes the worktree" || bad "finish removes the worktree"

stage start s2 "rest"
w=$HAETTY_WTROOT/s2
change "$w/haetty" crates/haetty-cc/src/b.rs "fn d() {}"
cc "Code 2" "$w/haetty"
stage gate
change "$w/haetty" docs/HANDOFF.md "- after the gate"
cc "Record" "$w/haetty"
logs "a documents commit after the gate reads HANDOFF's test" "reftest::every_scene_has_a_windows_frame_or_a_line_in_pw"
tip=$(git -C "$w" rev-parse HEAD)
stage finish
logs "finish runs the document checks of the documents after the gate pass" "check-docs"
nolog "...but not the gate again" "^gate"
is "documents after a gate pass do not hold the merge" "$(git -C "$r" rev-parse main)" "$tip"

stage start s3 "rest"
w=$HAETTY_WTROOT/s3
change "$w/haetty" crates/haetty-cc/src/b.rs "fn e() {}"
cc "Code 3" "$w/haetty"
stage gate
change "$w/haetty" crates/haetty-daemon/src/a.rs "fn f() {}"
cc "Code 4" "$w/haetty"
before=$(git -C "$r" rev-parse main)
stage finish
grep -q "NOT FINISHED: no full gate" "$HAETTY_RUN/out.txt" && ok "a code commit after the gate pass needs the gate again" || bad "a code commit after the gate pass needs the gate again"
is "...and main stays" "$(git -C "$r" rev-parse main)" "$before"
rm -f "$HAETTY_WORK/current-wt"

change "$h" crates/haetty-daemon/src/a.rs "fn g() {}"
cc "Code on main" "$h"
logs "a code commit on main runs the whole gate" "^gate"
nolog "...not the light tests" "^cargo"
is "...and records its pass" "$(grep -l "commit=$(git -C "$r" rev-parse HEAD)" "$HAETTY_WORK"/gate-pass/* | wc -l)" 1

change "$h" crates/haetty-cc/src/b.rs "fn h() {}"
printf 'Co-Authored-By: someone\n' > "$msg.co"
: > "$FAKE_LOG"; (cd "$h" && bash tools/stage/c.sh "$msg.co") > "$HAETTY_RUN/out.txt" 2>&1
grep -q "NOT COMMITTED" "$HAETTY_RUN/out.txt" && ok "the message check still comes first" || bad "the message check still comes first"
nolog "...before any test" "^cargo"
is "start leaves no message file in the shared /tmp" "$(find "$TMPDIR" -maxdepth 1 -name 'stage-msg.*' | wc -l)" 0
git -C "$r" reset -q --hard HEAD

guarded=crates/haetty-cc/src/report.rs
git -C "$r" checkout -q -b guarded-side main
mkdir -p "$h/crates/haetty-cc/src"; printf 'fn r() {}\n' > "$h/$guarded"
git -C "$r" add -A; git -C "$r" commit -q -m $'Guarded\n\nprotected area, approved (the person, a test).'
git -C "$r" checkout -q main
change "$h" docs/notes.md "beside the guarded side"
git -C "$r" commit -qam "Beside"
printf 'fn t() {}\n' > "$h/$guarded"
cc "Guarded here" "$h"
grep -q "protected area: $guarded" "$HAETTY_RUN/out.txt" && ok "c.sh refuses a protected file without the approval phrase" || bad "c.sh refuses a protected file without the approval phrase"
rm -f "$h/$guarded"
git -C "$r" merge -q --no-ff --no-commit guarded-side > /dev/null 2>&1
cc "Merge guarded-side" "$h"
grep -q "a merge, judged through its own commits" "$HAETTY_RUN/out.txt" && ok "c.sh lets a merge that brings an approved protected commit through" || bad "c.sh lets a merge that brings an approved protected commit through"
is "...and the merge is committed" "$(git -C "$r" rev-list --parents -n 1 HEAD | wc -w)" 3
git -C "$r" merge --abort > /dev/null 2>&1; git -C "$r" reset -q --hard HEAD

echo "TOTAL stage: $pass passed, $fail failed"
[ "$fail" = 0 ]
