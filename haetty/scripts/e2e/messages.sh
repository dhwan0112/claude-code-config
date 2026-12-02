#!/usr/bin/env bash
# Inside xvfb.sh: messages between sessions (stage PT). A GUI whose tab runs a fake `claude` (C, the coordinator) and
# a worker t1 made with `haetty task new` (S, detached); every fake records the bytes it reads. `haetty send` queues and
# the daemon delivers after the turn ends (never during a permission question), `--list`, `--cancel`, `haetty ask`
# from the worker answered by `haetty send` and by the person in the sidebar, "Stop messages to this tab", `haetty
# handoff` (a message to itself, then a new session with the summary), "Move tab to new window". Writes only in
# $HAETTY_RUN.
# usage: messages.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/msgrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/in
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
cat > $W/rec.py <<'EOF'
import os, sys, tty
path = os.path.join(sys.argv[1], str(os.getpid()))
open(path + '.env', 'w').write(''.join('%s=%s\n' % kv for kv in os.environ.items() if kv[0].startswith('HAETTY_COORD')))
open(path + '.args', 'w').write('\n'.join(sys.argv[2:]))
tty.setraw(0)
os.write(1, b'\x1b[?25l')
out = os.open(path + '.in', os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
while True:
    b = os.read(0, 4096)
    if not b:
        break
    os.write(out, b)
EOF
printf '#!/bin/sh\nexec python3 -I %s %s "$@"\n' "$W/rec.py" "$W/in" > $W/bin/claude; chmod +x $W/bin/claude
printf 'worker-command = %s\nsidebar = true\n' "$W/bin/claude" > $W/cfg/config
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
J() { HAETTY_LOG=warn $BIN status --json; }
q() { J | python3 -Ic "import json,sys; print([s['$2'] for s in json.load(sys.stdin)['sessions'] if $1][0])" 2>/dev/null; }
hk() { echo "$3" | HAETTY_SESSION_ID=$1 $BIN hook $2 > /dev/null; }
sub() { hk $1 UserPromptSubmit "{\"session_id\":\"c-$1\"}"; }
stop() { hk $1 Stop "{\"session_id\":\"c-$1\",\"last_assistant_message\":\"${2:-ok}\"}"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
pal() { key ctrl+shift+p; xdotool type --delay 30 "$1"; sleep 0.3; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
as() { local s=$1; shift; HAETTY_SESSION_ID=$s HAETTY_LOG=warn $BIN "$@"; }
pid() { q "s['id']=='$1'" pid; }
inof() { cat "$W/in/$(pid $1).in" 2>/dev/null | tr '\r' '\n'; }

R=$W/proj; mkdir -p $R; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
$G init -q -b main; echo one > $R/a.txt; $G add .; $G commit -qm one
cd $R
setsid $BIN --cols 160 --rows 32 --restore-tabs false $W/bin/claude > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
C=$(q "s['cwd'].rstrip('/')=='$R'" id)
[ -n "$C" ] && ok "coordinator tab: session $C" || bad "coordinator" "$(J)"
hk $C SessionStart "{\"session_id\":\"c-$C\"}"; sub $C; stop $C
# 1. A worker made from the coordinator's tab knows its coordinator.
out=$(as $C task new --title "Port the tests" 2>&1)
WT=$W/proj-tasks/t1-port-the-tests; sleep 1; S=$(q "s['cwd'].rstrip('/')=='$WT'" id)
[ -n "$S" ] && echo "$out" | grep -q "^t1 on " && ok "task new: worker $S" || bad "task new" "$out"
grep -qx "HAETTY_COORDINATOR=$C" "$W/in/$(pid $S).env" && ok "worker environment: HAETTY_COORDINATOR is the coordinator's session" || bad "coordinator env" "$(cat $W/in/*.env)"
grep -q "^parent=$C$" $W/state/tasks/t1.task && ok "task record: parent is the coordinator" || bad "parent" "$(cat $W/state/tasks/t1.task)"
# 2. send: queued before the worker's first turn; nothing during a question; delivered whole when its turn ends.
out=$(as $C send t1 "Start with the parser tests." 2>&1)
echo "$out" | grep -qE "^message 1 queued for $S: delivered when its turn ends" && ok "send t1: queued (no turn yet)" || bad "send queued" "$out"
as $C send --list | grep -qE "^1 message queued $C → $S: Start with the parser tests\.$" && ok "send --list: the waiting message" || bad "list" "$(as $C send --list)"
as $C send --list --json | python3 -Ic "import json,sys; m=json.load(sys.stdin)[0]; assert (m['id'],m['state'],m['to'])==(1,'queued','$S')" && ok "send --list --json" || bad "list json" "$(as $C send --list --json)"
sleep 0.5; [ -z "$(inof $S)" ] && ok "0 bytes before the worker's first turn" || bad "early" "$(inof $S | head -3)"
hk $S SessionStart "{\"session_id\":\"c-$S\"}"; sub $S
hk $S PermissionRequest "{\"session_id\":\"c-$S\",\"tool_name\":\"Bash\"}"
sleep 0.5; [ -z "$(inof $S)" ] && ok "0 bytes while a permission question waits" || bad "during question" "$(inof $S | head -3)"
stop $S; sleep 0.8
inof $S | grep -q "^\[haetty: message 1 from $C; answer with: haetty send $C" && inof $S | grep -qx "Start with the parser tests." && ok "delivered after the turn: header and text" || bad "delivery" "$(inof $S | head -5)"
[ "$(cat "$W/in/$(pid $S).in" | tr -cd '\r' | wc -c)" = 2 ] && ok "one paste (its newline) and one Enter" || bad "enter" "$(od -c "$W/in/$(pid $S).in" | tail -3)"
# 3. cancel.
sub $S
out=$(as $C send $S "never" 2>&1); id=$(echo "$out" | awk '{print $2}')
as $C send --cancel $id | grep -qx "message $id withdrawn" && ok "send --cancel $id" || bad "cancel" "$out"
stop $S; sleep 0.8
inof $S | grep -q never && bad "cancelled" "arrived" || ok "a withdrawn message never arrives"
# 4. ask from the worker: the question to the coordinator, the answer by send.
HAETTY_COORDINATOR=$C as $S ask --timeout 20 "Which branch is the base?" > $W/ask1.out & AP=$!
sleep 1.2
inof $C | grep -q "^\[haetty: question [0-9]* from t1, waiting for your answer; answer with: haetty send $S" && ok "ask: the question reaches the coordinator's tab, from t1" || bad "question" "$(inof $C | head -5)"
as $C send t1 "main" | grep -q "answered the question of $S" && ok "send to an asking worker answers it" || bad "answer" "?"
haetty_reap 40 $AP; rc=$?
[ $rc = 0 ] && [ "$(cat $W/ask1.out)" = main ] && ok "haetty ask printed the answer, exit 0" || bad "ask result" "$rc $(cat $W/ask1.out)"
inof $S | grep -qx main && bad "answer pasted" "the answer reached the worker's input" || ok "the answer is not pasted into the worker"
# 5. ask answered by the person in the sidebar (Workers: "? t1 … · asks", Enter writes the answer).
sub $C
HAETTY_COORDINATOR=$C as $S ask --timeout 30 "Run the slow tests too?" > $W/ask2.out & AP=$!
sleep 4; shot pt-1-sidebar-asks
inof $C | grep -q "Run the slow tests" && bad "busy" "the question reached a busy coordinator" || ok "the question waits while the coordinator is busy"
key ctrl+shift+e; xdotool key Down; sleep 0.1; key Down; key Return
shot pt-2-answer-palette
xdotool type --delay 30 "yes, all of them"; key Return
haetty_reap 40 $AP; rc=$?
[ $rc = 0 ] && [ "$(cat $W/ask2.out)" = "yes, all of them" ] && ok "the person answered in the sidebar's asks line" || bad "person answer" "$rc $(cat $W/ask2.out)"
as $C send --list | grep -q "slow tests" && bad "answered" "the question still waits for the coordinator" || ok "an answered question no longer waits for the coordinator"
key Escape
as $S ask --timeout 2 "Anyone?" > $W/ask3.out 2>&1; rc=$?
[ $rc = 124 ] && grep -q "no answer within 2 s" $W/ask3.out && ok "ask: no answer: exit 124, withdrawn" || bad "ask timeout" "$rc $(cat $W/ask3.out)"
as $C send --list | grep -q "Anyone" && bad "timeout" "still listed" || ok "a timed-out question is not listed"
stop $C
# 6. Stop messages to this tab (the coordinator's, from the palette).
sub $C
as $S send $C "status: halfway" > /dev/null
sleep 0.5; shot pt-3-inbox-waiting
pal "stop messages"; sleep 0.5
out=$(as $S send $C "more" 2>&1); [ $? = 1 ] && echo "$out" | grep -q "does not receive messages" && ok "Stop messages: refused afterwards" || bad "stopped" "$out"
as $C send --list | grep -q halfway && bad "stop" "the waiting one stayed" || ok "Stop messages: the waiting one withdrawn"
stop $C; sleep 0.5
inof $C | grep -q halfway && bad "stop" "delivered" || ok "nothing delivered after Stop messages"
shot pt-4-inbox-stopped
pal "receive messages"; sleep 0.3
# 7. handoff: a message to itself, then (with the summary) a new detached session, a task whose parent is the tab.
out=$(as $C handoff --model haiku 2>&1)
echo "$out" | grep -q "this session writes the hand-over summary to $W/state/handoffs/" && ok "handoff: asked this session for the summary" || bad "handoff ask" "$out"
sleep 0.8; inof $C | grep -q "^haetty handoff --summary $W/state/handoffs/.* --to new-tab --model haiku" && ok "the request reached the idle tab (a message to itself)" || bad "handoff request" "$(inof $C | tail -3)"
printf '# Parser port\n\nDone: lexer. Left: the CRLF tests.\nFiles: src/parser.rs\nEnd: cargo test passes.\n' > $W/sum.md
out=$(as $C handoff --summary $W/sum.md --model haiku 2>&1)
echo "$out" | grep -qE "^t2: session .* detached .*; summary $W/state/handoffs/t2.md; its report: haetty wait worker t2" && ok "handoff --summary: t2, a detached session" || bad "handoff" "$out"
grep -q "^parent=$C$" $W/state/tasks/t2.task && grep -q "^session=." $W/state/tasks/t2.task && ok "t2's record: its session and parent" || bad "t2 record" "$(cat $W/state/tasks/t2.task)"
S2=$(sed -n 's/^session=//p' $W/state/tasks/t2.task); sleep 1; A2=$W/in/$(pid $S2).args
grep -q "^haetty handoff t2: you continue the work of session $C" $A2 && grep -q "Done: lexer" $A2 && grep -qx -- "--model" $A2 && ok "the new session's first prompt: the summary and the report" || bad "t2 args" "$(head -5 $A2 2>&1)"
HAETTY_LOG=warn $BIN workers | grep -qE "^t2 +no_report +$S2 " && ok "workers: t2" || bad "workers t2" "$(HAETTY_LOG=warn $BIN workers)"
HAETTY_LOG=warn $BIN wait --timeout 20 worker t2 --until needs_review > $W/w.out & WP=$!
sleep 1.5; hk $S2 SessionStart "{\"session_id\":\"c-$S2\"}"; sub $S2; stop $S2 'STATUS: needs_review\nEVIDENCE: cargo test'
haetty_reap 40 $WP; rc=$?; [ $rc = 0 ] && grep -q "^t2 is needs_review" $W/w.out && ok "the original receives the new session's report: wait worker t2" || bad "wait t2" "$rc $(cat $W/w.out)"
sleep 3.5; shot pt-5-sidebar-handoff
# 8. Move tab to new window: t1 opened here (Attach detached sessions), then moved; a second window shows it.
pal "attach detached"; sleep 1
n0=$(q "s['id']=='$S'" attached)
xdotool key --clearmodifiers alt+2; sleep 0.5; pal "move tab to new window"; sleep 3
W2=$(for w in $(xdotool search --onlyvisible --name . 2>/dev/null); do p=$(xdotool getwindowpid $w 2>/dev/null); [ -n "$p" ] && [ "$p" != $GP ] && echo $p; done | sort -u | head -1)
n1=$(q "s['id']=='$S'" attached)
[ "$n0" = 1 ] && [ "$n1" = 1 ] && [ -n "$W2" ] && ok "Move tab to new window: a second window (pid $W2) shows the worker" || bad "move" "attached $n0 -> $n1, window pid '$W2'"
shot pt-6-after-move
[ "$(grep -v '^#' $W/state/tabs/last.tsv | grep -c .)" -ge 1 ] && ! grep -q "$WT" $W/state/tabs/last.tsv && ok "the tab set is the first window's: the moved tab is not in it" || bad "tab set" "$(find $W/state $W/cfg -name '*.tsv' 2>&1)"
for t in "parser tests" "Which branch" "slow tests" "all of them" "halfway" "Done: lexer"; do grep -rq "$t" $W/gui.log $W/state/*.log $W/state/events* 2>/dev/null && bad "log" "message text in a log: $t"; done
grep -rq "message_delivered" $W/state 2>/dev/null && ok "event log: message lines" || bad "events" "$(ls $W/state)"
[ -n "$W2" ] && kill $W2 2>/dev/null
kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL msgrun: $P passed, $F failed"
