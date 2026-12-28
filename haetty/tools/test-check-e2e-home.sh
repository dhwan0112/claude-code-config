#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
. scripts/test-guard.sh
haetty_guard_init HAETTY_TEST_TMP || exit 3
d=$HAETTY_RUN/e2e-home; mkdir -p "$d"
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1"; }
printf '. lib.sh\n"$BIN" --cols 80\n' > "$d/plain.sh"
bash tools/check-e2e-home.sh "$d" > /dev/null && bad "a script running \$BIN with the real HOME passes" || ok "a script running \$BIN with the real HOME fails"
printf '. lib.sh\nhaetty_claude_isolated\nexport HAETTY_CONFIG_DIR=$W/cfg\n"$BIN" --cols 80\n' > "$d/plain.sh"
bash tools/check-e2e-home.sh "$d" > /dev/null && ok "haetty_claude_isolated and HAETTY_CONFIG_DIR= pass" || bad "haetty_claude_isolated and HAETTY_CONFIG_DIR= fail"
printf '. lib.sh\nhaetty_claude_isolated\n"$BIN" --cols 80\n' > "$d/plain.sh"
out=$(bash tools/check-e2e-home.sh "$d") && bad "haetty_claude_isolated without a config folder passes" || { echo "$out" | grep -q 'no HAETTY_CONFIG_DIR' && ok "haetty_claude_isolated without a config folder fails and names HAETTY_CONFIG_DIR" || bad "the config failure is not named: $out"; }
printf '. lib.sh\nexport CLAUDE_CONFIG_DIR=$W/claude HAETTY_CONFIG_DIR=$W/cfg\n"$HL" --x\n' > "$d/plain.sh"
bash tools/check-e2e-home.sh "$d" > /dev/null && ok "both folders on one export line pass, \$HL counted as haetty" || bad "both folders on one export line fail"
printf '. lib.sh\nexport HOME=$W/home\n"$BIN" --cols 80\n' > "$d/plain.sh"
bash tools/check-e2e-home.sh "$d" > /dev/null && ok "HOME= passes" || bad "HOME= fails"
printf '. lib.sh\necho no haetty here\n' > "$d/plain.sh"
bash tools/check-e2e-home.sh "$d" > /dev/null && ok "a script without haetty passes" || bad "a script without haetty fails"
bash tools/check-e2e-home.sh > /dev/null && ok "the repository's scripts pass" || bad "the repository's scripts fail"
echo "TOTAL check-e2e-home: $P passed, $F failed"
exit $((F > 0))
