#!/usr/bin/env bash
# Inside xvfb.sh: Tailscale on the Hosts screen (stage T1, design/14 §14.11) and OSC 7501 marks (P-R1). tailscale is
# a fake on PATH that records every call's arguments and answers from a state file; no real tailscale, tailnet or
# sudo is touched. Checks: the state line read from `status --json`; `u` arms the change and runs nothing; Enter runs
# it in a new tab; `status` is read again when that tab ends; an "Access denied" answer makes the next change `sudo
# tailscale up` (shown, then Esc: never run); `x` picks an exit node; `p` pings; no subcommand outside status, ping,
# up, down and set --exit-node. Then OSC 7501: with program-status = on an SSH-shaped tab whose program reports
# `blocked` gets the `?` mark; with it off the probe gets no answer.
# usage: tailscale.sh
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/tsrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/home $W/state $W/cfg
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH
unset SSH_AUTH_SOCK SSH_AGENT_PID HAETTY_PROXY_DIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
: > $W/ssh_config
echo Running > $W/backend
cat > $W/bin/tailscale <<EOF
#!/bin/sh
printf '%s\n' "\$*" >> $W/calls
case "\$1" in
status)
  printf '{"BackendState":"%s","Self":{"HostName":"here"},"Peer":{' "\$(cat $W/backend)"
  printf '"k1":{"HostName":"far","DNSName":"far.t.ts.net.","TailscaleIPs":["100.64.0.9"],"Online":true,"ExitNodeOption":true},'
  printf '"k2":{"HostName":"old","DNSName":"old.t.ts.net.","TailscaleIPs":["100.64.0.8"],"Online":false,"LastSeen":"2026-11-30T09:00:00Z"}}}\n' ;;
