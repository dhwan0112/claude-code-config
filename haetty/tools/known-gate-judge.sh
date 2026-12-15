# Sourced by tools/check-range.sh and tools/test-known-gate-judge.sh: which failing steps of a commit
# tools/known-gate-failures does not cover.
#   known_unlisted LISTED STEPS FAILED BROKEN
# LISTED: the commit's listed steps, comma-separated (fmt, clippy-linux, clippy-windows, test, portability, or
# test=NAME for that one test only); STEPS: the failing steps, space-separated; FAILED: the names of the failing
# tests, one per line; BROKEN: 1 when the tests did not build or gave no result. Prints the uncovered steps.
known_unlisted() {
  local listed=",$1," st out= names t covered
  names=$(printf '%s\n' "$1" | tr ',' '\n' | sed -n 's/^test=//p')
  for st in $2; do
    case "$listed" in *",$st,"*) continue ;; esac
    if [ "$st" = test ] && [ -n "$names" ] && [ "$4" = 0 ] && [ -n "$3" ]; then
      covered=1
      while IFS= read -r t; do
        [ -z "$t" ] && continue
        printf '%s\n' "$names" | grep -qxF -- "$t" || { covered=0; break; }
      done <<< "$3"
      [ $covered = 1 ] && continue
    fi
    out="$out $st"
  done
  printf '%s\n' "$out"
}
