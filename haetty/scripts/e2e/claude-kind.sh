#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
command -v cc > /dev/null || { echo "SKIP claude-kind.sh: no cc for the stand-in"; echo "TOTAL claudekind: 0 passed, 0 failed"; exit 0; }
[ "$(uname -s)" = Linux ] || { echo "SKIP claude-kind.sh: the foreground check reads /proc"; echo "TOTAL claudekind: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/claudekind; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin2 $W/home $W/claude $W/state $W/cfg $W/in $W/p
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export SHELL=/bin/bash STANDIN_DIR=$W/in PATH=$W/bin2:$PATH
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
cc -O2 -o $W/bin2/claude "$E2E/claude-standin.c" || { echo "FAIL the stand-in did not build"; echo "TOTAL claudekind: 0 passed, 1 failed"; exit 1; }
printf 'PS1="$ "\n' > $W/home/.bashrc
: > $W/cfg/config
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 20 "$1"; sleep 0.3; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
count() { local n; n=$(grep -c -- "$1" $W/gui.log 2>/dev/null); echo "${n:-0}"; }
waitlog() { local n=0; until [ "$(count "$1")" -ge "$2" ]; do n=$((n+1)); [ $n -gt 16 ] && return 1; sleep 0.25; done; }

cd $W/p || exit 2
setsid $BIN --cols 150 --rows 34 --restore-tabs false > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 15 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 3; xdotool windowfocus --sync $GW; sleep 0.5
key ctrl+shift+t; sleep 1.5; key alt+1; sleep 1
[ "$(count 'tab .* = session')" -ge 2 ] && ok "two shell tabs, the first one in front" || bad "tabs" "$(grep 'tab .* = session' $W/gui.log | tail -2)"

case_of() {
  local name=$1 cmd=$2 word=$3
  local seen; seen=$(count "claude in front: $word")
  local none; none=$(count "claude in front: none")
  typ "$cmd"; key Return
  if waitlog "claude in front: $word" $((seen + 1)); then ok "$name: the window sees a claude that is $word within 4 s"; else bad "$name" "$(grep 'claude in front' $W/gui.log | tail -2)"; fi
  shot "kind-$name"
  key ctrl+c
  if waitlog "claude in front: none" $((none + 1)); then ok "$name: after Ctrl+C the window sees no claude"; else bad "$name gone" "$(grep 'claude in front' $W/gui.log | tail -2)"; fi
  typ "clear"; key Return; sleep 0.5
}
case_of absolute "$W/bin2/claude" outside
case_of plain "claude" integrated
case_of remote-control "claude remote-control" bare
case_of mcp "claude mcp serve" bare
case_of print "claude -p hi" bare

PLAIN=$(grep -l -- '--settings' $W/in/*.args 2>/dev/null | head -1)
[ -n "$PLAIN" ] && head -1 "$PLAIN" | grep -qx -- '--settings' && ok "the plain run got haetty's --settings first (the signal the window reads)" || bad "settings" "$(head -3 $W/in/*.args 2>/dev/null)"
grep -q 'claude in front: .*\(remote-control\|mcp\|-p\|hi\|settings\)' $W/gui.log && bad "log" "a command word is logged" || ok "the log names the kind only, never a command word"

kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL claudekind: $P passed, $F failed"
exit $((F > 0))
