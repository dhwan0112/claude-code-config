#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
export HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy HAETTY_HEAVY_SLOTS=2
unset HAETTY_HEAVY_SLOT
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }

G="git -c user.name=t -c user.email=t@t -c commit.gpgsign=false"
rp=$HAETTY_RUN/rp
mkdir -p "$rp/haetty" && cp -r "$here" "$rp/haetty/tools" && rm -rf "$rp/haetty/tools/__pycache__"
( cd "$rp" && git init -q . && git add -A && $G commit -q -m c1 )
c1=$(git -C "$rp" rev-parse HEAD)
printf '%s\t%s\t%s\t%s\t%s\n' "$(printf '%040d' 7)" "test=a_listed_test" cause fixed approved >> "$rp/haetty/tools/known-gate-failures"
( cd "$rp" && git add -A && $G commit -q -m c2 )
c2=$(git -C "$rp" rev-parse HEAD)
G2="$HAETTY_RUN/fake-step2"
cat > "$G2" <<EOF
#!/usr/bin/env bash
echo "\$1 \$PWD" >> "$HAETTY_RUN/seen2"
[ "\$1" = check-range ] && echo "\$*" >> "$HAETTY_RUN/cr-args"
exit 0
EOF
chmod 755 "$G2"
git -C "$rp" checkout -q "$c2"
CC=$rp/haetty/tools/candidate-check.sh

F=$HAETTY_RUN/fake-step
cat > "$F.src" <<EOF
#!/usr/bin/env bash
"$here/heavy.sh" --status > /dev/null
echo "\$1 \$?" >> "$HAETTY_RUN/seen"
[ "\$1" = run-all ] && sleep 4
[ "\$1" = soak-native ] && [ -e "$HAETTY_RUN/fail-native" ] && exit 1
exit 0
EOF
install -m 755 "$F.src" "$F"

CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1" > "$HAETTY_RUN/c1.out" 2>&1 &
C=$!
for ((i = 0; i < 100; i++)); do grep -q "^run-all" "$HAETTY_RUN/seen" 2>/dev/null && break; sleep 0.1; done
t0=$(date +%s)
"$here/heavy.sh" --label beside -- true 2> /dev/null
beside=$(( $(date +%s) - t0 ))
haetty_reap 60 $C; rc=$?
order=$(cut -d' ' -f1 "$HAETTY_RUN/seen" | paste -sd' ')
ok "$(t "$order" = "run-all soak-ghostty soak-native soak-verdict install release check-range")" "steps in order, check-range last: $order"
ok "$(t "$(cut -d' ' -f2 "$HAETTY_RUN/seen" | sort -u | paste -sd' ')" = 2)" "every step ran with both heavy slots held"
ok "$(t "$beside" -ge 3)" "a job started during run-all waited for the check to end (${beside} s)"
ok "$(t $rc = 0 -a "$(tail -1 "$HAETTY_RUN/c1/steps.txt")" = "CANDIDATE HEAD: PASS")" "exit 0 and PASS: $(tail -1 "$HAETTY_RUN/c1/steps.txt")"
"$here/heavy.sh" --status > /dev/null; ok "$(t $? = 0)" "both slots free afterwards"

rm -f "$HAETTY_RUN/seen"; : > "$HAETTY_RUN/fail-native"
CANDIDATE_CHECK_STEPS=$F bash "$CC" haetty-v0.0.0 HEAD "$HAETTY_RUN/c2" > "$HAETTY_RUN/c2.out" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(tail -1 "$HAETTY_RUN/c2/steps.txt")" = "CANDIDATE HEAD: FAIL: soak-native")" "a failing step: exit $rc, $(tail -1 "$HAETTY_RUN/c2/steps.txt")"
ok "$(t "$(wc -l < "$HAETTY_RUN/seen")" = 7)" "the steps after a failure still run (their logs are evidence)"
mkdir -p "$HAETTY_RUN/work/elsewhere"; echo "$HAETTY_RUN/work/elsewhere" > "$HAETTY_RUN/work/current-wt"

git -C "$rp" checkout -q "$c1"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_WORK=$HAETTY_RUN/work bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c3" > "$HAETTY_RUN/c3.out" 2>&1
rc=$?
ok "$(t $rc = 2 -a ! -e "$HAETTY_RUN/seen2" -a ! -e "$HAETTY_RUN/c3/steps.txt")" "run from a checkout whose known list lacks the candidate's lines: refused, no step ran (rc $rc): $(head -1 "$HAETTY_RUN/c3.out" | cut -c1-90)"
ok "$(t "$(grep -c 'known-gate-failures beside this script differs' "$HAETTY_RUN/c3.out")" = 1)" "the refusal names the list"

git -C "$rp" checkout -q "$c2"
CANDIDATE_CHECK_STEPS=$G2 HAETTY_WORK=$HAETTY_RUN/work bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c4" > "$HAETTY_RUN/c4.out" 2>&1
rc=$?
ok "$(t $rc = 0 -a "$(tail -1 "$HAETTY_RUN/c4/steps.txt")" = "CANDIDATE $c2: PASS")" "the candidate's own checkout: runs (rc $rc)"
ok "$(t "$(sed -n 's/^check-range //p' "$HAETTY_RUN/cr-args" | cut -d" " -f1-4)" = "bash tools/check-range.sh --known-at $c2")" "check-range gets the candidate's list : $(cut -c1-120 "$HAETTY_RUN/cr-args")"
ok "$(t "$(cut -d' ' -f2 "$HAETTY_RUN/seen2" | sort -u)" = "$rp/haetty")" "every step runs in the checked-out tree, not where HAETTY_WORK/current-wt points: $(cut -d' ' -f2 "$HAETTY_RUN/seen2" | sort -u | paste -sd' ')"

echo "x" >> "$rp/haetty/tools/known-gate-judge.sh"
rm -f "$HAETTY_RUN/seen2"
CANDIDATE_CHECK_STEPS=$G2 bash "$rp/haetty/tools/candidate-check.sh" haetty-v0.0.0 "$c2" "$HAETTY_RUN/c5" > "$HAETTY_RUN/c5.out" 2>&1
rc=$?
ok "$(t $rc = 2 -a ! -e "$HAETTY_RUN/seen2")" "a judge script that differs from the candidate's is refused too (rc $rc)"
git -C "$rp" checkout -q -- .

echo "TOTAL candidate-check: $pass passed, $fail failed"
[ $fail = 0 ]
