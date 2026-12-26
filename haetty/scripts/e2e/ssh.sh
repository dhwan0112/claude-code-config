#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP ssh.sh: no $SSHD"; echo "TOTAL sshrun: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/sshrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/home $W/rhome $W/state $W/cfg $W/k $W/in $W/inc
chmod 700 $W/rt $W/xrt $W/k
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH
unset SSH_AUTH_SOCK SSH_AGENT_PID HAETTY_PROXY_DIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
cp $W/k/user.pub $W/k/authorized_keys
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
cat > $W/sshd_config <<EOF
Port $PORT
ListenAddress 127.0.0.1
HostKey $W/k/host
PidFile $W/sshd.pid
AuthorizedKeysFile $W/k/authorized_keys
StrictModes no
UsePAM no
PasswordAuthentication no
KbdInteractiveAuthentication no
PubkeyAuthentication yes
PrintMotd no
PrintLastLog no
AllowTcpForwarding local
AllowAgentForwarding no
X11Forwarding no
SetEnv HOME=$W/rhome ZDOTDIR=$W/rhome SHELL=/bin/sh ENV=
EOF
$SSHD -D -e -f $W/sshd_config > $W/sshd.log 2>&1 & SP=$!
for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
grep -q "Server listening" $W/sshd.log && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL sshrun: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/inc/more.conf <<EOF
Host test-b
  HostName 127.0.0.1
