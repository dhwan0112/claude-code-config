#!/usr/bin/env bash
# Inside xvfb.sh: from hand corrections to checks (stage PL). A GUI whose tab runs a fake `claude` in a repository with
# a small docs/RULES.md; hook events make a rejected write and a repeated failing command; the dim mark comes, the note
# line keeps a note with its group (Ctrl+Shift+N and the palette), the second note in a group asks for a check, `e` in
# the Lessons overlay starts a worker (a fake one) whose verified report turns the group encoded; `haetty lesson
# encoded --rule` changes one RULES.md row; a failed command naming the check logs "caught by"; x and m in the
# overlay; `haetty send --wait`. No note, prompt or command text in a log. Writes only in $HAETTY_RUN.
# usage: lessons.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/lessonrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/in
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
cat > $W/rec.py <<'EOF'
import os, sys, tty
path = os.path.join(sys.argv[1], str(os.getpid()))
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
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
as() { local s=$1; shift; HAETTY_SESSION_ID=$s HAETTY_LOG=warn $BIN "$@"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 40 ] && return 1; sleep 0.25; done; }
L=$W/proj/.haetty/lessons.tsv
col() { awk -F'\t' -v id="$1" -v c="$2" '$1==id {print $c}' $L; }

R=$W/proj; mkdir -p $R/docs $R/src; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
cat > $R/docs/RULES.md <<'EOF'
# Rules and what enforces them

| # | Rule | Enforcement | Where |
|---|---|---|---|
| 1 | Every change builds on both targets. | The gate builds both. | `scripts/gate.sh` |
| 2 | Tests never talk to the stable daemon. | `none` | CLAUDE.md |
| 3 | Names follow the glossary. | `none` | CLAUDE.md |

## Rules without an enforcement

Rows whose enforcement is `none` (a person or a session has to remember them): 2 of 3.

#2, #3
EOF
printf 'def area(w, h):\n    return w * h\n' > $R/src/b.py
$G init -q -b main; $G add .; $G commit -qm one
cd $R
setsid $BIN --cols 160 --rows 32 --restore-tabs false $W/bin/claude > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
C=$(q "s['cwd'].rstrip('/')=='$R'" id)
[ -n "$C" ] && ok "Claude Code tab: session $C" || bad "tab" "$(J)"
hk $C SessionStart "{\"session_id\":\"c-$C\"}"; sub $C; stop $C
waitlog "lessons: 0 group(s)" || true
# 1. A rejected write (Esc at its question): the next prompt makes a candidate; the dim mark comes; nothing is recorded.
hk $C UserPromptSubmit "{\"session_id\":\"c-$C\"}"
hk $C PreToolUse "{\"session_id\":\"c-$C\",\"tool_name\":\"Write\",\"tool_use_id\":\"w1\",\"tool_input\":{\"file_path\":\"$R/src/a.py\",\"content\":\"x = 1\"}}"
hk $C PermissionRequest "{\"session_id\":\"c-$C\",\"tool_name\":\"Write\",\"tool_input\":{\"file_path\":\"$R/src/a.py\",\"content\":\"x = 1\"}}"
sleep 0.5; ! grep -q "correction mark shown" $W/gui.log && ok "no mark while the question is open" || bad "early mark" "$(grep lessons: $W/gui.log)"
sub $C
waitlog "correction mark shown" && ok "the rejected write: the dim mark" || bad "mark" "$(grep lessons: $W/gui.log)"
[ ! -e $L ] && ok "nothing recorded by itself" || bad "auto record" "$(cat $L)"
shot pl-e2e-1-mark
# 2. The note line: Ctrl+Shift+N, the note, a new group.
key ctrl+shift+n; typ "Wrote a.py instead of renaming it"; key Return; typ "names"; key Return; sleep 0.5
[ "$(col L1 4)" = rejected ] && [ "$(col L1 3)" = src/a.py ] && [ "$(col L1 6)" = names ] && [ "$(col L1 7)" = open ] && ok "L1: rejected, src/a.py, group names, open" || bad "note 1" "$(cat $L)"
waitlog "correction mark gone" && ok "the mark goes once the note is written" || bad "mark gone" "$(grep lessons: $W/gui.log)"
# 3. The same command failing twice: a candidate; the second note in the group asks for a check. (A note hides the
# candidates of its second: wait for the next one.)
sleep 1.1; stop $C; sub $C
for n in 1 2; do
  hk $C PostToolUseFailure "{\"session_id\":\"c-$C\",\"tool_name\":\"Bash\",\"tool_use_id\":\"b$n\",\"cwd\":\"$R\",\"tool_input\":{\"command\":\"make lint\"},\"error\":\"exit 2\",\"is_interrupt\":false}"
