#!/usr/bin/env bash
# PA evaluation, step 1: a slot folder with its own cargo target, built for both tasks' base commits at the paths the
# runs and the scoring use (SLOT/repo, SLOT/score), so a run starts warm. Takes a heavy slot.
#   tools/pa-eval/prep.sh SLOT-NAME          (e.g. slot1; the folder is $PA_EVAL_ROOT/SLOT-NAME, default ~/build/pa-eval)
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../heavy.sh" --label "pa-eval prep $*" -- bash "$0" "$@"
. "$(dirname "$0")/common.sh"
S=$PA_ROOT/$1; mkdir -p "$S" "$PA_ROOT/runs"
if [ ! -f "$PA_ROOT/ghostty-src/build.zig" ]; then
  src=$(ls -d "$H"/projects/claude-code-config/haetty/target/release/build/libghostty-vt-sys-*/out/ghostty-src 2> /dev/null | head -1)
  [ -n "$src" ] || { echo "no ghostty source in the main checkout's target (build main once)"; exit 1; }
  cp -a "$src" "$PA_ROOT/ghostty-src.part" && mv "$PA_ROOT/ghostty-src.part" "$PA_ROOT/ghostty-src"
fi
for task in osc7 lesson-rule; do
  pa_task $task || exit 2
  for d in repo score; do
    pa_fetch "$S/$d" "$BASE" || exit 1
    ln -sfn "$S/$d" "$S/cur"
    pa_sandbox "$S" bash -c "cd $S/$d/haetty && cargo build --release 2>&1 | tail -1 && cargo test --no-run $CRATES 2>&1 | tail -1 && cargo clippy --all-targets 2>&1 | tail -1 && cargo clippy --all-targets --target x86_64-pc-windows-gnu 2>&1 | tail -1" || exit 1
    echo "prep $1 $task $d: done"
  done
done
