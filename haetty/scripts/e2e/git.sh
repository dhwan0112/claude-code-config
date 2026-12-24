#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/gitrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/claude $W/state $W/cfg $W/bin $W/repos $W/plain
chmod 700 $W/rt $W/xrt
W=$(cd $W && pwd -P)
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 30 "$1"; sleep 0.3; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/$1.png"; }
count() { grep -c "$1" $W/gui.log 2>/dev/null; }
waitlog() { local n=0; until [ "$(count "$1")" -ge "${2:-1}" ]; do n=$((n+1)); [ $n -gt 80 ] && return 1; sleep 0.25; done; }
g() { git -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false -C "$@"; }
R=$W/repos
for n in alpha beta gamma; do git init -q -b main $R/$n; done
for i in 1 2; do echo "a$i" > $R/alpha/a.txt; g $R/alpha add .; g $R/alpha commit -qm "alpha $i"; done
g $R/alpha worktree add -q -b side $R/alpha-wt
git clone -q --bare $R/alpha $R/origin.git
g $R/alpha remote add origin $R/origin.git; g $R/alpha fetch -q origin; g $R/alpha branch -q -u origin/main
echo a3 >> $R/alpha/a.txt; g $R/alpha commit -qam "alpha 3"
echo dirty >> $R/alpha/a.txt; echo new > $R/alpha/new.txt
for i in 1 2 3 4; do echo "b$i" > $R/beta/b.txt; g $R/beta add .; g $R/beta commit -qm "beta $i"; done
FH=$(stat -c %Y.%s $R/alpha/.git/FETCH_HEAD)
printf 'git-repos = %s, %s, %s, %s\n' $R/beta $R/gamma $R/alpha-wt $W/plain > $W/cfg/config
printf '#!/bin/sh\npwd -P >> %s/pwd.log\nexec sleep 600\n' $W > $W/bin/fsh; chmod +x $W/bin/fsh
export SHELL=$W/bin/fsh

cd $R/alpha || exit 2
setsid $BIN --cols 130 --rows 30 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
cd $W || exit 2
sleep 1
[ "$(count 'git screen:')" = 0 ] && ok "closed: no git line and no git read before the screen opens" || bad "closed" "$(grep "git screen:" $W/gui.log)"

