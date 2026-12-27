#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
for _c in python3 Xvfb xdotool xterm; do
  command -v $_c > /dev/null || { echo "SKIP desktop.sh: no $_c"; echo "TOTAL deskrun: 0 passed, 0 failed"; exit 0; }
done
W=$HAETTY_RUN/deskrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/home $W/rhome/.local/bin $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/in $W/work
chmod 700 $W/rt $W/xrt $W/rrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HAETTY_DUMP_DESKTOP_PRIVATE_XVFB=1 HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE CLAUDE_CONFIG_DIR
: > $W/no-xauth; export XAUTHORITY=$W/no-xauth
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt HAETTY_LOG=debug HAETTY_LOG_FILE=$W/rdaemon.log"
PROBE=$E2E/desktop-frame.py
RED="200 30 30"; BLUE="30 120 200"; GREEN="30 200 120"

n=$((300 + $$ % 500))
while [ -e /tmp/.X11-unix/X$n ] || [ -e /tmp/.X$n-lock ]; do n=$((n + 1)); done
RDISP=:$n
REMOTE_ENV="$REMOTE_ENV HAETTY_DESKTOP_DISPLAY=$RDISP"
Xvfb $RDISP -screen 0 1280x800x24 -dpi 96 -nolisten tcp > $W/rxvfb.log 2>&1 &
RX=$!
for _i in $(seq 1 40); do DISPLAY=$RDISP xdotool getdisplaygeometry > /dev/null 2>&1 && break; sleep 0.25; done
DISPLAY=$RDISP xdotool getdisplaygeometry > /dev/null 2>&1 && ok "a private second Xvfb is the remote desktop ($RDISP, 1280x800)" || { bad "remote xvfb" "$(cat $W/rxvfb.log)"; echo "TOTAL deskrun: $P passed, $F failed"; exit 1; }
STAMP=0
stamp() {
  local old=$STAMP
  DISPLAY=$RDISP setsid xterm -geometry 210x60+0+0 -bg "$1" -fg "$1" -e sleep 600 > /dev/null 2>&1 < /dev/null & STAMP=$!
  sleep 1
  [ "$old" = 0 ] || { kill "$old" 2> /dev/null; haetty_reap 20 "$old"; }
}
stamp '#c81e1e'

ln -s "$BIN" $W/rhome/.local/bin/haetty
printf 'Host test-r\n  HostName 127.0.0.1\n' > $W/ssh_config
REAL_SSH=$(command -v ssh)
cat > $W/bin/ssh <<EOF
#!/bin/sh
printf '%s\n' "\$@" > $W/in/\$\$.args
for a in "\$@"; do [ "\$a" = -G ] && exec $REAL_SSH "\$@"; done
for a in "\$@"; do cmd=\$a; done
export HOME=$W/rhome PATH=/usr/bin:/bin $REMOTE_ENV
exec sh -c "\$cmd"
EOF
chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale
printf 'restore-tabs = false\nsidebar = hide\nobserve-new-tabs = true\nssh-host.test-r.daemon = yes\nssh-host.test-r.desktop = yes\n' > $W/cfg/config

