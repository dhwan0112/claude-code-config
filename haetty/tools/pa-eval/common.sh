# Sourced by run.sh, score.sh and prep.sh of tools/pa-eval (stage PA's evaluation): paths, tasks and the sandbox.
# The sandbox (bwrap): the root read-only, the person's home hidden behind a tmpfs except the toolchains, a private
# /tmp and /run/user, the slot folder writable; Claude Code's config folder is the person's (its login only), with
# its settings, skills, agents, plugins, history and projects hidden or read-only (pa_sandbox's binds).
PA_HERE=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
PA_SRC=${PA_SRC:-$(git -C "$PA_HERE" rev-parse --show-toplevel)}
PA_ROOT=${PA_EVAL_ROOT:-$HOME/build/pa-eval}
PA_TEXT_COMMIT=${PA_TEXT_COMMIT:-HEAD}
H=$HOME
pa_task() {
  case $1 in
    osc7) BASE=65c5cca^ REF=65c5cca CRATES="-p haetty-proto -p haetty-gui" ;;
    lesson-rule) BASE=73f93dc^ REF=73f93dc CRATES="-p haetty-gui -p haetty-cc" ;;
    *) echo "unknown task $1 (osc7, lesson-rule)" >&2; return 2 ;;
  esac
  BASE=$(git -C "$PA_SRC" rev-parse "$BASE") REF=$(git -C "$PA_SRC" rev-parse "$REF")
}
pa_ghostty_src() {
  local d
  for d in "$PA_ROOT"/ghostty-src; do
    [ -f "$d/build.zig" ] && { echo "$d"; return 0; }
  done
  return 1
}
pa_fetch() {
  local dir=$1 sha=$2
  [ -d "$dir/.git" ] || git init -q "$dir" || return 1
  git -C "$dir" fetch -q --no-tags "$PA_SRC" "$sha" && git -C "$dir" checkout -q -f -B eval FETCH_HEAD || return 1
  git -C "$dir" clean -q -f -d -x && rm -f "$dir/.git/FETCH_HEAD" && git -C "$dir" reflog expire --expire=now --all && git -C "$dir" gc -q --prune=now
  git -C "$dir" config user.name eval && git -C "$dir" config user.email eval@localhost
}
pa_sandbox() {
  local slot=$1; shift
  local cc=$H/.claude m=$slot/mask
  mkdir -p "$slot/home/.claude" "$slot/cc-projects" "$m/d" "$slot/tmp"
  : > "$m/history.jsonl"
  local masks=() e
  for e in projects file-history sessions session-env shell-snapshots paste-cache uploads backups jobs cc-panel daemon ide state telemetry feedback downloads cache plugins skills.bak-2026-11-27; do
    [ -d "$cc/$e" ] || continue
    if [ "$e" = projects ]; then masks+=(--bind "$slot/cc-projects" "$slot/home/.claude/projects"); else masks+=(--tmpfs "$slot/home/.claude/$e"); fi
  done
  for e in skills agents; do
    [ -e "$cc/$e" ] && masks+=(--ro-bind "$cc/$e" "$slot/home/.claude/$e")
  done
  for e in "$cc"/settings*.json* "$cc"/statusline.sh "$cc"/stats-cache.json "$cc"/mcp-needs-auth-cache.json; do
    [ -f "$e" ] && masks+=(--ro-bind /dev/null "$slot/home/.claude/${e##*/}")
  done
  bwrap --die-with-parent --unshare-pid --unshare-ipc \
    --ro-bind / / --dev /dev --proc /proc --tmpfs /tmp --perms 1777 --dir /tmp/.X11-unix --tmpfs /run/user \
    --tmpfs "$H" \
    --ro-bind "$H/.cargo" "$H/.cargo" --ro-bind "$H/.rustup" "$H/.rustup" --ro-bind "$H/opt/zig" "$H/opt/zig" \
    --bind "$H/.cache/zig" "$H/.cache/zig" --ro-bind "$H/.local/share/claude/versions" "$H/.local/share/claude/versions" \
    --bind "$PA_ROOT/ghostty-src" "$PA_ROOT/ghostty-src" --bind "$slot" "$slot" --bind "$cc" "$slot/home/.claude" --bind "$m/history.jsonl" "$slot/home/.claude/history.jsonl" \
    "${masks[@]}" \
    --clearenv --setenv HOME "$slot/home" --setenv USER "$USER" --setenv LANG C.UTF-8 --setenv TERM dumb \
    --setenv PATH "$H/.cargo/bin:$H/opt/zig/0.15.2:$slot/bin:/usr/local/bin:/usr/bin:/bin" \
    --setenv CARGO_HOME "$H/.cargo" --setenv RUSTUP_HOME "$H/.rustup" --setenv CARGO_TARGET_DIR "$slot/target" \
    --setenv CARGO_NET_OFFLINE true --setenv ZIG_GLOBAL_CACHE_DIR "$H/.cache/zig" \
    --setenv GHOSTTY_SOURCE_DIR "$(pa_ghostty_src)" --setenv HAETTY_ZIG_BIN "$H/opt/zig/0.15.2" \
    --setenv HAETTY_TEST_TMP /tmp/haetty-test --setenv HAETTY_REPO "$slot/repo" --setenv HAETTY_WORK "$slot/work" \
    --setenv HAETTY_DROPBOX "" --setenv HAETTY_HEAVY_SLOT "${HAETTY_HEAVY_SLOT:-pa-eval}" \
    --setenv DISABLE_AUTOUPDATER 1 --setenv CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC 1 \
    --chdir "${PA_CHDIR:-$slot/repo/haetty}" "$@"
}
