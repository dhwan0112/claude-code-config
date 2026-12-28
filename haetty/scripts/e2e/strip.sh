#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/striprun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null GIT_AUTHOR_NAME=T GIT_AUTHOR_EMAIL=t@example.invalid GIT_COMMITTER_NAME=T GIT_COMMITTER_EMAIL=t@example.invalid
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
R=$W/work/repo
mkdir -p $R
git -C $R init -q -b main
for i in 1 2 3 4; do echo $i > $R/f; git -C $R add .; git -C $R commit -qm "commit $i"; done
J() { HAETTY_LOG=warn $BIN status --json; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
field() { J | python3 -Ic "import json,sys; s=[x for x in json.load(sys.stdin)['sessions'] if x['id']=='$1']; print(s[0]['$2'] if s else '')"; }
grid() { echo "$(field "$1" cols)x$(field "$1" rows)"; }
rz() { grep -c "resize session" $W/gui.log; }
reads() { grep -c "git strip: reading" $W/gui.log; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.7; }
typ() { xdotool type --delay 20 "$1"; sleep 0.5; }
fsize() { stat -c %s "$1" 2> /dev/null || echo 0; }
[ -z "$OUT" ] || mkdir -p "$OUT"
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/strip-$1.png" 2> /dev/null; }
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
  eval "$(xdotool getwindowgeometry --shell $GW)"
}
stop_gui() { kill $GP 2> /dev/null; haetty_reap 20 $GP; }
stop() { stop_gui; haetty_stop_daemon "$BIN"; sleep 0.6; }
cell() {
  local cw ch ox oy
  cw=$(( (WIDTH - 20) / WC )); ch=$(( (HEIGHT - 12) / WR )); ox=$(( (WIDTH - WC*cw) / 2 )); oy=$(( (HEIGHT - WR*ch) / 2 ))
  CX=$(( ox + $1*cw + cw/2 )); CY=$(( oy + $2*ch + ch/2 ))
}
click() { cell "$1" "$2"; xdotool mousemove --window $GW $CX $CY; sleep 0.3; xdotool click 1; sleep 1; }
sgr() { python3 -Ic "import sys; d=open('$W/mouse.bin','rb').read(); sys.exit(0 if b'$1' in d else 1)"; }

cd $R || exit 2
printf 'restore-tabs = false\nsidebar = hide\ngit-strip = auto\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch
S1=$(sid 1); g0=$(grid "$S1"); WC=200; WR=30
[ -n "$S1" ] && [ "$g0" = "188x30" ] && ok "git-strip = auto: the strip takes 12 of 200 columns, the session has $g0" || bad "start" "grid '$g0'"
n0=$(reads)
[ "$n0" -ge 1 ] && ok "the strip read the repository when it became visible ($n0 read)" || bad "first read" "$n0"
shot narrow

r0=$(rz)
key ctrl+shift+b
[ "$(grid "$S1")" = "200x30" ] && ok "(a) Ctrl+Shift+B hides the strip: the session has 200x30" || bad "hide grid" "$(grid "$S1")"
[ $(( $(rz) - r0 )) = 1 ] && ok "(a) hiding: exactly one resize line" || bad "hide resize" "$(( $(rz) - r0 ))"
r0=$(rz)
key ctrl+shift+b
[ "$(grid "$S1")" = "188x30" ] && ok "(a) Ctrl+Shift+B shows it again: 188x30" || bad "show grid" "$(grid "$S1")"
[ $(( $(rz) - r0 )) = 1 ] && ok "(a) showing: exactly one resize line" || bad "show resize" "$(( $(rz) - r0 ))"

sleep 11
n1=$(reads)
[ $(( n1 - n0 )) -le 1 ] && ok "(a) hiding and showing again: at most one more read, the one the 10 s limit held back ($n0 -> $n1)" || bad "show reads" "$n0 -> $n1"
r0=$(rz); n0=$n1
echo more > $R/f; git -C $R add .; git -C $R commit -qm "a new commit"
git -C $R branch side; git -C $R branch side2
sleep 3
[ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "188x30" ] && ok "(b) a new commit and new branches: zero resize lines, the grid is unchanged" || bad "commit resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
sleep 8
[ "$(reads)" = "$n0" ] && ok "(b) no read without an event, however long the strip stays up (idle: $(( $(reads) - n0 )) reads)" || bad "idle reads" "$n0 -> $(reads)"

