#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/dockrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work/src
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ ' GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
SID=4d1f0c55-6a43-4b5e-9a0e-3f1c2b7d8e90
R=$W/work; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
$G init -q -b main
for i in $(seq 1 40); do echo "fn f$i() -> u32 { $i }"; done > $R/src/main.rs
for i in $(seq 1 30); do echo "pub const C$i: u32 = $i;"; done > $R/src/lib.rs
for i in $(seq 1 60); do echo "pub fn u$i() {}"; done > $R/src/util.rs
$G add .; $G commit -qm base
KEY=$(echo "$R" | sed 's/[^A-Za-z0-9]/-/g'); TP=$W/claude/projects/$KEY/$SID.jsonl
mkdir -p "$(dirname $TP)"; echo '{"type":"user","message":{"content":"hi"}}' > $TP
cat > $W/bin/claude <<EOS
#!/bin/sh
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","transcript_path":"$TP","cwd":"$R"'
edit() { # file, old text, new text, id: Claude Code's Edit (the file changes between PreToolUse and PostToolUse)
  in="{\"file_path\":\"$R/\$1\",\"old_string\":\"\$2\",\"new_string\":\"\$3\"}"
  h PreToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e\$4\",\"tool_input\":\$in}"
  sed -i "s/\$2/\$3/" "$R/\$1"
  h PostToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e\$4\",\"tool_input\":\$in,\"tool_response\":{}}"
}
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-sonnet-5-5\"}"
h UserPromptSubmit "{\$base}"
edit src/util.rs "u4() {}" "u4() { u3() }" 6
edit src/util.rs "u30() {}" "u30() { u29() }" 7
edit src/util.rs "u55() {}" "u55() { u54() }" 8
edit src/lib.rs "C3: u32 = 3;" "C3: u32 = 33;" 1
edit src/lib.rs "C20: u32 = 20;" "C20: u64 = 20;" 2
edit src/main.rs "f5() -> u32 { 5 }" "f5() -> u32 { 50 }" 3
edit src/main.rs "f30() -> u32 { 30 }" "f30() -> u64 { 30 }" 4
h Stop "{\$base,\"last_assistant_message\":\"done\"}"
echo "fake claude: two edits"
while [ ! -e $W/step2 ]; do sleep 0.1; done
h UserPromptSubmit "{\$base}"
edit src/lib.rs "C10: u32 = 10;" "C10: u32 = 100;" 5
h Stop "{\$base,\"last_assistant_message\":\"done\"}"
echo "fake claude: third edit"
read line
h SessionEnd "{\$base,\"reason\":\"prompt_input_exit\"}"
EOS
chmod +x $W/bin/claude
J() { HAETTY_LOG=warn $BIN status --json; }
sess() { J | python3 -Ic "import json,sys; s=json.load(sys.stdin)['sessions']; print(s[-1]['$1'] if s else '')"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.5; }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/dock-$1.png" 2> /dev/null; }
frame() { sleep 0.8; cp $W/f.ppm $W/$1.ppm; }
ng() { python3 -I "$E2E/nongrey.py" $W/f.ppm; }
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
  eval "$(xdotool getwindowgeometry --shell $GW)"
}
stop() { kill $GP 2>/dev/null; sleep 0.5; haetty_stop_daemon "$BIN"; sleep 0.6; }
cd $R || exit 2
cells() {
  local r; r=$(start_rows "$1" "$2"); CW=$(( (WIDTH - 20) / $1 )); CH=$(( (HEIGHT - 12) / r )); OX=$(( (WIDTH - $1*CW) / 2 )); OY=$(( (HEIGHT - r*CH) / 2 ))
}
cx() { echo $(( OX + $1*CW + CW/2 )); }; cy() { echo $(( OY + $1*CH + CH/2 )); }
click() { xdotool mousemove --window $GW "$(cx $1)" "$(cy $2)"; sleep 0.3; xdotool click 1; sleep 1; }
same() {
  python3 -I - $W/$1.ppm $W/$2.ppm $(( OX + TC*CW )) <<'EOP'
import sys
def rows(f, w0):
    d = open(f, "rb").read(); p = d.split(maxsplit=4); w, h = int(p[1]), int(p[2]); px = p[4]
    return [px[y*w*3:(y*w + w0)*3] for y in range(h)]
sys.exit(0 if rows(sys.argv[1], int(sys.argv[3])) == rows(sys.argv[2], int(sys.argv[3])) else 1)
EOP
}
grid() { echo "$(sess cols)x$(sess rows)"; }
rz() { grep -c "resize session" $W/gui.log; }
cols_same() {
  python3 -I - $W/$1.ppm $W/$2.ppm $(( OX + $3*CW )) $(( OX + $4*CW )) <<'EOP'
import sys
def rows(f, a, b):
    d = open(f, "rb").read(); p = d.split(maxsplit=4); w, h = int(p[1]), int(p[2]); px = p[4]
    return [px[(y*w + a)*3:(y*w + b)*3] for y in range(h)]
a, b = int(sys.argv[3]), int(sys.argv[4])
sys.exit(0 if rows(sys.argv[1], a, b) == rows(sys.argv[2], a, b) else 1)
EOP
}
cpu() {
  local a b; a=$(awk '{print $14+$15}' /proc/$1/stat); sleep $2; b=$(awk '{print $14+$15}' /proc/$1/stat)
  python3 -Ic "print(round(($b-$a)*100/$(getconf CLK_TCK)/$2, 2))"
}

