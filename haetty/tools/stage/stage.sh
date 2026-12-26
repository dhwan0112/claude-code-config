#!/usr/bin/env bash
set -e
S=$(cd "$(dirname "$0")" && pwd); . "$S/../machine.sh"; M=$HAETTY_REPO; WTROOT=$HAETTY_WTROOT; W=$HAETTY_WORK; mkdir -p "$W"
case "$1" in
start)
  NAME=$2; REM=$3
  [ -z "$(git -C $M status --porcelain -- haetty | grep -v -e " haetty/docs/HANDOFF.md$" -e " haetty/.gitignore$")" ] || { echo "main checkout not clean (haetty/)"; exit 1; }
  rm -f $W/current-wt
  mkdir -p $WTROOT
  git -C $M worktree add -q -b haetty/$NAME $WTROOT/$NAME main
  echo "$WTROOT/$NAME/haetty" > $W/current-wt
  echo "worktree: $(cat $W/current-wt)"
  python3 -I - "$M/haetty/docs/HANDOFF.md" "$NAME" "$REM" "${WTROOT/#$HOME/\~}" <<'PY'
import sys, pathlib, re
p = pathlib.Path(sys.argv[1]); s = p.read_text(encoding="utf-8")
s = re.sub(r"\n> \*\*In progress:\*\*.*?\n(?=\n)", "\n", s, flags=re.S)
s = re.sub(r"\n{3,}## 1\. ", "\n\n## 1. ", s)
line =f"\n> **In progress:** stage {sys.argv[2]} (branch `haetty/{sys.argv[2]}`, worktree `{sys.argv[4]}/{sys.argv[2]}`). Remaining: {sys.argv[3]}\n"
i = s.index("\n## 1. ")
s = s[:i] + line + s[i:]
p.write_text(s, encoding="utf-8", newline="\n")
PY
  msgf=$(mktemp "${TMPDIR:-/tmp}/stage-msg.XXXXXX")
  printf "HANDOFF: in progress - stage %s

Remaining: %s
(Also commits HANDOFF records pending on main, if any.)
" "$NAME" "$REM" > "$msgf"
  out=$(HAETTY_PROJ=$M/haetty bash $S/c.sh "$msgf") || true; rm -f "$msgf"; grep -E "^c.sh: |GATE|NOT COMMITTED|^[0-9a-f]{7} " <<< "$out" || true
  grep -q "NOT COMMITTED" <<< "$out" && { echo "STAGE STARTED WITHOUT ITS HANDOFF LINE: the worktree is ready; the in-progress line stays uncommitted in the main checkout"; exit 1; }
  git -C $WTROOT/$NAME merge -q --ff-only main || echo "note: the branch has commits already; rebase it on main before finish"
  bash $S/push.sh
  ;;
gate)
  WT=$(cat $W/current-wt)
  [ -z "$(git -C "$WT" status --porcelain)" ] || { echo "worktree not clean: commit first, the gate judges the branch's tip"; exit 1; }
  cd "$WT"; . "$S/gatemark.sh"
  if gm_gate; then gm_mark HEAD; echo "gate pass recorded for $(git rev-parse --short HEAD)"; else echo "GATE FAILED: no pass recorded"; exit 1; fi
  ;;
finish)
  WT=$(cat $W/current-wt); BR=$(git -C "$WT" rev-parse --abbrev-ref HEAD)
  [ -z "$(git -C "$WT" status --porcelain)" ] || { echo "worktree not clean"; exit 1; }
  base=$(cd "$WT" && . "$S/gatemark.sh" && gm_passed_base) || { echo "NOT FINISHED: no full gate passed for the tip of $BR (or for its code with only documents after it): run tools/stage/stage.sh gate"; exit 1; }
  if [ "$base" != "$(git -C "$WT" rev-parse HEAD)" ]; then
    (cd "$WT" && . "$S/gatemark.sh" && mapfile -t d < <(git diff --name-only --relative "$base" HEAD -- .) && gm_doc_checks "${d[@]}") || { echo "NOT FINISHED: the documents after the gate pass of ${base:0:7} fail their checks"; exit 1; }
  fi
  git -C $M merge -q --ff-only "$BR" && git -C $M log -1 --format='%h %s'
  bash $S/push.sh
  rm -f $W/current-wt
  git -C $M worktree remove "${WT%/haetty}" && git -C $M branch -d "$BR" && echo "removed worktree and branch $BR"
  ;;
esac
