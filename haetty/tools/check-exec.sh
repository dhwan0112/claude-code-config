#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
bad=0 n=0
for f in $(grep -ohE '\btools/[A-Za-z0-9_-]+\.sh\b' README.md docs/SELF-HOSTING.md | sort -u); do
  [ -f "$f" ] || continue
  n=$((n + 1))
  mode=$(git ls-files -s -- "$f" | cut -d' ' -f1)
  if [ "$mode" != 100755 ]; then
    echo "not executable in git: $f (mode ${mode:-untracked}); fix: git update-index --chmod=+x $f"
    bad=1
  fi
done
[ $bad = 0 ] && echo "exec bits: $n scripts, all executable"
exit $bad
