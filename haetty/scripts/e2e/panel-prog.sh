#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/panelprog; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home SHELL=/bin/sh ENV='' PS1='$ '
CLAUDE_CONFIG_DIR=$W/claude; export CLAUDE_CONFIG_DIR; mkdir -p $W/claude
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
_t=${CARGO_TARGET_DIR:-$REPO/target}
PIC=${HAETTY_PICTURE:-$_t/release/examples/picture}
[ -x "$PIC" ] || { (cd "$REPO" && . "$HOME/.cargo/env" 2> /dev/null; cargo build -q --release -p haetty-testkit --example picture 2>&1 | tail -3); }
[ -x "$PIC" ] || { echo "panel-prog.sh: no $PIC (cargo build --release -p haetty-testkit --example picture)" >&2; exit 3; }
LEAK="CLAUDECODE=1 CLAUDE_CODE_SESSION_ID=leak CLAUDE_CODE_CHILD_SESSION=1 CLAUDE_PID=1 HAETTY_SESSION=leak HAETTY_SESSION_ID=leak HAETTY_PROXIED=1 HAETTY_PROXY_DIR=/leak"
shot() { [ -n "$OUT" ] && mkdir -p "$OUT" && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/panel-prog-$1.png" 2> /dev/null; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.7; }
waitfor() { for _i in $(seq 1 60); do grep -q "$1" "$2" 2> /dev/null && return 0; sleep 0.2; done; return 1; }
starts() { grep -c "panel program started, view $1," $W/gui.log; }
last_pid() { sed -n "s/.*panel program started, view $1, pid \([0-9][0-9]*\).*/\1/p" $W/gui.log | tail -1; }
alive() { [ -d /proc/$1 ] && ! grep -q '^State:.*Z' /proc/$1/status 2> /dev/null; }
gone() { for _i in $(seq 1 $(( $2 * 5 ))); do alive $1 || return 0; sleep 0.2; done; return 1; }
ticks() { awk '{print $14+$15}' /proc/$1/stat; }
start() {
  env $LEAK setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
window_ends() {
  if gone $GP 12; then ok "$1"; else
    bad "$1" "the window is still there after 12 s: $(for t in /proc/$GP/task/*; do printf '%s:%s ' "$(cat $t/comm)" "$(cat $t/wchan)"; done)"
  fi
  haetty_reap 5 $GP
}
confirm_run() {
  key ctrl+shift+e
  for _i in $(seq 1 30); do xdotool key --clearmodifiers Down; done
  sleep 0.5
  key Return
  key Escape
}
config() {
  printf 'restore-tabs = false\nsidebar-panel = on\n'
  printf 'panel-view.video.kind = program\npanel-view.video.command = %s %s\npanel-view.video.fps = 30\n' "$PIC" "$1"
  [ -z "${2:-}" ] || printf 'panel-view.slow.kind = program\npanel-view.slow.command = sh -c "trap %s HUP; exec sleep 1000"\n' "''"
}

config "30 30 8" > $W/cfg/config
printf 'sidebar-panel-view = video\n' > $W/state/ui
cd $W/work || exit 2
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
sleep 3
[ "$(starts video)" = 0 ] && ok "a program view with no confirmation runs nothing" || bad "no start" "$(starts video) starts"
confirm_run
waitfor "panel program started, view video" $W/gui.log && ok "Enter on the panel line runs the program" || bad "enter" "$(tail -3 $W/gui.log)"
PID=$(last_pid video)
[ -n "$PID" ] && alive "$PID" && ok "the program runs (pid $PID)" || bad "alive" "pid '$PID'"
ENVF=$(tr '\0' '\n' < /proc/$PID/environ 2> /dev/null)
leaks=$(echo "$ENVF" | grep -E '^(HAETTY_SESSION|HAETTY_SESSION_ID|HAETTY_PROXIED|HAETTY_PROXY_DIR|CLAUDECODE|CLAUDE_CODE_[A-Z_]*|CLAUDE_PID)=' | cut -d= -f1 | tr '\n' ' ')
echo "$ENVF" | grep -q '^TERM_PROGRAM=haetty$' && [ -z "$leaks" ] && ok "its environment has no HAETTY_SESSION and no child marker" || bad "environ" "leaks '$leaks'"
[ "$(readlink /proc/$PID/cwd)" = "$W/home" ] && ok "its folder is the home folder" || bad "cwd" "$(readlink /proc/$PID/cwd)"
HASH=$(sed -n 's/^sidebar-panel-confirmed = \([0-9a-f]\{64\}\)$/\1/p' $W/state/ui)
[ -n "$HASH" ] && ! grep -q "picture" $W/state/ui && ok "the state file keeps a hash of the accepted text, not the text" || bad "confirmed" "$(cat $W/state/ui)"
sleep 3
shot running
g0=$(ticks $GP)
sleep 3
t_open=$(( $(ticks $GP) - g0 ))
if command -v xterm > /dev/null; then
  xterm -geometry 400x120+0+0 -bg black -e sleep 600 > /dev/null 2>&1 & XT=$!
  sleep 2
  grep -q "occluded true" $W/gui.log && ok "a window covered by another one is reported occluded" || bad "occluded" "no occluded line"
  alive "$PID" && ok "a covered window keeps the program running" || bad "keep running" "pid $PID is gone"
  g0=$(ticks $GP)
  sleep 3
  t_hidden=$(( $(ticks $GP) - g0 ))
  [ "$t_hidden" -lt $(( t_open / 2 + 2 )) ] && ok "covered, drawing stops (GUI ticks in 3 s: $t_open uncovered, $t_hidden covered)" || bad "hidden ticks" "$t_open uncovered, $t_hidden covered"
  kill $XT 2> /dev/null; wait $XT 2> /dev/null
  sleep 1
  grep -q "occluded false" $W/gui.log && ok "uncovered again, the window is reported visible" || bad "uncovered" "no occluded false line"
  xdotool windowfocus --sync $GW 2> /dev/null
else
  echo "SKIP the occlusion checks: no xterm"
fi

key ctrl+shift+j
gone "$PID" 8 && ok "switching the view away ends the program" || bad "view switch" "pid $PID still there"
waitfor "panel program ended, view video, pid $PID" $W/gui.log && ok "logged: panel program ended, view and pid, no command line" || bad "ended log" "$(grep 'panel program' $W/gui.log)"
grep -q "picture" $W/gui.log && bad "log" "the command line is in the log" || ok "the log never names the command line"
key ctrl+shift+j; key ctrl+shift+j; key ctrl+shift+j
sleep 1.5
[ "$(starts video)" = 2 ] && P2=$(last_pid video) && [ "$P2" != "$PID" ] && alive "$P2" && ok "back on the view, the confirmed command starts again by itself (pid $P2)" || bad "restart" "$(starts video) starts"
key ctrl+shift+h
gone "$P2" 8 && ok "folding the panel ends the program" || bad "fold" "pid $P2 still there"
key ctrl+shift+h
sleep 1.5
[ "$(starts video)" = 3 ] && P3=$(last_pid video) && [ "$P3" != "$P2" ] && alive "$P3" && ok "unfolding starts a new run (pid $P3)" || bad "unfold" "$(starts video) starts"
key ctrl+shift+s
gone "$P3" 8 && ok "hiding the sidebar ends the program" || bad "sidebar hide" "pid $P3 still there"
key ctrl+shift+s
sleep 1.5
[ "$(starts video)" = 4 ] && P4=$(last_pid video) && [ "$P4" != "$P3" ] && alive "$P4" && ok "showing the sidebar starts a new run (pid $P4)" || bad "sidebar show" "$(starts video) starts"
key ctrl+shift+t
sleep 1.5
alive "$P4" && ok "a new tab does not touch the program" || bad "new tab" "pid $P4 is gone"
key alt+1
alive "$P4" && [ "$(starts video)" = 4 ] && ok "a tab switch does not touch the program" || bad "tab switch" "$(starts video) starts"
key ctrl+shift+w; key ctrl+shift+w
sleep 1
alive "$P4" && ok "closing a tab does not touch the program" || bad "tab close" "pid $P4 is gone"
key ctrl+shift+w; key ctrl+shift+w
window_ends "closing the last tab ends the window by itself"
gone "$P4" 8 && ok "and the program with it" || bad "window close" "pid $P4 still there"
cp $W/gui.log $W/gui-1.log
N=$(sed -n "s/.*panel program: \([0-9][0-9]*\) snapshots taken.*/\1/p" $W/gui.log | sort -n | tail -1)
[ "${N:-0}" -ge 30 ] && ok "the debug log counts the snapshots taken ($N over the longest run)" || bad "snapshots" "'$N'"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 30 8" > $W/cfg/config
printf 'sidebar-panel-view = video\nsidebar-panel-confirmed = %s\n' "$HASH" > $W/state/ui
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
sleep 2.5
[ "$(starts video)" = 1 ] && PA=$(last_pid video) && alive "$PA" && ok "a window that starts with the confirmed hash runs the program by itself" || bad "confirmed start" "$(starts video) starts"
key ctrl+shift+w; key ctrl+shift+w
window_ends "the window of the confirmed start ends by itself"
gone "$PA" 8 || bad "close" "pid $PA still there"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 31 9" > $W/cfg/config
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
sleep 3
[ "$(starts video)" = 0 ] && ok "a changed command in the config does not start without Enter" || bad "changed start" "$(starts video) starts"
confirm_run
waitfor "panel program started, view video" $W/gui.log && PB=$(last_pid video) && alive "$PB" && ok "Enter runs the changed command (pid $PB)" || bad "changed enter" "$(tail -3 $W/gui.log)"
config "30 32 10" > $W/cfg/config
key ctrl+shift+p; xdotool type --delay 30 "reload config"; sleep 0.3; key Return
sleep 2
[ "$(starts video)" = 1 ] && alive "$PB" && ok "a command changed in the config after a reload keeps the old program running" || bad "held" "$(starts video) starts"
confirm_run
waitfor "panel program started, view video" $W/gui.log
gone "$PB" 8 && PC=$(last_pid video) && [ "$PC" != "$PB" ] && alive "$PC" && ok "Enter on the held line ends the old program and runs the new one (pid $PC)" || bad "held enter" "$(starts video) starts"
key ctrl+shift+w; key ctrl+shift+w
window_ends "the window of the changed command ends by itself"
gone "$PC" 8 || bad "close" "pid $PC still there"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 30 8" slow > $W/cfg/config
printf 'sidebar-panel-view = slow\n' > $W/state/ui
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
confirm_run
waitfor "panel program started, view slow" $W/gui.log && PSL=$(last_pid slow) && alive "$PSL" && ok "a program that ignores hang-up runs (pid $PSL)" || bad "slow start" "$(tail -3 $W/gui.log)"
t0=$(date +%s%N)
key ctrl+shift+j
sleep 0.3
alive "$PSL" && ok "it survives the hang-up" || bad "survives" "pid $PSL is gone"
gone "$PSL" 10 && t=$(( ($(date +%s%N) - t0) / 1000000 )) && [ "$t" -ge 1500 ] && [ "$t" -le 6000 ] && ok "after 2 s it is ended by SIGTERM (${t} ms from the view change)" || bad "escalation" "pid $PSL: ${t:-still there}"
key ctrl+shift+w; key ctrl+shift+w
window_ends "the window of the slow program ends by itself"
haetty_stop_daemon "$BIN"; sleep 0.6
echo "TOTAL panel-prog.sh: $P passed, $F failed"
[ $F = 0 ]
