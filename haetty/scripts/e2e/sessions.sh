#!/usr/bin/env bash
# Inside xvfb.sh: the session browser (stage P4). 500 fake transcripts (fake-transcripts.py: broken lines, one in
# progress, one without a name, one renamed, subagents) and a big one (SESS_BIG_MB, default 300); `haetty sessions
# --json` cold and from the saved index (budget: 200 ms, +10 MB); the overlay from Ctrl+Shift+O and the palette;
# Enter continues a closed conversation in a new tab (`--resume ID` to the configured claude) and then goes to that
# tab instead of a second one; f forks (`--resume ID --fork-session`); d shows the last Edit; r names, p pins, h hides
# (haetty's state folder only); a claude without the integration in a shell tab is found by its project. Writes only in $HAETTY_RUN.
# usage: sessions.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/sessrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/bin2 $W/home $W/claude $W/state $W/cfg $W/in $W/p
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
cat > $W/rec.py <<'EOF'
import os, sys, tty
path = os.path.join(sys.argv[1], str(os.getpid()))
open(path + '.args', 'w').write('\n'.join(sys.argv[2:]))
tty.setraw(0)
while os.read(0, 4096):
    pass
EOF
printf '#!/bin/sh\nexec python3 -I %s %s "$@"\n' "$W/rec.py" "$W/in" > $W/bin/claude; chmod +x $W/bin/claude
cp /bin/bash $W/bin2/claude
printf 'worker-command = %s\nsidebar = false\n' "$W/bin/claude" > $W/cfg/config
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
J() { HAETTY_LOG=warn $BIN status --json; }
n_sessions() { J | python3 -Ic 'import json,sys; print(len([s for s in json.load(sys.stdin)["sessions"] if s["state"]=="running"]))'; }
S() { HAETTY_LOG=warn $BIN sessions --json; }
conv() { S | python3 -Ic "import json,sys; print([c.get('$2') for c in json.load(sys.stdin)['conversations'] if c['id']=='$1'][0])"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
args_with() { grep -l -- "$1" $W/in/*.args 2>/dev/null | head -1; }
id() { python3 -Ic "import uuid,sys; print(uuid.uuid5(uuid.UUID('6f0c2a5e-0000-4000-8000-000000000000'), sys.argv[1]))" "$1"; }
for d in alpha beta gamma delta epsilon big; do mkdir -p $W/p/$d; done
BIG=$(python3 -I "$E2E/fake-transcripts.py" $W/claude/projects 500 "${SESS_BIG_MB:-300}" $W/p)
C1=$(id 1) C2=$(id 2) C3=$(id 3) C4=$(id 4) C5=$(id 5)
echo "transcripts: $(du -sm $W/claude/projects | cut -f1) MB, big one ${SESS_BIG_MB:-300} MB"

# 1. haetty sessions --json: cold (everything read), then from the saved index.
measure() { /usr/bin/time -f "%M" -o $W/rss env HAETTY_LOG=warn $BIN sessions --json > $W/s.json; cat $W/rss; }
RSS_COLD=$(measure); cp $W/s.json $W/cold.json
read COUNT COLD BAD1 PART2 NAME3 NAME4 AG5 BIGTOK <<< "$(python3 -Ic "
import json; d = json.load(open('$W/s.json')); c = {x['id']: x for x in d['conversations']}
print(len(c), d['read_ms'], c['$C1']['bad_lines'], c['$C2']['name'].replace(' ', '_'), c['$C3']['name'].replace(' ', '_'), c['$C4']['name'].replace(' ', '_'), c['$C5']['agents'], c['$BIG']['tokens'])")"
[ "$COUNT" = 501 ] && ok "501 conversations listed (cold read: $COLD ms, max RSS $RSS_COLD KB)" || bad "count" "$COUNT"
[ "$BAD1" = 2 ] && ok "broken lines counted, the rest read" || bad "broken" "$BAD1"
[ "$PART2" = Conversation_2 ] && ok "a line still being written is left for later" || bad "in progress" "$PART2"
[ "$NAME3" = "(no_name)" ] && ok "a conversation without a title or a prompt: (no name)" || bad "no name" "$NAME3"
[ "$NAME4" = "Renamed_by_/rename" ] && ok "/rename's title wins over the generated one" || bad "renamed" "$NAME4"
[ "$AG5" = 2 ] && ok "subagents counted" || bad "agents" "$AG5"
[ "$BIGTOK" -gt 0 ] && ok "the big transcript read to its end ($BIGTOK tokens)" || bad "big" "$BIGTOK"
[ "$(stat -c %a $W/state/conversations.idx)" = 600 ] && ! grep -q xxxxxxxx $W/state/conversations.idx && ok "the index: private, no tool output in it" || bad "index" "$(stat -c %a $W/state/conversations.idx)"
RSS_WARM=$(measure)
WARM=$(python3 -Ic "import json; print(json.load(open('$W/s.json'))['read_ms'])")
mv $W/claude/projects $W/claude/projects.off; mkdir $W/claude/projects
RSS_NONE=$(measure); rm -rf $W/claude/projects; mv $W/claude/projects.off $W/claude/projects
DELTA=$(( (RSS_WARM - RSS_NONE) / 1024 ))
[ "$WARM" -lt 200 ] && ok "from the saved index: $WARM ms (budget 200 ms)" || bad "warm budget" "$WARM ms"
[ "$DELTA" -le 10 ] && ok "index memory: +$DELTA MB over no transcripts (budget +10 MB; $RSS_NONE → $RSS_WARM KB)" || bad "memory" "+$DELTA MB"

# 2. The window: a shell tab in gamma; a claude without the integration in it.
cd $W/p/gamma
setsid $BIN --cols 160 --rows 32 --restore-tabs false > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
typ "$W/bin2/claude -c 'sleep 600; true'"; key Return; sleep 1
GAMMA=$(python3 -Ic "import json; c=[x for x in json.load(open('$W/cold.json'))['conversations'] if x['project'].endswith('/gamma')]; print(max(c, key=lambda x: x['last_ms'])['id'])")
[ "$(conv $GAMMA state)" = "integration off" ] && ok "a claude outside the proxy: its project's newest conversation shows integration off (only that: the tab does not allow observing)" || bad "unintegrated" "$(conv $GAMMA state)"

# 3. The overlay: Ctrl+Shift+O, the saved index at once, the read after it.
key ctrl+shift+o
waitlog "sessions: 501 shown" && ok "Ctrl+Shift+O: $(grep -o 'sessions: 501 shown.*' $W/gui.log | tail -1)" || bad "open" "$(grep sessions: $W/gui.log)"
waitlog "sessions: 501 transcripts" && ok "the background read: $(grep -o 'sessions: 501 transcripts.*' $W/gui.log | tail -1)" || bad "read" "$(grep sessions: $W/gui.log)"
shot p4-e2e-1-overlay
key slash; typ "renamed"; key Return; shot p4-e2e-2-filter; key Return; sleep 1.5
A=$(args_with "$C4")
[ -n "$A" ] && grep -qx -- --resume $A && [ "$(grep -A1 -x -- --resume $A | tail -1)" = "$C4" ] && ok "Enter on a closed conversation: a new tab with --resume ID" || bad "resume" "$(cat $W/in/*.args 2>/dev/null)"
[ "$(n_sessions)" = 2 ] && ok "one new tab" || bad "tabs" "$(n_sessions)"
[ "$(conv $C4 state)" = open ] && ok "haetty sessions: it is open now" || bad "state" "$(conv $C4 state)"
key ctrl+shift+o; key slash; typ "renamed"; key Return; key Return; sleep 1
[ "$(n_sessions)" = 2 ] && [ "$(ls $W/in/*.args | wc -l)" = 1 ] && ok "Enter again goes to its tab: never continued twice" || bad "twice" "$(n_sessions) $(ls $W/in)"
key ctrl+shift+o; key slash; typ "renamed"; key Return; key f; sleep 1.5
FK=$(grep -l -- --fork-session $W/in/*.args 2>/dev/null | head -1)
[ -n "$FK" ] && grep -qx -- "$C4" $FK && ok "f forks: --resume ID --fork-session in a new tab" || bad "fork" "$(cat $W/in/*.args)"

NA=$(ls $W/in/*.args | wc -l)
key ctrl+shift+o; key slash; typ "${GAMMA:0:8}"; key Return; key Return; sleep 1
[ "$(n_sessions)" = 3 ] && [ "$(ls $W/in/*.args | wc -l)" = "$NA" ] && ok "Enter on integration off goes to the shell tab that runs it" || bad "unintegrated enter" "$(n_sessions)"

C6=$(id 6)
key ctrl+shift+o; key slash; typ "${C6:0:8}"; key Return; key d
waitlog "sessions: last change shown (+1 -1)" && ok "d: the last Edit of its transcript in the diff screen" || bad "d" "$(grep 'sessions:' $W/gui.log | tail -2)"
shot p4-e2e-4-change
key Escape; sleep 0.3

# 4. Marks: haetty's own name, pinned, hidden — in the state folder only.
pal "Sessions"; waitlog "sessions: 501 shown" 6 || bad "palette" "$(grep -c 'shown' $W/gui.log)"
key slash; typ "${C3:0:8}"; key Return
key r; typ "my label"; key Return; sleep 0.5
[ "$(conv $C3 haetty_name)" = "my label" ] && [ "$(conv $C3 name)" = "my label" ] && ok "r names it in haetty" || bad "rename" "$(conv $C3 name)"
key p; key h; sleep 0.3
[ "$(conv $C3 pinned)" = True ] && [ "$(conv $C3 hidden)" = True ] && ok "p pins, h hides" || bad "marks" "$(conv $C3 pinned) $(conv $C3 hidden)"
! HAETTY_LOG=warn $BIN sessions | grep -q "my label" && ok "a hidden one is left out of the text list" || bad "hidden text" "listed"
! grep -rqs "my label" $W/claude && ok "Claude Code's files untouched" || bad "claude files" "changed"
shot p4-e2e-3-marked
key Escape; key Escape; sleep 0.3
grep -q "sessions:" $W/gui.log && ! grep -q "make the parser faster\|Conversation 4\|my label" $W/gui.log && ok "no names or prompts in the log" || bad "log" "$(grep -c 'parser faster' $W/gui.log)"

kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL sessrun: $P passed, $F failed"
