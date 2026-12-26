#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
R=$HAETTY_RUN/repo
P=$R/haetty
mkdir -p "$P/tools" "$P/src/sub" "$P/other"
git -C "$R" init -q . && git -C "$R" config user.name t && git -C "$R" config user.email t@t
G="git -c commit.gpgsign=false"
chk() { ( cd "$P" && bash "$here/check-protected.sh" "$@" ) > "$HAETTY_RUN/out" 2>&1; rc=$?; }
ok() {
  local want=$1 desc=$2 pat=$3
  if [ "$rc" = "$want" ] && grep -qF -- "$pat" "$HAETTY_RUN/out"; then pass=$((pass + 1)); echo "PASS $desc"
  else fail=$((fail + 1)); echo "FAIL $desc: rc $rc, wanted $want and \"$pat\""; cat "$HAETTY_RUN/out"; fi
}
cm() { ( cd "$R" && git add -A . && $G commit -q --allow-empty -m "$1" ) && git -C "$R" rev-parse HEAD; }
set_list() { printf '%s\n' "$@" > "$P/tools/protected-paths"; }
PH="(protected area, approved (the person, 2026-12-20: \"yes\"))"
DS="(DESIGN §2 change, approved (the person))"

echo a > "$P/other/a.txt"
c0=$(cm "a commit before the list")
chk "$c0"
ok 0 "a commit whose tree has no list is not judged" "not judged, no tools/protected-paths"

echo b > "$P/src/lib.rs"
c1=$(cm "a commit still without a list")
chk "$c1"
ok 0 "a later commit without a list and without a listed path is not judged either" "not judged"

cp "$here/check-protected.sh" "$P/tools/"
set_list src/lib.rs src/sub/ tools/known
c2=$(cm "add the list")
chk "$c2"
ok 1 "adding the list and the script is a protected change without the phrase" "(+1 more) changed without"
c2m=$(printf 'add the list\n\n%s\n' "$PH")
git -C "$R" commit -q --amend -m "$c2m"; c2=$(git -C "$R" rev-parse HEAD)
chk "$c2"
ok 0 "adding the list with the phrase passes" "approval phrase"

echo c > "$P/other/b.txt"
c3=$(cm "untouched")
chk "$c3"
ok 0 "a commit that touches no listed path passes" "none of 1 changed file(s) is listed"

echo d >> "$P/src/lib.rs"
c4=$(cm "touch a listed file without the phrase")
chk "$c4"
ok 1 "a listed file without the phrase fails" "src/lib.rs changed without"

