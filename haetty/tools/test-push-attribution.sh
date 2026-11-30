#!/usr/bin/env bash
# Self-test of the attribution refusal in tools/stage/push.sh (rule 43; lesson L2): a push whose unpushed commits name an
# AI co-author or generator is refused and origin does not move; a clean commit is pushed. Runs the push.sh of this
# checkout against a scratch bare remote in the run directory, never the real origin.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-push-attribution.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
unset GIT_DIR GIT_WORK_TREE
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }

# mk NAME: a repo with one commit on main, pushed to a bare origin next to it; its tree has push.sh and what it sources.
mk() {
  local d=$HAETTY_RUN/$1
  git init -q -b main "$d/repo" && git init -q --bare "$d/origin.git" || return 1
  mkdir -p "$d/repo/haetty/tools/stage" || return 1
  cp "$here/stage/push.sh" "$d/repo/haetty/tools/stage/push.sh" || return 1
  cp "$here/machine.sh" "$d/repo/haetty/tools/machine.sh" || return 1
  printf '#!/bin/sh\nexit 0\n' > "$d/repo/haetty/tools/check-range.sh" && chmod +x "$d/repo/haetty/tools/check-range.sh" || return 1
  cd "$d/repo" && git add -A && git -c user.name=t -c user.email=t@example.invalid commit -q -m base \
    && git remote add origin "$d/origin.git" && git push -q origin main
}

# commit NAME MESSAGE: one more commit on main of the scratch repo.
commit() {
  cd "$HAETTY_RUN/$1/repo" && echo "$2" >> f.txt && git add f.txt \
    && git -c user.name=t -c user.email=t@example.invalid commit -q -m "change $2" -m "$3"
}

# push NAME: runs push.sh there; prints its exit status, and its output goes to $HAETTY_RUN/NAME.out.
push() {
  (cd "$HAETTY_RUN/$1/repo" && HAETTY_REPO="$HAETTY_RUN/$1/repo" HAETTY_DROPBOX= bash haetty/tools/stage/push.sh) \
    > "$HAETTY_RUN/$1.out" 2>&1
  echo $?
}
origin_main() { git --git-dir="$HAETTY_RUN/$1/origin.git" rev-parse main; }
head_of() { git -C "$HAETTY_RUN/$1/repo" rev-parse HEAD; }

# 1. An unpushed commit with a Claude co-author line: refused, origin unchanged.
mk attr || { echo "FAIL setup: attr"; exit 1; }
commit attr "feature" "Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>" || { echo "FAIL setup: commit attr"; exit 1; }
pending=$(git -C "$HAETTY_RUN/attr/repo" log origin/main..HEAD --oneline | wc -l)
ok "$(t=0; [ "$pending" = 1 ] && t=1; echo $t)" "setup: one unpushed commit carries the co-author line"
before=$(origin_main attr)
rc=$(push attr)
after=$(origin_main attr)
r=0; [ "$rc" != 0 ] && [ "$after" = "$before" ] && grep -q 'NOT PUSHED' "$HAETTY_RUN/attr.out" && r=1
ok "$r" "attributed commit: push refused (exit $rc), origin main unchanged"

# 2. A clean unpushed commit: pushed.
mk clean || { echo "FAIL setup: clean"; exit 1; }
commit clean "feature" "Plain body, no attribution." || { echo "FAIL setup: commit clean"; exit 1; }
rc=$(push clean)
ok "$(t=0; [ "$rc" = 0 ] && [ "$(origin_main clean)" = "$(head_of clean)" ] && t=1; echo $t)" "clean commit: pushed (exit $rc)"

echo "pass=$pass fail=$fail"
[ "$fail" = 0 ]
