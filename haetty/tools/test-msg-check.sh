#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
r=$HAETTY_RUN/repo; git init -q "$r" && git -C "$r" config user.name t && git -C "$r" config user.email t@example.invalid
judge() {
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
mkdir -p "$r/haetty/docs"
log() { printf '%s' "$1" > "$r/haetty/docs/CHANGELOG.md"; }
branch() { git -C "$r" symbolic-ref HEAD "refs/heads/$1"; }
log $'# Changelog\n\n## After 0.10.0: a fix (2026-12-19)\n\n- The repaint after unmap (#7) `abc1234`.\n\n## 0.10.0\n\n- Older (#5).\n'
branch haetty/issue-7
judge 0 "an issue branch: the message ends with Fixes #7 and the top section has (#7)" $'Fix the repaint\n\nWhy.\n\nFixes #7' X=1
judge 0 "Fixes #7 followed by blank lines and comment lines still ends the message" $'Fix the repaint\n\nFixes #7\n\n# Please enter the commit message\n#\n' X=1
judge 1 "an issue branch: no Fixes line" $'Fix the repaint\n\nWhy.' X=1
judge 1 "an issue branch: Fixes #8 is another issue" $'Fix the repaint\n\nFixes #8' X=1
judge 1 "an issue branch: Fixes #7 not on the last line" $'Fix the repaint\n\nFixes #7\n\nChecked: the gate.' X=1
judge 1 "an issue branch: Fixes #70 is not Fixes #7" $'Fix the repaint\n\nFixes #70' X=1
log $'# Changelog\n\n## After 0.10.0: a fix (2026-12-19)\n\n- The repaint after unmap.\n\n## 0.10.0\n\n- Older (#7).\n'
judge 1 "an issue branch: the (#7) is only in an older section of the CHANGELOG" $'Fix the repaint\n\nFixes #7' X=1
log $'# Changelog\n\n## After 0.10.0: a fix (2026-12-19)\n\n- The repaint (#70).\n'
judge 1 "an issue branch: (#70) is not (#7)" $'Fix the repaint\n\nFixes #7' X=1
rm "$r/haetty/docs/CHANGELOG.md"
judge 1 "an issue branch: no CHANGELOG at all" $'Fix the repaint\n\nFixes #7' X=1
log $'# Changelog\n\n## After 0.10.0: a fix (2026-12-19)\n\n- The repaint (#7).\n'
branch haetty/issue-7-repaint
judge 1 "a branch issue-7-repaint is issue 7 as well: no Fixes line" $'Fix the repaint' X=1
judge 0 "a branch issue-7-repaint: Fixes #7" $'Fix the repaint\n\nFixes #7' X=1
branch haetty/BB
judge 0 "a stage branch that is no issue: no Fixes line needed" $'Fix the repaint\n\nWhy.' X=1
branch haetty/issues-notes
judge 0 "haetty/issues-notes is no issue branch" $'Notes' X=1
git -C "$r" commit -q --allow-empty -m x && git -C "$r" checkout -q --detach
judge 0 "a detached HEAD: no Fixes line needed" $'Notes' X=1
echo "TOTAL msg-check: $pass passed, $fail failed"
[ "$fail" = 0 ]
