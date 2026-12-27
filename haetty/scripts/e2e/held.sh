#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/heldrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
unset SSH_CONNECTION SSH_CLIENT SSH_TTY
cat > $W/bin/claude <<EOS
#!/bin/sh
pwd >> $W/started.log
printf '\033[?25l'
stty raw -echo
exec cat > /dev/null
EOS
chmod +x $W/bin/claude
R=$W/proj; mkdir -p $R
GP=
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
finish() {
  [ -z "$GP" ] || { kill "$GP" 2>/dev/null; haetty_reap 20 "$GP"; }
  haetty_stop_daemon "$BIN"
  echo "TOTAL heldrun: $P passed, $F failed"
}
trap finish EXIT
config() { printf 'worker-command = %s\nsidebar = true\nmcp-task-repos = %s\n%s\n' "$1" "$R" "$2" > $W/cfg/config; }
J() { HAETTY_LOG=warn $BIN status --json; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
ntabs() { grep -v '^#' $W/state/tabs/last.tsv | grep -c .; }
state_of() { J | python3 -Ic "import json,sys; print(([s['state'] for s in json.load(sys.stdin)['sessions'] if s['cwd'].rstrip('/')=='$1'] or ['gone'])[0])"; }
waitfor() { local n=$1; shift; while [ "$n" -gt 0 ]; do "$@" && return 0; sleep 0.5; n=$((n - 1)); done; return 1; }
in_state() { [ "$(state_of "$1")" = "$2" ]; }
tabs_are() { [ "$(ntabs)" = "$1" ]; }
last_start_is() { [ "$(tail -1 $W/started.log 2>/dev/null)" = "$1" ]; }
mk() {
  {
    printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}'
    printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
    printf '%s\n' "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"task_new\",\"arguments\":{\"repo\":\"$R\",\"brief\":\"# $1\\n\\nHandle CRLF line ends.\"}}}"
  } | HAETTY_LOG=warn $BIN mcp --tasks bot > $W/mcp.out 2> $W/mcp.err
}
G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
$G init -q -b main; echo one > $R/a.txt; $G add .; $G commit -qm one
config $W/bin/claude ""

cd $W/home || exit 1
openwin() {
  setsid $BIN --cols 150 --rows 30 --restore-tabs false --start-folder launch sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1)
  [ -n "$GW" ] || { bad "window" "no window for $GP"; exit 1; }
  sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
}
closewin() { kill "$GP" 2>/dev/null; haetty_reap 20 "$GP"; GP=; }
openwin

mk "Fix the parser"
WT=$W/proj-tasks/t1-fix-the-parser
grep -q '"state\\":\\"held\\"' $W/mcp.out && ok "task_new answers held" || bad "task_new" "$(cat $W/mcp.out $W/mcp.err)"
grep -q '^by=bot$' $W/state/tasks/t1.task && ok "the record says by=bot" || bad "record" "$(cat $W/state/tasks/t1.task 2>&1)"
waitfor 20 in_state $WT held && ok "the session is held" || bad "state" "$(J)"
sleep 3
[ ! -e $W/started.log ] && ok "no claude ran" || bad "started" "$(cat $W/started.log)"
shot d1-1-held
[ "$(ntabs)" = 1 ] && ok "the window has one tab" || bad "tabs" "$(ntabs)"
xdotool mousemove --window $GW 1100 65 click 1
waitfor 20 tabs_are 2 && ok "the click on the held line opens a second tab" || bad "click tabs" "$(ntabs)"
waitfor 20 last_start_is $WT && ok "claude started in the worktree after the click" || bad "start" "$(cat $W/started.log 2>&1)"
[ "$(state_of $WT)" = running ] && ok "the session runs" || bad "state after" "$(J)"
shot d1-2-started

closewin
config $W/bin/claude "mcp-task-start = at-once"
openwin
mk "Second job"
WT2=$W/proj-tasks/t2-second-job
waitfor 40 in_state $WT2 running && ok "at-once: the window started the plain claude without a click" || bad "at-once" "$(J) $(cat $W/mcp.out)"
[ "$(tail -1 $W/started.log 2>/dev/null)" = "$WT2" ] && ok "at-once: claude ran in the second worktree" || bad "at-once start" "$(cat $W/started.log 2>&1)"

closewin
config $W/missing/claude "mcp-task-start = at-once"
openwin
mk "Failing job"
WT3=$W/proj-tasks/t3-failing-job
waitfor 40 in_state $WT3 gone && ok "a start that fails removes the session" || bad "failed start" "$(J)"
kill -0 $GP 2>/dev/null && J > /dev/null && ok "the window and the daemon still run" || bad "alive" "window or daemon gone"
rm -rf $WT3 $W/state/tasks/t3.task $W/state/tasks/t3.briefing.md
$G worktree prune

closewin
config $W/bin/claude "mcp-task-start = at-once
worker-command = $W/bin/claude --dangerously-skip-permissions"
openwin
mk "Third job"
WT4=$W/proj-tasks/t3-third-job
sleep 6
in_state $WT4 held && ok "at-once is ignored for a bypassing worker command: still held" || bad "bypass" "$(J)"
mk "Fourth job"
grep -q 'at most 3' $W/mcp.out && ok "the fourth open task is refused" || bad "fourth" "$(cat $W/mcp.out)"
exit $((F > 0))
