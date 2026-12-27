#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
H=$here/heavy.sh
export HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy HAETTY_HEAVY_SLOTS=2
unset HAETTY_HEAVY_SLOT
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
t() { [ "$@" ] && echo 1 || echo 0; }
waited() { grep -P "\tstart\t.*\t$1\$" "$HAETTY_HEAVY_DIR/heavy.log" | tail -1 | grep -oE 'waited [0-9]+' | grep -oE '[0-9]+'; }

"$H" --label one -- sleep 12 & A=$!
"$H" --label two -- sleep 12 & B=$!
sleep 1.5
"$H" --status > /dev/null; ok "$(t $? = 2)" "status: 2 slots in use while two jobs run"
t0=$(date +%s)
"$H" --label three -- true 2> "$HAETTY_RUN/three.err"
el=$(( $(date +%s) - t0 ))
w=$(waited three)
ok "$(t "$el" -ge 8)" "third job started only after a slot was free (${el} s later)"
ok "$(t "${w:-0}" -ge 8)" "log: third job waited ${w:-?} s"
c=$(grep -c 'all 2 slots in use' "$HAETTY_RUN/three.err")
ok "$(t "$c" = 1)" "third job said it was waiting: $(head -1 "$HAETTY_RUN/three.err" | cut -c1-90)"
ok "$(t "$(waited one)" -le 1 -a "$(waited two)" -le 1)" "first two jobs did not wait"
haetty_reap 60 $A $B

n0=$(grep -c $'\tstart\t' "$HAETTY_HEAVY_DIR/heavy.log")
out=$("$H" --label outer -- bash -c "\"$H\" --label inner -- bash -c 'echo slot=\$HAETTY_HEAVY_SLOT'")
n1=$(grep -c $'\tstart\t' "$HAETTY_HEAVY_DIR/heavy.log")
ok "$(t "$n1" = $((n0 + 1)) -a "${out#slot=}" != "")" "nested call ran inside the outer slot ($out, $((n1 - n0)) slot taken)"

"$H" --label leaver -- bash -c "sleep 30 > /dev/null 2>&1 & echo \$! > '$HAETTY_RUN/leaver.pid'"
"$H" --status > /dev/null; ok "$(t $? = 0)" "a job's leftover child holds no slot"
kill "$(cat "$HAETTY_RUN/leaver.pid")" 2> /dev/null

"$H" --label killed -- sleep 60 & K=$!
sleep 1; "$H" --status > /dev/null; ok "$(t $? = 1)" "status: 1 slot in use"
C=$(pgrep -P $K)
kill -9 $K; sleep 0.5
"$H" --status > /dev/null; ok "$(t $? = 0)" "slot free right after its heavy.sh was killed"
[ -n "$C" ] && kill $C 2> /dev/null

exec 7> >("$H" --hold holder > "$HAETTY_RUN/hold.out")
sleep 1; "$H" --status > /dev/null; ok "$(t $? = 1)" "hold: slot in use ($(cat "$HAETTY_RUN/hold.out"))"
exec 7>&-; sleep 1
"$H" --status > /dev/null; ok "$(t $? = 0)" "hold: slot free once stdin closed"

started() { grep -cP "\tstart\t.*\t$1\$" "$HAETTY_HEAVY_DIR/heavy.log"; }
until_started() { local n=0; until [ "$(started "$1")" -ge 1 ] || [ $n -ge 100 ]; do sleep 0.1; n=$((n + 1)); done; }
exec 5> >("$H" --hold h1 > /dev/null); exec 6> >(exec 5>&-; "$H" --hold h2 > /dev/null)
sleep 1
"$H" --label older -- sleep 3 2> /dev/null 5>&- 6>&- & O=$!
sleep 1.2
"$H" --label younger -- sleep 3 2> /dev/null 5>&- 6>&- & Y=$!
sleep 1.2
st=$("$H" --status)
printf '%s\n' "$st" | grep -q '^  1\. older (pid' && printf '%s\n' "$st" | grep -q '^  2\. younger (pid'
ok "$(t $? = 0)" "status lists the waiters in arrival order: $(printf '%s\n' "$st" | grep -E '^  [0-9]\.' | sed -E 's/ \(pid [0-9]+,/ (/' | tr '\n' ';')"
exec 5>&-
until_started older; sleep 1.5
ok "$(t "$(started older)" = 1 -a "$(started younger)" = 0)" "one slot freed with two waiting: the older one got it, the younger still waits"
exec 6>&-
haetty_reap 30 $O $Y
ok "$(t "$(started younger)" = 1)" "the younger one ran once the next slot was free"

exec 5> >("$H" --hold h3 > /dev/null); exec 6> >(exec 5>&-; "$H" --hold h4 > /dev/null)
sleep 1
"$H" --label plain -- sleep 3 2> /dev/null 5>&- 6>&- & N=$!
sleep 1.2
HAETTY_HEAVY_FIRST=1 "$H" --label urgent -- sleep 3 2> /dev/null 5>&- 6>&- & F=$!
sleep 1.2
"$H" --status | grep -q 'urgent (pid [0-9]*, waiting [0-9]* s, first in line)'; ok "$(t $? = 0)" "status marks the job that is first in line"
exec 5>&-
until_started urgent; sleep 1.5
ok "$(t "$(started urgent)" = 1 -a "$(started plain)" = 0)" "HAETTY_HEAVY_FIRST goes ahead of a job that waited longer"
exec 6>&-
haetty_reap 30 $N $F

bash -c 'exit 0' & D=$!; wait $D
mkdir -p "$HAETTY_HEAVY_DIR/queue"; echo ghost > "$HAETTY_HEAVY_DIR/queue/a-1000000000000000000-$D"
"$H" --label after-ghost -- true
ok "$(t "$(waited after-ghost)" -le 1 -a ! -e "$HAETTY_HEAVY_DIR/queue/a-1000000000000000000-$D")" "a dead waiter's ticket is skipped and removed (waited $(waited after-ghost) s)"

exec 5> >("$H" --hold h5 > /dev/null); exec 6> >(exec 5>&-; "$H" --hold h6 > /dev/null)
sleep 1
bash -c 'd=$1; while :; do for i in 1 2; do exec 9>> "$d/slot$i.lock"; if flock -n 9; then echo old > "$2"; sleep 1; exit 0; fi; exec 9>&-; done; sleep 0.5; done' _ "$HAETTY_HEAVY_DIR" "$HAETTY_RUN/old.out" 5>&- 6>&- & L=$!
"$H" --label queued -- bash -c "echo new > '$HAETTY_RUN/new.out'" 2> /dev/null 5>&- 6>&- & Q=$!
sleep 1
exec 5>&- 6>&-
haetty_reap 30 $L $Q
ok "$(t "$(cat "$HAETTY_RUN/old.out" 2> /dev/null)" = old -a "$(cat "$HAETTY_RUN/new.out" 2> /dev/null)" = new)" "a waiter of the old heavy.sh (no ticket) and a queued one are both served"
ok "$(t -z "$(find "$HAETTY_HEAVY_DIR/queue" -type f)")" "no ticket is left behind"
echo "TOTAL heavy: $pass passed, $fail failed"
[ $fail = 0 ]
