#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
dir=${1:-scripts/e2e}
bad=0
for f in "$dir"/*.sh; do
  out=$(awk '
    { line[NR] = $0 }
    /"TOTAL [^"]*: \$[A-Za-z_]+ passed, \$[A-Za-z_]+ failed"/ {
      s = $0; sub(/.*passed, \$/, "", s); sub(/ failed".*/, "", s); var = s
    }
    match($0, /"TOTAL [^"]*: [0-9]+ passed, [0-9]+ failed"/) {
      s = substr($0, RSTART, RLENGTH); sub(/.*passed, /, "", s); sub(/ failed.*/, "", s)
      rest = substr($0, RSTART + RLENGTH)
      want = (s + 0 == 0) ? "exit 0" : "exit [1-9]"
      if (rest !~ ("; " want)) print FILENAME ":" NR ": a TOTAL line with " s " failed must be followed by " (s + 0 == 0 ? "exit 0" : "a non-zero exit") " on its line"
    }
    END {
      if (var == "") exit
      n = NR; while (n > 0 && line[n] ~ /^[[:space:]]*$/) n--
      last = line[n]; sub(/^[[:space:]]+/, "", last); sub(/[[:space:]]+$/, "", last)
      if (last != "exit $((" var " > 0))" && last != "[ $" var " = 0 ]")
        print FILENAME ":" n ": prints a TOTAL line but ends on \"" last "\": end the file on exit $((" var " > 0)) or [ $" var " = 0 ], so a failing run exits non-zero and test-guard keeps its run folder"
    }
  ' "$f")
  [ -n "$out" ] && { echo "$out"; bad=1; }
done
exit $bad
