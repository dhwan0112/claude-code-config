#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_RELEASE_TARGET HAETTY_MINISIGN_KEY TMPDIR
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
R=$HAETTY_RUN/repo F=$HAETTY_RUN/fake
mkdir -p "$R/haetty/tools" "$R/haetty/docs" "$F" "$HAETTY_RUN/tmp"
cp "$here/release.sh" "$R/haetty/tools/release.sh"
: > "$R/haetty/tools/machine.sh"
printf '#!/bin/sh\necho "$@" >> "%s/cargo.log"\nexit 1\n' "$HAETTY_RUN" > "$F/cargo"; chmod +x "$F/cargo"
printf '[workspace.package]\nversion = "1.2.3"\n' > "$R/haetty/Cargo.toml"
git init -q "$R"
c=0
release() {
  local desc=$1 want=$2 want_out=$3 ref=${4:-HEAD}
  c=$((c + 1))
  rm -f "$HAETTY_RUN/cargo.log"; rm -rf "$HAETTY_RUN/out$c"
  (cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN TMPDIR="$HAETTY_RUN/tmp" PATH="$F:/usr/bin:/bin" HOME="$HAETTY_RUN" \
    bash haetty/tools/release.sh "$ref" --out "$HAETTY_RUN/out$c") > "$HAETTY_RUN/out.txt" 2>&1
  local rc=$? built=0 refused=0
  [ -f "$HAETTY_RUN/cargo.log" ] && built=1
  grep -q 'has no line "Windows: verified' "$HAETTY_RUN/out.txt" && refused=1
  if [ "$want" = refuse ]; then
    ok "$([ $rc = 1 ] && [ $refused = 1 ] && [ $built = 0 ] && [ ! -e "$HAETTY_RUN/out$c" ] && grep -q "nothing was built" "$HAETTY_RUN/out.txt" && echo 1 || echo 0)" "refused before the build, no output folder: $desc"
  else
    ok "$([ $refused = 0 ] && [ $built = 1 ] && echo 1 || echo 0)" "goes on to the build: $desc"
  fi
  [ "$want_out" = show ] && [ "$fail" != 0 ] && cat "$HAETTY_RUN/out.txt"
}
commit() {
  printf '%s' "$1" > "$R/haetty/docs/CHANGELOG.md"
  git -C "$R" add -A && git -C "$R" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q -m "$2"
}
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n## 1.2.2 (2025-12-01)\n\n**Windows: verified.**\n' c1
release "no Windows line in its own section; the older section has one" refuse hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n- Windows is fine.\n\n## 1.2.2\n' c2
release "a line that says Windows but no verdict" refuse hide
commit $'# Changelog\n\n## 1.2.2 (2026-01-01)\n\n**Windows: verified.**\n' c3
release "no section of the version at all" refuse hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n**Windows: verified:** the gate.\n\n## 1.2.2\n' c4
release "**Windows: verified:** in bold" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n**Windows, unverified:** everything.\n' c5
release "**Windows, unverified:**" go hide
commit $'# Changelog\n\n## 1.2.3\n\n- Windows: unverified. It builds.\n' c6
release "a list item and a heading without a date" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n**Windows:** what the next section says (verified, unverified, known problems).\n' c7
release "Windows: with the three words after it" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- Windows: Known problems: none.\n' c8
release "Windows: known problems" go hide
git -C "$R" tag haetty-v1.2.3
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n' c9
git -C "$R" tag -f haetty-v1.2.3 > /dev/null
release "the tag of a commit without the line" refuse hide haetty-v1.2.3
sed -n '/^## 0\.10\.0 /,/^## 0\.9\.0 /p' "$here/../docs/CHANGELOG.md" | sed 's/^## 0\.10\.0 /## 1.2.3 /' > "$HAETTY_RUN/real.md"
commit "$(printf '# Changelog\n\n'; cat "$HAETTY_RUN/real.md")"$'\n' c10
release "the repository's own 0.10.0 section" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n' c11
release "after the fixes, a section without the line is refused again" refuse hide
commit "$(printf '# Changelog\n\n## 1.2.3 (2026-01-01)\n\n**Windows: verified:** the gate.\n\n## 1.2.2\n\n'; for i in $(seq 1 6000); do echo "- an older line $i of an older section, long enough to fill a pipe"; done)"$'\n' c12
release "a section with 300 KiB of older sections after it" go hide
G=$HAETTY_RUN/link
mkdir -p "$G/bin" "$G/mingw/lib"
: > "$G/mingw/lib/libkernel32.a"; : > "$G/mingw/lib/libmsvcrt.a"
cat > "$G/bin/cargo" <<EOF
#!/bin/sh
printf '%s|%s|%s\n' "\$CARGO_TARGET_DIR" "\$RUSTFLAGS" "\$*" >> "$G/build.log"
EOF
cat > "$G/bin/x86_64-w64-mingw32-gcc" <<EOF
#!/bin/sh
[ -z "\$FAKE_NO_MINGW" ] && [ "\$1" = -print-file-name=libkernel32.a ] && echo "$G/mingw/lib/libkernel32.a"
EOF
chmod +x "$G/bin/cargo" "$G/bin/x86_64-w64-mingw32-gcc"
linked() {
  local desc=$1 t=${2:-$R/haetty/target/release-build} m win lin
  c=$((c + 1)); m=$t/x86_64-pc-windows-gnu/mingw-lib
  rm -f "$G/build.log"; mkdir -p "$m"; : > "$m/libstale.a"
  (cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN TMPDIR="$HAETTY_RUN/tmp" PATH="$G/bin:/usr/bin:/bin" HOME="$HAETTY_RUN" \
    ${2:+HAETTY_RELEASE_TARGET=$2} bash haetty/tools/release.sh HEAD --out "$HAETTY_RUN/out$c") > "$HAETTY_RUN/out.txt" 2>&1
  win=$(grep -- '--target x86_64-pc-windows-gnu' "$G/build.log" 2> /dev/null)
  lin=$(grep -- '--target x86_64-unknown-linux-gnu' "$G/build.log" 2> /dev/null)
  ok "$([ "${win%%|*}" = "$t" ] && grep -qF -- "-Clink-arg=-L$m" <<< "$win" && echo 1 || echo 0)" "the Windows link searches the MinGW libraries in the target folder first: $desc"
  ok "$([ -n "$lin" ] && ! grep -q mingw-lib <<< "$lin" && echo 1 || echo 0)" "the Linux build has no MinGW folder: $desc"
  ok "$([ "$(readlink "$m/libkernel32.a")" = "$G/mingw/lib/libkernel32.a" ] && [ -L "$m/libmsvcrt.a" ] && [ ! -e "$m/libstale.a" ] && echo 1 || echo 0)" "the folder links each MinGW library and nothing older: $desc"
  ok "$(printf '%s\n%s\n' "$t/x86_64-pc-windows-gnu/dist/deps/rustcAAAAAA/a.dll_imports.lib" "$m/libkernel32.a" | LC_ALL=C sort -C && echo 1 || echo 0)" "rustc's import libraries sort before the MinGW ones whatever the target folder: $desc"
}
linked "the default target folder"
linked "another target folder (HAETTY_RELEASE_TARGET)" "$HAETTY_RUN/zz/var/release-build"
c=$((c + 1)); rm -f "$G/build.log"
(cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN FAKE_NO_MINGW=1 TMPDIR="$HAETTY_RUN/tmp" PATH="$G/bin:/usr/bin:/bin" HOME="$HAETTY_RUN" \
  bash haetty/tools/release.sh HEAD --out "$HAETTY_RUN/out$c") > "$HAETTY_RUN/out.txt" 2>&1
rc=$?
ok "$([ $rc = 1 ] && grep -q 'names no libkernel32.a' "$HAETTY_RUN/out.txt" && ! grep -q -- '--target x86_64-pc-windows-gnu' "$G/build.log" && echo 1 || echo 0)" "no MinGW libraries: refused before the Windows build"
echo "TOTAL release: $pass passed, $fail failed"
[ "$fail" = 0 ]
