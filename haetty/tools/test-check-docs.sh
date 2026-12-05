#!/usr/bin/env bash
# Self-test of tools/check-docs.py and tools/check-build-shape.sh on copies in the test run: the past mistakes fail (a
# HANDOFF of 403 lines as on 2026-12-05 before PA, a CLAUDE.md grown back, a pointer to a moved file, a UI framework
# in Cargo.lock, a binary that needs X11 or a mingw DLL), the current files pass.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-docs.sh [TARGET_DIR]
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/.." && pwd)
. "$top/scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
T=${1:-${CARGO_TARGET_DIR:-$top/target}}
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
  python3 -I "$R/tools/check-docs.py" > "$HAETTY_RUN/out" 2>&1
  local rc=$?
  ok "$([ $rc = "$1" ] && grep -q -- "${3:-problem}" "$HAETTY_RUN/out" && echo 1 || echo 0)" "exit $rc: $2"
}
fresh; docs 0 "the current CLAUDE.md, HANDOFF and pointers" " 0 problem"
fresh; while [ "$(wc -l < "$R/docs/HANDOFF.md")" -lt 403 ]; do echo "- a Done line" >> "$R/docs/HANDOFF.md"; done; docs 1 "HANDOFF over 399 lines" "HANDOFF.md has 403 lines"
fresh; head -c 3000 "$R/docs/OPERATING.md" >> "$R/CLAUDE.md"; docs 1 "CLAUDE.md over its size" "CLAUDE.md is "
fresh; printf '\n- `docs/NORTH-STAR.md`: the four points.\n- `docs/DESIGN.md`: the index.\n' > "$HAETTY_RUN/add"; python3 -I -c "import sys,pathlib; p=pathlib.Path(sys.argv[1]); t=p.read_text(); a=pathlib.Path(sys.argv[2]).read_text(); p.write_text(t.replace('\n## Read when', a + '\n## Read when', 1))" "$R/CLAUDE.md" "$HAETTY_RUN/add"; docs 1 "always-read set over its size" "docs/NORTH-STAR.md, docs/OPERATING.md) is"
fresh; rm "$R/docs/pitfalls.md"; docs 1 "a pointer to a file that moved" 'docs/pitfalls.md` does not exist'
fresh; echo 'See `docs/handoff-sections.md`.' >> "$R/docs/OPERATING.md"; docs 1 "a backticked path that does not exist" 'handoff-sections.md` does not exist'
fresh; python3 -I -c "import sys,pathlib; p=pathlib.Path(sys.argv[1]); p.write_text(p.read_text().replace('## Always read', '## Read first'))" "$R/CLAUDE.md"; docs 1 "no \"Always read\" heading" "no heading"
shape() { env "$@" bash "$here/check-build-shape.sh" "$T" > "$HAETTY_RUN/out" 2>&1; echo $?; }
printf '[[package]]\nname = "wgpu"\nversion = "25.0.0"\n' > "$HAETTY_RUN/lock"
cat "$top/Cargo.lock" >> "$HAETTY_RUN/lock"
ok "$([ "$(shape HAETTY_SHAPE_LOCK="$HAETTY_RUN/lock")" = 1 ] && grep -q wgpu "$HAETTY_RUN/out" && echo 1)" "wgpu in Cargo.lock fails"
elf=$(command -v xdotool || true)
if [ -n "$elf" ] && readelf -d "$elf" | grep -q 'libX11'; then
  ok "$([ "$(shape HAETTY_SHAPE_ELF="$elf")" = 1 ] && grep -q libX11 "$HAETTY_RUN/out" && echo 1)" "an ELF that needs libX11 fails"
fi
dll=$(ls /usr/lib/gcc/x86_64-w64-mingw32/*/libstdc++-6.dll 2> /dev/null | head -1)
if [ -n "$dll" ]; then
  ok "$([ "$(shape HAETTY_SHAPE_EXE="$dll")" = 1 ] && grep -q libgcc_s_seh-1.dll "$HAETTY_RUN/out" && echo 1)" "a PE that loads a mingw DLL fails"
fi
if [ -f "$T/release/haetty" ]; then
  ok "$([ "$(shape)" = 0 ] && echo 1)" "the built binaries and Cargo.lock pass"
fi
echo "TOTAL check-docs: $pass passed, $fail failed"
[ $fail = 0 ]
