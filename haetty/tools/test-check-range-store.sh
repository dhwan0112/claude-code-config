#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_CHECK_STORE
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }
foreign_setup() {
  sleep 600 & fpid=$!
  fdir=$HAETTY_TEST_TMP/haetty-run.foreign-$$
  mkdir -p "$fdir/check-0000000" && echo $fpid > "$fdir/.owner" && echo keep > "$fdir/check-0000000/marker"
  dec=$HAETTY_RUN/decoy
  git init -q "$dec"
  ( cd "$dec" && echo a > a && git add a && git -c user.name=t -c user.email=t@t -c commit.gpgsign=false commit -q -m d && git worktree add -q --detach "$HAETTY_RUN/decoy-wt" )
  decoy_sig=$(git -C "$dec" worktree list --porcelain | md5sum)$(git -C "$dec" rev-parse HEAD)$(git -C "$dec" status --porcelain | md5sum)
}
foreign_intact() {
  local sig
  sig=$(git -C "$dec" worktree list --porcelain | md5sum)$(git -C "$dec" rev-parse HEAD)$(git -C "$dec" status --porcelain | md5sum)
  [ -f "$fdir/check-0000000/marker" ] && [ -d "$HAETTY_RUN/decoy-wt" ] && [ "$sig" = "$decoy_sig" ] && echo 1 || echo 0
}
foreign_end() { kill "$fpid" 2>/dev/null; haetty_reap 5 "$fpid"; rm -rf "${fdir:?}"; }
foreign_setup

real_home=$HAETTY_REAL_HOME
bin=$HAETTY_RUN/bin
R=$HAETTY_RUN/rp
mkdir -p "$bin" "$HAETTY_RUN/home" "$HAETTY_RUN/work"
LOG=$HAETTY_RUN/cargo.log
printf '%s\n' 'rustc 1.90.0' > "$bin/rustc.ver"
printf '%s\n' 'cargo 1.90.0' > "$bin/cargo.ver"
printf '%s\n' '0.15.2' > "$bin/zig.ver"
printf '%s\n' 'fakehost' > "$bin/hostname.txt"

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
cat "$bin/hostname.txt"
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
case "\$*" in
  *--target*) echo "clippy-win @\$short" >> "$LOG" ;;
  *) echo "\$1 @\$short" >> "$LOG" ;;
esac
if [ "\$1" = fmt ] && grep -q FMT crates/x.rs; then echo "Diff in /w/crates/x.rs:1:"; exit 1; fi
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

mkdir -p "$R/haetty/crates" "$R/haetty/docs" "$R/haetty/tools" "$R/haetty/scripts"
cp "$here/check-range.sh" "$here/known-gate-judge.sh" "$here/machine.sh" "$R/haetty/tools/"
cp "$here/../scripts/test-guard.sh" "$R/haetty/scripts/"
cp "$R/haetty/tools/check-range.sh" "$R/pristine-check-range.sh"
cp "$R/haetty/tools/known-gate-judge.sh" "$R/pristine-judge.sh"
cp "$R/haetty/scripts/test-guard.sh" "$R/pristine-guard.sh"
echo "stub" > "$R/haetty/tools/stub"
G="git -c user.name=t -c user.email=t@t -c commit.gpgsign=false"
gc() { ( cd "$R" && git add -A haetty/crates haetty/docs haetty/tools/stub haetty/tools/known-gate-failures && $G commit -q -m "$1" ); git -C "$R" rev-parse HEAD; }
( cd "$R" && git init -q . )
printf '# list\n' > "$R/haetty/tools/known-gate-failures"
echo v0 > "$R/haetty/crates/x.rs"; k0=$(gc k0)
echo v1 > "$R/haetty/crates/x.rs"; k1=$(gc k1)
echo note > "$R/haetty/docs/n.md"; k2=$(gc k2)
echo v2 > "$R/haetty/crates/x.rs"; k3=$(gc k3)
echo BAD > "$R/haetty/crates/x.rs"; k4=$(gc k4)
echo v4 > "$R/haetty/crates/x.rs"
printf '%s\t%s\t%s\t%s\t%s\n' "$k4" "test=x::bad_test" cause fixed approved >> "$R/haetty/tools/known-gate-failures"
k5=$(gc k5)
echo more > "$R/haetty/docs/n.md"; k6=$(gc k6)
echo v7 > "$R/haetty/crates/x.rs"; k7=$(gc k7)
s() { git -C "$R" rev-parse --short=7 "$1"; }
cp "$R/haetty/tools/known-gate-failures" "$R/list-with-k4"
printf '# list\n' > "$R/list-without-k4"
cp "$R/list-without-k4" "$R/haetty/tools/known-gate-failures"
n=0
cr() {
  n=$((n + 1)); : > "$LOG"
  ( cd "$R/haetty" && env HOME="$HAETTY_RUN/home" HAETTY_REAL_HOME="$real_home" HAETTY_WORK="$HAETTY_RUN/work" HAETTY_CHECK_STORE="$S" \
      HAETTY_HEAVY_SLOT=1 CARGO_TARGET_DIR="$HAETTY_RUN/target" PATH="$bin:$PATH" bash tools/check-range.sh "$@" ) > "$HAETTY_RUN/o$n" 2>&1
  rc=$?
  out=$HAETTY_RUN/o$n
}
tests_run() { grep -c '^test @' "$LOG"; }
tests_of() { grep "^test @$(s "$1")\$" "$LOG" | wc -l; }
line() { grep "^$(s "$1") " "$out"; }
newstore() { S=$HAETTY_RUN/store$1; rm -rf "$S"; }
files_in() { find "$S" -type f | wc -l; }
reset_tools() {
  echo 'rustc 1.90.0' > "$bin/rustc.ver"; echo 'cargo 1.90.0' > "$bin/cargo.ver"; echo 0.15.2 > "$bin/zig.ver"; echo fakehost > "$bin/hostname.txt"
  cp "$R/pristine-check-range.sh" "$R/haetty/tools/check-range.sh"; cp "$R/pristine-judge.sh" "$R/haetty/tools/known-gate-judge.sh"; cp "$R/pristine-guard.sh" "$R/haetty/scripts/test-guard.sh"
  cp "$R/list-without-k4" "$R/haetty/tools/known-gate-failures"
}
RANGE=$k0..$k5

