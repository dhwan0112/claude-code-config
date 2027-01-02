#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_RELEASE_TARGET TMPDIR
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; cat "$HAETTY_RUN/out.txt"; fi; }
has() { grep -qF -- "$1" "$HAETTY_RUN/out.txt"; }
empty() { [ -z "$(ls "$HAETTY_RUN/$1")" ]; }
R=$HAETTY_RUN/repo F=$HAETTY_RUN/fake TAR=haetty-1.2.3-x86_64-macos.tar.gz
mkdir -p "$R/haetty/tools" "$F" "$HAETTY_RUN/tmp"
cp "$here/release-macos.sh" "$here/macos-archive.py" "$R/haetty/tools/"
: > "$R/haetty/tools/machine.sh"
printf '[workspace.package]\nversion = "1.2.3"\n' > "$R/haetty/Cargo.toml"
echo licence > "$R/haetty/LICENSE"; echo notices > "$R/haetty/THIRD-PARTY-NOTICES.md"
git init -q "$R"
git -C "$R" add -A && git -C "$R" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q -m c1
git -C "$R" tag haetty-v1.2.3; git -C "$R" tag haetty-v1.2.4
C=$(git -C "$R" rev-parse HEAD)
cat > "$F/cargo" <<EOF
#!/bin/sh
echo "\$*" >> "$HAETTY_RUN/cargo.log"
echo "\$RUSTFLAGS" > "$HAETTY_RUN/flags.txt"
while [ \$# -gt 0 ]; do [ "\$1" = --target ] && t=\$2; shift; done
d=\$CARGO_TARGET_DIR/\$t/dist; mkdir -p "\$d"
printf '\\317\\372\\355\\376\\007\\000\\000\\001haetty %s' "\${FAKE_COMMIT:-\$HAETTY_BUILD_COMMIT}" > "\$d/haetty"
printf '\\317\\372\\355\\376\\007\\000\\000\\001headless 1.2.3' > "\$d/haetty-headless"
EOF
printf '#!/bin/sh\necho "${FAKE_SYSTEM:-Darwin}"\n' > "$F/uname"
cat > "$F/otool" <<'EOF'
#!/bin/sh
echo "$2:"
[ "${FAKE_LIB:-}" != none ] || exit 0
printf '\t/usr/lib/libSystem.B.dylib (compatibility version 1.0.0, current version 1.0.0)\n'
[ -z "${FAKE_LIB:-}" ] || printf '\t%s (compatibility version 1.0.0, current version 1.0.0)\n' "$FAKE_LIB"
EOF
printf '#!/bin/sh\necho "sum $3"\n' > "$F/shasum"
chmod +x "$F"/*
run() {
  local out=$1
  shift
  rm -rf "$HAETTY_RUN/cargo.log"
  (cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN TMPDIR="$HAETTY_RUN/tmp" PATH="${FIRST:-$F}:/usr/bin:/bin" HOME="$HAETTY_RUN" "$@" --out "$HAETTY_RUN/$out") > "$HAETTY_RUN/out.txt" 2>&1
  rc=$?
}
S="bash haetty/tools/release-macos.sh"
unbuilt() { [ $rc = 1 ] && [ ! -e "$HAETTY_RUN/cargo.log" ] && [ ! -e "$HAETTY_RUN/$1" ]; }
run a $S haetty-v1.2.3
ok "$([ $rc = 0 ] && has "sum $TAR" && [ "$(ls "$HAETTY_RUN/a")" = "$TAR" ] && echo 1 || echo 0)" "a tag gives one file, named after its version"
ok "$(grep -q -- '--locked --profile dist --target x86_64-apple-darwin -p haetty-gui -p haetty-headless' "$HAETTY_RUN/cargo.log" && grep -q "remap-path-prefix=$HAETTY_RUN=/home" "$HAETTY_RUN/flags.txt" && echo 1 || echo 0)" "both programs in the dist profile, the home folder's path replaced"
python3 -I -c '
import sys, tarfile
for m in tarfile.open(sys.argv[1]):
    print(m.name, oct(m.mode), m.uid, m.gid, repr(m.uname + m.gname), m.mtime)
' "$HAETTY_RUN/a/$TAR" > "$HAETTY_RUN/list.txt"
E=$(git -C "$R" show -s --format=%ct "$C")
printf "%s 0 0 '' $E\n" "haetty 0o755" "haetty-headless 0o755" "LICENSE 0o644" "THIRD-PARTY-NOTICES.md 0o644" > "$HAETTY_RUN/want.txt"
ok "$(cmp -s "$HAETTY_RUN/list.txt" "$HAETTY_RUN/want.txt" && echo 1 || echo 0)" "the four files with fixed owners, modes and the commit's time"
sleep 1.1
run b $S "$C"
ok "$([ $rc = 0 ] && cmp -s "$HAETTY_RUN/a/$TAR" "$HAETTY_RUN/b/$TAR" && echo 1 || echo 0)" "the commit gives the same bytes as its tag, a second later"
ok "$(empty tmp && [ "$(git -C "$R" worktree list | wc -l)" -eq 1 ] && echo 1 || echo 0)" "no temporary worktree stays"
run c $S haetty-v1.2.4
ok "$(unbuilt c && has "whose version is 1.2.3" && echo 1 || echo 0)" "a tag of another version is refused before the build"
run c $S nothing
ok "$(unbuilt c && has "no such tag or commit" && echo 1 || echo 0)" "an unknown name is refused before the build"
run c env FAKE_SYSTEM=Linux $S "$C"
ok "$(unbuilt c && has "macOS only" && echo 1 || echo 0)" "another system is refused before the build"
mkdir -p "$HAETTY_RUN/nopy"; cp "$F"/* "$HAETTY_RUN/nopy/"
printf '#!/bin/sh\nexit 1\n' > "$HAETTY_RUN/nopy/python3"; chmod +x "$HAETTY_RUN/nopy/python3"
FIRST=$HAETTY_RUN/nopy
run c $S "$C"
FIRST=
ok "$(unbuilt c && has "python3 is needed" && [ "$(wc -l < "$HAETTY_RUN/out.txt")" -eq 1 ] && echo 1 || echo 0)" "no python3: one line, before the build"
run d env FAKE_LIB=/opt/local/lib/libz.dylib $S "$C"
ok "$([ $rc = 1 ] && has "beyond the system's own: /opt/local/lib/libz.dylib" && empty d && echo 1 || echo 0)" "a library that is not the system's stops it, no file left"
run e env FAKE_LIB=none $S "$C"
ok "$([ $rc = 1 ] && has "nothing was checked" && empty e && echo 1 || echo 0)" "an empty library list stops it"
run f env FAKE_COMMIT=0123456789ab $S "$C"
ok "$([ $rc = 1 ] && has "does not name the commit" && empty f && echo 1 || echo 0)" "a program built from something else stops it"
run a $S "$C"
ok "$([ $rc = 1 ] && [ ! -e "$HAETTY_RUN/cargo.log" ] && has "is not empty" && cmp -s "$HAETTY_RUN/a/$TAR" "$HAETTY_RUN/b/$TAR" && echo 1 || echo 0)" "a folder that holds something is left alone"
echo "TOTAL release-macos: $pass passed, $fail failed"
[ "$fail" = 0 ]
