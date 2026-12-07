#!/usr/bin/env bash
# Self-test of tools/check-frames.sh on folders made in the test run: a Linux frame without its Windows frame fails
# (0.4.5 and 0.5.0 failed the Windows gate for such a scene: RULES #142) unless HANDOFF's PW list names it in
# backticks, as a whole name and inside the list; a Windows-only frame is listed and passes; a HANDOFF without the PW
# list and a folder without Linux frames fail. Then the repository's own frames: as they are they pass, a copy with
# one Windows frame taken away fails.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-check-frames.sh
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/.." && pwd)
. "$top/scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
R=$HAETTY_RUN/reference H=$HAETTY_RUN/HANDOFF.md
frames() {
  bash "$here/check-frames.sh" "${4:-$R}" "${5:-$H}" > "$HAETTY_RUN/out" 2>&1
  local rc=$?
  ok "$([ $rc = "$1" ] && grep -q -- "$2" "$HAETTY_RUN/out" && echo 1 || echo 0)" "exit $rc: $3"
}
handoff() {
  printf '%s\n' '# handoff' '' '- **PW: what is left on Windows** (its branches `windows/<date>-<stage>`)' \
    "  - P5: reference frames $1 (new)" '' "**On hold** $2" > "$H"
}
mkdir -p "$R/linux" "$R/windows"
for n in tabs connections connections-overlay; do : > "$R/linux/$n.ccrf"; : > "$R/windows/$n.ccrf"; done
: > "$R/windows/tabs-console-host.ccrf"
handoff '`connections-overlay`' '`later`'
frames 0 'Windows only .*: tabs-console-host$' "every Linux frame has its Windows frame; the Windows-only frame is listed"
rm "$R/windows/connections.ccrf"
frames 1 "no name in HANDOFF's PW list: connections$" "a Linux frame without its Windows frame fails; a longer name in the list is another scene"
handoff '`connections-overlay`' '`connections`'
frames 1 "no name in HANDOFF's PW list: connections$" "its name after the end of the PW list does not count"
handoff '`connections-overlay`, `connections`' '`later`'
frames 0 "named in HANDOFF's PW list (the Windows PC adds them): connections$" "its name in the PW list in backticks: owed, no failure"
printf '%s\n' '# handoff' '' '**On hold** `connections`' > "$H"
frames 1 "no PW list in " "a HANDOFF without the PW list fails"
handoff '`connections-overlay`' '`later`'
rm "$R"/linux/*.ccrf
frames 1 "no Linux frame in " "a folder without Linux frames fails"
real=$top/crates/haetty-gui/tests/reference
frames 0 "Linux frames, each with its Windows frame or its name" "the repository's frames and HANDOFF pass" "$real" "$top/docs/HANDOFF.md"
C=$HAETTY_RUN/copy
cp -r "$real" "$C"
taken=
for f in "$C"/linux/*.ccrf; do
  n=${f##*/}; n=${n%.ccrf}
  if [ -f "$C/windows/$n.ccrf" ] && ! grep -qF -- "\`$n\`" "$top/docs/HANDOFF.md"; then taken=$n; break; fi
done
rm -f "$C/windows/$taken.ccrf"
frames 1 "no name in HANDOFF's PW list: $taken\$" "the repository's frames with one Windows frame taken away ($taken) fail" "$C" "$top/docs/HANDOFF.md"
echo "TOTAL check-frames: $pass passed, $fail failed"
[ $fail = 0 ]