newstore 1
cr --no-windows "$RANGE"
ok "$(t "$(tests_run)" = 4 -a "$(files_in)" = 4 -a $rc = 1)" "an empty store: every code state is built and tested (4), 4 results stored, the failing commit fails (rc $rc)"
ok "$(t "$(line "$k4" | grep -c '^[0-9a-f]* .*FAIL')" = 1 -a "$(line "$k2" | grep -c 'same code as')" = 1)" "the failing commit is FAIL, the document-only one takes its predecessor's result"
ok "$(t "$(grep -c 'TOTAL.*0 from the store' "$out")" = 1)" "the total says 0 from the store"

cr --no-windows "$RANGE"
ok "$(t "$(tests_run)" = 1 -a "$(tests_of "$k4")" = 1)" "a second run builds only the commit whose stored result is a fail (runs: $(tests_run))"
ok "$(t "$(line "$k1" | grep -c 'PASS (stored: checked ')" = 1 -a "$(line "$k3" | grep -c 'PASS (stored: checked ')" = 1 -a "$(line "$k5" | grep -c 'PASS (stored: checked ')" = 1)" "the passes are reported as stored, with date and commit: $(line "$k1" | cut -c80-170)"
ok "$(t "$(line "$k4" | grep -c 'FAIL')" = 1 -a $rc = 1 -a "$(grep -c 'TOTAL.*3 from the store' "$out")" = 1)" "a stored fail is never trusted: it still FAILs, 3 from the store"
ok "$(t "$(line "$k2" | grep -c 'same code as')" = 1)" "a document-only commit after a stored result is still 'same code'"

find "$S" -type f -exec touch -d 2020-01-01 {} +
cr --no-windows "$RANGE"
newer=$(find "$S" -type f -newermt 2021-01-01 | wc -l)
ok "$(t "$newer" = 1)" "only the rebuilt commit's file is written; the reused ones are not touched ($newer new)"

cr --no-windows --fresh "$k5" "$RANGE"
ok "$(t "$(tests_run)" = 2 -a "$(tests_of "$k5")" = 1 -a "$(tests_of "$k4")" = 1)" "--fresh: the tip is built again though its pass is stored; the others still reuse (runs: $(tests_run))"
ok "$(t "$(line "$k5" | grep -c 'stored')" = 0 -a "$(line "$k1" | grep -c 'stored')" = 1)" "the tip's line does not say stored"

cr --no-windows --fresh "$k6" "$k0..$k6"
ok "$(t "$(tests_of "$k5")" = 1 -a "$(tests_of "$k6")" = 0 -a "$(line "$k6" | grep -c 'same code as')" = 1)" "--fresh with a document-only tip: the code state it carries is built, not read from the store"

