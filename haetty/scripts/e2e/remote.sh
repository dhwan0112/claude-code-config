#!/usr/bin/env bash
# Inside xvfb.sh: remote-daemon tabs (stage R2, design/14 §14.8–§14.9) against an isolated sshd (127.0.0.1, its own
# keys, known_hosts and ssh config through HAETTY_SSH_CONFIG) whose logins are a second haetty instance ("the remote":
# its own socket, state, config and HOME under the run folder, the same build as ~/.local/bin/haetty there). Checks:
# Enter on the Hosts screen for a host with `ssh-host.NAME.daemon = yes` opens a tab of the remote daemon (not an ssh
# tab), the host in the tab name, a fake claude there reports through the remote's hooks and the local sidebar shows
# it; the drop (the connection's sshd killed by PID, the listener stopped): the remote session and its program keep
# running, the tab says `connection lost · reconnecting`, a key typed meanwhile never arrives; sshd back on the same
# port: the tab reconnects by itself to the same session and rows; a window started again reattaches the remote
# session from the tab set (decision 20); a passphrase question waits on the tab's line and the typed answer logs in;
# a host without `daemon = yes` still gets a plain ssh tab and no bridge. Stage R3: the remote tab's sidebar gets
# the remote machine's task records, tools and git changes, not this machine's (each side has its own fixtures; the
# remote logins start in the remote's HOME, so nothing reads this machine's real home).
# Writes only in $HAETTY_RUN.
# usage: remote.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP remote.sh: no $SSHD"; echo "TOTAL remoterun: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/remoterun; haetty_guard $W; rm -rf $W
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
ssh-keygen -q -t ed25519 -N 'pass-r2' -f $W/k/locked -C test-locked
cat $W/k/locked.pub $W/k/user.pub > $W/k/authorized_keys
ln -s "$BIN" $W/rhome/.local/bin/haetty
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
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
sshd_up() {
  $SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
  for _ in $(seq 50); do [ "$(grep -c "Server listening" $W/sshd.log)" -ge "$1" ] && return 0; sleep 0.1; done; return 1
}
sshd_up 1 && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL remoterun: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOF
Host test-p
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/locked
  BatchMode no
Host test-r test-n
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
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale
SID=6c1a7f3e-2b40-4e0f-9d55-0a2f1c3e4b5d
cat > $W/rbin/claude <<EOF
#!/bin/sh
h() { printf '%s' "\$2" | $W/rhome/.local/bin/haetty hook \$1 > /dev/null 2>&1; }
printf '%s\n' "\$*" >> $W/rhome/claude.args
base='"session_id":"$SID","transcript_path":"$W/rhome/t.jsonl","cwd":"$W/rhome"'
h SessionStart "{\$base,\"source\":\"startup\",\"model\":\"claude-haiku-5-5\"}"
h UserPromptSubmit "{\$base}"
echo "fake claude on the remote"
read line
h SessionEnd "{\$base,\"reason\":\"prompt_input_exit\"}"
EOF
chmod +x $W/rbin/claude
mkdir -p $W/state/tasks $W/rstate/tasks
for t in t1 t2; do printf 'id=%s\ntitle=local-task\nsession=local-%s\n' $t $t > $W/state/tasks/$t.task; done
printf 'id=t1\ntitle=remote-task\nsession=remote-t1\n' > $W/rstate/tasks/t1.task
printf '{"mcpServers":{"local-one":{"command":"x"}}}' > $W/home/.claude.json
printf '{"mcpServers":{"remote-one":{"command":"x"},"remote-two":{"type":"http","url":"http://127.0.0.1:9"}}}' > $W/rhome/.claude.json
git -C $W/rhome init -q -b main && printf '1\n2\n' > $W/rhome/a.txt && git -C $W/rhome add a.txt \
  && git -C $W/rhome -c user.name=t -c user.email=t@t -c commit.gpgsign=false commit -qm one && printf '1\n3\n' > $W/rhome/a.txt
cat > $W/cfg/config <<EOF
ssh-host.test-r.daemon = yes
ssh-host.test-p.daemon = yes
EOF

