#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/sidebarrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
SID=0f0fc5c9-9b5a-4538-81fb-def23b2a894b
KEY=$(echo "$W/work" | sed 's/[^A-Za-z0-9]/-/g')
TP=$W/claude/projects/$KEY/$SID.jsonl
mkdir -p $W/claude/projects/$KEY/$SID/subagents
echo '{"type":"user","message":{"content":"hi"}}' > $TP
cat > $W/claude/projects/$KEY/$SID/subagents/agent-a1.jsonl <<'EOF'
{"type":"user","timestamp":"2026-11-17T12:00:00.000Z","message":{"role":"user","content":"List the files of the parser crate"}}
{"type":"assistant","timestamp":"2026-11-17T12:00:02.000Z","message":{"content":[{"type":"tool_use","name":"Glob","input":{"pattern":"src/**/*.rs"}}],"usage":{"input_tokens":3,"cache_read_input_tokens":14000,"output_tokens":120}}}
{"type":"assistant","timestamp":"2026-11-17T12:00:04.000Z","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/w/src/parser.rs"}}],"usage":{"input_tokens":2,"output_tokens":80}}}
{"type":"assistant","timestamp":"2026-11-17T12:00:09.000Z","message":{"content":[{"type":"text","text":"The parser crate has 4 files; parser.rs holds the loop."}],"usage":{"input_tokens":1,"output_tokens":40}}}
EOF
printf 'observe-new-tabs = true\n' > $W/cfg/config
cat > $W/bin/claude <<EOF
#!/bin/sh
printf '%s\n' "\$@" > $W/claude-args
h() { printf '%s' "\$2" | $BIN hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","transcript_path":"$TP","cwd":"$W/work"'
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-haiku-5-5\"}"
h UserPromptSubmit "{\$base}"
echo "fake claude ready"
while [ ! -e $W/step2 ]; do sleep 0.1; done
for a in a1:Explore a2:general-purpose a4:Plan a5:Explore; do
  id=\${a%%:*}; ty=\${a#*:}
  h PreToolUse "{\$base,\"tool_name\":\"Agent\",\"tool_use_id\":\"t\$id\",\"tool_input\":{\"subagent_type\":\"\$ty\"}}"
  h SubagentStart "{\$base,\"agent_id\":\"\$id\",\"agent_type\":\"\$ty\"}"
  bg=completed; [ \$id = a5 ] && bg=async_launched
  h PostToolUse "{\$base,\"tool_name\":\"Agent\",\"tool_use_id\":\"t\$id\",\"tool_response\":{\"status\":\"\$bg\",\"agentId\":\"\$id\",\"resolvedModel\":\"claude-haiku-5-5\"}}"
done
h PreToolUse "{\$base,\"agent_id\":\"a2\",\"agent_type\":\"general-purpose\",\"tool_name\":\"Agent\",\"tool_use_id\":\"ta3\",\"tool_input\":{\"subagent_type\":\"Explore\",\"isolation\":\"worktree\"}}"
h SubagentStart "{\$base,\"agent_id\":\"a3\",\"agent_type\":\"Explore\"}"
h PostToolUse "{\$base,\"agent_id\":\"a2\",\"agent_type\":\"general-purpose\",\"tool_name\":\"Agent\",\"tool_use_id\":\"ta3\",\"tool_response\":{\"status\":\"async_launched\",\"agentId\":\"a3\",\"resolvedModel\":\"claude-sonnet-5-5\"}}"
h PreToolUse "{\$base,\"agent_id\":\"a1\",\"agent_type\":\"Explore\",\"tool_name\":\"Read\",\"tool_input\":{\"file_path\":\"$W/work/src/very/long/folder/parser.rs\"}}"
h PreToolUse "{\$base,\"agent_id\":\"a3\",\"agent_type\":\"Explore\",\"tool_name\":\"Grep\",\"tool_input\":{\"pattern\":\"fn parse\"}}"
h PostToolUse "{\$base,\"agent_id\":\"a4\",\"agent_type\":\"Plan\",\"tool_name\":\"Edit\",\"tool_input\":{\"file_path\":\"$W/work/src/lib.rs\",\"old_string\":\"a\",\"new_string\":\"b\"}}"
echo "agents running"
while [ ! -e $W/step3 ]; do sleep 0.1; done
h PermissionRequest "{\$base,\"agent_id\":\"a3\",\"agent_type\":\"Explore\",\"tool_name\":\"Bash\"}"
echo "asking"
read line
h SessionEnd "{\$base,\"reason\":\"prompt_input_exit\"}"
echo "fake claude ended"
EOF
chmod +x $W/bin/claude
J() { HAETTY_LOG=warn $BIN status --json; }
sess() { J | python3 -Ic "import json,sys; s=json.load(sys.stdin)['sessions']; print(s[-1]['$1'] if s else '')"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.5; }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.8 && pnmtopng $W/f.ppm > "$OUT/ph-$1.png" 2> /dev/null; }
waitfor() { for i in $(seq 1 50); do grep -q "$1" "$2" 2>/dev/null && return 0; sleep 0.2; done; return 1; }
until_true() { local i; for i in $(seq 75); do eval "$1" && return 0; sleep 0.2; done; return 1; }
cd $W/work || exit 2
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
stop() { kill $GP 2>/dev/null; sleep 0.5; haetty_stop_daemon "$BIN"; sleep 0.6; }
cpu() {
  local a b; a=$(awk '{print $14+$15}' /proc/$1/stat); sleep $2; b=$(awk '{print $14+$15}' /proc/$1/stat)
  python3 -Ic "print(round(($b-$a)*100/$(getconf CLK_TCK)/$2, 2))"
}

start --cols 130 --rows 30 --start-folder launch
cols0=$(sess cols); rows0=$(sess rows); [ -n "$cols0" ] && [ "$cols0" -le 90 ] && ok "a shell tab with the sidebar docked: $cols0 terminal columns of 130" || bad "docked" "cols=$cols0"
shot 4-shell-tab
typ "claude --model haiku"
sleep 1.5
grep -qx -- "--settings" $W/claude-args && grep -qx -- "--model" $W/claude-args && ok "the proxy added --settings and kept --model haiku" || bad "args" "$(tr '\n' ' ' < $W/claude-args 2>/dev/null)"
[ "$(sess claude_session)" = "$SID" ] && ok "the shell tab is a Claude Code tab at SessionStart" || bad "claude tab" "$(sess claude_session)"
[ "$(sess cols)x$(sess rows)" = "${cols0}x$rows0" ] && ok "the grid is unchanged (${cols0}x$rows0)" || bad "grid" "$(sess cols)x$(sess rows)"
shot 1-claude-no-agents
touch $W/step2; sleep 1.5
A=$(HAETTY_LOG=warn $BIN agents --json)
echo "$A" | python3 -Ic "
import json,sys; d=json.load(sys.stdin)['sessions'][0]['agents']
ids={a['id']:a for a in d}
assert len(d)==5, d
assert ids['a3']['parent']=='a2' and ids['a3']['depth']==2 and ids['a3']['worktree'] and ids['a3']['model']=='claude-sonnet-5-5', ids['a3']
assert ids['a5']['state']=='background' and ids['a1']['tool']=='Read' and ids['a1']['target']=='parser.rs'
" 2>&1 && ok "haetty agents: 5 agents, a3 nested under a2 (worktree, sonnet), a5 in the background" || bad "agents" "$A"
T=$(HAETTY_LOG=warn $BIN agents); echo "$T" | grep -q "◌ Explore haiku" && ok "haetty agents (text): $(echo "$T" | wc -l) lines" || bad "agents text" "$T"
[ "$(sess cols)x$(sess rows)" = "${cols0}x$rows0" ] && ok "agents starting changed no grid" || bad "grid" "$(sess cols)x$(sess rows)"
shot 2-claude-agents-nested
c_gui=$(cpu $GP 10)
DP=$(J | sed -n 's/.*"daemon_pid":\([0-9]*\).*/\1/p'); c_d=$(cpu $DP 5)
echo "INFO idle CPU with 5 agents running: GUI ${c_gui}% (10 s), daemon ${c_d}% (5 s)"
python3 -Ic "import sys; sys.exit(0 if $c_gui < 3.0 else 1)" && ok "GUI idle CPU ${c_gui}% < 3% with agents running" || bad "idle CPU" "$c_gui%"
touch $W/step3; sleep 1.2
[ "$(sess attention)" = Ask ] && ok "an agent's question: the tab asks (attention Ask)" || bad "ask" "$(sess attention)"
shot 3-claude-agent-asks
typ "q"; sleep 1.2
[ -z "$(sess claude_session)" ] && ok "claude ended: a shell tab again" || bad "shell again" "$(sess claude_session)"
[ "$(sess cols)x$(sess rows)" = "${cols0}x$rows0" ] && ok "back to a shell: the grid unchanged" || bad "grid" "$(sess cols)x$(sess rows)"
shot 5-back-to-shell
rm -f $W/step2 $W/step3
printf "%s\n" "claude --model haiku --add-dir '/w/my dir 한글' --permission-mode=acceptEdits --api-key=sk-ant-0000 --dangerously-skip-permissions 'fix the parser'" > $W/start-claude
typ ". $W/start-claude"; sleep 1.5
stop
grep -q "my dir 한글" $W/state/tabs/last.tsv && [ "$(stat -c %a $W/state/tabs/last.tsv)" = 600 ] && ok "the tab set keeps claude's arguments, mode 0600" || bad "tab set" "$(stat -c %a $W/state/tabs/last.tsv)"
grep -q "sk-ant\|fix the parser" $W/state/tabs/last.tsv && bad "kept" "a key or the prompt in the tab set" || ok "no key-like value and no prompt in the tab set"
rm -f $W/claude-args
start --cols 130 --rows 30 --start-folder launch
for i in $(seq 1 30); do [ -s $W/claude-args ] && break; sleep 0.2; done
want=$(printf '%s\n' --model haiku --add-dir "/w/my dir 한글" --permission-mode=acceptEdits --dangerously-skip-permissions --resume "$SID")
[ "$(grep -v -x -e --settings -e '/.*settings.*json' $W/claude-args)" = "$want" ] && ok "restored: claude <its arguments> --resume $SID, in order, quoted" || bad "restore" "$(tr '\n' '|' < $W/claude-args 2>/dev/null)"
grep -qx -- "--settings" $W/claude-args && ok "the resumed claude went through the proxy too" || bad "resume proxy" "-"
touch $W/step2; sleep 1
stop
printf 'observe-new-tabs = true\nrestore-claude-args = none\n' > $W/cfg/config
rm -f $W/claude-args $W/step2
start --cols 130 --rows 30 --start-folder launch
for i in $(seq 1 30); do [ -s $W/claude-args ] && break; sleep 0.2; done
[ "$(grep -v -x -e --settings -e '/.*settings.*json' $W/claude-args)" = "$(printf '%s\n' --resume "$SID")" ] && ok "restore-claude-args = none: claude --resume $SID only" || bad "none" "$(tr '\n' '|' < $W/claude-args 2>/dev/null)"
touch $W/step2; sleep 1
stop
printf 'observe-new-tabs = true\n' > $W/cfg/config

rm -f $W/step2 $W/step3 $W/state/tabs/last.tsv
start --cols 100 --rows 30 --restore-tabs false --start-folder launch
c0=$(sess cols); [ "$c0" = 100 ] && ok "narrow: no sidebar, the terminal has all 100 columns" || bad "narrow" "$c0"
typ "claude"; sleep 1.2; touch $W/step2; sleep 1.2
key ctrl+shift+s
[ "$(sess cols)" = 100 ] && ok "the sidebar over the terminal: the grid stays 100 columns" || bad "overlay grid" "$(sess cols)"
shot 6-narrow-overlay
key Down; key Return; sleep 1
shot 7-agent-record
key Escape
key ctrl+shift+s
stop
for n in 120 121; do
  rm -f $W/step2 $W/step3 $W/state/tabs/last.tsv
  start --cols $n --rows 30 --restore-tabs false --start-folder launch
  typ "claude"; sleep 1.2; touch $W/step2; sleep 1.2
  c=$(sess cols)
  if [ $n = 120 ]; then
    [ "$c" = 120 ] && ok "120 columns: the sidebar is over the terminal, the grid keeps 120" || bad "120 cols" "$c"
  else
    [ "$c" = 79 ] && ok "121 columns: the sidebar is docked, the terminal has 79" || bad "121 cols" "$c"
  fi
  shot 8-width-$n
  stop
done
rm -f $W/step2 $W/step3 $W/state/tabs/last.tsv $W/claude-args
ZSH=$(command -v zsh) || bad "zsh" "not installed (the shell integration needs it)"
mkdir -p $W/zhome/.local/bin; cp $W/bin/claude $W/zhome/.local/bin/claude
printf 'PATH=$HOME/.opencode/bin:$HOME/.local/bin:$PATH\nPS1="%%%% "\n' > $W/zhome/.zshrc
HOME=$W/zhome SHELL=$ZSH start --cols 130 --rows 30 --restore-tabs false --start-folder launch
until_true 'HAETTY_LOG=warn $BIN status --screen "$(sess id)" 2>/dev/null | grep -q "^% "'
typ "claude"; until_true 'grep -qx -- "--settings" $W/claude-args 2>/dev/null'; sleep 0.3
grep -qx -- "--settings" $W/claude-args && ok "zsh with ~/.local/bin first: claude went through the proxy" || bad "zsh proxy" "$(tr '\n' ' ' < $W/claude-args 2>/dev/null)"
touch $W/step2; until_true '[ "$(sess claude_session)" = "$SID" ]'
until_true '[ "$(HAETTY_LOG=warn $BIN agents --json | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)[\"sessions\"][0][\"agents\"]))" 2>/dev/null)" = 5 ]'
[ "$(sess claude_session)" = "$SID" ] && ok "zsh: the sidebar's Lead (a Claude Code tab)" || bad "zsh lead" "$(sess claude_session)"
N=$(HAETTY_LOG=warn $BIN agents --json | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)['sessions'][0]['agents']))" 2>/dev/null)
[ "$N" = 5 ] && ok "zsh: the sidebar's Agents (5)" || bad "zsh agents" "$N"
shot 9-zsh-local-bin-first
SID2=$(sess id)
key ctrl+shift+e
xdotool type --delay 20 "zzqq"; key Down; key Down
HAETTY_LOG=warn $BIN screen $SID2 | grep -q zzqq && bad "sidebar focus" "typed text reached the program" || ok "Ctrl+Shift+E: typed text did not reach the program"
shot 10-sidebar-focus
key Escape
xdotool type --delay 20 "yyww"; sleep 0.5
HAETTY_LOG=warn $BIN screen $SID2 | grep -q yyww && ok "Esc: the terminal has the keyboard again" || bad "sidebar unfocus" "$(HAETTY_LOG=warn $BIN screen $SID2 | tail -3)"
stop
for th in "haetty classic" "IBM 5153 CGA (Black)"; do
  rm -f $W/step2 $W/step3 $W/state/tabs/last.tsv
  printf 'observe-new-tabs = true\ntheme = %s\n' "$th" > $W/cfg/config
  start --cols 130 --rows 30 --restore-tabs false --start-folder launch
  typ "claude"; sleep 1.2; touch $W/step2; sleep 1.2
  shot "8-theme-$(echo "$th" | tr 'A-Z ()' 'a-z-' | tr -s - | sed 's/-$//')"
  stop
