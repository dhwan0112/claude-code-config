#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT IA_COMMIT IA_BIN IA_REAL HAETTY_BUILD_COMMIT CARGO_TARGET_DIR
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }
W=$HAETTY_RUN/w LOG=$HAETTY_RUN/cargo.log
mkdir -p "$W/real" "$W/arc"
printf '#!/usr/bin/env bash\necho "real cargo $* [commit ${HAETTY_BUILD_COMMIT:-none}]" >> "%s"\n' "$LOG" > "$W/real/cargo"
chmod 755 "$W/real/cargo"
c1=1111111111111111111111111111111111111111 c2=2222222222222222222222222222222222222222
mkarc() {
  local name=$1 commit=$2 member=${3:-haetty}
  mkdir -p "$W/arc/$name"
  printf '#!/bin/sh\necho "haetty 0.0.0 (commit %s, built 2026-01-01, instance stable)"\n' "${commit:0:12}" > "$W/arc/$name/$member"
  chmod 755 "$W/arc/$name/$member"
  tar --format=ustar --sort=name -cf - -C "$W/arc/$name" "$member" | gzip -n > "$W/$name.tar.gz"
}
mkarc good "$c2"; mkarc other "$c1"; mkarc nomember "$c2" haetty-headless
printf 'not a tar' > "$W/garbage.tar.gz"
. "$here/install-archive.sh"
prep() { ( PATH=$W/real:$PATH; ia_prepare "$@" ) > "$HAETTY_RUN/prep.out" 2>&1; }
prep "$W/good.tar.gz" "$c2" "$W/d1"
ok "$(t $? = 0 -a -x "$W/d1/bin/cargo" -a -x "$W/d1/x/haetty")" "a matching archive is accepted: the shim and the binary are put into the folder"
prep "$W/other.tar.gz" "$c2" "$W/d2"
ok "$(t $? = 1 -a "$(grep -c 'not commit 222222222222' "$HAETTY_RUN/prep.out")" = 1 -a ! -e "$W/d2/bin/cargo")" "an archive of another commit is refused and names the commit: $(cut -c1-110 "$HAETTY_RUN/prep.out")"
prep "$W/garbage.tar.gz" "$c2" "$W/d3"
ok "$(t $? = 1 -a "$(grep -c 'not a tar.gz that holds haetty' "$HAETTY_RUN/prep.out")" = 1 -a ! -e "$W/d3/bin/cargo")" "a file that is not a tar.gz is refused"
prep "$W/nomember.tar.gz" "$c2" "$W/d4"
ok "$(t $? = 1 -a ! -e "$W/d4/bin/cargo")" "an archive without haetty is refused"
prep "$W/nosuch.tar.gz" "$c2" "$W/d5"
ok "$(t $? = 1 -a "$(grep -c 'no archive' "$HAETTY_RUN/prep.out")" = 1)" "a missing archive is refused"
( PATH=/usr/bin:/bin; command -v cargo > /dev/null && exit 9; ia_prepare "$W/good.tar.gz" "$c2" "$W/d6" ) > "$HAETTY_RUN/prep.out" 2>&1
ok "$(t $? = 1 -a "$(grep -c 'no cargo on PATH' "$HAETTY_RUN/prep.out")" = 1)" "without a cargo on PATH nothing is prepared"

shim=$W/d1/bin/cargo
run() { : > "$LOG"; env -u HAETTY_BUILD_COMMIT -u CARGO_TARGET_DIR PATH="$W/real:$PATH" IA_COMMIT=$c2 IA_BIN=$W/d1/x/haetty IA_REAL=$W/real/cargo "$@" > "$HAETTY_RUN/run.out" 2>&1; rc=$?; }
T=$W/target
run env HAETTY_BUILD_COMMIT=$c2 CARGO_TARGET_DIR=$T "$shim" build --locked --profile dist --target x86_64-unknown-linux-gnu -p haetty-gui --bin haetty
same=0; cmp -s "$W/d1/x/haetty" "$T/x86_64-unknown-linux-gnu/dist/haetty" && same=1
ok "$(t $rc = 0 -a ! -s "$LOG" -a $same = 1)" "the installer's Linux dist build of the archive's commit is not run: the archive's binary is put where the build would leave it (rc $rc)"
ok "$(t "$(grep -c '^archive-cargo: not built: haetty of 222222222222' "$HAETTY_RUN/run.out")" = 1)" "...and says so"
rm -rf "$T"
run env HAETTY_BUILD_COMMIT=$c1 CARGO_TARGET_DIR=$T "$shim" build --locked --profile dist --target x86_64-unknown-linux-gnu -p haetty-gui --bin haetty
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1 -a "$(grep -c "commit $c1" "$LOG")" = 1 -a ! -e "$T")" "a build of another commit goes to the real cargo with its arguments and environment"
run env HAETTY_BUILD_COMMIT=$c2 CARGO_TARGET_DIR=$T "$shim" build --locked --profile dist --target x86_64-pc-windows-gnu -p haetty-gui --bin haetty
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1 -a ! -e "$T")" "a Windows build goes to the real cargo"
run env HAETTY_BUILD_COMMIT=$c2 CARGO_TARGET_DIR=$T "$shim" build --locked --release --target x86_64-unknown-linux-gnu -p haetty-gui
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1 -a ! -e "$T")" "a build of another profile goes to the real cargo"
run env HAETTY_BUILD_COMMIT=$c2 CARGO_TARGET_DIR=$T "$shim" test --profile dist --target x86_64-unknown-linux-gnu
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1 -a ! -e "$T")" "another cargo command goes to the real cargo"
run env CARGO_TARGET_DIR=$T "$shim" build --profile dist --target x86_64-unknown-linux-gnu
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1 -a ! -e "$T")" "a build with no HAETTY_BUILD_COMMIT goes to the real cargo"
run env HAETTY_BUILD_COMMIT=$c2 "$shim" build --profile dist --target x86_64-unknown-linux-gnu
ok "$(t $rc = 0 -a "$(wc -l < "$LOG")" = 1)" "a build with no CARGO_TARGET_DIR goes to the real cargo"
: > "$LOG"
env -u IA_REAL PATH="$W/real:$PATH" "$shim" --version > "$HAETTY_RUN/run.out" 2>&1
ok "$(t $? -ne 0 -a ! -s "$LOG")" "without IA_REAL the shim does not look for a cargo of its own (no loop through PATH)"
printf '#!/bin/sh\nexit 4\n' > "$W/real/failing"; chmod 755 "$W/real/failing"
env IA_REAL="$W/real/failing" "$shim" build --profile dist > /dev/null 2>&1
ok "$(t $? = 4)" "the real cargo's exit code is passed on"

: > "$LOG"
( cd "$HAETTY_RUN" && env HAETTY_HEAVY_SLOT=1 bash "$here/test-install-stable.sh" HEAD HEAD "$W/other.tar.gz" ) > "$HAETTY_RUN/tis.out" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(grep -c 'not commit' "$HAETTY_RUN/tis.out")" = 1 -a "$(grep -c '^PASS' "$HAETTY_RUN/tis.out")" = 0)" "test-install-stable.sh refuses an archive of another commit before it installs or builds anything (rc $rc)"

echo "TOTAL install-archive: $pass passed, $fail failed"
[ $fail = 0 ]