printf 'restore-tabs = false\ndiff-dock = auto\n' > $W/cfg/config
start --cols 240 --rows 30 --restore-tabs false --start-folder launch; cells 240 30
typ "claude"; sleep 2
g0=$(grid); TC=${g0%x*}; r0=$(rz)
[ "$(sess claude_session)" = "$SID" ] && ok "a Claude Code tab beside the docked sidebar (grid $g0)" || bad "claude tab" "$(sess claude_session)"
[ "$(ng)" = 0 ] && ok "the idle tab has 0 non-grey pixels" || bad "idle grey" "$(ng)"
c_closed=$(cpu $GP 10)
key ctrl+shift+d; sleep 1
g1=$(grid)
[ "${g1%x*}" = $(( TC - 100 )) ] && [ "${g1#*x}" = "${g0#*x}" ] && ok "docked: the program's grid narrows by the panel's 100 columns ($g0 -> $g1)" || bad "dock grid" "$g0 -> $g1"
[ $(( $(rz) - r0 )) = 1 ] && ok "docked: exactly one resize on opening" || bad "open resize" "$(( $(rz) - r0 ))"
n=$(ng); [ "$n" -gt 0 ] && ok "docked: the panel shows the diff ($n px)" || bad "dock shows" "$n"
shot docked
c_docked=$(cpu $GP 10)
echo "INFO GUI idle CPU over 10 s: no panel ${c_closed}%, docked panel ${c_docked}%"
python3 -Ic "import sys; sys.exit(0 if $c_docked < 3.0 else 1)" && ok "docked: GUI idle CPU ${c_docked}% < 3%" || bad "idle CPU" "$c_docked%"
frame keys0; key j; frame keys1
cols_same keys0 keys1 $(( TC - 100 )) $TC && ok "unfocused: j goes to the program, the panel is unchanged" || bad "unfocused" "j changed the panel"
key ctrl+shift+g; frame f0; key n; frame f1
cols_same f0 f1 $(( TC - 100 )) $TC && bad "focus_diff" "n did not change the panel" || ok "focus_diff: n shows the next file in the docked panel"
key Escape; sleep 0.5
[ "$(grid)" = "$g1" ] && ok "Esc gives the keyboard back and keeps the panel docked" || bad "esc" "$(grid)"
key ctrl+shift+d; key ctrl+shift+d; key ctrl+shift+g; key m; key m; key m; key Escape; sleep 1.5; frame live0
echo "pub const EXTRA: u32 = 1;" >> $R/src/lib.rs; sleep 4.5; frame live1
cols_same live0 live1 $(( TC - 100 )) $TC && bad "live" "a change made outside the hooks did not reach the docked working tree" || ok "the docked working tree shows a file changed outside the hooks within one poll"
c_poll=$(cpu $GP 10)
echo "INFO GUI CPU over 10 s with the docked working tree polled every 3 s: ${c_poll}%"
python3 -Ic "import sys; sys.exit(0 if $c_poll < 3.0 else 1)" && ok "the poll keeps the window under 3% CPU (${c_poll}%)" || bad "poll CPU" "$c_poll%"
printf 'restore-tabs = false\ndiff-dock = auto\ndiff-after-edit = true\n' > $W/cfg/config
key ctrl+shift+p; xdotool type --delay 20 "reload config"; sleep 0.3; key Return; sleep 0.5
r1=$(rz); g1=$(grid)
touch $W/step2; sleep 2
[ "$(grid)" = "$g1" ] && [ "$(rz)" = "$r1" ] && ok "an edit with diff-after-edit on changes what the panel shows, not the layout (0 resize lines)" || bad "after edit" "$(grid), $(( $(rz) - r1 )) resize lines"
key ctrl+shift+d; sleep 1
[ "$(grid)" = "$g0" ] && ok "closed: the grid is back ($g0)" || bad "close grid" "$(grid)"
[ $(( $(rz) - r1 )) = 1 ] && ok "closed: exactly one resize on closing" || bad "close resize" "$(( $(rz) - r1 ))"
[ "$(ng)" = 0 ] && ok "closed: 0 non-grey pixels again" || bad "grey again" "$(ng)"
grep -qE "C10|C3: u32|f5\(\)" $W/gui.log && bad "log" "file contents in the debug log" || ok "no file contents in the debug log"
stop

$G checkout -q -- .; rm -f $W/step2 $W/state/tabs/last.tsv; printf 'restore-tabs = false\ndiff-dock = auto\n' > $W/cfg/config
start --cols 200 --rows 30 --restore-tabs false --start-folder launch; cells 200 30
typ "claude"; sleep 2
g0=$(grid); TC=${g0%x*}; r0=$(rz)
key ctrl+shift+d; sleep 1
n=$(ng); [ "$n" -gt 0 ] && ok "200 columns: too narrow to dock, the overlay opens ($n px)" || bad "narrow overlay" "$n"
[ "$(grid)" = "$g0" ] && [ "$(rz)" = "$r0" ] && ok "200 columns: the grid unchanged, no resize" || bad "narrow grid" "$(grid)"
shot narrow
key Escape
stop
echo "TOTAL diff-dock.sh: $P passed, $F failed"
[ $F = 0 ]
