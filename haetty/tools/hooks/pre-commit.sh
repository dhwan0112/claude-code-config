#!/usr/bin/env bash
set -u
msg=${1:-}
[ -z "$msg" ] || [ ! -f "$msg" ] || msg=$(cd "$(dirname "$msg")" && pwd)/$(basename "$msg")
top=$(git rev-parse --show-toplevel 2> /dev/null) || exit 0
[ -z "${GIT_DIR:-}" ] || export GIT_WORK_TREE=$top
cd "$top/haetty" 2> /dev/null || exit 0
staged=()
while IFS= read -r -d '' f; do staged+=("$f"); done < <(git diff --cached --name-only -z --diff-filter=ACMR --relative -- .)
[ ${#staged[@]} -gt 0 ] || exit 0
if ! git diff --quiet -- .; then
  echo "pre-commit: haetty/ has unstaged changes, and the checks read the working tree: stage or stash them first"
  git diff --name-only -- . | head -10
  exit 1
fi
rust=0 rules=0 shells=()
for f in "${staged[@]}"; do
  case "$f" in *.rs | Cargo.toml | */Cargo.toml | Cargo.lock | .cargo/* | rustfmt.toml | clippy.toml) rust=1 ;; esac
  case "$f" in *.sh) shells+=("$f") ;; docs/RULES.md) rules=1 ;; esac
done
fail=0
echo "== pre-commit: no comments in code"
bash tools/check-comments.sh || fail=1
if [ ${#shells[@]} -gt 0 ]; then
  sc=${HAETTY_SHELLCHECK:-shellcheck}
  echo "== pre-commit: shellcheck, ${#shells[@]} staged script(s)"
  if ! command -v "$sc" > /dev/null; then
    echo "shellcheck is not installed (Ubuntu: sudo apt install shellcheck)"
    fail=1
  elif ! "$sc" -S warning -x -P SCRIPTDIR -- "${shells[@]}"; then
    fail=1
  fi
fi
if [ $rules = 1 ]; then
  echo "== pre-commit: the count at the end of docs/RULES.md"
  py=
  for p in ${HAETTY_PYTHON:+"$HAETTY_PYTHON"} python3 python; do
    "$p" -I -c 'import sys; sys.exit(sys.version_info[0] != 3)' > /dev/null 2>&1 < /dev/null && { py=$p; break; }
  done
  if [ -z "$py" ]; then
    echo "no Python 3 that runs: the count is not checked here (the gate checks it)"
  elif ! git show :./docs/RULES.md | "$py" -I tools/check-docs.py --rules-count; then
    fail=1
  fi
fi
if [ $rust = 1 ]; then
  bash tools/heavy.sh --label "pre-commit fmt+clippy $PWD" -- env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_PREFIX bash tools/hooks/cargo-checks.sh commit || fail=1
fi
echo "== pre-commit: protected areas"
bash tools/hooks/protected.sh "$msg" || fail=1
[ $fail = 0 ] || echo "pre-commit: NOT COMMITTED. Fix what is listed and commit again; never git commit --no-verify."
exit $fail
