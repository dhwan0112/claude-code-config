#!/usr/bin/env bash
# Inside xvfb.sh: work sent to another machine (stage R7, design/14 §14.10). The same isolated sshd as remote.sh
# (127.0.0.1, its own keys, HAETTY_SSH_CONFIG) whose logins are a second haetty instance ("the remote": its own
# socket, state, config and HOME under the run folder) with a fake `claude`, never the real one. Checks: refusals made
# before anything runs (a host without `daemon = yes`, another version, no repository, no commit: nothing is made and
# the line names what is missing with the fetch command); `task new --host` makes the worktree and record on the
# remote and none here, a title with quotes and substitutions arrives as one word; the local sidebar's Workers has the
# remote's workers (the log names the state each time it changes) and keeps them while the host is unreachable; a
# drop (sshd's connections killed by PID) during the work: the fake keeps writing, `wait worker --host` reconnects and
# returns the state; a timeout is 124; `handoff --host` keeps the summary in the remote's handoffs folder; a Program
# paste (`ssh HOST haetty send`) to a remote worker that asks a permission question is held, 0 bytes delivered.
# Writes only in $HAETTY_RUN.
# usage: remote-task.sh [PNG-DIR]
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP remote-task.sh: no $SSHD"; echo "TOTAL remotetask: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/remotetask; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/rbin $W/home/projects $W/rhome/.local/bin $W/rhome/projects $W/rhome/go $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in $W/claude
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
sshd_up() {
  $SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
  for _ in $(seq 50); do [ "$(grep -c "Server listening" $W/sshd.log)" -ge "$1" ] && return 0; sleep 0.1; done; return 1
}
sshd_up 1 && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL remotetask: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOF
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
  ConnectTimeout 5
  ControlMaster no
  ControlPath none
EOF
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale
cat > $W/rbin/claude <<EOF
#!/bin/sh
t=\$(basename "\$PWD"); t=\${t%%-*}
h() { printf '%s' "\$2" | $RH hook \$1 > /dev/null 2>&1; }
echo "\$t \$\$ \$PWD" >> $W/rhome/fake.log
h SessionStart "{\"session_id\":\"cc-\$t\",\"source\":\"startup\"}"
h UserPromptSubmit "{\"session_id\":\"cc-\$t\"}"
echo "fake worker \$t"
while [ ! -e $W/rhome/go/\$t ]; do date +%s%N > $W/rhome/tick-\$t; sleep 0.2; done
if [ "\$(cat $W/rhome/go/\$t)" = ask ]; then
  h PermissionRequest "{\"session_id\":\"cc-\$t\",\"tool_name\":\"Bash\"}"
  stty raw -echo
  exec cat >> $W/rhome/got-\$t
fi
h Stop "{\"session_id\":\"cc-\$t\",\"last_assistant_message\":\"STATUS: verified\nEVIDENCE: fake\"}"
exec sleep 600
EOF
chmod +x $W/rbin/claude
for r in home rhome; do
  mkdir -p $W/$r/projects/repo; g="git -C $W/$r/projects/repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
  $g init -q -b main; echo one > $W/$r/projects/repo/a.txt; $g add .; $g commit -qm one
done
printf 'ssh-host.test-r.daemon = yes\n' > $W/cfg/config
printf '# Fix the parser\n\nHandle CRLF; cargo test passes.\n' > $W/brief.md
printf '# Continue the parser\n\nWhat is left: the CRLF case.\n' > $W/sum.md
PWN="$W/pwned"

