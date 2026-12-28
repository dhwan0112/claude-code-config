#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
SSHD=/usr/sbin/sshd
skip() { echo "SKIP remote-start-refused.sh: $1"; echo "TOTAL remotestart: 0 passed, 0 failed"; exit 0; }
[ -x $SSHD ] || skip "no $SSHD"
command -v unshare > /dev/null || skip "no unshare"
W=$HAETTY_RUN/remotestart; haetty_guard $W; rm -rf $W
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
end() { echo "TOTAL remotestart: $P passed, $F failed"; exit $((F > 0)); }
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt HAETTY_LOG=debug HAETTY_LOG_FILE=$W/rdaemon.log"
RREPO=qrepo-5c1
RR=$W/rrepos/$RREPO
HOSTSH=$(readlink -f /bin/sh)
sh_id() { printf '%s %s %s' "$(stat -c '%i %a' "$HOSTSH")" "$(sha256sum < "$HOSTSH" | cut -d' ' -f1)" "$([ -x /bin/sh ] && echo x)"; }
SH0=$(sh_id)

printf '#!/usr/bin/bash\nexec /usr/bin/bash "$@"\n' > $W/rsh
refusing() { chmod 644 $W/rsh; }
starting() { chmod 755 $W/rsh; }
refusing
wrap() {
  printf '#!/bin/sh\nexec unshare -rm --propagation private /bin/sh -c '\''mount --bind "$0" /bin/sh || exit 97; exec unshare -U --map-user=%s --map-group=%s -- "$@"'\'' %s %s "$@"\n' \
    "$(id -u)" "$(id -g)" "$W/rsh" "$1" > "$2"
  chmod 755 "$2"
}
wrap "$BIN" $W/rhome/.local/bin/haetty
printf '#!/usr/bin/bash\n[ ! -x /bin/sh ] && [ "$(id -u)" = %s ] && [ "$(readlink -f /bin/sh)" = %s ]\n' "$(id -u)" "$HOSTSH" > $W/probe-in; chmod 755 $W/probe-in
wrap $W/probe-in $W/probe
V=$($W/rhome/.local/bin/haetty --version 2>&1) || skip "the wrapper's user and mount namespace is not allowed here: $(printf '%s' "$V" | tail -1)"
ok "the remote wrapper runs haetty in its own namespace ($V)"
$W/probe && ok "inside the wrapper's namespace /bin/sh is not executable and the uid is the real one" || bad "namespace" "/bin/sh still executable inside, or the uid differs"
[ "$(sh_id)" = "$SH0" ] && ok "outside the namespace /bin/sh is unchanged after the probe ($SH0)" || bad "host /bin/sh" "$SH0 -> $(sh_id)"

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
cp $W/k/user.pub $W/k/authorized_keys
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
$SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
grep -q "Server listening" $W/sshd.log && ok "isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; end; }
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
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale

g() { git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -C "$@"; }
git init -q -b main $W/lrepo; echo l > $W/lrepo/l.txt; g $W/lrepo add .; g $W/lrepo commit -qm "local 1"
git init -q -b main $RR
for i in 1 2 3; do echo "r$i" > $RR/r$i.txt; g $RR add .; g $RR commit -qm "remote $i"; done
printf 'git-repos = %s\n' $RR > $W/rcfg/config
cat > $W/cfg/config <<EOT
git-repos = $W/lrepo
ssh-host.test-r.daemon = yes
font-family = IBM Plex Mono
window-padding-x = 0
window-padding-y = 0
window-padding-balance = false
EOT

key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
count() { local n; n=$(grep -c -E -- "$1" $W/gui.log 2>/dev/null); echo "${n:-0}"; }
waitlog() { local n=0; until [ "$(count "$1")" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt ${3:-80} ] && return 1; sleep 0.25; done; }
host_tab() { pal "SSH: connect"; waitlog "hosts: .* rows" "$1"; key slash; typ "$2"; key Return; key Return; }
pat() { cp $W/f.ppm $W/snap.ppm 2>/dev/null; python3 -I "$E2E/cell-pattern.py" $W/snap.ppm "$CW" "$CH" "$@"; }
shown() { local n=0; until pat "$@" > $W/pat.txt; do n=$((n+1)); [ $n -gt ${TRIES:-32} ] && return 1; sleep 0.25; done; }
gone() { local n=0; while pat "$@" > $W/pat.txt; do n=$((n+1)); [ $n -gt ${TRIES:-32} ] && return 1; sleep 0.25; done; }
start() {
  setsid $BIN --cols 140 --rows 30 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 30 xdotool search --sync --onlyvisible --pid $GP | head -1); [ -n "$GW" ] || { echo "FAIL window: none within 30 s"; kill $GP; exit 1; }; sleep 2
  for _ in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2>/dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
}
REFUSED='remote test-r: tab [0-9]+: cannot start'
SESSION='remote test-r: tab [0-9]+ = session'

