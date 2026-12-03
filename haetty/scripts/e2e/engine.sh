# Sourced by run-all.sh and soak-short.sh (after `here=`): E2E_ENGINE=native puts every session on that engine — the GUI
# and haetty-headless get `--engine` through engine-gui.sh / engine-headless.sh as HAETTY_BIN / HAETTY_HEADLESS_BIN.
# Prints the engine the run uses.
if [ -n "${E2E_ENGINE:-}" ] && [ "${HAETTY_BIN:-}" != "$here/engine-gui.sh" ]; then
  export E2E_ENGINE HAETTY_E2E_REAL_BIN=${HAETTY_BIN:-${CARGO_TARGET_DIR:-$PWD/target}/release/haetty}
  export HAETTY_E2E_REAL_HL=${HAETTY_HEADLESS_BIN:-${CARGO_TARGET_DIR:-$PWD/target}/release/haetty-headless}
  export HAETTY_BIN=$here/engine-gui.sh HAETTY_HEADLESS_BIN=$here/engine-headless.sh
fi
echo "engine: ${E2E_ENGINE:-the default} (every session)"
