#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_CHECK_STORE HAETTY_GATE_INNER
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }

real_home=$HAETTY_REAL_HOME
bin=$HAETTY_RUN/bin
R=$HAETTY_RUN/rp
mkdir -p "$bin" "$HAETTY_RUN/home" "$HAETTY_RUN/work"
printf '[user]\n\tname = t\n\temail = t@t\n' > "$HAETTY_RUN/home/.gitconfig"
LOG=$HAETTY_RUN/cargo.log
for f in rustc cargo zig; do printf '%s\n' "$f 1.0" > "$bin/$f.ver"; done
cat > "$bin/rustc" <<EOF
#!/usr/bin/env bash
cat "$bin/rustc.ver"
EOF
cat > "$bin/zig" <<EOF
#!/usr/bin/env bash
cat "$bin/zig.ver"
EOF
cat > "$bin/hostname" <<EOF
#!/usr/bin/env bash
echo fakehost
EOF
cat > "$bin/rustup" <<EOF
#!/usr/bin/env bash
echo x86_64-pc-windows-gnu
EOF
cat > "$bin/cargo" <<EOF
#!/usr/bin/env bash
[ "\$1" = -V ] && { cat "$bin/cargo.ver"; exit; }
short=\$(basename "\$(dirname "\$PWD")")
short=\${short#check-}
echo "\$1 @\$short" >> "$LOG"
if [ "\$1" = clippy ] && grep -q CLIPPY crates/x.rs; then echo "warning: unused thing"; echo " --> crates/x.rs:1:1"; fi
if [ "\$1" = test ]; then
  if grep -q BAD crates/x.rs; then
    echo "test x::bad_test ... FAILED"
    echo "test result: FAILED. 0 passed; 1 failed"
  else
    echo "test result: ok. 1 passed; 0 failed"
  fi
fi
exit 0
EOF
chmod 755 "$bin"/*

mkdir -p "$R/haetty/crates" "$R/haetty/docs" "$R/haetty/tools/stage" "$R/haetty/scripts"
cp "$here/check-range.sh" "$here/known-gate-judge.sh" "$here/machine.sh" "$R/haetty/tools/"
cp "$here/stage/msg-check.sh" "$R/haetty/tools/stage/"
cp "$here/check-protected.sh" "$R/haetty/tools/"
cp "$here/../scripts/test-guard.sh" "$R/haetty/scripts/"
echo stub > "$R/haetty/tools/stub"
G="git -c user.name=t -c user.email=t@t -c commit.gpgsign=false"
( cd "$R" && git init -q . )
gc() {
  ( cd "$R" && git add -A haetty/crates haetty/docs haetty/tools/stub "${@:2}" && $G commit -q -m "$1" ) || echo "gc failed: $1" >&2
  git -C "$R" rev-parse HEAD
}
x() { echo "$1" > "$R/haetty/crates/x.rs"; }
y() { echo "$1" > "$R/haetty/crates/y.rs"; }
CHK="haetty/tools/check-comments.sh haetty/tools/comments.awk"

x v0; y y0; a0=$(gc a0)
x v1; a1=$(gc a1)
x v2; a2=$(gc a2)
cp "$here/check-comments.sh" "$here/comments.awk" "$R/haetty/tools/"
x v3; a3=$(gc a3 $CHK)
x v4; a4=$(gc a4)
x v5; a5=$(gc a5)

x v6; b1=$(gc "b1

Co-Authored-By: Claude <noreply@anthropic.com>")
x v7; b2=$(gc b2)

x v8; ( cd "$R" && git add -A haetty/crates && $G commit -q --author="Someone <someone@else.example>" -m c1 ); c1=$(git -C "$R" rev-parse HEAD)
x v9; c2=$(gc c2)

printf '%s\n' '// a note' 'v10' > "$R/haetty/crates/x.rs"; d1=$(gc d1)
x v11; d2=$(gc d2)

x v12; e1=$(gc e1)
echo note > "$R/haetty/docs/n.md"; e2=$(gc e2)

x v20; g0=$(gc g0)
x v21; g1=$(gc g1)
x v22; g2=$(gc g2)
x v23; g3=$(gc g3)
x BAD; g4=$(gc g4)
y y1; g5=$(gc g5)
y y2; g6=$(gc g6)
y y3; g7=$(gc g7)
y y4; g8=$(gc g8)

x v30; n0=$(gc n0)
x v31; n1=$(gc n1)
x v32; n2=$(gc n2)
x v33; n3=$(gc n3)
x BAD; n4=$(gc n4)
x v35; n5=$(gc n5)
x v36; n6=$(gc n6)
x v37; n7=$(gc n7)
x BAD; n8=$(gc n8)

x v40; m0=$(gc m0)
x v41; m1=$(gc m1)
x BAD; m2=$(gc m2)
y y40; m3=$(gc m3)

git -C "$R" branch -m haetty/issue-9
PL=haetty/tools/protected-paths
cat > "$R/haetty/tools/known-gate-failures" <<EOF
# list
$m2	test=x::bad_test	cause	fixed	approved
EOF
printf '# list\n' > "$R/list-empty"
printf '# list\n%s\t%s\tcause\tfixed\tapproved\n' "$g8" "test=x::bad_test" > "$R/list-tip"
cp "$R/haetty/tools/known-gate-failures" "$R/list-m2"
s() { git -C "$R" rev-parse --short=7 "$1"; }
n=0
cr() {
  n=$((n + 1)); : > "$LOG"
  ( cd "$R/haetty" && env HOME="$HAETTY_RUN/home" HAETTY_REAL_HOME="$real_home" HAETTY_WORK="$HAETTY_RUN/work" HAETTY_CHECK_STORE="$S" \
      HAETTY_HEAVY_SLOT=1 CARGO_TARGET_DIR="$HAETTY_RUN/target" PATH="$bin:$PATH" bash tools/check-range.sh --no-windows "$@" ) > "$HAETTY_RUN/o$n" 2>&1
  rc=$?
  out=$HAETTY_RUN/o$n
}
tests_run() { grep -c '^test @' "$LOG"; }
tests_of() { grep "^test @$(s "$1")\$" "$LOG" | wc -l; }
line() { grep "^$(s "$1") " "$out"; }
newstore() { S=$HAETTY_RUN/store$1; rm -rf "$S"; }
files_in() { find "$S" -type f | wc -l; }
lightn() { grep -cE '^[0-9a-f]{7} .* LIGHT' "$out"; }
total() { grep '^TOTAL' "$out"; }
list() { cp "$R/$1" "$R/haetty/tools/known-gate-failures"; }

list list-empty
newstore 1
cr --tip-only "$a0..$a5"
ok "$(t $rc = 0 -a "$(tests_run)" = 1 -a "$(tests_of "$a5")" = 1 -a "$(lightn)" = 4)" "the tip passes: exactly one full check (the tip), the other four are LIGHT, rc $rc"
ok "$(t "$(line "$a5" | grep -c 'PASS')" = 1 -a "$(line "$a4" | grep -c 'PASS')" = 0 -a "$(files_in)" = 1)" "only the tip is PASS and stored; a LIGHT commit is never PASS: $(line "$a4" | cut -c76-200)"
ok "$(t "$(line "$a1" | grep -c 'comments: skipped, this commit is older than tools/check-comments.sh')" = 1 -a "$(line "$a1" | grep -c FAIL)" = 0)" "a commit older than the comment check is noted and not failed: $(line "$a1" | cut -c76-220)"
ok "$(t "$(line "$a3" | grep -c 'message ok; comments ok; protected area: not judged, no tools/protected-paths in this tree')" = 1)" "a LIGHT line says what was checked: $(line "$a3" | cut -c76-220)"
ok "$(t "$(total | grep -c '5 commit(s) changing haetty/, 0 failing, 0 known, 0 from the store, 1 built, 4 light only, 0 same code')" = 1)" "the total counts built, stored and light apart: $(total | cut -c1-200)"
ok "$(t "$(grep -c 'bisect' "$out")" = 0)" "no bisection when the tip passes"
ok "$(t "$(git -C "$R" worktree list | wc -l)" = 1)" "no worktree is left behind"

cr --tip-only "$a0..$a5"
ok "$(t "$(tests_run)" = 1 -a "$(tests_of "$a5")" = 1)" "the tip is built again though its pass is stored (fresh), nothing else (runs: $(tests_run))"

newstore 2
cr "$a0..$a5"
ok "$(t $rc = 0 -a "$(tests_run)" = 5 -a "$(lightn)" = 0 -a "$(total | grep -c '5 built, 0 light only')" = 1)" "without --tip-only every commit is built and none is LIGHT (runs: $(tests_run))"
cr --tip-only "$a0..$a5"
ok "$(t "$(tests_run)" = 1 -a "$(tests_of "$a5")" = 1 -a "$(line "$a2" | grep -c 'PASS (stored: checked ')" = 1 -a "$(line "$a4" | grep -c 'PASS (stored: checked ')" = 1 -a "$(lightn)" = 0)" "stored passes are used for the others, the tip is built (runs: $(tests_run))"
ok "$(t "$(total | grep -c '4 from the store, 1 built, 0 light only')" = 1)" "the total says 4 from the store, 1 built: $(total | cut -c60-200)"

newstore 3
cr --tip-only "$a5..$b2"
ok "$(t $rc = 1 -a "$(line "$b1" | grep -c 'FAIL — message: the message names an AI co-author or generator')" = 1 -a "$(tests_run)" = 1 -a "$(tests_of "$b2")" = 1)" "an AI co-author line in an intermediate commit fails the light check, rc $rc: $(line "$b1" | cut -c76-220)"
ok "$(t "$(line "$b2" | grep -c PASS)" = 1 -a "$(total | grep -c '1 failing')" = 1)" "the tip still gets its full check; one failing"

cr --tip-only "$b2..$c2"
ok "$(t $rc = 1 -a "$(line "$c1" | grep -c 'FAIL — message: the author would not be the configured user <t@t>')" = 1)" "a commit by another author fails the light check (the branch name haetty/issue-9 of the scratch repository does not matter): $(line "$c1" | cut -c76-200)"

cr --tip-only "$c2..$d2"
ok "$(t $rc = 1 -a "$(line "$d1" | grep -c 'FAIL — comments: 1 lines (output: ')" = 1 -a "$(tests_run)" = 1)" "a comment in an intermediate commit fails the light check: $(line "$d1" | cut -c76-200)"

newstore 4
cr --tip-only "$d2..$e2"
ok "$(t $rc = 0 -a "$(tests_run)" = 1 -a "$(tests_of "$e2")" = 1 -a "$(line "$e2" | grep -c PASS)" = 1 -a "$(line "$e1" | grep -c LIGHT)" = 1)" "a document-only tip: the code state it carries is built for the tip itself, its predecessor stays LIGHT (runs: $(tests_run))"

newstore 5
cr --tip-only "$g0..$g8"
ok "$(t $rc = 1 -a "$(line "$g8" | grep -c FAIL)" = 1 -a "$(grep -c "FIRST FAILING for test: $(s "$g4")" "$out")" = 1)" "the tip fails because commit 4 broke it: bisection names it, rc $rc: $(grep 'FIRST FAILING' "$out" | cut -c1-120)"
budget=$(sed -n 's/^bisect: .*(at most \([0-9]*\) probes)$/\1/p' "$out")
probes=$(grep -c '^probe ' "$out")
ok "$(t "${probes:-99}" -le "${budget:-0}" -a "$probes" = 5 -a "$(tests_run)" = 6)" "within the bound: $probes probes of at most $budget, $(tests_run) builds in all"
ok "$(t "$(tests_of "$g6")" = 0 -a "$(tests_of "$g7")" = 0 -a "$(tests_of "$g8")" = 1 -a "$(tests_of "$g4")" = 1)" "commits that no probe asked for are not built"
ok "$(t "$(grep '^probe ' "$out" | grep -c ' ok (built)')" = 3 -a "$(grep '^probe ' "$out" | grep -c ' bad (built)')" = 2 -a "$(total | grep -c '5 bisection probe(s)')" = 1)" "each probe's result is printed, and the total counts the probes"
ok "$(t "$(files_in)" = 6)" "each probe is stored, the tip too ($(files_in) files)"
cr --tip-only "$g0..$g8"
ok "$(t "$(tests_run)" = 3 -a "$(tests_of "$g4")" = 1 -a "$(tests_of "$g5")" = 1 -a "$(grep -c ' PASS (stored: checked ' "$out")" = 3 -a "$(grep '^probe ' "$out" | grep -c 'same code state')" = 3)" "a second run: the three passes come from the store, the tip and the two failing probes are built (runs: $(tests_run))"

newstore 6
cr --tip-only "$n0..$n8"
ok "$(t $rc = 1 -a "$(grep -c 'NOT MONOTONIC' "$out")" = 1 -a "$(grep 'NOT MONOTONIC' "$out" | grep -c "$(s "$n4")")" = 1)" "a failure that was fixed and came back is called not monotonic, not looped on: $(grep 'NOT MONOTONIC' "$out" | cut -c1-110)"
ok "$(t "$(grep -c '^probe ' "$out")" -le 6)" "the probes stay within the bound ($(grep -c '^probe ' "$out"))"

newstore 7
list list-tip
cr --tip-only "$g0..$g8"
ok "$(t $rc = 0 -a "$(line "$g8" | grep -c KNOWN)" = 1 -a "$(grep -c 'bisect' "$out")" = 0 -a "$(tests_run)" = 1)" "a tip listed in known-gate-failures is KNOWN, not new: no bisection, rc $rc"

newstore 8
list list-m2
cr --tip-only "$m0..$m3"
ok "$(t $rc = 1 -a "$(line "$m3" | grep -c FAIL)" = 1 -a "$(grep -c "FIRST FAILING for test: $(s "$m3")" "$out")" = 1)" "bisection treats a failure listed in known-gate-failures as no failure: the tip is named, not the listed commit"
list list-empty
newstore 9
cr --tip-only "$m3^..$m3"
ok "$(t $rc = 1 -a "$(grep -c 'the range has one commit' "$out")" = 1)" "a range of one commit fails without a bisection"

newstore 10
cr --tip-only --no-test "$a0..$a5"
ok "$(t $rc = 0 -a "$(tests_run)" = 0 -a "$(lightn)" = 4)" "--tip-only with --no-test: no test, the tip's fmt and clippy only"
cr --tip-only nosuchrange
ok "$(t $rc = 2)" "an unknown range is an error (rc $rc)"

newstore 11
list list-empty
x v59
printf '%s\n' crates/y.rs > "$R/$PL"
p0=$(gc "p0: the list

protected area, approved (the person, test)" $PL haetty/tools/check-protected.sh)
y p1; p1=$(gc p1)
y p2; p2=$(gc "p2

protected area, approved (the person, test)")
x v60; p3=$(gc p3)
cr --tip-only "$p0..$p3"
ok "$(t $rc = 1 -a "$(line "$p1" | grep -c 'FAIL — protected area: crates/y.rs changed without')" = 1 -a "$(line "$p2" | grep -c 'LIGHT.*protected area: crates/y.rs changed, the message carries the approval phrase')" = 1 -a "$(line "$p3" | grep -c PASS)" = 1)" "a light commit that changes a listed path without the phrase fails, with the phrase it passes: $(line "$p1" | cut -c76-200)"
cr "$p0..$p3"
ok "$(t $rc = 1 -a "$(line "$p1" | grep -c 'FAIL — protected area: crates/y.rs changed without')" = 1 -a "$(line "$p2" | grep -c 'PASS')" = 1 -a "$(line "$p3" | grep -c PASS)" = 1)" "the full path judges the protected area of every commit too: $(line "$p1" | cut -c76-200)"

echo "TOTAL check-range-tip: $pass passed, $fail failed"
[ $fail = 0 ]
