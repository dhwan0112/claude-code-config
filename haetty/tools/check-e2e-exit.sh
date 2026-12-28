#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
dir=${1:-scripts/e2e}
bad=0
set -- "$dir"/*.sh
[ -f "$1" ] || { echo "$dir: no .sh file to read"; exit 1; }
for f in "$@"; do
  out=$(awk -v q="'" '
    BEGIN {
      prints_total = "(echo|printf)[^|;]*[\"" q "]TOTAL"
      prints_fail = "(echo|printf)[^|;]*[\"" q "]FAIL"
    }
    { line[NR] = $0 }
    match($0, /^[[:space:]]*(function[[:space:]]+)?[A-Za-z_][A-Za-z0-9_]*[[:space:]]*(\(\)|\{)/) {
      d = substr($0, RSTART, RLENGTH); sub(/^[[:space:]]*(function[[:space:]]+)?/, "", d); sub(/[[:space:]]*(\(\)|\{)$/, "", d)
      if ($0 ~ /^[[:space:]]*function[[:space:]]/ || $0 ~ /^[[:space:]]*[A-Za-z_][A-Za-z0-9_]*[[:space:]]*\(\)/) defs[d]++
    }
    /"TOTAL [^"]*: \$[A-Za-z_]+ passed, \$[A-Za-z_]+ failed"/ {
      s = $0; sub(/.*passed, \$/, "", s); sub(/ failed".*/, "", s); var = s
      t = $0; sub(/^[[:space:]]+/, "", t); sub(/[[:space:]]+$/, "", t)
      tot = "echo \"TOTAL [^\"]*: \\$[A-Za-z_]+ passed, \\$" var " failed\"; exit \\$\\(\\(" var " > 0\\)\\)"
      if (t ~ ("^" tot "$")) selfexit[NR] = var
      else if (t ~ ("^[A-Za-z_][A-Za-z0-9_]*\\(\\) \\{ " tot "; \\}$")) { f = t; sub(/\(\).*/, "", f); fns[f] = var }
      next
    }
    match($0, /"TOTAL [^"]*: [0-9]+ passed, [0-9]+ failed"/) {
      s = substr($0, RSTART, RLENGTH); sub(/.*passed, /, "", s); sub(/ failed.*/, "", s)
      rest = substr($0, RSTART + RLENGTH)
      want = (s + 0 == 0) ? "exit 0" : "exit [1-9]"
      if (rest !~ ("; " want)) print FILENAME ":" NR ": a TOTAL line with " s " failed must be followed by " (s + 0 == 0 ? "exit 0" : "a non-zero exit") " on its line"
      next
    }
    $0 ~ prints_total {
      print FILENAME ":" NR ": a TOTAL line in a form this check does not read: print it as echo \"TOTAL name: $P passed, $F failed\" (plain $NAME, letters and _ only, nothing after failed) or with literal counts"
      next
    }
    $0 ~ prints_fail && index($0, "$((") == 0 && $0 !~ /exit [1-9]/ { uncounted[NR] = 1 }
    END {
      if (var == "") exit
      for (i = 1; i <= NR; i++)
        if (i in uncounted) print FILENAME ":" i ": prints a FAIL line without counting it or exiting non-zero: call the script'"'"'s counting function"
      n = NR; while (n > 0 && line[n] ~ /^[[:space:]]*$/) n--
      last = line[n]; sub(/^[[:space:]]+/, "", last); sub(/[[:space:]]+$/, "", last)
      if (last != "exit $((" var " > 0))" && last != "[ $" var " = 0 ]" && !(fns[last] == var && defs[last] == 1) && selfexit[n] != var)
        print FILENAME ":" n ": prints a TOTAL line but ends on \"" last "\": end the file on exit $((" var " > 0)) or [ $" var " = 0 ], or on a call of a function defined once as NAME() { echo \"TOTAL …\"; exit $((" var " > 0)); }, or on echo \"TOTAL …\"; exit $((" var " > 0)), so a failing run exits non-zero and test-guard keeps its run folder"
    }
  ' "$f")
  [ -n "$out" ] && { echo "$out"; bad=1; }
done
exit $bad