EOF
cat > $W/ssh_config <<EOF
Include $W/inc/*.conf
Host test-a
  HostName 127.0.0.1
  Port $PORT
Host *.wild
  User nobody
Match originalhost test-b
  Port $PORT
Host *
  IdentityFile $W/k/user
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  BatchMode yes
  ControlMaster no
  ControlPath none
EOF
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
cat > $W/bin/tailscale <<'EOF'
#!/bin/sh
[ "$1 $2" = "status --json" ] || exit 2
cat <<'J'
{"BackendState":"Running","Self":{"HostName":"here","DNSName":"here.t.ts.net.","Online":true},
 "Peer":{"k1":{"HostName":"127.0.0.1","DNSName":"","TailscaleIPs":["127.0.0.1"],"Online":true,"sshHostKeys":["x"]},
         "k2":{"HostName":"far","DNSName":"far.t.ts.net.","TailscaleIPs":["100.64.0.9"],"Online":false}}}
J
EOF
chmod +x $W/bin/tailscale
printf 'ssh-host.test-a.dir = "%s/rhome/sub dir"\nssh-host.test-b.command = echo "ran on b: $TERM_PROGRAM"; exec sh\n' "$W" > $W/cfg/config
mkdir -p "$W/rhome/sub dir"
J() { HAETTY_LOG=warn $BIN status --json; }
newest() { J | python3 -Ic 'import json,sys; print(max(json.load(sys.stdin)["sessions"], key=lambda s: s["created_ms"])["id"])'; }
n_sessions() { J | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
scr() { HAETTY_LOG=warn $BIN status --screen "${1:-$(newest)}"; }
waitscr() { local n=0; until scr "$2" | grep -qF -- "$1"; do n=$((n+1)); [ $n -gt 60 ] && return 1; sleep 0.25; done; }
last_args() { tr '\n' ' ' < "$(ls -t $W/in/*.args | head -1)" | sed 's/ $//'; }

L=$(HAETTY_LOG=warn $BIN ssh --list --json)
python3 -Ic '
import json, sys
h = {x["name"]: x for x in json.loads(sys.argv[1])}
assert list(h) == ["test-b", "test-a", "far.t.ts.net"], list(h)
assert all(h[n]["source"] == "ssh config, tailscale" and h[n]["online"] is True and h[n]["tailscale_ssh"] is True for n in ["test-a", "test-b"]), h
assert h["test-b"]["address"] == sys.argv[2] + "@127.0.0.1:" + sys.argv[3], h["test-b"]
assert h["far.t.ts.net"]["source"] == "tailscale" and h["far.t.ts.net"]["online"] is False
' "$L" "$(id -un)" "$PORT" && ok "ssh --list: Include, no wildcard host, Match, both aliases of the tailscale device merged with it" || bad "list" "$L"

setsid $BIN --cols 120 --rows 30 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
N0=$(n_sessions)
pal "SSH: connect"; waitlog "hosts: 3 rows (tailscale installed)" && ok "the Hosts screen read both sources" || bad "hosts read" "$(grep 'hosts:' $W/gui.log | tail -1)"
shot p6-e2e-1-hosts
key Down; key Return
waitscr "remote\$" && ok "Enter: a remote shell in a new tab" || bad "connect" "$(scr)"
[ "$(n_sessions)" = $((N0 + 1)) ] && ok "one new tab" || bad "tab" "$(n_sessions)"
A=$(last_args)
case "$A" in "-F $W/ssh_config -t -- test-a cd '$W/rhome/sub dir' && exec env COLORTERM=truecolor TERM_PROGRAM=haetty \"\$SHELL\" -l") ok "ssh's arguments: -F, -t, the host, the folder and the environment" ;; *) bad "args" "$A" ;; esac
echo "$A" | grep -qE -- '(^| )-(A|L|R|D|o)( |$)' && bad "forwarding" "$A" || ok "no forwarding and no option of haetty's own"
xdotool type --delay 20 'echo "C=$COLORTERM P=$TERM_PROGRAM T=$TERM D=$(pwd)"'; key Return
waitscr "C=truecolor P=haetty T=xterm-256color D=$W/rhome/sub dir" && ok "COLORTERM, TERM_PROGRAM and TERM reach the remote shell, in ssh-host.test-a.dir" || bad "env" "$(scr | tail -6 | tr '\n' '|')"
xdotool type --delay 20 "printf '\\033[48;2;17;34;51m          \\033[0m\\n'"; key Return; sleep 1
python3 -I - $W/f.ppm <<'PY' && ok "a 24-bit colour from the remote shell is drawn as given (17,34,51)" || bad "24-bit" "not in the frame"
import sys
d = open(sys.argv[1], 'rb').read()
p = d.split(b'\n', 3)
px = p[3]
sys.exit(0 if bytes([17, 34, 51]) * 4 in px else 1)
PY
xdotool type --delay 20 "printf 'ab\\355\\225\\234\\352\\270\\200cd\\r\\033[6C|\\n'"; key Return
waitscr "ab한글|d" && ok "Hangul is two cells wide over ssh (ab한글|d)" || bad "hangul" "$(scr | tail -3)"
shot p6-e2e-2-connected
xdotool type --delay 20 "printf '\\033]52;c;%s\\a' \$(printf osc52-over-ssh | base64)"; key Return; sleep 0.5
[ "$(timeout 3 xclip -o -selection clipboard 2>/dev/null)" = osc52-over-ssh ] && ok "OSC 52 from the remote shell reaches the (Xvfb) clipboard" || bad "osc52" "$(timeout 3 xclip -o -selection clipboard 2>&1)"

SID=$(newest)
CH=$(pgrep -P $SP | head -1)
[ -n "$CH" ] && kill $CH
waitlog "the connection dropped" && ok "the drop: ssh ended with 255, the tab stays ($(grep -o 'tab [0-9]* ([^)]*): the connection dropped' $W/gui.log | tail -1))" || bad "drop" "$(grep 'exited' $W/gui.log | tail -2)"
[ "$(J | python3 -Ic 'import json,sys; print([s["exit_code"] for s in json.load(sys.stdin)["sessions"] if s["id"]==sys.argv[1]][0])' "$SID")" = 255 ] && ok "the session exited 255" || bad "255" "$(J)"
shot p6-e2e-3-dropped
key Return
waitlog "hosts: tab [0-9]* reconnected" && ok "Enter reconnected" || bad "reconnect" "$(grep 'hosts:' $W/gui.log | tail -2)"
waitscr "remote\$" && ok "a remote shell again" || bad "again" "$(scr)"
J | grep -q "\"$SID\"" && bad "old session" "still listed" || ok "the dropped session was closed"

pal "SSH: connect"; waitlog "hosts: 3 rows" 2; key c
waitscr "ran on b: haetty" && ok "c: ssh-host.test-b.command on the host, with TERM_PROGRAM" || bad "c" "$(scr | tail -3); $(last_args); $(grep -E 'hosts:|action' $W/gui.log | tail -4)"

pal "Save tabs"; sleep 1
grep -rqs "test-b" $W/state/tabs && ok "the connection is in the saved tab set" || bad "saved" "$(ls $W/state/tabs 2>&1)"
N1=$(ls $W/in/*.args | wc -l)
pal "Open saved tabs"; sleep 3
[ "$(ls $W/in/*.args | wc -l)" -ge $((N1 + 2)) ] && ok "opening the set started ssh once per connection tab" || bad "restore" "$N1 -> $(ls $W/in/*.args | wc -l); $(grep -iE 'tab set|palette|action' $W/gui.log | tail -4)"
kill $GP 2>/dev/null; haetty_reap 20 $GP

setsid $BIN ssh test-a > /dev/null 2>&1 < /dev/null & GP=$!
timeout 10 xdotool search --sync --onlyvisible --pid $GP > /dev/null
waitscr "remote\$" && ok "haetty ssh test-a: a window with the connection" || bad "haetty ssh" "$(scr)"
grep -q "secret\|PRIVATE KEY" $W/gui.log $W/state/*.log 2>/dev/null && bad "log" "key material in a log" || ok "no key material in any log"
freeport() { python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])'; }
fetch() { python3 -Ic 'import sys, urllib.request; print(urllib.request.urlopen(sys.argv[1], timeout=2).read().decode().strip())' "$1" 2>/dev/null; }
RP=$(freeport); LP=$(freeport)
mkdir -p $W/www; echo "through the forward" > $W/www/ok.txt
python3 -I -m http.server "$RP" --bind 127.0.0.1 --directory $W/www > /dev/null 2>&1 & HP=$!
GW=$(timeout 10 xdotool search --onlyvisible --pid $GP | head -1)
for _ in $(seq 10); do xdotool windowfocus --sync "$GW" 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
N2=$(ls $W/in/*.args | wc -l)
pal "SSH: connect"; waitlog "hosts: 3 rows" 3; key slash; typ "test-a"; key Return; key f; typ "$LP:127.0.0.1:$RP"; shot forward-hosts; key Return
for _ in $(seq 40); do [ "$(ls $W/in/*.args | wc -l)" -gt "$N2" ] && break; sleep 0.25; done
A=$(last_args)
[ "$A" = "-F $W/ssh_config -L $LP:127.0.0.1:$RP test-a" ] && ok "f on the Hosts screen: ssh got exactly the line shown ($A)" || bad "forward args" "$A; $(grep -E 'forward|action' $W/gui.log | tail -3)"
got=
for _ in $(seq 40); do got=$(fetch "http://127.0.0.1:$LP/ok.txt"); [ -n "$got" ] && break; sleep 0.25; done
[ "$got" = "through the forward" ] && ok "the forwarded port reaches the host's port" || bad "forward" "got '$got'"
kill $HP 2>/dev/null; haetty_reap 10 $HP
kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
kill $SP 2>/dev/null; haetty_reap 10 $SP
echo "TOTAL sshrun: $P passed, $F failed"
exit $((F > 0))
