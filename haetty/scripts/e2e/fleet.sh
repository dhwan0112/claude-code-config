#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP fleet.sh: no $SSHD"; echo "TOTAL fleetrun: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/fleetrun; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/rbin $W/home $W/rhome/.local/bin $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in
chmod 700 $W/rt $W/xrt $W/rrt $W/k
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE
unset CLAUDE_CONFIG_DIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt"

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
cp $W/k/user.pub $W/k/authorized_keys
ln -s "$BIN" $W/rhome/.local/bin/haetty
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
cat > $W/sshd_config <<EOT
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
EOT
sshd_up() {
  $SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!; own_hold $SP
  for _ in $(seq 50); do [ "$(grep -c "Server listening" $W/sshd.log)" -ge "$1" ] && return 0; sleep 0.1; done; return 1
}
sshd_up 1 && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL fleetrun: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOT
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
  ControlMaster no
  ControlPath none
EOT
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale
SID=7d2b8a4f-3c51-4f1a-8e66-1b3a2d4c5e6f
cat > $W/rbin/claude <<EOT
#!/bin/sh
h() { printf '%s' "\$2" | $W/rhome/.local/bin/haetty hook \$1 > /dev/null 2>&1; }
base='"session_id":"$SID","transcript_path":"$W/rhome/t.jsonl","cwd":"$W/rhome"'
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-haiku-5-5\"}"
h UserPromptSubmit "{\$base}"
echo "fake claude on the remote"
while [ ! -e $W/rhome/ask ]; do sleep 0.2; done
h PermissionRequest "{\$base,\"tool_name\":\"Bash\"}"
stty raw -echo
exec cat > /dev/null
EOT
chmod +x $W/rbin/claude
printf 'ssh-host.test-r.daemon = yes\nsidebar = auto\nobserve-new-tabs = yes\n' > $W/cfg/config

