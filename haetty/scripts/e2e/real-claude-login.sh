#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
. "$(dirname "$0")/real-claude.sh"
SECS=${1:-25}
REAL=$HOME/.local/bin/claude
[ -x "$REAL" ] || { echo "SKIP real-claude-login.sh: no $REAL"; exit 0; }
HOME_REAL=$HOME
W=$HAETTY_RUN/loginrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/state $W/cfg $W/home $W/claude
chmod 700 $W/rt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/rt
export HOME=$W/home CLAUDE_CONFIG_DIR=$W/claude HAETTY_LOG=warn DISABLE_AUTOUPDATER=1 CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
CL=$(HAETTY_RUN=$W real_claude_path "$REAL")
printf 'worker-command = %s\nobserve-workers = true\n' "$CL" > $W/cfg/config
R=$W/proj; mkdir -p $R; G="git -C $R -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
$G init -q -b main; echo one > $R/a.txt; $G add .; $G commit -qm one
setsid $BIN daemon > $W/daemon.log 2>&1 < /dev/null & DP=$!
n=0; until [ -S $W/rt/d.sock ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
cd $R || exit 2
out=$($BIN task new --title "login check" 2>&1); echo "task new: $out"
SID=$(echo "$out" | sed -n 's/.*session \([^,]*\),.*/\1/p')
PIDS=$($BIN status --json | python3 -Ic "import json,sys; print([s['pid'] for s in json.load(sys.stdin)['sessions'] if s['id']=='$SID'][0])")
own_hold "$PIDS"
echo "worker session $SID, program pid $PIDS, HOME $HOME, CLAUDE_CONFIG_DIR $CLAUDE_CONFIG_DIR"
sleep "$SECS"
echo "--- screen after $SECS s (never answered) ---"
$BIN screen "$SID" 2>&1 | sed -n '1,40p'
echo "--- events ---"
$BIN events 2>&1 | cut -c1-160 | tail -20
echo "--- workers ---"
$BIN workers 2>&1
echo "--- files claude made in the isolated config dir ---"
find $W/claude $W/home -maxdepth 2 -not -path '*/proj*' 2>/dev/null | sed "s|$W/||" | head -20
own_kill "$PIDS"; haetty_reap 10 "$PIDS"
haetty_stop_daemon "$BIN"
haetty_reap 10 $DP
echo "HOME_REAL untouched: $HOME_REAL"
