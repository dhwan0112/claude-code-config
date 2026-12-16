#!/usr/bin/env bash
known_unlisted() {
  local listed=",$1," st out='' names t covered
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