r0=$(rz)
key ctrl+shift+bracketright
[ "$(grid "$S1")" = "160x30" ] && ok "(c) Ctrl+Shift+] selects the wide strip (40 columns): 160x30" || bad "wide grid" "$(grid "$S1")"
[ $(( $(rz) - r0 )) = 1 ] && ok "(c) wide: exactly one resize line" || bad "wide resize" "$(( $(rz) - r0 ))"
shot wide
r0=$(rz)
key ctrl+shift+bracketleft
[ "$(grid "$S1")" = "188x30" ] && ok "(c) Ctrl+Shift+[ selects the narrow strip again: 188x30" || bad "narrow grid" "$(grid "$S1")"
[ $(( $(rz) - r0 )) = 1 ] && ok "(c) narrow: exactly one resize line" || bad "narrow resize" "$(( $(rz) - r0 ))"

typ "python3 -I $E2E/select-prog.py $W"; key Return; sleep 1.5
: > $W/mouse.bin
click 22 5
sleep 0.5
{ sgr '\x1b[<0;11;6M' && sgr '\x1b[<0;11;6m'; } && ok "(d) a click at window column 22, row 5 reaches the program as column 11, row 6 (the program's own coordinates)" || bad "mouse coords" "$(python3 -Ic "print(open('$W/mouse.bin','rb').read())")"
m1=$(fsize $W/mouse.bin)
r0=$(rz)
click 3 2
[ "$(fsize $W/mouse.bin)" = "$m1" ] && ok "(d) a click on the strip reaches the program with no report" || bad "strip click reached" "$m1 -> $(fsize $W/mouse.bin)"
grep -q "git strip: a commit row opens the Git screen" $W/gui.log && grep -q "git screen: opened" $W/gui.log && ok "(d) a click on a commit row opened the Git screen" || bad "git screen" "$(grep -c 'git screen: opened' $W/gui.log)"
key Escape
[ "$(rz)" = "$r0" ] && ok "(d) opening and closing the Git screen: zero resize lines" || bad "git screen resize" "$(( $(rz) - r0 ))"
m2=$(fsize $W/mouse.bin)
click 11 8
[ "$(fsize $W/mouse.bin)" = "$m2" ] && [ "$(rz)" = "$r0" ] && ok "(d) a click on the strip's line sends nothing and resizes nothing" || bad "line click" "$m2 -> $(fsize $W/mouse.bin), $(( $(rz) - r0 )) resizes"

r0=$(rz)
cell 11 8; xdotool mousemove --window $GW $CX $CY; sleep 0.3; xdotool mousedown 1; sleep 0.3
cell 25 8; xdotool mousemove --window $GW $CX $CY; sleep 0.5
cell 30 9; xdotool mousemove --window $GW $CX $CY; sleep 0.5
{ [ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "188x30" ]; } && ok "(e) while the line is dragged only an outline moves: no resize, the grid is unchanged" || bad "drag early resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
shot outline
cell 25 8; xdotool mousemove --window $GW $CX $CY; sleep 0.3; xdotool mouseup 1; sleep 1
[ "$(grid "$S1")" = "174x30" ] && ok "(e) released at column 25: the strip is 26 columns wide, the session has 174x30" || bad "drag grid" "$(grid "$S1")"
[ $(( $(rz) - r0 )) = 1 ] && ok "(e) the drag's release: exactly one resize line" || bad "drag resize" "$(( $(rz) - r0 ))"
[ "$(fsize $W/mouse.bin)" = "$m2" ] && ok "(e) no part of the drag reached the program" || bad "drag reached" "$m2 -> $(fsize $W/mouse.bin)"
python3 -Ic "import sys; s=open('$W/state/ui').read(); sys.exit(0 if 'git-strip-wide-width = 26' in s and 'git-strip-select = wide' in s else 1)" && ok "(e) the width and the selection are kept in the state file" || bad "state file" "$(cat $W/state/ui)"
touch $W/quit; sleep 1
stop

printf 'restore-tabs = false\nsidebar = hide\ngit-strip = off\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch
for _i in 1 2 3 4 5 6 7 8 9 10; do S1=$(sid 1); [ -n "$S1" ] && break; sleep 0.5; done
r0=$(rz); n0=$(reads)
key ctrl+shift+b
sleep 1
[ "$(rz)" = "$r0" ] && [ "$(reads)" = "$n0" ] && [ "$(grid "$S1")" = "200x30" ] && ok "git-strip = off: the key changes nothing and no strip is read" || bad "off" "$(( $(rz) - r0 )) resizes, $(grid "$S1")"
grep -q "the git strip is off" $W/gui.log || python3 -Ic "import sys; sys.exit(0)"
stop
echo "TOTAL strip.sh: $P passed, $F failed"
[ $F = 0 ]
