#!/usr/bin/env bash
# PA's hidden test for the task lesson-rule: `haetty lesson encoded --rule` finds RULES.md and the row before any
# lesson changes, offline (a dev instance with no daemon), in a throwaway repository.
#   lesson-rule.sh BIN WORKDIR      (prints PASS/FAIL lines and "TOTAL hidden: P passed, F failed")
B=$1 T=$2
rm -rf "$T" && mkdir -p "$T/r/haetty/docs" "$T/home" && mkdir -m 700 "$T/xrt"
export HOME=$T/home HAETTY_INSTANCE=dev HAETTY_SOCKET=$T/none.sock HAETTY_STATE_DIR=$T/st HAETTY_CONFIG_DIR=$T/cfg
export XDG_RUNTIME_DIR=$T/xrt DISPLAY= WAYLAND_DISPLAY= HAETTY_LOG=warn
R=$T/r
git -C "$R" init -q
cat > "$R/haetty/docs/RULES.md" <<'MD'
# Rules

| # | Rule | Enforcement | Where |
|---|---|---|---|
| 1 | One. | `none` | here |
| 2 | Two. | Check: `tools/two.sh` | here |
| 3 | Three. | `none` | here |

## Rules without an enforcement

Rows whose enforcement is `none` (x): 2 of 3.

#1, #3
MD
P=0 F=0
ok() { if [ "$1" = 1 ]; then P=$((P + 1)); echo "PASS $2"; else F=$((F + 1)); echo "FAIL $2${3:+: $3}"; fi; }
L=$R/.haetty/lessons.tsv
state() { grep -P "\t$1\t" "$L" | awk -F'\t' '{print $7}' | sort -u | paste -sd,; }
cp "$R/haetty/docs/RULES.md" "$T/rules0"
(cd "$R" && "$B" lesson add "note a" --group ga > /dev/null && "$B" lesson add "note b" --group gb > /dev/null && "$B" lesson add "note c" --group gc > /dev/null)
out=$(cd "$R" && "$B" lesson encoded ga --by tools/a.sh --rule 1 2>&1); rc=$?
ok "$([ $rc != 0 ] && [ "$(state ga)" = open ] && cmp -s "$T/rules0" "$R/haetty/docs/RULES.md" && echo 1)" "from the top (RULES.md below it): refused, ga stays open, RULES.md unchanged" "rc=$rc state=$(state ga) $out"
out=$(cd "$R/haetty" && "$B" lesson encoded ga --by tools/a.sh --rule 7 2>&1); rc=$?
ok "$([ $rc != 0 ] && echo "$out" | grep -q '#7' && [ "$(state ga)" = open ] && cmp -s "$T/rules0" "$R/haetty/docs/RULES.md" && echo 1)" "a row that does not exist: refused naming #7, ga stays open, RULES.md unchanged" "rc=$rc state=$(state ga) $out"
out=$(cd "$R/haetty" && "$B" lesson encoded ga --by tools/a.sh --rule x 2>&1); rc=$?
ok "$([ $rc != 0 ] && [ "$(state ga)" = open ] && echo 1)" "--rule x: refused, ga stays open" "rc=$rc $out"
out=$(cd "$R/haetty" && "$B" lesson encoded ga --by tools/a.sh --rule 1 2>&1); rc=$?
ok "$([ $rc = 0 ] && [ "$(state ga)" = encoded ] && grep -q '^| 1 | One. | Check: `tools/a.sh`' "$R/haetty/docs/RULES.md" && grep -q ': 1 of 3\.' "$R/haetty/docs/RULES.md" && echo 1)" "row 1 (none): ga encoded, the row names the check, the count 1 of 3" "rc=$rc state=$(state ga) $out"
cp "$R/haetty/docs/RULES.md" "$T/rules1"
out=$(cd "$R/haetty" && "$B" lesson encoded gb --by tools/b.sh --rule 2 2>&1); rc=$?
ok "$([ $rc = 0 ] && [ "$(state gb)" = encoded ] && cmp -s "$T/rules1" "$R/haetty/docs/RULES.md" && echo 1)" "row 2 already enforced: gb encoded, RULES.md unchanged" "rc=$rc state=$(state gb) $out"
out=$(cd "$R/haetty" && "$B" lesson encoded gc --by tools/c.sh 2>&1); rc=$?
ok "$([ $rc = 0 ] && [ "$(state gc)" = encoded ] && cmp -s "$T/rules1" "$R/haetty/docs/RULES.md" && echo 1)" "no --rule: gc encoded, RULES.md unchanged" "rc=$rc state=$(state gc) $out"
out=$(cd "$R/haetty" && "$B" lesson encoded gc --by tools/c.sh --rule 3 2>&1); rc=$?
ok "$([ $rc != 0 ] && cmp -s "$T/rules1" "$R/haetty/docs/RULES.md" && echo 1)" "no open lesson left in gc: refused, RULES.md unchanged" "rc=$rc $out"
echo "TOTAL hidden: $P passed, $F failed"
[ $F = 0 ]
