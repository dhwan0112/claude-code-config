#!/usr/bin/env bash
# Inside xvfb.sh: the tailnet way to a remote daemon (stage TS, design/14 §14.14). The remote is a second haetty
# instance (its own socket, state, config and HOME in the run folder) whose daemon runs with `tailnet-listen = on`
# on 127.0.0.2; a fake LocalAPI (a Unix socket, python3) stands for tailscaled and answers `status` and `whois`
# (the node's name comes from a file, so one case is "not allowed"); a fake `tailscale` on PATH gives the Hosts
# screen its device rows (every device's address is 127.0.0.x); a TCP relay stands for a network that drops. No real
# tailscale or tailscaled, and the isolated sshd of remote.sh for the ssh fallback. Checks: a device row without an
# ssh host (Enter): a tab over the tailnet, the host marked `ts` in the tab set, typed keys reach the remote shell,
# nothing ran ssh; the remote's log names the node and not its address; a node `tailnet-allow` does not name: the
# refusal stays on the tab's line (`refused by HOST: not allowed`), the retries stop, Enter tries again; decision
# 33b: the same refusal on a host with `ssh-host.NAME.daemon = yes` goes to the ssh bridge; a device whose daemon
# does not listen and has no ssh daemon line gets the plain ssh tab of before; a drop (the relay closes every
# connection, then goes silent): `connection lost · reconnecting`, keys typed meanwhile never arrive, the same
# session and rows again; a window started again reconnects the `ts` tabs by itself the same way.
# Writes only in $HAETTY_RUN.
# usage: tailnet.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
command -v python3 > /dev/null || { echo "SKIP tailnet.sh: no python3"; echo "TOTAL tailnetrun: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/tsnrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/rbin $W/home $W/rhome $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in
chmod 700 $W/rt $W/xrt $W/rrt $W/k
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE
unset CLAUDE_CONFIG_DIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt"
TPORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
printf 'kramers\n' > $W/whois
printf 'fwd\n' > $W/relay.mode
printf 'tailnet-listen = on\ntailnet-port = %s\ntailnet-allow = kramers\n' "$TPORT" > $W/rcfg/config
printf 'tailnet-port = %s\nssh-host.tsbox.daemon = yes\n' "$TPORT" > $W/cfg/config

cat > $W/localapi.py <<'EOF'
import json, socketserver, sys
sock, whois_file = sys.argv[1], sys.argv[2]
STATUS = {"BackendState": "Running", "TUN": True, "TailscaleIPs": ["100.64.0.1"],
          "Self": {"UserID": 7, "TailscaleIPs": ["100.64.0.1"], "Tags": None}}
def whois(name):
    return {"Node": {"ID": 9, "Name": name + ".tail1.ts.net.", "User": 7, "Sharer": 0, "Tags": None},
            "UserProfile": {"ID": 7, "LoginName": "someone@example.com", "DisplayName": "Someone"}, "CapMap": {}}
class H(socketserver.BaseRequestHandler):
    def handle(self):
        head = b""
        while b"\r\n\r\n" not in head:
            c = self.request.recv(1024)
            if not c:
                return
            head += c
        target = head.split(b"\r\n")[0].split(b" ")[1].decode()
        code, body = 404, {}
        if target.startswith("/localapi/v0/status"):
            code, body = 200, STATUS
        elif target.startswith("/localapi/v0/whois"):
            code, body = 200, whois(open(whois_file).read().strip() or "kramers")
        data = json.dumps(body).encode()
        self.request.sendall(("HTTP/1.1 %d X\r\nContent-Type: application/json\r\nContent-Length: %d\r\n"
                              "Connection: close\r\n\r\n" % (code, len(data))).encode() + data)
class S(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True
S(sock, H).serve_forever()
EOF
cat > $W/relay.py <<'EOF'
import socket, sys, threading, time
listen_ip, port, upstream_ip, mode_file = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
def mode():
    try:
        return open(mode_file).read().strip()
    except OSError:
        return "fwd"
pairs, lock = [], threading.Lock()
def shut(s):
    try:
        s.shutdown(socket.SHUT_RDWR)
    except OSError:
        pass
def pump(a, b):
    try:
        while True:
            d = a.recv(65536)
            if not d:
                break
            if mode() != "freeze":
                b.sendall(d)
    except OSError:
        pass
    shut(a)
    shut(b)
listener = None
while True:
    want = mode() != "down"
    if want and listener is None:
        listener = socket.socket()
        listener.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        listener.bind((listen_ip, port))
        listener.listen(8)
        listener.settimeout(0.2)
    if not want and listener is not None:
        listener.close()
        listener = None
        with lock:
            for a, b in pairs:
                shut(a)
                shut(b)
            pairs.clear()
    if listener is None:
        time.sleep(0.1)
        continue
    try:
        c, _ = listener.accept()
        u = socket.create_connection((upstream_ip, port))
    except (socket.timeout, OSError):
        continue
    with lock:
        pairs.append((c, u))
    threading.Thread(target=pump, args=(c, u), daemon=True).start()
    threading.Thread(target=pump, args=(u, c), daemon=True).start()
EOF
peer() { printf '"%s":{"HostName":"%s","DNSName":"%s.t.ts.net.","TailscaleIPs":["%s"],"Online":true}' "$1" "$1" "$1" "$2"; }
cat > $W/bin/tailscale <<EOF
#!/bin/sh
[ "\$1" = status ] || exit 2
printf '{"BackendState":"Running","Self":{"HostName":"here"},"Peer":{%s,%s,%s,%s,%s}}\n' \
  '$(peer lone 127.0.0.2)' '$(peer solo 127.0.0.2)' '$(peer tsbox 127.0.0.2)' '$(peer viaq 127.0.0.7)' \
  '$(peer idle 127.0.0.9)'
EOF
chmod +x $W/bin/tailscale
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh

SSHD_UP=0
if [ -x $SSHD ]; then
  ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
  ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
  cp $W/k/user.pub $W/k/authorized_keys
  mkdir -p $W/rhome/.local/bin; ln -s "$BIN" $W/rhome/.local/bin/haetty
  PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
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
AllowTcpForwarding no
AllowAgentForwarding no
X11Forwarding no
SetEnv HOME=$W/rhome ZDOTDIR=$W/rhome BASH_ENV=$W/rhome/.bashenv SHELL=/bin/sh ENV=$W/rhome/.profile PATH=$W/rbin:/usr/bin:/bin $REMOTE_ENV
EOF
  $SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
  for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
  grep -q "Server listening" $W/sshd.log && SSHD_UP=1
  printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
  cat > $W/ssh_config <<EOF
Host tsbox idle
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
Host *
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  BatchMode yes
  ControlMaster no
  ControlPath none
EOF
else
  : > $W/ssh_config
  echo "SKIP the ssh cases: no $SSHD"
fi

python3 -I $W/localapi.py $W/localapi.sock $W/whois > $W/localapi.log 2>&1 & LAP=$!
python3 -I $W/relay.py 127.0.0.7 $TPORT 127.0.0.2 $W/relay.mode > $W/relay.log 2>&1 & RLP=$!
for _ in $(seq 50); do [ -S $W/localapi.sock ] && break; sleep 0.1; done
RENV() { env $REMOTE_ENV HOME=$W/rhome SHELL=/bin/sh ENV=$W/rhome/.profile PATH=$W/rbin:/usr/bin:/bin HAETTY_TEST_LOCALAPI=$W/localapi.sock HAETTY_TEST_TAILNET_ADDRS=127.0.0.2 "$@"; }
RENV HAETTY_LOG=debug HAETTY_LOG_FILE=$W/rdaemon.log setsid $BIN daemon > /dev/null 2>&1 < /dev/null & RP=$!
n=0; until grep -q "tailnet: listening on 1 address" $W/rdaemon.log 2> /dev/null || [ $n -gt 80 ]; do n=$((n+1)); sleep 0.25; done
grep -q "tailnet: listening on 1 address" $W/rdaemon.log && ok "the remote daemon (pid $RP) listens on its fake tailnet address, port $TPORT" || bad "listener" "$(tail -3 $W/rdaemon.log 2>&1)"

RJ() { RENV HAETTY_LOG=warn $BIN status --json; }
rnewest() { RJ | python3 -Ic 'import json,sys; s=json.load(sys.stdin)["sessions"]; print(max(s, key=lambda s: s["created_ms"])["id"] if s else "")'; }
rcount() { RJ | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))' 2> /dev/null || echo 0; }
rscr() { RENV HAETTY_LOG=warn $BIN status --screen "$1"; }
waitrscr() { local n=0; until rscr "$2" | grep -qF -- "$1"; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
lcount() { HAETTY_LOG=warn $BIN status --json | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
logn() { grep -c -- "$1" "${2:-$W/gui.log}" 2> /dev/null || true; }
waitlog() { local n=0; until [ "$(logn "$1" "${4:-}")" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
HT=0
host_tab() { HT=$((HT+1)); pal "SSH: connect"; waitlog "hosts: .* rows" $HT; key slash; typ "$1"; key Return; key "${2:-Return}"; }
start() {
  setsid $BIN --cols 140 --rows 30 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
conn_args() { grep -Lx -e '-G' $W/in/*.args 2> /dev/null; }
nargs() { conn_args | wc -l; }
lastargs() { tr '\n' ' ' < "$(ls -t $(conn_args) | head -1)"; }

# 1. Enter on a device row without an ssh host: a tab over the tailnet.
start --restore-tabs false
L0=$(lcount) A0=$(nargs)
host_tab lone
waitlog "remote lone.t.ts.net: connected over the tailnet" && ok "Enter on a device without an ssh host: connected over the tailnet ($(grep -o 'remote lone.t.ts.net: connected over[^"]*' $W/gui.log | head -1))" || bad "connect" "$(grep -E 'remote|hosts' $W/gui.log | tail -4)"
RS=$(rnewest)
[ -n "$RS" ] && waitrscr 'remote$' "$RS" && ok "the shell runs in the remote daemon (session $RS)" || bad "remote shell" "$(rscr "$RS" 2>&1 | tail -2)"
typ 'echo "T=$TERM_PROGRAM H=$HOME"'; key Return
waitrscr "T=haetty H=$W/rhome" "$RS" && ok "typed keys reach the remote shell; its environment is the remote's" || bad "typed" "$(rscr "$RS" | tail -3)"
[ "$(lcount)" = "$L0" ] && [ "$(nargs)" = "$A0" ] && ok "no new local session and no ssh was run" || bad "local" "sessions $L0 -> $(lcount), ssh runs $A0 -> $(nargs)"
waitlog "connected as Control through the tailnet (kramers)" 1 40 "$W/rdaemon.log" && ok "the remote's log names the node that connected" || bad "remote log" "$(grep tailnet $W/rdaemon.log | tail -3)"
grep -qE '127\.0\.0\.1|someone@example|Someone' $W/rdaemon.log && bad "log" "the remote's log has an address or a login name" || ok "the remote's log has no address and no login name"
grep -h 'lone.t.ts.net' $W/state/tabs/last.tsv 2> /dev/null | grep -q '127.0.0.2$' && ok "the tab set keeps the tailnet address of the host" || bad "tab set" "$(cat $W/state/tabs/last.tsv 2>&1 | head -3)"
shot tsn-1-ts-tab

# 2. A node tailnet-allow does not name: the refusal on the tab's line, no retries, Enter tries again.
printf 'stranger\n' > $W/whois
RN=$(rcount)
host_tab solo
waitlog "remote solo.t.ts.net: stopped until Enter (try 0): refused by solo.t.ts.net: not allowed" && ok "not allowed: the refusal is the tab's line and the link stops" || bad "refused" "$(grep -E 'remote solo|hosts: solo' $W/gui.log | tail -4)"
waitlog "refused (stranger): not allowed" 1 20 "$W/rdaemon.log" && ok "the remote's log has the node name and the reason" || bad "remote refusal" "$(grep refused $W/rdaemon.log | tail -2)"
sleep 4
[ "$(logn 'refused (stranger): not allowed' $W/rdaemon.log)" = 1 ] && [ "$(rcount)" = "$RN" ] && ok "no retry of a refusal that will not change, no new remote session" || bad "retries" "$(logn 'refused (stranger)' $W/rdaemon.log) refusals, sessions $RN -> $(rcount)"
shot tsn-2-refused
key Return
waitlog "remote solo.t.ts.net: retry at once (Enter)" && waitlog "refused (stranger): not allowed" 2 40 "$W/rdaemon.log" && ok "Enter tries again at once (a second refusal)" || bad "enter" "$(grep -E 'remote solo' $W/gui.log | tail -3)"
printf 'kramers\n' > $W/whois
key Return
waitlog "remote solo.t.ts.net: connected over the tailnet" && ok "allowed again: Enter connects over the tailnet" || bad "allowed" "$(grep -E 'remote solo' $W/gui.log | tail -3)"

# 3. Decision 33b: refused by the tailnet, the host has an ssh bridge: ssh.
if [ $SSHD_UP = 1 ]; then
  printf 'stranger\n' > $W/whois
  A0=$(nargs)
  host_tab tsbox
  waitlog "remote tsbox: the tailnet way gave no connection, trying ssh" && waitlog "remote tsbox: connected, daemon pid" && ok "refused by the tailnet: the ssh bridge connected (not over the tailnet)" || bad "33b" "$(grep -E 'remote tsbox|hosts: tsbox' $W/gui.log | tail -4)"
  grep -q "remote tsbox: connected over the tailnet" $W/gui.log && bad "33b" "connected over the tailnet"
  A=$(lastargs)
  [ "$(nargs)" -gt "$A0" ] && echo "$A" | grep -q -- '-T -- tsbox .*bridge' && ok "ssh ran haetty bridge on tsbox after the refusal" || bad "ssh args" "$A"
  RS2=$(rnewest)
  waitrscr 'remote$' "$RS2" && typ 'echo via-ssh-$((6*7))' && key Return
  waitrscr "via-ssh-42" "$RS2" && ok "typed keys reach the remote shell through the ssh bridge" || bad "ssh typed" "$(rscr "$RS2" | tail -3)"
  printf 'kramers\n' > $W/whois
fi

# 4. A device whose daemon does not listen and that has no ssh daemon line: the plain ssh tab of before.
if [ $SSHD_UP = 1 ]; then
  A0=$(nargs)
  host_tab idle
  waitlog "hosts: idle: no answer from idle on the tailnet" && ok "no listener on the device: no answer, quickly" || bad "no answer" "$(grep 'hosts: idle' $W/gui.log | tail -2)"
  n=0; until [ "$(nargs)" -gt "$A0" ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
  A=$(lastargs)
  echo "$A" | grep -q bridge && bad "plain" "a bridge: $A" || { [ "$(nargs)" -gt "$A0" ] && ok "a plain ssh tab as before, no bridge ($A)" || bad "plain" "no ssh ran"; }
fi

# 5. A drop on the way: the relay closes every connection, then forwards again.
host_tab viaq
waitlog "remote viaq.t.ts.net: connected over the tailnet" && ok "a device behind the relay: connected over the tailnet" || bad "relay" "$(grep -E 'remote viaq' $W/gui.log | tail -3)"
RV=$(rnewest)
waitrscr 'remote$' "$RV"
typ "while :; do date +%s%N > $W/tick; sleep 0.2; done &"; key Return; sleep 1
RC=$(rcount)
printf 'down\n' > $W/relay.mode
waitlog "remote viaq.t.ts.net: connection lost" && ok "the drop is seen: connection lost" || bad "lost" "$(grep 'remote viaq' $W/gui.log | tail -3)"
sleep 1; t1=$(cat $W/tick); sleep 1; t2=$(cat $W/tick)
[ "$t2" != "$t1" ] && ok "the remote program keeps running during the drop" || bad "running" "$t1 $t2"
typ "touch $W/typed-during-drop"; key Return
waitlog "remote viaq.t.ts.net: a key was not sent" 1 8 && ok "the keys typed during the drop were dropped with a note" || bad "note" "$(grep 'remote viaq' $W/gui.log | tail -3)"
shot tsn-3-lost
printf 'fwd\n' > $W/relay.mode
waitlog "remote viaq.t.ts.net: connected over the tailnet" 2 200 && ok "the tab reconnected by itself (back-off)" || bad "reconnect" "$(grep 'remote viaq' $W/gui.log | tail -4)"
sleep 1
[ ! -e $W/typed-during-drop ] && ok "a key typed during the drop never arrived" || bad "replayed" "the file exists"
[ "$(rnewest)" = "$RV" ] && [ "$(rcount)" = "$RC" ] && ok "the same remote session again (no new one)" || bad "same" "$(rnewest) $(rcount) / $RV $RC"
typ 'echo after-$((6*7))'; key Return
waitrscr "after-42" "$RV" && ok "the same rows and input again after the reconnect" || bad "rows" "$(rscr "$RV" | tail -3)"

# 6. A silent connection (the relay stops forwarding): the 15 s ping unanswered for 45 s.
printf 'freeze\n' > $W/relay.mode
waitlog "remote viaq.t.ts.net: no answer for 45 s" 1 320 && ok "a silent connection is lost after 45 s without any frame" || bad "silence" "$(grep 'remote viaq' $W/gui.log | tail -3)"
typ "touch $W/typed-while-silent"; key Return
printf 'fwd\n' > $W/relay.mode
waitlog "remote viaq.t.ts.net: connected over the tailnet" 3 300 && ok "and connected again once the relay forwards" || bad "reconnect 2" "$(grep 'remote viaq' $W/gui.log | tail -4)"
sleep 1
[ ! -e $W/typed-while-silent ] && [ "$(rnewest)" = "$RV" ] && ok "nothing typed while lost arrived; the same session" || bad "silent" "$(ls $W/typed-while-silent 2>&1)"
shot tsn-4-after-silence

# 7. A window started again reconnects the tabs over the same way by itself (decision 20).
kill $GP; haetty_reap 20 $GP
grep -h 'viaq.t.ts.net' $W/state/tabs/*.tsv 2> /dev/null | grep -q '127.0.0.7$' && ok "the tab set keeps the way: the tailnet address of viaq" || bad "set" "$(cat $W/state/tabs/*.tsv | head -4)"
N2=$(logn "remote lone.t.ts.net: connected over the tailnet") N3=$(logn "remote viaq.t.ts.net: connected over the tailnet")
RN=$(rcount)
start
waitlog "remote viaq.t.ts.net: connected over the tailnet" $((N3 + 1)) 80 && ok "the window started again connected viaq over the tailnet by itself" || bad "restart" "$(grep remote $W/gui.log | tail -3)"
waitlog "remote lone.t.ts.net: connected over the tailnet" $((N2 + 1)) 40 && ok "and lone, over the tailnet" || bad "restart lone" "$(grep 'remote lone' $W/gui.log | tail -3)"
sleep 1.5
[ "$(rcount)" = "$RN" ] && ok "the remote sessions were reattached, none started anew ($RN)" || bad "reattach" "$RN -> $(rcount)"
grep -q "has no session there any more" $W/gui.log && bad "gone" "a session was started again"
kill $GP; haetty_reap 20 $GP

haetty_stop_daemon "$BIN"
( export $REMOTE_ENV HOME=$W/rhome; haetty_stop_daemon "$BIN" )
kill $LAP $RLP 2> /dev/null; haetty_reap 10 $LAP; haetty_reap 10 $RLP
if [ $SSHD_UP = 1 ]; then CH=$(pgrep -P $SP); kill $SP $CH 2> /dev/null; haetty_reap 10 $SP; fi
echo "TOTAL tailnetrun: $P passed, $F failed"
exit $((F > 0))
