#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
git rev-parse --is-inside-work-tree > /dev/null || exit 2
[ $# = 0 ] || { echo "usage: tools/check-comments.sh"; exit 2; }
files=()
while IFS= read -r -d '' f; do [ -f "$f" ] && files+=("$f"); done < <(git ls-files -z -co --exclude-standard -- '*.rs' '*.sh' '*.zsh' '*.ps1' '*.psm1' '*.py' '*.c' '*.h' '*.toml')
out=$(LC_ALL=C awk -v mode=check -f tools/comments.awk "${files[@]}")
count=$(printf '%s' "$out" | grep -c .)
if [ "$count" = 0 ]; then echo "comments: 0 in ${#files[@]} files"; exit 0; fi
printf '%s\n' "$out" | head -100
[ "$count" -le 100 ] || echo "… and $((count - 100)) more"
echo "comments: $count lines. Code carries no comments (RULES #33): a name or a type says what, the commit body and docs/history/ say why, docs/code/ holds usage and contracts."
exit 1
