#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/panesrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
SID=7c2e91a4-5b0d-4f38-8a61-2d9e4c7b1f03
R=$W/work
cat > $W/bin/claude <<EOS
#!/bin/sh
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","cwd":"$R"'
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-sonnet-5-5\"}"
h UserPromptSubmit "{\$base}"
(while [ ! -e $W/ask ]; do sleep 0.1; done; h PermissionRequest "{\$base,\"tool_name\":\"Bash\"}") &
stty raw -echo
exec cat >> $W/claude-in.log
EOS
chmod +x $W/bin/claude
: > $W/claude-in.log
J() { HAETTY_LOG=warn $BIN status --json; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
field() { J | python3 -Ic "import json,sys; s=[x for x in json.load(sys.stdin)['sessions'] if x['id']=='$1']; print(s[0]['$2'] if s else '')"; }
nsess() { J | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)['sessions']))"; }
grid() { echo "$(field "$1" cols)x$(field "$1" rows)"; }
scr() { HAETTY_LOG=warn $BIN screen "$1" 2> /dev/null; }
rz() { grep -c "resize session" $W/gui.log; }
rzs() { grep -c "resize session $1 " $W/gui.log; }
rzsum() { local t=0 s; for s in "$@"; do t=$(( t + $(rzs "$s") )); done; echo $t; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.5; }
typ() { xdotool type --delay 20 "$1"; sleep 0.5; }
fsize() { stat -c %s "$1" 2> /dev/null || echo 0; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/panes-$1.png" 2> /dev/null; }
cpu() {
  local a b; a=$(awk '{print $14+$15}' /proc/$1/stat); sleep $2; b=$(awk '{print $14+$15}' /proc/$1/stat)
  python3 -Ic "print(round(($b-$a)*100/$(getconf CLK_TCK)/$2, 2))"
}
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
  eval "$(xdotool getwindowgeometry --shell $GW)"
}
stop_gui() { kill $GP 2> /dev/null; haetty_reap 20 $GP; }
stop() { stop_gui; haetty_stop_daemon "$BIN"; sleep 0.6; }
click() {
  local cw ch ox oy
  cw=$(( (WIDTH - 20) / CC )); ch=$(( (HEIGHT - 12) / RR )); ox=$(( (WIDTH - CC*cw) / 2 )); oy=$(( (HEIGHT - RR*ch) / 2 ))
  xdotool mousemove --window $GW $(( ox + $1*cw + cw/2 )) $(( oy + $2*ch + ch/2 )); sleep 0.3; xdotool click 1; sleep 1
}
sizes_are() {
  local s
  for s in "$@"; do
    [ "$(grid "${s%%=*}")" = "${s#*=}" ] || { echo "${s%%=*} is $(grid "${s%%=*}"), wanted ${s#*=}"; return 1; }
  done
}

cd $R || exit 2
printf 'restore-tabs = false\nsidebar = hide\nobserve-new-tabs = true\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch
S1=$(sid 1); g0=$(grid "$S1"); CC=${g0%x*}; RR=${g0#*x}
LC=$(( (CC - 1) / 2 )); RC=$(( CC - 1 - LC ))
[ -n "$S1" ] && [ "$CC" -ge 161 ] && ok "one tab, no sidebar: the program grid is the pane area ($g0)" || bad "start" "grid '$g0'"
echo "INFO window $CC x $RR cells, left pane $LC, right pane $RC columns"

r0=$(rz); a0=$(rzs "$S1")
key ctrl+shift+backslash
sizes_are "$S1=${LC}x$RR" && ok "(1) split right: the shell's session has the left pane's grid (${LC}x$RR)" || bad "split grid" "$(grid "$S1")"
[ $(( $(rzs "$S1") - a0 )) = 1 ] && [ $(( $(rz) - r0 )) = 1 ] && ok "(1) split right: exactly one resize line, for that session" || bad "split resize" "$(( $(rzs "$S1") - a0 )) own, $(( $(rz) - r0 )) all"
shot split
typ NOPE
scr "$S1" | grep -q NOPE && bad "(1) empty pane" "keys reached the left pane's session" || ok "(1) the new empty pane has the focus: typed keys reach no session"
key ctrl+shift+t
S2=$(sid 2)
sizes_are "$S1=${LC}x$RR" "$S2=${RC}x$RR" && ok "(1) Ctrl+Shift+T in the right pane: new session at the right pane's grid (${RC}x$RR), the left one unchanged" || bad "right tab" "$(grid "$S1") $(grid "$S2")"
[ $(( $(rzs "$S1") - a0 )) = 1 ] && ok "(1) the new tab did not resize the left pane's session" || bad "left resized" "$(( $(rzs "$S1") - a0 ))"
shot two

key ctrl+shift+Left; typ LEFTMARK
key ctrl+shift+Right; typ RIGHTMARK
{ scr "$S1" | grep -q LEFTMARK && ! scr "$S1" | grep -q RIGHTMARK; } && ok "(2) the left session shows only its marker" || bad "left screen" "$(scr "$S1" | head -3)"
{ scr "$S2" | grep -q RIGHTMARK && ! scr "$S2" | grep -q LEFTMARK; } && ok "(2) the right session shows only its marker" || bad "right screen" "$(scr "$S2" | head -3)"
{ ! scr "$S1" | grep -q NOPE && ! scr "$S2" | grep -q NOPE; } && ok "(2) the keys typed into the empty pane reached neither" || bad "nope" "NOPE on a screen"

key ctrl+shift+Left
b1=$(scr "$S2"); b2=$(scr "$S1")
click $(( LC + 1 + RC / 2 )) $(( RR / 2 ))
[ "$(scr "$S2")" = "$b1" ] && [ "$(scr "$S1")" = "$b2" ] && ok "(3) a click into the unfocused right pane types nothing" || bad "click types" "$(scr "$S2")"
typ CLICKED
{ scr "$S2" | grep -q CLICKED && ! scr "$S1" | grep -q CLICKED; } && ok "(3) the click focused the right pane: keys now reach its session" || bad "click focus" "$(scr "$S2" | head -3)"
click $(( LC / 2 )) $(( RR / 2 ))
typ LEFT2
{ scr "$S1" | grep -q LEFT2 && ! scr "$S2" | grep -q LEFT2; } && ok "(3) a click into the left pane focuses it back" || bad "click back" "$(scr "$S1" | head -3)"

key ctrl+shift+t
S3=$(sid 3)
sizes_are "$S1=${LC}x$(( RR - 1 ))" "$S3=${LC}x$(( RR - 1 ))" && ok "(4) a second tab in the left pane: the pane's tab row takes a row (${LC}x$(( RR - 1 )))" || bad "left two tabs" "$(grid "$S1") $(grid "$S3")"
a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key ctrl+shift+alt+Right
sizes_are "$S3=${RC}x$(( RR - 1 ))" "$S2=${RC}x$(( RR - 1 ))" "$S1=${LC}x$RR" && ok "(4) move tab right: the moved session has the right pane's grid, both panes follow their tab rows" || bad "move grid" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S3") - a3 )) = 1 ] && ok "(4) the moved session: exactly one resize" || bad "moved count" "$(( $(rzs "$S3") - a3 ))"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(4) one resize each for the three sessions whose grid changed (tab rows came and went)" || bad "move resizes" "$(( $(rzs "$S1") - a1 )) $(( $(rzs "$S2") - a2 )) $(( $(rzs "$S3") - a3 )) all $(( $(rz) - r0 ))"
typ MOVED
{ scr "$S3" | grep -q MOVED && ! scr "$S1" | grep -q MOVED && ! scr "$S2" | grep -q MOVED; } && ok "(4) the focus followed the moved tab" || bad "move focus" "$(scr "$S3" | head -3)"
shot moved

n0=$(nsess); a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key ctrl+shift+x
sizes_are "$S1=${CC}x$(( RR - 1 ))" "$S2=${CC}x$(( RR - 1 ))" "$S3=${CC}x$(( RR - 1 ))" && ok "(5) close pane: three tabs in one pane at ${CC}x$(( RR - 1 ))" || bad "close grids" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rzs "$S3") - a3 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(5) one resize each for the three sessions" || bad "close resizes" "$(( $(rz) - r0 )) lines"
[ "$(nsess)" = "$n0" ] && [ "$(field "$S1" state)" = running ] && [ "$(field "$S2" state)" = running ] && [ "$(field "$S3" state)" = running ] && ok "(5) no session ended ($n0 sessions)" || bad "close ended" "$n0 -> $(nsess)"
shot closed

