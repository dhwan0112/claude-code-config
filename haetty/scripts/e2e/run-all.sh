#!/usr/bin/env bash
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../../tools/heavy.sh" --label "run-all.sh $*" -- bash "$0" "$@"
here=$(cd "$(dirname "$0")" && pwd)
cd "$here/../.." || exit 2
. "$HOME/.cargo/env" 2>/dev/null
command -v zig > /dev/null || PATH=$HOME/.local/bin:$PATH
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-/tmp/haetty-test}
. "$here/reuse.sh"
what=run-all-${E2E_ENGINE:-default}
if reuse_wanted && reuse_hit "$what"; then
  reuse_say run-all "$what"
  exit 0
fi
[ "${1:-}" = --no-build ] || cargo build -q --release -p haetty-gui -p haetty-headless 2>&1 | tail -3
echo "binary: $(${CARGO_TARGET_DIR:-target}/release/haetty --version)"
. "$here/engine.sh"
bad=0
LEFT=$HAETTY_TEST_TMP/leftovers-$$
bash "$here/leftovers.sh" before "$LEFT"
run() {
  local out; out=$("$here/xvfb.sh" env "$@" 2>&1); local rc=$?
  [ $rc = 77 ] && { echo "SKIP $*: no Xvfb"; exit 77; }
  echo "$out" | grep -E "^FAIL|^TOTAL|^SKIP"
  if echo "$out" | grep -qE "^FAIL"; then
    bad=$((bad + 1))
  elif [ $rc != 0 ] || ! echo "$out" | grep -qE "^TOTAL .*: [1-9][0-9]* passed"; then
    echo "FAIL $(basename "${2:-$1}"): exit $rc without a TOTAL line of passed checks"
    echo "$out" | tail -3
    bad=$((bad + 1))
  fi
}
run bash "$here/regression.sh" e2e
run bash "$here/design-2-3.sh"
run E2E_ARGS="--decorations integrated" E2E_BANDS=2 bash "$here/design-2-3.sh"
run bash "$here/themes.sh"
run bash "$here/titlebar.sh"
run bash "$here/remap.sh"
run bash "$here/links.sh"
run bash "$here/tabs.sh"
run bash "$here/newtab-program.sh"
run bash "$here/start-folder.sh"
run bash "$here/profiles.sh"
run bash "$here/title-save.sh"
run bash "$here/real-claude-check.sh"
run bash "$here/orchestrator.sh"
run bash "$here/daemon-crash.sh"
run bash "$here/daemon-kill-shells.sh"
run bash "$here/scale.sh"
run bash "$here/settings.sh"
run bash "$here/update.sh"
run bash "$here/sidebar.sh"
run bash "$here/diff.sh"
run bash "$here/diff-dock.sh"
run bash "$here/ide.sh"
run bash "$here/select.sh"
run bash "$here/keypad.sh"
run bash "$here/inline-diff.sh"
run bash "$here/coordinator.sh"
run bash "$here/held.sh"
run bash "$here/messages.sh"
run bash "$here/lessons.sh"
run bash "$here/sessions.sh"
run bash "$here/connections.sh"
run bash "$here/ssh.sh"
run bash "$here/remote.sh"
run bash "$here/remote-task.sh"
run bash "$here/remote-messages.sh"
run bash "$here/remote-install.sh"
run bash "$here/tailscale.sh"
run bash "$here/tailnet.sh"
run bash "$here/processes.sh"
run bash "$here/git.sh"
run bash "$here/git-remote.sh"
run bash "$here/fleet.sh"
run bash "$here/dispatch.sh"
run bash "$here/panes.sh"
bash "$here/leftovers.sh" after "$LEFT" "$bad" || bad=$((bad + 1))
rm -rf "$LEFT"
echo "E2E scripts with a failure: $bad"
[ "$bad" != 0 ] || [ "${1:-}" = --no-build ] || ! reuse_binary_current || reuse_record "$what" || true
exit $bad
