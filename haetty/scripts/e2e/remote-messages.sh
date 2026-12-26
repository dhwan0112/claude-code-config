#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP remote-messages.sh: no $SSHD"; echo "TOTAL remotemessages: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/remotemsg; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/rbin $W/home/projects $W/rhome/.local/bin $W/rhome/projects $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in $W/claude $W/go $W/rgo
chmod 700 $W/rt $W/xrt $W/rrt $W/k
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home CLAUDE_CONFIG_DIR=$W/claude
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt"

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
cp $W/k/user.pub $W/k/authorized_keys
RH=$W/rhome/.local/bin/haetty
ln -s "$BIN" $RH
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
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
AllowTcpForwarding no
AllowAgentForwarding no
X11Forwarding no
SetEnv HOME=$W/rhome ZDOTDIR=$W/rhome BASH_ENV=$W/rhome/.bashenv SHELL=/bin/sh ENV=$W/rhome/.profile PATH=$W/rbin:/usr/bin:/bin $REMOTE_ENV
EOF
$SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
n=0; until grep -q "Server listening" $W/sshd.log || [ $n -gt 50 ]; do n=$((n+1)); sleep 0.1; done
grep -q "Server listening" $W/sshd.log && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL remotemessages: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOF
Host test-r
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
Host *
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  BatchMode yes
  ConnectTimeout 5
  ControlMaster no
  ControlPath none
EOF
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale

fake_claude() {
  cat > "$1" <<EOF
#!/bin/sh
t=\$(basename "\$PWD"); t=\${t%%-*}
h() { printf '%s' "\$2" | $3 hook \$1 > /dev/null 2>&1; }
h SessionStart "{\"session_id\":\"cc-\$t\",\"source\":\"startup\"}"
h UserPromptSubmit "{\"session_id\":\"cc-\$t\",\"permission_mode\":\"default\"}"
echo "fake worker \$t"
while [ ! -e $4/\$t ]; do sleep 0.2; done
h Stop "{\"session_id\":\"cc-\$t\",\"permission_mode\":\"default\",\"last_assistant_message\":\"STATUS: verified\nEVIDENCE: fake\"}"
stty raw -echo
exec cat >> $4/got-\$t
EOF
  chmod +x "$1"
}
fake_claude $W/rbin/claude "" $RH $W/rgo
fake_claude $W/bin/claude "" "$BIN" $W/go

for r in home rhome; do
  mkdir -p $W/$r/projects/repo; g="git -C $W/$r/projects/repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
  $g init -q -b main; echo one > $W/$r/projects/repo/a.txt; $g add .; $g commit -qm one
done
printf 'ssh-host.test-r.daemon = yes\nssh-host.test-r.messages = both\nmachine-name = kramers-e2e\nworker-command = %s\n' "$W/bin/claude" > $W/cfg/config
printf 'ssh-host.kramers-e2e.messages = both\nmachine-name = remote-e2e\nworker-command = %s\n' "$W/rbin/claude" > $W/rcfg/config

