#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP git-remote.sh: no $SSHD"; echo "TOTAL gitremote: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/gitremote; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/bin $W/rbin $W/home $W/rhome/.local/bin $W/rrt $W/rstate $W/rcfg $W/state $W/cfg $W/k $W/in $W/lrepo $W/rrepos $W/launch
chmod 700 $W/rt $W/xrt $W/rrt $W/k
W=$(cd $W && pwd -P)
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE
unset CLAUDE_CONFIG_DIR
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt HAETTY_LOG=debug HAETTY_LOG_FILE=$W/rdaemon.log"
RREPO=qrepo-7f3 RWT=qwt-7f3 RBRANCH=qbranch-7f3
RR=$W/rrepos/$RREPO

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
sshd_up 1 && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL gitremote: $P passed, $F failed"; exit 1; }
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
REAL_GIT=$(command -v git)
printf '#!/bin/sh\nprintf "%%s|%%s\\n" "$(pwd -P)" "$*" >> %s/git.log\nexec %s "$@"\n' "$W" "$REAL_GIT" > $W/rbin/git; chmod +x $W/rbin/git

g() { git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -C "$@"; }
git init -q -b main $W/lrepo; echo l > $W/lrepo/l.txt; g $W/lrepo add .; g $W/lrepo commit -qm "local 1"
git init -q -b main $RR
for i in 1 2 3; do echo "r$i" > $RR/r$i.txt; g $RR add .; g $RR commit -qm "remote $i"; done
g $RR worktree add -q -b $RBRANCH $W/rrepos/$RWT
echo w > $W/rrepos/$RWT/w.txt; g $W/rrepos/$RWT add .; g $W/rrepos/$RWT commit -qm "wt 4"
echo dirty >> $RR/r1.txt; echo new > $RR/new.txt
RHEAD=$(g $RR rev-parse HEAD); RSTAT=$(g $RR status --porcelain=v1)
printf 'git-repos = %s\n' $RR > $W/rcfg/config
printf 'git-repos = %s\nssh-host.test-r.daemon = yes\n' $W/lrepo > $W/cfg/config
echo 'font-family = IBM Plex Mono' >> $W/cfg/config

key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
count() { grep -c -- "$1" $W/gui.log 2>/dev/null; }
waitlog() { local n=0; until [ "$(count "$1")" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key Return; }
gq() { local n; n=$(grep -c "query GetGit:" $W/rdaemon.log 2>/dev/null); echo "${n:-0}"; }
glog() { local n; n=$(grep -c -E -- "$1" $W/git.log 2>/dev/null); echo "${n:-0}"; }
start() {
  setsid $BIN --cols 140 --rows 30 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 30 xdotool search --sync --onlyvisible --pid $GP | head -1); [ -n "$GW" ] || { echo "FAIL window: none within 30 s"; kill $GP; exit 1; }; sleep 2
  for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}

cd $W/launch || exit 2
start --restore-tabs false --start-folder launch
host_tab 1 test-r
waitlog "remote test-r: connected" && ok "a remote tab on a daemon host: the link is up" || bad "connect" "$(grep -E 'remote|hosts' $W/gui.log | tail -4)"
sleep 2
[ "$(count 'git screen:')" = 0 ] && ok "before the screen opens: no git line" || bad "closed" "$(grep 'git screen:' $W/gui.log)"
[ "$(gq)" = 0 ] && ok "before the screen opens: the remote daemon answered no GetGit" || bad "early ask" "$(gq)"

pal "Git repositories"
waitlog "git screen: opened, 1 repositories" && ok "the palette's Git: the local repository" || bad "open" "$(grep 'git screen:' $W/gui.log)"
waitlog "git screen: remote, 1 host(s), 2 repositories" && ok "the connected host is shown with the remote repository and its worktree" || bad "remote rows" "$(grep 'git screen:' $W/gui.log)"
waitlog "git screen: remote read, 0 refused" && ok "the remote reads were all answered (0 refused)" || bad "remote read" "$(grep 'git screen:' $W/gui.log)"
[ "$(gq)" -ge 1 ] && ok "the remote daemon answered GetGit ($(gq))" || bad "no ask" "$(gq)"
waitlog "git screen: log of the selected repository, 1 commit(s)" && ok "the first row is the local repository (its log, 1 commit)" || bad "log local" "$(grep 'git screen: log' $W/gui.log)"
shot g5-e2e-1-host-rows
key Down
waitlog "git screen: log of the selected repository, 3 commit(s)" && ok "Down skips the host header: the remote repository's log, 3 commits" || bad "log remote" "$(grep 'git screen: log' $W/gui.log)"
L=$(count "git screen: log")
key Down
waitlog "git screen: log of the selected repository, 4 commit(s)" && ok "Down: the remote worktree under its repository, 4 commits" || bad "log remote wt" "$(grep 'git screen: log' $W/gui.log)"
key Up; sleep 1
[ "$(count 'git screen: log')" = "$((L+1))" ] && ok "back up: the remote log already read is not read again" || bad "cache" "$(grep 'git screen: log' $W/gui.log | tail -3)"
key Return; key Return
waitlog "git screen: diff, 1 file(s) of 1 changed" && ok "Enter on the newest remote commit: its diff, the one file it changed" || bad "commit diff" "$(grep 'git screen: diff' $W/gui.log)"
shot g5-e2e-2-remote-commit
key Escape; key Escape
key d
waitlog "git screen: diff, 2 file(s) of 2 changed" && ok "d: the remote working-tree diff (the changed file and the untracked one)" || bad "tree diff" "$(grep 'git screen: diff' $W/gui.log)"
shot g5-e2e-3-remote-tree
key Escape
key shift+p
sleep 1
shot g5-e2e-4-read-only-note
[ "$(glog '(^|[ |])push( |$)')" = 0 ] && ok "P on a remote repository: nothing was pushed" || bad "push" "$(grep push $W/git.log)"
[ "$(g $RR rev-parse HEAD)" = "$RHEAD" ] && [ "$(g $RR status --porcelain=v1)" = "$RSTAT" ] && ok "the remote repository is unchanged after the write key" || bad "changed" "$(g $RR status --short)"
[ "$(glog '(^|[ |])fetch( |$)')" = 0 ] && ok "the remote daemon never ran fetch while the screen was read" || bad "fetch by daemon" "$(grep fetch $W/git.log)"