J() { HAETTY_LOG=warn $BIN status --json; }
RJ() { env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN status --json; }
rnewest() { RJ | python3 -Ic 'import json,sys; s=json.load(sys.stdin)["sessions"]; print(max(s, key=lambda s: s["created_ms"])["id"] if s else "")'; }
rcount() { RJ | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))' 2>/dev/null || echo 0; }
rfield() { RJ | python3 -Ic 'import json,sys; print([s[sys.argv[2]] for s in json.load(sys.stdin)["sessions"] if s["id"]==sys.argv[1]][0])' "$1" "$2"; }
rscr() { env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN status --screen "$1"; }
waitrscr() { local n=0; until rscr "$2" | grep -qF -- "$1"; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
lcount() { J | python3 -Ic 'import json,sys; print(len(json.load(sys.stdin)["sessions"]))'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key "${3:-Return}"; }
start() {
  setsid $BIN --cols 140 --rows 30 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}

# 1. A window; Enter on test-r (daemon = yes) on the Hosts screen: a tab of the remote daemon, not an ssh tab.
start
L0=$(lcount)
host_tab 1 test-r
waitlog "remote test-r: connected" && ok "Enter on a daemon host: the bridge connected ($(grep -o 'remote test-r: connected[^"]*' $W/gui.log | head -1))" || bad "connect" "$(grep -E 'remote|hosts' $W/gui.log | tail -4)"
RS=$(rnewest)
[ -n "$RS" ] && waitrscr 'remote$' "$RS" && ok "the shell runs in the remote daemon (session $RS)" || bad "remote shell" "$(rscr "$RS" 2>&1 | tail -2)"
[ "$(lcount)" = "$L0" ] && ok "no new session in the local daemon" || bad "local" "$L0 -> $(lcount)"
A=$(tr '\n' ' ' < "$(ls -t $W/in/*.args | head -1)")
echo "$A" | grep -q -- '-T -- test-r .*"$h" bridge' && ok "ssh ran haetty bridge with -T on test-r" || bad "args" "$A"
echo "$A" | grep -qE -- '(^| )-(A|L|R|D|o)( |$)' && bad "forwarding" "$A" || ok "no forwarding and no ssh option of haetty's own"
typ 'echo "T=$TERM_PROGRAM H=$HOME S=${HAETTY_SOCKET##*/rrt/}"'; key Return
waitrscr "T=haetty H=$W/rhome S=d.sock" "$RS" && ok "typed keys reach the remote session; its environment is the remote login's" || bad "typed" "$(rscr "$RS" | tail -3)"
shot r2-e2e-1-remote-tab
waitlog "remote test-r: 1 task record" 1 60 && ok "R3: the remote tab's Workers are the remote's task records (1 there, 2 here)" || bad "remote tasks" "$(grep -E 'task record|remote test-r' $W/gui.log | tail -3)"
waitlog "remote test-r: the tab's tools came from there: 2 MCP server(s), 0 skill" 1 80 && ok "R3: the remote tab's Tools are the remote's (2 servers and no skills there, 1 server here)" || bad "remote tools" "$(grep -E 'tools came' $W/gui.log | tail -3)"
waitlog "git (on test-r): 1 changed" 1 60 && ok "R3: the remote tab's git line is the remote repository's" || bad "remote git" "$(grep -E 'git' $W/gui.log | tail -3)"
shot r3-e2e-remote-sidebar

