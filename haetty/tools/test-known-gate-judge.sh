#!/usr/bin/env bash
# Self-test of tools/known-gate-judge.sh: a line naming one test covers that test's failure only; another failing
# test, a build error or a missing result, and every other step stay uncovered; a plain step covers as before.
#   tools/test-known-gate-judge.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/known-gate-judge.sh"
pass=0 fail=0
is() { if [ "$(known_unlisted "$2" "$3" "$4" "$5" | xargs)" = "$1" ]; then pass=$((pass + 1)); echo "PASS $6"; else fail=$((fail + 1)); echo "FAIL $6: got '$(known_unlisted "$2" "$3" "$4" "$5" | xargs)'"; fi; }
H=health_counts_the_hourly_line_and_the_idle_exit
R=friction_reaches_the_event_log
is "" "test" "test" "anything" 0 "a plain test step covers any test failure"
is "" "test=$H" "test" "$H" 0 "a named test covers its own failure"
is "" "test=$H,test=$R" "test" "$H
$R" 0 "two named tests cover both failing"
is "test" "test=$H" "test" "$H
other_test" 0 "another failing test is not covered"
is "test" "test=$H" "test" "other_test" 0 "a different test is not covered"
is "test" "test=$H" "test" "$H" 1 "a build error or no result is not covered"
is "test" "test=$H" "test" "" 0 "a failure without a test name is not covered"
is "fmt" "test=$H" "fmt test" "$H" 0 "another step is not covered by a named test"
is "" "fmt,test=$H" "fmt test" "$H" 0 "a step and a named test together"
is "test" "test=x$H" "test" "$H" 0 "the name must match whole"
is "test" "" "test" "$H" 0 "an unlisted commit"
echo "TOTAL known-gate-judge: $pass passed, $fail failed"
exit $((fail > 0))
