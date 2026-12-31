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
waitfor() { local n=$(( $1 * 5 )); shift; until "$@"; do n=$((n - 1)); [ $n -gt 0 ] || return 1; sleep 0.2; done; }
logc() { local n; n=$(grep -c "$1" "$W/gui.log" 2> /dev/null || true); echo "${n:-0}"; }
log_at_least() { [ "$(logc "$1")" -ge "$2" ]; }
log_after() { tail -n +"$1" "$W/gui.log" 2> /dev/null | grep -q "$2"; }
J() { HAETTY_LOG=warn $BIN status --json 2> /dev/null; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')" 2> /dev/null; }
has_sid() { [ -n "$(sid "$1")" ]; }
field() { J | python3 -Ic "import json,sys; s=[x for x in json.load(sys.stdin)['sessions'] if x['id']=='$1']; print(s[0]['$2'] if s else '')" 2> /dev/null; }
field_is() { [ "$(field "$1" "$2")" = "$3" ]; }
not_running() { local st; st=$(field "$1" state); [ -n "$st" ] && [ "$st" != running ]; }
nsess() { J | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)['sessions']))" 2> /dev/null; }
grid() { echo "$(field "$1" cols)x$(field "$1" rows)"; }
scr() { HAETTY_LOG=warn $BIN screen "$1" 2> /dev/null; }
scr_has() { scr "$1" | grep -q "$2"; }
rz() { logc "resize session"; }
rzs() { logc "resize session $1 "; }
rzsum() { local t=0 s; for s in "$@"; do t=$(( t + $(rzs "$s") )); done; echo $t; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.3; }
key_act() { local c0; c0=$(logc "$2"); xdotool key --clearmodifiers "$1"; waitfor 20 log_at_least "$2" $(( c0 + 1 )); }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; }
typ_keys() { local k0; k0=$(logc "key <text> Release"); xdotool type --delay 20 "$1"; waitfor 20 log_at_least "key <text> Release" $(( k0 + $2 )); }
typ_scr() { xdotool type --delay 20 "$2"; waitfor 20 scr_has "$1" "$2"; }
fsize() { stat -c %s "$1" 2> /dev/null || echo 0; }
file_grew() { [ "$(fsize "$1")" -gt "$2" ]; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/panes-$1.png" 2> /dev/null; }
cpu() {
  local a b; a=$(awk '{print $14+$15}' /proc/$1/stat); sleep $2; b=$(awk '{print $14+$15}' /proc/$1/stat)
  python3 -Ic "print(round(($b-$a)*100/$(getconf CLK_TCK)/$2, 2))"
}
start() {
  local s0
  s0=$(( $(wc -l < "$W/gui.log" 2> /dev/null || echo 0) + 1 ))
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 20 xdotool search --sync --onlyvisible --pid $GP | head -1)
  for _i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus 2> /dev/null)" = "$GW" ] && break; sleep 0.3; done
  waitfor 20 log_after "$s0" "focused true"
  waitfor 20 has_sid 1
  eval "$(xdotool getwindowgeometry --shell $GW)"
}
stop_gui() { kill $GP 2> /dev/null; haetty_reap 20 $GP; }
stop() { stop_gui; haetty_stop_daemon "$BIN"; sleep 0.6; }
click_pane() {
  local cw ch ox oy c0
  c0=$(logc "panes: a press in pane $3 focuses it")
  cw=$(( (WIDTH - 20) / CC )); ch=$(( (HEIGHT - 12) / RR )); ox=$(( (WIDTH - CC*cw) / 2 )); oy=$(( (HEIGHT - RR*ch) / 2 ))
  xdotool mousemove --window $GW $(( ox + $1*cw + cw/2 )) $(( oy + $2*ch + ch/2 )); sleep 0.2; xdotool click 1
  waitfor 20 log_at_least "panes: a press in pane $3 focuses it" $(( c0 + 1 ))
}
sizes_are() {
  local s
  for s in "$@"; do
    [ "$(grid "${s%%=*}")" = "${s#*=}" ] || { echo "${s%%=*} is $(grid "${s%%=*}"), wanted ${s#*=}"; return 1; }
  done
}
sizes_quiet() { sizes_are "$@" > /dev/null 2>&1; }
folded_s5() {
  local fc
  fc=$(field "$S5" cols)
  [ -n "$fc" ] && [ "$fc" -lt 161 ] && [ "$fc" -ge 100 ] && [ "$(field "$S5" rows)" = $(( RR - 1 )) ]
}
layout_saved() {
  grep -q '^#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1$' "$LAST" 2> /dev/null \
    && [ "$(grep -vc '^#' "$LAST" 2> /dev/null || true)" = 5 ]
}
restored_ready() {
  local nl nr
  log_after "$(( l0 + 1 ))" "panes: restoring a Some(Cols) split, focus 2" || return 1
  grep -q '^#layout cols=0,0.5,1 rows=0,1 ' "$LAST" 2> /dev/null || return 1
  nl=$(J | python3 -Ic "import json,sys; print(sum(1 for s in json.load(sys.stdin)['sessions'] if s['state']=='running' and s['cols']==$LC))" 2> /dev/null || echo 0)
  nr=$(J | python3 -Ic "import json,sys; print(sum(1 for s in json.load(sys.stdin)['sessions'] if s['state']=='running' and s['cols']==$RC))" 2> /dev/null || echo 0)
  [ "${nl:-0}" -ge 4 ] && [ "${nr:-0}" -ge 1 ]
}

