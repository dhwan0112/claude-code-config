#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
. scripts/test-guard.sh
haetty_guard_init HAETTY_TEST_TMP || exit 3
d=$HAETTY_RUN/e2e-exit; mkdir -p "$d/s"
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1"; }
check() { printf "$1" > "$d/s/t.sh"; bash tools/check-e2e-exit.sh "$d/s" > /dev/null; }
check '. lib.sh\nP=0 F=1\necho "TOTAL t: $P passed, $F failed"\n' && bad "a script ending on its TOTAL line passes" || ok "a script ending on its TOTAL line fails"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && ok "exit \$((F > 0)) passes" || bad "exit \$((F > 0)) fails"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\n[ $F = 0 ]\n' && ok "[ \$F = 0 ] passes" || bad "[ \$F = 0 ] fails"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\n  exit $((F > 0))  \n\n\n' && ok "blank lines and spaces around the last line pass" || bad "blank lines and spaces around the last line fail"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\nexit $((P > 0))\n' && bad "an exit on the passed count passes" || ok "an exit on the passed count fails"
check '. lib.sh\npass=0 fail=0\necho "TOTAL t: $pass passed, $fail failed"\nexit $((fail > 0))\n' && ok "the script's own failure variable passes" || bad "the script's own failure variable fails"
check '. lib.sh\npass=0 fail=0\necho "TOTAL t: $pass passed, $fail failed"\nexit $((F > 0))\n' && bad "another script's variable passes" || ok "another script's variable fails"
check '. lib.sh\nP=0 F=0\nfinish() { echo "TOTAL t: $P passed, $F failed"; }\ntrap finish EXIT\necho work\nexit $((F > 0))\n' && ok "a TOTAL line in an exit trap with the exit at the end passes" || bad "a TOTAL line in an exit trap fails"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\necho after\n' && bad "a step after the TOTAL line as the end passes" || ok "a step after the TOTAL line as the end fails"
check '[ -x /x ] || { echo "TOTAL t: 0 passed, 0 failed"; exit 0; }\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && ok "a skip with 0 failed and exit 0 passes" || bad "a skip with 0 failed and exit 0 fails"
check '[ -x /x ] || { echo "TOTAL t: 0 passed, 1 failed"; exit 0; }\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && bad "1 failed with exit 0 passes" || ok "1 failed with exit 0 fails"
check '[ -x /x ] || { echo "TOTAL t: 0 passed, 1 failed"; exit 1; }\nP=0 F=0\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && ok "1 failed with exit 1 passes" || bad "1 failed with exit 1 fails"
check 'here=$(pwd)\necho "$out" | grep -E "^FAIL|^TOTAL|^SKIP"\nexit $bad\n' && ok "a script that only reads TOTAL lines (run-all.sh) passes" || bad "a script that only reads TOTAL lines fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\necho work\nend\n' && ok "ending on a call of a function that prints the TOTAL line and exits on the count passes" || bad "ending on a call of a function that prints the TOTAL line and exits on the count fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; }\necho work\nend\n' && bad "ending on a call of a function without the exit passes" || ok "ending on a call of a function without the exit fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; exit $((P > 0)); }\necho work\nend\n' && bad "a function that exits on the passed count passes" || ok "a function that exits on the passed count fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\nend\necho after\n' && bad "a step after the call of the function as the end passes" || ok "a step after the call of the function as the end fails"
check '. lib.sh\nP=0 F=0\necho work\necho "TOTAL t: $P passed, $F failed"; exit $((F > 0))\n' && ok "the TOTAL line and the exit on one last line pass" || bad "the TOTAL line and the exit on one last line fail"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: ${P} passed, ${F} failed"\nexit $((F > 0))\n' && bad "a TOTAL line with \${F} passes" || ok "a TOTAL line with \${F} fails"
check '. lib.sh\nP1=0 F1=0\necho "TOTAL t: $P1 passed, $F1 failed"\nexit $((F1 > 0))\n' && bad "a TOTAL line with a digit in the variable passes" || ok "a TOTAL line with a digit in the variable fails"
check '. lib.sh\nP=0 F=0\nprintf "TOTAL t: %%s passed, %%s failed\\n" $P $F\nexit $((F > 0))\n' && bad "a TOTAL line printed by printf passes" || ok "a TOTAL line printed by printf fails"
check ". lib.sh\nP=0 F=0\necho 'TOTAL t: 0 passed, 0 failed'\nexit 0\n" && bad "a TOTAL line in single quotes passes" || ok "a TOTAL line in single quotes fails"
check '. lib.sh\nP=0 F=0\necho "TOTAL t: $P passed, $F failed (of 9)"\nexit $((F > 0))\n' && bad "a TOTAL line with text after failed passes" || ok "a TOTAL line with text after failed fails"
check '. lib.sh\nP=0 F=0\n( [ -d /x ] && echo "PASS d" || echo "FAIL d" )\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && bad "a FAIL line printed without counting passes" || ok "a FAIL line printed without counting fails"
check '. lib.sh\nP=0 F=0\n[ -d /x ] || { echo "FAIL d: none"; exit 1; }\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && ok "a FAIL line followed by a non-zero exit passes" || bad "a FAIL line followed by a non-zero exit fails"
check '. lib.sh\nP=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1"; }\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' && ok "the counting functions pass" || bad "the counting functions fail"
check '. lib.sh\n( [ -d /x ] && echo "PASS d" || echo "FAIL d" )\n' && ok "a FAIL line in a script without a TOTAL line is not read" || bad "a FAIL line in a script without a TOTAL line fails"
rm -rf "$d/empty"; mkdir -p "$d/empty"
bash tools/check-e2e-exit.sh "$d/empty" > /dev/null && bad "a folder with no .sh passes" || ok "a folder with no .sh fails"
check '. lib.sh\nP=0 F=0\necho work\necho "TOTAL t: $P passed, $F failed"; exit 0\n' && bad "the TOTAL line followed by ; exit 0 as the last line passes" || ok "the TOTAL line followed by ; exit 0 as the last line fails"
check '. lib.sh\nP=0 F=0\nfinish() { echo "TOTAL t: $P passed, $F failed"; exit 0; }\necho work\nfinish\n' && bad "ending on a function that prints the TOTAL line and runs exit 0 passes" || ok "ending on a function that prints the TOTAL line and runs exit 0 fails"
check '. lib.sh\nP=0 F=0\nfinish() { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\necho work\nother\n' && bad "ending on a call of another function passes" || ok "ending on a call of another function fails"
check '. lib.sh\nP=0 F=0\necho work\necho "TOTAL t: $P passed, $F failed"; exit $((P > 0))\n' && bad "the one-line ending on the passed count passes" || ok "the one-line ending on the passed count fails"
check '. lib.sh\nP=0 F=0\nend() {\n  echo "TOTAL t: $P passed, $F failed"; exit $((F > 0))\n}\necho work\nend\n' && bad "ending on a call of a function written over several lines passes" || ok "ending on a call of a function written over several lines fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\nend() { echo "TOTAL t: $P passed, $F failed"; }\necho work\nend\n' && bad "ending on a call of a function defined twice passes" || ok "ending on a call of a function defined twice fails"
check '. lib.sh\nP=0 F=0\nend() { echo "TOTAL t: $P passed, $F failed"; exit 0; exit $((F > 0)); }\necho work\nend\n' && bad "a function with exit 0 before the exit on the count passes" || ok "a function with exit 0 before the exit on the count fails"
check '. lib.sh\nP=0 F=0\necho work\n[ -d /x ] && { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\n' && bad "a TOTAL line and exit only inside a condition passes" || ok "a TOTAL line and exit only inside a condition fails"
check '. lib.sh\nP=0 F=0\necho work\nfunction end { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\n' && bad "a last line that only defines function end passes" || ok "a last line that only defines function end fails"
check '. lib.sh\nP=0 F=0\necho work\nend () { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\n' && bad "a last line that only defines end () passes" || ok "a last line that only defines end () fails"
check '. lib.sh\nP=0 F=0\necho work\nend() { echo "TOTAL t: $P passed, $F failed"; exit $((F > 0)); }\n' && bad "a last line that only defines end() passes" || ok "a last line that only defines end() fails"
bash tools/check-e2e-exit.sh > /dev/null && ok "the repository's scripts pass" || bad "the repository's scripts fail"
kept() {
  local b=$d/base-$1; rm -rf "$b"; mkdir -p "$b"
  printf '. scripts/test-guard.sh\nhaetty_guard_init HAETTY_TEST_TMP || exit 3\nP=1 F=%s\necho "TOTAL t: $P passed, $F failed"\nexit $((F > 0))\n' "$1" > "$d/run.sh"
  env -u HAETTY_RUN HAETTY_TEST_TMP="$b" bash "$d/run.sh" > /dev/null 2>&1
  find "$b" -mindepth 1 -maxdepth 1 -type d -name 'haetty-run.*' | grep -c .
}
[ "$(kept 1)" = 1 ] && ok "a run with a failure keeps its run folder" || bad "a run with a failure keeps no run folder"
[ "$(kept 0)" = 0 ] && ok "a run without a failure removes its run folder" || bad "a run without a failure leaves its run folder"
echo "TOTAL check-e2e-exit: $P passed, $F failed"
exit $((F > 0))