J() { HAETTY_LOG=warn $BIN status --json; }
fj() { HAETTY_LOG=warn $BIN fleet --json; }
fq() { fj | python3 -Ic 'import json,sys; d=json.load(sys.stdin); print(eval(sys.argv[1]))' "$1"; }
hk() { echo "$3" | HAETTY_SESSION_ID=$1 $BIN hook "$2" > /dev/null; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
flines() { grep -c "fleet:" $W/gui.log; }
asks() { grep -c "fleet: ask" $W/gui.log; }
reads() { grep -o "fleet: closed after [0-9]*" $W/gui.log | awk '{s+=$4} END {print s+0}'; }
untilfq() { local n=0; until [ "$(fq "$1" 2>/dev/null)" = "$2" ]; do n=$((n+1)); [ $n -gt "${3:-80}" ] && return 1; sleep 0.25; done; }
nssh() { ls $W/in/*.args 2>/dev/null | wc -l; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key "${3:-Return}"; }

setsid $BIN --cols 140 --rows 30 --restore-tabs false --start-folder launch sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
S=$(J | python3 -Ic "import json,sys; print(json.load(sys.stdin)['sessions'][0]['id'])")
hk "$S" SessionStart '{"session_id":"cc-fleet","source":"startup"}'; hk "$S" UserPromptSubmit '{"session_id":"cc-fleet"}'
sleep 3.5
[ "$(flines)" = 0 ] && [ "$(asks)" = 0 ] && [ "$(nssh)" = 0 ] && ok "closed: the window logged no fleet line, asked nothing and ran no ssh in 3.5 s" || bad "closed" "$(grep fleet: $W/gui.log) $(nssh)"
[ "$(fq 'len(d["hosts"])')" = 1 ] && [ "$(fq 'd["hosts"][0]["name"]')" = local ] && [ "$(fq 'len(d["waiting"])')" = 0 ] && ok "fleet --json before the screen opens: this machine only, nothing waiting" || bad "json 0" "$(fj | head -c 400)"
[ "$(fq 'd["hosts"][0]["workers"][0]["state"]')" = running ] || [ "$(fq 'd["hosts"][0]["workers"][0]["state"]')" = no_report ] && ok "the local Claude Code tab is a row (no command line, no typed text)" || bad "row" "$(fj | head -c 400)"

pal "Fleet"
waitlog "fleet: opened" && ok "the palette opens the Fleet screen" || bad "open" "$(grep fleet: $W/gui.log)"
hk "$S" PermissionRequest '{"session_id":"cc-fleet","tool_name":"Bash"}'
waitlog "fleet: 1 row(s), 1 waiting" 1 60 && ok "the waiting line: this machine's tab asks" || bad "waiting" "$(grep fleet: $W/gui.log)"
[ "$(fq 'len(d["waiting"])')" = 1 ] && [ "$(fq 'd["waiting"][0]["state"]')" = asks ] && ok "fleet --json names the same waiting tab" || bad "json waiting" "$(fj | head -c 400)"
shot fleet-waiting
key Home
key Return
waitlog "fleet: closed after" && ok "Enter on the waiting line goes to the tab and closes the screen" || bad "enter" "$(grep fleet: $W/gui.log)"
N=$(flines); AK=$(asks); sleep 4
[ "$(flines)" = "$N" ] && [ "$(asks)" = "$AK" ] && ok "closed again: no fleet line and no question in 4 s" || bad "after close" "$(grep fleet: $W/gui.log | tail -3)"
[ "$(asks)" = "$(reads)" ] && ok "every question the window asked is one the screen counted while open ($AK)" || bad "reads" "asked $(asks), counted $(reads)"

host_tab 1 test-r c
waitlog "remote test-r: connected" && ok "the host's tab connected through the bridge" || bad "connect" "$(grep remote $W/gui.log | tail -3)"
waitlog "Claude Code reported its conversation (on test-r)" 1 60 && ok "the remote Claude Code is known here" || bad "remote claude" "$(grep -E 'remote|Claude' $W/gui.log | tail -3)"
pal "Observing: allow"
touch $W/rhome/ask
sleep 2
NS=$(nssh)
[ "$(asks)" = "$(reads)" ] && ok "with the host connected and the screen closed the window still asked nothing" || bad "closed asks" "asked $(asks), counted $(reads)"
B2=$(grep -c "fleet: .* row(s), 2 waiting" $W/gui.log)
pal "Fleet"
waitlog "fleet: opened" 2 && ok "opened again with a host connected" || bad "open 2" "$(grep fleet: $W/gui.log)"
untilfq 'len(d["waiting"])' 2 120 && ok "fleet --json: two waiting, one on each machine" || bad "json 2" "$(fj | head -c 600)"
untilfq '[h["state"] for h in d["hosts"]]' "['local', 'connected']" 20 && ok "fleet --json says the host is connected: the window's file is flagged and fresh" || bad "states" "$(fj | head -c 600)"
R=$(fq 'sum(len(h["workers"]) for h in d["hosts"])')
waitlog "fleet: $R row(s), 2 waiting" $((B2 + 1)) 60 && ok "the screen's counts equal fleet --json (rows $R, waiting 2)" || bad "equal" "$(grep fleet: $W/gui.log | tail -3) json rows $R"
grep -q '"connected":true' $W/state/fleet-on-test-r.json && ok "the host's file is flagged connected" || bad "flag" "$(cat $W/state/fleet-on-test-r.json)"
shot fleet-list
sleep 3
[ "$(nssh)" = "$NS" ] && ok "opening the screen started no ssh (the fake ssh's argument files: $NS)" || bad "ssh" "$NS -> $(nssh)"
key Escape
waitlog "fleet: closed after" 2 && ok "Esc closes it" || bad "esc" "$(grep fleet: $W/gui.log)"
AK=$(asks); sleep 4
[ "$(asks)" = "$AK" ] && [ "$(asks)" = "$(reads)" ] && ok "closed with a host connected: no question in 4 s" || bad "closed 2" "asked $(asks), counted $(reads)"

pal "Fleet"
waitlog "fleet: opened" 3 || bad "open 3" "$(grep fleet: $W/gui.log)"
B1=$(grep -c "fleet: $R row(s), 1 waiting" $W/gui.log)
CH=$(pgrep -P $SP); own_hold -x $CH
own_kill $SP; haetty_reap 10 $SP
own_kill $CH
waitlog "remote test-r: connection lost" && ok "the drop is seen" || bad "lost" "$(grep remote $W/gui.log | tail -3)"
untilfq '[h["state"] for h in d["hosts"]]' "['local', 'as_of']" 80 && ok "fleet --json after the drop: the host from its last list" || bad "as_of" "$(fj | head -c 600)"
[ "$(fq 'd["hosts"][1]["as_of"] > 0')" = True ] && [ "$(fq 'len(d["waiting"])')" = 1 ] && ok "as_of is set and the stale host does not make the person wait" || bad "as_of 2" "$(fj | head -c 600)"
grep -q '"connected":false' $W/state/fleet-on-test-r.json && ok "the host's file was flagged not connected at the loss" || bad "flag 2" "$(cat $W/state/fleet-on-test-r.json)"
waitlog "fleet: $R row(s), 1 waiting" $((B1 + 1)) 60 && ok "the screen agrees: one waiting" || bad "stale" "$(grep fleet: $W/gui.log | tail -3)"
sleep 3.5
shot fleet-as-of
key Escape
waitlog "fleet: closed after" 3 || bad "close 3" "$(grep fleet: $W/gui.log)"
pal "Fleet"
waitlog "fleet: opened" 4 || bad "open 4" "$(grep fleet: $W/gui.log)"
key Down; key Down; key Down; key z
sleep 0.5
shot fleet-folded
key Escape
waitlog "fleet: closed after" 4 && ok "folded and closed" || bad "close 4" "$(grep fleet: $W/gui.log)"
[ "$(asks)" = "$(reads)" ] && ok "the questions asked equal the reads counted over four openings ($(asks))" || bad "reads end" "asked $(asks), counted $(reads)"

grep -qE "pass|secret|sleep 600|no key" $W/state/fleet-on-test-r.json && bad "file" "unexpected text in the host's file" || ok "the host's file holds rows only: no command line, no blocker text"
kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
( set -a; eval "$REMOTE_ENV"; set +a; HOME=$W/rhome; haetty_stop_daemon "$BIN" )
echo "TOTAL fleetrun: $P passed, $F failed"
exit $((F > 0))