cd $R || exit 2
printf 'restore-tabs = false\nsidebar = hide\nobserve-new-tabs = true\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch
S1=$(sid 1); g0=$(grid "$S1"); CC=${g0%x*}; RR=${g0#*x}
LC=$(( (CC - 1) / 2 )); RC=$(( CC - 1 - LC ))
[ -n "$S1" ] && [ "$CC" -ge 161 ] && ok "one tab, no sidebar: the program grid is the pane area ($g0)" || bad "start" "grid '$g0'"
echo "INFO window $CC x $RR cells, left pane $LC, right pane $RC columns"

r0=$(rz); a0=$(rzs "$S1")
key_act ctrl+shift+backslash "action split_right"
waitfor 20 sizes_quiet "$S1=${LC}x$RR"
sizes_are "$S1=${LC}x$RR" && ok "(1) split right: the shell's session has the left pane's grid (${LC}x$RR)" || bad "split grid" "$(grid "$S1")"
[ $(( $(rzs "$S1") - a0 )) = 1 ] && [ $(( $(rz) - r0 )) = 1 ] && ok "(1) split right: exactly one resize line, for that session" || bad "split resize" "$(( $(rzs "$S1") - a0 )) own, $(( $(rz) - r0 )) all"
shot split
typ_keys NOPE 4
scr "$S1" | grep -q NOPE && bad "(1) empty pane" "keys reached the left pane's session" || ok "(1) the new empty pane has the focus: typed keys reach no session"
key_act ctrl+shift+t "action new_tab"
waitfor 20 has_sid 2
S2=$(sid 2)
waitfor 20 sizes_quiet "$S1=${LC}x$RR" "$S2=${RC}x$RR"
sizes_are "$S1=${LC}x$RR" "$S2=${RC}x$RR" && ok "(1) Ctrl+Shift+T in the right pane: new session at the right pane's grid (${RC}x$RR), the left one unchanged" || bad "right tab" "$(grid "$S1") $(grid "$S2")"
[ $(( $(rzs "$S1") - a0 )) = 1 ] && ok "(1) the new tab did not resize the left pane's session" || bad "left resized" "$(( $(rzs "$S1") - a0 ))"
shot two

key_act ctrl+shift+Left "action focus_pane_left"; typ_scr "$S1" LEFTMARK
key_act ctrl+shift+Right "action focus_pane_right"; typ_scr "$S2" RIGHTMARK
{ scr "$S1" | grep -q LEFTMARK && ! scr "$S1" | grep -q RIGHTMARK; } && ok "(2) the left session shows only its marker" || bad "left screen" "$(scr "$S1" | head -3)"
{ scr "$S2" | grep -q RIGHTMARK && ! scr "$S2" | grep -q LEFTMARK; } && ok "(2) the right session shows only its marker" || bad "right screen" "$(scr "$S2" | head -3)"
{ ! scr "$S1" | grep -q NOPE && ! scr "$S2" | grep -q NOPE; } && ok "(2) the keys typed into the empty pane reached neither" || bad "nope" "NOPE on a screen"

key_act ctrl+shift+Left "action focus_pane_left"
b1=$(scr "$S2"); b2=$(scr "$S1")
click_pane $(( LC + 1 + RC / 2 )) $(( RR / 2 )) 2
[ "$(scr "$S2")" = "$b1" ] && [ "$(scr "$S1")" = "$b2" ] && ok "(3) a click into the unfocused right pane types nothing" || bad "click types" "$(scr "$S2")"
typ_scr "$S2" CLICKED
{ scr "$S2" | grep -q CLICKED && ! scr "$S1" | grep -q CLICKED; } && ok "(3) the click focused the right pane: keys now reach its session" || bad "click focus" "$(scr "$S2" | head -3)"
click_pane $(( LC / 2 )) $(( RR / 2 )) 1
typ_scr "$S1" LEFT2
{ scr "$S1" | grep -q LEFT2 && ! scr "$S2" | grep -q LEFT2; } && ok "(3) a click into the left pane focuses it back" || bad "click back" "$(scr "$S1" | head -3)"

key_act ctrl+shift+t "action new_tab"
waitfor 20 has_sid 3
S3=$(sid 3)
waitfor 20 sizes_quiet "$S1=${LC}x$(( RR - 1 ))" "$S3=${LC}x$(( RR - 1 ))"
sizes_are "$S1=${LC}x$(( RR - 1 ))" "$S3=${LC}x$(( RR - 1 ))" && ok "(4) a second tab in the left pane: the pane's tab row takes a row (${LC}x$(( RR - 1 )))" || bad "left two tabs" "$(grid "$S1") $(grid "$S3")"
a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key_act ctrl+shift+alt+Right "action move_tab_to_pane_right"
waitfor 20 sizes_quiet "$S3=${RC}x$(( RR - 1 ))" "$S2=${RC}x$(( RR - 1 ))" "$S1=${LC}x$RR"
sizes_are "$S3=${RC}x$(( RR - 1 ))" "$S2=${RC}x$(( RR - 1 ))" "$S1=${LC}x$RR" && ok "(4) move tab right: the moved session has the right pane's grid, both panes follow their tab rows" || bad "move grid" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S3") - a3 )) = 1 ] && ok "(4) the moved session: exactly one resize" || bad "moved count" "$(( $(rzs "$S3") - a3 ))"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(4) one resize each for the three sessions whose grid changed (tab rows came and went)" || bad "move resizes" "$(( $(rzs "$S1") - a1 )) $(( $(rzs "$S2") - a2 )) $(( $(rzs "$S3") - a3 )) all $(( $(rz) - r0 ))"
typ_scr "$S3" MOVED
{ scr "$S3" | grep -q MOVED && ! scr "$S1" | grep -q MOVED && ! scr "$S2" | grep -q MOVED; } && ok "(4) the focus followed the moved tab" || bad "move focus" "$(scr "$S3" | head -3)"
shot moved

n0=$(nsess); a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key_act ctrl+shift+x "action close_pane"
waitfor 20 sizes_quiet "$S1=${CC}x$(( RR - 1 ))" "$S2=${CC}x$(( RR - 1 ))" "$S3=${CC}x$(( RR - 1 ))"
sizes_are "$S1=${CC}x$(( RR - 1 ))" "$S2=${CC}x$(( RR - 1 ))" "$S3=${CC}x$(( RR - 1 ))" && ok "(5) close pane: three tabs in one pane at ${CC}x$(( RR - 1 ))" || bad "close grids" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rzs "$S3") - a3 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(5) one resize each for the three sessions" || bad "close resizes" "$(( $(rz) - r0 )) lines"
[ "$(nsess)" = "$n0" ] && [ "$(field "$S1" state)" = running ] && [ "$(field "$S2" state)" = running ] && [ "$(field "$S3" state)" = running ] && ok "(5) no session ended ($n0 sessions)" || bad "close ended" "$n0 -> $(nsess)"
shot closed