done
waitlog "correction mark shown" 2 || bad "second mark" "$(grep lessons: $W/gui.log)"
pal "note a correction"; typ "Ran the linter again without reading it"; key Return; typ "nam"; key Return; sleep 0.5
[ "$(col L2 4)" = repeated-failure ] && [ "$(col L2 6)" = names ] && [ -z "$(col L2 3)" ] && ok "L2: repeated-failure, the known group chosen by typing part of it" || bad "note 2" "$(cat $L)"
waitlog "lessons: 1 group(s) waiting" && ok "two open notes in names: the sidebar's encode line" || bad "waiting" "$(grep lessons: $W/gui.log)"
as $C lesson list | grep -q 'names: 2 open · encode: haetty lesson encode "names"' && ok "lesson list: names waits" || bad "list" "$(as $C lesson list)"
shot pl-e2e-2-encode-line
# 4. A note from the command line with an incident, a person's edit as its evidence.
sleep 1.1; stop $C; sub $C
hk $C PostToolUse "{\"session_id\":\"c-$C\",\"tool_name\":\"Edit\",\"tool_use_id\":\"e1\",\"tool_input\":{\"file_path\":\"$R/src/b.py\",\"old_string\":\"w * h\",\"new_string\":\"w * h\"},\"tool_response\":{\"structuredPatch\":[{\"oldStart\":2,\"oldLines\":1,\"newStart\":2,\"newLines\":1,\"lines\":[\"-    return w * h\",\"+    return w * h\"]}]}}"
stop $C; sleep 0.3; printf 'def area(w, h):\n    return w * h * 1\n' > $R/src/b.py; sub $C; sleep 0.8
out=$(as $C lesson add "The test talked to the stable daemon" --group stable --incident 2>&1)
echo "$out" | grep -q "^L3 noted in \"stable\" (person-edit)" && [ "$(col L3 3)" = src/b.py:2-2 ] && [ "$(col L3 10)" = yes ] && [ "$(col L3 9)" = "edit:e1@$C" ] && ok "lesson add: person-edit at src/b.py:2-2, incident, an edit snapshot as evidence" || bad "add" "$out / $(cat $L)"
as $C lesson show L3 | grep -q "^evidence  edit:e1@$C (kept)$" && ok "lesson show: the snapshot is kept" || bad "show" "$(as $C lesson show L3)"
waitlog "lessons: 2 group(s) waiting" && ok "one incident alone asks for a check" || bad "incident" "$(grep lessons: $W/gui.log)"
# 5. The Lessons overlay: m moves, x drops, e starts the worker for names.
pal "lessons"; sleep 0.5; shot pl-e2e-3-overlay
key Down; key Down; key Down; key Down; key m; typ "misc"; key Return; sleep 0.5
[ "$(col L3 6)" = misc ] && ok "m: L3 moved to misc" || bad "move" "$(cat $L)"
pal "lessons"; sleep 0.5; key Down; key Down; key Down; key Down; key x; sleep 0.5
[ "$(col L3 7)" = dropped ] && ok "x: L3 dropped" || bad "drop" "$(cat $L)"
key Up; key Up; key Up; key Up; key e; sleep 2
T=$W/state/tasks/t1.task
grep -q '^lesson=names$' $T && ok "e: task t1 encodes names" || bad "encode" "$(cat $T 2>&1; grep -i lesson $W/gui.log | tail -3)"
B=$(sed -n 's/^briefing=//p' $T)
grep -q "Follow the encode-in-structure skill" "$B" && grep -q "L1" "$B" && grep -q "L2" "$B" && grep -q "CHECK: <name>" "$B" && ok "the briefing: the notes, the instruction, CHECK" || bad "briefing" "$(head -20 "$B" 2>&1)"
! grep -q "make lint" "$B" && ok "no command string in the briefing" || bad "briefing command" "make lint"
WT=$(sed -n 's/^worktree=//p' $T); sleep 1; S=$(q "s['cwd'].rstrip('/')=='$WT'" id)
[ -n "$S" ] && ok "the worker runs (detached): $S" || bad "worker" "$(J)"
# 6. The worker's verified report: names encoded with the check it names.
hk $S SessionStart "{\"session_id\":\"c-$S\"}"; sub $S
stop $S 'Done.\n\nSTATUS: verified\nARTIFACT: CHECK: tools/check-names.sh; docs/RULES.md row 3\nEVIDENCE: tools/check-names.sh failed on the old a.py, passes now\nBLOCKERS: none\nNEXT_ACTION: merge t1'
n=0; until [ "$(col L1 7)" = encoded ] || [ $n -gt 20 ]; do n=$((n+1)); sleep 0.5; done
[ "$(col L1 7)" = encoded ] && [ "$(col L2 7)" = encoded ] && [ "$(col L1 8)" = tools/check-names.sh ] && ok "verified: L1 and L2 encoded by tools/check-names.sh" || bad "encoded" "$(cat $L)"
# 7. A check made by hand: one RULES.md row and its derived lines change, nothing else.
as $C lesson add "Named the helper badly" --group glossary > /dev/null
cp $R/docs/RULES.md $W/rules.before
out=$(as $C lesson encoded glossary --by tools/check-glossary.sh --rule 999 2>&1)
echo "$out" | grep -q "no row #999" && grep -P '\tglossary\topen\t' $L | grep -q . && cmp -s $W/rules.before $R/docs/RULES.md && ok "encoded --rule with no such row: refused, the lesson stays open" || bad "rule 999" "$out / $(grep glossary $L)"
out=$(as $C lesson encoded glossary --by tools/check-glossary.sh --rule 3 2>&1)
echo "$out" | grep -q "row #3 now names it" && ok "lesson encoded --rule 3" || bad "encoded by hand" "$out"
d=$(diff $W/rules.before $R/docs/RULES.md | grep '^[<>]' | sed 's/^. //')
echo "$d" | grep -qx '| 3 | Names follow the glossary. | Check: `tools/check-glossary.sh` (lessons, "glossary"). | CLAUDE.md |' && echo "$d" | grep -q '1 of 3\.$' && echo "$d" | grep -qx '#2' && [ "$(echo "$d" | wc -l)" = 6 ] && ok "RULES.md: row 3, the count and the list, nothing else" || bad "rules" "$d"
# 8. A failed command that names the check: caught by names.
hk $C PostToolUseFailure "{\"session_id\":\"c-$C\",\"tool_name\":\"Bash\",\"tool_use_id\":\"b9\",\"cwd\":\"$R\",\"tool_input\":{\"command\":\"tools/check-names.sh\"},\"error\":\"FAIL tools/check-names.sh: src/a.py\",\"is_interrupt\":false}"
sleep 0.5; grep -P '\tlesson_caught\t' $W/state/events.log | grep -q 'names' && ok "caught by names (event log; the sidebar's Log: caught by names)" || bad "caught" "$(grep -P '\tlesson_caught|\tcorrection' $W/state/events.log | tail -3)"
shot pl-e2e-4-caught
# 9. send --wait: returns when delivered (exit 0), 124 when the receiver stays busy.
sub $S; out=$(as $C send $S "later" --wait --timeout 2 2>&1); rc=$?
[ $rc = 124 ] && echo "$out" | grep -q "still waits for $S after 2 s" && ok "send --wait: 124 while the worker's turn runs" || bad "wait busy" "rc $rc: $out"
as $C send --cancel "$(echo "$out" | sed -n 's/.*message \([0-9]*\) still waits.*/\1/p')" > /dev/null
stop $S; sleep 0.3
out=$(as $C send $S "now" --wait --timeout 10 2>&1); rc=$?
[ $rc = 0 ] && echo "$out" | grep -q "delivered to $S" && ok "send --wait: delivered (exit 0)" || bad "wait delivered" "rc $rc: $out"
# 10. No note, prompt or command text in a log.
for t in "instead of renaming" "without reading" "stable daemon" "make lint" "Named the helper"; do grep -rq "$t" $W/gui.log $W/state/events.log 2>/dev/null && bad "log" "text in a log: $t"; done
ok "no note or command text in the logs"
kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL lessonrun: $P passed, $F failed"
