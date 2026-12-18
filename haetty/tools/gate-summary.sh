#!/usr/bin/env bash
usage() { echo "usage: gate-summary.sh LOG | gate-summary.sh --run LOG -- COMMAND [ARGS...]" >&2; exit 2; }
summarize() {
  [ -f "$1" ] || { echo "gate: no log $1"; echo "GATE fail=1"; return 1; }
  awk -v where="$1" -v per="${HAETTY_GATE_STEP_LINES:-10}" -v all="${HAETTY_GATE_FAIL_LINES:-40}" -v cut=200 '
    function clip(s) { return length(s) > cut ? substr(s, 1, cut - 1) "…" : s }
    function base(p) { sub(/.*\//, "", p); return p }
    BEGIN { step = 0; post = 0; mode = 0 }
    { bytes += length($0) + 1; lines++ }
    /^GATE fail=[0-9]+$/ { verdict = $0; post = 1; next }
    post && /^== / { next }
    post && /^linux NEEDED:/ { mode = 1; next }
    post && /^windows DLLs:/ { mode = 2; next }
    post && mode == 1 && /^ / { nlib++; next }
    post && mode == 2 && NF > 0 { ndll += NF; next }
    post { next }
    /^== / { step++; name[step] = substr($0, 4); next }
    step == 0 { next }
    /^GATE STEP FAILED: / { failed[step] = 1; mark[step] = mark[step] $0 "\n"; names = names (names == "" ? "" : ", ") substr($0, 19); next }
    !/^test result: ok/ { k = ++m[step]; line[step, k] = $0 }
    /^test result: / { tp += $4; tf += $6; ti += $8; nres++ }
    /^TOTAL / && $4 == "passed," { sp += $3; sf += $5; nself++ }
    /^docs: / { docs = $0 }
    / [0-9]+ bytes  \(/ { sizes = sizes (sizes == "" ? "" : ", ") base($1) " " $2 }
    END {
      nfail = 0
      for (i = 1; i <= step; i++) if (failed[i]) nfail++
      shown = 0
      for (i = 1; i <= step; i++) {
        if (!failed[i]) continue
        if (shown >= all) { print "… more failed steps: see " where; break }
        print "== " name[i]; shown++
        for (j = 1; j <= m[i] && j <= per; j++) { print clip(line[i, j]); shown++ }
        if (m[i] > per) { print "… " (m[i] - per) " more lines in " where; shown++ }
        printf "%s", mark[i]; shown++
      }
      printf "gate: %d steps, %d failed; full output: %s (%d lines, %d bytes)\n", step, nfail, where, lines, bytes
      if (nfail) print "failed: " names
      if (nres) printf "cargo test: %d passed, %d failed, %d ignored (%d result lines)\n", tp, tf, ti, nres
      if (!nfail && nself) printf "self-tests: %d scripts, %d passed, %d failed\n", nself, sp, sf
      if (!nfail && docs != "") print docs
      if (!nfail && sizes != "") print "sizes (stripped bytes): " sizes
      if (!nfail && nlib + ndll) printf "linkage: %d linux libraries, %d windows DLLs (names in the log)\n", nlib, ndll
      if (verdict == "") { print "gate: no GATE line in the log: it ended before the verdict"; print "GATE fail=1"; exit 1 }
      print verdict
    }' "$1"
}
case "${1:-}" in
  --run)
    [ $# -ge 4 ] && [ "$3" = -- ] || usage
    log=$2; shift 3
    mkdir -p "$(dirname "$log")" || exit 2
    "$@" > "$log" 2>&1
    rc=$?
    if [ -n "${HAETTY_GATE_VERBOSE:-}" ]; then cat "$log"; else summarize "$log"; fi
    exit $rc ;;
  "" | -*) usage ;;
  *) summarize "$1" ;;
esac
