#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER
haetty_guard_init HAETTY_TEST_TMP || exit 3
unset HAETTY_GATE_INNER HAETTY_GATE_VERBOSE HAETTY_GATE_STEP_LINES HAETTY_GATE_FAIL_LINES
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }
S=$here/gate-summary.sh
L=$HAETTY_RUN/gate.log
head_of() {
  cat <<'X'
== the test folder
== fmt check
== build linux release
   Compiling haetty-gui v0.10.0 (/x/crates/haetty-gui)
    Finished `release` profile [optimized + debuginfo] target(s) in 32.97s
== build windows release
   Compiling haetty-gui v0.10.0 (/x/crates/haetty-gui)
    Finished `release` profile [optimized + debuginfo] target(s) in 30.58s
== clippy linux
== clippy windows
== test
X
  local i
  for i in 1 2 3 4 5 6 7 8; do echo "test result: ok. $((i * 10)) passed; 0 failed; $((i % 2)) ignored; 0 measured; 0 filtered out; finished in 0.36s"; done
  for i in 1 2 3 4; do echo "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"; done
}
tail_of() {
  cat <<'X'
== the scripts the person runs are executable
exec bits: 8 scripts, all executable
== the build's shape: no UI framework, system libraries only
build shape: no UI framework in Cargo.lock, system libraries only, glibc at most 2.35
== the text sessions read: sizes and pointers
docs: HANDOFF 98 lines, CLAUDE.md 6590 B, always read 23919 B, 0 problem(s)
== the wait, candidate, docs, known-failure, comment and git hook checks catch their old mistakes
TOTAL check-waits: 24 passed, 0 failed
TOTAL candidate-check: 15 passed, 0 failed
TOTAL hooks: 38 passed, 0 failed
== sizes (stripped copies)
/p/target/release/haetty-headless    3509472 bytes  (3.4MiB)
/p/target/release/haetty   15761960 bytes  (16MiB)
/p/target/x86_64-pc-windows-gnu/release/haetty.exe   14722560 bytes  (15MiB)
X
}
link_of() {
  cat <<'X'
== linkage
linux NEEDED:
  [libm.so.6]
  [libc.so.6]
  [ld-linux-x86-64.so.2]
windows DLLs:
  ADVAPI32.dll   GDI32.dll   KERNEL32.dll   SHELL32.dll
X
}
good() { head_of; tail_of; echo "GATE fail=0"; link_of; }
good > "$L"
out=$(bash "$S" "$L" 2>&1); rc=$?
echo "$out" | sed 's/^/    /'
ok "$(t $rc = 0)" "a passing log: exit 0"
ok "$(t "$(echo "$out" | wc -l)" -le 9)" "a passing log: at most 9 lines on screen ($(echo "$out" | wc -l))"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=0")" "a passing log ends with the verdict line GATE fail=0"
ok "$(echo "$out" | grep -qx 'GATE fail=0' && echo 1 || echo 0)" "a passing log: the verdict is a line of its own"
ok "$(echo "$out" | grep -qF "cargo test: 360 passed, 0 failed, 4 ignored (12 result lines)" && echo 1 || echo 0)" "the cargo test numbers are summed"
ok "$(echo "$out" | grep -qF "self-tests: 3 scripts, 77 passed, 0 failed" && echo 1 || echo 0)" "the TOTAL lines are summed"
ok "$(echo "$out" | grep -qF "docs: HANDOFF 98 lines, CLAUDE.md 6590 B, always read 23919 B, 0 problem(s)" && echo 1 || echo 0)" "the docs line (the 24000-byte budget) stays"
ok "$(echo "$out" | grep -qF "sizes (stripped bytes): haetty-headless 3509472, haetty 15761960, haetty.exe 14722560" && echo 1 || echo 0)" "the sizes are on one line"
ok "$(echo "$out" | grep -qF "linkage: 3 linux libraries, 4 windows DLLs" && echo 1 || echo 0)" "the linkage is counted"
ok "$(echo "$out" | grep -qF "gate: 12 steps, 0 failed; full output: $L (" && echo 1 || echo 0)" "the first line names the steps and the log path"
ok "$(echo "$out" | grep -q "Compiling\|Finished" && echo 0 || echo 1)" "build chatter of a passing step is not on the screen"

bad() {
  head_of | sed 's/^== fmt check$/&\nFMT DIFF\nDiff in a.rs:1\nGATE STEP FAILED: fmt/'
  echo "test tests::alpha ... FAILED"
  echo "thread main panicked at x.rs:1"
  echo "test result: FAILED. 3 passed; 1 failed; 0 ignored"
  echo "GATE STEP FAILED: test"
  tail_of; echo "GATE fail=2"; link_of
}
bad > "$L"
out=$(bash "$S" "$L" 2>&1); rc=$?
echo "$out" | sed 's/^/    /'
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=2")" "a failing log ends with its verdict line"
ok "$(echo "$out" | grep -qx '== fmt check' && echo "$out" | grep -qx 'FMT DIFF' && echo 1 || echo 0)" "a failed step is shown with its own lines"
ok "$(echo "$out" | grep -qF 'test tests::alpha ... FAILED' && echo 1 || echo 0)" "the failing test's line is shown"
ok "$(echo "$out" | grep -qx 'GATE STEP FAILED: test' && echo 1 || echo 0)" "GATE STEP FAILED lines are kept"
ok "$(echo "$out" | grep -qF 'failed: fmt, test' && echo 1 || echo 0)" "the failed steps are named on the first lines"
ok "$(t "$(echo "$out" | grep -c '^== ')" = 2)" "only the failed steps' headers are shown"
ok "$(echo "$out" | grep -q '^sizes\|^linkage\|^docs:\|^self-tests' && echo 0 || echo 1)" "a failed gate leaves out the passing facts (sizes, linkage, docs, self-tests)"
ok "$(t "$(echo "$out" | wc -l)" -le 20)" "a failed gate fits 20 lines ($(echo "$out" | wc -l))"

many() {
  echo "== fmt check"; local i; for i in $(seq 1 100); do echo "Diff in file$i.rs"; done; echo "GATE STEP FAILED: fmt"
  echo "== test"; echo "GATE STEP FAILED: test"; echo "GATE fail=2"
}
many > "$L"
out=$(bash "$S" "$L" 2>&1)
echo "$out" | sed 's/^/    /'
ok "$(t "$(echo "$out" | wc -l)" -le 24)" "a step with 100 lines is cut ($(echo "$out" | wc -l) lines)"
ok "$(echo "$out" | grep -qF "more lines in $L" && echo 1 || echo 0)" "the cut says where the rest is"
ok "$(echo "$out" | grep -qF "Diff in file100.rs" && echo 0 || echo 1)" "the first lines show, the last ones do not"
ok "$(echo "$out" | grep -qx "GATE STEP FAILED: fmt" && echo 1 || echo 0)" "a cut step still shows its GATE STEP FAILED line"
out=$(HAETTY_GATE_STEP_LINES=3 bash "$S" "$L" 2>&1)
ok "$(t "$(echo "$out" | grep -c '^Diff in')" = 3)" "HAETTY_GATE_STEP_LINES sets the cut"

{ echo "== fmt check"; printf 'x%.0s' $(seq 1 500); echo; echo "GATE STEP FAILED: fmt"; echo "GATE fail=1"; } > "$L"
out=$(bash "$S" "$L" 2>&1)
ok "$(t "$(echo "$out" | awk '{ if (length($0) > m) m = length($0) } END { print m }')" -le 330)" "a long line is cut (the log keeps it)"

{ echo "== fmt check"; echo "== build linux release"; echo "error: could not compile"; } > "$L"
out=$(bash "$S" "$L" 2>&1); rc=$?
echo "$out" | sed 's/^/    /'
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=1")" "a log without a verdict is a failure"
ok "$(echo "$out" | grep -qF "no GATE line" && echo 1 || echo 0)" "and says why"
ok "$(t $rc = 1)" "and exits 1"

good > "$L"
echo "GATE fail=1" >> "$L"
out=$(bash "$S" "$L" 2>&1); rc=$?
ok "$(t "$(echo "$out" | grep -c '^GATE fail=')" = 1)" "the verdict is printed once (the last one counts)"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=1")" "the last verdict line counts"

fake=$HAETTY_RUN/fake.sh
printf '%s\n' '#!/usr/bin/env bash' 'echo "== a step"; for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30; do echo "chatter $i"; done; echo "GATE fail=0"; exit "${FAKE_RC:-0}"' > "$fake"
R=$HAETTY_RUN/sub/run.log
out=$(bash "$S" --run "$R" -- bash "$fake" 2>&1); rc=$?
ok "$(t $rc = 0)" "--run: the command's exit 0"
ok "$(t "$(wc -l < "$R")" = 32)" "--run: the whole output is in the log (32 lines)"
ok "$(echo "$out" | grep -q chatter && echo 0 || echo 1)" "--run: the chatter is not on the screen"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=0")" "--run: the verdict is the last screen line"
out=$(FAKE_RC=7 bash "$S" --run "$R" -- bash "$fake" 2>&1); rc=$?
ok "$(t $rc = 7)" "--run: the command's exit status is returned (7)"
out=$(HAETTY_GATE_VERBOSE=1 bash "$S" --run "$R" -- bash "$fake" 2>&1)
ok "$(t "$(echo "$out" | wc -l)" = 32)" "--run with HAETTY_GATE_VERBOSE=1: the whole output on screen"
out=$(bash "$S" --run "$R" -- bash -c 'echo to-stderr >&2; echo GATE fail=0' 2>&1)
ok "$(grep -qx to-stderr "$R" && echo 1 || echo 0)" "--run: standard error goes to the log too"
out=$(bash "$S" --run "$R" 2>&1); rc=$?
ok "$(t $rc = 2)" "--run without a command: usage, exit 2"
out=$(bash "$S" 2>&1); rc=$?
ok "$(t $rc = 2)" "no argument: usage, exit 2"
out=$(bash "$S" "$HAETTY_RUN/none.log" 2>&1); rc=$?
ok "$(t $rc = 1)" "a missing log: exit 1"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=1")" "a missing log is a failed gate"

G=$HAETTY_TEST_TMP/gs-$$
mkdir -p "$G/p/scripts" "$G/p/tools"
sed -n '1,/^fi$/p' "$here/../scripts/gate.sh" > "$G/p/scripts/gate.sh"
printf '%s\n' 'echo "== a step"; echo "chatter"; echo "arguments: $#"; echo "GATE fail=${FAKE_FAIL:-0}"; exit "${FAKE_RC:-0}"' >> "$G/p/scripts/gate.sh"
printf '%s\n' 'HAETTY_TEST_BASE=${HAETTY_TEST_BASE:-/tmp/x}' > "$G/p/tools/machine.sh"
cp "$here/gate-summary.sh" "$G/p/tools/"
out=$(cd "$G" && HAETTY_HEAVY_SLOT=1 HAETTY_TEST_TMP=$G/t bash p/scripts/gate.sh one 2>&1); rc=$?
ok "$(t $rc = 0)" "gate.sh's wrapper: exit 0 through the summary"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=0")" "gate.sh's wrapper: the summary ends with the verdict"
ok "$(echo "$out" | grep -q chatter && echo 0 || echo 1)" "gate.sh's wrapper: the step's output is not on the screen"
ok "$(grep -qx "arguments: 1" "$G/t/gate-last.log" && grep -qx chatter "$G/t/gate-last.log" && echo 1 || echo 0)" "gate.sh's wrapper: the whole output and the arguments reach \$HAETTY_TEST_TMP/gate-last.log"
out=$(cd "$G/p" && FAKE_RC=5 FAKE_FAIL=1 HAETTY_HEAVY_SLOT=1 HAETTY_TEST_TMP=$G/t bash scripts/gate.sh 2>&1); rc=$?
ok "$(t $rc = 5)" "gate.sh's wrapper: the inner exit status is kept (5), run from the project folder"
ok "$(t "$(echo "$out" | tail -1)" = "GATE fail=1")" "gate.sh's wrapper: a failing verdict is shown"
out=$(cd "$G" && HAETTY_GATE_VERBOSE=1 HAETTY_HEAVY_SLOT=1 HAETTY_TEST_TMP=$G/t bash p/scripts/gate.sh 2>&1)
ok "$(echo "$out" | grep -qx chatter && echo 1 || echo 0)" "gate.sh's wrapper: HAETTY_GATE_VERBOSE=1 shows the whole output"
rm -rf "${G:?}"

C=$HAETTY_TEST_TMP/cs-$$
mkdir -p "$C/w" "$C/r/tools/stage" "$C/r/scripts"
cp "$here/machine.sh" "$C/r/tools/"
cp "$here/stage/c.sh" "$here/stage/e.sh" "$here/stage/gatemark.sh" "$here/stage/msg-check.sh" "$C/r/tools/stage/"
git init -q "$C/r" && git -C "$C/r" config user.name t && git -C "$C/r" config user.email t@example.invalid
printf 'Subject\n\nBody.\n' > "$C/msg.txt"
fakegate() { printf '%s\n' "$1" > "$C/r/scripts/gate.sh"; }
runc() { (cd "$C/r" && env -u GIT_AUTHOR_NAME -u GIT_AUTHOR_EMAIL -u GIT_COMMITTER_NAME -u GIT_COMMITTER_EMAIL HAETTY_REPO="$C/r" HAETTY_WORK="$C/w" HAETTY_PROJ="$C/r" HAETTY_TEST_TMP="$C/t" HAETTY_COMMIT_MODE=gate bash tools/stage/c.sh "$C/msg.txt") > "$C/out" 2>&1; }
fakegate 'echo "gate: 12 steps, 0 failed; full output: /x/gate-last.log (112 lines, 8415 bytes)"; echo "GATE fail=0"'
runc; rc=$?
ok "$(t $rc = 0)" "c.sh: a passing summary commits"
ok "$(t "$(git -C "$C/r" log --format=%s | head -1)" = Subject)" "c.sh: the commit has the message"
ok "$(grep -qx "GATE fail=0" "$C/out" && grep -q "full output: /x/gate-last.log" "$C/out" && echo 1 || echo 0)" "c.sh: shows the summary with the log path"
ok "$([ ! -e "$C/t/gate-last.log" ] && echo 1 || echo 0)" "c.sh: leaves the gate's own gate-last.log alone"
fakegate 'echo "== fmt check"; echo "FMT DIFF"; echo "GATE STEP FAILED: fmt"; echo "gate: 3 steps, 1 failed; full output: /x/gate-last.log (9 lines, 90 bytes)"; echo "GATE fail=1"'
echo more > "$C/r/more.txt"
runc; rc=$?
ok "$(t $rc = 1)" "c.sh: a failing summary commits nothing (exit 1)"
ok "$(grep -qx "NOT COMMITTED" "$C/out" && grep -qx "GATE STEP FAILED: fmt" "$C/out" && echo 1 || echo 0)" "c.sh: NOT COMMITTED and the failed step shown"
ok "$(t "$(git -C "$C/r" rev-list --count HEAD)" = 1)" "c.sh: still one commit"
fakegate 'echo "== test"; for i in $(seq 1 100); do echo "line $i"; done; echo "GATE STEP FAILED: test"; echo "GATE fail=1"'
runc; rc=$?
ok "$(t $rc = 1)" "c.sh: an old, unbounded gate that fails (exit 1)"
ok "$(t "$(wc -l < "$C/t/gate-last.log")" = 103)" "c.sh: an old gate's whole output goes to gate-last.log by c.sh"
ok "$(t "$(wc -l < "$C/out")" -le 56)" "c.sh: and the screen stays bounded ($(wc -l < "$C/out") lines)"
rm -rf "${C:?}"

echo "TOTAL gate-summary: $pass passed, $fail failed"
[ "$fail" = 0 ]
