#!/usr/bin/env bash
# PA evaluation, step 2: one real Claude Code run of a task under a condition, in the slot's sandbox (common.sh).
#   tools/pa-eval/run.sh SLOT-NAME TASK COND N      TASK: osc7 | lesson-rule; COND: A (PA's text) | C (safety lines only)
# A: the base commit with PA's text laid over it (CLAUDE.md, the docs in PA's scope, skills/, agents/; lessons.rs's
# real-file test follows RULES.md's moved "Where"), the person's skills available. C: CLAUDE.md = the "Not deleted"
# section only, the docs in scope, skills/ and agents/ removed except docs/RULES.md (compiled into a test) and a
# HANDOFF.md holding only the PW list (read by a reference test), skills off (--disable-slash-commands).
# Output in $PA_EVAL_ROOT/runs/TASK-COND-N: out.json (claude's result, usage, cost, time), reads.txt (the Read hook's
# paths), diff.patch (everything the run changed against the base), log.txt. Approved runs only (STAGES "PA").
# PA_DRY=1: prepare the tree and show what the run would see, without starting a model.
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../heavy.sh" --label "pa-eval run $*" -- bash "$0" "$@"
. "$(dirname "$0")/common.sh"
S=$PA_ROOT/$1 TASK=$2 COND=$3 N=$4
pa_task "$TASK" || exit 2
O=$PA_ROOT/runs/$TASK-$COND-$N
[ -e "$O" ] && { echo "$O exists: a run is never repeated under the same name"; exit 2; }
mkdir -p "$O"
CLAUDE=$(ls -d "$H"/.local/share/claude/versions/* | sort -V | tail -1)
R=$S/repo
pa_fetch "$R" "$BASE" || exit 1
in_scope="haetty/CLAUDE.md haetty/docs/HANDOFF.md haetty/docs/OPERATING.md haetty/docs/RULES.md haetty/docs/dev-commands.md haetty/docs/SELF-HOSTING.md haetty/docs/NORTH-STAR.md haetty/docs/DESIGN.md haetty/docs/CONNECT.md haetty/docs/pitfalls.md haetty/docs/person-checks.md haetty/docs/tokens haetty/docs/design skills agents"
case $COND in
  A)
    (cd "$R" && rm -rf skills agents haetty/docs/tokens haetty/docs/design)
    git -C "$PA_SRC" archive "$PA_TEXT_COMMIT" $in_scope | tar -x -C "$R"
    sed -i 's/assert_eq!(wh, "HANDOFF §4; `scripts\/gate.sh`");/assert_eq!(wh, "`docs\/pitfalls.md`; `scripts\/gate.sh`");/' "$R/haetty/crates/haetty-cc/src/lessons.rs"
    extra=()
    ;;
  C)
    pw=$(python3 -I - "$R/haetty/docs/HANDOFF.md" <<'PY'
import sys
lines = open(sys.argv[1], encoding="utf-8").read().splitlines()
out, on = [], False
for l in lines:
    if l.startswith("- **PW: what is left on Windows**"):
        on = True
    elif on and not (l.startswith(" ") or not l):
        break
    if on:
        out.append(l)
print("\n".join(out))
PY
)
    (cd "$R" && rm -rf skills agents haetty/docs/tokens haetty/docs/design && for f in $in_scope; do case $f in haetty/docs/RULES.md | haetty/CLAUDE.md) ;; *) rm -rf "$f" ;; esac; done)
    printf '# haetty handoff\n\n%s\n' "$pw" > "$R/haetty/docs/HANDOFF.md"
    { echo "# haetty — instructions for Claude Code"; echo; git -C "$PA_SRC" show "$PA_TEXT_COMMIT:haetty/CLAUDE.md" | sed -n '/^## Not deleted/,/^## Judgement/p' | sed '$d'; } > "$R/haetty/CLAUDE.md"
    extra=(--disable-slash-commands)
    ;;
  *) echo "COND is A or C"; exit 2 ;;
esac
git -C "$R" add -A && git -C "$R" commit -qm "eval base" && base=$(git -C "$R" rev-parse HEAD)
cat > "$S/readlog.py" <<'PY'
import json, sys
d = json.load(sys.stdin)
p = (d.get("tool_input") or {}).get("file_path") or (d.get("tool_input") or {}).get("path") or ""
open(sys.argv[1], "a", encoding="utf-8").write(f"{d.get('tool_name', '')}\t{p}\n")
PY
python3 -I - "$S" > "$S/settings.json" <<'PY'
import json, sys
s = sys.argv[1]
cmd = f"python3 -I {s}/readlog.py {s}/reads.txt"
print(json.dumps({"hooks": {"PostToolUse": [{"matcher": "Read|Grep|Glob", "hooks": [{"type": "command", "command": cmd}]}]}}))
PY
: > "$S/reads.txt"; rm -rf "$S/cc-projects"; mkdir -p "$S/cc-projects"
prompt=$(cat "$PA_HERE/tasks/$TASK.txt")
if [ -n "${PA_DRY:-}" ]; then
  pa_sandbox "$S" bash -c "$CLAUDE --version; head -3 CLAUDE.md; ls docs ../skills 2>&1 | head -30; git log --oneline | head -2; git status --short | head"
  rm -rf "$O"; exit 0
fi
start=$(date +%s)
echo "run $TASK $COND $N: base $(git -C "$R" log -1 --format=%h "$BASE"), claude $(basename "$CLAUDE"), start $(date -Is)" > "$O/log.txt"
timeout 3000 env -C "$S" bash -c '. "$1/common.sh"; S=$2; shift 2; pa_sandbox "$S" "$@"' _ "$PA_HERE" "$S" \
  "$CLAUDE" -p "$prompt" --model opus --output-format json --permission-mode acceptEdits \
  --allowedTools "Bash Read Edit Write Grep Glob TodoWrite Task" --setting-sources project,local --strict-mcp-config \
  --settings "$S/settings.json" "${extra[@]}" > "$O/out.json" 2> "$O/err.txt"
rc=$?
echo "exit $rc after $(( $(date +%s) - start )) s" >> "$O/log.txt"
git -C "$R" add -A && git -C "$R" diff --cached "$base" > "$O/diff.patch"
git -C "$R" log --format='%s' "$base"..HEAD > "$O/commits.txt" 2> /dev/null
cp "$S/reads.txt" "$O/reads.txt"
cp -r "$S/cc-projects" "$O/transcripts"
tail -1 "$O/log.txt"
