#!/usr/bin/env bash
# Self-test of tools/worktree-claim.sh and of the door in tools/heavy.sh, on a throwaway repository of the test run with
# one linked worktree, a space in its path (copies of both scripts under haetty/tools, as in the real tree; no real
# worktree is claimed): a worktree without a claim behaves as before; the holder's name passes; a second name and no
# name are refused, and the refusal says since when it is claimed and how it is taken over, but never the holder's name
# (only status shows it), not even to a replaced start that comes back after a take-over; a linked worktree has a
# claim of its own; a claim not seen for three hours is reported as stale and still lets nobody else in; a take-over
# needs a reason and logs it with the old holder, and the replaced start is refused when it comes back; a release
# frees the worktree; a name an earlier start used is refused. The door: heavy.sh refuses a job under another name or
# none (exit 3, the job does not run), runs the holder's and passes its exit code on, does not ask a nested job or
# --status, and runs as before in an unclaimed worktree, outside any repository, without worktree-claim.sh beside it
# and when that script fails without refusing. Where flock is missing (Git Bash) a stand-in that always gets the lock
# is used: the door is what is tested, not the slots.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-worktree-claim.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
unset GIT_DIR GIT_WORK_TREE HAETTY_CLAIM HAETTY_CLAIM_STALE_MIN HAETTY_HEAVY_SLOT
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
O=$HAETTY_RUN/out
run() {
  local want=$1 pat=$2 what=$3 rc
  shift 3
  "$@" > "$O" 2>&1
  rc=$?
  ok "$([ $rc = "$want" ] && grep -q -- "$pat" "$O" && echo 1 || echo 0)" "exit $rc: $what"
}
quiet() {
  local what=$1 rc
  shift
  "$@" > "$O" 2>&1
  rc=$?
  ok "$([ $rc = 0 ] && [ ! -s "$O" ] && echo 1 || echo 0)" "exit $rc, $(wc -c < "$O") bytes said: $what"
}
unnamed() { ok "$(! grep -qF -e "'$1'" -e "=$1" "$O" && echo 1 || echo 0)" "... and the refusal does not name the holder '$1'"; }
R=$HAETTY_RUN/repo W="$HAETTY_RUN/lane two" P=$HAETTY_RUN/plain/tools A=$HAETTY_RUN/alone
git init -q "$R" && git -C "$R" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q --allow-empty -m base \
  && git -C "$R" worktree add -q -b lane "$W" > /dev/null 2>&1 || { echo "FAIL setup: the throwaway repository"; exit 1; }
for d in "$R/haetty/tools" "$W/haetty/tools" "$P"; do
  mkdir -p "$d" && cp "$here/worktree-claim.sh" "$here/heavy.sh" "$d/" || { echo "FAIL setup: $d"; exit 1; }
