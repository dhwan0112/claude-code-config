#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
OUT=${1:?soak-short.sh OUT.csv}
. "$here/reuse.sh"
what=soak-${E2E_ENGINE:-default}
if reuse_wanted; then
  if reuse_hit "$what"; then
    reuse_say soak-short "$what"
    exit 0
  fi
  ( cd "$here/../.." && cargo build -q --release -p haetty-gui -p haetty-headless 2>&1 | tail -3 )
fi
export SOAK_LIMIT=160000 SOAK_SAMPLE_S=30
. "$here/engine.sh"
"$here/xvfb.sh" bash "$here/soak.sh" "$OUT" 600 2>&1 | grep -v -e XGetInputFocus -e 'screen size is bogus'
rc=${PIPESTATUS[0]}
[ "$rc" != 0 ] || ! reuse_binary_current || reuse_record "$what" || true
exit "$rc"
