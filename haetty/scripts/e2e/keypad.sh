#!/usr/bin/env bash
# Inside xvfb.sh: the keypad's bytes in a tab (02649c6). With Num Lock off the keypad's 2, 8, 4, 6, 7, 1, 9, 3, 0, the
# decimal key and 5 are Down, Up, Left, Right, Home, End, Page Up, Page Down, Insert, Delete and Begin, and a tab gets
# the navigation key's bytes (before 02649c6: nothing, the physical key was a digit without text). With Num Lock on
# they are digits, in the normal keypad mode (DECKPNM) and in the application keypad mode (DECKPAM, ESC =), as before
# 02649c6 (measured with 837457d's build: the same bytes). The keypad's 5 with Num Lock off (KP_Begin) sends nothing,
# as before: winit 0.30.13 gives that keysym no named key on X11 and Wayland (Windows: Clear, so Begin there). The
# keys go through the X server (xdotool, XTest) with its Num Lock state, so winit's own keysym lookup decides.
# usage: keypad.sh
. "$(dirname "$0")/lib.sh"
haetty_claude_isolated
W=$HAETTY_RUN/keypad; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/cfg $W/k; chmod 700 $W/rt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg HAETTY_LOG=debug
export HAETTY_LOG_FILE=$W/gui.log
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
command -v xset > /dev/null || { echo "SKIP keypad.sh: no xset"; exit 0; }
numlock() { xset q | grep -o 'Num Lock: *o[nf]*' | grep -o 'o[nf]*$'; }
set_numlock() { [ "$(numlock)" = "$1" ] || xdotool key Num_Lock; sleep 0.3; [ "$(numlock)" = "$1" ]; }
setsid $BIN --cols 60 --rows 8 --restore-tabs false python3 -I "$E2E/keypad-prog.py" $W/k > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1)
for i in $(seq 1 50); do [ -e $W/k/ready ] && break; sleep 0.2; done
for i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
[ -e $W/k/ready ] && ok "the recording program runs in the tab" || bad "start" "no $W/k/ready"
echo "INFO window: $(tr '\0' ' ' < /proc/$GP/cmdline | cut -c1-120)"
# One key, then z as a fence; the bytes between two fences are that key's. Prints them as hex (empty: nothing).
sent() {
  local before after
  before=$(stat -c %s $W/k/keys.bin 2>/dev/null || echo 0)
  xdotool key "$1"; sleep 0.25; xdotool key z
  for i in $(seq 1 25); do
    after=$(stat -c %s $W/k/keys.bin 2>/dev/null || echo 0)
    [ "$after" -gt "$before" ] && tail -c +$((before + 1)) $W/k/keys.bin | grep -q z && break
    sleep 0.1
  done
  tail -c +$((before + 1)) $W/k/keys.bin | python3 -I -c 'import sys; print(sys.stdin.buffer.read().rsplit(b"z", 1)[0].hex(" "))'
}
hexof() { printf '%b' "$1" | python3 -I -c 'import sys; print(sys.stdin.buffer.read().hex(" "))'; }
check() {
  local mode=$1 key=$2 want got
  want=$(hexof "$3"); got=$(sent "$key")
  [ "$got" = "$want" ] && ok "$mode $key: [${got:-nothing}]" || bad "$mode $key" "got [${got:-nothing}], want [${want:-nothing}]"
}
OFF="KP_Down:\e[B KP_Up:\e[A KP_Left:\e[D KP_Right:\e[C KP_Home:\e[H KP_End:\e[F KP_Prior:\e[5~ KP_Next:\e[6~ KP_Insert:\e[2~ KP_Delete:\e[3~ KP_Begin:"
ON_NORMAL="KP_2:2 KP_8:8 KP_4:4 KP_6:6 KP_7:7 KP_1:1 KP_9:9 KP_3:3 KP_0:0 KP_Decimal:. KP_5:5"
each() { local mode=$1 pair; shift; for pair in "$@"; do check "$mode" "${pair%%:*}" "${pair#*:}"; done; }
if set_numlock off; then each "numlock-off normal" $OFF; else bad "Num Lock" "cannot turn it off ($(numlock))"; fi
if set_numlock on; then each "numlock-on normal" $ON_NORMAL; else bad "Num Lock" "cannot turn it on ($(numlock))"; fi
: > $W/k/app; for i in $(seq 1 25); do [ -e $W/k/app-on ] && break; sleep 0.1; done
[ -e $W/k/app-on ] && ok "the program asked for the application keypad (ESC =)" || bad "DECKPAM" "no $W/k/app-on"
each "numlock-on DECKPAM" $ON_NORMAL
if set_numlock off; then each "numlock-off DECKPAM" $OFF; else bad "Num Lock" "cannot turn it off ($(numlock))"; fi
: > $W/k/quit; sleep 0.5
kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"
echo "TOTAL keypad.sh: $P passed, $F failed"
