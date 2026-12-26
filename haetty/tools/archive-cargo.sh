#!/usr/bin/env bash
if [ "${1:-}" = build ] && [ "${HAETTY_BUILD_COMMIT:-}" = "${IA_COMMIT:-}" ] && [ -n "${IA_BIN:-}" ] && [ -n "${CARGO_TARGET_DIR:-}" ] \
  && [[ " $* " == *" --target x86_64-unknown-linux-gnu "* ]] && [[ " $* " == *" --profile dist "* ]]; then
  d=$CARGO_TARGET_DIR/x86_64-unknown-linux-gnu/dist
  mkdir -p "$d" && cp -f "$IA_BIN" "$d/haetty" || exit 1
  echo "archive-cargo: not built: haetty of ${IA_COMMIT:0:12} taken from the release archive"
  exit 0
fi
exec "${IA_REAL:?archive-cargo.sh: no real cargo}" "$@"
