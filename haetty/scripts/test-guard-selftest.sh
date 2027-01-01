#!/usr/bin/env bash
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-/tmp/haetty-test}
unset HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_SOCKET
. "$(dirname "$0")/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
B=$HAETTY_RUN/base; haetty_guard $B; mkdir -p $B
sleep 300 & LIVE=$!
dead=$(sh -c 'echo $$'); while [ -d /proc/$dead ] || kill -0 $dead 2>/dev/null; do dead=$((dead + 7919)); done
ago() {
  local h=$1; shift
  if [ "$(uname -s)" = Darwin ]; then touch -t "$(date -v-"${h}"H +%Y%m%d%H%M)" "$@"; else touch -d "$h hours ago" "$@"; fi
}
mkdir -p $B/haetty-run.old $B/haetty-run.fresh $B/haetty-run.busy $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1 $B/haetty-test-$dead-2
echo $LIVE > $B/haetty-run.busy/.owner; echo $dead > $B/haetty-run.old/.owner
mkdir $B/haetty-run.old/ro && chmod a-w $B/haetty-run.old/ro
ago 30 $B/haetty-run.old $B/haetty-run.busy
ago 2 $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1
haetty_sweep $B 2>$HAETTY_RUN/sweep.err; rc=$?
left=$(cd $B && command ls | sed "s/-$dead-/-DEAD-/; s/-$LIVE-/-LIVE-/" | sort | paste -sd' ' -)
[ $rc = 0 ] && [ "$left" = "haetty-run.busy haetty-run.fresh haetty-test-DEAD-2 haetty-test-LIVE-1" ] \
  && ok "sweep: an old kept run (a read-only folder inside) and an ended test process's folder go; a live owner's and fresh ones stay" \
  || bad "sweep" "rc $rc, left: $left"
grep -q 'removed 2 old test folder' $HAETTY_RUN/sweep.err && ok "sweep says how many it removed" || bad "sweep message" "$(cat $HAETTY_RUN/sweep.err)"
if [ "$(uname -s)" = Darwin ]; then
  N=$HAETTY_RUN/no-ps; mkdir -p $N/bin $N/base/haetty-run.ended $N/base/haetty-run.nobody $N/base/haetty-test-$dead-1
  printf '#!/bin/sh\nexit 1\n' > $N/bin/ps; chmod +x $N/bin/ps; echo $dead > $N/base/haetty-run.ended/.owner
  ago 30 $N/base/haetty-*
  PATH=$N/bin:$PATH haetty_sweep $N/base 2>/dev/null; left=$(cd $N/base && command ls | paste -sd' ' -)
  [ "$left" = "haetty-run.ended haetty-test-$dead-1" ] && ok "sweep: no owner's folder goes when ps cannot be asked" || bad "sweep without ps" "left: $left"
  haetty_sweep $N/base 2>/dev/null; left=$(command ls $N/base)
  [ -z "$left" ] && ok "sweep: the same folders go once ps answers" || bad "sweep with ps again" "left: $left"
fi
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
echo "TOTAL guard-selftest: $P passed, $F failed"
[ $F = 0 ]
