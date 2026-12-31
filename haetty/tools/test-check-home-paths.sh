#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
. scripts/test-guard.sh
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN
haetty_guard_init HAETTY_TEST_TMP || exit 3
py=${HAETTY_PYTHON:-python3}
d=$HAETTY_RUN/home-paths; mkdir -p "$d"
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1"; }
judge() {
  local want=$1 desc=$2
  printf '%s\n' "$3" > "$d/sample.txt"
  "$py" -I tools/check-home-paths.py -- "$d/sample.txt" > "$d/out.txt" 2>&1
  local got=$?
  [ "$got" = "$want" ] && ok "$desc" || { bad "$desc: exit $got, wanted $want"; cat "$d/out.txt"; }
}
u=Users h=home
judge 1 "Windows backslash home path fails" "$(printf 'C:\\%s\\alice\\proj' "$u")"
judge 1 "Windows escaped backslash home path fails" "$(printf 'let p = "C:\\\\%s\\\\alice\\\\proj";' "$u")"
judge 1 "Windows forward-slash home path fails" "$(printf 'C:/%s/alice/.ssh/config' "$u")"
judge 1 "WSL /mnt/c/Users home path fails" "$(printf '/mnt/c/%s/alice/work' "$u")"
judge 1 "Claude project slug C--Users-<name> fails" "$(printf '.claude/projects/C--%s-alice-haetty/a.jsonl' "$u")"
judge 1 "stripped-separator C:Users<name>AppData fails" "$(printf 'C:%saliceAppDataLocalTempx' "$u")"
judge 1 "Linux /home/<name> path fails" "$(printf '/%s/bob/.local/bin/haetty' "$h")"
judge 1 "file:///home/<name> URL fails" "$(printf 'file:///%s/bob/notes.txt' "$h")"
judge 1 "grandfathered name in a new file still fails" "$(printf '/%s/%s/m4/run.sh' "$h" kim)"
USER=홍길동 judge 1 "runtime non-ASCII account name fails" "$(printf 'C:\\%s\\홍길동\\notes.md' "$u")"
judge 0 "Windows Public passes" 'C:\Users\Public\haetty-test'
judge 0 "Windows Default passes" 'C:\Users\Default\NTUSER.DAT'
judge 0 "Windows All Users passes" 'C:\Users\All Users\Application Data'
judge 0 "placeholder USER passes" '/home/USER/.local/bin/haetty'
judge 0 "placeholder you passes" '/home/you/src/proj'
judge 0 "unit-test dummy me passes" 'C:/Users/me/.ssh/id_ed25519'
judge 0 "unit-test dummy u passes" '/home/u/proj'
judge 0 "unit-test dummy a passes" 'C:\Users\a\p'
judge 0 "unit-test dummy p passes" '/home/p/work'
judge 0 "unit-test dummy x passes" 'c:\Users\x\A.rs'
judge 0 "8.3 fixture KIMTES~1 passes" 'C:/Users/KIMTES~1/AppData/Local/Temp'
judge 0 "shell variable before /home/ passes" '$W/home/projects/repo'
judge 0 "braced variable before /home/ passes" '${HAETTY_RUN}/home/projects'
judge 0 "ellipsis placeholder passes" 'C:/Users/... and /home/...'
printf '/%s/carol/one\n' "$h" > "$d/bad.md"
"$py" -I tools/check-home-paths.py -- "$d/bad.md" 2>&1 | grep -q "bad.md:1:.*'carol'" && ok "the report names file, line and account when not this machine's" || bad "the report names file, line and account when not this machine's"
printf 'C:\\%s\\secretacct\\notes.md\n' "$u" > "$d/own-ascii.md"
USER=secretacct "$py" -I tools/check-home-paths.py -- "$d/own-ascii.md" > "$d/own-ascii.out" 2>&1
[ $? = 1 ] && grep -q "own-ascii.md:1: home path with this machine's account name" "$d/own-ascii.out" && ! grep -qi 'secretacct' "$d/own-ascii.out" && ok "this machine's ASCII account name is never printed in the failure message" || { bad "this machine's ASCII account name leaked"; cat "$d/own-ascii.out"; }
printf 'C:\\%s\\홍길동\\notes.md\n' "$u" > "$d/own-ko.md"
USER=홍길동 "$py" -I tools/check-home-paths.py -- "$d/own-ko.md" > "$d/own-ko.out" 2>&1
[ $? = 1 ] && grep -q "own-ko.md:1: home path with this machine's account name" "$d/own-ko.out" && ! grep -q '홍길동' "$d/own-ko.out" && ok "this machine's non-ASCII account name is never printed in the failure message" || { bad "this machine's non-ASCII account name leaked"; cat "$d/own-ko.out"; }
"$py" -I tools/check-home-paths.py --unknown > /dev/null 2>&1
[ $? = 2 ] && ok "an unknown option exits 2" || bad "an unknown option exits 2"
"$py" -I tools/check-home-paths.py > "$d/tree.txt" 2>&1
[ $? = 0 ] && ok "the repository's tracked tree passes" || { bad "the repository's tracked tree fails"; cat "$d/tree.txt"; }
mkdir -p "$d/repo/haetty/tools" "$d/repo/haetty/docs"
cp tools/check-home-paths.py "$d/repo/haetty/tools/"
git -C "$d/repo" init -q -b main
printf 'clean line\n' > "$d/repo/haetty/docs/note.md"
git -C "$d/repo" add -A
"$py" -I "$d/repo/haetty/tools/check-home-paths.py" > "$d/clean.txt" 2>&1
[ $? = 0 ] && ok "a clean tracked repository passes without arguments" || { bad "a clean tracked repository fails"; cat "$d/clean.txt"; }
printf 'planted /%s/realacct/secret\n' "$h" >> "$d/repo/haetty/docs/note.md"
"$py" -I "$d/repo/haetty/tools/check-home-paths.py" > "$d/planted.txt" 2>&1
[ $? = 1 ] && grep -q "docs/note.md:2:.*'realacct'" "$d/planted.txt" && ok "a planted line in a tracked file fails" || { bad "a planted line in a tracked file"; cat "$d/planted.txt"; }
echo "TOTAL check-home-paths: $P passed, $F failed"
exit $((F > 0))