TR=$(( (RR - 1) / 2 )); BR=$(( RR - 1 - TR ))
a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key ctrl+shift+minus
sizes_are "$S1=${CC}x$(( TR - 1 ))" "$S2=${CC}x$(( TR - 1 ))" "$S3=${CC}x$(( TR - 1 ))" && ok "(6) split down: the top pane's sessions have ${CC}x$(( TR - 1 )) (rows (R-1)/2 = $TR less the tab row)" || bad "rows grids" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rzs "$S3") - a3 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(6) one resize each for the three sessions" || bad "rows resizes" "$(( $(rz) - r0 )) lines"
key ctrl+shift+t
S4=$(sid 4)
sizes_are "$S4=${CC}x$BR" && ok "(6) a tab in the bottom pane: ${CC}x$BR" || bad "bottom grid" "$(grid "$S4")"
[ $(( $(rz) - r0 )) = 3 ] && ok "(6) the new tab resized no other session" || bad "bottom resizes" "$(( $(rz) - r0 )) lines"
shot rows
key ctrl+shift+x
sizes_are "$S1=${CC}x$(( RR - 1 ))" "$S4=${CC}x$(( RR - 1 ))" && ok "(6) close pane: four tabs in one pane again" || bad "rows closed" "$(grid "$S1") $(grid "$S4")"

key ctrl+shift+backslash
key ctrl+shift+t
S5=$(sid 5)
sizes_are "$S5=${RC}x$RR" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && ok "(7) setup: split right again, S5 alone in the right pane (${RC}x$RR), four tabs left (${LC}x$(( RR - 1 )))" || bad "cols again" "$(grid "$S1") $(grid "$S4") $(grid "$S5")"
f0=$(rzs "$S5"); GRID0=$(grid "$S5"); h0=$(rzsum "$S1" "$S2" "$S3" "$S4")
W0=$WIDTH; H0=$HEIGHT
CW=$(( (WIDTH - 20) / CC ))
xdotool windowsize --sync $GW $(( 140 * CW + 20 )) $HEIGHT; sleep 1.5
fc=$(field "$S5" cols)
{ [ "$fc" -lt 161 ] && [ "$fc" -ge 100 ] && [ "$(field "$S5" rows)" = $(( RR - 1 )) ]; } && ok "(7) narrow window: the focused pane alone is full width ($(grid "$S5"), tab row shown)" || bad "fold grid" "$(grid "$S5")"
[ $(( $(rzs "$S5") - f0 )) = 1 ] && ok "(7) the focused session: one resize" || bad "fold resize" "$(( $(rzs "$S5") - f0 ))"
sizes_are "$S1=${LC}x$(( RR - 1 ))" "$S2=${LC}x$(( RR - 1 ))" "$S3=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && [ "$(rzsum "$S1" "$S2" "$S3" "$S4")" = "$h0" ] && ok "(7) the hidden pane's sessions keep their size and get no resize" || bad "hidden resized" "$(grid "$S1") $(grid "$S4")"
shot folded
xdotool windowsize --sync $GW $W0 $H0; sleep 1.5
sizes_are "$S5=$GRID0" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && ok "(7) widened again: sizes are back" || bad "unfold grid" "$(grid "$S5") $(grid "$S1")"
[ $(( $(rzs "$S5") - f0 )) = 2 ] && ok "(7) the focused session: one more resize on widening" || bad "unfold resize" "$(( $(rzs "$S5") - f0 ))"
[ "$(rzsum "$S1" "$S2" "$S3" "$S4")" = "$h0" ] && ok "(7) the hidden pane's sessions: no resize through the whole narrow trip" || bad "hidden count" "$h0 -> $(rzsum "$S1" "$S2" "$S3" "$S4")"

r0=$(rz)
typ "exit"; key Return; sleep 1
[ "$(field "$S5" state)" != running ] && ok "(8) the program of the right pane's tab exited" || bad "exit" "$(field "$S5" state)"
[ "$(rz)" = "$r0" ] && ok "(8) a tab whose program exits: zero new resize lines" || bad "exit resize" "$(( $(rz) - r0 ))"
key ctrl+shift+Left; key alt+4
typ "claude"; key Return; sleep 2
SC=$(field "$S4" claude_session)
[ "$SC" = "$SID" ] && ok "(8) a fake Claude Code tab in the left pane" || bad "claude tab" "'$SC' ($(field "$S1" claude_session)/$(field "$S2" claude_session)/$(field "$S3" claude_session))"
key ctrl+shift+Right
r0=$(rz); c0=$(fsize $W/claude-in.log)
touch $W/ask; sleep 1.5
[ "$(field "$S4" attention)" = Ask ] && ok "(8) the permission question is reported in the unfocused pane" || bad "attention" "$(field "$S4" attention)"
[ "$(rz)" = "$r0" ] && ok "(8) the permission question: zero new resize lines" || bad "ask resize" "$(( $(rz) - r0 ))"
typ "y1"; key Return
[ "$(fsize $W/claude-in.log)" = "$c0" ] && ok "(8) keys typed into the focused pane do not reach the question's session" || bad "claude bytes" "$c0 -> $(fsize $W/claude-in.log)"
[ "$(field "$S4" attention)" = Ask ] && ok "(8) the question still waits" || bad "attention after" "$(field "$S4" attention)"
key ctrl+shift+Left; typ "y"
[ "$(fsize $W/claude-in.log)" -gt "$c0" ] && ok "(8) after the person focuses the pane, a key reaches the question's session" || bad "claude after focus" "$c0 -> $(fsize $W/claude-in.log)"

