#!/usr/bin/env bash
# Stage R6 (design/14 §14.9): key -> frame latency and bytes per second through `haetty bridge`. Not part of run-all.sh
# (a measurement, like measure.sh). Release build, dev instance only, everything under $HAETTY_RUN, HOME and
# CLAUDE_CONFIG_DIR isolated; no real machine and no real claude (the "claude" tab runs a fake script that redraws a
# status line once per second). Waits and stops are by PID.
#   latency (examples/latency.rs --socket, 300 keys): (a) straight to the daemon's socket; (b) through a relay
#   (scripts/e2e/bridge-relay.py) that starts `haetty bridge` for each connection; (b') the same with `ssh` to an
#   isolated sshd (127.0.0.1, own keys, the remote is a second dev instance) in front of the bridge; (c) (b) with a delay
#   of D ms added by the relay in each direction (a round trip gains 2D), D = DELAYS (default "10 20 40 80").
#   bytes (examples/attach.rs, a window's way of reading frames), daemon -> client at the relay: a firehose (`yes`), a
#   colour firehose (a loop of `cat` of SGR text), an idle shell, an idle fake claude; plus what `gzip -1`, `zstd -1`
#   and `zstd -3` make of each captured stream (ratio, CPU seconds per MB when the stream is at least 1 MB) and what
#   zlib level 1 makes of each relay chunk alone.
#   bridge-measure.sh [RUNS]     RUNS passes (default 1), medians over the passes at the end.
#   QUIET_LOAD (default 2): before each pass wait, in `sleep 60` steps (at most QUIET_TRIES, default 10), for the
#   1-minute load average below it; the load at each pass is recorded.
. "$(dirname "$0")/lib.sh"
haetty_claude_isolated
RUNS=${1:-1}
DELAYS=${DELAYS:-"10 20 40 80"}
QUIET_LOAD=${QUIET_LOAD:-2}
QUIET_TRIES=${QUIET_TRIES:-10}
cd "$REPO" || exit 2
. "$HOME/.cargo/env" 2>/dev/null
T=${CARGO_TARGET_DIR:-$REPO/target}
PATH=$HOME/opt/zig/0.15.2:$PATH
cargo build -q --release -p haetty-gui 2>&1 | tail -3
cargo build -q --release -p haetty-daemon --example latency --example attach 2>&1 | tail -3
LAT=$T/release/examples/latency ATT=$T/release/examples/attach
for x in "$BIN" "$LAT" "$ATT"; do [ -x "$x" ] || { echo "bridge-measure: no $x" >&2; exit 3; }; done
SSHD=/usr/sbin/sshd
W=$HAETTY_RUN/bridgemeasure; haetty_guard $W; rm -rf $W
mkdir -p $W/rt $W/xrt $W/rrt $W/home $W/rhome/.local/bin $W/rbin $W/k $W/cap $W/fake
chmod 700 $W/rt $W/xrt $W/rrt $W/k
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg
export XDG_RUNTIME_DIR=$W/xrt HOME=$W/home HAETTY_LOG=warn
unset SSH_AUTH_SOCK SSH_AGENT_PID
RES=$W/results.tsv; : > $RES
REMOTE_ENV="HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rrt/d.sock HAETTY_STATE_DIR=$W/rstate HAETTY_CONFIG_DIR=$W/rcfg XDG_RUNTIME_DIR=$W/rrt"
echo "== build: $($BIN --version), release; $(uname -sr); $(nproc) threads; $(hostname)"
echo "== relay $(python3 -V), zstd $(zstd --version | head -1 | cut -c1-40), $(gzip --version | head -1)"

cat > $W/fake/fake-claude.sh <<'EOF'
#!/usr/bin/env bash
printf '\033[2J\033[H\033[38;5;173m✻\033[0m Welcome to Claude Code (a FAKE script for byte counts)\n\n'
printf '\033[38;5;244m╭──────────────────────────────────────────────────────────────────────╮\033[0m\n'
printf '\033[38;5;244m│\033[0m > Try "how does this repository work?"                                  \033[38;5;244m│\033[0m\n'
printf '\033[38;5;244m╰──────────────────────────────────────────────────────────────────────╯\033[0m\n'
spin=(⠋ ⠙ ⠹ ⠸ ⠼ ⠴ ⠦ ⠧ ⠇ ⠏)
i=0
while :; do
  printf '\0337\033[33;3H\033[38;5;173m%s\033[0m \033[2K\033[38;5;244mIdle (%ds)\033[0m' "${spin[i % 10]}" "$i"
  printf '\033[35;3H\033[2K\033[38;5;244m? for shortcuts            claude-fake · context 12%% · %s\033[0m\0338' "$(date +%H:%M:%S)"
  i=$((i + 1))
  sleep 1
done
EOF
python3 -Ic "import sys; sys.stdout.buffer.write(b''.join(b'\x1b[38;2;%d;%d;%dm%d line of coloured build output\x1b[0m\n' % (i % 256, i * 7 % 256, i * 13 % 256, i) for i in range(20000)))" > $W/fake/sgr.txt

HAVE_SSH=0
if [ -x $SSHD ]; then
  ssh-keygen -q -t ed25519 -N '' -f $W/k/host -C test-host
  ssh-keygen -q -t ed25519 -N '' -f $W/k/user -C test-user
  cp $W/k/user.pub $W/k/authorized_keys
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
  $SSHD -D -e -f $W/sshd_config >> $W/sshd.log 2>&1 & SP=$!
  for _ in $(seq 50); do grep -q "Server listening" $W/sshd.log && break; sleep 0.1; done
  printf '[127.0.0.1]:%s %s\n' "$PORT" "$(cut -d' ' -f1,2 $W/k/host.pub)" > $W/known_hosts
  cat > $W/ssh_config <<EOF
