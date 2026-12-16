#!/usr/bin/env bash
if [ -n "${E2E_ENGINE:-}" ] && [ "${HAETTY_BIN:-}" != "${here:-}/engine-gui.sh" ]; then
  export E2E_ENGINE HAETTY_E2E_REAL_BIN=${HAETTY_BIN:-${CARGO_TARGET_DIR:-$PWD/target}/release/haetty}
  export HAETTY_E2E_REAL_HL=${HAETTY_HEADLESS_BIN:-${CARGO_TARGET_DIR:-$PWD/target}/release/haetty-headless}
  export HAETTY_BIN=${here:-}/engine-gui.sh HAETTY_HEADLESS_BIN=$here/engine-headless.sh
fi
echo "engine: ${E2E_ENGINE:-the default} (every session)"
