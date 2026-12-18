#!/usr/bin/env bash
f=${1:?usage: msg-check.sh MSGFILE}
grep -q "[^[:space:]]" "$f" 2>/dev/null || { echo "NOT COMMITTED: empty or missing message file $f"; exit 1; }
if grep -qiE 'co-authored|claude-session|generated with|noreply@anthropic' "$f"; then
  echo "NOT COMMITTED: the message names an AI co-author or generator (RULES #43):"
  grep -iE 'co-authored|claude-session|generated with|noreply@anthropic' "$f" | head -3
  exit 1
fi
want=$(git config user.email)
[ -n "$want" ] || { echo "NOT COMMITTED: no git user.email configured"; exit 1; }
case "$(git var GIT_AUTHOR_IDENT 2>/dev/null)" in
  *"<$want>"*) ;;
  *) echo "NOT COMMITTED: the author would not be the configured user <$want> (GIT_AUTHOR_* set?)"; exit 1 ;;
esac
case "$(git var GIT_COMMITTER_IDENT 2>/dev/null)" in
  *"<$want>"*) ;;
  *) echo "NOT COMMITTED: the committer would not be the configured user <$want>"; exit 1 ;;
esac
branch=$(git symbolic-ref --short -q HEAD 2>/dev/null)
case "$branch" in
  haetty/issue-[0-9]*)
    n=${branch#haetty/issue-}; n=${n%%[!0-9]*}
    last=$(grep -v '^#\([[:space:]]\|$\)' "$f" | sed -e 's/[[:space:]]*$//' -e '/^$/d' | tail -1)
    [ "$last" = "Fixes #$n" ] || { echo "NOT COMMITTED: the branch $branch is issue #$n: the message must end with the line \"Fixes #$n\" (RULES #119), it ends with: $last"; exit 1; }
    log=$(git rev-parse --show-toplevel)/haetty/docs/CHANGELOG.md
    [ -f "$log" ] || { echo "NOT COMMITTED: issue #$n: no $log for the line with (#$n) (RULES #120)"; exit 1; }
    awk '/^## / { if (seen) exit; seen = 1; next } seen' "$log" | grep -qF "(#$n)" \
      || { echo "NOT COMMITTED: issue #$n: the top section of docs/CHANGELOG.md has no line with (#$n) (RULES #120)"; exit 1; } ;;
esac