cr --no-windows --fresh nosuchcommit "$RANGE"
ok "$(t $rc = 2 -a "$(tests_run)" = 0)" "--fresh with an unknown commit is an error, nothing runs (rc $rc)"

echo v8 > "$R/haetty/crates/x.rs"; k8=$(gc k8)
cr --no-windows "$k0..$k8"
ok "$(t "$(tests_of "$k8")" = 1 -a "$(tests_of "$k7")" = 1 -a "$(tests_of "$k1")" = 0 -a "$(tests_of "$k3")" = 0)" "a changed tree is a miss: only the new code states are built (runs: $(tests_run))"
git -C "$R" reset -q --hard "$k7"; cp "$R/list-without-k4" "$R/haetty/tools/known-gate-failures"

misses() {
  local what=$1
  cr --no-windows "$RANGE"
  ok "$(t "$(tests_run)" = 4)" "$what: a miss, every code state built again (runs: $(tests_run))"
  reset_tools
}
newstore 2
cr --no-windows "$RANGE"
echo 'rustc 1.91.0' > "$bin/rustc.ver"; misses "a changed rustc version"
echo 'cargo 1.91.0' > "$bin/cargo.ver"; misses "a changed cargo version"
echo '0.16.0' > "$bin/zig.ver"; misses "a changed zig version"
echo otherhost > "$bin/hostname.txt"; misses "another machine's name"
hits() {
  local what=$1
  cr --no-windows "$RANGE"
  ok "$(t "$(tests_run)" = 1 -a "$(tests_of "$k4")" = 1 -a "$(grep -c 'PASS (stored: checked ' "$out")" = 3)" "$what: still a hit, only the stored fail is built again (runs: $(tests_run))"
  reset_tools
}
echo ':' >> "$R/haetty/tools/check-range.sh"; hits "an edited check-range.sh"
echo ':' >> "$R/haetty/tools/known-gate-judge.sh"; hits "an edited known-gate-judge.sh"
echo ':' >> "$R/haetty/scripts/test-guard.sh"; hits "an edited test-guard.sh"
sed -i 's/^result_version=1$/result_version=2/' "$R/haetty/tools/check-range.sh"
ok "$(t "$(grep -c '^result_version=2$' "$R/haetty/tools/check-range.sh")" = 1)" "the test raised the result version in its copy of check-range.sh"
misses "a raised result version"
cr --no-windows "$RANGE"
ok "$(t "$(tests_run)" = 1)" "with everything back as it was the first results are hits again (runs: $(tests_run))"

cr "$RANGE"
ok "$(t "$(tests_run)" = 4 -a "$(grep -c '^clippy-win' "$LOG")" = 4)" "options: results stored without the Windows clippy are not reused by a run that has it"
cr "$RANGE"
ok "$(t "$(tests_run)" = 1 -a "$(grep -c '^clippy-win' "$LOG")" = 1)" "the same options again: hits"

newstore 3
cr --no-windows --no-test "$RANGE"
ok "$(t $rc = 0 -a "$(tests_run)" = 0 -a "$(files_in)" = 4)" "--no-test: no test runs, 4 results stored, rc $rc"
cr --no-windows "$RANGE"
ok "$(t "$(tests_run)" = 4)" "options: results stored by a --no-test run are not reused by a run that tests (runs: $(tests_run))"

