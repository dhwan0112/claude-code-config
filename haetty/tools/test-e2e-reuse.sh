#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_E2E_PASSES E2E_ENGINE E2E_REUSE_PASS CARGO_TARGET_DIR FAKE_FAIL FAKE_NOBUILD FAKE_SOAK_RC
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }
R=$HAETTY_RUN/rp P=$HAETTY_RUN/rp/haetty bin=$HAETTY_RUN/bin LOG=$HAETTY_RUN/fake.log
mkdir -p "$P/scripts/e2e" "$P/tools" "$P/docs" "$P/crates" "$bin" "$HAETTY_RUN/home"
cp "$here/../scripts/e2e/run-all.sh" "$here/../scripts/e2e/soak-short.sh" "$here/../scripts/e2e/reuse.sh" "$here/../scripts/e2e/engine.sh" "$P/scripts/e2e/"
cp "$here/machine.sh" "$P/tools/"
printf '#!/usr/bin/env bash\necho "xvfb $*" >> "%s"\ncase "$*" in *soak.sh*) exit "${FAKE_SOAK_RC:-0}" ;; esac\nif [ -n "${FAKE_FAIL:-}" ]; then echo "FAIL fake"; echo "TOTAL fake: 2 passed, 1 failed"; exit 1; fi\necho "TOTAL fake: 3 passed, 0 failed"\n' "$LOG" > "$P/scripts/e2e/xvfb.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$P/scripts/e2e/leftovers.sh"
chmod 755 "$P/scripts/e2e/xvfb.sh" "$P/scripts/e2e/leftovers.sh"
cat > "$bin/cargo" <<EOT
#!/usr/bin/env bash
echo "cargo \$*" >> "$LOG"
[ -z "\${FAKE_NOBUILD:-}" ] || exit 0
mkdir -p target/release
for b in haetty haetty-headless; do
  printf '#!/bin/sh\necho "haetty 0.0.0 (commit %s, built x, instance probe)"\n' "\$(git rev-parse --short=12 HEAD)" > target/release/\$b
  chmod 755 target/release/\$b
done
EOT
printf '#!/usr/bin/env bash\necho "rustc 1.90.0"\n' > "$bin/rustc"
printf '#!/usr/bin/env bash\ncat "%s/zig.ver"\n' "$bin" > "$bin/zig"
printf '#!/usr/bin/env bash\ncat "%s/host.txt"\n' "$bin" > "$bin/hostname"
echo 0.15.2 > "$bin/zig.ver"; echo fakehost > "$bin/host.txt"
chmod 755 "$bin"/cargo "$bin"/rustc "$bin"/zig "$bin"/hostname
printf 'target/\n' > "$P/.gitignore"
echo v0 > "$P/crates/x.rs"; echo rules0 > "$P/docs/RULES.md"; echo log0 > "$P/docs/CHANGELOG.md"
G="git -c user.name=t -c user.email=t@t -c commit.gpgsign=false"
git init -q -b main "$R"
gc() { ( cd "$R" && git add -A && $G commit -q -m "$1" ); }
gc c0
passes=$HAETTY_RUN/passes
runall() {
  : > "$LOG"
  ( cd "$P" && env HOME="$HAETTY_RUN/home" HAETTY_WORK="$HAETTY_RUN/work" HAETTY_E2E_PASSES="$passes" HAETTY_HEAVY_SLOT=1 HAETTY_TEST_TMP="$HAETTY_TEST_TMP" PATH="$bin:$PATH" "$@" ) > "$HAETTY_RUN/out.txt" 2>&1
  rc=$?
}
ra() { runall "$@" bash "$P/scripts/e2e/run-all.sh"; }
sk() { runall "$@" bash "$P/scripts/e2e/soak-short.sh" "$HAETTY_RUN/soak.csv"; }
xv() { grep -c '^xvfb' "$LOG"; }
built() { grep -c '^cargo build' "$LOG"; }
files() { find "$passes" -type f 2> /dev/null | wc -l; }
short() { git -C "$R" rev-parse --short=12 HEAD; }

