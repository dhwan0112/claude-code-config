#!/usr/bin/env bash
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-/tmp/haetty-test}
command -v cygpath >/dev/null 2>&1 && HAETTY_TEST_TMP=$(cygpath -u "$HAETTY_TEST_TMP")
unset HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_SOCKET
. "$(dirname "$0")/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
B=$HAETTY_RUN/base; haetty_guard $B; mkdir -p $B
sleep 300 & LIVE=$!
dead=$(sh -c 'echo $$'); while [ -d /proc/$dead ] || [ $((dead % 4)) = 0 ] || kill -0 $dead 2>/dev/null; do dead=$((dead + 7919)); done
ago() {
  local h=$1; shift
  if [ "$(uname -s)" = Darwin ]; then touch -t "$(date -v-"${h}"H +%Y%m%d%H%M)" "$@"; else touch -d "$h hours ago" "$@"; fi
}
mkdir -p $B/haetty-run.old $B/haetty-run.fresh $B/haetty-run.busy $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1 $B/haetty-test-$dead-2
echo $LIVE > $B/haetty-run.busy/.owner; echo $dead > $B/haetty-run.old/.owner
mkdir $B/haetty-run.old/ro && chmod a-w $B/haetty-run.old/ro
ago 30 $B/haetty-run.old $B/haetty-run.busy
ago 2 $B/haetty-test-$dead-1 $B/haetty-test-$LIVE-1
haetty_sweep $B 2>$HAETTY_RUN/sweep.err; rc=$?
left=$(cd $B && command ls | sed "s/-$dead-/-DEAD-/; s/-$LIVE-/-LIVE-/" | sort | paste -sd' ' -)
want="haetty-run.busy haetty-run.fresh haetty-test-DEAD-2 haetty-test-LIVE-1" removed=2
what="an old kept run (a read-only folder inside) and an ended test process's folder go; a live owner's and fresh ones stay"
if [ "$(uname -s)" != Linux ] && [ "$(uname -s)" != Darwin ]; then
  want="haetty-run.busy haetty-run.fresh haetty-test-DEAD-1 haetty-test-DEAD-2 haetty-test-LIVE-1" removed=1
  what="an old kept run (a read-only folder inside) goes; a live owner's, fresh ones and test processes' folders of 2 hours stay"
fi
[ $rc = 0 ] && [ "$left" = "$want" ] && ok "sweep: $what" || bad "sweep" "rc $rc, left: $left"
grep -q "removed $removed old test folder" $HAETTY_RUN/sweep.err && ok "sweep says how many it removed" || bad "sweep message" "$(cat $HAETTY_RUN/sweep.err)"
case "$OSTYPE" in msys*|cygwin*)
  touch -d '30 hours ago' $B/haetty-test-$dead-1; haetty_sweep $B 2>/dev/null
  [ ! -e $B/haetty-test-$dead-1 ] && ok "off Linux a test process's folder goes after 24 hours" || bad "test folder of 30 hours" "still there"
  O=$HAETTY_RUN/owners; WIN=$(cat /proc/$LIVE/winpid)
  owned() { mkdir -p "$O/haetty-run.$1"; printf "$2" > "$O/haetty-run.$1/.owner"; touch -d '30 hours ago' "$O/haetty-run.$1"; }
  owners() {
    rm -rf "$O"; mkdir -p "$O"
    owned windows "$WIN\n"; owned powershell "$WIN\r\n"; owned bash "$LIVE\n"; owned self "$(cat $HAETTY_RUN/.owner)\n"; owned ended "$dead\n"
    mkdir "$O/haetty-run.nobody"; touch -d '30 hours ago' "$O/haetty-run.nobody"
  }
  stay() { (cd "$O" && /usr/bin/ls | sed 's/^haetty-run\.//' | paste -sd' '); }
  [ "$(cat $HAETTY_RUN/.owner)" = "$(cat /proc/$$/winpid)" ] && ok "the owner file holds the Windows number" || bad "owner file" "$(cat $HAETTY_RUN/.owner), want $(cat /proc/$$/winpid)"
  owners; haetty_sweep $O 2>$HAETTY_RUN/owners.err; left=$(stay)
  [ "$left" = "bash powershell self windows" ] && ok "sweep: a live owner's folder stays, by its Windows number or Git Bash's; an ended owner's and one without an owner go" || bad "sweep by owner" "left: $left"
  T=$HAETTY_RUN/few; mkdir -p $T/without $T/fails $T/silent $T/others
  for t in find cat rm chmod du cut uname awk grep ls; do for s in $T/*/; do printf '#!/usr/bin/bash\nexec /usr/bin/%s "$@"\n' $t > "$s$t"; done; done
  printf '#!/usr/bin/bash\nexit 1\n' > $T/fails/ps; printf '#!/usr/bin/bash\nexit 0\n' > $T/silent/ps
  printf '#!/usr/bin/bash\necho "PID PPID PGID WINPID"\necho "1 1 1 4"\n' > $T/others/ps; chmod +x $T/*/*
  for s in without fails silent others; do
    owners; PATH=$T/$s haetty_sweep $O 2>$HAETTY_RUN/asked.err; left=$(stay)
    [ "$left" = "bash ended powershell self windows" ] && grep -q 'could not be asked' $HAETTY_RUN/asked.err \
      && ok "sweep: no owner's folder goes when Windows cannot be asked (ps: $s)" || bad "sweep, ps $s" "left: $left; $(cat $HAETTY_RUN/asked.err)"
  done
  for shell in pwsh powershell.exe; do
    command -v $shell >/dev/null 2>&1 || { echo "SKIP $shell is not here"; continue; }
    owners; $shell -NoProfile -ExecutionPolicy Bypass -Command ". '$(cygpath -w "$(dirname "$0")/test-guard.ps1")'; Invoke-HaettySweep '$(cygpath -w $O)'" > $HAETTY_RUN/$shell.out 2>&1; left=$(stay)
    case " $left " in *" ended "*|*" nobody "*) bad "$shell sweep" "left: $left; $(head -3 $HAETTY_RUN/$shell.out)" ;;
      *" powershell self "*) ok "$shell: the sweep of test-guard.ps1 leaves a live Git Bash run alone" ;; *) bad "$shell sweep" "left: $left" ;; esac
  done ;;