pal "Git repositories"
waitlog "git screen: opened, 4 repositories, 1 listed folder(s) not in one" && ok "the palette's Git: the tab's repository, its worktree and two git-repos folders; the plain folder named as not one" || bad "open" "$(grep "git screen:" $W/gui.log)"
waitlog "git screen: 4 read, 1 with changes, 0 not read" && ok "the status of all four is read (one with changes)" || bad "status" "$(grep "git screen:" $W/gui.log)"
waitlog "git screen: log of the selected repository, 3 commit(s)" && ok "the first row's log: alpha's 3 commits" || bad "log alpha" "$(grep 'git screen: log' $W/gui.log)"
shot g1-e2e-1-list
key Down
waitlog "git screen: log of the selected repository, 2 commit(s)" && ok "Down: the worktree under alpha, its 2 commits (rows sorted, worktree under its repository)" || bad "log wt" "$(grep 'git screen: log' $W/gui.log)"
key Down
waitlog "git screen: log of the selected repository, 4 commit(s)" && ok "Down: beta's 4 commits" || bad "log beta" "$(grep 'git screen: log' $W/gui.log)"
key Down
waitlog "git screen: log of the selected repository, 0 commit(s)" && ok "Down: gamma has no commit yet" || bad "log gamma" "$(grep 'git screen: log' $W/gui.log)"
L=$(count "git screen: log"); key Up; key Up; key Up; sleep 0.5
[ "$(count 'git screen: log')" = "$L" ] && ok "back up to alpha: the logs already read are not read again" || bad "cache" "$(grep 'git screen: log' $W/gui.log | tail -2)"
key Return; key Return
waitlog "git screen: diff, 1 file(s) of 1 changed" && ok "Enter on the newest commit: its diff, the one file it changed" || bad "commit diff" "$(grep 'git screen: diff' $W/gui.log)"
shot g1-e2e-2-commit
key Escape; key Escape
key d
waitlog "git screen: diff, 2 file(s) of 2 changed" && ok "d: the working tree's diff (the changed file and the untracked one)" || bad "tree diff" "$(grep 'git screen: diff' $W/gui.log)"
shot g1-e2e-3-tree
key Escape
key Down; key t
waitlog "git screen: a new tab in the selected repository; the screen closed" && ok "t: a new tab, the screen closed" || bad "tab" "$(grep "git screen:" $W/gui.log | tail -2)"
n=0; until [ "$(wc -l < $W/pwd.log 2>/dev/null)" -ge 2 ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
[ "$(tail -1 $W/pwd.log)" = "$R/alpha-wt" ] && ok "the new tab's shell started in the worktree's folder" || bad "tab folder" "$(cat $W/pwd.log | tr '\n' '|')"
shot g1-e2e-4-tab
pal "Git repositories"
waitlog "git screen: opened" 2 && waitlog "git screen: 4 read" 2 && ok "opened again: read again" || bad "reopen" "$(grep "git screen:" $W/gui.log | tail -3)"
key r
waitlog "git screen: 4 read" 3 && ok "r: read again" || bad "refresh" "$(grep "git screen:" $W/gui.log | tail -3)"
key Escape
waitlog "git screen: closed" && ok "Esc closes the screen" || bad "close" "$(grep "git screen:" $W/gui.log | tail -2)"
N=$(count 'git screen:'); sleep 3
[ "$(count 'git screen:')" = "$N" ] && ok "closed: nothing more is read" || bad "after close" "$(grep "git screen:" $W/gui.log | tail -3)"
grep "git screen:" $W/gui.log | grep -qE "alpha|beta|gamma|side|$R" && bad "log" "a repository's name, branch or folder in a git line: $(grep "git screen:" $W/gui.log | grep -E "alpha|beta|gamma|side" | head -2)" || ok "the git lines name no repository, branch or folder"
[ "$(stat -c %Y.%s $R/alpha/.git/FETCH_HEAD)" = "$FH" ] && ok "no fetch ran (FETCH_HEAD unchanged)" || bad "fetch" "FETCH_HEAD changed"
[ -z "$(g $R/alpha status --porcelain=v1 --untracked-files=no | grep -v '^ M a.txt$')" ] && [ -z "$(g $R/alpha diff --cached --name-only)" ] && ok "nothing was staged or changed in the repositories" || bad "changed" "$(g $R/alpha status --short)"

git clone -q $R/origin.git $R/other; echo o > $R/other/o.txt; g $R/other add .; g $R/other commit -qm "other 1"; g $R/other push -q origin main
NEW=$(g $R/other rev-parse HEAD); OLD=$(g $R/alpha rev-parse origin/main)
pal "Git repositories"
waitlog "git screen: opened" 3 && waitlog "git screen: 4 read" 4 && ok "opened for the fetch" || bad "reopen 2" "$(grep "git screen:" $W/gui.log | tail -3)"
key f
waitlog "git screen: fetch in a new tab in the selected repository; the screen closed" && ok "f: a fetch tab opened, the screen closed" || bad "fetch tab" "$(grep "git screen:" $W/gui.log | tail -2)"
n=0; until [ "$(g $R/alpha rev-parse origin/main)" = "$NEW" ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done
[ "$(g $R/alpha rev-parse origin/main)" = "$NEW" ] && [ "$NEW" != "$OLD" ] && ok "the tab's git fetch brought origin's new commit into alpha" || bad "fetched" "origin/main $(g $R/alpha rev-parse --short origin/main), want $(g $R/other rev-parse --short HEAD)"
[ "$(stat -c %Y.%s $R/alpha/.git/FETCH_HEAD)" != "$FH" ] && ok "FETCH_HEAD written by the tab's fetch" || bad "fetch head" "unchanged"
[ "$(g $R/alpha rev-parse HEAD)" = "$(g $R/alpha rev-parse main)" ] && [ -z "$(g $R/alpha diff --cached --name-only)" ] && g $R/alpha status --porcelain=v1 | grep -q '^ M a.txt$' && ok "fetch only: alpha's branch, index and working tree as they were" || bad "fetch only" "$(g $R/alpha status --short)"
shot gf-e2e-5-fetch-tab
pal "Git repositories"
waitlog "git screen: opened" 4 && waitlog "git screen: 4 read" 5 && ok "opened again after the fetch: read again" || bad "reopen 3" "$(grep "git screen:" $W/gui.log | tail -3)"
key Escape
waitlog "git screen: closed" 2 && ok "Esc closes it again" || bad "close 2" "$(grep "git screen:" $W/gui.log | tail -2)"
grep "git screen:" $W/gui.log | grep -qE "alpha|beta|gamma|side|other|$R" && bad "log 2" "$(grep "git screen:" $W/gui.log | grep -E "alpha|beta|gamma|side|other" | head -2)" || ok "after the fetch too, the git lines name no repository, branch or folder"

kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL gitrun: $P passed, $F failed"
