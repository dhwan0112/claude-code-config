#!/usr/bin/env bash
_hm=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[ -f "$_hm/machines/$(hostname).env" ] && . "$_hm/machines/$(hostname).env"
: "${HAETTY_REPO:=$HOME/projects/claude-code-config}"
: "${HAETTY_WTROOT:=$HAETTY_REPO-wt}"
: "${HAETTY_WORK:=$HOME/m4}"
: "${HAETTY_ZIG_BIN:=$HOME/.local/bin}"
: "${HAETTY_ZIG_REF:=$HOME/.local/zig-0.17.0/zig}"
: "${HAETTY_DROPBOX=$HOME/Dropbox/claude-code-config}"
: "${HAETTY_NIGHT_DIR:=/tmp/haetty-overnight}"
: "${HAETTY_TEST_BASE:=/tmp/haetty-test}"
export HAETTY_REPO HAETTY_WTROOT HAETTY_WORK HAETTY_ZIG_BIN HAETTY_ZIG_REF HAETTY_DROPBOX HAETTY_NIGHT_DIR HAETTY_TEST_BASE
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
case ":$PATH:" in *":$HAETTY_ZIG_BIN:"*) ;; *) PATH=$HAETTY_ZIG_BIN:$PATH ;; esac
export PATH
unset _hm
