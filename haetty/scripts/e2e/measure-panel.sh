#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
haetty_claude_isolated
IDLE=0
if [ "${1:-}" = idle ]; then IDLE=${2:-60}; set --; fi
KEYS=${1:-300}
DELAY=${2:-60}
ROUNDS=${3:-1}
W=$HAETTY_RUN/measurepanel; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
_t=${CARGO_TARGET_DIR:-$REPO/target}
PIC=${HAETTY_PICTURE:-$_t/release/examples/picture}
LAT=${HAETTY_LATENCY:-$_t/release/examples/latency}
[ -x "$PIC" ] || { echo "measure-panel.sh: no $PIC (cargo build --release -p haetty-testkit --example picture)" >&2; exit 3; }
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt HOME=$W/home
ticks() { awk '{print $14+$15}' /proc/$1/stat; }
rss() { awk '/^VmRSS/{print $2}' /proc/$1/status; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.7; }
waitfor() { for _i in $(seq 1 60); do grep -q "$1" "$2" 2> /dev/null && return 0; sleep 0.2; done; return 1; }
hash_of() { python3 -I -c 'import hashlib,sys; print(hashlib.sha256("".join("%d:%s\n" % (len(w), w) for w in sys.argv[1:]).encode()).hexdigest())' "$@"; }
HASH=$(hash_of "$PIC" 30 30 8)
TEXT=$(python3 -I -c 'import sys; w="the slow brown fox jumps over the lazy dog "; sys.stdout.write((w * 8)[:int(sys.argv[1])])' "$KEYS")
waitload() {
  [ -n "${HAETTY_MEASURE_LOAD:-}" ] || return 0
  for _i in $(seq 1 ${HAETTY_MEASURE_WAIT:-120}); do
    awk -v max=$HAETTY_MEASURE_LOAD '{exit !($1 < max)}' /proc/loadavg && return 0
    sleep 5
  done
  echo "load stayed above $HAETTY_MEASURE_LOAD for ${HAETTY_MEASURE_WAIT:-120} x 5 s: measuring anyway"
}
RES=$W/results.tsv
: > $RES

