#!/usr/bin/env bash
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../heavy.sh" --label "pa-eval queue $*" -- bash "$0" "$@"
here=$(cd "$(dirname "$0")" && pwd)
. "$here/common.sh"
slot=$1; shift
for r in "$@"; do
  IFS=: read -r task cond n <<< "$r"
  echo "== $(date +%T) run $task $cond $n"
  bash "$here/run.sh" "$slot" "$task" "$cond" "$n"
  echo "== $(date +%T) score $task $cond $n"
  bash "$here/score.sh" "$slot" "$PA_ROOT/runs/$task-$cond-$n" | grep -P '\t'
done
echo "== $(date +%T) queue done"
