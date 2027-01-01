#!/usr/bin/env bash
E2E=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$E2E/../../tools/heavy.sh" --label "$(basename "$0") $*" -- bash "$0" "$@"
[ -n "${HAETTY_XVFB:-}" ] || [ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] || exec "$E2E/xvfb.sh" bash "$0" "$@"
REPO=$(cd "$E2E/../.." && pwd)
. "$REPO/scripts/test-guard.sh"
haetty_guard_init HAETTY_TEST_TMP || exit 3
haetty_guard_claude
haetty_claude_isolated() { export CLAUDE_CONFIG_DIR=$HAETTY_RUN/claude-config; mkdir -p "$CLAUDE_CONFIG_DIR"; }
_t=${CARGO_TARGET_DIR:-$REPO/target}
BIN=${HAETTY_BIN:-$_t/release/haetty}
HL=${HAETTY_HEADLESS_BIN:-$_t/release/haetty-headless}
PROBE=$REPO/crates/haetty-core/tests/helpers/probe.py
[ -x "$BIN" ] || { echo "lib.sh: no $BIN (cargo build --release first)" >&2; exit 3; }
for _v in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_v%=}"; done
unset HAETTY_PROXIED HAETTY_PROXY_DIR HAETTY_CLAUDE_SETTINGS HAETTY_SESSION_ID HAETTY_IDE_PORT
declare -A _OWN_START _OWN_EXE
_own_start() {
  local s
  { s=$(<"/proc/$1/stat"); } 2>/dev/null || return 1
  s=${s##*) }
  set -- $s
  [ -n "${20:-}" ] || return 1
  printf '%s' "${20}"
}
own_hold() {
  local x='' p st
  [ "${1:-}" = -x ] && { x=1; shift; }
  for p in "$@"; do
    [ -n "$p" ] || continue
    st=$(_own_start "$p") || { echo "INFO own_hold: pid $p is already gone; not held"; continue; }
    _OWN_START[$p]=$st
    _OWN_EXE[$p]=
    [ -n "$x" ] && _OWN_EXE[$p]=$(readlink "/proc/$p/exe" 2>/dev/null)
  done
  return 0
}
own_kill() {
  local sig=TERM p st
  case "${1:-}" in -*) sig=${1#-}; shift ;; esac
  for p in "$@"; do
    [ -n "$p" ] || continue
    if [ -z "${_OWN_START[$p]:-}" ]; then
      echo "INFO own_kill: pid $p was never held here; nothing sent"
      continue
    fi
    st=$(_own_start "$p") || st=
    if [ "$st" != "${_OWN_START[$p]}" ] || { [ -n "${_OWN_EXE[$p]}" ] && [ "$(readlink "/proc/$p/exe" 2>/dev/null)" != "${_OWN_EXE[$p]}" ]; }; then
      echo "INFO own_kill: pid $p is not the process started here (gone or reused); nothing sent"
      continue
    fi
    kill "-$sig" "$p" 2>/dev/null
  done
  return 0
}
