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
printf 'git-repos = %s, %s, %s, %s\ngit-github-hosts = ghe.example.invalid\n' $R/beta $R/gamma $R/alpha-wt $W/plain > $W/cfg/config
echo 'font-family = IBM Plex Mono' >> $W/cfg/config
printf '#!/bin/sh\npwd -P >> %s/pwd.log\nexec sleep 600\n' $W > $W/bin/fsh; chmod +x $W/bin/fsh
export SHELL=$W/bin/fsh
for v in $(env | grep -oE '^[A-Za-z0-9_]*TOKEN[A-Za-z0-9_]*='); do unset "${v%=}"; done
mkdir -p $W/fakebin
printf '#!/bin/sh\n' > $W/fakebin/gh
cat >> $W/fakebin/gh <<'EOF'
L=${0%/*}/../hub.log
echo "$1 $2 $(env | grep -c '^GH_HOST=')" >> "${0%/*}/../hubenv.log"
echo "CALL gh $* @ $(pwd -P) @ $GH_PROMPT_DISABLED $NO_COLOR $GIT_TERMINAL_PROMPT @ $(env | grep -c TOKEN)" >> "$L"
case "$1 $2" in
"pr list") echo '[{"number":7,"title":"Add the hub column","author":{"login":"ann"},"headRefName":"feat-seven","isDraft":false,"updatedAt":"2026-01-02T03:04:05Z","url":"https://github.com/example-org/example-repo/pull/7"},{"number":8,"title":"Draft work","author":{"login":"bob"},"headRefName":"feat-eight","isDraft":true,"updatedAt":"2026-01-03T03:04:05Z","url":"https://github.com/example-org/example-repo/pull/8"}]'; exit 0 ;;
"issue list") echo 'To get started with GitHub CLI, please run:  gh auth login' >&2; exit 4 ;;
"pr checkout") case "$3" in
7) [ "$4 $5" = "--branch hub-pr-7" ] || exit 97; git switch -q -c "$5"; exit $? ;;
8) echo 'From https://example.invalid/o/r' >&2; echo "fatal: a branch named 'x' already exists" >&2; exit 1 ;;
*) exit 98 ;;
esac ;;
"pr create") exit 0 ;;
*) exit 99 ;;
esac
EOF
printf '#!/bin/sh\n' > $W/fakebin/glab
cat >> $W/fakebin/glab <<'EOF'
L=${0%/*}/../hub.log
echo "$1 $2 $(env | grep -c '^GH_HOST=')" >> "${0%/*}/../hubenv.log"
echo "CALL glab $* @ $(pwd -P) @ $GH_PROMPT_DISABLED $NO_COLOR $GIT_TERMINAL_PROMPT @ $(env | grep -c TOKEN)" >> "$L"
case "$1 $2" in
"mr list") echo '[{"iid":3,"title":"Glab merge request","author":{"username":"cy"},"source_branch":"feat-glab","draft":false,"updated_at":"2026-02-03T00:00:00Z","web_url":"https://gitlab.com/grp/sub/proj/-/merge_requests/3"}]'; exit 0 ;;
"issue list") echo '[]'; exit 0 ;;
"mr create") exit 0 ;;
*) exit 99 ;;
esac
EOF
printf '#!/bin/sh\n' > $W/opener.sh
cat >> $W/opener.sh <<'EOF'
for a in "$@"; do u=$a; done
printf '%s\n' "$u" >> "${0%/*}/opened.log"
EOF
chmod 755 $W/fakebin/gh $W/fakebin/glab $W/opener.sh
export PATH=$W/fakebin:$PATH HAETTY_LINK_OPENER=$W/opener.sh GH_HOST=ghe.wrong.invalid

cd $R/alpha || exit 2
setsid $BIN --cols 130 --rows 30 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 30 xdotool search --sync --onlyvisible --pid $GP | head -1); [ -n "$GW" ] || { echo "FAIL window: none within 30 s"; kill $GP; exit 1; }; sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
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

git -C $R/alpha config user.name t; git -C $R/alpha config user.email t@example.invalid; git -C $R/alpha config commit.gpgsign false
for i in $(seq 1 20); do echo "l$i"; done > $R/alpha/h.txt; g $R/alpha add h.txt; g $R/alpha commit -qm "h file"
sed -i '2s/.*/two/;18s/.*/eighteen/' $R/alpha/h.txt
pal "Git repositories"
waitlog "git screen: opened" 5 && waitlog "git screen: 4 read" 6 && ok "opened for the staging" || bad "reopen 4" "$(grep "git screen:" $W/gui.log | tail -3)"
key c
waitlog "git screen: changes, 0 staged, 3 not staged" && ok "c: the changes column of alpha, nothing staged, three files not staged" || bad "changes" "$(grep "git screen:" $W/gui.log | tail -3)"
shot g2-e2e-1-changes
key Down; key Return; sleep 1.5
key bracketright
shot g2-e2e-2-file-diff
key s
waitlog "git screen: hunk staged" && ok "]: the second hunk is the selected one, s stages it" || bad "hunk staged" "$(grep "git screen:" $W/gui.log | tail -3)"
sleep 1
g $R/alpha diff --cached | grep -q '^+eighteen$' && ! g $R/alpha diff --cached | grep -q '^+two$' && [ "$(g $R/alpha diff --cached --name-only)" = h.txt ] && ok "the index holds the line-18 change of h.txt and not the line-2 one" || bad "hunk index" "$(g $R/alpha diff --cached | head -20)"
g $R/alpha diff | grep -q '^+two$' && ! g $R/alpha diff | grep -q '^+eighteen$' && ok "the working tree still differs from the index in the line-2 change only" || bad "hunk worktree" "$(g $R/alpha diff | head -20)"
shot g2-e2e-3-hunk-staged
key Escape
waitlog "git screen: changes, 1 staged, 3 not staged" && ok "Esc: back to the changes, one file staged and three not staged" || bad "changes 2" "$(grep "git screen:" $W/gui.log | tail -3)"
key Up; key Up; key space
waitlog "git screen: unstaged 1 file" && ok "Space on the staged h.txt: unstaged" || bad "unstaged" "$(grep "git screen:" $W/gui.log | tail -3)"
waitlog "git screen: changes, 0 staged, 3 not staged" 2 && [ -z "$(g $R/alpha diff --cached --name-only)" ] && ok "the index is clean again" || bad "index clean" "$(g $R/alpha diff --cached --name-only)"
key Up; key space
waitlog "git screen: staged 1 file" && ok "Space on the not staged a.txt: staged" || bad "staged" "$(grep "git screen:" $W/gui.log | tail -3)"
waitlog "git screen: changes, 1 staged, 2 not staged" && [ "$(g $R/alpha diff --cached --name-only)" = a.txt ] && ok "only a.txt is in the index" || bad "index a" "$(g $R/alpha diff --cached --name-only)"
key c
typ "staged from the screen"
shot g2-e2e-4-commit-line
key Return
waitlog "git screen: committed" && ok "c, the message, Enter: committed" || bad "committed" "$(grep "git screen:" $W/gui.log | tail -3)"
[ "$(g $R/alpha log -1 --format=%s)" = "staged from the screen" ] && [ "$(g $R/alpha log -1 --format=%an)" = t ] && ok "the new commit has the typed subject and the repository's own identity" || bad "commit" "$(g $R/alpha log -1 --format='%s|%an')"
PAR=$(g $R/alpha rev-parse HEAD~1); HD=$(g $R/alpha rev-parse HEAD)
sleep 1.2
key a; key Return
waitlog "git screen: amended" && ok "a, Enter on the unchanged subject: amended" || bad "amended" "$(grep "git screen:" $W/gui.log | tail -3)"
[ "$(g $R/alpha log -1 --format=%s)" = "staged from the screen" ] && [ "$(g $R/alpha rev-parse HEAD~1)" = "$PAR" ] && [ "$(g $R/alpha rev-parse HEAD)" != "$HD" ] && ok "the amend kept the subject and the parent and made a new commit" || bad "amend" "$(g $R/alpha log -2 --format='%h %s')"
key Escape; key Escape
waitlog "git screen: closed" 3 && ok "Esc, Esc: the screen closed" || bad "close 3" "$(grep "git screen:" $W/gui.log | tail -2)"
grep "git screen:" $W/gui.log | grep -qE 'alpha|beta|gamma|side|other|staged from|h\.txt|a\.txt|new\.txt|'"$R" && bad "log 3" "$(grep "git screen:" $W/gui.log | grep -E 'alpha|beta|gamma|side|other|staged from|h\.txt|a\.txt' | head -2)" || ok "the staging, commit and amend lines name no repository, branch, folder, file or message"

sel() { local i; for i in 1 2 3 4; do key Up; done; for ((i=0;i<$1;i++)); do key Down; done; }
bidx() { local c; c=$(g $R/alpha branch --show-current); { echo "$c"; g $R/alpha for-each-ref --format='%(refname:short)' refs/heads | grep -vx "$c" | sort; } | grep -nx "$1" | cut -d: -f1 | awk '{print $1-1}'; }
widx() { g $R/alpha worktree list --porcelain | grep '^worktree ' | grep -nx "worktree $R/alpha-worktrees/$1" | cut -d: -f1 | awk '{print $1-1}'; }
NB=$(g $R/alpha for-each-ref refs/heads | wc -l)
O=$(count "git screen: opened"); RD=$(count "git screen: 4 read")
pal "Git repositories"
waitlog "git screen: opened" $((O+1)) && waitlog "git screen: 4 read" $((RD+1)) && ok "opened for the branches" || bad "reopen 5" "$(grep "git screen:" $W/gui.log | tail -3)"
B=$(count "git screen: branches,")
key b
waitlog "git screen: branches, $NB" $((B+1)) && ok "b: the branches column, one row per local branch" || bad "branches" "$(grep "git screen:" $W/gui.log | tail -3)"
shot g2-e2e-5-branches
C=$(count "git screen: branch created")
key n; typ g2-b; key Return
waitlog "git screen: branch created" $((C+1)) && [ "$(g $R/alpha branch --show-current)" = g2-b ] && ok "n, a name, Enter: g2-b created and switched to" || bad "branch created" "$(g $R/alpha branch --show-current)"
S=$(count "git screen: switched")
sel "$(bidx main)"; key Return
waitlog "git screen: switched" $((S+1)) && [ "$(g $R/alpha branch --show-current)" = main ] && ok "Enter on main: switched back to main" || bad "switched" "$(g $R/alpha branch --show-current)"
D=$(count "git screen: branch deleted")
sel "$(bidx g2-b)"; key shift+d; key y
waitlog "git screen: branch deleted" $((D+1)) && ! g $R/alpha rev-parse --verify -q refs/heads/g2-b > /dev/null && g $R/alpha rev-parse --verify -q refs/heads/main > /dev/null && g $R/alpha rev-parse --verify -q refs/heads/side > /dev/null && ok "shift+D, y: g2-b deleted, main and side kept" || bad "branch deleted" "$(g $R/alpha branch --list | tr '\n' '|')"
g $R/alpha branch -q g2-u main
UC=$(g $R/alpha commit-tree "$(g $R/alpha rev-parse 'main^{tree}')" -p main -m "g2-u only")
g $R/alpha update-ref refs/heads/g2-u "$UC"
key Escape
B=$(count "git screen: branches,")
key b
waitlog "git screen: branches," $((B+1)) && ok "b again: the branches read again with g2-u" || bad "branches 2" "$(grep "git screen:" $W/gui.log | tail -3)"
RF=$(count "git screen: branch refused")
sel "$(bidx g2-u)"; key shift+d; key y
waitlog "git screen: branch refused" $((RF+1)) && g $R/alpha rev-parse --verify -q refs/heads/g2-u > /dev/null && g $R/alpha rev-parse --verify -q refs/heads/side > /dev/null && ok "shift+D, y on the unmerged g2-u: refused, the branch is still there" || bad "branch refused" "$(g $R/alpha branch --list | tr '\n' '|')"
key Escape
NW=$(g $R/alpha worktree list --porcelain | grep -c '^worktree ')
WT=$(count "git screen: worktrees,")
key w
waitlog "git screen: worktrees, $NW" $((WT+1)) && ok "w: the worktrees column, main and the linked ones" || bad "worktrees" "$(grep "git screen:" $W/gui.log | tail -3)"
shot g2-e2e-6-worktrees
WA=$(count "git screen: worktree added")
key n; typ g2-w; key Return
waitlog "git screen: worktree added" $((WA+1)) && [ -d $R/alpha-worktrees/g2-w ] && g $R/alpha worktree list --porcelain | grep -qx "worktree $R/alpha-worktrees/g2-w" && ok "n, a name, Enter: a worktree on a new branch in the fallback folder" || bad "worktree added" "$(g $R/alpha worktree list --porcelain | grep '^worktree ')"
WR=$(count "git screen: worktree removed")
sel "$(widx g2-w)"; key shift+d; key y
waitlog "git screen: worktree removed" $((WR+1)) && [ ! -e $R/alpha-worktrees/g2-w ] && ! g $R/alpha worktree list --porcelain | grep -q 'g2-w' && g $R/alpha worktree list --porcelain | grep -qx "worktree $R/alpha-wt" && ok "shift+D, y: g2-w removed, the other worktree kept" || bad "worktree removed" "$(g $R/alpha worktree list --porcelain | grep '^worktree ')"
CL=$(count "git screen: closed")
key Escape; key Escape
waitlog "git screen: closed" $((CL+1)) && ok "Esc, Esc: the screen closed" || bad "close 4" "$(grep "git screen:" $W/gui.log | tail -2)"
grep "git screen:" $W/gui.log | grep -qE 'alpha|side|g2-b|g2-u|g2-w|'"$R" && bad "log 4" "$(grep "git screen:" $W/gui.log | grep -E 'alpha|side|g2-' | head -2)" || ok "the branch and worktree lines name no repository, branch or folder"

reopen() { local o r; o=$(count "git screen: opened"); r=$(count "git screen: 4 read"); pal "Git repositories"; waitlog "git screen: opened" $((o+1)) && waitlog "git screen: 4 read" $((r+1)); }
until_eq() { local n=0; until [ "$(eval "$1")" = "$(eval "$2")" ] || [ $n -gt 40 ]; do n=$((n+1)); sleep 0.25; done; [ "$(eval "$1")" = "$(eval "$2")" ]; }
closescreen() { local c; c=$(count "git screen: closed"); key Escape; key Escape; waitlog "git screen: closed" $((c+1)); }

g $R/alpha commit -qam "clean tree"
g $R/alpha merge -q --no-edit origin/main
[ -z "$(g $R/alpha status --porcelain=v1 --untracked-files=no)" ] && g $R/alpha merge-base --is-ancestor origin/main main && ok "prepared: alpha's tracked files are clean and main holds origin's commit" || bad "g3 prepare" "$(g $R/alpha status --short)"
reopen && ok "opened for the push" || bad "g3 reopen 1" "$(grep "git screen:" $W/gui.log | tail -3)"
PS=$(count "git screen: push in a new tab; the screen closed")
key shift+p
waitlog "git screen: push in a new tab; the screen closed" $((PS+1)) && ok "P on alpha: a push tab opened, the screen closed" || bad "push tab" "$(grep "git screen:" $W/gui.log | tail -3)"
until_eq "g $R/origin.git rev-parse main" "g $R/alpha rev-parse main" && ok "the tab's push brought origin's main to alpha's main" || bad "pushed" "origin $(g $R/origin.git rev-parse --short main), alpha $(g $R/alpha rev-parse --short main)"
shot g3-e2e-1-push

g $R/other pull -q --ff-only
echo o2 >> $R/other/o.txt; g $R/other commit -qam "other 2"; g $R/other push -q origin main
NEW2=$(g $R/other rev-parse HEAD); OLD2=$(g $R/alpha rev-parse main)
reopen && ok "opened for the pull" || bad "g3 reopen 2" "$(grep "git screen:" $W/gui.log | tail -3)"
PL=$(count "git screen: pull in a new tab; the screen closed")
key p
waitlog "git screen: pull in a new tab; the screen closed" $((PL+1)) && ok "p on alpha: a pull tab opened, the screen closed" || bad "pull tab" "$(grep "git screen:" $W/gui.log | tail -3)"
until_eq "g $R/alpha rev-parse main" "echo $NEW2" && [ "$NEW2" != "$OLD2" ] && [ -z "$(g $R/alpha status --porcelain=v1 --untracked-files=no)" ] && ok "the tab's pull fast-forwarded alpha's main to origin's new commit" || bad "pulled" "alpha $(g $R/alpha rev-parse --short main), want $(g $R/other rev-parse --short HEAD)"
shot g3-e2e-2-pull

g $R/alpha switch -q -c g3-x
echo x > $R/alpha/x.txt; g $R/alpha add x.txt; g $R/alpha commit -qm "g3 x"
reopen && ok "opened on a branch without an upstream" || bad "g3 reopen 3" "$(grep "git screen:" $W/gui.log | tail -3)"
AU=$(count "git screen: push asked for an upstream"); PS=$(count "git screen: push in a new tab; the screen closed")
key shift+p
waitlog "git screen: push asked for an upstream" $((AU+1)) && ok "P without an upstream: the screen asks first" || bad "push asked" "$(grep "git screen:" $W/gui.log | tail -3)"
shot g3-e2e-3-upstream-ask
[ -z "$(g $R/origin.git for-each-ref refs/heads/g3-x)" ] && ok "nothing was pushed before the answer" || bad "asked only" "$(g $R/origin.git branch --list)"
key y
waitlog "git screen: push in a new tab; the screen closed" $((PS+1)) && ok "y: the push tab opened, the screen closed" || bad "push upstream tab" "$(grep "git screen:" $W/gui.log | tail -3)"
until_eq "g $R/origin.git rev-parse refs/heads/g3-x" "g $R/alpha rev-parse g3-x" && [ "$(g $R/alpha config branch.g3-x.remote)" = origin ] && [ "$(g $R/alpha config branch.g3-x.merge)" = refs/heads/g3-x ] && ok "origin has g3-x and alpha's g3-x tracks it" || bad "upstream set" "$(g $R/origin.git branch --list | tr '\n' '|') $(g $R/alpha config --get-regexp 'branch.g3-x' | tr '\n' '|')"
g $R/alpha switch -q main

printf 'base\n' > $R/alpha/c.txt; g $R/alpha add c.txt; g $R/alpha commit -qm "c base"
g $R/alpha switch -q -c g3-c; printf 'theirs\n' > $R/alpha/c.txt; g $R/alpha commit -qam "c theirs"
g $R/alpha switch -q main; printf 'ours\n' > $R/alpha/c.txt; g $R/alpha commit -qam "c ours"
MH=$(g $R/alpha rev-parse HEAD)
reopen && ok "opened for the merge" || bad "g3 reopen 4" "$(grep "git screen:" $W/gui.log | tail -3)"
B=$(count "git screen: branches,")
key b
waitlog "git screen: branches," $((B+1)) && ok "b: the branches read" || bad "g3 branches" "$(grep "git screen:" $W/gui.log | tail -3)"
CF=$(count "git screen: conflicts, 1"); LG=$(count "git screen: log of the selected")
sel "$(bidx g3-c)"; key shift+m; shot g3-e2e-4-merge-ask; key y
waitlog "git screen: conflicts, 1" $((CF+1)) && ok "M, y on g3-c: the merge stopped with one file in conflict" || bad "merge conflicts" "$(grep "git screen:" $W/gui.log | tail -3)"
waitlog "git screen: log of the selected" $((LG+1)) || bad "merge reread" "$(grep "git screen:" $W/gui.log | tail -3)"
g $R/alpha rev-parse -q --verify MERGE_HEAD > /dev/null && [ "$(g $R/alpha rev-parse HEAD)" = "$MH" ] && grep -q '^<<<<<<< ' $R/alpha/c.txt && ok "the merge is open: MERGE_HEAD exists, HEAD unmoved, the file holds markers" || bad "merge open" "$(g $R/alpha status --short)"
shot g3-e2e-5-conflicts
CC=$(count "git screen: conflict chosen")
key Return; sleep 2
shot g3-e2e-6-conflict-view
key t
waitlog "git screen: conflict chosen" $((CC+1)) && ok "Enter on the file, t: theirs chosen" || bad "chosen" "$(grep "git screen:" $W/gui.log | tail -3)"
[ "$(cat $R/alpha/c.txt)" = theirs ] && ok "the working file holds theirs at once" || bad "chosen file" "$(cat $R/alpha/c.txt)"
CR=$(count "git screen: conflict resolved")
key a
waitlog "git screen: conflict resolved" $((CR+1)) && [ -z "$(g $R/alpha diff --name-only --diff-filter=U)" ] && ok "a: the file marked resolved, nothing left unmerged" || bad "resolved" "$(g $R/alpha status --short)"
CT=$(count "git screen: continued")
key shift+c
waitlog "git screen: continued" $((CT+1)) && ok "C: the merge continued" || bad "continued" "$(grep "git screen:" $W/gui.log | tail -3)"
! g $R/alpha rev-parse -q --verify MERGE_HEAD > /dev/null && [ "$(g $R/alpha rev-list --parents -n 1 HEAD | wc -w)" = 3 ] && [ "$(g $R/alpha rev-parse HEAD^1)" = "$MH" ] && [ "$(g $R/alpha rev-parse HEAD^2)" = "$(g $R/alpha rev-parse g3-c)" ] && [ "$(cat $R/alpha/c.txt)" = theirs ] && ok "HEAD is a merge commit of the old main and g3-c, the file holds theirs" || bad "merge commit" "$(g $R/alpha log --graph --oneline -4)"
shot g3-e2e-7-merged
closescreen && ok "Esc, Esc: the screen closed" || bad "g3 close 1" "$(grep "git screen:" $W/gui.log | tail -2)"

printf 'base\n' > $R/alpha/r.txt; g $R/alpha add r.txt; g $R/alpha commit -qm "r base"
g $R/alpha switch -q -c g3-ra; printf 'theirs\n' > $R/alpha/r.txt; g $R/alpha commit -qam "r theirs"
g $R/alpha switch -q main; g $R/alpha switch -q -c g3-rb; printf 'ours\n' > $R/alpha/r.txt; g $R/alpha commit -qam "r ours"
RH=$(g $R/alpha rev-parse HEAD)
reopen && ok "opened for the rebase" || bad "g3 reopen 5" "$(grep "git screen:" $W/gui.log | tail -3)"
B=$(count "git screen: branches,")
key b
waitlog "git screen: branches," $((B+1)) && ok "b: the branches read" || bad "g3 branches 2" "$(grep "git screen:" $W/gui.log | tail -3)"
CF=$(count "git screen: conflicts, 1")
sel "$(bidx g3-ra)"; key shift+r; shot g3-e2e-8-rebase-ask; key y
waitlog "git screen: conflicts, 1" $((CF+1)) && ok "R, y: the rebase onto g3-ra stopped with one file in conflict" || bad "rebase conflicts" "$(grep "git screen:" $W/gui.log | tail -3)"
{ [ -d $R/alpha/.git/rebase-merge ] || [ -d $R/alpha/.git/rebase-apply ]; } && ok "the rebase is open" || bad "rebase open" "$(g $R/alpha status --short)"
shot g3-e2e-9-rebase-conflicts
AB=$(count "git screen: aborted")
key shift+a
shot g3-e2e-10-abort-ask
key y
waitlog "git screen: aborted" $((AB+1)) && ok "A, y: aborted" || bad "aborted" "$(grep "git screen:" $W/gui.log | tail -3)"
[ ! -d $R/alpha/.git/rebase-merge ] && [ ! -d $R/alpha/.git/rebase-apply ] && [ "$(g $R/alpha rev-parse HEAD)" = "$RH" ] && [ "$(g $R/alpha branch --show-current)" = g3-rb ] && [ "$(cat $R/alpha/r.txt)" = ours ] && ok "no rebase in progress, g3-rb and its file as before" || bad "abort state" "$(g $R/alpha status --short | head -5)"
closescreen && ok "Esc, Esc: the screen closed" || bad "g3 close 2" "$(grep "git screen:" $W/gui.log | tail -2)"
grep "git screen:" $W/gui.log | grep -qE 'alpha|beta|gamma|side|other|g3-|origin|[cxr]\.txt|'"$R" && bad "log 5" "$(grep "git screen:" $W/gui.log | grep -E 'alpha|side|other|g3-|origin|[cxr]\.txt' | head -2)" || ok "the pull, push, merge, rebase and conflict lines name no repository, branch, remote, folder or file"

g $R/alpha remote add hub https://github.com/example-org/example-repo.git
g $R/beta remote add ghe https://ghe.example.invalid/team/proj.git
g $R/beta remote add gl git@gitlab.com:grp/sub/proj.git
OS=$(g $R/origin.git for-each-ref)
HU=https://github.com/example-org/example-repo
HLOG=$W/hub.log
[ ! -e $HLOG ] && ok "before the hubs column is opened no fake gh or glab ran" || bad "hub early" "$(cat $HLOG)"

echo x >> $R/alpha/a.txt
reopen && ok "opened for the hubs" || bad "g4 reopen 1" "$(grep "git screen:" $W/gui.log | tail -3)"
HP=$(count "git screen: hub, pull requests, 2")
key shift+h
waitlog "git screen: hub, pull requests, 2" $((HP+1)) && ok "H on alpha: its pull requests listed, two of them" || bad "hub pulls" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL gh pr list -R github.com/example-org/example-repo --state open --limit 30 --json number,title,author,headRefName,isDraft,updatedAt,url @ $R/alpha @ 1 1 0 @ 0" $HLOG && ok "gh ran with the exact list arguments in alpha, prompts off, colour off, no token variable" || bad "hub argv" "$(cat $HLOG)"
shot g4-e2e-1-pulls

HN=$(count "git screen: hub, needs a login")
key i
waitlog "git screen: hub, needs a login" $((HN+1)) && ok "i: the issues list answered with exit 4, shown as a login need" || bad "hub login" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL gh issue list -R github.com/example-org/example-repo --state open --limit 30 --json number,title,author,updatedAt,url @ $R/alpha @ 1 1 0 @ 0" $HLOG && ok "gh issue list ran with the exact arguments" || bad "hub issues argv" "$(cat $HLOG)"
[ "$(grep -c ' auth' $HLOG)" = 0 ] && ok "no auth argument was ever run" || bad "auth argv" "$(grep ' auth' $HLOG)"
shot g4-e2e-2-login

HP=$(count "git screen: hub, pull requests, 2")
key i
waitlog "git screen: hub, pull requests, 2" $((HP+1)) && ok "i again: back to the pull requests" || bad "hub back" "$(grep "git screen:" $W/gui.log | tail -3)"
HO=$(count "git screen: hub, opened in the browser")
key Return
waitlog "git screen: hub, opened in the browser" $((HO+1)) && ok "Enter on the first row: opened in the browser" || bad "hub open" "$(grep "git screen:" $W/gui.log | tail -3)"
until_eq "tail -1 $W/opened.log 2>/dev/null" "echo $HU/pull/7" && ok "the opener got the first pull request's https URL" || bad "opened url" "$(cat $W/opened.log 2>/dev/null)"

CR=$(count "git screen: hub, checkout refused")
key shift+c
waitlog "git screen: hub, checkout refused" $((CR+1)) && ok "C on a repository with changes: refused before asking" || bad "hub dirty" "$(grep "git screen:" $W/gui.log | tail -3)"
[ "$(grep -c 'pr checkout' $HLOG)" = 0 ] && ok "the refused checkout ran no gh pr checkout" || bad "hub dirty run" "$(grep checkout $HLOG)"
shot g4-e2e-3a-checkout-dirty
g $R/alpha checkout -- a.txt
g $R/alpha stash -u -q
[ -z "$(g $R/alpha status --porcelain=v1)" ] && ok "alpha restored and clean outside the screen" || bad "alpha clean" "$(g $R/alpha status --short)"
key Escape
RD=$(count "git screen: 4 read")
key r
waitlog "git screen: 4 read" $((RD+1)) && ok "r: the statuses read again, alpha without changes" || bad "hub reread" "$(grep "git screen:" $W/gui.log | tail -3)"
HP=$(count "git screen: hub, pull requests, 2")
key shift+h
waitlog "git screen: hub, pull requests, 2" $((HP+1)) && ok "H on alpha again before the checkout" || bad "hub alpha 1b" "$(grep "git screen:" $W/gui.log | tail -3)"
CA=$(count "git screen: hub, checkout asked")
key shift+c
waitlog "git screen: hub, checkout asked" $((CA+1)) && ok "C: the checkout is asked first" || bad "hub ask" "$(grep "git screen:" $W/gui.log | tail -3)"
shot g4-e2e-3-checkout-ask
key z
sleep 1
[ "$(grep -c 'pr checkout' $HLOG)" = 0 ] && [ "$(g $R/alpha branch --show-current)" = g3-rb ] && ok "another key cancels: no checkout ran" || bad "hub cancel" "$(grep checkout $HLOG)"
key shift+c
waitlog "git screen: hub, checkout asked" $((CA+2)) && ok "C again: asked again" || bad "hub ask 2" "$(grep "git screen:" $W/gui.log | tail -3)"
CK=$(count "git screen: hub, checked out")
key y
waitlog "git screen: hub, checked out" $((CK+1)) && ok "y: checked out" || bad "hub checkout" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL gh pr checkout 7 --branch hub-pr-7 -R github.com/example-org/example-repo @ $R/alpha @ 1 1 0 @ 0" $HLOG && ok "gh pr checkout 7 ran in alpha into the fixed branch hub-pr-7 with the host-qualified -R" || bad "checkout argv" "$(grep checkout $HLOG)"
until_eq "g $R/alpha branch --show-current" "echo hub-pr-7" && ok "alpha is on the checked out branch" || bad "checkout branch" "$(g $R/alpha branch --show-current)"
shot g4-e2e-4-checked-out
g $R/alpha switch -q main
CR=$(count "git screen: hub, checkout refused")
key Down
key shift+c
key y
waitlog "git screen: hub, checkout refused" $((CR+1)) && ok "a failing checkout of pull request 8: refused, the screen stays" || bad "hub fail" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL gh pr checkout 8 --branch hub-pr-8 -R github.com/example-org/example-repo @ $R/alpha @ 1 1 0 @ 0" $HLOG && ok "gh pr checkout 8 ran with the fixed branch name" || bad "checkout 8 argv" "$(grep checkout $HLOG)"
[ "$(g $R/alpha branch --show-current)" = main ] && [ -z "$(g $R/alpha branch --list hub-pr-8)" ] && ok "the failed checkout left alpha on main and made no branch" || bad "checkout 8 branch" "$(g $R/alpha branch --show-current)"
shot g4-e2e-4a-checkout-failed

key Escape
key Down; key Down
HP=$(count "git screen: hub, pull requests, 2")
key shift+h
waitlog "git screen: hub, pull requests, 2" $((HP+1)) && ok "H on beta: the GHE host named by the setting goes to gh" || bad "hub beta" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL gh pr list -R ghe.example.invalid/team/proj --state open --limit 30 --json number,title,author,headRefName,isDraft,updatedAt,url @ $R/beta @ 1 1 0 @ 0" $HLOG && ok "the GHE list ran with HOST/PATH in beta" || bad "ghe argv" "$(cat $HLOG)"
shot g4-e2e-5-ghe
HM=$(count "git screen: hub, merge requests, 1")
key s
waitlog "git screen: hub, merge requests, 1" $((HM+1)) && ok "s: the next hub remote, its merge request listed" || bad "hub next" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL glab mr list -R gitlab.com/grp/sub/proj --per-page 30 --output json @ $R/beta @ 1 1 0 @ 0" $HLOG && ok "glab ran with the exact merge request arguments" || bad "glab argv" "$(cat $HLOG)"
shot g4-e2e-6-merge-requests
HI=$(count "git screen: hub, issues, 0")
key i
waitlog "git screen: hub, issues, 0" $((HI+1)) && ok "i: GitLab issues, none" || bad "hub glab issues" "$(grep "git screen:" $W/gui.log | tail -3)"
grep -Fxq "CALL glab issue list -R gitlab.com/grp/sub/proj --per-page 30 --output json @ $R/beta @ 1 1 0 @ 0" $HLOG && ok "glab issue list ran with the exact arguments" || bad "glab issues argv" "$(cat $HLOG)"
shot g4-e2e-7-no-issues

key Escape
key Down
NL=$(wc -l < $HLOG)
HR=$(count "git screen: hub, no remote")
key shift+h
waitlog "git screen: hub, no remote" $((HR+1)) && ok "H on gamma: no hub remote" || bad "hub none" "$(grep "git screen:" $W/gui.log | tail -3)"
[ "$(wc -l < $HLOG)" = "$NL" ] && ok "nothing was run for the repository without a hub remote" || bad "hub none run" "$(tail -2 $HLOG)"
shot g4-e2e-8-no-remote

key Escape
key Up; key Up; key Up
HP=$(count "git screen: hub, pull requests, 2")
key shift+h
waitlog "git screen: hub, pull requests, 2" $((HP+1)) && ok "H on alpha again" || bad "hub alpha 2" "$(grep "git screen:" $W/gui.log | tail -3)"
HT=$(count "git screen: pull request in a new tab; the screen closed")
key n
waitlog "git screen: pull request in a new tab; the screen closed" $((HT+1)) && ok "n: a pull request tab opened, the screen closed" || bad "hub new" "$(grep "git screen:" $W/gui.log | tail -3)"
until_eq "grep -c '^CALL gh pr create @ $R/alpha @' $HLOG" "echo 1" && ok "the tab ran gh pr create in alpha" || bad "hub create" "$(tail -3 $HLOG)"
shot g4-e2e-9-create-tab
[ -z "$(grep -vE '^CALL (gh (pr list|issue list|pr checkout|pr create)|glab (mr list|issue list)) ' $HLOG)" ] && [ "$(grep -c 'pr checkout' $HLOG)" = 2 ] && [ "$(grep -c 'create' $HLOG)" = 1 ] && ok "only list, two checkout and one create commands ran on the hubs" || bad "hub commands" "$(cat $HLOG)"
[ "$(grep -vc '^pr create ' $W/hubenv.log)" -ge 8 ] && [ -z "$(grep -v '^pr create ' $W/hubenv.log | grep -v ' 0$')" ] && ok "the stray GH_HOST reached no list or checkout call of the fakes" || bad "gh host env" "$(cat $W/hubenv.log)"
[ "$(grep -c ' auth' $HLOG)" = 0 ] && ok "no auth argument in the whole argument log" || bad "auth argv 2" "$(grep ' auth' $HLOG)"
grep "git screen:" $W/gui.log | grep -qE 'alpha|beta|gamma|side|other|g3-|origin|example|grp|ghe|hub-pr|github|gitlab|'"$R" && bad "log 6" "$(grep "git screen:" $W/gui.log | grep -E 'alpha|side|other|g3-|origin|example|grp|ghe|hub-pr|github|gitlab' | head -2)" || ok "the hub lines name no repository, remote, host, branch or folder"
[ "$(g $R/origin.git for-each-ref)" = "$OS" ] && [ -z "$(g $R/alpha for-each-ref refs/remotes/hub)" ] && [ -z "$(g $R/beta for-each-ref refs/remotes)" ] && ok "origin is untouched and the hub remotes were never fetched" || bad "origin" "$(g $R/origin.git for-each-ref)"

kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL gitrun: $P passed, $F failed"
exit $((F > 0))