# 2. The remote program keeps running while the connection is down; the tab says so; keys typed then never arrive.
typ "while :; do date +%s%N > $W/tick; sleep 0.2; done & echo \$! > $W/tick.pid"; key Return; sleep 1
RPID=$(rfield "$RS" pid)
CH=$(pgrep -P $SP)
kill $SP; haetty_reap 10 $SP
[ -n "$CH" ] && kill $CH
waitlog "remote test-r: connection lost" && ok "the drop is seen: connection lost" || bad "lost" "$(grep remote $W/gui.log | tail -3)"
sleep 1; t1=$(cat $W/tick); sleep 1.5; t2=$(cat $W/tick)
[ "$t2" != "$t1" ] && kill -0 "$RPID" 2>/dev/null && ok "the remote session (pid $RPID) and its program keep running during the drop" || bad "running" "$RPID $t1 $t2"
typ "touch $W/typed-during-drop"; key Return
waitlog "remote test-r: a key was not sent" 1 8 && ok "the keys typed during the drop were dropped with a note" || bad "note" "$(grep remote $W/gui.log | tail -3)"
sleep 3.5; shot r2-e2e-2-lost
sshd_up 2 || bad "sshd again" "$(tail -2 $W/sshd.log)"
waitlog "remote test-r: connected" 2 200 && ok "the tab reconnected by itself (back-off)" || bad "reconnect" "$(grep remote $W/gui.log | tail -4)"
sleep 1
[ ! -e $W/typed-during-drop ] && ok "a key typed during the drop never arrived" || bad "replayed" "the file exists"
[ "$(rnewest)" = "$RS" ] && [ "$(rcount)" = 1 ] && ok "the same remote session again (no new one)" || bad "same" "$(rnewest) $(rcount)"
typ 'echo after-$((6*7))'; key Return
waitrscr "after-42" "$RS" && rscr "$RS" | grep -q "T=haetty" && ok "the same rows and input again after the reconnect" || bad "rows" "$(rscr "$RS" | tail -3)"