esac
if [ "$(uname -s)" = Darwin ]; then
  N=$HAETTY_RUN/no-ps; mkdir -p $N/bin $N/base/haetty-run.ended $N/base/haetty-run.nobody $N/base/haetty-test-$dead-1
  printf '#!/bin/sh\nexit 1\n' > $N/bin/ps; chmod +x $N/bin/ps; echo $dead > $N/base/haetty-run.ended/.owner
  ago 30 $N/base/haetty-*
  PATH=$N/bin:$PATH haetty_sweep $N/base 2>/dev/null; left=$(cd $N/base && command ls | paste -sd' ' -)
  [ "$left" = "haetty-run.ended haetty-test-$dead-1" ] && ok "sweep: no owner's folder goes when ps cannot be asked" || bad "sweep without ps" "left: $left"
  haetty_sweep $N/base 2>/dev/null; left=$(command ls $N/base)
  [ -z "$left" ] && ok "sweep: the same folders go once ps answers" || bad "sweep with ps again" "left: $left"
fi
head -c 2000000 /dev/zero > $B/haetty-run.fresh/big
HAETTY_TEST_TMP_MAX_MB=1 haetty_sweep $B 2>$HAETTY_RUN/full.err; rc=$?
[ $rc = 1 ] && grep -q 'limit 1 MB' $HAETTY_RUN/full.err && ok "a base over HAETTY_TEST_TMP_MAX_MB refuses the start" || bad "limit" "rc $rc $(cat $HAETTY_RUN/full.err)"
L=$HAETTY_RUN/links; mkdir -p $L/sub; head -c 1500000 /dev/zero > $L/one
ln $L/one $L/two; ln $L/one $L/sub/three; ln $L/one $L/sub/four
HAETTY_TEST_TMP_MAX_MB=3 haetty_sweep $L 2>$HAETTY_RUN/links.err; rc=$?
[ $rc = 0 ] && ok "a file with several hard links counts once (1.5 MB under a 3 MB limit)" || bad "hard links" "rc $rc $(cat $HAETTY_RUN/links.err)"
head -c 1500000 /dev/zero > $L/sub/copy
HAETTY_TEST_TMP_MAX_MB=3 haetty_sweep $L 2>$HAETTY_RUN/copy.err; rc=$?
[ $rc = 1 ] && grep -q 'limit 3 MB' $HAETTY_RUN/copy.err && ok "a copy of the same bytes counts again (3 MB at the 3 MB limit)" || bad "copy" "rc $rc $(cat $HAETTY_RUN/copy.err)"
t0=$(date +%s); haetty_reap 1 $LIVE 2>$HAETTY_RUN/reap.err; rc=$?; el=$(( $(date +%s) - t0 ))
[ $rc = 137 ] && [ $el -le 3 ] && ok "reap: a process past its limit is killed (${el} s, exit $rc)" || bad "reap limit" "rc $rc after $el s"
(exit 5) & Q=$!; sleep 0.3; haetty_reap 5 $Q; rc=$?
[ $rc = 5 ] && ok "reap: an ended process's exit code" || bad "reap code" "$rc"
Z=$B/tools; mkdir -p $Z; printf '#!/bin/sh\necho fake-claude\n' > $Z/claude; printf '#!/bin/sh\necho zig-ok\n' > $Z/zig; chmod +x $Z/claude $Z/zig
out=$( (HAETTY_RUN=$HAETTY_RUN/other; mkdir -p $HAETTY_RUN; PATH=$Z:/usr/bin:/bin; haetty_guard_claude; echo "claude=$(command -v claude || echo none) zig=$(zig)") 2>&1)
[ "$out" = "claude=none zig=zig-ok" ] && ok "guard_claude: the folder holding a claude is dropped, its zig stays reachable" || bad "zig" "$out"
W=$HAETTY_RUN/world; mkdir -p $W/home $W/public $W/drive/Users
world() { HAETTY_REAL_HOME=$W/home HAETTY_REAL_XDG_CONFIG_HOME='' HAETTY_REAL_XDG_DATA_HOME='' HAETTY_REAL_XDG_STATE_HOME='' HAETTY_REAL_APPDATA=$W/roaming HAETTY_REAL_LOCALAPPDATA='' HAETTY_REAL_USERPROFILE='' HAETTY_REAL_WINHOME='' SYSTEMDRIVE=$D PUBLIC=$U "$@"; }
D=$W/drive U=$W/public M=$W
if command -v cygpath >/dev/null 2>&1; then D=$(cygpath -m $W/drive); U=$(cygpath -w $W/public); M=$(cygpath -m $W); fi
judge() { (world haetty_guard_base HAETTY_TEST_TMP "$1" && echo taken) 2>&1; }
refused() { (mkdir() { echo "NOT REFUSED"; return 1; }; start "$1"); }
start() { (unset HAETTY_RUN; HAETTY_TEST_TMP=$1; world haetty_guard_init HAETTY_TEST_TMP && echo started) 2>&1; }
judged() {
  local out rc; out=$(judge "$1"); rc=$?
  [ $rc = 3 ] && grep -qF "$2" <<< "$out" && ok "judged: ${1//\\//} ($2)" || bad "judged: $1, want $2" "rc $rc $out"
}
judged "" "is unset or empty"; judged relative/dir "is not an absolute path"
judged $W/home "the real"; judged $W/home/tests "the real"; judged $W/home/.claude/x "the real"; judged $W/roaming/x "the real"
if command -v cygpath >/dev/null 2>&1; then
  for b in "$D/Users/someone-else" "$W/public/tests" "${U^^}\\tests"; do judged "$b" "Windows Search"; done
  for p in '//?/' '//./'; do judged "$p$M/home/tests" "the real"; judged "$p$D/Users/someone-else" "Windows Search"; done
  for b in "$W/home/made" "$W/public/made" "$D/Users/made"; do
    out=$(refused "$b"); rc=$?
    [ $rc = 3 ] && ! grep -q "NOT REFUSED" <<< "$out" && [ ! -e "$b" ] && ok "a refused base is not made: $b" || bad "refused base $b" "rc $rc $out"
  done