TR=$(( (RR - 1) / 2 )); BR=$(( RR - 1 - TR ))
a1=$(rzs "$S1"); a2=$(rzs "$S2"); a3=$(rzs "$S3"); r0=$(rz)
key_act ctrl+shift+minus "action split_down"
waitfor 20 sizes_quiet "$S1=${CC}x$(( TR - 1 ))" "$S2=${CC}x$(( TR - 1 ))" "$S3=${CC}x$(( TR - 1 ))"
sizes_are "$S1=${CC}x$(( TR - 1 ))" "$S2=${CC}x$(( TR - 1 ))" "$S3=${CC}x$(( TR - 1 ))" && ok "(6) split down: the top pane's sessions have ${CC}x$(( TR - 1 )) (rows (R-1)/2 = $TR less the tab row)" || bad "rows grids" "$(grid "$S1") $(grid "$S2") $(grid "$S3")"
[ $(( $(rzs "$S1") - a1 )) = 1 ] && [ $(( $(rzs "$S2") - a2 )) = 1 ] && [ $(( $(rzs "$S3") - a3 )) = 1 ] && [ $(( $(rz) - r0 )) = 3 ] && ok "(6) one resize each for the three sessions" || bad "rows resizes" "$(( $(rz) - r0 )) lines"
key_act ctrl+shift+t "action new_tab"
waitfor 20 has_sid 4
S4=$(sid 4)
waitfor 20 sizes_quiet "$S4=${CC}x$BR"
sizes_are "$S4=${CC}x$BR" && ok "(6) a tab in the bottom pane: ${CC}x$BR" || bad "bottom grid" "$(grid "$S4")"
[ $(( $(rz) - r0 )) = 3 ] && ok "(6) the new tab resized no other session" || bad "bottom resizes" "$(( $(rz) - r0 )) lines"
shot rows
key_act ctrl+shift+x "action close_pane"
waitfor 20 sizes_quiet "$S1=${CC}x$(( RR - 1 ))" "$S2=${CC}x$(( RR - 1 ))" "$S3=${CC}x$(( RR - 1 ))" "$S4=${CC}x$(( RR - 1 ))"
sizes_are "$S1=${CC}x$(( RR - 1 ))" "$S4=${CC}x$(( RR - 1 ))" && ok "(6) close pane: four tabs in one pane again" || bad "rows closed" "$(grid "$S1") $(grid "$S4")"

