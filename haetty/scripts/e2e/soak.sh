#!/usr/bin/env bash
# Soak v2 (T4), Linux, inside xvfb.sh: one GUI window for DUR seconds (default 3600) with four tabs — a burst of 500
# coloured lines every 10 s, a line every 0.2 s, two idle — and, spread over the run, the operations a person does:
#   200 x open a tab and close it (Ctrl+Shift+T, Ctrl+Shift+W twice)
#    50 x detach a tab and attach it again (palette)
#    20 x make a task (palette "New task"), let its worker end, close its tab, remove its worktree (palette)
#    10 x change the theme (config file + palette "Reload config")
# Every 300 s (SOAK_SAMPLE_S), between operations (no tab of an operation open): the GUI's and the daemon's threads, file
# descriptors and anonymous memory, the daemon's descendant processes, the sessions, the task worktrees left.
#   HAETTY_TEST_TMP=/tmp/haetty-test scripts/e2e/xvfb.sh bash scripts/e2e/soak.sh OUT.csv [DUR]
# Verdict: scripts/e2e/soak-verdict.py (its header has the rule; scripts/e2e/windows/soak-verdict.ps1 is the same
# rule for Windows). In short: threads, fds, descendants and sessions unchanged from the first sample; task worktrees
# 0; per session, the full time (its rows stop growing; on libghostty, whose rows go up and down by a page, the time
# they reach the band its pages hold, and a FAIL only above that band); from the last full time on, at least 30 min,
# and the GUI's and the daemon's anonymous memory at most 4 MB above their values at that time; every operation
# done; alive.
# The run's scrollback limit is the test's alone (SOAK_LIMIT, below): the product default is 12 MB. The short soak
# (soak-short.sh: 600 s, a smaller limit) is part of the candidate check for a tag.
. "$(dirname "$0")/lib.sh"
OUT=$1; DUR=${2:-3600}
# The test's scrollback limit (bytes), the same for both engines (DESIGN.md section 10.11). The product default is
# 12 MB. Measured in the one-hour runs of 2026-11-09: the burst tab is full after about 5 min (native 2 578 rows,
# libghostty 686 at the end), the slow tab after about 15 min (native 3 703 rows at 907 s). libghostty keeps two
# pages of 387 rows here (the limit is below its minimum of two pages, so the short soak's 160 000 bytes give the same)
# and drops the oldest page when it needs a new one: its count goes up and down between 352 and 738 rows, and the
# verdict judges it by that band. The rule needs the baseline plus 30 min inside the run, so 800 000 bytes leaves more
# than 30 min of judged time in a 60 min run.
SOAK_LIMIT=${SOAK_LIMIT:-800000}
# The sample interval (s): 300 for the hour; the short soak (soak-short.sh, 600 s) samples every 30 s.
SOAK_SAMPLE_S=${SOAK_SAMPLE_S:-300}
W=$HAETTY_RUN/soak; haetty_guard $W; mkdir -p $W/rt $W/state/tabs $W/cfg $W/bin $W/claude; chmod 700 $W/rt
mkdir -p $W/exe; cp "$BIN" $W/exe/haetty; BIN=$W/exe/haetty
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg
export HAETTY_LOG=info HAETTY_LOG_FILE=$W/gui.log CLAUDE_CONFIG_DIR=$W/claude
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
R=$W/proj; mkdir -p $R; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
$G init -q -b main; echo one > $R/a.txt; $G add .; $G commit -qm one
cat > $W/tab.sh <<'EOF'
#!/bin/sh
case $1 in
0) while :; do i=0; while [ $i -lt 500 ]; do printf '\033[3%dm burst line %d %s\033[0m\n' $((i % 8)) $i "$(date +%s%N)"; i=$((i+1)); done; sleep 10; done;;
1) while :; do echo "tick $(date +%T.%N)"; sleep 0.2; done;;
*) exec sleep 100000;;
esac
EOF
chmod +x $W/tab.sh
# The worker: Claude Code's name, prints a line and ends after 3 s.
printf '#!/bin/sh\necho "worker in $PWD"\nsleep 3\n' > $W/bin/claude; chmod +x $W/bin/claude
theme() { printf 'theme = %s\nscrollback-limit = %s\nworker-command = %s\n' "$1" "$SOAK_LIMIT" "$W/bin/claude" > $W/cfg/config; }
theme "IBM 5153 CGA"
for m in 0 1 2; do printf 'tab%s\t%s\t/bin/sh\t%s\x1f%s\t\t0\t0\n' $m $R $W/tab.sh $m; done > $W/state/tabs/last.tsv
cd $R
setsid $BIN --cols 120 --rows 36 $W/tab.sh 3 > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 15 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 3
J() { HAETTY_LOG=warn $BIN status --json; }
DP=$(J | python3 -Ic 'import json,sys; print(json.load(sys.stdin)["daemon_pid"])')
focus() { for i in 1 2 3 4 5; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus 2>/dev/null)" = "$GW" ] && return; sleep 0.2; done; }
key() { focus; xdotool key --clearmodifiers "$@"; sleep ${KW:-0.5}; }
pal() { key ctrl+shift+p; xdotool type --delay 15 "$1"; sleep 0.2; key Return; }
nsess() { J | python3 -Ic 'import json,sys; print(sum(1 for s in json.load(sys.stdin)["sessions"] if s["state"]=="running"))'; }
desc() { # descendants of the daemon
  local n=0 todo=$1 p c
  while [ -n "$todo" ]; do set -- $todo; p=$1; shift; todo="$*"
    for c in $(cat /proc/$p/task/*/children 2>/dev/null); do n=$((n+1)); todo="$todo $c"; done
  done; echo $n; }
m() { echo "$(ls /proc/$1/task | wc -l),$(ls /proc/$1/fd | wc -l),$(awk '/^RssAnon/{print $2}' /proc/$1/status)"; }
wts() { echo $(( $($G worktree list | wc -l) - 1 + $(ls $W/proj-tasks 2>/dev/null | wc -l) )); }
# The largest scrollback of a session in rows (-1: the build does not report it).
sbmax() { J | python3 -Ic 'import json,sys; v=[s["scrollback"] for s in json.load(sys.stdin)["sessions"] if "scrollback" in s]; print(max(v) if v else -1)'; }
# id:rows of every session, ';' between (the verdict's per-session rule).
srows() { J | python3 -Ic 'import json,sys; print(";".join("%s:%d" % (s["id"], s["scrollback"]) for s in json.load(sys.stdin)["sessions"] if "scrollback" in s))'; }
echo "t_s,gui_threads,gui_fds,gui_anon_kb,daemon_threads,daemon_fds,daemon_anon_kb,daemon_descendants,sessions,worktrees,tabs_done,detach_done,tasks_done,themes_done,scrollback_rows,sessions_rows" > $OUT
sample() { echo "$1,$(m $GP),$(m $DP),$(desc $DP),$(nsess),$(wts),$tabs,$dets,$tasks,$themes,$(sbmax),$(srows)" >> $OUT; }
tabs=0 dets=0 tasks=0 tried=0 themes=0 fails=0
op_tab() { key ctrl+shift+t; sleep 0.8; KW=0.3 key ctrl+shift+w; KW=0.8 key ctrl+shift+w; tabs=$((tabs+1)); }
op_detach() { key alt+4; pal "detach"; sleep 0.5; pal "attach detached"; sleep 0.8; dets=$((dets+1)); }
op_task() {
  key alt+1; pal "new task"; xdotool type --delay 15 "soak task $tried"; key Return; xdotool type "d"; key Return; for _ in 1 2 3 4; do key Return; done; KW=2 key Return
  sleep 4   # the worker ends; its tab stays, marked exited
  # The task must exist before it is removed: a wizard that grew a step left every task unmade and this check
  # passing (found in stage PS, 2026-11-16).
  # Only a task made and removed counts as done (the verdict's tasks_done).
  local made=1
  [ "$(wts)" -ge 1 ] || { made=0; fails=$((fails+1)); echo "task $tried: not created" >&2; }
  key ctrl+shift+w; sleep 0.5; pal "remove a task"; key Return; sleep 1.5   # the list, then the task
  [ "$(wts)" = 0 ] || { made=0; fails=$((fails+1)); echo "task $tried: $(wts) worktree(s) left" >&2; }
  tasks=$((tasks+made)); tried=$((tried+1)); }
op_theme() { if [ $((themes % 2)) = 0 ]; then theme "haetty classic"; else theme "IBM 5153 CGA"; fi; pal "reload config"; themes=$((themes+1)); }
# 280 operations in a fixed interleaving, evenly over the run, a sample every 300 s.
# A shorter DUR (a trial) scales the counts down. The operations take ~910 s of the hour themselves.
plan=$(python3 -Ic "import random; r=random.Random(7); f=min(1.0, $DUR/3600); n=lambda c: max(1, round(c*f)); ops=['tab']*n(200)+['detach']*n(50)+['task']*n(20)+['theme']*n(10); r.shuffle(ops); print(' '.join(ops))")
nops=$(echo $plan | wc -w)
gap=$(python3 -Ic "print(max(0.0, ($DUR - 120 - 910 * $nops / 280) / $nops))")
t0=$(date +%s); next=0
sample 0; next=$SOAK_SAMPLE_S
for op in $plan; do
  now=$(( $(date +%s) - t0 ))
  if [ $now -ge $next ]; then sample $now; next=$((next + SOAK_SAMPLE_S)); fi
  kill -0 $GP 2>/dev/null && kill -0 $DP 2>/dev/null || { echo "DIED at $now s" >&2; break; }
  op_$op
  sleep $gap
done
while [ $(( $(date +%s) - t0 )) -lt $DUR ]; do
  now=$(( $(date +%s) - t0 )); if [ $now -ge $next ]; then sample $now; next=$((next + SOAK_SAMPLE_S)); fi; sleep 5
done
sleep 3; sample $(( $(date +%s) - t0 ))
alive=$(kill -0 $GP 2>/dev/null && kill -0 $DP 2>/dev/null && echo yes || echo no)
grid=$(J | python3 -Ic 'import json,sys; print(next(("%dx%d" % (s["cols"], s["rows"]) for s in json.load(sys.stdin)["sessions"] if "cols" in s), "-"))' 2>/dev/null)
kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"
echo "operations: tabs $tabs/200, detach $dets/50, tasks $tasks/20, themes $themes/10; task failures (not created or not cleaned up) $fails; alive at the end: $alive"
echo "verdict: engine ${E2E_ENGINE:-ghostty}, scrollback limit $SOAK_LIMIT bytes, grid ${grid:--}"
python3 -I "$E2E/soak-verdict.py" "$OUT" "$DUR" "$alive" "${E2E_ENGINE:-ghostty}" "$SOAK_LIMIT" "${grid:--}"
