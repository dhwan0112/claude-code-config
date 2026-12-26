#!/usr/bin/env bash
gm_top() { git rev-parse --show-toplevel; }
gm_code() { git -C "$(gm_top)" ls-tree -r "$1" -- haetty | grep -vE $'\t''haetty/(docs/|.*\.md$)' | sha1sum | cut -c1-12; }
gm_tree() { git -C "$(gm_top)" rev-parse "$1:haetty"; }
gm_dir() { echo "${HAETTY_GATE_MARKS:-$HAETTY_WORK/gate-pass}"; }
gm_store_pass() {
  local cr; cr=$(dirname "${BASH_SOURCE[0]}")/../check-range.sh
  [ -f "$cr" ] || return 0
  bash "$cr" --record-gate "$(git rev-parse "$1")" || echo "note: no gate pass recorded for check-range"
}
gm_mark() {
  local d t; d=$(gm_dir); t=$(gm_tree "$1" 2> /dev/null) || return 1
  mkdir -p "$d" || return 1
  printf 'code=%s\ncommit=%s\ndate=%s\n' "$(gm_code "$1")" "$(git rev-parse "$1")" "$(date +%FT%T)" > "$d/$t" || return 1
  gm_store_pass "$1"
}
gm_passed_base() {
  local d f code c; d=$(gm_dir)
  [ -f "$d/$(gm_tree HEAD)" ] && { git rev-parse HEAD; return 0; }
  code=$(gm_code HEAD)
  for f in "$d"/*; do
    [ -f "$f" ] && grep -qx "code=$code" "$f" || continue
    c=$(sed -n 's/^commit=//p' "$f")
    git merge-base --is-ancestor "$c" HEAD 2> /dev/null && { echo "$c"; return 0; }
  done
  return 1
}
gm_test_ok() { ! grep -qE 'FAILED|panicked|^error(\[|:)' <<< "$1" && grep -q '^test result' <<< "$1"; }
gm_cargo_test() {
  local out
  echo "== cargo test $*"
  out=$(cargo test --no-fail-fast "$@" 2>&1)
  grep -E '^test result|FAILED|panicked|^error' <<< "$out" | grep -v '^test result: ok. 0 passed' | tail -20
  gm_test_ok "$out"
}
gm_doc_tests() {
  local f prefix args rc=0 list
  list=$(dirname "${BASH_SOURCE[0]}")/doc-tests.tsv
  [ -f "$list" ] || return 0
  while IFS=$'\t' read -r prefix args; do
    [ -n "$prefix" ] || continue
    for f in "$@"; do
      case "$f" in "$prefix"*) read -ra a <<< "$args"; gm_cargo_test "${a[@]}" || rc=1; break ;; esac
    done
  done < "$list"
  return $rc
}
gm_doc_checks() {
  local rc=0
  echo "== documents: check-docs, exec bits, comments"
  python3 -I tools/check-docs.py || rc=1
  bash tools/check-exec.sh || rc=1
  bash tools/check-comments.sh || rc=1
  gm_doc_tests "$@" || rc=1
  return $rc
}
gm_gate() {
  local out gl=${HAETTY_TEST_TMP:-$HAETTY_TEST_BASE}
  mkdir -p "$gl"
  if [ -f scripts/gate.sh ]; then out=$(bash scripts/gate.sh 2>&1); else out=$(bash "$(dirname "${BASH_SOURCE[0]}")/g.sh" 2>&1); fi
  grep -q "^gate: .*; full output: " <<< "$out" || echo "$out" > "$gl/gate-last.log"
  echo "$out" | grep -v "^test result: ok. 0 passed" | tail -40
  if [ "$(echo "$out" | wc -l)" -gt 40 ]; then echo "$out" | grep -E "FAILED|panicked|GATE STEP FAILED" | head -12; fi
  [ "$(echo "$out" | grep -E '^GATE fail=[0-9]+$' | tail -1)" = "GATE fail=0" ]
}
