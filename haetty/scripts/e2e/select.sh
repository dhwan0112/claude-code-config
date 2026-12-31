#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/selrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work/src
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
SHELL=$(command -v zsh); export PATH=$W/bin:$PATH SHELL ENV='' GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset HAETTY_IDE_PORT HAETTY_PROXIED HAETTY_PROXY_DIR HAETTY_CLAUDE_SETTINGS HAETTY_SESSION_ID ZDOTDIR
[ -x "$SHELL" ] || { echo "SKIP select.sh: no zsh"; echo "TOTAL select.sh: 0 passed, 0 failed"; exit 0; }
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
printf "PROMPT='\$ '\nunsetopt PROMPT_SP\n" > $W/home/.zshrc
printf 'restore-tabs = false\n' > $W/cfg/config
LONG="long-$(printf 'x%.0s' $(seq 1 140))-end"
printf 'alpha beta-gamma (delta) end\n한글 텍스트 abc\n%s\nrect11 rect12 rect13\nrect21 rect22 rect23\n' "$LONG" > $W/work/lines.txt
SID=7c3e1a90-2b4d-4f6a-8e1c-5d9b0a2f3e41
R=$W/work; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
$G init -q -b main
for i in $(seq 1 20); do echo "fn f$i() -> u32 { $i }"; done > $R/src/main.rs
$G add src; $G commit -qm base
KEY=$(echo "$R" | sed 's/[^A-Za-z0-9]/-/g'); TP=$W/claude/projects/$KEY/$SID.jsonl
mkdir -p "$(dirname $TP)"; echo '{"type":"user","message":{"content":"hi"}}' > $TP
cat > $W/bin/claude <<EOS
#!/bin/sh
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","transcript_path":"$TP","cwd":"$R"'
in='{"file_path":"$R/src/main.rs","old_string":"f5() -> u32 { 5 }","new_string":"f5() -> u32 { 50 }"}'
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-sonnet-5-5\"}"
h UserPromptSubmit "{\$base}"
h PreToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e1\",\"tool_input\":\$in}"
sed -i "s/f5() -> u32 { 5 }/f5() -> u32 { 50 }/" "$R/src/main.rs"
h PostToolUse "{\$base,\"tool_name\":\"Edit\",\"tool_use_id\":\"e1\",\"tool_input\":\$in,\"tool_response\":{}}"
h Stop "{\$base,\"last_assistant_message\":\"done\"}"
echo "fake claude: one edit"
read line
h SessionEnd "{\$base,\"reason\":\"prompt_input_exit\"}"
EOS
chmod +x $W/bin/claude
waitfor() { local n=$(( $1 * 5 )); shift; until "$@"; do n=$((n - 1)); [ $n -gt 0 ] || return 1; sleep 0.2; done; }
logc() { local n; n=$(grep -c "$1" "$W/gui.log" 2>/dev/null || true); echo "${n:-0}"; }
log_at_least() { [ "$(logc "$1")" -ge "$2" ]; }
J() { HAETTY_LOG=warn $BIN status --json 2>/dev/null; }
nsess() { J | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)['sessions']))" 2>/dev/null; }
nsess_is() { [ "$(nsess)" = "$1" ]; }
has_sess() { [ "${1:-1}" -le "$(nsess || echo 0)" ]; }
sess() { J | python3 -Ic "import json,sys; s=json.load(sys.stdin)['sessions']; print(s[-1]['$1'] if s else '')" 2>/dev/null; }
grid() { echo "$(sess cols)x$(sess rows)"; }
shows() { local i; for i in $(seq 100); do HAETTY_LOG=warn $BIN status --screen "$(sess id)" 2>/dev/null | grep -q -- "$1" && return 0; sleep 0.2; done; return 1; }
not_shows() { ! HAETTY_LOG=warn $BIN status --screen "$(sess id)" 2>/dev/null | grep -q -- "$1"; }
tops() { local i; for i in $(seq 100); do HAETTY_LOG=warn $BIN status --screen "$(sess id)" 2>/dev/null | head -1 | grep -q -- "$1" && return 0; sleep 0.2; done; return 1; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.4; }
key_act() { local c0; c0=$(logc "$2"); xdotool key --clearmodifiers "$1"; waitfor 20 log_at_least "$2" $(( c0 + 1 )); }
typ() { xdotool type --delay 15 "$1"; sleep 0.2; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/px-real-$1.png" 2> /dev/null; }
clip() { xclip -o -selection "${1:-clipboard}" 2>/dev/null; }
clip_is() { [ "$(clip "$1")" = "$2" ]; }
clip_not() { [ "$(clip "$1")" != "$2" ]; }
file_is() { [ "$(cat "$1" 2>/dev/null)" = "$2" ]; }
file_exists() { [ -e "$1" ]; }
file_nonempty() { [ -s "$1" ]; }
setclip() { printf '%s' "$2" | xclip -i -selection "$1"; waitfor 10 clip_is "$1" "$2"; }
cells() { CW=$(( (WIDTH - 20) / $1 )); CH=$(( (HEIGHT - 12) / $2 )); OX=$(( (WIDTH - $1*CW) / 2 )); OY=$(( (HEIGHT - $2*CH) / 2 )); }
cx() { echo $(( OX + $1*CW + CW/2 )); }; cy() { echo $(( OY + $1*CH + CH/2 )); }
to() { xdotool mousemove --window $GW "$(cx $1)" "$(cy $2)"; sleep 0.15; }
drag() {
  [ -n "${5:-}" ] && xdotool keydown $5
  to $1 $2; xdotool mousedown 1; sleep 0.15; to $(( ($1 + $3) / 2 )) $(( ($2 + $4) / 2 )); to $3 $4; xdotool mouseup 1
  [ -n "${5:-}" ] && xdotool keyup $5
  sleep 0.3
}
clicks() { to $1 $2; xdotool click --repeat $3 --delay 80 1; sleep 0.4; }
copy() { key_act ctrl+shift+c "action copy"; sleep 0.2; }
copy_wait() { local c0; c0=$(logc "copied .* to Clipboard"); key_act ctrl+shift+c "action copy"; waitfor 20 log_at_least "copied .* to Clipboard" $(( c0 + 1 )); waitfor 10 clip_not clipboard sentinel; }
resizes() { logc "resize session"; }
start() {
  local s0
  s0=$(( $(wc -l < "$W/gui.log" 2>/dev/null || echo 0) + 1 ))
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 20 xdotool search --sync --onlyvisible --pid $GP | head -1)
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus 2>/dev/null)" = "$GW" ] && break; sleep 0.3; done
  for _ in $(seq 100); do tail -n +"$s0" "$W/gui.log" 2>/dev/null | grep -q "focused true" && break; sleep 0.2; done
  waitfor 20 has_sess 1
  shows '\$ '
  eval "$(xdotool getwindowgeometry --shell $GW)"
}
stop() { kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"; sleep 0.6; }
cd $W/work || exit 2

start --cols 100 --rows 24 --restore-tabs false --start-folder launch; cells 100 24
typ "clear; cat lines.txt"; tops '^alpha beta'; shows 'rect23'
g0=$(grid); r0=$(resizes)
setclip clipboard sentinel; setclip primary sentinel
drag 0 0 4 0; waitfor 15 clip_is primary alpha; copy_wait
[ "$(clip)" = alpha ] && ok "drag then Ctrl+Shift+C: the clipboard has \"alpha\"" || bad "drag copy" "$(clip)"
[ "$(clip primary)" = alpha ] && ok "copy-on-select: the primary selection has it too" || bad "primary" "$(clip primary)"
shot drag
setclip primary sentinel; drag 0 1 3 1; waitfor 15 clip_not primary sentinel
[ "$(clip primary)" = "한글" ] && ok "a drag over two Hangul characters gives them" || bad "hangul" "$(clip primary)"
setclip primary sentinel; drag 1 1 2 1; waitfor 15 clip_not primary sentinel
[ "$(clip primary)" = "한글" ] && ok "from the second cell of 한 to the first of 글: both whole" || bad "wide cells" "$(clip primary)"
setclip primary sentinel; clicks 12 0 2; waitfor 15 clip_not primary sentinel
[ "$(clip primary)" = "beta-gamma" ] && ok "double click: the word beta-gamma (- is a word character)" || bad "double" "$(clip primary)"
setclip primary sentinel; clicks 30 3 3; waitfor 15 clip_not primary sentinel
[ "$(clip primary)" = "$LONG" ] && ok "triple click on a wrapped line's second row: the whole line, no newline (${#LONG} chars)" || bad "triple" "$(clip primary | head -c 80)"
setclip primary sentinel; drag 0 0 4 0; waitfor 15 clip_is primary alpha
to 9 0; xdotool keydown shift click 1 keyup shift; waitfor 15 clip_is primary "alpha beta"
[ "$(clip primary)" = "alpha beta" ] && ok "Shift+click extends the selection to \"alpha beta\"" || bad "shift+click" "$(clip primary)"
setclip primary sentinel; drag 0 4 5 5 alt; waitfor 15 clip_not primary sentinel
[ "$(clip primary)" = "$(printf 'rect11\nrect21')" ] && ok "Alt+drag: a rectangle, one line per row" || bad "rect" "$(clip primary | od -c | head -3)"
shot rect
rm -f $W/push
typ "(while [ ! -e $W/push ]; do sleep 0.05; done; seq 1 30) &"
shows '\[1\]'
setclip primary sentinel; drag 0 0 4 0; waitfor 15 clip_is primary alpha
touch $W/push
shows '^30 *$'
setclip clipboard sentinel; copy_wait
[ "$(clip)" = alpha ] && ok "output pushed the selected row up into the scrollback: it still copies \"alpha\"" || bad "follow" "$(clip)"
typ "clear; cat lines.txt"; tops '^alpha beta'; shows 'rect23'
setclip primary sentinel; drag 0 0 4 0; waitfor 15 clip_is primary alpha; key Escape; setclip clipboard sentinel; copy
[ "$(clip)" = sentinel ] && ok "Esc clears the selection: Ctrl+Shift+C copies nothing" || bad "esc" "$(clip)"
setclip primary sentinel; drag 0 0 4 0; waitfor 15 clip_is primary alpha
k0=$(logc "key Backspace Release"); xdotool type q; sleep 0.2; xdotool key --clearmodifiers BackSpace; waitfor 15 log_at_least "key Backspace Release" $(( k0 + 1 ))
setclip clipboard sentinel; copy
[ "$(clip)" = sentinel ] && ok "typing clears the selection" || bad "typing" "$(clip)"
setclip clipboard sentinel; copy
[ "$(clip)" = sentinel ] && ok "Ctrl+Shift+C without a selection does nothing" || bad "no selection" "$(clip)"
setclip primary sentinel; drag 0 0 4 0; waitfor 15 clip_is primary alpha
rm -f $W/paste.txt
typ "cat > $W/paste.txt"; waitfor 15 file_exists "$W/paste.txt"
to 10 10; xdotool click 2; sleep 0.4; key Return; key ctrl+d
waitfor 15 file_is "$W/paste.txt" alpha
[ "$(cat $W/paste.txt 2>/dev/null)" = alpha ] && ok "a middle click pastes the primary selection" || bad "middle" "$(cat $W/paste.txt 2>&1)"
typ "printf '\\033]52;c;%s\\a' \$(printf osc52-ok | base64)"
waitfor 15 clip_is clipboard osc52-ok
[ "$(clip)" = osc52-ok ] && ok "OSC 52 from the program still reaches the clipboard" || bad "osc52" "$(clip)"
[ "$(grid)" = "$g0" ] && [ "$(resizes)" = "$r0" ] && ok "while selecting: the grid unchanged ($g0), 0 resize lines" || bad "resize" "$(grid) $(resizes) vs $r0"
grep -qE "alpha|beta-gamma|rect11|osc52-ok" $W/gui.log && bad "log" "selected text in the GUI log" || ok "no selected text in the GUI log"

key_act ctrl+shift+t "action new_tab"; waitfor 20 nsess_is 2; shows '\$ '
typ "clear; seq 1 400"; shows '^400 *$'
setclip primary sentinel
to 0 3; xdotool mousedown 1; sleep 0.2; to 0 2; to 1 0; sleep 5; to 2 0; sleep 0.3; xdotool mouseup 1
waitfor 15 clip_not primary sentinel
n=$(clip primary | wc -l); second=$(clip primary | sed -n 2p); penult=$(clip primary | sed -n "${n}p")
[ "$n" -gt 30 ] && [ "${second:-999}" -lt 370 ] && [ "$((penult - second))" = "$((n - 2))" ] \
  && ok "a drag onto the tab bar scrolls into the scrollback: whole lines $second to $penult in order" \
  || bad "autoscroll" "$n lines, '$second' to '$penult'"
key_act ctrl+shift+w "action close_tab"; key_act ctrl+shift+w "action close_tab"; waitfor 20 nsess_is 1

typ "python3 -I $E2E/select-prog.py $W"; shows 'MOUSE READY'
setclip primary sentinel
drag 0 0 2 0
waitfor 15 file_nonempty "$W/mouse.bin"
[ -s $W/mouse.bin ] && grep -q $'\e\\[<' $W/mouse.bin && ok "mouse reporting on: a plain drag goes to the program" || bad "to the program" "$(od -c $W/mouse.bin | head -2)"
[ "$(clip primary)" = sentinel ] && ok "...and selects nothing" || bad "plain drag selected" "$(clip primary)"
s0=$(stat -c %s $W/mouse.bin)
drag 0 0 6 0 shift; waitfor 15 clip_is primary "ALT one"
[ "$(stat -c %s $W/mouse.bin)" = "$s0" ] && ok "Shift+drag: no byte reaches the program" || bad "shift to program" "$(stat -c %s $W/mouse.bin) vs $s0"
[ "$(clip primary)" = "ALT one" ] && ok "Shift+drag on the alternate screen selects \"ALT one\"" || bad "alt select" "$(clip primary)"
shot alt
setclip primary sentinel; drag 0 0 6 0 shift; waitfor 15 clip_is primary "ALT one"; key Escape
[ ! -s $W/esc.bin ] && ok "selection-esc = clear (default): the Esc over a selection does not reach the program" || bad "esc to program" "$(od -c $W/esc.bin | head -2)"
setclip primary sentinel; drag 0 0 6 0 shift; waitfor 15 clip_is primary "ALT one"
touch $W/rewrite; shows 'ALT changed row'; setclip clipboard sentinel; copy
[ "$(clip)" = sentinel ] && ok "the program rewrote the selected row: the selection is gone" || bad "rewrite" "$(clip)"
touch $W/quit; waitfor 15 not_shows 'MOUSE READY'

typ "claude"; shows 'fake claude: one edit'
key_act ctrl+shift+d "action diff_view"; sleep 0.3
setclip clipboard sentinel
drag 0 2 99 8; copy_wait
clip | grep -q "f5() -> u32 { 50 }" && ok "a selection inside the diff overlay copies its text" || bad "diff" "$(clip | head -5)"
shot diff
key Escape; key Escape
[ "$(grid)" = "$g0" ] && ok "the grid is still $g0" || bad "grid end" "$(grid)"
stop
rm -f $W/quit $W/rewrite $W/esc.bin $W/mouse.bin
start --cols 100 --rows 24 --restore-tabs false --start-folder launch --selection-esc clear-and-send; cells 100 24
typ "python3 -I $E2E/select-prog.py $W"; shows 'MOUSE READY'
setclip primary sentinel; drag 0 0 6 0 shift; waitfor 15 clip_is primary "ALT one"
key Escape; waitfor 15 file_nonempty "$W/esc.bin"; setclip clipboard sentinel; copy
[ "$(clip)" = sentinel ] && ok "selection-esc = clear-and-send: the Esc cleared the selection" || bad "esc clear" "$(clip)"
[ "$(stat -c %s $W/esc.bin 2>/dev/null)" = 1 ] && ok "...and reached the program as one Esc byte" || bad "esc send" "$(od -c $W/esc.bin 2>&1 | head -2)"
touch $W/quit; waitfor 15 not_shows 'MOUSE READY'
stop
echo "TOTAL select.sh: $P passed, $F failed"
[ $F = 0 ]
