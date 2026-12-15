#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
OUT=${1:?soak-short.sh OUT.csv}
export SOAK_LIMIT=160000 SOAK_SAMPLE_S=30
. "$here/engine.sh"
"$here/xvfb.sh" bash "$here/soak.sh" "$OUT" 600 2>&1 | grep -v -e XGetInputFocus -e 'screen size is bogus'
exit "${PIPESTATUS[0]}"