ra
ok "$(t $rc = 0 -a "$(xv)" -gt 40 -a "$(built)" = 1 -a "$(files)" = 1)" "a plain run-all runs everything, builds once and records its pass (xvfb calls $(xv), files $(files))"
c0=$(short)
ra E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" = 0 -a "$(built)" = 0 -a "$(grep -c "^run-all: reused the pass of $(date +%F) at $c0 " "$HAETTY_RUN/out.txt")" = 1)" "E2E_REUSE_PASS=same-day: the same code state the same day is reused, nothing runs, nothing builds: $(head -1 "$HAETTY_RUN/out.txt" | cut -c1-150)"
ra
ok "$(t "$(xv)" -gt 40)" "without E2E_REUSE_PASS the pass is not read: run-all runs again"
echo log1 > "$P/docs/CHANGELOG.md"; gc c1
ra E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" = 0 -a "$(grep -c "at $c0 " "$HAETTY_RUN/out.txt")" = 1)" "a CHANGELOG commit after the checked one is the same code state: reused (the line names the checked commit)"
echo rules1 > "$P/docs/RULES.md"; gc c2
ra E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" -gt 40 -a "$(built)" = 1)" "docs/RULES.md, which lessons.sh reads, is part of the state: a change of it runs run-all"
ra E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" = 0)" "...and its pass is then reused"
echo v1 > "$P/crates/x.rs"; gc c3
ra E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" -gt 40)" "a changed source file is a miss: run-all runs"
ra E2E_REUSE_PASS=same-day E2E_ENGINE=native
ok "$(t "$(xv)" -gt 40)" "the engine is part of the identity: after a default-engine pass a native run is a miss"
ra E2E_REUSE_PASS=same-day E2E_ENGINE=native
ok "$(t "$(xv)" = 0)" "...and then its own pass is reused"
ra E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" = 0)" "...beside the default engine's"

echo v2 > "$P/crates/x.rs"; gc c4
ra FAKE_FAIL=1 E2E_REUSE_PASS=same-day
ok "$(t $rc -gt 0 -a "$(files)" = 4 -a "$(grep -c '^E2E scripts with a failure' "$HAETTY_RUN/out.txt")" = 1)" "a run-all with failing scripts exits with their number and records nothing (files $(files))"
ra E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" -gt 40 -a "$(files)" = 5)" "...so the next run runs again, and its pass is recorded"

echo v3 > "$P/crates/x.rs"; gc c5
runall E2E_REUSE_PASS=same-day bash "$P/scripts/e2e/run-all.sh" --no-build
ok "$(t $rc = 0 -a "$(xv)" -gt 40 -a "$(built)" = 0 -a "$(files)" = 5)" "--no-build runs but does not record: the binary is not known to be this code's (files $(files))"
runall FAKE_NOBUILD=1 E2E_REUSE_PASS=same-day bash "$P/scripts/e2e/run-all.sh"
ok "$(t "$(files)" = 5)" "a build that left an older binary is not recorded: its version names another commit"
ra E2E_REUSE_PASS=same-day
ok "$(t "$(files)" = 6 -a "$(xv)" -gt 40)" "a run that built the binary is recorded"

echo 'junk' >> "$P/crates/x.rs"
ra E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" -gt 40 -a "$(files)" = 6)" "a tree with uncommitted changes neither reuses nor records"
git -C "$R" checkout -q -- .

