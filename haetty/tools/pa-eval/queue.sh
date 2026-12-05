#!/usr/bin/env bash
# PA evaluation: run and score a list of runs one after another in one slot (each run then its score, one heavy slot
# held for the whole list).
#   tools/pa-eval/queue.sh SLOT-NAME TASK:COND:N…      e.g. queue.sh slot2 osc7:C:1 lesson-rule:A:1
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
