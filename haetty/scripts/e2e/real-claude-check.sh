#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
. "$E2E/real-claude.sh"
W=$HAETTY_RUN/realcheck; haetty_guard $W; mkdir -p $W/rt $W/xrt $W/home $W/proj $W/share/claude/versions; chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
sids() { HAETTY_LOG=warn $BIN status --json | python3 -Ic 'import json,sys; print(" ".join(s["id"] for s in sorted(json.load(sys.stdin)["sessions"], key=lambda s: s["created_ms"])))'; }
state() { HAETTY_LOG=warn $BIN status --json | python3 -Ic "import json,sys; print([s['state'] for s in json.load(sys.stdin)['sessions'] if s['id']=='$1'][0])"; }
mkdir -p $W/cfg; echo "observe-new-tabs = true" > $W/cfg/config
V=$W/share/claude/versions/9.9.9
printf '#!/bin/sh\nexec python3 -I %s %s "$@"\n' "$E2E/trust-fake.py" "$W/claude.log" > $V; chmod +x $V
C=$(real_claude_path $V)
[ "${C##*/}" = claude ] && [ "$(readlink -f $C)" = "$(readlink -f $V)" ] && ok "a versions/X.Y.Z claude is started through a link named claude ($C)" || bad "path" "$C"
[ "$(real_claude_path /usr/local/bin/claude)" = /usr/local/bin/claude ] && ok "a path already named claude is kept" || bad "kept" "$(real_claude_path /usr/local/bin/claude)"
cd $W/proj || exit 2
setsid $BIN --cols 100 --rows 30 --restore-tabs false --start-folder launch $C > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
grep -q -- '--settings' $W/claude.log && ok "the linked claude gets haetty's integration (--settings)" || bad "integration" "$(head -1 $W/claude.log)"
A=$(sids)
out=$(real_claude_trust $BIN $A 20); rc=$?
sleep 0.8
[ $rc = 0 ] && grep -qx trusted $W/claude.log && ok "real_claude_trust: Down, then Enter on Yes ($out)" || bad "trust" "rc $rc $(tail -2 $W/claude.log)"
HAETTY_LOG=warn $BIN screen $A | grep -q 'for shortcuts' && ok "the fake claude goes on past the question" || bad "after trust" "$(HAETTY_LOG=warn $BIN screen $A | tail -3)"
real_claude_trust $BIN $A 5 > /dev/null && ok "past the question: real_claude_trust presses nothing" || bad "past" "returned 1"
key ctrl+shift+t; sleep 1.5
B=$(sids | tr ' ' '\n' | grep -vx "$A")
HAETTY_LOG=warn $BIN screen $B | grep -q '❯ No, exit' && ok "the question selects No, exit first (2.1.334)" || bad "default" "$(HAETTY_LOG=warn $BIN screen $B | tail -6)"
key Return; sleep 1
grep -qx exit $W/claude.log && [ "$(state $B)" != running ] && ok "Enter alone answers No: claude ends (the pitfall the helper avoids)" || bad "enter alone" "$(state $B) $(tail -1 $W/claude.log)"
kill $GP 2>/dev/null; haetty_reap 20 $GP
V2=$W/share/claude/versions/9.9.8
printf '#!/bin/sh\nexec python3 -I %s %s "$@"\n' "$E2E/trust-fake.py" "$W/claude-raw.log" > $V2; chmod +x $V2
setsid $BIN --cols 100 --rows 30 --restore-tabs false --start-folder launch $V2 > /dev/null 2>&1 < /dev/null & GP=$!
for _ in $(seq 40); do [ -s $W/claude-raw.log ] && break; sleep 0.25; done
grep -q -- '--settings' $W/claude-raw.log && ok "the raw versions/X.Y.Z path, without a link, gets haetty's integration (--settings)" || bad "raw path" "$(head -1 $W/claude-raw.log)"
kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL realcheck: $P passed, $F failed"
exit $((F > 0))