rbin() { env $REMOTE_ENV HOME=$W/rhome HAETTY_LOG=warn $BIN "$@"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
waitlog() { local n=0; until [ "$(grep -c "$1" $W/gui.log 2>/dev/null)" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key Return; }
cd $W/home/projects/repo
T() { HAETTY_LOG=warn $BIN task new "$@" 2>&1; }

# 1. Refusals before anything runs: no daemon line, no repository, no commit, another version.
NA=$(ls $W/in/*.args 2>/dev/null | wc -l)
out=$(T --host test-n --title x)
echo "$out" | grep -q "ssh-host.test-n.daemon = yes" && [ "$(ls $W/in/*.args 2>/dev/null | wc -l)" = "$NA" ] && ok "a host without daemon = yes: refused, no ssh run" || bad "no daemon line" "$out"
out=$(T --host test-r --title x --repo '~/projects/none')
echo "$out" | grep -q "test-r: ~/projects/none is not a git repository there; nothing was made" && echo "$out" | grep -qF "ssh test-r 'git -C ~/projects/none fetch origin'" && ok "no repository: the path and the fetch command named" || bad "no repo" "$out"
out=$(T --host test-r --title x --base nosuchbranch)
echo "$out" | grep -q "test-r: ~/projects/repo has no commit nosuchbranch; nothing was made" && echo "$out" | grep -qF "ssh test-r 'git -C ~/projects/repo fetch origin'" && ok "no commit: the commit and the fetch command named (default repo ~/projects/repo)" || bad "no commit" "$out"
[ ! -e $W/rhome/projects/repo-tasks ] && [ ! -e $W/home/projects/repo-tasks ] && [ ! -e $W/rstate/tasks ] && [ ! -e $W/state/tasks ] && ok "nothing was made, here or there" || bad "made" "$(ls $W/rhome/projects $W/rstate)"
mv $RH $RH.real
printf '#!/bin/sh\n[ "$1" = --version ] && { echo "haetty 0.0.1 (commit abcdef0, built x, instance dev)"; exit 0; }\nexec %s "$@"\n' "$BIN" > $RH; chmod +x $RH
out=$(T --host test-r --title x)
HERE=$($BIN --version | sed -n 's/^haetty \([^ ]*\) (commit \([^,]*\),.*/\1 (commit \2)/p')
echo "$out" | grep -qF "test-r: remote haetty 0.0.1 (commit abcdef0), here $HERE · haetty remote install test-r" && ok "another version: both numbers and the install hint" || bad "version" "$out"
out=$(HAETTY_LOG=warn $BIN wait worker t1 --host test-r --until verified --timeout 5 2>&1); rc=$?
[ $rc = 1 ] && echo "$out" | grep -qF "test-r: remote haetty 0.0.1 (commit abcdef0), here $HERE · haetty remote install test-r" && ok "wait worker --host: another version is refused the same way, exit 1" || bad "wait version" "$rc $out"
out=$(HAETTY_LOG=warn $BIN handoff --host test-r --summary $W/sum.md --to new-tab 2>&1); rc=$?
[ $rc = 1 ] && echo "$out" | grep -qF "test-r: remote haetty 0.0.1 (commit abcdef0), here $HERE · haetty remote install test-r" && [ ! -e $W/rstate/handoffs ] && ok "handoff --host: another version is refused the same way, nothing kept there" || bad "handoff version" "$rc $out"
rm $RH; mv $RH.real $RH
out=$(T --host test-r --title x --brief)
echo "$out" | grep -q "needs a value" && ok "--host with a bad command line: usage before anything" || bad "usage" "$out"

# 2. A local window with a tab of the remote daemon (the bridge starts it and the tab keeps it running).
setsid $BIN --cols 150 --rows 30 --restore-tabs false sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
host_tab 1 test-r
waitlog "remote test-r: connected" && ok "a tab of test-r's daemon: the bridge is up" || bad "bridge" "$(grep remote $W/gui.log | tail -3)"
key alt+1

# 3. task new --host: the remote makes the worktree and record; the title is one word; the brief came on stdin.
TITLE="it's; touch $PWN \$(touch ${PWN}2) \`touch ${PWN}3\`"
out=$(HAETTY_LOG=warn $BIN task new --host test-r --title "$TITLE" --brief $W/brief.md --model haiku --json 2>&1); rc=$?
echo "$out" | python3 -Ic "import json,sys; d=json.load(sys.stdin); assert d['id']=='t1' and d['branch'].startswith('task/t1-') and d['worktree'].startswith('$W/rhome/projects/repo-tasks/t1-'), d" && [ $rc = 0 ] && ok "task new --host --json: the remote's own answer, exit 0 (t1)" || bad "task new" "$rc $out"
WT=$(echo "$out" | python3 -Ic "import json,sys; print(json.load(sys.stdin)['worktree'])")
[ "$(git -C "$WT" branch --show-current 2>/dev/null)" != "" ] && [ -f $W/rstate/tasks/t1.task ] && ok "the worktree and the record are in the remote run folder" || bad "remote made" "$(ls $W/rhome/projects $W/rstate)"
[ ! -e $W/state/tasks/t1.task ] && [ ! -e $W/home/projects/repo-tasks ] && ok "no worktree and no record here" || bad "local made" "$(ls $W/state $W/home/projects)"
[ ! -e $PWN ] && [ ! -e ${PWN}2 ] && [ ! -e ${PWN}3 ] && grep -qF "title=it's; touch $PWN" $W/rstate/tasks/t1.task && ok "a title with ' ; \$() and backticks arrived as one word, nothing ran" || bad "injection" "$(ls $W | grep pwned) $(grep title= $W/rstate/tasks/t1.task)"
grep -qF "Handle CRLF" $W/rstate/tasks/t1.briefing.md 2>/dev/null && ok "the brief came on standard input (its text is in the remote's briefing)" || bad "brief" "$(ls $W/rstate/tasks)"
A=$(cat $(ls -t $W/in/*.args | head -3) | tr '\n' ' ')
echo "$A" | grep -q "CRLF" && bad "brief in argv" "$A" || ok "the brief is not on any ssh command line"
echo "$A" | grep -qE -- '(^| )-(A|L|R|D|o)( |$)' && bad "forwarding" "$A" || ok "no forwarding and no ssh option of haetty's own"
n=0; until grep -q "^t1 " $W/rhome/fake.log 2>/dev/null || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
grep -q "^t1 [0-9]* $WT\$" $W/rhome/fake.log && ok "the fake claude on the remote runs in the worktree" || bad "fake" "$(cat $W/rhome/fake.log 2>&1)"

# 4. Workers: the local sidebar has the remote worker; the report (STATUS) reaches it.
waitlog "remote test-r: worker t1 is running" 1 60 && ok "the local window reads t1 on test-r as running" || bad "running" "$(grep 'remote test-r' $W/gui.log | tail -4)"
echo verified > $W/rhome/go/t1
waitlog "remote test-r: worker t1 is verified" 1 60 && ok "the fake's report (STATUS: verified) reached the local Workers" || bad "report" "$(grep 'remote test-r' $W/gui.log | tail -4) $(rbin workers)"
shot r7-e2e-1-workers-host
out=$(HAETTY_LOG=warn $BIN wait worker t1 --host test-r --until verified --timeout 20 2>&1); rc=$?
[ $rc = 0 ] && echo "$out" | grep -q "^t1 is verified after" && ok "wait worker --host: the remote's line and exit 0" || bad "wait host" "$rc $out"
out=$(HAETTY_LOG=warn $BIN wait worker t1 --host test-r --until blocked --timeout 3 2>&1); rc=$?
[ $rc = 124 ] && echo "$out" | grep -q "timed out after [0-9]* s: worker t1 is blocked" && ok "wait worker --host: 124 on timeout" || bad "wait timeout" "$rc $out"
out=$(HAETTY_LOG=warn $BIN wait worker t9 --host test-r --timeout 3 2>&1); rc=$?
[ $rc = 1 ] && echo "$out" | grep -q "no task t9" && ok "wait worker --host: an unknown task is exit 1, the remote's line" || bad "wait unknown" "$rc $out"

# 5. A drop during the work: the fake keeps writing, the wait reconnects, the report is there after.
out=$(T --host test-r --title "second")
echo "$out" | grep -q "^t2 on task/t2-second in $W/rhome/projects/repo-tasks/t2-second: session" && ok "task new --host (text output): t2" || bad "t2" "$out"
waitlog "remote test-r: worker t2 is running" 1 60 || bad "t2 running" "$(grep 'remote test-r' $W/gui.log | tail -3)"
HAETTY_LOG=warn $BIN wait worker t2 --host test-r --until verified --timeout 60 > $W/wait2.out 2>&1 & WP=$!
sleep 1.5
CH=$(pgrep -P $SP); kill $SP; haetty_reap 10 $SP
[ -n "$CH" ] && kill $CH
waitlog "remote test-r: connection lost" && ok "the drop is seen (connection lost)" || bad "lost" "$(grep remote $W/gui.log | tail -3)"
waitlog "worker(s) keep their last state (host unreachable)" 1 20 && ok "the local Workers keep the last known state, host unreachable" || bad "unreachable" "$(grep remote $W/gui.log | tail -3)"
shot r7-e2e-2-unreachable
t1=$(cat $W/rhome/tick-t2); sleep 1; t2=$(cat $W/rhome/tick-t2)
[ "$t1" != "$t2" ] && ok "the fake worker keeps writing during the drop" || bad "fake stopped" "$t1 $t2"
echo verified > $W/rhome/go/t2; sleep 1
kill -0 $WP 2>/dev/null && ok "the wait did not report a state it did not read (still waiting)" || bad "early" "$(cat $W/wait2.out)"
sshd_up 2 || bad "sshd again" "$(tail -2 $W/sshd.log)"
haetty_reap 60 $WP; rc=$?
[ $rc = 0 ] && grep -q "^t2 is verified after" $W/wait2.out && ok "after the reconnect the wait read the report: t2 is verified" || bad "wait after drop" "$rc $(cat $W/wait2.out)"
waitlog "remote test-r: worker t2 is verified" 1 120 && ok "the local Workers have the report after the reconnect" || bad "t2 verified" "$(grep 'remote test-r' $W/gui.log | tail -4)"

# 6. handoff --host: the summary stays on the remote as <state>/handoffs/<task>.md.
out=$(HAETTY_LOG=warn $BIN handoff --host test-r --summary $W/sum.md --to new-tab 2>&1); rc=$?
HT=$(echo "$out" | sed -n 's/^\(t[0-9]*\): session.*/\1/p')
[ $rc = 0 ] && [ -n "$HT" ] && [ -f $W/rstate/handoffs/$HT.md ] && grep -q "Continue the parser" $W/rstate/handoffs/$HT.md && ok "handoff --host: the summary is the remote's handoffs/$HT.md" || bad "handoff" "$rc $out $(ls $W/rstate/handoffs 2>&1)"
[ ! -e $W/state/handoffs ] && ok "handoff --host: nothing in this machine's handoffs folder" || bad "local handoff" "$(ls $W/state/handoffs)"
out=$(HAETTY_LOG=warn $BIN handoff --host test-r --summary $W/sum.md --to new-window 2>&1)
echo "$out" | grep -q "new-window is for this machine" && ok "handoff --host --to new-window is refused" || bad "new-window" "$out"

# 7. A Program paste to a remote worker that asks: held, 0 bytes delivered.
out=$(T --host test-r --title "asks")
AT=$(echo "$out" | sed -n 's/^\(t[0-9]*\) on .*/\1/p')
echo ask > $W/rhome/go/$AT
n=0; until rbin workers | grep -q "^$AT .*asks" || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
rbin workers | grep -q "^$AT .*asks" && ok "the remote worker $AT asks a permission question" || bad "asks" "$(rbin workers)"
ssh -F $W/ssh_config test-r "\$HOME/.local/bin/haetty send $AT 'y'" > $W/send.out 2>&1
sleep 3
[ ! -s $W/rhome/got-$AT ] && ok "a Program paste to the asking worker through ssh HOST haetty send: 0 bytes delivered" || bad "delivered" "$(od -c $W/rhome/got-$AT | head -2)"
rbin send --list | grep -qi queued && ok "the message waits in the remote's queue (queued)" || bad "queue" "$(rbin send --list) $(cat $W/send.out)"
[ ! -s $W/rhome/got-$AT ] && rbin workers | grep -q "^$AT .*asks" && ok "the worker still asks: nothing answered it" || bad "answered" "$(rbin workers)"

kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
( export $REMOTE_ENV HOME=$W/rhome; haetty_stop_daemon "$BIN" )
CH=$(pgrep -P $SP); kill $SP $CH 2>/dev/null; haetty_reap 10 $SP
echo "TOTAL remotetask: $P passed, $F failed"
exit $((F > 0))
