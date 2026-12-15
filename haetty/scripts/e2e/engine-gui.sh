#!/usr/bin/env bash
real=$HAETTY_E2E_REAL_BIN
case "${1:-}" in
  daemon | status | events | screen | completions | install-desktop | hook | statusline | --version | --help | -h) exec "$real" "$@" ;;
  gui) shift; exec "$real" gui --engine "$E2E_ENGINE" "$@" ;;
  *) exec "$real" --engine "$E2E_ENGINE" "$@" ;;
esac