rbin() { env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN "$@"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
waitfile() { local n=0; until grep -q "$2" "$1" 2>/dev/null; do n=$((n+1)); [ $n -gt ${3:-60} ] && return 1; sleep 0.25; done; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key Return; }
cd $W/home/projects/repo || exit 2

setsid $BIN --cols 150 --rows 30 --restore-tabs false --start-folder launch sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
host_tab 1 test-r
waitlog "remote test-r: connected" && ok "a tab of test-r's daemon: the bridge is up" || bad "bridge" "$(grep remote $W/gui.log | tail -3)"
waitlog "remote test-r: relaying messages" && ok "the window relays messages for test-r (messages = both)" || bad "relay" "$(grep -i relay $W/gui.log | tail -3)"
key alt+1

HAETTY_LOG=warn $BIN task new --title local > $W/local.out 2>&1
rbin task new --title far --repo $W/rhome/projects/repo > $W/far.out 2>&1
n=0; until [ -d $W/rhome/projects/repo-tasks ] && [ -d $W/home/projects/repo-tasks ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
[ -d $W/home/projects/repo-tasks ] && [ -d $W/rhome/projects/repo-tasks ] && ok "a worker t1 on each machine (fake claudes)" || bad "workers" "$(cat $W/local.out $W/far.out)"
touch $W/go/t1 $W/rgo/t1
sleep 2

res=$(HAETTY_LOG=warn $BIN send test-r:t1 "hello far" 2>&1); rc=$?
[ $rc = 0 ] && echo "$res" | grep -q "accepted by test-r for t1" && ok "send test-r:t1: accepted through the window's link (exit 0)" || bad "send" "$rc $res"
waitfile $W/rgo/got-t1 "hello far" && grep -q "\[haetty: message from kramers-e2e, 9 B, no session to reply to\]" $W/rgo/got-t1 && ok "the far tab got haetty's own header with the sender's machine, then the text" || bad "far got" "$(od -c $W/rgo/got-t1 | head -5)"
res=$(rbin send kramers-e2e:t1 "hello near" 2>&1); rc=$?
[ $rc = 0 ] && ok "the far machine sends back through the same link (exit 0)" || bad "send back" "$rc $res"
waitfile $W/go/got-t1 "hello near" && grep -q "\[haetty: message from test-r, 10 B, no session to reply to\]" $W/go/got-t1 && ok "this machine's tab got it with the far machine's name" || bad "near got" "$(od -c $W/go/got-t1 | head -5)"

printf 'ssh-host.kramers-e2e.messages = off\nmachine-name = remote-e2e\nworker-command = %s\n' "$W/rbin/claude" > $W/rcfg/config
res=$(HAETTY_LOG=warn $BIN send test-r:t1 "refused" 2>&1); rc=$?
[ $rc = 1 ] && echo "$res" | grep -q "test-r: refused: messages from kramers-e2e are off here" && ok "a pair that is off at the receiver is refused there, with its reason" || bad "off" "$rc $res"
printf 'ssh-host.kramers-e2e.messages = both\nmachine-name = remote-e2e\nworker-command = %s\n' "$W/rbin/claude" > $W/rcfg/config

n=0; for i in $(seq 31); do res=$(HAETTY_LOG=warn $BIN send test-r:t1 "n$i" 2>&1) || break; n=$((n+1)); done
echo "$res" | grep -q "more than 30 messages from kramers-e2e in an hour" && ok "the 31st message of the hour is refused by the receiver" || bad "hour" "$n $res"

pal "Stop messages from HOST"; key Return
n=0; until ! rbin send kramers-e2e:t1 "stopped?" > $W/stopped.out 2>&1 || [ $n -gt 20 ]; do n=$((n+1)); sleep 0.25; done
grep -q "messages from test-r are stopped here" $W/stopped.out && ok "palette: Stop messages from HOST refuses further messages from that machine" || bad "stop" "$(cat $W/stopped.out)"
pal "Receive messages from HOST"; key Return
res=$(rbin send kramers-e2e:t1 "again" 2>&1); rc=$?
[ $rc = 0 ] && ok "palette: Receive messages from HOST takes them again" || bad "receive" "$rc $res"

kill $GP; haetty_reap 20 $GP
res=$(HAETTY_LOG=warn $BIN send test-r:t1 "nobody holds the link" 2>&1); rc=$?
[ $rc = 1 ] && echo "$res" | grep -q "test-r: not connected (no window holds its link)" && ok "the window closed: the sender gets 'not connected' at once" || bad "closed" "$rc $res"

haetty_stop_daemon "$BIN"
( eval "export $REMOTE_ENV"; export HOME=$W/rhome; haetty_stop_daemon "$BIN" )
CH=$(pgrep -P $SP); kill $SP $CH 2>/dev/null; haetty_reap 10 $SP
echo "TOTAL remotemessages: $P passed, $F failed"
exit $((F > 0))
