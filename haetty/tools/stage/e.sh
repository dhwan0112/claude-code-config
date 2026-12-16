#!/usr/bin/env bash
. "$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/../machine.sh"
export CARGO_TARGET_DIR="$HAETTY_REPO/haetty/target"
HAETTY_PROJ=${HAETTY_PROJ:-$(cat "$HAETTY_WORK/current-wt" 2>/dev/null)}
HAETTY_PROJ=${HAETTY_PROJ:-$HAETTY_REPO/haetty}
export HAETTY_PROJ
cd "$HAETTY_PROJ" || exit 2
