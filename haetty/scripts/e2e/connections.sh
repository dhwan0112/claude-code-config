#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/connrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/in $W/p/proj/.git
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH
unset HAETTY_PROXY_DIR
cat > $W/rec.py <<'EOF'
import os, sys, tty
path = os.path.join(sys.argv[1], str(os.getpid()))
open(path + '.args', 'w').write('\n'.join(sys.argv[2:]))
print('fake claude', ' '.join(sys.argv[2:]), flush=True)
tty.setraw(0)
while os.read(0, 4096):
    pass
EOF
printf '#!/bin/sh\nexec python3 -I %s %s "$@"\n' "$W/rec.py" "$W/in" > $W/bin/claude; chmod +x $W/bin/claude
PROJ=$W/p/proj
cat > $W/claude/.claude.json <<EOF
{"mcpServers":{"zz-user":{"type":"stdio","command":"/bin/true","env":{"KEY":"secret-value-1"}}},
 "projects":{"$PROJ":{"mcpServers":{"aa-local":{"type":"http","url":"https://example.invalid/mcp?k=secret-value-2"}}}}}
EOF
printf '{"mcpServers":{"mm-project":{"command":"/bin/false","args":["secret-value-3"]}}}\n' > $PROJ/.mcp.json
mkdir -p $W/claude/skills/one $PROJ/.claude/skills/two $W/claude/agents
echo x > $W/claude/skills/one/SKILL.md; echo x > $PROJ/.claude/skills/two/SKILL.md
printf -- '---\nname: rev\ndescription: reviews\n---\n' > $W/claude/agents/rev.md
printf '{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"secret-value-4"}]}]}}\n' > $W/claude/settings.json
SUMS=$(cat $W/claude/.claude.json $PROJ/.mcp.json $W/claude/settings.json | md5sum)
printf 'sidebar = true\n' > $W/cfg/config
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
J() { HAETTY_LOG=warn $BIN status --json; }
n_sessions() { J | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))'; }
newest() { J | python3 -Ic 'import json,sys; print(max(json.load(sys.stdin)["sessions"], key=lambda s: s["created_ms"])["id"])'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
last_args() { local n=0; until [ "$(ls $W/in/*.args 2>/dev/null | wc -l)" -ge "$1" ]; do n=$((n+1)); [ $n -gt 40 ] && return 1; sleep 0.25; done; tr '\n' ' ' < "$(ls -t $W/in/*.args | head -1)" | sed 's/ $//'; }
opened() { pal "Connections"; waitlog "connections: opened" "$1" || bad "open $1" "$(grep -c 'connections: opened' $W/gui.log)"; }

PRINTED=$(HAETTY_LOG=warn $BIN mcp install --print)
[ "$PRINTED" = "$W/bin/claude mcp add --scope user haetty-dev -e HAETTY_INSTANCE=dev -- $(readlink -f $BIN) mcp" ] && ok "mcp install --print: $PRINTED" || bad "print" "$PRINTED"

cd $PROJ || exit 2
setsid $BIN --cols 150 --rows 30 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
waitlog "tools: 3 MCP servers, 2 skills, 0 commands, 1 subagents, 0 plugins, 1 hook events" && ok "the sidebar read the project's tools: $(grep -o 'tools: .*' $W/gui.log | tail -1)" || bad "sidebar read" "$(grep 'tools:' $W/gui.log | tail -1)"
shot p5-e2e-1-sidebar
opened 1
shot p5-e2e-2-screen
N0=$(n_sessions)

key Return
A=$(last_args 1)
[ "$A" = "mcp get aa-local" ] && ok "Enter on a server: claude $A" || bad "get" "$A"
[ "$(n_sessions)" = $((N0 + 1)) ] && ok "in a new tab" || bad "tab" "$(n_sessions)"
grep -q -- "--settings" $W/in/*.args && bad "integration" "a command tab got haetty's settings" || ok "the command tab got no --settings"
grep -q "secret-value" $W/gui.log && bad "log" "a server's value in the log" || ok "no server value in the log"

opened 2; key Down Down Down; key Return
A=$(last_args 2); [ "$A" = "mcp list" ] && ok "Check every server's state: claude $A" || bad "list" "$A"

opened 3; key Down; key x; shot p5-e2e-3-armed; key Escape; key Return
A=$(last_args 3); [ "$A" = "mcp get mm-project" ] && ok "Esc disarms: Enter gets again" || bad "disarm" "$A"
opened 4; key Down Down; key x; key Return
A=$(last_args 4); [ "$A" = "mcp remove zz-user --scope user" ] && ok "x then Enter: claude $A" || bad "remove" "$A"

opened 5; key End; key Return
A=$(last_args 5); [ "$A" = "${PRINTED#$W/bin/claude }" ] && ok "Install haetty's server: claude $A" || bad "install" "$A"

TYPED="claude mcp add --scope local"
shows() { local n=0; until S=$(HAETTY_LOG=warn $BIN status --screen "$(newest)") && echo "$S" | grep -q -- "$1"; do n=$((n+1)); [ $n -gt "${2:-32}" ] && return 1; sleep 0.25; done; }
opened 6; key Down Down Down Down; key Return
shows "$TYPED" && ok "Add a server…: the command typed in a new shell tab" || bad "add typed" "$S"
[ "$(ls $W/in/*.args | wc -l)" = 5 ] && ok "and not run" || bad "add ran" "$(ls $W/in)"

opened 7; key slash; typ "proj"; key Return; shot p5-e2e-4-filter; key Return
A=$(last_args 6); [ "$A" = "mcp get mm-project" ] && ok "/ filters the servers" || bad "filter" "$A"
opened 8; key Escape; sleep 0.3
[ "$(cat $W/claude/.claude.json $PROJ/.mcp.json $W/claude/settings.json | md5sum)" = "$SUMS" ] && ok "Claude Code's files untouched" || bad "files" "changed"
key ctrl+shift+t; sleep 1
[ -n "$(ls $W/state/tabs 2>/dev/null)" ] && ! grep -rqs "mcp" $W/state/tabs && ok "no command tab in the saved tab set ($(ls $W/state/tabs | tr '\n' ' '))" || bad "tab set" "$(ls $W/state/tabs 2>&1; grep -rls mcp $W/state/tabs)"
grep -q "secret-value" $W/gui.log $W/state/*.log 2>/dev/null && bad "values" "in a log" || ok "no server, hook or header value in any log"

kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
ZSH=$(command -v zsh || true)
if [ -z "$ZSH" ]; then echo "SKIP zsh without a .zshrc: no zsh here"
elif ! "$ZSH" -fc 'autoload +X zsh-newuser-install' 2>/dev/null; then echo "SKIP zsh without a .zshrc: this zsh has no zsh-newuser-install"; else
  mkdir -p $W/zhome $W/zstate; mv $W/gui.log $W/gui1.log
  export HAETTY_SOCKET=$W/rt/z.sock HAETTY_STATE_DIR=$W/zstate
  printf 'sidebar = true\nclaude-integration = off\nshell-integration = off\nnew-tab-program = %s\n' "$ZSH" > $W/cfg/config
  HOME=$W/zhome setsid env -u ZDOTDIR $BIN --cols 150 --rows 30 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
  if ! shows "zsh-newuser-install"; then bad "zsh without a .zshrc" "its first-run screen did not come in the first tab: $S"; else
    opened 1; key Down Down Down Down; key Return
    shows "zsh-newuser-install" && ok "zsh's first-run screen is there" || bad "first-run screen" "$S"
    sleep 1; key q
    shows "$TYPED" 20 && ok "Add a server…: typed after the first-run screen was left with q" || bad "typed after q" "$S"
    [ "$(grep -c "connections: typed at the shell's prompt" $W/gui.log)" = 1 ] && ok "typed once" || bad "typed once" "$(grep 'connections:' $W/gui.log)"
    opened 2; key Down Down Down Down; key Return
    waitlog "connections: not typed, no prompt in 5 s" && ok "nothing is typed when no prompt comes; the hint shows the command" || bad "not typed" "$(grep 'connections:' $W/gui.log)"
    shot p5-e2e-5-not-typed
    shows "zsh-newuser-install" && ! echo "$S" | grep -q -- "$TYPED" && ok "the first-run screen got no text" || bad "first-run screen untouched" "$S"
    grep -q "claude mcp add" $W/gui.log && bad "log" "the typed text in the log" || ok "the typed text is not in the log"
  fi
  kill $GP 2>/dev/null; haetty_reap 20 $GP
fi
haetty_stop_daemon "$BIN"
echo "TOTAL connrun: $P passed, $F failed"
exit $((F > 0))
