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
u=Users uu=USERS h=home
judge 1 "Windows backslash home path fails" "$(printf 'C:\\%s\\alice\\proj' "$u")"
judge 1 "Windows uppercase USERS path fails" "$(printf 'C:\\%s\\alice\\proj' "$uu")"
judge 1 "Windows escaped backslash home path fails" "$(printf 'let p = "C:\\\\%s\\\\alice\\\\proj";' "$u")"
judge 1 "Windows forward-slash home path fails" "$(printf 'C:/%s/alice/.ssh/config' "$u")"
judge 1 "Git Bash /c/Users path fails" "$(printf '/c/%s/alice/work' "$u")"
judge 1 "Cygwin /cygdrive/c/Users path fails" "$(printf '/cygdrive/c/%s/alice/work' "$u")"
judge 1 "WSL /mnt/c/Users home path fails" "$(printf '/mnt/c/%s/alice/work' "$u")"
judge 1 "file:///Users/<name> URL fails" "$(printf 'file:///%s/alice/notes.txt' "$u")"
judge 1 "Claude project slug C--Users-<name> fails" "$(printf '.claude/projects/C--%s-alice-haetty/a.jsonl' "$u")"
judge 1 "Claude Linux project slug -home-<name>- fails" "$(printf '.claude/projects/-%s-bob-haetty/a.jsonl' "$h")"
judge 1 "stripped-separator C:Users<name>AppData fails" "$(printf 'C:%saliceAppDataLocalTempx' "$u")"
judge 1 "leading-underscore account name fails" "$(printf '/%s/_alice/work' "$h")"
judge 1 "Linux /home/<name> path fails" "$(printf '/%s/bob/.local/bin/haetty' "$h")"
judge 1 "Linux /var/home/<name> path fails" "$(printf '/var/%s/bob/work' "$h")"
judge 1 "file:///home/<name> URL fails" "$(printf 'file:///%s/bob/notes.txt' "$h")"
judge 1 "sftp://host/home/<name> URL fails" "$(printf 'sftp://h/%s/bob/notes.txt' "$h")"
judge 1 "WSL //wsl.localhost/.../home/<name> fails" "$(printf '//wsl.localhost/Ubuntu/%s/bob/proj' "$h")"
judge 1 "WSL \\\\wsl\$\\...\\home\\<name> fails" "$(printf '\\\\wsl$\\Ubuntu\\%s\\bob\\proj' "$h")"
judge 1 "compiler flag -I/home/<name> fails" "$(printf 'cc -I/%s/bob/include a.c' "$h")"
judge 1 "compiler flag -isystem/home/<name> fails" "$(printf 'cc -isystem/%s/bob/include a.c' "$h")"
judge 1 "short flag -p/home/<name> fails" "$(printf 'tool -p/%s/bob' "$h")"
judge 1 "Linux path before ] fails" "$(printf '[link:/%s/bob]' "$h")"
judge 1 "Linux path before > fails" "$(printf '<file:///%s/bob>' "$h")"
judge 1 "Linux path before | fails" "$(printf 'ls /%s/bob|cat' "$h")"
judge 1 "Linux path before * fails" "$(printf 'ls /%s/bob*' "$h")"
judge 1 "Linux path before ! fails" "$(printf 'echo /%s/bob!' "$h")"
judge 1 "Linux path before } fails" "$(printf '${X:-/%s/bob}' "$h")"
judge 1 "Linux path before @ fails" "$(printf '/%s/bob@host' "$h")"
judge 1 "Linux path before = fails" "$(printf '/%s/bob=1' "$h")"
judge 1 "Linux path before %% fails" "$(printf '/%s/bob%%20x' "$h")"
judge 1 "Linux path before \$ fails" "$(printf '/%s/bob$' "$h")"
judge 1 "Linux path before … fails" "$(printf '/%s/bob…' "$h")"
judge 1 "HTTP verb with /home/<name>/... still fails" "$(printf 'GET /%s/bob/x HTTP/1.1' "$h")"
judge 1 "Hangul account name fails on any machine" "$(printf 'C:\\%s\\김철수\\notes.md' "$u")"
judge 1 "grandfathered name in a new file still fails" "$(printf '/%s/%s/m4/run.sh' "$h" kim)"
USER="Jane Doe" judge 1 "runtime account name with space fails" "$(printf 'C:\\%s\\Jane Doe\\notes.md' "$u")"
USER="Jane Doe" judge 1 "runtime account name before non-word char fails" "$(printf 'C:\\%s\\Jane Doe+x' "$u")"
judge 0 "Windows Public passes" 'C:\Users\Public\haetty-test'
judge 0 "Windows Default passes" 'C:\Users\Default\NTUSER.DAT'
judge 0 "Windows All Users passes" 'C:\Users\All Users\Application Data'
judge 0 "placeholder USER passes" '/home/USER/.local/bin/haetty'
judge 0 "placeholder USER at sentence end passes" 'Installed under /home/USER.'
judge 0 "placeholder you and possessive you's pass" "See /home/you/src and /home/you's config"
judge 0 "single-quoted '/home/u' and 'C:\\Users\\me' pass" "'/home/u' and 'C:\Users\me'"
judge 0 "placeholders NAME, username, runner, ubuntu pass" '/home/NAME /home/username /home/runner /home/ubuntu'
judge 0 "HTTP route GET /home/index.html passes" 'GET /home/index.html HTTP/1.1'
judge 0 "unit-test dummies a, p, x, KIMTES~1 pass" 'C:\Users\a\p /home/p/work c:\Users\x\A.rs C:/Users/KIMTES~1/Temp'
judge 0 "shell variables before /home/ pass" '$W/home/projects/repo and ${HAETTY_RUN}/home/projects'
judge 0 "ellipsis placeholder passes" 'C:/Users/... and /home/...'
"$py" -I -c 'import pathlib,sys; pathlib.Path(sys.argv[1]).write_bytes(("C:\\" + "Users\\utf16acct\\notes.md\r\n").encode("utf-16"))' "$d/utf16.txt"
"$py" -I tools/check-home-paths.py -- "$d/utf16.txt" > "$d/utf16.out" 2>&1
[ $? = 1 ] && ! grep -qi 'utf16acct' "$d/utf16.out" && ok "UTF-16 BOM file fails without printing the account name" || { bad "UTF-16 BOM file check"; cat "$d/utf16.out"; }
"$py" -I -c 'import pathlib,sys; pathlib.Path(sys.argv[1]).write_bytes(("한글 설명이 아주 길게 들어간 문서입니다 " * 8 + "C:\\" + "Users\\nobomko\\notes.md\r\n").encode("utf-16-le"))' "$d/utf16le-ko.txt"
"$py" -I tools/check-home-paths.py -- "$d/utf16le-ko.txt" > "$d/utf16le-ko.out" 2>&1
[ $? = 1 ] && ! grep -qi 'nobomko' "$d/utf16le-ko.out" && ok "BOM-less UTF-16LE Hangul file fails without printing the account name" || { bad "BOM-less UTF-16LE Hangul check"; cat "$d/utf16le-ko.out"; }
mkdir -p "$d/C--$u-pathsecret-x"
printf '/%s/linesecret/one\n' "$h" > "$d/C--$u-pathsecret-x/a.txt"
( cd "$d" && "$py" -I "$OLDPWD/tools/check-home-paths.py" -- "C--$u-pathsecret-x/a.txt" ) > "$d/relmask.out" 2>&1
[ $? = 1 ] && grep -q "C--$u-<user>-x/a.txt:0: Windows home path with a literal account name in file path" "$d/relmask.out" && grep -q "C--$u-<user>-x/a.txt:1: Linux home path with a literal account name" "$d/relmask.out" && ! grep -qiE 'pathsecret|linesecret' "$d/relmask.out" && ok "matched account name in a file path is masked to <user> in every report line" || { bad "file-path masking leaked account name"; cat "$d/relmask.out"; }
mkdir -p "$d/C--$u-extparent-x"
printf 'clean line\n' > "$d/C--$u-extparent-x/clean.txt"
printf '/%s/innersecret/x\n' "$h" > "$d/C--$u-extparent-x/dirty.txt"
"$py" -I tools/check-home-paths.py -- "$d/C--$u-extparent-x/clean.txt" > "$d/extclean.out" 2>&1
rc_c=$?
"$py" -I tools/check-home-paths.py -- "$d/C--$u-extparent-x/dirty.txt" > "$d/extdirty.out" 2>&1
rc_d=$?
[ "$rc_c" = 0 ] && [ "$rc_d" = 1 ] && ! grep -qiE 'extparent|innersecret' "$d/extdirty.out" && ok "an external absolute temp path passes when clean and masks its parent name when dirty" || { bad "external absolute path handling (clean=$rc_c dirty=$rc_d)"; cat "$d/extclean.out" "$d/extdirty.out"; }
printf '/%s/carol/one\n' "$h" > "$d/bad.md"
"$py" -I tools/check-home-paths.py -- "$d/bad.md" > "$d/bad.out" 2>&1
[ $? = 1 ] && grep -q "bad.md:1: Linux home path with a literal account name" "$d/bad.out" && ! grep -qi 'carol' "$d/bad.out" && ok "the report names file, line and path kind only, never the account name" || { bad "report format leaked account name"; cat "$d/bad.out"; }
printf 'C:\\%s\\홍길동\\notes.md\n' "$u" > "$d/own-ko.md"
USER=홍길동 "$py" -I tools/check-home-paths.py -- "$d/own-ko.md" > "$d/own-ko.out" 2>&1
[ $? = 1 ] && grep -q "own-ko.md:1: Windows home path with a literal account name" "$d/own-ko.out" && ! grep -q '홍길동' "$d/own-ko.out" && ok "runtime non-ASCII account name is never printed" || { bad "non-ASCII account name leaked"; cat "$d/own-ko.out"; }
"$py" -I tools/check-home-paths.py --unknown > /dev/null 2>&1
[ $? = 2 ] && ok "an unknown option exits 2" || bad "an unknown option exits 2"
"$py" -I tools/check-home-paths.py > "$d/tree.txt" 2>&1
[ $? = 0 ] && ok "the repository's tracked tree passes" || { bad "the repository's tracked tree fails"; cat "$d/tree.txt"; }
mkdir -p "$d/exported/haetty/tools" "$d/exported/haetty/docs"
cp tools/check-home-paths.py "$d/exported/haetty/tools/"
printf 'clean exported line\n' > "$d/exported/haetty/docs/note.md"
"$py" -I "$d/exported/haetty/tools/check-home-paths.py" > "$d/exp-clean.txt" 2>&1
[ $? = 0 ] && ok "an exported tree without .git passes when clean" || { bad "an exported tree without .git failed"; cat "$d/exp-clean.txt"; }
printf 'planted /c/%s/realacct/secret\n' "$u" >> "$d/exported/haetty/docs/note.md"
"$py" -I "$d/exported/haetty/tools/check-home-paths.py" > "$d/exp-bad.txt" 2>&1
[ $? = 1 ] && ! grep -qi 'realacct' "$d/exp-bad.txt" && ok "a planted /c/Users line in an exported tree fails without leaking the name" || { bad "planted line in exported tree"; cat "$d/exp-bad.txt"; }
echo "TOTAL check-home-paths: $P passed, $F failed"
exit $((F > 0))