cd $W/launch || exit 2
start --restore-tabs false --start-folder launch
M=$(grep -o 'cell_w: [0-9]*, cell_h: [0-9]*' $W/gui.log | tail -1)
CW=$(echo "$M" | sed 's/cell_w: \([0-9]*\),.*/\1/'); CH=$(echo "$M" | sed 's/.*cell_h: //')
G=; [ -n "$CW" ] && shown && G=$(cat $W/pat.txt)
case "$G" in grid\ *) ok "padding 0: the frame is a whole $G of ${CW}x${CH} px cells" ;; *) bad "cells" "metrics [$M], frame [$G]"; kill $GP; end ;; esac

host_tab 1 test-r
waitlog "remote test-r: connected" && ok "a host tab on test-r: the link is up" || bad "connect" "$(grep -E 'remote|hosts' $W/gui.log | tail -4)"
waitlog "$REFUSED" && ok "the remote daemon refused the tab's start: the window logged it with its reason" || bad "refusal" "$(grep -E 'remote test-r' $W/gui.log | tail -4)"
L=$(grep -E -m1 -- "$REFUSED" $W/gui.log)
TA=$(echo "$L" | sed -E 's/.*remote test-r: tab ([0-9]+): .*/\1/')
WHY=$(echo "$L" | sed -E 's/.*remote test-r: tab [0-9]+: //')
HINT="test-r: $WHY · Enter to retry"
echo "INFO refused tab $TA, expected line: $HINT"
python3 -I "$E2E/cell-pattern.py" --differ "$HINT" "test-r: connecting" "not sent: test-r is not connected" "connection lost · Enter to reconnect" "" > $W/differ.txt \
  && ok "the expected line's cell pattern differs from, and neither holds nor is held by, every other line this place shows here ($(cat $W/differ.txt))" \
  || bad "patterns" "$(cat $W/differ.txt)"
shown "=$HINT" && ok "the bottom line's cell pattern matches \"test-r: <why> · Enter to retry\" ($(cat $W/pat.txt))" || bad "refused line" "$(cat $W/pat.txt)"
shot rs-1-refused
pat "=test-r: connecting" > $W/pat.txt; grep -q '^missing:' $W/pat.txt && ok "no cell pattern of \"test-r: connecting\" in the frame" || bad "connecting" "$(cat $W/pat.txt)"
sleep 3
[ "$(count "$REFUSED")" = 1 ] && [ "$(count 'tried again')" = 0 ] && ok "in 3 s nothing tried the start again by itself (1 refusal, no retry)" || bad "retry by itself" "$(count "$REFUSED") refusals, $(count 'tried again') retries"

typ xy; key space; key Escape; key ctrl+Return; sleep 1
[ "$(count 'tried again')" = 0 ] && [ "$(count "$REFUSED")" = 1 ] && ok "x, y, space, Escape and ctrl+Return in the refused tab start nothing" || bad "other keys" "$(grep -E 'tried again|cannot start' $W/gui.log | tail -3)"
[ "$(count 'remote test-r: a key was not sent')" = 0 ] && ok "they are dropped without the not-connected note" || bad "note" "$(grep 'not sent' $W/gui.log | tail -2)"
[ "$(count "$SESSION")" = 0 ] && shown "=$HINT" && ok "no tab or session appeared, and the line's cell pattern is unchanged" || bad "after keys" "$(count "$SESSION") sessions; $(cat $W/pat.txt)"

