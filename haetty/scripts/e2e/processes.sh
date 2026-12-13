#!/usr/bin/env bash
# Inside xvfb.sh: the Processes overlay (stage TM). A shell tab whose program starts `sleep 4711` and becomes
# `sleep 4712` (the session's own program). The palette and Ctrl+Shift+K open the overlay; it lists the child; `x` on
# the child sends TERM (the child ends, the list shrinks); `x` on the top row ends nothing; Esc closes it and the window
# logs no further processes line (it asks nothing while the screen is closed). Command lines are in no log. Writes only
# in $HAETTY_RUN.
# usage: processes.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/procsrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/claude $W/state $W/cfg
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
printf 'sidebar = true\n' > $W/cfg/config
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
alive() { [ -r /proc/$1/stat ] && ! grep -q ") Z" /proc/$1/stat; }
lines() { grep -c "processes:" $W/gui.log; }
child() { HAETTY_LOG=warn $BIN ps --json | python3 -Ic 'import json,sys
d = json.load(sys.stdin)
for s in (d if isinstance(d, list) else d.get("sessions", [])):
    for r in s.get("processes", s.get("rows", [])):
        if "4711" in (r.get("command") or ""): print(r["pid"])'; }

setsid $BIN --cols 120 --rows 30 --restore-tabs false sh -c 'sleep 4711 & exec sleep 4712' > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
CH=$(child)
[ -n "$CH" ] && alive "$CH" && ok "the child sleep is running (pid $CH, found by haetty ps --json)" || bad "child" "'$CH'"
sleep 3
[ "$(lines)" = 0 ] && ok "closed: the window logged no processes line in 3 s" || bad "closed" "$(grep processes: $W/gui.log)"

pal "Processes"
waitlog "processes: opened" && waitlog "processes: 2" && ok "the palette opens it and the first read lists the top program and the child" || bad "open" "$(grep processes: $W/gui.log)"
shot tm-e2e-1-list
key Return
sleep 1.2
alive "$CH" && ok "Enter does not end anything" || bad "enter" "the child ended"
key x
waitlog "processes: end $CH" && ok "x: TERM sent to the selected child" || bad "x" "$(grep processes: $W/gui.log)"
shot tm-e2e-2-term
n=0; while alive "$CH" && [ $n -lt 20 ]; do n=$((n+1)); sleep 0.2; done
alive "$CH" && bad "child" "still running after TERM" || ok "the child ended"
waitlog "processes: 1" && ok "the next read lists one process" || bad "shrink" "$(grep processes: $W/gui.log | cut -c1-70 | tr "\n" "|")"
E0=$(grep -c "processes: end" $W/gui.log)
key Up; key x; sleep 0.5
[ "$(grep -c 'processes: end' $W/gui.log)" = "$E0" ] && ok "x on the top program asks nothing" || bad "top" "$(grep 'processes: end' $W/gui.log)"
shot tm-e2e-3-top
key Escape
waitlog "processes: closed after" && ok "Esc closes: $(grep -o 'processes: closed after.*' $W/gui.log | tail -1)" || bad "close" "$(grep processes: $W/gui.log)"
N=$(lines); sleep 4
[ "$(lines)" = "$N" ] && ok "closed again: no further processes line in 4 s" || bad "after close" "$(grep processes: $W/gui.log | tail -3)"
shot tm-e2e-4-closed
key ctrl+shift+k
waitlog "processes: opened" 2 && ok "Ctrl+Shift+K opens it again" || bad "chord" "$(grep processes: $W/gui.log)"
shot tm-e2e-5-sidebar
key Escape
grep -qE "4711|4712" $W/gui.log $W/state/*.log 2>/dev/null && bad "command lines" "in a log: $(grep -E '4711|4712' $W/gui.log | head -2)" || ok "no command line in any log"

kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL procsrun: $P passed, $F failed"
