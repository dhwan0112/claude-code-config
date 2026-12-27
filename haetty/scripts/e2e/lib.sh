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
export SYSBAR_ROWS=1
start_rows() { if [ "$1" -ge 121 ]; then echo "$2"; else echo $(( $2 + SYSBAR_ROWS )); fi; }
[ -x "$BIN" ] || { echo "lib.sh: no $BIN (cargo build --release first)" >&2; exit 3; }
for _v in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_v%=}"; done
unset HAETTY_PROXIED HAETTY_PROXY_DIR HAETTY_CLAUDE_SETTINGS HAETTY_SESSION_ID HAETTY_IDE_PORT