echo e >> "$P/src/lib.rs"
c5=$(cm "touch a listed file

$PH")
chk "$c5"
ok 0 "a listed file with the protected-area phrase passes" "approval phrase"

echo f >> "$P/src/sub/deep.rs"
c6=$(cm "touch a file below a listed folder $DS")
chk "$c6"
ok 0 "a file below a listed folder with the DESIGN §2 phrase passes" "approval phrase"

echo g >> "$P/src/sub/deep.rs"
c7=$(cm "touch a file below a listed folder")
chk "$c7"
ok 1 "a file below a listed folder without the phrase fails" "src/sub/deep.rs changed without"

echo h >> "$P/src/sub2.rs"
c8=$(cm "a name that only starts like the listed folder")
chk "$c8"
ok 0 "src/sub2.rs is not below src/sub/" "none of 1 changed file(s) is listed"

echo i >> "$P/src/lib.rs"
c9=$(cm "the phrase without a reason: protected area, approved")
chk "$c9"
ok 1 "the phrase without a parenthesis and a reason fails" "changed without"

echo j >> "$P/src/lib.rs"
c10=$(cm "the phrase with an empty parenthesis: protected area, approved ()")
chk "$c10"
ok 1 "the phrase with an empty parenthesis fails" "changed without"

set_list src/lib.rs src/sub/ tools/known other/a.txt
c11=$(cm "list changed")
chk "$c11"
ok 1 "changing the list fails without the phrase" "tools/protected-paths"

echo k >> "$P/tools/check-protected.sh"
c12=$(cm "the script changed")
chk "$c12"
ok 1 "changing the check script fails without the phrase" "tools/check-protected.sh"
cp "$here/check-protected.sh" "$P/tools/"

git -C "$R" mv haetty/other/a.txt haetty/other/moved.txt
c13=$(cm "rename out of a listed path")
chk "$c13"
ok 1 "a rename out of a listed path fails (the old name counts)" "other/a.txt (+1 more) changed without"

git -C "$R" mv haetty/other/b.txt haetty/src/sub/b.txt
c14=$(cm "rename into a listed folder")
chk "$c14"
ok 1 "a rename into a listed folder fails (the new name counts)" "src/sub/b.txt changed without"

git -C "$R" mv haetty/other/moved.txt haetty/other/moved2.txt
c15=$(cm "rename between unlisted paths")
chk "$c15"
ok 0 "a rename between unlisted paths passes" "none of 2 changed file(s) is listed"

git -C "$R" rm -q haetty/tools/protected-paths
c16=$(cm "delete the list")
chk "$c16"
ok 1 "deleting the list fails without the phrase" "tools/protected-paths"

echo l >> "$P/src/lib.rs"
c17=$(cm "a listed file in a tree whose list was deleted")
chk "$c17"
ok 0 "after the list is gone a commit is not judged" "not judged"

set_list src/lib.rs
cm "list for the merge" > /dev/null
git -C "$R" checkout -q -b side
echo m >> "$P/src/lib.rs"
s1=$(cm "side: a listed file without the phrase")
git -C "$R" checkout -q -
echo n >> "$P/other/c.txt"
cm "main side" > /dev/null
( cd "$R" && $G merge -q --no-ff side -m "merge side" > /dev/null 2>&1 )
mg=$(git -C "$R" rev-parse HEAD)
chk "$mg"
ok 0 "a merge is judged through its own commits" "a merge"
chk "$s1"
ok 1 "the merged branch's own commit is judged" "src/lib.rs changed without"

printf 'plain\n' > "$HAETTY_RUN/msg-no"
printf 'subject\n\n%s\n' "$PH" > "$HAETTY_RUN/msg-yes"
set_list src/lib.rs src/sub/
cm "list back" > /dev/null
chk --message "$HAETTY_RUN/msg-no"
ok 0 "message mode: a clean tree has nothing changed" "nothing changed"
echo p >> "$P/other/c.txt"
chk --message "$HAETTY_RUN/msg-no"
ok 0 "message mode: an unlisted working-tree change passes" "none of 1 changed file(s) is listed"
echo q >> "$P/src/lib.rs"
chk --message "$HAETTY_RUN/msg-no"
ok 1 "message mode: a listed working-tree change without the phrase is refused" "NOT COMMITTED"
chk --message "$HAETTY_RUN/msg-yes"
ok 0 "message mode: the same change with the phrase passes" "approval phrase"
git -C "$R" add -A .
chk --message "$HAETTY_RUN/msg-no"
ok 1 "message mode: a staged listed change is refused too" "src/lib.rs changed without"
git -C "$R" reset -q
git -C "$R" checkout -q -- haetty/src/lib.rs
echo r > "$P/src/sub/new.rs"
chk --message "$HAETTY_RUN/msg-no"
ok 1 "message mode: a new untracked file below a listed folder is refused" "src/sub/new.rs changed without"
rm "$P/src/sub/new.rs"
echo s >> "$R/outside.txt"
chk --message "$HAETTY_RUN/msg-no"
ok 0 "message mode: a change outside the project folder is not seen" "none of 1 changed file(s) is listed"
chk --message "$HAETTY_RUN/missing"
ok 2 "message mode: a missing message file is a usage error" "no message file"
chk nosuchcommit
ok 2 "an unknown commit is a usage error" "no commit"
chk
ok 2 "no argument is a usage error" "usage"

cp "$here/protected-paths" "$P/tools/protected-paths"
mkdir -p "$P/crates/haetty-daemon/src"
echo t > "$P/crates/haetty-daemon/src/roles.rs"
cm "the real list and the role-check file $PH" > /dev/null
echo u >> "$P/crates/haetty-daemon/src/roles.rs"
c18=$(cm "a change of the IPC role checks")
chk "$c18"
ok 1 "the real list names the IPC role checks' file: a change without the phrase fails" "crates/haetty-daemon/src/roles.rs changed without"

echo "TOTAL check-protected: $pass passed, $fail failed"
[ "$fail" = 0 ]