done
mkdir -p "$A" && cp "$here/heavy.sh" "$A/" || { echo "FAIL setup: $A"; exit 1; }
C=$R/haetty/tools/worktree-claim.sh L=$W/haetty/tools/worktree-claim.sh H=$R/haetty/tools/heavy.sh
log=$R/.git/haetty-claim.log
adm=$(sed -n 's/^gitdir: //p' "$W/.git" | tr -d '\r')
adm=${adm##*/}

quiet "no claim: check passes and says nothing" bash "$C" check
run 0 " is free$" "no claim: status says free" bash "$C" status
run 0 "'one' holds .*HAETTY_CLAIM=one$" "claim one" bash "$C" claim one first helper
run 0 "claimed by 'one' since .*last seen 0 min ago; note: first helper$" "status: the holder, since when, last seen, its note" bash "$C" status
quiet "the holder's name passes" env HAETTY_CLAIM=one bash "$C" check
run 1 "name 'two' is not the holder's" "a second name is refused" env HAETTY_CLAIM=two bash "$C" check
unnamed one
run 1 "gave no name" "no name is refused in a claimed worktree" bash "$C" check
ok "$(grep -q " is claimed since .*, last seen 0 min ago$" "$O" && grep -q "take-over NEWNAME REASON" "$O" && echo 1 || echo 0)" "the refusal says since when it is claimed and how it is taken over"
unnamed one
run 1 "the worktree is taken" "claim two is refused while one holds the worktree" bash "$C" claim two
unnamed one
run 1 "the worktree is taken" "a second claim under the holder's own name is refused too (one claim per start)" bash "$C" claim one
quiet "the linked worktree is not claimed with it" bash "$L" check
run 0 "'lane-a' holds " "the linked worktree is claimed on its own" bash "$L" claim lane-a
run 1 "name 'one' is not the holder's" "the main checkout's holder is refused in the linked worktree" env HAETTY_CLAIM=one bash "$L" check
unnamed lane-a
printf 'gitdir: ../repo/.git/worktrees/%s\n' "$adm" > "$W/.git"
run 0 "claimed by 'lane-a'" "a linked worktree whose .git file names a relative path is found too" bash "$L" status

touch -d '3 hours ago' "$R/.git/haetty-claim"
run 0 "last seen 18[0-9] min ago (stale: over 120 min" "a claim not seen for three hours is reported as stale" bash "$C" status
run 1 "(stale: over 120 min" "age lets nobody in: another name is still refused, and told the claim is stale" env HAETTY_CLAIM=two bash "$C" check
unnamed one
quiet "the stale claim's holder still passes" env HAETTY_CLAIM=one bash "$C" check
bash "$C" status > "$O" 2>&1
ok "$(grep -q "last seen 0 min ago" "$O" && ! grep -q stale "$O" && echo 1 || echo 0)" "the holder's command counts as seen: no longer stale"

run 2 "^usage: " "a take-over without a reason is refused" bash "$C" take-over two
run 0 "'two' holds " "a take-over with a reason" bash "$C" take-over two one was cut off at 13:19
said=$(awk -F'\t' '$2 == "take-over" && $3 == "two" { print $4 }' "$log")
ok "$(grep -qx "from 'one' (since .*, last seen 0 min ago): one was cut off at 13:19" <<< "$said" && echo 1 || echo 0)" "the log has the take-over, the old holder and the reason"
run 1 "name 'one' is not the holder's" "the replaced start comes back: refused" env HAETTY_CLAIM=one bash "$C" check
unnamed two
quiet "the new holder passes" env HAETTY_CLAIM=two bash "$C" check
run 1 "who is not the holder" "a release by another name is refused" bash "$C" release one
unnamed two
run 0 "'two' released " "the holder releases" bash "$C" release two
quiet "released: a command without a name passes again" bash "$C" check
run 1 "used by an earlier start" "a name an earlier start used here is refused for a new claim" bash "$C" claim one
run 1 "used by an earlier start" "... and for a take-over" bash "$C" take-over two again
run 2 "^usage: " "a name with a space or a slash is refused" bash "$C" claim "a/b"
run 0 "'three' holds " "a new name claims the free worktree" bash "$C" claim three
ok "$(cut -f2 "$log" | sort | uniq -c | tr -s ' ' | paste -sd, | grep -qx " 2 claim, [0-9]* refused, 1 release, 1 take-over" && echo 1 || echo 0)" "the log: two claims, the refusals, one release, one take-over"
outside=1
bash "$P/worktree-claim.sh" status 2>&1 | grep -q "no git directory above " || {
  outside=0
  echo "SKIP the cases outside any repository: $HAETTY_RUN lies inside a git checkout, whose worktree is never claimed here"
}
if [ $outside = 1 ]; then
  quiet "a copy outside any repository: check passes" env HAETTY_CLAIM=x bash "$P/worktree-claim.sh" check
  run 2 "no git directory above " "... and nothing can be claimed there" bash "$P/worktree-claim.sh" claim x
fi

export HAETTY_HEAVY_DIR=$HAETTY_RUN/heavy HAETTY_HEAVY_SLOTS=2
if ! command -v flock > /dev/null; then
  mkdir -p "$HAETTY_RUN/bin" && printf '#!/bin/sh\nexit 0\n' > "$HAETTY_RUN/bin/flock" && chmod +x "$HAETTY_RUN/bin/flock"
  PATH=$(cd "$HAETTY_RUN/bin" && pwd):$PATH
  command -v flock > /dev/null || { echo "FAIL setup: the stand-in flock is not found on PATH"; exit 1; }
  echo "no flock here: a stand-in that always gets the lock (the door is tested, not the slots)"
fi
M=$HAETTY_RUN/ran
run 3 "gave no name" "heavy.sh in the claimed worktree: a job without a name is refused" bash "$H" --label door -- touch "$M"
unnamed three
ok "$([ ! -e "$M" ] && echo 1 || echo 0)" "... and did not run"
run 3 "name 'two' is not the holder's" "heavy.sh: a job under another name is refused" env HAETTY_CLAIM=two bash "$H" --label door -- touch "$M"
ok "$([ ! -e "$M" ] && echo 1 || echo 0)" "... and did not run"
ok "$([ ! -e "$HAETTY_HEAVY_DIR/heavy.log" ] && echo 1 || echo 0)" "a refused job took no slot"
env HAETTY_CLAIM=three bash "$H" --label door -- sh -c "touch '$M'; exit 7" > "$O" 2>&1
rc=$?
ok "$([ $rc = 7 ] && [ -e "$M" ] && echo 1 || echo 0)" "heavy.sh: the holder's job runs and its exit code is passed on (exit $rc)"
run 0 "^nested$" "heavy.sh: a job nested in a slot is not asked again" env HAETTY_HEAVY_SLOT=1 bash "$H" --label door -- echo nested
run 0 "^heavy slots " "heavy.sh --status is not refused" bash "$H" --status
run 3 "name 'three' is not the holder's" "heavy.sh in the linked worktree asks that worktree's claim" env HAETTY_CLAIM=three bash "$W/haetty/tools/heavy.sh" --label door -- true
unnamed lane-a
run 0 "'lane-a' released " "the linked worktree is released" bash "$L" release lane-a
run 0 "^ran$" "heavy.sh in a worktree without a claim runs a job without a name, as before" bash "$W/haetty/tools/heavy.sh" --label door -- echo ran
[ $outside = 0 ] || run 0 "^ran$" "heavy.sh outside any repository runs as before" bash "$P/heavy.sh" --label door -- echo ran
run 0 "^ran$" "heavy.sh without worktree-claim.sh beside it runs as before" bash "$A/heavy.sh" --label door -- echo ran
printf '#!/bin/sh\nexit 2\n' > "$A/worktree-claim.sh"
run 0 "^ran$" "heavy.sh runs as before when the worktree-claim.sh beside it fails without refusing (exit 2)" bash "$A/heavy.sh" --label door -- echo ran
: > "$R/.git/worktrees/$adm/haetty-claim"
run 1 "gave no name" "a claim file without a name lets nobody in" bash "$L" check
run 0 "'four' holds " "... until it is taken over" bash "$L" take-over four the claim file was empty
echo "TOTAL worktree-claim: $pass passed, $fail failed"
[ $fail = 0 ]
