#!/usr/bin/env bash
msg=${1:-}
if [ -n "$msg" ]; then
  [ -f "$msg" ] || { echo "protected area: no message file $msg"; exit 1; }
  msg=$(cd "$(dirname "$msg")" && pwd)/$(basename "$msg")
fi
top=$(git rev-parse --show-toplevel 2> /dev/null) || exit 0
cd "$top/haetty" 2> /dev/null || exit 0
[ -f tools/check-protected.sh ] || exit 0
if git rev-parse -q --verify MERGE_HEAD > /dev/null; then
  echo "protected area: a merge, judged through its own commits"
  exit 0
fi
if [ -n "$msg" ]; then
  exec bash tools/check-protected.sh --message "$msg"
fi
empty=$(mktemp) || exit 1
out=$(bash tools/check-protected.sh --message "$empty" 2>&1)
rc=$?
rm -f "$empty"
[ $rc != 0 ] || exit 0
[ $rc = 1 ] || { echo "$out"; exit $rc; }
if [ -n "${GIT_INDEX_FILE:-}" ]; then
  echo "protected area: a protected file is staged; the commit-msg hook asks the message for the approval phrase"
  exit 0
fi
echo "${out%%$'\n'NOT COMMITTED*}"
echo "protected area: run by hand, pass the message file: tools/hooks/pre-commit.sh MSGFILE"
exit 1