else
  out=$(start "$D/Users/t"); rc=$?
  [ $rc = 0 ] && [ "$out" = started ] && ok "off Windows no folder counts as indexed" || bad "indexed off Windows" "rc $rc $out"
fi
out=$(start "$HAETTY_RUN/elsewhere"); rc=$?
[ $rc = 0 ] && [ "$out" = started ] && ok "a base elsewhere is taken" || bad "a base elsewhere" "rc $rc $out"
strict() { local base=$1; shift; world env -u HAETTY_RUN HAETTY_TEST_TMP="$base" bash -c 'set -e; . "$0"; "$@"; echo went on' "$(dirname "$0")/test-guard.sh" "$@" 2>&1; }
out=$(strict "$HAETTY_RUN/strict" haetty_guard_init HAETTY_TEST_TMP); rc=$?
[ $rc = 0 ] && [ "$out" = "went on" ] && ok "under set -e a script goes on after the guard took its base" || bad "set -e, start" "rc $rc $out"
N=$HAETTY_RUN/strict-sweep; mkdir -p $N/haetty-run.nobody; ago 30 $N/haetty-run.nobody
out=$(strict $N haetty_sweep $N); rc=$?
[ $rc = 0 ] && [[ "$out" == *"went on" ]] && [ ! -e $N/haetty-run.nobody ] && ok "under set -e the sweep passes a folder without an owner" || bad "set -e, sweep" "rc $rc $out"
no=0; not=
for b in "" relative/dir $W/home $W/home/tests $W/roaming/x "$D/Users/someone-else" "$W/public/tests"; do
  case "$b" in "$D"/*|"$W/public/"*) command -v cygpath >/dev/null 2>&1 || continue ;; esac
  out=$(strict "$b" haetty_guard_init HAETTY_TEST_TMP); rc=$?
  [ $rc = 3 ] && grep -q refusing <<< "$out" && no=$((no+1)) || not="$not [$b: rc $rc $out]"
done
[ -z "$not" ] && ok "under set -e each of $no bases to refuse is refused with exit 3" || bad "set -e, refused" "$not"
echo "TOTAL guard-selftest: $P passed, $F failed"
[ $F = 0 ]