key_act ctrl+shift+backslash "action split_right"
key_act ctrl+shift+t "action new_tab"
waitfor 20 has_sid 5
S5=$(sid 5)
waitfor 20 sizes_quiet "$S5=${RC}x$RR" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))"
sizes_are "$S5=${RC}x$RR" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && ok "(7) setup: split right again, S5 alone in the right pane (${RC}x$RR), four tabs left (${LC}x$(( RR - 1 )))" || bad "cols again" "$(grid "$S1") $(grid "$S4") $(grid "$S5")"
f0=$(rzs "$S5"); GRID0=$(grid "$S5"); h0=$(rzsum "$S1" "$S2" "$S3" "$S4")
W0=$WIDTH; H0=$HEIGHT
CW=$(( (WIDTH - 20) / CC ))
xdotool windowsize --sync $GW $(( 140 * CW + 20 )) $HEIGHT
waitfor 20 folded_s5
fc=$(field "$S5" cols)
{ [ -n "$fc" ] && [ "$fc" -lt 161 ] && [ "$fc" -ge 100 ] && [ "$(field "$S5" rows)" = $(( RR - 1 )) ]; } && ok "(7) narrow window: the focused pane alone is full width ($(grid "$S5"), tab row shown)" || bad "fold grid" "$(grid "$S5")"
[ $(( $(rzs "$S5") - f0 )) = 1 ] && ok "(7) the focused session: one resize" || bad "fold resize" "$(( $(rzs "$S5") - f0 ))"
sizes_are "$S1=${LC}x$(( RR - 1 ))" "$S2=${LC}x$(( RR - 1 ))" "$S3=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && [ "$(rzsum "$S1" "$S2" "$S3" "$S4")" = "$h0" ] && ok "(7) the hidden pane's sessions keep their size and get no resize" || bad "hidden resized" "$(grid "$S1") $(grid "$S4")"
shot folded
xdotool windowsize --sync $GW $W0 $H0
waitfor 20 sizes_quiet "$S5=$GRID0" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))"
sizes_are "$S5=$GRID0" "$S1=${LC}x$(( RR - 1 ))" "$S4=${LC}x$(( RR - 1 ))" && ok "(7) widened again: sizes are back" || bad "unfold grid" "$(grid "$S5") $(grid "$S1")"
[ $(( $(rzs "$S5") - f0 )) = 2 ] && ok "(7) the focused session: one more resize on widening" || bad "unfold resize" "$(( $(rzs "$S5") - f0 ))"
[ "$(rzsum "$S1" "$S2" "$S3" "$S4")" = "$h0" ] && ok "(7) the hidden pane's sessions: no resize through the whole narrow trip" || bad "hidden count" "$h0 -> $(rzsum "$S1" "$S2" "$S3" "$S4")"