J() { HAETTY_LOG=warn $BIN status --json; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
scr() { HAETTY_LOG=warn $BIN screen "$1" 2> /dev/null; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/desktop-$1.png" 2> /dev/null; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
seen() { python3 -I "$PROBE" $W/f.ppm $1 $2 $3 2> /dev/null || echo "0 1 -1 -1 -1 -1 0 0"; }
frac() { local r h t; r=$(seen "$1"); h=${r%% *}; t=${r#* }; t=${t%% *}; echo $(( h * 100 / t )); }
waitcolor() {
  local n=0
  until [ "$(frac "$1")" -ge "$2" ]; do
    n=$((n+1)); [ $n -gt $3 ] && return 1; sleep 0.25
  done
}
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
finish() {
  kill $GP 2> /dev/null; haetty_reap 20 $GP
  [ "$STAMP" = 0 ] || { kill "$STAMP" 2> /dev/null; haetty_reap 20 "$STAMP"; }
  haetty_stop_daemon "$BIN"
  rd=$(env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN status --json 2> /dev/null | sed -n 's/.*"daemon_pid":\([0-9][0-9]*\).*/\1/p')
  [ -z "$rd" ] || { kill "$rd" 2> /dev/null; haetty_reap 20 "$rd"; }
  kill $RX 2> /dev/null; haetty_reap 20 $RX
  echo "TOTAL deskrun: $P passed, $F failed"
  [ $F = 0 ]
}

cd $W/work || exit 2
start --cols 200 --rows 40 --restore-tabs false --start-folder launch
S1=$(sid 1)
[ -n "$S1" ] && ok "the window runs with one local shell tab" || bad "start" "no session"

pal "SSH: connect"; waitlog "hosts: .* rows" 1
key slash; typ test-r; key Return
shot hosts
key Down
key Return
waitlog "desktop test-r: a new tab" && ok "Hosts: Enter on the desktop row opened a desktop tab" || bad "open" "$(grep -E 'desktop|hosts' $W/gui.log | tail -4)"
waitlog "remote test-r: connected" && ok "the link came up through the fake ssh bridge ($(grep -o 'remote test-r: connected[^"]*' $W/gui.log | head -1))" || bad "link" "$(grep -E 'remote' $W/gui.log | tail -4)"
waitlog "desktop test-r: asked the daemon" && ok "the window asked the daemon for the desktop" || bad "asked" "$(grep desktop $W/gui.log | tail -4)"
t0=$(date +%s%N)
if waitcolor "$RED" 20 60; then
  ok "the remote's red block shows in the window: $(seen "$RED")"
else
  bad "red" "$(seen "$RED") $(grep -E 'desktop' $W/gui.log | tail -3)"
fi
shot unsplit-red
read -r hit total minx maxx miny maxy W0 H0 <<< "$(seen "$RED")"
cx=$(( (minx + maxx) / 2 )); cy=$(( (miny + maxy) / 2 ))
[ $(( (maxx - minx) * 100 )) -ge $(( (maxy - miny) * 145 )) ] && [ $(( (maxx - minx) * 100 )) -le $(( (maxy - miny) * 175 )) ] && ok "the picture keeps the remote's shape (1.45 to 1.75 wide for a 1280x800 screen) ($((maxx-minx))x$((maxy-miny)) px of ${W0}x${H0})" || bad "aspect" "$((maxx-minx))x$((maxy-miny))"
[ "$cx" -gt $(( W0 / 2 - 60 )) ] && [ "$cx" -lt $(( W0 / 2 + 60 )) ] && ok "the picture is centred in the window (centre x $cx of $W0)" || bad "centred" "centre x $cx of $W0"

stamp '#1e78c8'
t1=$(date +%s%N)
waitcolor "$BLUE" 20 60 && ok "a change on the remote (blue) reached the window in $(( ($(date +%s%N) - t1) / 1000000 )) ms (polled)" || bad "blue" "$(seen "$BLUE")"
[ "$(frac "$RED")" = 0 ] && ok "no red is left after the change" || bad "red left" "$(frac "$RED") %"

DISPLAY=$RDISP setsid xterm -geometry 60x20+100+100 -bg '#1ec878' -fg '#1ec878' -e sleep 600 > /dev/null 2>&1 < /dev/null & XT=$!
waitcolor "$GREEN" 2 60 && ok "an xterm window on the remote shows as a green block: $(seen "$GREEN")" || bad "green" "$(seen "$GREEN")"
kill $XT 2> /dev/null; haetty_reap 20 $XT

typ NOSEND
key Return
scr "$S1" | grep -q NOSEND && bad "view only" "typed text reached the local shell" || ok "keys typed in the desktop tab reach no shell"
shot hint

waitlog "desktop latency n=" 1 60 && ok "latency line: $(grep -o 'desktop latency n=.*' $W/gui.log | head -1)" || bad "latency" "$(grep desktop $W/gui.log | tail -3)"

key ctrl+shift+backslash
key ctrl+shift+t
S2=$(sid 2)
typ SPLITMARK
stamp '#c81e1e'
waitcolor "$RED" 8 60 && ok "split: the desktop shows beside a terminal: $(seen "$RED")" || bad "split red" "$(seen "$RED")"
read -r hit total minx maxx miny maxy W0 H0 <<< "$(seen "$RED")"
[ "$maxx" -lt $(( W0 / 2 + 20 )) ] && ok "split: the picture stays in the left half (x $minx..$maxx of $W0)" || bad "split half" "x $minx..$maxx of $W0"
scr "$S2" | grep -q SPLITMARK && ok "split: the terminal beside the desktop takes the keys" || bad "split keys" "$(scr "$S2" | head -3)"
shot split
stamp '#1e78c8'
waitcolor "$BLUE" 8 60 && ok "split: a change on the remote still arrives while the terminal has the focus" || bad "split blue" "$(seen "$BLUE")"

key ctrl+shift+Left
n0=$(grep -c "desktop latency n=" $W/gui.log)
key ctrl+shift+w
waitlog "desktop test-r: the tab was closed" && ok "closing the desktop tab was logged" || bad "close" "$(grep desktop $W/gui.log | tail -3)"
[ "$(grep -c 'desktop latency n=' $W/gui.log)" -gt "$n0" ] && ok "the latency line was logged at close: $(grep -o 'desktop latency n=.*' $W/gui.log | tail -1)" || bad "latency close" "$(grep latency $W/gui.log | tail -2)"
grep -q "desktop x11: display $RDISP\$" $W/rdaemon.log && ! grep "desktop x11: display" $W/rdaemon.log | grep -qv "display $RDISP\$" && ok "the remote daemon captured only the private display $RDISP" || bad "display" "$(grep 'desktop x11' $W/rdaemon.log)"
grep -E "desktop latency" $W/gui.log | sed 's/^/INFO /'
env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN events --json 2> /dev/null | grep -E '"desktop_(opened|closed)"' | sed 's/^/INFO daemon event /'

grep -qiE "panicked|cannot|error" $W/gui.log && echo "INFO log has errors: $(grep -iE 'panicked|error' $W/gui.log | head -3)"
finish
exit $((F > 0))