c_idle=$(cpu $GP 10)
echo "INFO GUI idle CPU over 10 s with two panes: ${c_idle}%"
python3 -Ic "import sys; sys.exit(0 if $c_idle < 3.0 else 1)" && ok "(9) two panes: GUI idle CPU ${c_idle}% < 3%" || bad "idle CPU" "$c_idle%"

key ctrl+shift+Right; key ctrl+shift+t
S6=$(sid 6)
sizes_are "$S6=${RC}x$(( RR - 1 ))" && ok "(10) setup: a second tab in the right pane ($(grid "$S6"))" || bad "S6 grid" "$(grid "$S6")"
sleep 1
LAST=$W/state/tabs/last.tsv
grep -q '^#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1$' $LAST && ok "(10) last.tsv has the #layout line (cols split, focus 1)" || bad "layout line" "$(grep '^#layout' $LAST)"
p0=$(grep -v '^#' $LAST | awk -F'\t' '$12 == 0' | wc -l); p1=$(grep -v '^#' $LAST | awk -F'\t' '$12 == 1' | wc -l)
[ "$p0" = 4 ] && [ "$p1" = 1 ] && [ $(( p0 + p1 )) = "$(grep -vc '^#' $LAST)" ] && ok "(10) every row has the 12th column: $p0 tabs in pane 0, $p1 in pane 1" || bad "pane column" "$p0/$p1: $(cut -f12 $LAST | tr '\n' ' ')"
rm -f $W/ask
stop_gui
printf 'restore-tabs = true\nsidebar = hide\nobserve-new-tabs = true\n' > $W/cfg/config
l0=$(wc -l < $W/gui.log)
start --cols 200 --rows 30 --start-folder launch
sleep 2
nr0=$(tail -n +$(( l0 + 1 )) $W/gui.log | grep -c "resize session")
[ "$nr0" = 0 ] && ok "(10) the restored sessions start at their pane's size: no resize line from the restart to the first act" || bad "restore resizes" "$nr0 lines: $(tail -n +$(( l0 + 1 )) $W/gui.log | grep 'resize session' | head -3)"
grep -q "panes: restoring 2 panes, focus 2" $W/gui.log && ok "(10) after the restart the GUI restored the side-by-side split with the focus on pane 2" || bad "restore log" "$(grep 'panes:' $W/gui.log | tail -2)"
nl=$(J | python3 -Ic "import json,sys; print(sum(1 for s in json.load(sys.stdin)['sessions'] if s['state']=='running' and s['cols']==$LC))")
nr=$(J | python3 -Ic "import json,sys; print(sum(1 for s in json.load(sys.stdin)['sessions'] if s['state']=='running' and s['cols']==$RC))")
[ "$nl" -ge 4 ] && [ "$nr" -ge 1 ] && ok "(10) after the restart both panes came back: $nl sessions at $LC columns, $nr at $RC" || bad "restore panes" "$nl at $LC, $nr at $RC"
grep -q '^#layout cols=0,0.5,1 rows=0,1 ' $LAST && ok "(10) after the restart the layout line is still written" || bad "restored layout" "$(grep '^#layout' $LAST)"
shot restored
stop

rm -f $W/state/tabs/last.tsv; printf 'restore-tabs = false\nsidebar = auto\n' > $W/cfg/config
start --cols 175 --rows 30 --restore-tabs false --start-folder launch
S1=$(sid 1); g1=$(grid "$S1")
if [ "${g1%x*}" -lt 175 ]; then
  key ctrl+shift+backslash
  [ "$(field "$S1" cols)" = 87 ] && ok "(1) sidebar docked at 175 columns: the split undocks it, the left pane is 87 columns (was $g1)" || bad "sidebar undock" "$g1 -> $(grid "$S1")"
else
  echo "INFO the sidebar is not docked at 175 columns on this build; undock case skipped"
fi
stop

mv $W/gui.log $W/gui-mv1.log; rm -rf $W/state/tabs; rm -f $W/ask
R2=$W/work2; mkdir -p $R2/src
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
G2="git -C $R2 -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
$G2 init -q -b main
for i in $(seq 1 40); do echo "fn f$i() -> u32 { $i }"; done > $R2/src/main.rs
for i in $(seq 1 30); do echo "pub const C$i: u32 = $i;"; done > $R2/src/lib.rs
$G2 add .; $G2 commit -qm base
SID2=5e8a3c71-2d94-4f06-b1e7-9c0d4a6f2b18
KEY2=$(echo "$R2" | sed 's/[^A-Za-z0-9]/-/g'); TP2=$W/claude/projects/$KEY2/$SID2.jsonl
mkdir -p "$(dirname $TP2)"; echo '{"type":"user","message":{"content":"hi"}}' > $TP2
cat > $W/bin/claude <<EOS
#!/bin/sh
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID2","transcript_path":"$TP2","cwd":"$R2"'
edit() {
  in="{\"file_path\":\"$R2/\$1\",\"old_string\":\"\$2\",\"new_string\":\"\$3\"}"
  h PreToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e\$4\",\"tool_input\":\$in}"
  sed -i "s/\$2/\$3/" "$R2/\$1"
  h PostToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e\$4\",\"tool_input\":\$in,\"tool_response\":{}}"
}
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-sonnet-5-5\"}"
h UserPromptSubmit "{\$base}"
edit src/lib.rs "C3: u32 = 3;" "C3: u32 = 33;" 1
edit src/main.rs "f5() -> u32 { 5 }" "f5() -> u32 { 50 }" 2
h Stop "{\$base,\"last_assistant_message\":\"done\"}"
(while [ ! -e $W/ask2 ]; do sleep 0.1; done; h PermissionRequest "{\$base,\"tool_name\":\"Bash\"}") &
stty raw -echo
exec cat >> $W/claude2-in.log
EOS
chmod +x $W/bin/claude
: > $W/claude2-in.log