r0=$(rz)
typ "exit"; key Return
waitfor 20 not_running "$S5"
[ "$(field "$S5" state)" != running ] && ok "(8) the program of the right pane's tab exited" || bad "exit" "$(field "$S5" state)"
[ "$(rz)" = "$r0" ] && ok "(8) a tab whose program exits: zero new resize lines" || bad "exit resize" "$(( $(rz) - r0 ))"
key_act ctrl+shift+Left "action focus_pane_left"; key_act alt+4 "action goto_tab:4"
typ "claude"; key Return
waitfor 20 field_is "$S4" claude_session "$SID"
SC=$(field "$S4" claude_session)
[ "$SC" = "$SID" ] && ok "(8) a fake Claude Code tab in the left pane" || bad "claude tab" "'$SC' ($(field "$S1" claude_session)/$(field "$S2" claude_session)/$(field "$S3" claude_session))"
key_act ctrl+shift+Right "action focus_pane_right"
r0=$(rz); c0=$(fsize $W/claude-in.log)
touch $W/ask
waitfor 20 field_is "$S4" attention Ask
[ "$(field "$S4" attention)" = Ask ] && ok "(8) the permission question is reported in the unfocused pane" || bad "attention" "$(field "$S4" attention)"
[ "$(rz)" = "$r0" ] && ok "(8) the permission question: zero new resize lines" || bad "ask resize" "$(( $(rz) - r0 ))"
typ_keys "y1" 2; key_act Return "key Enter Release"
[ "$(fsize $W/claude-in.log)" = "$c0" ] && ok "(8) keys typed into the focused pane do not reach the question's session" || bad "claude bytes" "$c0 -> $(fsize $W/claude-in.log)"
[ "$(field "$S4" attention)" = Ask ] && ok "(8) the question still waits" || bad "attention after" "$(field "$S4" attention)"
key_act ctrl+shift+Left "action focus_pane_left"; typ "y"
waitfor 20 file_grew "$W/claude-in.log" "$c0"
[ "$(fsize $W/claude-in.log)" -gt "$c0" ] && ok "(8) after the person focuses the pane, a key reaches the question's session" || bad "claude after focus" "$c0 -> $(fsize $W/claude-in.log)"

c_idle=$(cpu $GP 10)
echo "INFO GUI idle CPU over 10 s with two panes: ${c_idle}%"
python3 -Ic "import sys; sys.exit(0 if $c_idle < 3.0 else 1)" && ok "(9) two panes: GUI idle CPU ${c_idle}% < 3%" || bad "idle CPU" "$c_idle%"

key_act ctrl+shift+Right "action focus_pane_right"; key_act ctrl+shift+t "action new_tab"
waitfor 20 has_sid 6
S6=$(sid 6)
waitfor 20 sizes_quiet "$S6=${RC}x$(( RR - 1 ))"
sizes_are "$S6=${RC}x$(( RR - 1 ))" && ok "(10) setup: a second tab in the right pane ($(grid "$S6"))" || bad "S6 grid" "$(grid "$S6")"
LAST=$W/state/tabs/last.tsv
waitfor 20 layout_saved
grep -q '^#layout cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1$' $LAST && ok "(10) last.tsv has the #layout line (cols split, focus 1)" || bad "layout line" "$(grep '^#layout' $LAST)"
p0=$(grep -v '^#' $LAST | awk -F'\t' '$12 == 0' | wc -l); p1=$(grep -v '^#' $LAST | awk -F'\t' '$12 == 1' | wc -l)
[ "$p0" = 4 ] && [ "$p1" = 1 ] && [ $(( p0 + p1 )) = "$(grep -vc '^#' $LAST)" ] && ok "(10) every row has the 12th column: $p0 tabs in pane 0, $p1 in pane 1" || bad "pane column" "$p0/$p1: $(cut -f12 $LAST | tr '\n' ' ')"
rm -f $W/ask
stop_gui
printf 'restore-tabs = true\nsidebar = hide\nobserve-new-tabs = true\n' > $W/cfg/config
l0=$(wc -l < $W/gui.log)
start --cols 200 --rows 30 --start-folder launch
waitfor 20 restored_ready
sleep 0.5
nr0=$(tail -n +$(( l0 + 1 )) $W/gui.log | grep -c "resize session" || true)
[ "${nr0:-0}" = 0 ] && ok "(10) the restored sessions start at their pane's size: no resize line from the restart to the first act" || bad "restore resizes" "$nr0 lines: $(tail -n +$(( l0 + 1 )) $W/gui.log | grep 'resize session' | head -3)"
grep -q "panes: restoring a Some(Cols) split, focus 2" $W/gui.log && ok "(10) after the restart the GUI restored the side-by-side split with the focus on pane 2" || bad "restore log" "$(grep 'panes:' $W/gui.log | tail -2)"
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
  key_act ctrl+shift+backslash "action split_right"
  waitfor 20 field_is "$S1" cols 87
  [ "$(field "$S1" cols)" = 87 ] && ok "(1) sidebar docked at 175 columns: the split undocks it, the left pane is 87 columns (was $g1)" || bad "sidebar undock" "$g1 -> $(grid "$S1")"
else
  echo "INFO the sidebar is not docked at 175 columns on this build; undock case skipped"
fi
stop
echo "TOTAL panes.sh: $P passed, $F failed"
[ $F = 0 ]
