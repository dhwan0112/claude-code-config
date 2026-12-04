#!/usr/bin/env bash
# Self-test of tools/candidate-check.sh with fake steps and private heavy slots: the steps run in their order with
# check-range last, every step runs while all heavy slots are held (nothing else can run beside run-all), a job
# started during the check waits until it has ended, a failing step makes the result FAIL, and the slots are free
# afterwards.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-candidate-check.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
export HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy HAETTY_HEAVY_SLOTS=2
unset HAETTY_HEAVY_SLOT
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }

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

CANDIDATE_CHECK_STEPS=$F bash "$here/candidate-check.sh" haetty-v0.0.0 HEAD "$HAETTY_RUN/c1" > "$HAETTY_RUN/c1.out" 2>&1 &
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
CANDIDATE_CHECK_STEPS=$F bash "$here/candidate-check.sh" haetty-v0.0.0 HEAD "$HAETTY_RUN/c2" > "$HAETTY_RUN/c2.out" 2>&1
rc=$?
ok "$(t $rc = 1 -a "$(tail -1 "$HAETTY_RUN/c2/steps.txt")" = "CANDIDATE HEAD: FAIL: soak-native")" "a failing step: exit $rc, $(tail -1 "$HAETTY_RUN/c2/steps.txt")"
ok "$(t "$(wc -l < "$HAETTY_RUN/seen")" = 7)" "the steps after a failure still run (their logs are evidence)"

echo "TOTAL candidate-check: $pass passed, $fail failed"
[ $fail = 0 ]
