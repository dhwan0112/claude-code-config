# Stage helper.  stage.sh start NAME "remaining work"   — on main: commit the HANDOFF "In progress" line (gated),
#                                                        push; then a worktree + branch haetty/NAME from main.
#                stage.sh finish                         — fast-forward main to the stage branch, push, mirror,
#                                                        remove the worktree.
set -e
S=$(cd "$(dirname "$0")" && pwd); . "$S/../machine.sh"; M=$HAETTY_REPO; WTROOT=$HAETTY_WTROOT; W=$HAETTY_WORK; mkdir -p "$W"
case "$1" in
start)
  NAME=$2; REM=$3
  [ -z "$(git -C $M status --porcelain -- haetty | grep -v -e " haetty/docs/HANDOFF.md$" -e " haetty/.gitignore$")" ] || { echo "main checkout not clean (haetty/)"; exit 1; }
  rm -f $W/current-wt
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
  printf "HANDOFF: in progress - stage %s

Remaining: %s
(Also commits HANDOFF records pending on main, if any.)
" "$NAME" "$REM" > /tmp/stage-msg.txt
  out=$(bash $S/c.sh /tmp/stage-msg.txt); grep -E "GATE|NOT COMMITTED|^[0-9a-f]{7} " <<< "$out"
  grep -q "NOT COMMITTED" <<< "$out" && { echo "STAGE NOT STARTED: the gate failed (HANDOFF's in-progress line stays uncommitted in the main checkout)"; exit 1; }
  bash $S/push.sh
  mkdir -p $WTROOT
  git -C $M worktree add -q -b haetty/$NAME $WTROOT/$NAME main
  echo "$WTROOT/$NAME/haetty" > $W/current-wt
  echo "worktree: $(cat $W/current-wt)"
  ;;
finish)
  WT=$(cat $W/current-wt); BR=$(git -C "$WT" rev-parse --abbrev-ref HEAD)
  [ -z "$(git -C "$WT" status --porcelain)" ] || { echo "worktree not clean"; exit 1; }
  git -C $M merge -q --ff-only "$BR" && git -C $M log -1 --format='%h %s'
  bash $S/push.sh
  rm -f $W/current-wt
  git -C $M worktree remove "${WT%/haetty}" && git -C $M branch -d "$BR" && echo "removed worktree and branch $BR"
  ;;
esac
