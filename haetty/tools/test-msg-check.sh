#!/usr/bin/env bash
# Self-test of tools/stage/msg-check.sh (RULES #43): co-author and generator lines are refused, another author is
# refused, a plain message by the configured user passes. Runs in a scratch repository in the run directory.
#   HAETTY_TEST_TMP=/tmp/haetty-test tools/test-msg-check.sh
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
unset GIT_DIR GIT_WORK_TREE GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL
pass=0 fail=0
r=$HAETTY_RUN/repo; git init -q "$r" && git -C "$r" config user.name t && git -C "$r" config user.email t@example.invalid
judge() { # WANT_EXIT DESC MESSAGE [ENV…]
  local want=$1 desc=$2 msg=$3; shift 3
  printf '%s\n' "$msg" > "$HAETTY_RUN/m.txt"
  (cd "$r" && env "$@" bash "$here/stage/msg-check.sh" "$HAETTY_RUN/m.txt") > "$HAETTY_RUN/out.txt" 2>&1; local got=$?
  if [ "$got" = "$want" ]; then pass=$((pass + 1)); echo "PASS exit $want: $desc"; else fail=$((fail + 1)); echo "FAIL $desc: exit $got"; cat "$HAETTY_RUN/out.txt"; fi
}
judge 0 "a plain message by the configured user" $'Subject\n\nWhy it changed.' X=1
judge 1 "a Co-Authored-By line" $'Subject\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>' X=1
judge 1 "a lower-case co-authored-by line" $'Subject\n\nco-authored-by: someone <a@b.c>' X=1
judge 1 "a Claude-Session line" $'Subject\n\nClaude-Session: https://claude.ai/code/session_x' X=1
judge 1 "a generated-with line" $'Subject\n\nGenerated with a tool' X=1
judge 1 "another author" $'Subject' GIT_AUTHOR_EMAIL=other@example.invalid
judge 1 "another committer" $'Subject' GIT_COMMITTER_EMAIL=other@example.invalid
judge 1 "an empty message file" '' X=1
echo "TOTAL msg-check: $pass passed, $fail failed"
[ "$fail" = 0 ]