key f
waitlog "git screen: remote fetch in a new tab" && ok "f on a remote repository: a fetch tab opened and the screen closed" || bad "fetch tab" "$(grep 'git screen:' $W/gui.log | tail -3)"
FETCH="^$RR\|fetch --all --prune\$"
n=0; until [ "$(glog "$FETCH")" -ge 1 ] || [ $n -gt 60 ]; do n=$((n+1)); sleep 0.25; done
[ "$(glog "$FETCH")" = 1 ] && ok "the remote tab's shell ran git fetch --all --prune in the repository's folder" || bad "fetch ran" "$(grep -E 'fetch|pull|push' $W/git.log | tr '\n' ' ')"
shot g5-e2e-5-fetch-tab
[ "$(glog '(^|[ |])(pull|push|clone|remote|--upload-pack|--exec)( |$)')" = 0 ] && ok "no pull, push, clone, remote, --upload-pack or --exec ran on the remote" || bad "other git" "$(grep -E 'pull|push|clone|remote|upload|exec' $W/git.log | head -3)"

pal "Git repositories"
waitlog "git screen: remote, 1 host(s), 2 repositories" 2 && waitlog "git screen: remote read, 0 refused" 2 && ok "opened again: the host read again" || bad "reopen" "$(grep 'git screen:' $W/gui.log | tail -4)"
G0=$(gq); RR0=$(count "git screen: remote read"); LD0=$(count "git screen: remote link down")
CH=$(pgrep -P $SP); own_hold -x $CH
own_kill $SP; haetty_reap 10 $SP
own_kill $CH
waitlog "remote test-r: connection lost" && ok "the link dropped: connection lost" || bad "lost" "$(grep remote $W/gui.log | tail -3)"
key r
waitlog "git screen: remote link down, 1 host(s)" $((LD0+1)) && ok "r with the link down: the screen says the link is down" || bad "down line" "$(grep 'git screen:' $W/gui.log | tail -3)"
shot g5-e2e-6-link-down
sleep 2
[ "$(gq)" = "$G0" ] && ok "no GetGit was sent while the link was down ($G0 before and after)" || bad "ask while down" "$G0 -> $(gq)"
sshd_up 2 || bad "sshd again" "$(tail -2 $W/sshd.log)"
waitlog "remote test-r: connected" 2 200 && ok "the link came back by itself" || bad "reconnect" "$(grep remote $W/gui.log | tail -4)"
waitlog "git screen: remote read, 0 refused" $((RR0+1)) 60 && ok "link up again: the host was read once more" || bad "re-read" "$(grep 'git screen:' $W/gui.log | tail -4)"
[ "$(gq)" -gt "$G0" ] && ok "the remote daemon answered GetGit again ($G0 -> $(gq))" || bad "no re-ask" "$(gq)"
shot g5-e2e-7-relinked
CL=$(count "git screen: closed")
key Escape
waitlog "git screen: closed" $((CL+1)) && ok "Esc closes the screen" || bad "close" "$(grep 'git screen:' $W/gui.log | tail -2)"

NAMES="test-r|$RREPO|$RWT|$RBRANCH|lrepo|$W"
grep -F "git screen:" $W/gui.log | grep -qE "$NAMES" && bad "gui log" "$(grep -F 'git screen:' $W/gui.log | grep -E "$NAMES" | head -2)" || ok "the window's git lines name no host, repository, branch or folder"
grep -q -E "$RREPO|$RWT|$RBRANCH" $W/gui.log && bad "gui log names" "$(grep -E "$RREPO|$RWT|$RBRANCH" $W/gui.log | head -2)" || ok "the window's log names no remote repository, worktree or branch"
grep -F "GetGit" $W/rdaemon.log | grep -qE "$NAMES|/" && bad "daemon log" "$(grep -F GetGit $W/rdaemon.log | grep -E "$NAMES|/" | head -2)" || ok "the remote daemon's GetGit lines name no host, repository, branch or folder"
grep -q -E "$RREPO|$RWT|$RBRANCH" $W/rdaemon.log && bad "daemon log names" "$(grep -E "$RREPO|$RWT|$RBRANCH" $W/rdaemon.log | head -2)" || ok "the remote daemon's log names no repository, worktree or branch"

kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
( export ${REMOTE_ENV?} HOME=$W/rhome; haetty_stop_daemon "$BIN" )
CH=$(pgrep -P $SP); own_hold -x $CH; own_kill $SP $CH; haetty_reap 10 $SP
echo "TOTAL gitremote: $P passed, $F failed"
exit $((F > 0))
