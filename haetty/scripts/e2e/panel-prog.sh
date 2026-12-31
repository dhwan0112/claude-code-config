#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/panelprog; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
_t=${CARGO_TARGET_DIR:-$REPO/target}
PIC=${HAETTY_PICTURE:-$_t/release/examples/picture}
[ -x "$PIC" ] || { (cd "$REPO" && . "$HOME/.cargo/env" 2> /dev/null; cargo build -q --release -p haetty-testkit --example picture 2>&1 | tail -3); }
[ -x "$PIC" ] || { echo "panel-prog.sh: no $PIC (cargo build --release -p haetty-testkit --example picture)" >&2; exit 3; }
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home SHELL=/bin/sh ENV='' PS1='$ '
CLAUDE_CONFIG_DIR=$W/claude; export CLAUDE_CONFIG_DIR; mkdir -p $W/claude
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
LEAK="CLAUDECODE=1 CLAUDE_CODE_SESSION_ID=leak CLAUDE_CODE_CHILD_SESSION=1 CLAUDE_PID=1 HAETTY_SESSION=leak HAETTY_SESSION_ID=leak HAETTY_PROXIED=1 HAETTY_PROXY_DIR=/leak"
shot() { [ -n "$OUT" ] && mkdir -p "$OUT" && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/panel-prog-$1.png" 2> /dev/null; }
logc() { local n; n=$(grep -c "$1" "$W/gui.log" 2> /dev/null || true); echo "${n:-0}"; }
wait_count() { for _i in $(seq 1 $(( ${3:-20} * 5 ))); do [ "$(logc "$1")" -ge "$2" ] && return 0; sleep 0.2; done; return 1; }
wait_after() { for _i in $(seq 1 $(( ${3:-20} * 5 ))); do tail -n +"$1" "$W/gui.log" 2> /dev/null | grep -q "$2" && return 0; sleep 0.2; done; return 1; }
waitfor() { for _i in $(seq 1 100); do grep -q "$1" "$2" 2> /dev/null && return 0; sleep 0.2; done; return 1; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.4; }
key_act() { local c0; c0=$(logc "$2"); xdotool key --clearmodifiers "$1"; wait_count "$2" $(( c0 + 1 )) 20; }
starts() { logc "panel program started, view $1,"; }
wait_starts() { wait_count "panel program started, view $1," "$2" "${3:-20}"; }
last_pid() { sed -n "s/.*panel program started, view $1, pid \([0-9][0-9]*\).*/\1/p" $W/gui.log | tail -1; }
alive() { [ -d /proc/$1 ] && ! grep -q '^State:.*Z' /proc/$1/status 2> /dev/null; }
gone() { for _i in $(seq 1 $(( $2 * 5 ))); do alive $1 || return 0; sleep 0.2; done; return 1; }
ticks() { awk '{print $14+$15}' /proc/$1/stat; }
focus_win() {
  for _i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do
    xdotool windowfocus --sync $GW 2> /dev/null
    [ "$(xdotool getwindowfocus 2> /dev/null)" = "$GW" ] && return 0
    sleep 0.3
  done
  return 1
}
start() {
  local s0
  s0=$(( $(wc -l < "$W/gui.log" 2> /dev/null || echo 0) + 1 ))
  env $LEAK setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 20 xdotool search --sync --onlyvisible --pid $GP | head -1)
  focus_win
  wait_after "$s0" "tab 1 = session " 20
  wait_after "$s0" "focused true" 20
}
window_ends() {
  if gone $GP 20; then ok "$1"; else
    bad "$1" "the window is still there after 20 s: $(for t in /proc/$GP/task/*; do printf '%s:%s ' "$(cat $t/comm)" "$(cat $t/wchan)"; done)"
  fi
  haetty_reap 5 $GP
}
confirm_run() {
  key_act ctrl+shift+e "action focus_sidebar"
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
sleep 1
[ "$(starts video)" = 0 ] && ok "a program view with no confirmation runs nothing" || bad "no start" "$(starts video) starts"
confirm_run
waitfor "panel program started, view video" $W/gui.log && ok "Enter on the panel line runs the program" || bad "enter" "$(tail -3 $W/gui.log)"
PID=$(last_pid video)
[ -n "$PID" ] && alive "$PID" && ok "the program runs (pid $PID)" || bad "alive" "pid '$PID'"
ENVF=$(tr '\0' '\n' < /proc/$PID/environ 2> /dev/null)
leaks=$(echo "$ENVF" | grep -E '^(HAETTY_SESSION|HAETTY_SESSION_ID|HAETTY_PROXIED|HAETTY_PROXY_DIR|CLAUDECODE|CLAUDE_CODE_[A-Z_]*|CLAUDE_PID)=' | cut -d= -f1 | tr '\n' ' ')
echo "$ENVF" | grep -q '^TERM_PROGRAM=haetty$' && [ -z "$leaks" ] && ok "its environment has no HAETTY_SESSION and no child marker" || bad "environ" "leaks '$leaks'"
[ "$(readlink /proc/$PID/cwd)" = "$W/home" ] && ok "its folder is the home folder" || bad "cwd" "$(readlink /proc/$PID/cwd)"
waitfor '^sidebar-panel-confirmed = [0-9a-f]\{64\}$' $W/state/ui
HASH=$(sed -n 's/^sidebar-panel-confirmed = \([0-9a-f]\{64\}\)$/\1/p' $W/state/ui)
[ -n "$HASH" ] && ! grep -q "picture" $W/state/ui && ok "the state file keeps a hash of the accepted text, not the text" || bad "confirmed" "$(cat $W/state/ui)"
sleep 2
shot running
g0=$(ticks $GP)
sleep 3
t_open=$(( $(ticks $GP) - g0 ))
if command -v xterm > /dev/null; then
  ot0=$(logc "occluded true")
  xterm -geometry 400x120+0+0 -bg black -e sleep 600 > /dev/null 2>&1 & XT=$!
  wait_count "occluded true" $(( ot0 + 1 )) 20 && ok "a window covered by another one is reported occluded" || bad "occluded" "no occluded line"
  sleep 0.2
  alive "$PID" && ok "a covered window keeps the program running" || bad "keep running" "pid $PID is gone"
  g0=$(ticks $GP)
  sleep 3
  t_hidden=$(( $(ticks $GP) - g0 ))
  [ "$t_hidden" -lt $(( t_open / 2 + 2 )) ] && ok "covered, drawing stops (GUI ticks in 3 s: $t_open uncovered, $t_hidden covered)" || bad "hidden ticks" "$t_open uncovered, $t_hidden covered"
  of0=$(logc "occluded false")
  kill $XT 2> /dev/null; haetty_reap 5 $XT
  wait_count "occluded false" $(( of0 + 1 )) 20 && ok "uncovered again, the window is reported visible" || bad "uncovered" "no occluded false line"
  focus_win
else
  echo "SKIP the occlusion checks: no xterm"
fi

key_act ctrl+shift+j "action panel_view"
gone "$PID" 15 && ok "switching the view away ends the program" || bad "view switch" "pid $PID still there"
waitfor "panel program ended, view video, pid $PID" $W/gui.log && ok "logged: panel program ended, view and pid, no command line" || bad "ended log" "$(grep 'panel program' $W/gui.log)"
grep -q "picture" $W/gui.log && bad "log" "the command line is in the log" || ok "the log never names the command line"
key_act ctrl+shift+j "action panel_view"; key_act ctrl+shift+j "action panel_view"; key_act ctrl+shift+j "action panel_view"
wait_starts video 2 20
[ "$(starts video)" = 2 ] && P2=$(last_pid video) && [ "$P2" != "$PID" ] && alive "$P2" && ok "back on the view, the confirmed command starts again by itself (pid $P2)" || bad "restart" "$(starts video) starts"
key_act ctrl+shift+h "action panel_fold"
gone "$P2" 15 && ok "folding the panel ends the program" || bad "fold" "pid $P2 still there"
key_act ctrl+shift+h "action panel_fold"
wait_starts video 3 20
[ "$(starts video)" = 3 ] && P3=$(last_pid video) && [ "$P3" != "$P2" ] && alive "$P3" && ok "unfolding starts a new run (pid $P3)" || bad "unfold" "$(starts video) starts"
key_act ctrl+shift+s "action status_panel"
gone "$P3" 15 && ok "hiding the sidebar ends the program" || bad "sidebar hide" "pid $P3 still there"
key_act ctrl+shift+s "action status_panel"
wait_starts video 4 20
[ "$(starts video)" = 4 ] && P4=$(last_pid video) && [ "$P4" != "$P3" ] && alive "$P4" && ok "showing the sidebar starts a new run (pid $P4)" || bad "sidebar show" "$(starts video) starts"
key_act ctrl+shift+t "action new_tab"
waitfor "tab 2 = session " $W/gui.log
alive "$P4" && ok "a new tab does not touch the program" || bad "new tab" "pid $P4 is gone"
key_act alt+1 "action goto_tab:1"
alive "$P4" && [ "$(starts video)" = 4 ] && ok "a tab switch does not touch the program" || bad "tab switch" "$(starts video) starts"
key_act ctrl+shift+w "action close_tab"; key_act ctrl+shift+w "action close_tab"
waitfor "to 88x36" $W/gui.log
alive "$P4" && ok "closing a tab does not touch the program" || bad "tab close" "pid $P4 is gone"
xdotool key --clearmodifiers ctrl+shift+w; sleep 0.4; xdotool key --clearmodifiers ctrl+shift+w
window_ends "closing the last tab ends the window by itself"
gone "$P4" 15 && ok "and the program with it" || bad "window close" "pid $P4 still there"
cp $W/gui.log $W/gui-1.log
N=$(sed -n "s/.*panel program: \([0-9][0-9]*\) snapshots taken.*/\1/p" $W/gui.log | sort -n | tail -1)
[ "${N:-0}" -ge 30 ] && ok "the debug log counts the snapshots taken ($N over the longest run)" || bad "snapshots" "'$N'"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 30 8" > $W/cfg/config
printf 'sidebar-panel-view = video\nsidebar-panel-confirmed = %s\n' "$HASH" > $W/state/ui
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
wait_starts video 1 20
[ "$(starts video)" = 1 ] && PA=$(last_pid video) && alive "$PA" && ok "a window that starts with the confirmed hash runs the program by itself" || bad "confirmed start" "$(starts video) starts"
xdotool key --clearmodifiers ctrl+shift+w; sleep 0.4; xdotool key --clearmodifiers ctrl+shift+w
window_ends "the window of the confirmed start ends by itself"
gone "$PA" 15 || bad "close" "pid $PA still there"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 31 9" > $W/cfg/config
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
sleep 1
[ "$(starts video)" = 0 ] && ok "a changed command in the config does not start without Enter" || bad "changed start" "$(starts video) starts"
confirm_run
waitfor "panel program started, view video" $W/gui.log && PB=$(last_pid video) && alive "$PB" && ok "Enter runs the changed command (pid $PB)" || bad "changed enter" "$(tail -3 $W/gui.log)"
config "30 32 10" > $W/cfg/config
rc0=$(logc "config reloaded:")
key_act ctrl+shift+p "action command_palette"; xdotool type --delay 30 "reload config"; sleep 0.3; key Return
wait_count "config reloaded:" $(( rc0 + 1 )) 20
[ "$(starts video)" = 1 ] && alive "$PB" && ok "a command changed in the config after a reload keeps the old program running" || bad "held" "$(starts video) starts"
confirm_run
wait_starts video 2 20
gone "$PB" 15 && PC=$(last_pid video) && [ "$PC" != "$PB" ] && alive "$PC" && ok "Enter on the held line ends the old program and runs the new one (pid $PC)" || bad "held enter" "$(starts video) starts"
xdotool key --clearmodifiers ctrl+shift+w; sleep 0.4; xdotool key --clearmodifiers ctrl+shift+w
window_ends "the window of the changed command ends by itself"
gone "$PC" 15 || bad "close" "pid $PC still there"
haetty_stop_daemon "$BIN"; sleep 0.6

config "30 30 8" slow > $W/cfg/config
printf 'sidebar-panel-view = slow\n' > $W/state/ui
: > $W/gui.log
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
confirm_run
waitfor "panel program started, view slow" $W/gui.log && PSL=$(last_pid slow) && alive "$PSL" && ok "a program that ignores hang-up runs (pid $PSL)" || bad "slow start" "$(tail -3 $W/gui.log)"
pv0=$(logc "panel: view slow ->")
xdotool key --clearmodifiers ctrl+shift+j
wait_count "panel: view slow ->" $(( pv0 + 1 )) 20
t0=$(date +%s%N)
alive "$PSL" && ok "it survives the hang-up" || bad "survives" "pid $PSL is gone"
gone "$PSL" 10 && t=$(( ($(date +%s%N) - t0) / 1000000 )) && [ "$t" -ge 1500 ] && [ "$t" -le 6000 ] && ok "after 2 s it is ended by SIGTERM (${t} ms from the view change)" || bad "escalation" "pid $PSL: ${t:-still there}"
xdotool key --clearmodifiers ctrl+shift+w; sleep 0.4; xdotool key --clearmodifiers ctrl+shift+w
window_ends "the window of the slow program ends by itself"
haetty_stop_daemon "$BIN"; sleep 0.6
echo "TOTAL panel-prog.sh: $P passed, $F failed"
[ $F = 0 ]
