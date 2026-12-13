#!/usr/bin/env bash
# usage: msg-check.sh MSGFILE — refuses a commit message that names an AI co-author or generator, and a commit whose
# author would not be the repository's configured user (RULES #43; c.sh runs it before the gate).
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