done
rm -f $W/state/tabs/*.tsv
printf 'sidebar-key = tab\nkeybind = ctrl+shift+w=close_tab\nkeybind = ctrl+shift+y=reopen_closed_tab\n' > $W/cfg/config
start --cols 130 --rows 30 --restore-tabs false --start-folder launch
tabs() { J | python3 -Ic "import json,sys; print(len(json.load(sys.stdin)['sessions']))"; }
key ctrl+shift+t; until_true '[ "$(tabs)" = 2 ]' && ok "a second tab" || bad "second tab" "$(tabs)"
key ctrl+shift+s; until_true '[ "$(sess cols)" = 130 ]' && ok "sidebar-key = tab: the second tab has the whole width" || bad "this tab" "$(sess cols)"
key ctrl+shift+w; key ctrl+shift+w; until_true '[ "$(tabs)" = 1 ]' && ok "the second tab is closed" || bad "close" "$(tabs)"
[ "$(sess cols)" = 88 ] && ok "the first tab keeps the sidebar" || bad "the other tab" "$(sess cols)"
key ctrl+shift+y; key Return; until_true '[ "$(tabs)" = 2 ]' && ok "the closed tab is open again" || bad "reopen" "$(tabs)"
until_true '[ "$(sess cols)" = 130 ]' && ok "it has no sidebar and the whole width" || bad "reopened" "$(sess cols)"
stop
echo "TOTAL sidebar.sh: $P passed, $F failed"
[ $F = 0 ]