one() {
  local name=$1 panel=$2 fold=$3 log=$W/$1.log
  rm -rf $W/state; mkdir -p $W/state
  printf 'restore-tabs = false\nsidebar-panel = %s\n' "$panel" > $W/cfg/config
  if [ "$panel" = on ]; then
    printf 'panel-view.video.kind = program\npanel-view.video.command = %s 30 30 8\npanel-view.video.fps = 30\n' "$PIC" >> $W/cfg/config
    printf 'sidebar-panel-view = video\nsidebar-panel-fold = %s\nsidebar-panel-confirmed = %s\n' "$fold" "$HASH" > $W/state/ui
  fi
  waitload
  echo "== run $name: load $(cut -d' ' -f1-3 /proc/loadavg), panel $panel, fold $fold"
  HAETTY_LOG=trace HAETTY_LOG_FILE=$log setsid $BIN --cols 160 --rows 40 --restore-tabs false --start-folder launch python3 $PROBE echo-input > /dev/null 2>&1 < /dev/null & local P=$!
  local WW; WW=$(timeout 10 xdotool search --sync --onlyvisible --pid $P | head -1); sleep 3
  xdotool windowfocus --sync $WW 2> /dev/null; sleep 0.5
  local started; started=$(grep -c "panel program started" $log)
  sleep 5
  local from; from=$(wc -l < $log)
  local g0; g0=$(ticks $P)
  xdotool type --delay $DELAY "$TEXT"
  sleep 1
  local g1; g1=$(ticks $P)
  local mem; mem=$(rss $P)
  local lat=""
  [ -x "$LAT" ] && lat=$(HAETTY_LOG=warn "$LAT" 300 2>&1 | tail -2 | tr '\n' ' ')
  key ctrl+shift+w; key ctrl+shift+w
  haetty_reap 20 $P
  haetty_stop_daemon "$BIN"; sleep 0.6
  local snaps; snaps=$(sed -n 's/.*panel program: \([0-9][0-9]*\) snapshots taken.*/\1/p' $log | tail -1)
  python3 -I - "$log" "$from" "$name" "$((g1 - g0))" "${snaps:-0}" "$mem" "$started" "$lat" >> $RES <<'PY'
import re, sys
log, frm, name, ticks, snaps, rss, started, lat = sys.argv[1:9]
lines = open(log, errors="replace").read().splitlines()[int(frm):]
text = "\n".join(lines)
draw = sorted(int(m.group(1)) for m in re.finditer(r"frame drawn in (\d+) us \(full false\)", text))
ktp = sorted(int(m.group(1)) for m in re.finditer(r"key to present (\d+) us", text))
patched = text.count(" us (patched)")
comp = sorted(int(m.group(1)) for m in re.finditer(r"panel event handled in (\d+) us", text))
def q(v, p):
    return v[min(len(v) - 1, len(v) * p // 100)] / 1000 if v else float("nan")
daemon = re.search(r"p95 ([0-9.]+) ?ms", lat)
with open(log + ".split", "w") as out:
    for part in ("wake", "refresh", "recompose", "draw", "rest"):
        v = sorted(int(m.group(1)) for m in re.finditer(r"key split: .*?%s (\d+) us" % part, text))
        print("%s key split %s: %d keys, median %.2f ms, p95 %.2f ms, max %.2f ms" % (name, part, len(v), q(v, 50), q(v, 95), q(v, 100)), file=out)
print("\t".join(str(x) for x in [
    name, len(draw), "%.2f" % q(draw, 50), "%.2f" % q(draw, 95), len(ktp), "%.2f" % q(ktp, 50), "%.2f" % q(ktp, 95),
    "%.2f" % (ktp[-1] / 1000 if ktp else float("nan")), ticks, snaps, rss, started, daemon.group(1) if daemon else lat.strip() or "n/a",
    "%d/%d" % (patched, len(comp)), "%.2f" % q(comp, 50), "%.2f" % q(comp, 95), "%.2f" % (comp[-1] / 1000 if comp else float("nan")),
]))
PY
}

dpid() { HAETTY_LOG=warn $BIN status --json | python3 -Ic 'import json,sys; print(json.load(sys.stdin)["daemon_pid"])'; }
switches() { cat /proc/$1/task/*/status 2> /dev/null | awk '/^voluntary_ctxt_switches/{n += $2} END{print n + 0}'; }
turns() { sed -n 's/.*loop turns: timer \([0-9]*\), event \([0-9]*\), in \([0-9]*\) ms.*/\1 \2 \3/p' $1 | tail -1; }
idle() {
  local kind=$1 sidebar=$2 panel=$3 fold=$4 log=$W/idle-$1.log
  rm -rf $W/state; mkdir -p $W/state
  printf 'restore-tabs = false\nsidebar = %s\nsidebar-panel = %s\n' "$sidebar" "$panel" > $W/cfg/config
  [ "$panel" = off ] || printf 'sidebar-panel-view = workflow\nsidebar-panel-fold = %s\n' "$fold" > $W/state/ui
  waitload
  HAETTY_LOG=trace HAETTY_LOG_FILE=$log setsid $BIN --cols 160 --rows 40 --restore-tabs false --start-folder launch python3 $PROBE echo-input > /dev/null 2>&1 < /dev/null & local G=$!
  sleep 20
  local D; D=$(dpid)
  local t0 t1 s0 s1 d0 d1 c0 c1 e0 e1
  t0=$(turns $log); s0=$(switches $G); d0=$(switches $D); c0=$(ticks $G); e0=$(ticks $D)
  sleep $IDLE
  t1=$(turns $log); s1=$(switches $G); d1=$(switches $D); c1=$(ticks $G); e1=$(ticks $D)
  echo "idle $kind, $IDLE s: voluntary switches GUI $((s1 - s0)), daemon $((d1 - d0)); ticks GUI $((c1 - c0)), daemon $((e1 - e0)); loop turns (timer event ms) from ${t0:-none} to ${t1:-none}"
  kill $G 2> /dev/null; haetty_reap 20 $G; haetty_stop_daemon "$BIN"; sleep 0.6
}
if [ "$IDLE" -gt 0 ]; then
  idle hidden hide off open
  idle sidebar auto off open
  idle panel auto on open
  idle folded auto on folded
  exit 0
fi

for round in $(seq 1 $ROUNDS); do
  one baseline.$round off open
  one panel30.$round on open
  one folded.$round on folded
done

P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
echo
printf '%s\n' "run	draw n	draw median ms	draw p95 ms	key n	key median ms	key p95 ms	key max ms	GUI ticks	panel snapshots	GUI RSS kB	program starts	daemon latency p95 ms	panel events patched/all	event median ms	event p95 ms	event max ms"
cat $RES
cat $W/*.log.split
python3 -I - $RES $ROUNDS <<'PY' > $W/verdict.txt
import statistics, sys
rows = {r.split("\t")[0]: r.rstrip("\n").split("\t") for r in open(sys.argv[1]) if r.strip()}
fl = lambda r, i: float(r[i])
rounds = range(1, int(sys.argv[2]) + 1)
get = lambda kind, i: [fl(rows["%s.%d" % (kind, n)], i) for n in rounds]
med = statistics.median
for n in rounds:
    b, p, f = rows["baseline.%d" % n], rows["panel30.%d" % n], rows["folded.%d" % n]
    print("info round %d: key-to-present p95 %.2f ms panel, %.2f ms baseline, %.2f ms folded; max %.2f, %.2f, %.2f; ticks %d, %d, %d" % (n, fl(p, 6), fl(b, 6), fl(f, 6), fl(p, 7), fl(b, 7), fl(f, 7), fl(p, 8), fl(b, 8), fl(f, 8)))
bp, pp = med(get("baseline", 6)), med(get("panel30", 6))
print("ok" if pp <= bp + 1.0 else "bad", "key-to-present p95, median of %d rounds: %.2f ms with the panel at 30 fps, %.2f ms baseline (at most +1.00)" % (len(rounds), pp, bp))
bm, pm = max(get("baseline", 7)), max(get("panel30", 7))
lim = max(16.0, bm)
print("ok" if pm <= lim else "bad", "key-to-present worst sample of %d rounds: %.2f ms with the panel, %.2f ms baseline (limit %.2f ms)" % (len(rounds), pm, bm, lim))
bt, ft = med(get("baseline", 8)), med(get("folded", 8))
noise = max(10.0, 0.1 * bt)
print("ok" if abs(ft - bt) <= noise else "bad", "folded CPU, median of %d rounds: %d ticks, baseline %d ticks, noise %.0f" % (len(rounds), ft, bt, noise))
fs = sum(get("folded", 9)) + sum(get("folded", 11))
print("ok" if fs == 0 else "bad", "folded: %d panel snapshots and program starts in %d rounds" % (fs, len(rounds)))
print("ok" if min(get("panel30", 9)) > 0 and sum(get("baseline", 9)) == 0 else "bad", "panel snapshots: %s with the panel at 30 fps, none in the baseline" % ", ".join("%d" % v for v in get("panel30", 9)))
PY
while read -r v rest; do case $v in info) echo "$rest" ;; ok) ok "$rest" ;; *) bad "pass rule" "$rest" ;; esac; done < $W/verdict.txt
echo "TOTAL measure-panel.sh: $P passed, $F failed"
[ $F = 0 ]