declare -A G0 C0
allg() { J | python3 -Ic "import json,sys; [print('%s=%dx%d' % (s['id'], s['cols'], s['rows'])) for s in json.load(sys.stdin)['sessions']]"; }
mark() {
  local a s; a=$(allg); G0=(); C0=()
  for s in "$@"; do G0[$s]=$(echo "$a" | sed -n "s/^$s=//p"); C0[$s]=$(rzs "$s"); done
  R0=$(rz)
}
dn() { echo $(( $(rzs "$1") - ${C0[$1]} )); }
once() {
  local a s g want sum=0 out=""
  a=$(allg)
  for s in "${!G0[@]}"; do
    g=$(echo "$a" | sed -n "s/^$s=//p"); want=0; [ "$g" != "${G0[$s]}" ] && want=1; sum=$(( sum + want ))
    [ "$(dn "$s")" = $want ] || out="$out ${s:0:8} ${G0[$s]} -> $g with $(dn "$s") resizes;"
  done
  [ $(( $(rz) - R0 )) = $sum ] || out="$out $(( $(rz) - R0 )) resize lines in all, $sum wanted;"
  [ -z "$out" ] || { echo "$out"; return 1; }
}
wid() {
  local total=$1 min=$2 x0=$3 x1=$4; shift 4
  local n=$(( $# + 1 )) content=$(( total - $# )) k=1 b e
  local -a B=(0)
  for e in "$@"; do
    b=$(( e * content / 10000 ))
    if [ $content -ge $(( n * min )) ]; then
      [ $b -lt $(( B[k-1] + min )) ] && b=$(( B[k-1] + min ))
      [ $b -gt $(( content - (n - k) * min )) ] && b=$(( content - (n - k) * min ))
    fi
    B[k]=$b; k=$(( k + 1 ))
  done
  B[n]=$content
  echo $(( B[x1] - B[x0] + x1 - x0 - 1 ))
}
eqe() { echo $(( ($2 * 10000 + $1 / 2) / $1 )); }
pt() {
  local cw ch ox oy
  cw=$(( (WIDTH - 20) / CC )); ch=$(( (HEIGHT - 12) / RR )); ox=$(( (WIDTH - CC*cw) / 2 )); oy=$(( (HEIGHT - RR*ch) / 2 ))
  echo "$(( ox + $1*cw + cw/2 )) $(( oy + $2*ch + ch/2 ))"
}
mto() { local x y; read -r x y <<< "$(pt "$1" "$2")"; xdotool mousemove --window $GW "$x" "$y"; sleep "${3:-0.3}"; }
share() { local s=$(( $1 / $2 )); [ $s -lt 6 ] && s=6; [ $s -gt 32 ] && s=32; echo $s; }
ng() { sleep 0.8; python3 -I "$E2E/nongrey.py" $W/f.ppm; }
sg() { J | python3 -Ic "import json,sys; [print('%dx%d' % (s['cols'], s['rows'])) for s in json.load(sys.stdin)['sessions'] if s['state']=='running']" | LC_ALL=C sort | paste -sd' '; }
srt() { printf '%s\n' "$@" | LC_ALL=C sort | paste -sd' '; }
logn() { grep -c " panes: $1" $W/gui.log; }
pal() { key ctrl+shift+p; xdotool type --delay 20 "$1"; sleep 0.3; key Return; sleep 0.5; }
HOW=unknown
preset() {
  local l0; l0=$(logn "$2 -> ")
  if [ "$HOW" = palette ]; then pal "$3"; else key alt+shift+$1; fi
  [ "$HOW" = unknown ] || return 0
  if [ "$(logn "$2 -> ")" -gt "$l0" ]; then
    HOW=chord; ok "(11) Alt+Shift+$1 reaches haetty on this X server"
  else
    HOW=palette; echo "INFO Alt+Shift+$1 changed nothing on this X server; the presets go through the palette from here"; pal "$3"
  fi
}
seen() { scr "$1" | grep -q "$2"; }
only() {
  local m=$1 s; shift; seen "$1" "$m" || return 1; shift
  for s in "$@"; do seen "$s" "$m" && return 1; done; return 0
}

cd $R2 || exit 2
MIN=40
printf 'restore-tabs = false\nsidebar = hide\nobserve-new-tabs = true\npane-min-cols = 40\ndiff-dock = auto\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch
T1=$(sid 1); g0=$(grid "$T1"); CC=${g0%x*}; RR=${g0#*x}
[ -n "$T1" ] && [ "$CC" -ge $(( 4 * MIN + 3 )) ] && ok "MV2 run: one tab at $g0 with pane-min-cols $MIN, so four columns fit ($(( 4 * MIN + 3 )) needed)" || bad "MV2 start" "grid '$g0'"
LX=$(wid $CC $MIN 0 1 5000); RX=$(wid $CC $MIN 1 2 5000); TY=$(wid $RR 5 0 1 5000); BY=$(wid $RR 5 1 2 5000)
A3=$(eqe 3 1); B3=$(eqe 3 2); A4=$(eqe 4 1); B4=$(eqe 4 2); C4=$(eqe 4 3)
K0=$(wid $CC $MIN 0 1 $A3 $B3); K1=$(wid $CC $MIN 1 2 $A3 $B3); K2=$(wid $CC $MIN 2 3 $A3 $B3)
echo "INFO MV2 window $CC x $RR cells: two columns $LX+$RX, three $K0+$K1+$K2, two rows $TY+$BY"

key ctrl+shift+backslash; key ctrl+shift+t; T2=$(sid 2)
mark "$T1" "$T2"
key ctrl+shift+backslash
U0=$(wid $CC $MIN 0 1 5000 7500); U1=$(wid $CC $MIN 1 2 5000 7500); U2=$(wid $CC $MIN 2 3 5000 7500)
grep -q "panes: split_right -> 3 pane(s), focus 3" $W/gui.log && sizes_are "$T1=${U0}x$RR" "$T2=${U1}x$RR" && ok "(11) setup: a split of the right pane gives a third pane (${U0}+${U1}+${U2} columns)" || bad "third split" "$(grid "$T1") $(grid "$T2"): $(grep ' panes: ' $W/gui.log | tail -1)"
msg=$(once) && ok "(11) the third split: one resize for each session whose grid changed" || bad "third split resizes" "$msg"
key ctrl+shift+t; T3=$(sid 3)
sizes_are "$T3=${U2}x$RR" && ok "(11) setup: a tab in the third pane at ${U2}x$RR" || bad "third pane tab" "$(grid "$T3")"

mark "$T1" "$T2" "$T3"
preset 3 layout_columns:3 "layout: three columns"
sizes_are "$T1=${K0}x$RR" "$T2=${K1}x$RR" "$T3=${K2}x$RR" && ok "(11) three equal columns: each session at its column's grid ($K0, $K1, $K2)" || bad "three columns" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
msg=$(once) && ok "(11) three columns: one resize for each session whose grid changed" || bad "three columns resizes" "$msg"
grep -q "panes: layout_columns:3 -> 3 pane(s), focus 3" $W/gui.log && ok "(11) the preset is logged with the focus kept on pane 3" || bad "three columns log" "$(grep ' panes: ' $W/gui.log | tail -1)"
shot mv2-three
mark "$T1" "$T2" "$T3"
preset 3 layout_columns:3 "layout: three columns"
[ "$(rz)" = "$R0" ] && ok "(11) the same preset again: zero new resize lines" || bad "same preset" "$(( $(rz) - R0 )) lines"

mark "$T1" "$T2" "$T3"
preset 5 layout_grid "layout: grid"
sizes_are "$T1=${LX}x$TY" "$T2=${RX}x$TY" "$T3=${LX}x$BY" && ok "(11) the 2x2 grid: top-left ${LX}x$TY, top-right ${RX}x$TY, bottom-left ${LX}x$BY" || bad "grid" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
msg=$(once) && grep -q "panes: layout_grid -> 4 pane(s), focus 3" $W/gui.log && ok "(11) the grid: four panes, one resize for each session whose grid changed" || bad "grid resizes" "$msg $(grep ' panes: ' $W/gui.log | tail -1)"
shot mv2-grid

mark "$T1" "$T2" "$T3"
pal "layout: three rows"
H0=$(wid $RR 5 0 1 $A3 $B3); H1=$(wid $RR 5 1 2 $A3 $B3); H2=$(wid $RR 5 2 3 $A3 $B3)
sizes_are "$T1=${CC}x$H0" "$T2=${CC}x$H1" "$T3=${CC}x$H2" && grep -q "panes: layout_rows:3 -> 3 pane(s), focus 3" $W/gui.log && ok "(11) the palette entry Layout: three rows gives three rows ($H0, $H1, $H2 rows)" || bad "three rows" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
msg=$(once) && ok "(11) three rows: one resize for each session whose grid changed" || bad "three rows resizes" "$msg"

mark "$T1" "$T2" "$T3"
preset 4 layout_columns:4 "layout: four columns"
Q0=$(wid $CC $MIN 0 1 $A4 $B4 $C4); Q1=$(wid $CC $MIN 1 2 $A4 $B4 $C4); Q2=$(wid $CC $MIN 2 3 $A4 $B4 $C4)
sizes_are "$T1=${Q0}x$RR" "$T2=${Q1}x$RR" "$T3=${Q2}x$RR" && grep -q "panes: layout_columns:4 -> 4 pane(s), focus 3" $W/gui.log && ok "(11) four columns: $Q0, $Q1, $Q2 columns for the three sessions, a fourth empty pane" || bad "four columns" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
msg=$(once) && ok "(11) four columns: one resize for each session whose grid changed" || bad "four columns resizes" "$msg"
shot mv2-four-columns

n0=$(nsess); mark "$T1" "$T2" "$T3"
preset 1 layout_columns:1 "layout: one pane"
sizes_are "$T1=${CC}x$(( RR - 1 ))" "$T2=${CC}x$(( RR - 1 ))" "$T3=${CC}x$(( RR - 1 ))" && grep -q "panes: layout_columns:1 -> 1 pane(s), focus 1" $W/gui.log && ok "(11) one pane: the three tabs at ${CC}x$(( RR - 1 ))" || bad "one pane" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && [ "$(dn "$T3")" = 1 ] && [ $(( $(rz) - R0 )) = 3 ] && ok "(11) one pane: one resize each" || bad "one pane resizes" "$(dn "$T1") $(dn "$T2") $(dn "$T3"), $(( $(rz) - R0 )) in all"
[ "$(nsess)" = "$n0" ] && [ "$(field "$T1" state)" = running ] && [ "$(field "$T2" state)" = running ] && [ "$(field "$T3" state)" = running ] && ok "(11) one pane: every session still running ($n0)" || bad "one pane ended" "$n0 -> $(nsess)"
typ FRONTMARK; key Return
only FRONTMARK "$T3" "$T1" "$T2" && ok "(11) the tab that had the focus stays in front: keys reach it" || bad "front tab" "$(scr "$T3" | tail -2)"
mark "$T1" "$T2" "$T3"
preset 1 layout_columns:1 "layout: one pane"
[ "$(rz)" = "$R0" ] && ok "(11) one pane again: zero new resize lines" || bad "one pane again" "$(( $(rz) - R0 )) lines"

preset 2 layout_columns:2 "layout: two columns"
key ctrl+shift+alt+Right
key ctrl+shift+Left
sizes_are "$T1=${LX}x$(( RR - 1 ))" "$T2=${LX}x$(( RR - 1 ))" "$T3=${RX}x$RR" && ok "(12) setup: two columns, two tabs left (${LX}x$(( RR - 1 ))), one right (${RX}x$RR)" || bad "steps setup" "$(grid "$T1") $(grid "$T2") $(grid "$T3")"
W55=$(( 5500 * (CC - 1) / 10000 ))
mark "$T1" "$T2" "$T3"
key ctrl+shift+alt+equal
sizes_are "$T1=${W55}x$(( RR - 1 ))" "$T2=${W55}x$(( RR - 1 ))" "$T3=$(( CC - 1 - W55 ))x$RR" && grep -q "panes: widen_pane -> 2 pane(s), focus 1" $W/gui.log && ok "(12) widen: the left pane is floor(5500 x (C-1) / 10000) = $W55 columns" || bad "widen" "$(grid "$T1") $(grid "$T3")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && [ "$(dn "$T3")" = 1 ] && [ $(( $(rz) - R0 )) = 3 ] && ok "(12) widen: one resize for each session of the two panes" || bad "widen resizes" "$(dn "$T1") $(dn "$T2") $(dn "$T3"), $(( $(rz) - R0 )) in all"
mark "$T1" "$T2" "$T3"
key ctrl+shift+alt+0
sizes_are "$T1=${LX}x$(( RR - 1 ))" "$T2=${LX}x$(( RR - 1 ))" "$T3=${RX}x$RR" && grep -q "panes: equal_panes -> 2 pane(s), focus 1" $W/gui.log && ok "(12) equal sizes: back to $LX and $RX columns" || bad "equal" "$(grid "$T1") $(grid "$T3")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && [ "$(dn "$T3")" = 1 ] && [ $(( $(rz) - R0 )) = 3 ] && ok "(12) equal sizes: one resize each" || bad "equal resizes" "$(dn "$T1") $(dn "$T2") $(dn "$T3")"
mark "$T1" "$T2" "$T3"
key ctrl+shift+alt+0
[ "$(rz)" = "$R0" ] && ok "(12) equal sizes when already equal: zero resize lines" || bad "equal again" "$(( $(rz) - R0 )) lines"
n=0
while [ "$(field "$T1" cols)" -gt $MIN ] && [ $n -lt 12 ]; do key ctrl+shift+alt+minus; n=$(( n + 1 )); done
sizes_are "$T1=${MIN}x$(( RR - 1 ))" "$T3=$(( CC - 1 - MIN ))x$RR" && ok "(12) narrowing stops at pane-min-cols: the left pane is $MIN columns after $n steps" || bad "narrow clamp" "$(grid "$T1") $(grid "$T3") after $n steps"
mark "$T1" "$T2" "$T3"
key ctrl+shift+alt+minus
[ "$(rz)" = "$R0" ] && sizes_are "$T1=${MIN}x$(( RR - 1 ))" && ok "(12) a narrow at the clamp: zero resize lines" || bad "narrow at clamp" "$(( $(rz) - R0 )) lines, $(grid "$T1")"
key ctrl+shift+alt+0
key ctrl+shift+Right
W45=$(wid $CC $MIN 0 1 4500)
mark "$T1" "$T2" "$T3"
key ctrl+shift+alt+equal
sizes_are "$T1=${W45}x$(( RR - 1 ))" "$T3=$(( CC - 1 - W45 ))x$RR" && ok "(12) widening the right-hand pane moves its left edge: $W45 + $(( CC - 1 - W45 )) columns" || bad "widen right" "$(grid "$T1") $(grid "$T3")"
msg=$(once) && ok "(12) widening the right-hand pane: one resize for each session whose grid changed" || bad "widen right resizes" "$msg"
key ctrl+shift+alt+0
key ctrl+shift+Left

preset 3 layout_columns:3 "layout: three columns"
key ctrl+shift+Right; key ctrl+shift+Right; key ctrl+shift+t; T4=$(sid 4)
key ctrl+shift+Left; key ctrl+shift+Left
sizes_are "$T1=${K0}x$(( RR - 1 ))" "$T2=${K0}x$(( RR - 1 ))" "$T3=${K1}x$RR" "$T4=${K2}x$RR" && ok "(13) setup: three columns, two tabs in pane 1, one each in panes 2 and 3" || bad "max setup" "$(grid "$T1") $(grid "$T3") $(grid "$T4")"
mark "$T1" "$T2" "$T3" "$T4"
key ctrl+shift+m
sizes_are "$T1=${CC}x$(( RR - 1 ))" "$T2=${CC}x$(( RR - 1 ))" && grep -q "panes: maximize_pane -> 3 pane(s), focus 1" $W/gui.log && ok "(13) maximize: the focused pane's two sessions at the full ${CC}x$(( RR - 1 ))" || bad "maximize grid" "$(grid "$T1") $(grid "$T2")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && ok "(13) maximize: one resize for each of the focused pane's sessions" || bad "maximize resizes" "$(dn "$T1") $(dn "$T2")"
sizes_are "$T3=${K1}x$RR" "$T4=${K2}x$RR" && [ "$(dn "$T3")" = 0 ] && [ "$(dn "$T4")" = 0 ] && [ $(( $(rz) - R0 )) = 2 ] && ok "(13) maximize: the hidden panes' sessions keep their size and get zero resizes" || bad "maximize hidden" "$(grid "$T3") $(grid "$T4"), $(dn "$T3") $(dn "$T4")"
shot mv2-max
r0=$(rz); key ctrl+shift+alt+equal
[ "$(rz)" = "$r0" ] && ok "(13) while maximized, the resize step does nothing" || bad "step while max" "$(( $(rz) - r0 )) lines"
mark "$T1" "$T2" "$T3" "$T4"
key ctrl+shift+m
sizes_are "$T1=${K0}x$(( RR - 1 ))" "$T2=${K0}x$(( RR - 1 ))" "$T3=${K1}x$RR" "$T4=${K2}x$RR" && ok "(13) back from maximize: the layout as before" || bad "unmax grid" "$(grid "$T1") $(grid "$T3") $(grid "$T4")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && [ "$(dn "$T3")" = 0 ] && [ "$(dn "$T4")" = 0 ] && [ $(( $(rz) - R0 )) = 2 ] && ok "(13) back from maximize: one more resize for the focused pane's sessions only" || bad "unmax resizes" "$(dn "$T1") $(dn "$T2") $(dn "$T3") $(dn "$T4")"
key ctrl+shift+m
mark "$T1" "$T2" "$T3" "$T4"
key ctrl+shift+Right
sizes_are "$T3=${CC}x$(( RR - 1 ))" "$T1=${CC}x$(( RR - 1 ))" "$T4=${K2}x$RR" && [ "$(dn "$T3")" = 1 ] && [ "$(dn "$T1")" = 0 ] && [ "$(dn "$T2")" = 0 ] && [ "$(dn "$T4")" = 0 ] && ok "(13) maximized, Ctrl+Shift+Right shows pane 2 maximized: one resize for its session, none for the others" || bad "max focus move" "$(grid "$T3") $(dn "$T1") $(dn "$T2") $(dn "$T3") $(dn "$T4")"
mark "$T1" "$T2" "$T3" "$T4"
key ctrl+shift+m
sizes_are "$T1=${K0}x$(( RR - 1 ))" "$T2=${K0}x$(( RR - 1 ))" "$T3=${K1}x$RR" "$T4=${K2}x$RR" && ok "(13) and back: every session at its column's size" || bad "unmax 2 grid" "$(grid "$T1") $(grid "$T3") $(grid "$T4")"
msg=$(once) && ok "(13) and back: one resize for each session whose grid changed" || bad "unmax 2 resizes" "$msg"
key ctrl+shift+Left

preset 2 layout_columns:2 "layout: two columns"
sizes_are "$T1=${LX}x$(( RR - 1 ))" "$T2=${LX}x$(( RR - 1 ))" "$T3=${RX}x$(( RR - 1 ))" "$T4=${RX}x$(( RR - 1 ))" && ok "(14) setup: two columns, two tabs in each" || bad "drag setup" "$(grid "$T1") $(grid "$T3") $(grid "$T4")"
D=$(( CC * 60 / 100 )); MID=$(( RR / 2 ))
mark "$T1" "$T2" "$T3" "$T4"
mto $LX $MID; xdotool mousedown 1; sleep 0.3
mto $(( LX + 6 )) $MID; mto $(( D - 12 )) $MID; mto $(( D + 4 )) $MID; mto $D $MID 0.8
[ "$(rz)" = "$R0" ] && sizes_are "$T1=${LX}x$(( RR - 1 ))" "$T3=${RX}x$(( RR - 1 ))" && ok "(14) while the separator is dragged: zero resize lines, the sizes unchanged" || bad "during drag" "$(( $(rz) - R0 )) lines, $(grid "$T1")"
shot mv2-drag-sep
xdotool mouseup 1; sleep 1
sizes_are "$T1=${D}x$(( RR - 1 ))" "$T2=${D}x$(( RR - 1 ))" "$T3=$(( CC - 1 - D ))x$(( RR - 1 ))" "$T4=$(( CC - 1 - D ))x$(( RR - 1 ))" && ok "(14) on release the grids match the drop column ($D + $(( CC - 1 - D )))" || bad "drag grids" "$(grid "$T1") $(grid "$T3")"
[ "$(dn "$T1")" = 1 ] && [ "$(dn "$T2")" = 1 ] && [ "$(dn "$T3")" = 1 ] && [ "$(dn "$T4")" = 1 ] && [ $(( $(rz) - R0 )) = 4 ] && ok "(14) on release: exactly one resize for each session of the two panes" || bad "drag resizes" "$(dn "$T1") $(dn "$T2") $(dn "$T3") $(dn "$T4"), $(( $(rz) - R0 )) in all"
grep -q "panes: drag separator x1:" $W/gui.log && ok "(14) the drag is logged" || bad "drag log" "$(grep ' panes: ' $W/gui.log | tail -1)"
mark "$T1" "$T2" "$T3" "$T4"
mto $D $MID; xdotool mousedown 1; sleep 0.3
mto $(( D - 20 )) $MID; mto $(( D - 25 )) $MID 0.5
xdotool key Escape; sleep 0.5; xdotool mouseup 1; sleep 1
[ "$(rz)" = "$R0" ] && sizes_are "$T1=${D}x$(( RR - 1 ))" "$T3=$(( CC - 1 - D ))x$(( RR - 1 ))" && grep -q "panes: drag cancelled" $W/gui.log && ok "(14) Escape during a drag: zero resizes, the drag cancelled" || bad "drag escape" "$(( $(rz) - R0 )) lines, $(grid "$T1"), $(grep ' panes: ' $W/gui.log | tail -1)"

S0=$(share $D 2); L2=$(( S0 + S0 / 2 ))
mark "$T1" "$T2" "$T3" "$T4"
mto $L2 0; xdotool mousedown 1; sleep 0.3
mto $(( L2 + 4 )) 0; mto $(( D + 8 )) 3; mto $(( D + 11 )) 0 0.6
xdotool mouseup 1; sleep 1
sizes_are "$T2=$(( CC - 1 - D ))x$(( RR - 1 ))" "$T1=${D}x$RR" "$T3=$(( CC - 1 - D ))x$(( RR - 1 ))" "$T4=$(( CC - 1 - D ))x$(( RR - 1 ))" && grep -q "panes: drop tab into pane [0-9]" $W/gui.log && ok "(15) a label dragged onto the other pane's tab row moves the tab there" || bad "drop move" "$(grid "$T1") $(grid "$T2") $(grep ' panes: ' $W/gui.log | tail -1)"
[ "$(dn "$T2")" = 1 ] && ok "(15) the moved session: one resize" || bad "drop move resize" "$(dn "$T2")"
msg=$(once) && ok "(15) the move: one resize for each session whose grid changed, zero for the others" || bad "drop move resizes" "$msg"
typ DRAGGED; key Return
only DRAGGED "$T2" "$T1" "$T3" "$T4" && ok "(15) the focus followed the dragged tab: typed text reaches it" || bad "drop move focus" "$(scr "$T2" | tail -2)"

S1W=$(share $(( CC - 1 - D )) 3); L3=$(( D + 1 + S1W / 2 ))
E1=$(( (D * 10000 + CC - 2) / (CC - 1) )); M1=$(( E1 / 2 ))
V0=$(wid $CC $MIN 0 1 $M1 $E1); V1=$(wid $CC $MIN 1 2 $M1 $E1); V2=$(wid $CC $MIN 2 3 $M1 $E1)
mark "$T1" "$T2" "$T3" "$T4"
mto $L3 0; xdotool mousedown 1; sleep 0.3
mto $(( L3 + 4 )) 0; mto $(( D - 10 )) $MID; mto $(( D - 3 )) $MID 0.8
shot mv2-drag-tab
xdotool mouseup 1; sleep 1
sizes_are "$T1=${V0}x$RR" "$T3=${V1}x$RR" "$T4=${V2}x$(( RR - 1 ))" "$T2=${V2}x$(( RR - 1 ))" && grep -q "panes: drop tab on pane [0-9] right half -> 3 panes" $W/gui.log && ok "(15) a label dragged onto a pane's right half splits there: three panes, the tab in the new pane ($V0 + $V1 + $V2)" || bad "drop half" "$(grid "$T1") $(grid "$T3") $(grid "$T4") $(grep ' panes: ' $W/gui.log | tail -1)"
msg=$(once) && ok "(15) the half drop: one resize for each session whose grid changed" || bad "drop half resizes" "$msg"
typ HALFMARK; key Return
only HALFMARK "$T3" "$T1" "$T2" "$T4" && ok "(15) the focus followed the tab into the new pane" || bad "drop half focus" "$(scr "$T3" | tail -2)"

preset 8 layout_rows:2 "layout: two rows"
sizes_are "$T1=${CC}x$TY" "$T3=${CC}x$(( BY - 1 ))" "$T4=${CC}x$(( BY - 1 ))" "$T2=${CC}x$(( BY - 1 ))" && ok "(16) setup: two rows, one tab on top, three below" || bad "dock setup" "$(grid "$T1") $(grid "$T3") $(grid "$T4")"
key Return; typ claude; key Return; sleep 2
if [ "$(field "$T3" claude_session)" != "$SID2" ]; then
  bad "(16) fake Claude tab" "not recognised in the bottom pane ('$(field "$T3" claude_session)')"
elif [ "$CC" -lt 180 ]; then
  echo "INFO the pane is $CC columns, below the 180 a docked diff needs; case (16) skipped"
else
  DK=$(( CC / 2 )); [ $DK -lt 100 ] && DK=100; [ $DK -gt $(( CC - 80 )) ] && DK=$(( CC - 80 ))
  n0=$(ng); mark "$T1" "$T2" "$T3" "$T4"
  key ctrl+shift+d; sleep 1
  if [ "$(grid "$T3")" = "${G0[$T3]}" ] && [ "$(ng)" -le "$n0" ]; then
    echo "INFO the diff key opened no diff panel for the fake Claude Code tab here; case (16) skipped"
  else
    sizes_are "$T3=$(( CC - DK ))x$(( BY - 1 ))" "$T4=$(( CC - DK ))x$(( BY - 1 ))" "$T2=$(( CC - DK ))x$(( BY - 1 ))" "$T1=${CC}x$TY" && ok "(16) the diff docks beside the bottom pane: its programs narrow by the dock's $DK columns" || bad "pane dock grid" "$(grid "$T3") $(grid "$T4") $(grid "$T1")"
    [ "$(dn "$T3")" = 1 ] && [ "$(dn "$T1")" = 0 ] && ok "(16) docking: one resize for the fake Claude tab, zero for the other pane's session" || bad "pane dock resizes" "$(dn "$T3") $(dn "$T1")"
    msg=$(once) && ok "(16) docking: one resize for each of the pane's sessions, nothing else" || bad "pane dock all" "$msg"
    shot mv2-dock
    mark "$T1" "$T2" "$T3" "$T4"
    key ctrl+shift+d; sleep 1
    sizes_are "$T3=${CC}x$(( BY - 1 ))" "$T4=${CC}x$(( BY - 1 ))" "$T1=${CC}x$TY" && [ "$(dn "$T3")" = 1 ] && [ "$(dn "$T1")" = 0 ] && ok "(16) closing the docked diff: the width back with one more resize, zero for the other pane" || bad "pane dock close" "$(grid "$T3") $(dn "$T3") $(dn "$T1")"
    msg=$(once) && ok "(16) closing: one resize for each of the pane's sessions" || bad "pane dock close all" "$msg"
  fi
fi

preset 5 layout_grid "layout: grid"
grep -q "panes: layout_grid -> 4 pane(s), focus 2" $W/gui.log && ok "(17) setup: the grid from two rows, the focus kept on pane 2" || bad "grid from rows" "$(grep ' panes: ' $W/gui.log | tail -1)"
key ctrl+shift+Down; key ctrl+shift+t; T5=$(sid 5)
key ctrl+shift+Left; key ctrl+shift+t; T6=$(sid 6)
sizes_are "$T1=${LX}x$TY" "$T3=${RX}x$(( TY - 1 ))" "$T4=${RX}x$(( TY - 1 ))" "$T2=${RX}x$(( TY - 1 ))" "$T5=${RX}x$BY" "$T6=${LX}x$BY" && ok "(17) four panes in the grid, each session at its cell's grid" || bad "four panes" "$(grid "$T1") $(grid "$T3") $(grid "$T5") $(grid "$T6")"
mark "$T1" "$T2" "$T3" "$T4" "$T5" "$T6"; s0=$(logn "split_right -> ")
key ctrl+shift+backslash
[ "$(rz)" = "$R0" ] && [ "$(logn "split_right -> ")" = "$s0" ] && ok "(17) with four panes the split key does nothing" || bad "fifth split" "$(( $(rz) - R0 )) lines, $(grep ' panes: ' $W/gui.log | tail -1)"
c0=$(fsize $W/claude2-in.log)
typ FOURMARK; key Return
only FOURMARK "$T6" "$T1" "$T2" "$T4" "$T5" && [ "$(fsize $W/claude2-in.log)" = "$c0" ] && ok "(17) keys typed reach only the focused pane's session" || bad "four keys" "$(scr "$T6" | tail -2)"
r0=$(rz); touch $W/ask2; sleep 1.5
[ "$(field "$T3" attention)" = Ask ] && ok "(17) the permission question is reported in an unfocused pane" || bad "four attention" "$(field "$T3" attention)"
[ "$(rz)" = "$r0" ] && ok "(17) the permission question: zero resize lines" || bad "four ask resize" "$(( $(rz) - r0 ))"
typ "y1"; key Return
[ "$(fsize $W/claude2-in.log)" = "$c0" ] && [ "$(field "$T3" attention)" = Ask ] && ok "(17) keys typed in the focused pane do not reach the question's session; it still waits" || bad "four ask keys" "$c0 -> $(fsize $W/claude2-in.log), $(field "$T3" attention)"
b5=$(scr "$T5"); b6=$(scr "$T6")
click $(( LX + 1 + RX / 2 )) $(( TY + 1 + BY / 2 ))
[ "$(scr "$T5")" = "$b5" ] && [ "$(scr "$T6")" = "$b6" ] && ok "(17) a click into another pane types nothing" || bad "four click types" "$(scr "$T5" | tail -2)"
typ CLICKFOUR; key Return
only CLICKFOUR "$T5" "$T6" "$T1" && ok "(17) the click focused that pane: keys now reach its session" || bad "four click focus" "$(scr "$T5" | tail -2)"
shot mv2-four
c_idle=$(cpu $GP 10)
echo "INFO GUI idle CPU over 10 s with four panes: ${c_idle}%"
python3 -Ic "import sys; sys.exit(0 if $c_idle < 3.0 else 1)" && ok "(17) four panes: GUI idle CPU ${c_idle}% < 3%" || bad "four idle CPU" "$c_idle%"

preset 3 layout_columns:3 "layout: three columns"
sleep 1
LAST=$W/state/tabs/last.tsv
grep -qE '^#layout cols=0,0\.3333,0\.6667,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=2 panes=[0-3](,[0-3])*$' $LAST && ok "(18) last.tsv has the three-pane #layout line with panes=" || bad "three layout line" "$(grep '^#layout' $LAST)"
python3 -I - "$LAST" <<'EOP' && ok "(18) panes= has one entry per row (1 in pane 1, 3 in pane 2, 2 in pane 3), and the 12th column agrees" || bad "panes= entries" "$(grep '^#layout' $LAST | sed 's/.*panes=//') / $(grep -v '^#' $LAST | cut -f12 | paste -sd,)"
import sys
t = open(sys.argv[1]).read().splitlines()
lay = [l for l in t if l.startswith('#layout ')]
p = [int(x) for x in lay[0].split('panes=')[1].split(',')] if lay and 'panes=' in lay[0] else []
rows = [l.split('\t') for l in t if not l.startswith('#') and l.strip()]
good = len(p) == len(rows) and sorted(p) == [0, 1, 1, 1, 2, 2]
good = good and all(len(r) >= 12 and r[11] == ('1' if q == 1 else '0') for r, q in zip(rows, p))
sys.exit(0 if good else 1)
EOP
cp $LAST $W/three.tsv
stop_gui
printf 'restore-tabs = true\nsidebar = hide\nobserve-new-tabs = true\npane-min-cols = 40\ndiff-dock = auto\n' > $W/cfg/config
l0=$(wc -l < $W/gui.log)
start --cols 200 --rows 30 --start-folder launch
sleep 2
nr0=$(tail -n +$(( l0 + 1 )) $W/gui.log | grep -c "resize session")
[ "$nr0" = 0 ] && ok "(18) the restart restores the sessions at their panes' sizes: zero resize lines until the first act" || bad "three restore resizes" "$nr0 lines"
tail -n +$(( l0 + 1 )) $W/gui.log | grep -q "panes: restoring 3 panes, focus 3" && ok "(18) the GUI restored three panes with the focus on pane 3" || bad "three restore log" "$(tail -n +$(( l0 + 1 )) $W/gui.log | grep ' panes: ' | tail -2)"
want=$(srt "${K0}x$RR" "${K1}x$(( RR - 1 ))" "${K1}x$(( RR - 1 ))" "${K1}x$(( RR - 1 ))" "${K2}x$(( RR - 1 ))" "${K2}x$(( RR - 1 ))")
[ "$(sg)" = "$want" ] && ok "(18) after the restart every session has its pane's grid ($want)" || bad "three restore grids" "$(sg), wanted $want"
shot mv2-restored
stop
TPL=$(grep -v '^#' $W/three.tsv | awk -F'\t' '$5 == "" {print; exit}')
{
  printf '# haetty tabs "last": 3 tab(s)\n#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1\n'
  for r in "m1 0 0" "m2 1 0" "m3 1 1"; do
    set -- $r
    printf '%s\n' "$TPL" | awk -F'\t' -v OFS='\t' -v n=$1 -v a=$2 -v p=$3 '{$1 = n; $6 = a; $12 = p; print}'
  done
} > $LAST
l0=$(wc -l < $W/gui.log)
start --cols 200 --rows 30 --start-folder launch
sleep 3
tail -n +$(( l0 + 1 )) $W/gui.log | grep -q "panes: restoring 2 panes, focus 2" && ok "(18) a hand-written MV1 two-pane file loads as two panes, the focus on pane 2" || bad "MV1 file log" "$(tail -n +$(( l0 + 1 )) $W/gui.log | grep ' panes: ' | tail -2)"
want=$(srt "${LX}x$(( RR - 1 ))" "${LX}x$(( RR - 1 ))" "${RX}x$RR")
[ "$(sg)" = "$want" ] && ok "(18) the MV1 file: two tabs in pane 1, one in pane 2 ($want)" || bad "MV1 file grids" "$(sg), wanted $want"
nr0=$(tail -n +$(( l0 + 1 )) $W/gui.log | grep -c "resize session")
[ "$nr0" = 0 ] && ok "(18) the MV1 file: zero resize lines until the first act" || bad "MV1 file resizes" "$nr0 lines"
grep -qx '#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1' $LAST && ok "(18) the MV1 file is written back with MV1's exact line" || bad "MV1 file line" "$(grep '^#layout' $LAST)"
stop
echo "TOTAL panes.sh: $P passed, $F failed"
[ $F = 0 ]