newpass() { rm -rf "$passes"; ra; }
newpass
yesterday=$(date -d yesterday +%F)
f=$(find "$passes" -type f | head -1); cp "$f" "$HAETTY_RUN/pass.bak"
reused() { ra E2E_REUSE_PASS=same-day; [ "$(xv)" = 0 ] && echo 1 || echo 0; }
ok "$(reused)" "(a new pass store: reused)"
sed -i "s/^date=.*/date=$yesterday/" "$f"
ok "$(t "$(reused)" = 0)" "a pass of yesterday is not reused (the same day only)"
newpass; f=$(find "$passes" -type f | head -1)
echo 'rustc 1.91.0' > "$HAETTY_RUN/rustc.ver"; printf '#!/usr/bin/env bash\ncat "%s/rustc.ver"\n' "$HAETTY_RUN" > "$bin/rustc"
ok "$(t "$(reused)" = 0)" "a changed rustc version is a miss"
printf '#!/usr/bin/env bash\necho "rustc 1.90.0"\n' > "$bin/rustc"
echo 0.16.0 > "$bin/zig.ver"
ok "$(t "$(reused)" = 0)" "a changed zig version is a miss"
echo 0.15.2 > "$bin/zig.ver"
echo otherhost > "$bin/host.txt"
ok "$(t "$(reused)" = 0)" "another machine's name is a miss"
echo fakehost > "$bin/host.txt"
newpass; f=$(find "$passes" -type f | head -1); cp "$f" "$HAETTY_RUN/pass.bak"
damaged() {
  ok "$(t "$(reused)" = 0)" "a pass file that is $1: a miss"
  cp "$HAETTY_RUN/pass.bak" "$f"
}
printf 'garbage\000\377\n' > "$f"; damaged "binary garbage"
: > "$f"; damaged "empty"
sed -i '1s/.*/haetty-e2e-pass 9/' "$f"; damaged "of another format version"
sed -i '/^date=/d' "$f"; damaged "missing a line"
echo extra >> "$f"; damaged "longer than its format"
sed -i 's/^key=.*/key=0000/' "$f"; damaged "holding a key that is not its name"
sed -i 's/^what=.*/what=soak-native/' "$f"; damaged "naming another check"
sed -i 's/^code=.*/code=000000000000/' "$f"; damaged "naming another code state"
sed -i 's/^commit=.*/commit=zz/' "$f"; damaged "naming a bad commit"
rm "$f"; ln -s "$HAETTY_RUN/pass.bak" "$f"; damaged "a symbolic link"
ok "$(t "$(reused)" = 1)" "the intact file is read again"
ok "$(t "$(find "$passes" -name '.tmp*' | wc -l)" = 0)" "no temporary file is left"

rm -rf "$passes"
ra E2E_REUSE_PASS=same-day HAETTY_E2E_PASSES=/dev/null/nope
ok "$(t $rc = 0 -a "$(xv)" -gt 40)" "a pass folder that cannot be written does not change the run (rc $rc)"

rm -rf "$passes" "$P/target"
sk E2E_ENGINE=ghostty
ok "$(t $rc = 0 -a "$(xv)" = 1 -a "$(built)" = 0 -a "$(files)" = 0)" "a soak without a current binary records nothing (the soak does not build)"
ra
n0=$(files)
sk E2E_ENGINE=ghostty
ok "$(t $rc = 0 -a "$(xv)" = 1 -a "$(built)" = 0 -a "$(files)" = $((n0 + 1)))" "a plain soak runs as before, builds nothing and records its pass when the binary is this commit's"
sk E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" = 0 -a "$(built)" = 0 -a "$(grep -c '^soak-short: reused the pass of ' "$HAETTY_RUN/out.txt")" = 1)" "E2E_REUSE_PASS=same-day: the same day's soak pass of the same code state is reused: $(head -1 "$HAETTY_RUN/out.txt" | cut -c1-110)"
sk E2E_ENGINE=native E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" = 1 -a "$(built)" = 1)" "another engine is a miss, and a soak that is to run first builds the binary it will use"
sk E2E_ENGINE=native E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" = 0)" "...its pass is reused next"
echo v4 > "$P/crates/x.rs"; gc c6
sk E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day
ok "$(t "$(xv)" = 1 -a "$(built)" = 1)" "a changed code state is a miss for the soak"
n1=$(files)
sk E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day FAKE_SOAK_RC=3
ok "$(t $rc = 0 -a "$(xv)" = 0)" "(the pass of the new code state is reused)"
echo v5 > "$P/crates/x.rs"; gc c7
sk E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day FAKE_SOAK_RC=3
ok "$(t $rc = 3 -a "$(files)" = "$n1")" "a failing soak keeps its exit code and records nothing (rc $rc)"
sk E2E_ENGINE=ghostty E2E_REUSE_PASS=same-day
ok "$(t $rc = 0 -a "$(xv)" = 1)" "...and the next one runs again"
sk E2E_ENGINE=ghostty
ok "$(t $rc = 0 -a "$(xv)" = 1 -a "$(built)" = 0)" "without the variable a soak neither reads the pass nor builds"

echo "TOTAL e2e-reuse: $pass passed, $fail failed"
[ $fail = 0 ]