newstore 4
cr --no-windows "$RANGE"
victim=$(grep -l "^commit=$(s "$k3")" "$S"/* | head -1)
other=$(grep -l "^commit=$(s "$k1")" "$S"/* | head -1)
cp "$victim" "$HAETTY_RUN/victim.bak"
corrupt() {
  local what=$1
  cr --no-windows "$RANGE"
  ok "$(t "$(tests_of "$k3")" = 1 -a "$(tests_of "$k1")" = 0 -a "$(tests_of "$k5")" = 0)" "a stored file that is $what: a miss for that commit only (runs: $(tests_run))"
  cp "$HAETTY_RUN/victim.bak" "$victim"
}
printf 'garbage\000\377\n' > "$victim"; corrupt "binary garbage"
: > "$victim"; corrupt "empty"
sed -i '1s/.*/haetty-check-store 9/' "$victim"; corrupt "of another format version"
sed -i 's/^steps=.*/steps=test/' "$victim"; corrupt "a stored fail"
sed -i 's/^broken=0/broken=1/' "$victim"; corrupt "a stored broken build"
sed -i 's/^failed=.*/failed=x::y/' "$victim"; corrupt "a pass that names a failed test"
sed -i '/^date=/d' "$victim"; corrupt "missing a line"
echo extra >> "$victim"; corrupt "longer than its format"
head -c 60 "$HAETTY_RUN/victim.bak" > "$victim"; corrupt "cut short"
sed -i 's/^date=.*/date=yesterday/' "$victim"; corrupt "of a bad date"
cp "$other" "$victim"; corrupt "another key's file under this key's name"
rm "$victim"; ln -s "$other" "$victim"; corrupt "a symbolic link"
ok "$(t "$(find "$S" -type f -name '.tmp*' | wc -l)" = 0)" "no temporary file is left in the store"

newstore 5
echo "not a directory" > "$HAETTY_RUN/afile"; S=$HAETTY_RUN/afile
cr --no-windows "$RANGE"
ok "$(t "$(tests_run)" = 4 -a $rc = 1 -a "$(line "$k4" | grep -c FAIL)" = 1)" "a store that cannot be written does not change the check (runs: $(tests_run), rc $rc)"
newstore 6
rm "$bin/cargo.ver"
cr --no-windows "$RANGE"
ok "$(t "$(grep -c 'result store is not used' "$out")" = 1 -a "$(tests_run)" = 4 -a ! -e "$S")" "a toolchain version that cannot be read: the store is not used, nothing is written"
reset_tools

newstore 7
cr --no-windows "$RANGE"
ok "$(t $rc = 1 -a "$(line "$k4" | grep -c FAIL)" = 1)" "the failing commit with no list line fails again (rc $rc)"
cp "$R/list-with-k4" "$R/haetty/tools/known-gate-failures"
cr --no-windows "$RANGE"
ok "$(t $rc = 0 -a "$(line "$k4" | grep -c KNOWN)" = 1 -a "$(tests_run)" = 1 -a "$(tests_of "$k4")" = 1)" "a known-list change re-judges: KNOWN now, rc $rc, only the listed commit is built again"
cp "$R/list-without-k4" "$R/haetty/tools/known-gate-failures"

cr --no-windows --known-at "$k5" "$RANGE"
ok "$(t $rc = 0 -a "$(line "$k4" | grep -c KNOWN)" = 1 -a "$(grep -c "note: the known list is $k5's own" "$out")" = 1)" "--known-at takes the list of that commit although the list beside the script lacks the line (rc $rc)"
cp "$R/list-with-k4" "$R/haetty/tools/known-gate-failures"
cr --no-windows --known-at "$k3" "$RANGE"
ok "$(t $rc = 1 -a "$(line "$k4" | grep -c FAIL)" = 1 -a "$(line "$k4" | grep -c KNOWN)" = 0)" "--known-at takes the commit's list, not the one beside the script, which has the line (rc $rc)"
cr --no-windows --known-at nosuchcommit "$RANGE"
ok "$(t $rc = 2 -a "$(tests_run)" = 0)" "--known-at with an unknown commit is refused (rc $rc)"
cp "$R/list-without-k4" "$R/haetty/tools/known-gate-failures"

newstore 8
cr --no-windows "$RANGE"
cp "$S/$(ls "$S" | head -1)" "$HAETTY_RUN/entry.bak"
n=$((n + 1)); : > "$LOG"
( cd "$R/haetty" && env HOME="$HAETTY_RUN/home" HAETTY_REAL_HOME="$real_home" HAETTY_WORK="$HAETTY_RUN/work" HAETTY_CHECK_STORE="$S" HAETTY_HEAVY_SLOT=1 \
    GIT_DIR="$dec/.git" GIT_WORK_TREE="$dec" GIT_INDEX_FILE="$dec/.git/index" CARGO_TARGET_DIR="$HAETTY_RUN/target" PATH="$bin:$PATH" bash tools/check-range.sh --no-windows "$RANGE" ) > "$HAETTY_RUN/o$n" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(tests_run)" = 1 -a "$(grep -c 'TOTAL.*3 from the store' "$HAETTY_RUN/o$n")" = 1)" "stray GIT_DIR, GIT_WORK_TREE and GIT_INDEX_FILE do not change the check: the scratch repository is the one checked (rc $rc)"
echo CLIPPY > "$R/haetty/crates/x.rs"; kc=$(gc kc)
echo FMT > "$R/haetty/crates/x.rs"; kf=$(gc kf)
newstore 9
cr --no-windows "$kc^..$kf"
cl=$(line "$kc" | grep -o '(output: [^)]*)' | head -1 | sed 's/^(output: //; s/)$//')
ok "$(t "$(line "$kc" | grep -c 'FAIL — clippy linux: crates/x.rs:1:1 (output: ')" = 1)" "a clippy failure names its saved output: $(line "$kc" | cut -c60-200)"
ok "$([ -n "$cl" ] && grep -q 'warning: unused thing' "$cl" && echo 1 || echo 0)" "the named clippy log holds the whole output"
cf=$(line "$kf" | grep -o '(output: [^)]*)' | head -1 | sed 's/^(output: //; s/)$//')
ok "$(t "$(line "$kf" | grep -c 'FAIL — fmt: Diff in /w/crates/x.rs:1: (output: ')" = 1)" "a fmt failure names its saved output: $(line "$kf" | cut -c60-200)"
ok "$([ -n "$cf" ] && grep -q 'Diff in /w/crates/x.rs:1:' "$cf" && echo 1 || echo 0)" "the named fmt log holds the whole output"
ok "$(t "$(echo "$cl" | grep -c 'clippy-linux')" = 1)" "the clippy log is named for its step"
gate_store() { newstore "$1"; cr --record-gate "$k5"; gfile=$(ls "$S"/gate/* 2> /dev/null | head -1); }
gate_hit() { [ "$(tests_of "$k5")" = 0 ] && [ "$(line "$k5" | grep -c 'PASS (gate pass: checked ')" = 1 ] && echo 1 || echo 0; }
gate_miss() { [ "$(tests_of "$k5")" = 1 ] && [ "$(line "$k5" | grep -c 'gate pass')" = 0 ] && echo 1 || echo 0; }

gate_store 10
ok "$(t $rc = 0 -a "$(ls "$S/gate" | wc -l)" = 1 -a "$(find "$S" -maxdepth 1 -type f | wc -l)" = 0 -a "$(wc -l < "$gfile")" = 5 -a "$(head -1 "$gfile")" = 'haetty-gate-pass 1' -a "$(sed -n 's/^key=//p' "$gfile")" = "$(basename "$gfile")" -a "$(sed -n 's/^commit=//p' "$gfile")" = "$(s "$k5")")" "--record-gate writes one 5-line file under gate/, none in the result store itself (rc $rc)"
ok "$(t "$(sed -n 's/^date=//p' "$gfile")" = "$(date +%F)" -a "$(sed -n 's/^time=//p' "$gfile")" -ge "$(( $(date +%s) - 120 ))")" "the file holds today's date and the time of writing"
cr --fresh "$k5" --tip-only "$k4..$k5"
ok "$(gate_miss)" "without --accept-gate the tip is built though a gate pass is recorded (runs: $(tests_run))"
gate_store 11
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_hit)" "--accept-gate: the tip takes the gate pass and is not built: $(line "$k5" | cut -c1-140)"
ok "$(t $rc = 0 -a "$(grep -c 'TOTAL.*1 from the gate pass' "$out")" = 1 -a "$(tests_run)" = 0)" "the total counts it apart from the store (rc $rc, runs $(tests_run))"
cr --fresh "$k5" --accept-gate "$k4..$k5"
ok "$(gate_hit)" "--accept-gate in the every-commit mode: the --fresh commit takes it too"
cr --accept-gate "$k4..$k5"
ok "$(t "$(tests_of "$k5")" = 1 -a "$(line "$k5" | grep -c 'gate pass')" = 0)" "a commit that is neither the tip of --tip-only nor --fresh is not given the gate pass (runs: $(tests_run))"
gate_store 12
cr --fresh "$k6" --accept-gate --tip-only "$k4..$k6"
ok "$(t "$(tests_of "$k5")" = 0 -a "$(tests_run)" = 0 -a "$(line "$k5" | grep -c 'gate pass')" = 1 -a "$(line "$k6" | grep -c 'same code as')" = 1)" "a documents-only tip after the gated commit: the gated code state is accepted, the tip is the same code (runs: $(tests_run))"
gate_store 13
cr --fresh "$k5" --accept-gate --tip-only "$k0..$k5"
ok "$(t "$(line "$k3" | grep -c 'gate pass')" = 0 -a "$(line "$k1" | grep -c 'gate pass')" = 0)" "the commits before the tip never show a gate pass"

gate_store 14
cr --record-gate "$k3"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_hit)" "two gate passes of different code states in the store: the tip takes its own"
gate_store 15
sed -i "s/^time=.*/time=$(( $(date +%s) - 86401 ))/" "$gfile"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a gate pass older than a day is a miss: the tip is built"
gate_store 16
sed -i "s/^time=.*/time=$(( $(date +%s) - 82000 ))/" "$gfile"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_hit)" "a gate pass of 22 hours is still taken: $(line "$k5" | grep -o 'gate pass: [^)]*')"
gate_store 17
sed -i "s/^time=.*/time=$(( $(date +%s) + 7200 ))/" "$gfile"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a gate pass dated in the future is a miss"

gate_store 18
echo 'rustc 1.91.0' > "$bin/rustc.ver"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a changed rustc version is a miss for the gate pass"
reset_tools
gate_store 19
echo otherhost > "$bin/hostname.txt"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "another machine's name is a miss for the gate pass"
reset_tools
gate_store 20
echo '0.16.0' > "$bin/zig.ver"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a changed zig version is a miss for the gate pass"
reset_tools
gate_store 21
cr --record-gate "$k7"
rm "$gfile"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "the gate pass of another code state is a miss for this tip"
gate_store 22
sed -i 's/^result_version=1$/result_version=2/' "$R/haetty/tools/check-range.sh"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a raised result version is a miss for the gate pass"
reset_tools
gate_store 23
cr --no-windows --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_miss)" "a run without the Windows clippy does not take a gate pass (it was made with it)"
cr --no-test --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(t "$(line "$k5" | grep -c 'gate pass')" = 0)" "a run without the tests does not take a gate pass either"

gate_store 24
cp "$gfile" "$HAETTY_RUN/gate.bak"
gdamaged() {
  cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
  ok "$(gate_miss)" "a gate pass file that is $1: a miss"
  rm -f "$gfile"; cp "$HAETTY_RUN/gate.bak" "$gfile"
}
printf 'garbage\000\377\n' > "$gfile"; gdamaged "binary garbage"
: > "$gfile"; gdamaged "empty"
sed -i '1s/.*/haetty-gate-pass 9/' "$gfile"; gdamaged "of another format version"
sed -i '/^time=/d' "$gfile"; gdamaged "missing a line"
echo extra >> "$gfile"; gdamaged "longer than its format"
sed -i 's/^time=.*/time=soon/' "$gfile"; gdamaged "of a bad time"
sed -i 's/^date=.*/date=yesterday/' "$gfile"; gdamaged "of a bad date"
sed -i 's/^commit=.*/commit=zz/' "$gfile"; gdamaged "of a bad commit"
sed -i 's/^key=.*/key=0000/' "$gfile"; gdamaged "holding a key that is not its name"
rm "$gfile"; ln -s "$HAETTY_RUN/gate.bak" "$gfile"; gdamaged "a symbolic link"
ok "$(t "$(find "$S" -type f -name '.tmp*' | wc -l)" = 0)" "no temporary file is left in the store"

newstore 25
cr --record-gate nosuchcommit
ok "$(t $rc = 2 -a ! -e "$S/gate")" "--record-gate with an unknown commit is refused, nothing written (rc $rc)"
rm "$bin/cargo.ver"
cr --record-gate "$k5"
ok "$(t $rc = 1 -a ! -e "$S/gate")" "--record-gate with a toolchain version that cannot be read writes nothing (rc $rc)"
reset_tools
echo "not a directory" > "$HAETTY_RUN/afile2"; S=$HAETTY_RUN/afile2
cr --record-gate "$k5"
ok "$(t $rc = 1)" "--record-gate into a store that cannot be written fails (rc $rc)"
newstore 26
( cd "$R/haetty" && env -u HAETTY_HEAVY_SLOT -u HAETTY_TEST_TMP -u HAETTY_RUN HOME="$HAETTY_RUN/home" HAETTY_WORK="$HAETTY_RUN/work" HAETTY_CHECK_STORE="$S" PATH="$bin:$PATH" bash tools/check-range.sh --record-gate "$k5" ) > "$HAETTY_RUN/orec" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(ls "$S/gate" | wc -l)" = 1)" "--record-gate needs no heavy slot and no test folder, so c.sh can call it at once (rc $rc)"
cr --fresh "$k5" --accept-gate --tip-only "$k4..$k5"
ok "$(gate_hit)" "the file written without the test environment is read by a later run"
ok "$(foreign_intact)" "a foreign haetty-run folder and a foreign repository with its worktree are left as they were"
foreign_end

echo "TOTAL check-range-store: $pass passed, $fail failed"
[ $fail = 0 ]
