#!/usr/bin/env bash
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-/tmp/haetty-test}
unset HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_SOCKET
. "$(dirname "$0")/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
B=$HAETTY_RUN/base; haetty_guard $B; mkdir -p $B
sleep 300 & LIVE=$!
dead=$(sh -c 'echo $$'); while [ -d /proc/$dead ]; do dead=$((dead + 7919)); done
mkdir -p $B/haetty-run.old $B/haetty-run.fresh $B/haetty-run.busy $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1 $B/haetty-test-$dead-2
echo $LIVE > $B/haetty-run.busy/.owner; echo $dead > $B/haetty-run.old/.owner
mkdir $B/haetty-run.old/ro && chmod a-w $B/haetty-run.old/ro
touch -d '30 hours ago' $B/haetty-run.old $B/haetty-run.busy
touch -d '2 hours ago' $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1
haetty_sweep $B 2>$HAETTY_RUN/sweep.err; rc=$?
left=$(cd $B && /usr/bin/ls | sed "s/-$dead-/-DEAD-/; s/-$LIVE-/-LIVE-/" | sort | paste -sd' ')
[ $rc = 0 ] && [ "$left" = "haetty-run.busy haetty-run.fresh haetty-test-DEAD-2 haetty-test-LIVE-1" ] \
  && ok "sweep: an old kept run (a read-only folder inside) and an ended test process's folder go; a live owner's and fresh ones stay" \
  || bad "sweep" "rc $rc, left: $left"
grep -q 'removed 2 old test folder' $HAETTY_RUN/sweep.err && ok "sweep says how many it removed" || bad "sweep message" "$(cat $HAETTY_RUN/sweep.err)"
head -c 2000000 /dev/zero > $B/haetty-run.fresh/big
HAETTY_TEST_TMP_MAX_MB=1 haetty_sweep $B 2>$HAETTY_RUN/full.err; rc=$?
[ $rc = 1 ] && grep -q 'limit 1 MB' $HAETTY_RUN/full.err && ok "a base over HAETTY_TEST_TMP_MAX_MB refuses the start" || bad "limit" "rc $rc $(cat $HAETTY_RUN/full.err)"
L=$HAETTY_RUN/links; mkdir -p $L/sub; head -c 1500000 /dev/zero > $L/one
ln $L/one $L/two; ln $L/one $L/sub/three; ln $L/one $L/sub/four
HAETTY_TEST_TMP_MAX_MB=3 haetty_sweep $L 2>$HAETTY_RUN/links.err; rc=$?
[ $rc = 0 ] && ok "a file with several hard links counts once (1.5 MB under a 3 MB limit)" || bad "hard links" "rc $rc $(cat $HAETTY_RUN/links.err)"
head -c 1500000 /dev/zero > $L/sub/copy
HAETTY_TEST_TMP_MAX_MB=3 haetty_sweep $L 2>$HAETTY_RUN/copy.err; rc=$?
[ $rc = 1 ] && grep -q 'limit 3 MB' $HAETTY_RUN/copy.err && ok "a copy of the same bytes counts again (3 MB at the 3 MB limit)" || bad "copy" "rc $rc $(cat $HAETTY_RUN/copy.err)"
t0=$(date +%s); haetty_reap 1 $LIVE 2>$HAETTY_RUN/reap.err; rc=$?; el=$(( $(date +%s) - t0 ))
[ $rc = 137 ] && [ $el -le 3 ] && ok "reap: a process past its limit is killed (${el} s, exit $rc)" || bad "reap limit" "rc $rc after $el s"
(exit 5) & Q=$!; sleep 0.3; haetty_reap 5 $Q; rc=$?
[ $rc = 5 ] && ok "reap: an ended process's exit code" || bad "reap code" "$rc"
Z=$B/tools; mkdir -p $Z; printf '#!/bin/sh\necho fake-claude\n' > $Z/claude; printf '#!/bin/sh\necho zig-ok\n' > $Z/zig; chmod +x $Z/claude $Z/zig
out=$( (HAETTY_RUN=$HAETTY_RUN/other; mkdir -p $HAETTY_RUN; PATH=$Z:/usr/bin:/bin; haetty_guard_claude; echo "claude=$(command -v claude || echo none) zig=$(zig)") 2>&1)
[ "$out" = "claude=none zig=zig-ok" ] && ok "guard_claude: the folder holding a claude is dropped, its zig stays reachable" || bad "zig" "$out"
start() { (unset HAETTY_RUN; HAETTY_TEST_TMP=$1; haetty_guard_init HAETTY_TEST_TMP && echo "started") 2>&1; }
if command -v cygpath >/dev/null 2>&1; then
  for b in "$SYSTEMDRIVE/Users/haetty-refused" "$(cygpath -u "$PUBLIC")/haetty-refused" "$(cygpath -w "$PUBLIC" | tr a-z A-Z)\\haetty-refused"; do
    out=$(start "$b"); rc=$?
    [ $rc = 3 ] && grep -q 'Windows Search' <<< "$out" && [ ! -e "$b" ] && ok "a base Windows Search indexes is refused and not made: ${b//\\//}" || bad "indexed base $b" "rc $rc $out"
  done
  for b in "//?/$SYSTEMDRIVE/Users/haetty-refused" "//./$SYSTEMDRIVE/Users/haetty-refused" "//./$(cygpath -m "$HAETTY_REAL_HOME")/haetty-refused"; do
    out=$( (HAETTY_TEST_TMP=$b; mkdir() { echo "mkdir $*"; return 1; }; unset HAETTY_RUN; haetty_guard_init HAETTY_TEST_TMP) 2>&1); rc=$?
    [ $rc = 3 ] && grep -q '(inside)' <<< "$out" && ok "a device prefix hides no folder: $b" || bad "device prefix $b" "rc $rc $out"
  done
  out=$(PUBLIC=$HAETTY_RUN/public start "$HAETTY_RUN/public/t"); rc=$?
  [ $rc = 3 ] && ok "a public folder somewhere else is refused too" || bad "public folder elsewhere" "rc $rc $out"
else
  out=$(SYSTEMDRIVE=$HAETTY_RUN PUBLIC=$HAETTY_RUN/Users start "$HAETTY_RUN/Users/t"); rc=$?
  [ $rc = 0 ] && [ "$out" = started ] && ok "off Windows no folder counts as indexed" || bad "indexed off Windows" "rc $rc $out"
fi
out=$(start "$HAETTY_RUN/elsewhere"); rc=$?
[ $rc = 0 ] && [ "$out" = started ] && ok "a base elsewhere is taken" || bad "a base elsewhere" "rc $rc $out"
echo "TOTAL guard-selftest: $P passed, $F failed"
[ $F = 0 ]
