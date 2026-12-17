#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
SSHD=/usr/sbin/sshd
[ -x $SSHD ] || { echo "SKIP dispatch.sh: no $SSHD"; echo "TOTAL dispatch: 0 passed, 0 failed"; exit 0; }
W=$HAETTY_RUN/dispatch; haetty_guard $W; rm -rf $W
mkdir -p $W/bin $W/rbin $W/home/projects $W/rhome/.local/bin $W/rhome/projects $W/state $W/cfg $W/k $W/in $W/rt $W/xrt
for h in a b; do mkdir -p $W/rrt-$h $W/rstate-$h $W/rcfg-$h; chmod 700 $W/rrt-$h; done
chmod 700 $W/k $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=warn HOME=$W/home
export HAETTY_SSH_CONFIG=$W/ssh_config PATH=$W/bin:$PATH SHELL=/bin/sh ENV=
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
unset SSH_AUTH_SOCK SSH_AGENT_PID SSH_ASKPASS SSH_ASKPASS_REQUIRE CLAUDE_CONFIG_DIR HAETTY_SESSION_ID
SP=
cleanup() {
  [ -n "$SP" ] && kill -0 "$SP" 2>/dev/null && { kill "$SP"; haetty_reap 10 "$SP"; }
  for h in a b; do
    ( export HAETTY_SOCKET=$W/rrt-$h/d.sock HAETTY_STATE_DIR=$W/rstate-$h HAETTY_CONFIG_DIR=$W/rcfg-$h XDG_RUNTIME_DIR=$W/rrt-$h; haetty_stop_daemon "$BIN" )
  done
  ( export HAETTY_SOCKET=$W/rt/d.sock; haetty_stop_daemon "$BIN" )
}
trap cleanup EXIT
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }

ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
ssh-keygen -q -t ed25519 -N '' -f $W/k/other -C test-other
cp $W/k/user.pub $W/k/authorized_keys
PORT=$(python3 -Ic 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
printf 'cd "$HOME"\n' | tee $W/rhome/.zshenv > $W/rhome/.bashenv
printf 'export PS1="remote\\$ "\n' > $W/rhome/.profile
cat > $W/sshd_config <<EOF
Port $PORT
ListenAddress 127.0.0.1
HostKey $W/k/host
PidFile $W/sshd.pid
AuthorizedKeysFile $W/k/authorized_keys
AcceptEnv HAETTY_FAKE_HOST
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
SetEnv HOME=$W/rhome ZDOTDIR=$W/rhome BASH_ENV=$W/rhome/.bashenv SHELL=/bin/sh ENV=$W/rhome/.profile PATH=$W/rbin:/usr/bin:/bin
EOF
$SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 &
SP=$!
for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
grep -q "Server listening" $W/sshd.log && ok "one isolated sshd on 127.0.0.1:$PORT (pid $SP)" || { bad "sshd" "$(tail -3 $W/sshd.log)"; echo "TOTAL dispatch: $P passed, $F failed"; exit 1; }
printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
cat > $W/ssh_config <<EOF
Host test-a
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
  SetEnv HAETTY_FAKE_HOST=a
Host test-b
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
  SetEnv HAETTY_FAKE_HOST=b
Host test-bad
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/other
  SetEnv HAETTY_FAKE_HOST=b
Host test-n
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
Host *
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  ConnectTimeout 5
  ControlMaster no
  ControlPath none
EOF
REAL_SSH=$(command -v ssh)
printf '#!/bin/sh\nprintf "%%s\\n" "$@" > %s/in/$$.args\nexec %s "$@"\n' "$W" "$REAL_SSH" > $W/bin/ssh; chmod +x $W/bin/ssh
printf '#!/bin/sh\nexit 2\n' > $W/bin/tailscale; chmod +x $W/bin/tailscale
cat > $W/rhome/.local/bin/haetty <<EOF
#!/bin/sh
h=\${HAETTY_FAKE_HOST:-x}
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt-\$h/d.sock HAETTY_STATE_DIR=$W/rstate-\$h HAETTY_CONFIG_DIR=$W/rcfg-\$h XDG_RUNTIME_DIR=$W/rrt-\$h HAETTY_LOG=warn
if [ "\$1 \$2 \$3" = "fleet --json --self" ] && [ -f $W/self-\$h.json ]; then
  echo "\$h" >> $W/asked-\$h
  cat $W/self-\$h.json
  exit 0
fi
exec $BIN "\$@"
EOF
chmod +x $W/rhome/.local/bin/haetty
printf '#!/bin/sh\nexec sleep 600\n' > $W/rbin/claude; chmod +x $W/rbin/claude
for r in home rhome; do
  mkdir -p $W/$r/projects/repo; g="git -C $W/$r/projects/repo -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false"
  $g init -q -b main; echo one > $W/$r/projects/repo/a.txt; $g add .; $g commit -qm one
done

cfg() { printf '%s\n' "$@" > $W/cfg/config; }
canned() { printf '{"self":true,"version":"x","load1":%s,"cpus":%s,"mem_available":%s,"other_running":0,"workers":[%s]}\n' "$2" "$3" "$4" "$5" > $W/self-$1.json; }
asked() { [ -f $W/asked-$1 ] && wc -l < $W/asked-$1 || echo 0; }
GIB=1073741824
RUNNING='{"task":"t1","state":"running","seen":"alive"}'
cd $W/home/projects/repo || exit 1
D() { $BIN task new --title x --dry-run --host "$@" 2>&1; }

cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-b.daemon = yes' 'ssh-host.test-bad.daemon = yes'
canned a 0.4 2 $((8 * GIB)) "$RUNNING,{\"task\":\"t2\",\"state\":\"running\",\"seen\":\"alive\"}"
canned b 1.0 2 $((8 * GIB)) "$RUNNING"
res=$(D any:test-a,test-b); rc=$?
[ $rc = 0 ] && echo "$res" | grep -qF "chose test-b: 1 worker, load 0.5; test-a: 2 workers, load 0.2" && echo "$res" | grep -qF "nothing was started" && ok "fewest running workers wins, whatever the load; the line names both" || bad "workers" "$rc $res"
[ ! -e $W/rstate-a/tasks ] && [ ! -e $W/rstate-b/tasks ] && [ ! -e $W/state/dispatch.json ] && ok "a dry run made no task on either host and wrote no state file" || bad "dry run made" "$(ls $W/rstate-a $W/rstate-b)"

canned a 0.4 2 $((8 * GIB)) "$RUNNING"
canned b 1.0 2 $((8 * GIB)) "$RUNNING"
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-a: 1 worker, load 0.2; test-b: 1 worker, load 0.5" && ok "equal workers: the lower load per CPU wins" || bad "load" "$res"
canned a 0.4 2 $((GIB / 2)) "$RUNNING"
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-b: 1 worker, load 0.5; test-a: 1 worker, memory full" && ok "available memory under 1 GiB counts as full" || bad "mem" "$res"
canned a 0.4 2 $((8 * GIB)) "$RUNNING"
canned b 0.4 2 $((8 * GIB)) "$RUNNING"
res=$(D any:test-b,test-a)
echo "$res" | grep -qF "chose test-a:" && ok "all equal: the name decides, not the order given" || bad "name" "$res"
cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-b.daemon = yes' 'ssh-host.test-b.priority = 3'
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-b:" && ok "ssh-host.NAME.priority: higher first when load and workers are equal" || bad "priority" "$res"
cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-b.daemon = yes' 'ssh-host.test-a.max-workers = 1'
canned b 0.4 2 $((8 * GIB)) ''
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-b: 0 workers, load 0.2; test-a: excluded (max-workers 1 reached)" && ok "max-workers reached: excluded with the number" || bad "max" "$res"
printf '{"self":true,"version":"x","load1":null,"cpus":4,"mem_available":null,"workers":[]}\n' > $W/self-a.json
canned b 3.0 2 $((8 * GIB)) ''
cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-b.daemon = yes'
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-b: 0 workers, load 1.5; test-a: 0 workers, load unknown" && ok "an unknown load (a Windows host) ranks after every known one" || bad "unknown" "$res"

cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-bad.daemon = yes'
canned a 0.4 2 $((8 * GIB)) ''
res=$(D any:test-a,test-bad,test-n)
echo "$res" | grep -qF "chose test-a:" && echo "$res" | grep -q "test-bad: excluded (ssh failed without a question (BatchMode)" && ok "a host whose key is refused is excluded in BatchMode with its reason, the choice goes on" || bad "batch" "$res"
echo "$res" | grep -q "test-n: excluded (.*ssh-host.test-n.daemon = yes" && ok "a host without daemon = yes is excluded with the config line to set" || bad "no daemon" "$res"
if grep -lq -- "test-n" $W/in/*.args; then bad "contacted" "$(grep -l -- test-n $W/in/*.args)"; else ok "no ssh was ever started for the daemon = no host"; fi
B=0
for f in $W/in/*.args; do
  if grep -qx -- "test-bad" $f && grep -qx -- "-oBatchMode=yes" $f && grep -q -- "-oConnectTimeout=" $f; then B=1; fi
done
[ $B = 1 ] && ok "the probe ssh runs with -oBatchMode=yes and a connect timeout" || bad "flags" "$B"
res=$(D any:test-bad,test-n); rc=$?
[ $rc = 1 ] && echo "$res" | grep -q "^haetty dispatch: no host fits; test-bad: excluded (.*); test-n: excluded (" && ok "no fitting host: refused with every reason, exit 1" || bad "none fits" "$rc $res"
res=$($BIN task new --title x --host any:test-bad,test-n 2>&1); rc=$?
[ $rc = 1 ] && [ ! -e $W/rstate-a/tasks ] && [ ! -e $W/rstate-b/tasks ] && ok "without --dry-run nothing starts either, and nothing waits or retries" || bad "refuse" "$rc $res"
res=$($BIN task new --title x --host auto --dry-run 2>&1); rc=$?
[ $rc = 1 ] && echo "$res" | grep -qF "test-a: not a dispatch host" && ok "--host auto with no dispatch = yes host: refused, the daemon hosts named as not dispatch hosts" || bad "auto none" "$rc $res"
cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-a.dispatch = yes' 'ssh-host.test-b.daemon = yes'
canned a 0.4 2 $((8 * GIB)) "$RUNNING"
canned b 0.0 2 $((8 * GIB)) ''
NB=$(asked b)
res=$(D auto)
echo "$res" | grep -qF "chose test-a: 1 worker, load 0.2; test-b: not a dispatch host" && [ "$(asked b)" = "$NB" ] && ok "--host auto: only dispatch = yes hosts are asked; the others are named and never contacted" || bad "auto" "$res"
res=$($BIN task new --title x --host test-a --dry-run 2>&1); rc=$?
[ $rc = 2 ] && ok "--dry-run with one named host is a usage error" || bad "dry one" "$rc $res"

for h in a b; do
  ( export HAETTY_SOCKET=$W/rrt-$h/d.sock HAETTY_STATE_DIR=$W/rstate-$h HAETTY_CONFIG_DIR=$W/rcfg-$h XDG_RUNTIME_DIR=$W/rrt-$h HOME=$W/rhome PATH=$W/rbin:/usr/bin:/bin; setsid $BIN daemon > $W/rdaemon-$h.log 2>&1 < /dev/null & )
done
for h in a b; do
  for _ in $(seq 100); do [ -S $W/rrt-$h/d.sock ] && break; sleep 0.1; done
done
cfg 'ssh-host.test-a.daemon = yes' 'ssh-host.test-b.daemon = yes'
canned a 0.1 2 $((8 * GIB)) ''
canned b 0.9 2 $((8 * GIB)) ''
res=$(HAETTY_SESSION_ID=s-test $BIN task new --title "pick one" --repo "$W/rhome/projects/repo" --host any:test-a,test-b 2> $W/err.txt); rc=$?
echo "$res" | grep -q "^t1 on task/t1-pick-one in $W/rhome/projects/repo-tasks/t1-pick-one: session" && [ $rc = 0 ] && ok "the task starts on the chosen host with the remote's own answer on standard output" || bad "start" "$rc $res"
grep -qF "chose test-a: 0 workers, load 0.1; test-b: 0 workers, load 0.5" $W/err.txt && ok "the line with the choice came before the start, on standard error" || bad "stderr" "$(cat $W/err.txt)"
[ -f $W/rstate-a/tasks/t1.task ] && [ ! -e $W/rstate-b/tasks ] && ok "the record is on test-a only" || bad "where" "$(ls $W/rstate-a $W/rstate-b)"
python3 -Ic "import json; d=json.load(open('$W/state/dispatch.json')); assert d['hosts']['test-a']['pending'][0]['task']=='t1'; assert d['choices'][0]['session']=='s-test' and d['choices'][0]['text'].startswith('chose test-a: 0 workers'), d" && ok "the state file keeps the start and the Log line for the tab s-test" || bad "state file" "$(cat $W/state/dispatch.json)"

SILENT='{"task":"t1","state":"no_report","seen":"silent"}'
canned a 0.1 2 $((8 * GIB)) "$SILENT"
canned b 0.5 2 $((8 * GIB)) "$RUNNING,{\"task\":\"t2\",\"state\":\"running\",\"seen\":\"alive\"}"
SUM=$(cksum < $W/state/dispatch.json)
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-a:" && ok "before 10 minutes a worker without a sign marks nothing" || bad "early" "$res"
python3 -Ic "
import json,time
p='$W/state/dispatch.json'; d=json.load(open(p))
for e in d['hosts']['test-a']['pending']: e['at']=int(time.time()*1000)-11*60*1000
json.dump(d,open(p,'w'))"
SUM=$(cksum < $W/state/dispatch.json)
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-b:" && echo "$res" | grep -qF "test-a: excluded (not now (a worker did not start: t1))" && [ "$SUM" = "$(cksum < $W/state/dispatch.json)" ] && ok "a dry run judges in memory and writes nothing" || bad "dry judge" "$res"
res=$($BIN task new --title two --repo "$W/rhome/projects/repo" --host any:test-a,test-b 2>&1); rc=$?
[ $rc = 0 ] && [ -f $W/rstate-b/tasks/t1.task ] && ok "a real choice after 10 minutes without a sign starts on test-b" || bad "real choice" "$rc $res"
python3 -Ic "import json; d=json.load(open('$W/state/dispatch.json')); assert d['hosts']['test-a']['mark']['task']=='t1', d" && ok "the mark was written by that real choice" || bad "mark file" "$(cat $W/state/dispatch.json)"
N1=$(asked a)
res=$(D any:test-a,test-b)
[ "$(asked a)" = "$N1" ] && echo "$res" | grep -qF "not now (a worker did not start: t1)" && ok "a marked host is not contacted again" || bad "marked contacted" "$N1 $(asked a) $res"
canned a 0.1 2 $((8 * GIB)) '{"task":"t1","state":"running"}'
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "not now" && ok "a later report does not lift the mark by itself" || bad "lifted" "$res"
HL=$($BIN hosts 2>&1)
echo "$HL" | grep -qF "test-a" && echo "$HL" | grep -qF "not now (a worker did not start: t1)" && ok "haetty hosts shows the mark" || bad "hosts list" "$HL"
res=$($BIN hosts --dispatch-again test-a 2>&1)
[ "$res" = "test-a: dispatch is on again; the mark is gone" ] && ok "haetty hosts --dispatch-again lifts it" || bad "lift" "$res"
res=$(D any:test-a,test-b)
echo "$res" | grep -qF "chose test-a:" && ok "after the person lifted it, test-a is contacted and chosen again" || bad "again" "$res"

rm -f $W/self-a.json
res=$(D any:test-a)
echo "$res" | grep -Eq "^chose test-a: [0-9]+ workers?, load " && ok "the built binary's own fleet --json --self answered on the remote side" || bad "real self" "$res"
echo "TOTAL dispatch: $P passed, $F failed"
exit $((F > 0))
