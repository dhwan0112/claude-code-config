#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/.." && pwd)
. "$top/scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
T=${1:-${CARGO_TARGET_DIR:-$top/target}}
py=${HAETTY_PYTHON:-python3}
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
R=$HAETTY_RUN/repo
fresh() {
  rm -rf "$R"; mkdir -p "$R/tools"
  for e in "$top"/* "$top/../skills" "$top/../agents"; do
    case "${e##*/}" in docs | CLAUDE.md | tools | target*) ;; skills | agents) ln -sfn "$e" "$HAETTY_RUN/${e##*/}" ;; *) ln -s "$e" "$R/" ;; esac
  done
  ln -sfn "$top/../tools" "$HAETTY_RUN/tools"
  for e in "$here"/*; do ln -s "$e" "$R/tools/"; done
  rm "$R/tools/check-docs.py"; cp "$here/check-docs.py" "$R/tools/"; cp -r "$top/docs" "$top/CLAUDE.md" "$R/"
}
docs() {
  $py -I "$R/tools/check-docs.py" > "$HAETTY_RUN/out" 2>&1
  local rc=$?
  ok "$([ $rc = "$1" ] && grep -q -- "${3:-problem}" "$HAETTY_RUN/out" && echo 1 || echo 0)" "exit $rc: $2"
}
fresh; docs 0 "the current CLAUDE.md, HANDOFF and pointers" " 0 problem"
fresh; while [ "$(wc -l < "$R/docs/HANDOFF.md")" -lt 403 ]; do echo "- a Done line" >> "$R/docs/HANDOFF.md"; done; docs 1 "HANDOFF over 399 lines" "HANDOFF.md has 403 lines"
fresh; head -c 3000 "$R/docs/OPERATING.md" >> "$R/CLAUDE.md"; docs 1 "CLAUDE.md over its size" "CLAUDE.md is "
fresh; printf '\n- `docs/NORTH-STAR.md`: the four points.\n- `docs/DESIGN.md`: the index.\n' > "$HAETTY_RUN/add"; $py -I -c "import sys,pathlib; p=pathlib.Path(sys.argv[1]); t=p.read_bytes(); a=pathlib.Path(sys.argv[2]).read_bytes(); p.write_bytes(t.replace(b'\n## Read when', a + b'\n## Read when', 1))" "$R/CLAUDE.md" "$HAETTY_RUN/add"; docs 1 "always-read set over its size" "docs/NORTH-STAR.md, docs/OPERATING.md) is"
fresh; rm "$R/docs/pitfalls.md"; docs 1 "a pointer to a file that moved" 'docs/pitfalls.md` does not exist'
fresh; echo 'See `docs/handoff-sections.md`.' >> "$R/docs/OPERATING.md"; docs 1 "a backticked path that does not exist" 'handoff-sections.md` does not exist'
fresh; $py -I -c "import sys,pathlib; p=pathlib.Path(sys.argv[1]); p.write_bytes(p.read_bytes().replace(b'## Always read', b'## Read first'))" "$R/CLAUDE.md"; docs 1 "no \"Always read\" heading" "no heading"
shape() { env "$@" bash "$here/check-build-shape.sh" "$T" > "$HAETTY_RUN/out" 2>&1; echo $?; }
printf '[[package]]\nname = "wgpu"\nversion = "25.0.0"\n' > "$HAETTY_RUN/lock"
cat "$top/Cargo.lock" >> "$HAETTY_RUN/lock"
ok "$([ "$(shape HAETTY_SHAPE_LOCK="$HAETTY_RUN/lock")" = 1 ] && grep -q wgpu "$HAETTY_RUN/out" && echo 1)" "wgpu in Cargo.lock fails"
elf=$(command -v xdotool || true)
if [ -n "$elf" ] && readelf -d "$elf" | grep -q 'libX11'; then
  ok "$([ "$(shape HAETTY_SHAPE_ELF="$elf")" = 1 ] && grep -q libX11 "$HAETTY_RUN/out" && echo 1)" "an ELF that needs libX11 fails"
fi
if [ -x /bin/true ] && readelf -V /bin/true 2> /dev/null | grep -q 'GLIBC_2\.34'; then
  ok "$([ "$(shape HAETTY_SHAPE_ELF=/bin/true HAETTY_SHAPE_GLIBC=2.33)" = 1 ] && grep -q "true needs glibc 2.34, above the floor 2.33" "$HAETTY_RUN/out" && echo 1)" "an ELF that needs a glibc above the floor fails"
  shape HAETTY_SHAPE_ELF=/bin/true HAETTY_SHAPE_GLIBC=2.35 > /dev/null
  ok "$(grep -q "above the floor" "$HAETTY_RUN/out" || echo 1)" "an ELF at or below the floor passes the glibc check"
fi
dll=$(ls /usr/lib/gcc/x86_64-w64-mingw32/*/libstdc++-6.dll 2> /dev/null | head -1)
if [ -n "$dll" ]; then
  ok "$([ "$(shape HAETTY_SHAPE_EXE="$dll")" = 1 ] && grep -q libgcc_s_seh-1.dll "$HAETTY_RUN/out" && echo 1)" "a PE that loads a mingw DLL fails"
