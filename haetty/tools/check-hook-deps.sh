#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
dir=${1:-crates/haetty-cc/src}
[ -d "$dir" ] || { echo "hook deps: no folder $dir"; exit 2; }
pat='(^|[^[:alnum:]_])jq([^[:alnum:]_]|$)|flock|lockf|XDG_CACHE_HOME|cache_dir|cache_file|cache_path|\.cache/|/cache/|cache\.(json|txt|db|tmp|lock)'
out=$(find "$dir" -name '*.rs' -print0 | LC_ALL=C sort -z | xargs -0 grep -nE -- "$pat" /dev/null)
if [ -n "$out" ]; then
  printf '%s\n' "$out" | head -20
  echo "hook deps: a hook is the same executable (RULES #12): no jq, no flock, no cache file in $dir"
  exit 1
fi
echo "hook deps: no jq, flock or cache file in $dir ($(find "$dir" -name '*.rs' | wc -l) files)"