ping) echo "pong from far (100.64.0.9) via DERP(sin) in 45ms" ;;
up) echo "Access denied: prefs write access denied"; echo; echo "Use 'sudo tailscale up'"; sleep 1; exit 1 ;;
down) echo Stopped > $W/backend; sleep 1 ;;
set) sleep 1 ;;
*) exit 2 ;;
esac
EOF
chmod +x $W/bin/tailscale
printf '#!/bin/sh\necho "sudo $*" >> %s/sudo-calls\nexit 1\n' $W > $W/bin/sudo; chmod +x $W/bin/sudo
J() { HAETTY_LOG=warn $BIN status --json; }
n_sessions() { J | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
waitlog() { local n=0; until [ "$(grep -c -- "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
calls() { grep -c -- "$1" $W/calls 2>/dev/null; }

setsid $BIN --cols 120 --rows 30 --restore-tabs false > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3

# 1. The state line; u arms `tailscale down` and runs nothing.
pal "SSH: connect"
waitlog "hosts: tailscale: Running · no exit node" && ok "the Tailscale line from status --json" || bad "state" "$(grep 'hosts:' $W/gui.log | tail -2)"
key u
waitlog 'hosts: armed `tailscale down`' && ok "u arms tailscale down" || bad "arm" "$(grep 'hosts:' $W/gui.log | tail -2)"
sleep 1
[ "$(calls down)" = 0 ] && ok "nothing run before Enter" || bad "ran early" "$(cat $W/calls)"
N0=$(n_sessions); S0=$(calls status)
key Return
waitlog 'hosts: ran `tailscale down` in a new tab' && ok "Enter: the change in a new tab" || bad "run" "$(grep 'hosts:' $W/gui.log | tail -2)"
[ "$(n_sessions)" = $((N0 + 1)) ] && ok "one new tab" || bad "tab" "$(n_sessions)"
waitlog "hosts: the tailscale change ended (exit 0)" && ok "the change's tab ended" || bad "end" "$(grep 'hosts:' $W/gui.log | tail -2)"
waitlog "hosts: tailscale status read again (tailscale: Stopped)" && ok "status read again after the tab ended: Stopped" || bad "reread" "$(grep 'hosts:' $W/gui.log | tail -2)"
[ "$(calls status)" -gt "$S0" ] && ok "status --json called again ($S0 -> $(calls status))" || bad "status calls" "$(cat $W/calls)"
[ "$(calls down)" = 1 ] && ok "tailscale down ran once" || bad "down" "$(cat $W/calls)"

# 2. x: the exit node; p: ping.
echo Running > $W/backend
pal "SSH: connect"; waitlog "hosts: tailscale: Running" 2
key x; key Down
waitlog 'hosts: armed `tailscale set --exit-node=far`' && ok "x: far picked, its command shown" || bad "exit" "$(grep 'hosts:' $W/gui.log | tail -2)"
key Return
waitlog 'hosts: ran `tailscale set --exit-node=far`' && ok "Enter: set --exit-node=far in a new tab" || bad "exit run" "$(tail -3 $W/calls)"
waitlog "hosts: the tailscale change ended (exit 0)" 2
grep -qx 'set --exit-node=far' $W/calls && ok "tailscale got set --exit-node=far" || bad "exit args" "$(cat $W/calls)"
pal "SSH: connect"; waitlog "hosts: tailscale: Running" 3
key p
waitlog "hosts: ping: relayed (DERP sin) 45ms" && ok "p: the ping's answer" || bad "ping" "$(grep 'hosts:' $W/gui.log | tail -2)"
grep -qx 'ping -c 1 -- far.t.ts.net' $W/calls && ok "tailscale ping -c 1 -- far.t.ts.net" || bad "ping args" "$(cat $W/calls)"
key Escape
# 3. Stopped: u arms `up`; its "Access denied" makes the next change `sudo tailscale up`, which Esc leaves unrun.
echo Stopped > $W/backend
pal "SSH: connect"; waitlog "hosts: tailscale: Stopped"
key u; key Return
waitlog "hosts: the tailscale change ended (exit 1); it needs root" && ok "Access denied seen: the next change needs root" || bad "denied" "$(grep 'hosts:' $W/gui.log | tail -3)"
pal "SSH: connect"; waitlog "hosts: tailscale: Stopped" 2
key u
waitlog 'hosts: armed `sudo tailscale up`' && ok "the next change is shown as sudo tailscale up" || bad "sudo" "$(grep 'hosts:' $W/gui.log | tail -2)"
key Escape; sleep 1
grep -q 'ran `sudo' $W/gui.log || [ -e $W/sudo-calls ] && bad "sudo ran" "$(grep 'hosts:' $W/gui.log | tail -2)" || ok "Esc: sudo never ran"
key Escape

other=$(grep -vE '^(status --json|ping -c 1 -- [a-z.]+|up|down|set --exit-node=[a-z]*)$' $W/calls)
[ -z "$other" ] && ok "no other tailscale subcommand ($(wc -l < $W/calls) calls)" || bad "other" "$other"
kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"

# 4. OSC 7501 (P-R1): a tab whose program is `ssh` (a fake that prints the reports) is marked from them when
# program-status = on; the probe is answered only then.
cat > $W/bin/ssh <<EOF
#!/usr/bin/env python3
import os, select, sys, termios, tty, time
fd = 0
old = termios.tcgetattr(fd); tty.setraw(fd)
os.write(1, b"\x1b]7501;?\x1b\\\\\x1b[c")
buf = b""
end = time.time() + 3
while time.time() < end and not buf.endswith(b"c"):
    r, _, _ = select.select([fd], [], [], 0.5)
    if r:
        buf += os.read(fd, 256)
termios.tcsetattr(fd, termios.TCSADRAIN, old)
open("$W/reply-" + open("$W/mode").read().strip(), "wb").write(buf)
sys.stdout.write("remote$ claude\r\n"); sys.stdout.flush()
os.write(1, b"\x1b]7501;state=blocked:kind=permission:msg=dHJ1c3QgdGhpcyBmb2xkZXI=\x1b\\\\")
time.sleep(600)
EOF
chmod +x $W/bin/ssh
for mode in on off; do
  printf 'program-status = %s\n' $mode > $W/cfg/config
  echo $mode > $W/mode
  : > $W/gui.log
  setsid $BIN --cols 120 --rows 30 --restore-tabs false -- ssh -t -- far > /dev/null 2> $W/gui-$mode.err < /dev/null & GP=$!
  timeout 10 xdotool search --sync --onlyvisible --pid $GP > /dev/null
  n=0; until [ -s $W/reply-$mode ]; do n=$((n+1)); [ $n -gt 40 ] && break; sleep 0.25; done
  R=$(cat -v $W/reply-$mode 2>/dev/null)
  if [ $mode = on ]; then
    case "$R" in '^[]7501;?^[\^[[?'*c) ok "program-status on: the probe answered before DA1" ;; *) bad "probe on" "$R $(head -c 300 $W/gui-$mode.err)" ;; esac
    waitlog "program status blocked, mark Ask" && ok "on: blocked gives the tab the ? mark (state only in the log)" || bad "status on" "$(grep -i 'program status' $W/gui.log | tail -2)"
    grep -q "dHJ1c3Q\|trust this folder" $W/gui.log && bad "msg logged" "the record's msg is in the log" || ok "the record's msg is not logged"
  else
    case "$R" in *"7501"*) bad "probe off" "$R" ;; '^[[?'*c) ok "program-status off: no answer to the probe (DA1 only)" ;; *) bad "no DA1" "$R $(head -c 300 $W/gui-$mode.err)" ;; esac
    sleep 1
    grep -q "program status" $W/gui.log && bad "status off" "$(grep 'program status' $W/gui.log | tail -1)" || ok "off: no record taken"
  fi
  kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"
done
echo "TOTAL tailscale: $P passed, $F failed"
exit $((F > 0))
