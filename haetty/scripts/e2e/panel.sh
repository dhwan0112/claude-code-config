#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/panelrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
SID=1b7e3c52-5f0e-4c1c-9f1b-3c2d8a1f6a11
KEY=$(echo "$W/work" | sed 's/[^A-Za-z0-9]/-/g')
TP=$W/claude/projects/$KEY/$SID.jsonl
mkdir -p $W/claude/projects/$KEY
echo '{"type":"user","message":{"content":"hi"}}' > $TP
printf 'restore-tabs = false\nobserve-new-tabs = true\nsidebar-panel = on\n' > $W/cfg/config
cat > $W/bin/claude <<EOF
#!/bin/sh
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","transcript_path":"$TP","cwd":"$W/work"'
todo() {
  printf '%s\n' "{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"tool_use\",\"id\":\"\$1\",\"name\":\"TodoWrite\",\"input\":{\"todos\":[\$2]}}]}}" >> $TP
  h PostToolUse "{\$base,\"tool_name\":\"TodoWrite\",\"tool_use_id\":\"\$1\",\"tool_input\":{\"todos\":[\$2]}}"
  printf '%s' "{\"context_window\":{\"used_percentage\":\$3}}" | $BIN statusline > /dev/null 2>&1
}
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-haiku-5-5\"}"
h UserPromptSubmit "{\$base}"
echo "fake claude ready"
while [ ! -e $W/step2 ]; do sleep 0.1; done
todo t1 '{"content":"Read the code","status":"in_progress","activeForm":"Reading"},{"content":"Write the panel","status":"pending","activeForm":"Writing"}' 21
echo "first list written"
while [ ! -e $W/step3 ]; do sleep 0.1; done
todo t2 '{"content":"Read the code","status":"completed","activeForm":"Reading"},{"content":"Write the panel","status":"in_progress","activeForm":"Writing"},{"content":"Check it","status":"pending","activeForm":"Checking"}' 34
echo "second list written"
read line
h SessionEnd "{\$base,\"reason\":\"prompt_input_exit\"}"
echo "fake claude ended"
EOF
chmod +x $W/bin/claude
J() { HAETTY_LOG=warn $BIN status --json; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
field() { J | python3 -Ic "import json,sys; s=[x for x in json.load(sys.stdin)['sessions'] if x['id']=='$1']; print(s[0]['$2'] if s else '')"; }
grid() { echo "$(field "$1" cols)x$(field "$1" rows)"; }
rz() { grep -c "resize session" $W/gui.log; }
reads() { grep -c "panel: reading" $W/gui.log; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.7; }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/panel-$1.png" 2> /dev/null; }
waitfor() { for i in $(seq 1 60); do grep -q "$1" "$2" 2> /dev/null && return 0; sleep 0.2; done; return 1; }
state() { grep -q "$1" $W/state/ui 2> /dev/null; }
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
stop_gui() { kill $GP 2> /dev/null; haetty_reap 20 $GP; }
stop() { stop_gui; haetty_stop_daemon "$BIN"; sleep 0.6; }

cd $W/work || exit 2
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
S1=$(sid 1); g0=$(grid "$S1")
[ -n "$S1" ] && [ "${g0%x*}" -le 90 ] && ok "sidebar-panel = on: a shell tab with the sidebar docked, the session has $g0" || bad "start" "grid '$g0'"
[ "$(reads)" = 0 ] && ok "a shell tab has no transcript: nothing is read" || bad "shell reads" "$(reads)"
shot shell

typ "claude"
sleep 3
[ "$(grid "$S1")" = "$g0" ] && ok "the shell tab became a Claude Code tab with the grid unchanged ($g0)" || bad "claude grid" "$(grid "$S1")"
[ "$(reads)" -ge 1 ] && ok "the tab's transcript was read when its Claude Code state arrived ($(reads) read)" || bad "first read" "$(reads)"
shot claude

r0=$(rz)
key ctrl+shift+h
key ctrl+shift+h
state "sidebar-panel-fold = folded" && ok "Ctrl+Shift+H twice leaves the panel folded for every tab, and the state file says so" || bad "fold state" "$(cat $W/state/ui)"
key ctrl+shift+h
state "sidebar-panel-fold = open" && ok "Ctrl+Shift+H again opens it, the state file says open" || bad "open state" "$(cat $W/state/ui)"
key ctrl+shift+j
state "sidebar-panel-view = todo" && ok "Ctrl+Shift+J goes to the next view (To-do), kept in the state file" || bad "view state" "$(cat $W/state/ui)"
key ctrl+shift+j
key ctrl+shift+j
[ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "$g0" ] && ok "folding, unfolding and three view changes: zero resize lines, the grid is unchanged" || bad "keys resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
state "sidebar-panel-view" && bad "view back to the default" "$(cat $W/state/ui)" || ok "three view changes come back to Workflow: the default is not written"
shot keys

n0=$(reads); r0=$(rz)
touch $W/step2
waitfor "first list written" $W/gui.log || sleep 1
sleep 2
[ "$(reads)" -gt "$n0" ] && ok "a to-do list written to the transcript was read when the tab's state changed ($n0 -> $(reads) reads)" || bad "list read" "$n0 -> $(reads)"
[ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "$g0" ] && ok "new data in the transcript: zero resize lines, the grid is unchanged" || bad "data resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
shot todo
n0=$(reads); touch $W/step3; sleep 2
[ "$(reads)" -gt "$n0" ] && [ "$(rz)" = "$r0" ] && ok "a second list: read again, zero resize lines" || bad "second list" "$n0 -> $(reads), $(( $(rz) - r0 )) lines"
r0=$(rz); g1=$(grid "$S1")
key ctrl+shift+p
typ "Workflow graph"
sleep 1
grep -q "workflow graph: opened" $W/gui.log && ok "the palette's Workflow graph opens the overlay" || bad "graph open" "$(tail -3 $W/gui.log)"
shot graph
key Down
key Up
key Escape
grep -q "workflow graph: closed" $W/gui.log && ok "Esc closes the graph" || bad "graph close" "$(tail -3 $W/gui.log)"
[ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "$g1" ] && ok "opening, moving in and closing the graph: zero resize lines, the grid is unchanged" || bad "graph resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
n0=$(reads)
sleep 8
[ "$(reads)" = "$n0" ] && ok "no read without an event, however long the panel stays up or the graph was opened (idle: $(( $(reads) - n0 )) reads)" || bad "idle reads" "$n0 -> $(reads)"
echo > $W/quit
stop

printf 'a ┌──┐\n\tb └──┘\n' > $W/diagram.txt
printf 'restore-tabs = false\nobserve-new-tabs = true\nsidebar-panel = on\npanel-view.diagram.file = %s\n' "$W/diagram.txt" > $W/cfg/config
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
for _i in 1 2 3 4 5 6 7 8 9 10; do S1=$(sid 1); [ -n "$S1" ] && break; sleep 0.5; done
files() { grep -c "panel: view file read started" $W/gui.log; }
f0=$(files); r0=$(rz); g0=$(grid "$S1")
key ctrl+shift+j
key ctrl+shift+j
sleep 1
[ "$(( $(files) - f0 ))" = 1 ] && ok "switching to the Diagram view read its file once" || bad "file read" "$(( $(files) - f0 ))"
shot diagram
sleep 5
[ "$(( $(files) - f0 ))" = 1 ] && ok "no read of the file without a trigger (idle 5 s)" || bad "file idle" "$(( $(files) - f0 ))"
key ctrl+shift+h
key ctrl+shift+h
sleep 1
[ "$(( $(files) - f0 ))" = 2 ] && ok "folding and unfolding again read it once more" || bad "file unfold" "$(( $(files) - f0 ))"
[ "$(rz)" = "$r0" ] && [ "$(grid "$S1")" = "$g0" ] && ok "file reads: zero resize lines, the grid is unchanged" || bad "file resize" "$(( $(rz) - r0 )) lines, $(grid "$S1")"
stop

printf 'restore-tabs = false\nobserve-new-tabs = true\nsidebar-panel = off\n' > $W/cfg/config
start --cols 130 --rows 36 --restore-tabs false --start-folder launch
for _i in 1 2 3 4 5 6 7 8 9 10; do S1=$(sid 1); [ -n "$S1" ] && break; sleep 0.5; done
r0=$(rz); n0=$(reads); g0=$(grid "$S1")
key ctrl+shift+h
key ctrl+shift+j
sleep 1
[ "$(rz)" = "$r0" ] && [ "$(reads)" = "$n0" ] && [ "$(grid "$S1")" = "$g0" ] && ok "sidebar-panel = off: the keys change nothing and nothing is read" || bad "off" "$(( $(rz) - r0 )) resizes, $(grid "$S1")"
stop
echo "TOTAL panel.sh: $P passed, $F failed"
[ $F = 0 ]