# 3. A fake claude in a remote tab (c): it reports to the remote daemon through the remote's hooks; the sidebar here
#    follows it through the bridge.
host_tab 2 test-r c
waitrscr "fake claude on the remote" "$(rnewest)" && ok "c: the host's command (claude) in a remote tab" || bad "c" "$(rscr "$(rnewest)" | tail -3)"
RC=$(rnewest)
n=0; until [ "$(rfield "$RC" claude_session 2>/dev/null)" = "$SID" ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
[ "$(rfield "$RC" claude_session)" = "$SID" ] && ok "the remote daemon knows the conversation from the remote hooks" || bad "hooks" "$(RJ | head -c 400)"
waitlog "Claude Code reported its conversation (on test-r)" 1 40 && ok "the window here got the remote claude's state through the bridge" || bad "sidebar" "$(grep -E 'remote|Claude' $W/gui.log | tail -4)"
sleep 1
shot r2-e2e-3-remote-claude

# 4. The window started again: the tab set reattaches the remote sessions (decision 20: by itself).
kill $GP; haetty_reap 20 $GP
grep -q "test-r" $W/state/tabs/last.tsv 2>/dev/null || grep -q "test-r" $W/state/tabs/previous.tsv 2>/dev/null
grep -h "test-r" $W/state/tabs/*.tsv | grep -q "$RS" && ok "the tab set keeps the host and the remote session id" || bad "set" "$(cat $W/state/tabs/*.tsv | head -5)"
RN=$(rcount)
start
waitlog "remote test-r: connected" 3 && ok "the window started again connected test-r by itself" || bad "restart" "$(grep remote $W/gui.log | tail -3)"
sleep 1.5
[ "$(rcount)" = "$RN" ] && ok "the remote sessions were reattached, none started anew ($RN)" || bad "reattach" "$RN -> $(rcount)"
grep -q "has no session there any more" $W/gui.log && bad "gone" "a session was started again" || ok "each saved remote session was found"
kill $GP; haetty_reap 20 $GP

# 5. A passphrase question waits on the tab's line; the person's typed answer logs in.
rm -f $W/state/tabs/last.tsv
start --restore-tabs false
host_tab 3 test-p
waitlog "remote test-p: ssh asks a question on the tab's line" 1 40 && ok "the passphrase question waits on the tab's line" || bad "question" "$(grep remote $W/gui.log | tail -3)"
shot r2-e2e-4-passphrase
xdotool type --delay 30 'pass-r2'; key Return
waitlog "remote test-p: connected" 1 60 && ok "the typed answer logged in; the tab of test-p's daemon opened" || bad "login" "$(grep remote $W/gui.log | tail -3)"
grep -q "pass-r2" $W/gui.log $W/state/*.log $W/rstate/*.log 2>/dev/null && bad "logged" "the answer is in a log" || ok "the answer is in no log"
grep -q "Enter passphrase" $W/gui.log && bad "logged" "the question is in the log" || ok "ssh's question is in no log"

# 6. A host without daemon = yes: a plain ssh tab, no bridge.
NA=$(ls $W/in/*.args | wc -l)
host_tab 4 test-n
sleep 2
A=$(tr '\n' ' ' < "$(ls -t $W/in/*.args | head -1)")
echo "$A" | grep -q bridge && bad "bridge" "$A" || ok "test-n (no daemon line): a plain ssh tab, no bridge ($A)"

# 7. Stage R4: the session browser across machines. Each side has its own transcript; the browser shows this
#    machine's rows and the connected host's (its list kept for later); Enter on the host's row continues it there
#    with --resume; a window not connected to the host shows its last list as of the time it came, with no ssh run.
LID=11111111-2222-4333-8444-555555555555 RID=aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee
for side in "home $LID local-only-talk" "rhome $RID remote-only-talk"; do
  set -- $side; mkdir -p $W/$1/.claude/projects/-t
  printf '{"type":"user","cwd":"%s","timestamp":"2026-12-12T10:00:00.000Z","gitBranch":"main","message":{"role":"user","content":"x"}}\n{"type":"ai-title","aiTitle":"%s"}\n' "$W/$1" "$3" > $W/$1/.claude/projects/-t/$2.jsonl
done
key ctrl+shift+o
waitlog "sessions: 1 conversation(s) on test-p" 1 60 && ok "R4: the connected host's list came through its bridge" || bad "host list" "$(grep 'sessions:' $W/gui.log | tail -3)"
grep -q $RID $W/state/conversations-on-test-p.idx 2>/dev/null && ! grep -q $LID $W/state/conversations-on-test-p.idx && ok "R4: test-p's list has the remote transcript only, kept for later" || bad "host idx" "$(ls $W/state)"
sleep 1; grep -q $LID $W/state/conversations.idx && ! grep -q $RID $W/state/conversations.idx && ok "R4: this machine's list has the local transcript only" || bad "local idx" "$(cat $W/state/conversations.idx 2>&1 | head -3)"
shot r4-e2e-1-sessions-hosts
RN=$(rcount) L0=$(lcount)
key slash; typ remote-only; key Return; key Return
n=0; until [ "$(rcount)" -gt "$RN" ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
n=0; until grep -q -- "--resume $RID" $W/rhome/claude.args 2>/dev/null || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
RA=$(tail -1 $W/rhome/claude.args 2>/dev/null)
echo "$RA" | grep -q -- "--resume $RID" && [ "$(lcount)" = "$L0" ] && ok "R4: Enter on the host's row: claude --resume on test-p's daemon, nothing here" || bad "resume" "$RN -> $(rcount), $RA"
shot r4-e2e-2-resumed
kill $GP; haetty_reap 20 $GP
NA=$(ls $W/in/*.args | wc -l)
start --restore-tabs false
key ctrl+shift+o
waitlog "sessions: [0-9]* shown from the last answer, 1 of them from a list not refreshed" 1 40 && ok "R4: a window not connected to test-p shows its last list (as of), the local list first" || bad "as of" "$(grep 'sessions:' $W/gui.log | tail -3)"
grep "shown from the last answer" $W/gui.log | tail -1 | grep -qv "sessions: 0 shown" && ok "R4: the first screen is the last list, not empty" || bad "empty" "$(grep 'shown from' $W/gui.log | tail -1)"
shot r4-e2e-3-as-of
sleep 1; [ "$(ls $W/in/*.args | wc -l)" = "$NA" ] && ok "R4: no ssh was run to list a host" || bad "ssh" "$NA -> $(ls $W/in/*.args | wc -l)"
kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
( export $REMOTE_ENV HOME=$W/rhome; haetty_stop_daemon "$BIN" )
TP=$(cat $W/tick.pid 2>/dev/null); [ -n "$TP" ] && kill "$TP" 2>/dev/null && haetty_reap 5 "$TP"
sleep 0.5; t3=$(cat $W/tick 2>/dev/null); sleep 0.6; [ -n "$TP" ] && [ "$(cat $W/tick 2>/dev/null)" = "$t3" ] && ok "the remote tab's background loop is stopped by its pid" || bad "loop" "$TP"
CH=$(pgrep -P $SP); kill $SP $CH 2>/dev/null; haetty_reap 10 $SP
echo "TOTAL remoterun: $P passed, $F failed"
exit $((F > 0))
