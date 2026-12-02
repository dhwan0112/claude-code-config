#!/usr/bin/env bash
# Inside xvfb.sh: what a daemon killed with SIGKILL leaves of its shell tabs (PW2, the Windows defect "a killed daemon
# leaves a Git Bash tab's bash" looked at on Linux). A zsh tab and a bash tab (two windows, one daemon) with haetty's shell integration, each
# with a background job and a fake claude started through the claude proxy (which starts a child of its own); the
# whole process tree of each tab is listed, the daemon gets SIGKILL by PID, and every process of the trees must be
# gone within a few seconds. Isolation: $HAETTY_RUN only.
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/killshells; haetty_guard $W; mkdir -p $W/rt $W/xrt $W/home/.local/bin; chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=info HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
unset ZDOTDIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
J() { HAETTY_LOG=warn $BIN status --json; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; key Return; }
cat > $W/home/.local/bin/claude <<EOF
#!/bin/sh
echo "\$\$ \${HAETTY_PROXIED:-unset}" >> $W/claude-starts.log
sleep 3001 &
exec sleep 3002
EOF
chmod +x $W/home/.local/bin/claude
printf 'PS1="%%# "\nPATH=$HOME/.local/bin:$PATH\n' > $W/home/.zshrc
printf 'PS1="$ "\nPATH=$HOME/.local/bin:$PATH\n' > $W/home/.bashrc
tree() {
  python3 -I - "$1" <<'EOP'
import os, sys
kids = {}
for p in os.listdir("/proc"):
    if p.isdigit():
        try:
            st = open(f"/proc/{p}/stat").read()
        except OSError:
            continue
        kids.setdefault(int(st.rsplit(")", 1)[1].split()[1]), []).append(int(p))
out, todo = [], [int(sys.argv[1])]
while todo:
    p = todo.pop()
    out.append(p)
    todo += kids.get(p, [])
print(" ".join(map(str, out)))
EOP
}
alive() { local n=0 p; for p in "$@"; do [ -d /proc/$p ] && ! grep -q ') Z' /proc/$p/stat 2>/dev/null && n=$((n+1)); done; echo $n; }
names() { local p; for p in "$@"; do [ -r /proc/$p/cmdline ] && printf '%s:%s ' $p "$(tr '\0' ' ' < /proc/$p/cmdline | cut -c1-40)"; done; }

cd $W
setsid $BIN --cols 100 --rows 24 --restore-tabs false zsh > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
typ "sleep 1001 &"; typ "claude"; sleep 1
setsid $BIN --cols 100 --rows 24 --restore-tabs false bash > /dev/null 2>&1 < /dev/null & GP2=$!
GW2=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP2 | head -1); sleep 2; xdotool windowfocus --sync $GW2; sleep 0.3
typ "sleep 2001 &"; typ "claude"; sleep 1.5
DP=$(J | python3 -Ic 'import json,sys; print(json.load(sys.stdin)["daemon_pid"])')
SP=$(J | python3 -Ic 'import json,sys; print(" ".join(str(s["pid"]) for s in json.load(sys.stdin)["sessions"]))')
ALL=""; for s in $SP; do ALL="$ALL $(tree $s)"; done
echo "  daemon $DP, sessions $SP; their trees: $(names $ALL)"
n=$(grep -c ' 1$' $W/claude-starts.log 2>/dev/null)
[ "$n" = 2 ] && ok "both claude runs went through the proxy (HAETTY_PROXIED=1)" || bad "proxy" "$(cat $W/claude-starts.log 2>/dev/null)"
for want in zsh bash 'sleep 1001' 'sleep 2001' 'sleep 3001' 'sleep 3002'; do
  case "$(names $ALL)" in *"$want"*) ok "running before the kill: $want" ;; *) bad "before" "no $want in the trees" ;; esac
done
kill -KILL $DP
for i in $(seq 1 50); do [ "$(alive $ALL)" = 0 ] && break; sleep 0.1; done
left=$(alive $ALL)
[ "$left" = 0 ] && ok "SIGKILL to the daemon: nothing of the two tabs' trees is left (after $((i / 10)).$((i % 10)) s)" \
  || bad "left behind" "$left of $(echo $ALL | wc -w): $(names $ALL)"
kill $GP $GP2 2>/dev/null; haetty_reap 20 $GP $GP2
for p in $ALL; do [ -d /proc/$p ] && kill -KILL $p 2>/dev/null; done
haetty_stop_daemon "$BIN"
echo "TOTAL killshells: $P passed, $F failed"