fi
if [ -f /usr/bin/msys-2.0.dll ] && [ -f /usr/bin/bash.exe ]; then
  ok "$([ "$(shape HAETTY_SHAPE_EXE=/usr/bin/bash.exe)" = 1 ] && grep -q "not Windows' own: msys-2.0.dll" "$HAETTY_RUN/out" && echo 1)" "a PE that loads msys-2.0.dll (Git Bash's bash.exe) fails"
fi
ok "$([ "$(shape HAETTY_SHAPE_EXE=Cargo.lock)" = 1 ] && grep -q "Cargo.lock: no DLL list read" "$HAETTY_RUN/out" && echo 1)" "a file no DLL list is read from fails"
cat > "$HAETTY_RUN/objdump-crlf" <<'EOF'
#!/bin/sh
printf '\tDLL Name: KERNEL32.dll\r\n\tDLL Name: VCRUNTIME140.dll\r\n'
EOF
chmod +x "$HAETTY_RUN/objdump-crlf"
ok "$([ "$(shape HAETTY_SHAPE_EXE=Cargo.lock HAETTY_SHAPE_OBJDUMP="$HAETTY_RUN/objdump-crlf")" = 1 ] && grep -q "not Windows' own: vcruntime140.dll (" "$HAETTY_RUN/out" && echo 1)" "an objdump that prints upper case and CR LF: only the DLL that is not Windows' own is named"
cat > "$HAETTY_RUN/objdump-pdh" <<'EOF'
#!/bin/sh
printf '\tDLL Name: KERNEL32.dll\r\n\tDLL Name: PDH.dll\r\n'
EOF
chmod +x "$HAETTY_RUN/objdump-pdh"
shape HAETTY_SHAPE_EXE=Cargo.lock HAETTY_SHAPE_OBJDUMP="$HAETTY_RUN/objdump-pdh" > /dev/null
ok "$(grep -q "not Windows' own" "$HAETTY_RUN/out" || echo 1)" "a PE that loads pdh.dll (the system bar's GPU counters) passes the DLL check"
cat > "$HAETTY_RUN/objdump-pdhx" <<'EOF'
#!/bin/sh
printf '\tDLL Name: KERNEL32.dll\r\n\tDLL Name: pdhx.dll\r\n'
EOF
chmod +x "$HAETTY_RUN/objdump-pdhx"
ok "$([ "$(shape HAETTY_SHAPE_EXE=Cargo.lock HAETTY_SHAPE_OBJDUMP="$HAETTY_RUN/objdump-pdhx")" = 1 ] && grep -q "not Windows' own: pdhx.dll (" "$HAETTY_RUN/out" && echo 1)" "a DLL whose name only starts with pdh still fails"
built=$T/release/haetty
[ "${HAETTY_SHAPE_ELF:-}" = none ] && built=$T/x86_64-pc-windows-gnu/release/haetty.exe
if [ -f "$built" ]; then
  ok "$([ "$(shape)" = 0 ] && echo 1)" "the built binaries and Cargo.lock pass"
fi
echo "TOTAL check-docs: $pass passed, $fail failed"
[ $fail = 0 ]