starting
host_tab 2 test-r
waitlog "$SESSION" && ok "with the cause removed, a second tab on test-r starts ($(grep -E -o -- "$SESSION" $W/gui.log | head -1))" || bad "second tab" "$(grep -E 'remote test-r' $W/gui.log | tail -4)"
TB=$(grep -E -o -- "$SESSION" $W/gui.log | head -1 | sed -E 's/.*tab ([0-9]+) .*/\1/')
[ "$(count "$REFUSED")" = 1 ] && [ "$(count "remote test-r: tab $TA = session")" = 0 ] && [ "$TB" != "$TA" ] && ok "the second tab's start left the refused tab $TA alone" || bad "left alone" "$(grep -E 'remote test-r: tab' $W/gui.log | tail -4)"
key alt+$TA
shown "=$HINT" && ok "back on tab $TA (alt+$TA): its line's cell pattern still matches the refused line" || bad "back" "$(cat $W/pat.txt)"
key Return
waitlog "remote test-r: the tab's start is tried again \(Enter\)" && ok "Enter tries the start again (once)" || bad "enter" "$(grep -E 'remote test-r' $W/gui.log | tail -3)"
waitlog "remote test-r: tab $TA = session" && ok "now that the cause is gone, tab $TA starts" || bad "started" "$(grep -E 'remote test-r' $W/gui.log | tail -3)"
gone "=$HINT" && ok "the refused line's cell pattern is gone from the frame" || bad "line stays" "$(cat $W/pat.txt)"
shot rs-2-started
sleep 2
typ "echo r\$((6*7)) > $W/typed"; key Return
n=0; until [ -s $W/typed ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
[ "$(cat $W/typed 2>/dev/null)" = r42 ] && ok "a command typed in tab $TA ran as typed: the keys dropped while it was refused never reached its shell" || bad "typed" "[$(cat $W/typed 2>/dev/null)]"

refusing
pal "Git repositories"
waitlog "git screen: remote, 1 host\(s\), 1 repositories" && waitlog "git screen: remote read, 0 refused" && ok "with the cause back, the Git screen lists the host's repository (its reads need no /bin/sh)" || bad "git screen" "$(grep 'git screen:' $W/gui.log | tail -4)"
key Down
waitlog "git screen: log of the selected repository, 3 commit\(s\)" && ok "Down: the remote repository is selected (its log, 3 commits)" || bad "select" "$(grep 'git screen: log' $W/gui.log | tail -2)"
NOTE="test-r: $WHY"
for kw in f:fetch p:pull t:tab; do
  k=${kw%%:*} word=${kw#*:}
  R0=$(count "remote test-r: cannot start"); S0=$(count "$SESSION"); C0=$(count "git screen: closed")
  key $k
  if waitlog "remote test-r: cannot start" $((R0+1)) 40; then
    sleep 0.5
    [ "$(count "git screen: remote $word in a new tab")" = 0 ] && [ "$(count "$SESSION")" = "$S0" ] && [ "$(count "git screen: closed")" = "$C0" ] \
      && ok "$k ($word): refused, the screen stays and no tab was made" || bad "$k" "$(grep -E 'git screen:|= session' $W/gui.log | tail -3)"
    shown "^${NOTE:0:48}" && ok "$k: a line's cell pattern on the screen matches \"test-r: cannot start …\" (the note line)" || bad "$k note" "$(cat $W/pat.txt)"
  else
    bad "$k refused" "$(grep -E 'remote test-r|git screen:' $W/gui.log | tail -3)"
  fi
done
shot rs-3-git-note
starting
S0=$(count "$SESSION")
key f
waitlog "git screen: remote fetch in a new tab" && waitlog "$SESSION" $((S0+1)) && ok "positive control: with the cause removed, f opens the fetch tab" || bad "control" "$(grep -E 'git screen:|= session' $W/gui.log | tail -3)"
shot rs-4-fetch-tab

grep -q -E "$RREPO" $W/gui.log && bad "gui log names" "$(grep -E "$RREPO" $W/gui.log | head -2)" || ok "the window's log names no remote repository"

DP=$( (export ${REMOTE_ENV?} HOME=$W/rhome; HAETTY_LOG=warn "$BIN" status --json 2>/dev/null) | sed -n 's/.*"daemon_pid":\([0-9][0-9]*\).*/\1/p')
KIDS=$( [ -n "$DP" ] && pgrep -P "$DP")
[ -n "$DP" ] && ok "the remote daemon is pid $DP with $(echo $KIDS | wc -w) tab process(es)" || bad "remote daemon" "no pid from status"
kill $GP; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
( export ${REMOTE_ENV?} HOME=$W/rhome; haetty_stop_daemon "$BIN" )
CH2=$(pgrep -P $SP); kill $SP $CH2 2>/dev/null; haetty_reap 10 $SP
left() { for p in $DP $KIDS; do kill -0 "$p" 2>/dev/null && echo "$p"; done; pgrep -f -- "$W/"; }
n=0; while [ -n "$(left)" ] && [ $n -le 40 ]; do n=$((n+1)); sleep 0.25; done
[ -z "$(left)" ] && ok "no process of the remote side is left (its daemon, its tab processes, nothing naming the run folder)" || bad "leftover" "$(for p in $(left); do ps -o pid=,comm= -p "$p"; done | head -3)"
[ "$(sh_id)" = "$SH0" ] && ok "after the run, outside the namespace /bin/sh is still executable and the same file (inode, mode and sha256 as before)" || bad "host /bin/sh" "$SH0 -> $(sh_id)"
end