Host test-r
  HostName 127.0.0.1
  Port $PORT
  IdentityFile $W/k/user
  IdentitiesOnly yes
  UserKnownHostsFile $W/known_hosts
  GlobalKnownHostsFile /dev/null
  StrictHostKeyChecking yes
  BatchMode yes
  ControlMaster no
  ControlPath none
EOF
  kill -0 $SP 2>/dev/null && grep -q "Server listening" $W/sshd.log && HAVE_SSH=1
fi
echo "== isolated sshd: $([ $HAVE_SSH = 1 ] && echo "127.0.0.1:$PORT (pid $SP)" || echo none)"

DP=
daemon_start() {
  $BIN daemon > /dev/null 2>&1 & DP=$!
  for _ in $(seq 50); do [ -S $W/rt/d.sock ] && break; sleep 0.1; done
  [ -S $W/rt/d.sock ] || { echo "bridge-measure: the dev daemon did not start" >&2; kill $DP; exit 1; }
}
daemon_stop() { [ -n "$DP" ] && kill $DP 2>/dev/null; haetty_reap 10 $DP; DP=; rm -f $W/rt/d.sock; }

RP=
relay_start() {
  local sock=$1 delay=$2; shift 2
  rm -f $sock
  python3 -I $E2E/bridge-relay.py --listen $sock --delay-ms $delay "$@" & RP=$!
  for _ in $(seq 50); do [ -S $sock ] && return 0; sleep 0.1; done
  return 1
}
relay_stop() { [ -n "$RP" ] && kill $RP 2>/dev/null; haetty_reap 5 $RP; RP=; }
rec() { printf '%s\t%s\t%s\n' "$RUN" "$1" "$2" >> $RES; }
lat() {
  local name=$1 sock=$2 out
  out=$($LAT 300 --socket $sock 2>&1 | tail -1)
  echo "  $name: ${out#*keys: }"
  [[ $out =~ median\ ([0-9.]+)\ ms,\ p95\ ([0-9.]+)\ ms,\ max\ ([0-9.]+)\ ms ]] || { echo "  no result: $out"; return; }
  rec lat.$name.median ${BASH_REMATCH[1]}; rec lat.$name.p95 ${BASH_REMATCH[2]}; rec lat.$name.max ${BASH_REMATCH[3]}
}
bytes() {
  local name=$1 secs=$2; shift 2
  local cap=$W/cap/$name.$RUN stats=$W/cap/$name.$RUN.stats
  rm -f $cap $cap.chunks $stats
  relay_start $W/rt/b-$name.sock 0 --capture $cap --stats $stats -- $BIN bridge || { echo "  relay failed"; return; }
  $ATT --socket $W/rt/b-$name.sock --secs $secs -- "$@" > /dev/null
  for _ in $(seq 100); do [ -s $stats ] && break; sleep 0.1; done
  relay_stop
  python3 -I $E2E/bridge-bytes.py $name $RUN $cap $stats >> $RES
}

for RUN in $(seq 1 $RUNS); do
  n=0
  while [ "$(cut -d' ' -f1 /proc/loadavg | cut -d. -f1)" -ge "$QUIET_LOAD" ] && [ $n -lt $QUIET_TRIES ]; do n=$((n+1)); sleep 60; done
  daemon_start
  L0=$(cut -d' ' -f1-3 /proc/loadavg)
  echo "== pass $RUN of $RUNS, load $L0 (waited $n x 60 s for it below $QUIET_LOAD)"
  rec load.start $(cut -d' ' -f1 /proc/loadavg)
  echo "== key -> frame, 120x36, 300 keys (cat in a session; relay = bridge-relay.py)"
  $LAT 100 --socket $W/rt/d.sock > /dev/null 2>&1
  lat a.direct $W/rt/d.sock
  relay_start $W/rt/b.sock 0 -- $BIN bridge && lat b.bridge $W/rt/b.sock; relay_stop
  if [ $HAVE_SSH = 1 ]; then
    relay_start $W/rt/bs.sock 0 -- /usr/bin/ssh -T -F $W/ssh_config test-r $W/rhome/.local/bin/haetty bridge && lat b2.ssh-bridge $W/rt/bs.sock; relay_stop
  fi
  for d in $DELAYS; do
    relay_start $W/rt/b$d.sock $d -- $BIN bridge && lat c.delay$d $W/rt/b$d.sock; relay_stop
  done
  echo "== bytes per second, daemon -> client through the bridge, 120x36, one attached client"
  bytes firehose 10 yes "firehose line with some text in it"
  bytes firehose-sgr 10 sh -c "while :; do cat $W/fake/sgr.txt; done"
  bytes idle-shell 30 bash --norc --noprofile -i
  bytes idle-fake-claude 30 bash $W/fake/fake-claude.sh
  daemon_stop
  rec load.end $(cut -d' ' -f1 /proc/loadavg)
  echo "== load at the end: $(cut -d' ' -f1-3 /proc/loadavg)"
done

if [ $HAVE_SSH = 1 ]; then
  ( export $REMOTE_ENV HOME=$W/rhome; haetty_stop_daemon "$BIN" )
  CH=$(pgrep -P $SP); kill $SP $CH 2>/dev/null; haetty_reap 10 $SP
fi
echo "== summary (median of $RUNS pass(es); min-max in brackets)"
python3 -I $E2E/bridge-summary.py $RES
[ -n "${RESULTS_OUT:-}" ] && cp $RES "$RESULTS_OUT" && echo "results copied to $RESULTS_OUT"
