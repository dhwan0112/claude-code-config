#!/usr/bin/env bash
list=tools/protected-paths
self=tools/check-protected.sh
phrase='(protected area|DESIGN §2 change), approved \([^[:space:])]'
usage() { echo "usage: tools/check-protected.sh COMMIT | --message MSGFILE    (run inside the project folder; docs/code/tools.md)" >&2; exit 2; }
[ $# -ge 1 ] || usage
for _v in $(git rev-parse --local-env-vars); do unset "$_v"; done
prefix=$(git rev-parse --show-prefix 2> /dev/null) || { echo "check-protected.sh: not inside a git repository" >&2; exit 2; }
mode=commit target=''
case "$1" in
  --message) [ $# = 2 ] || usage; mode=message target=$2; [ -f "$target" ] || { echo "check-protected.sh: no message file $target" >&2; exit 2; } ;;
  -*) usage ;;
  *) [ $# = 1 ] || usage; target=$(git rev-parse --verify -q "$1^{commit}") || { echo "check-protected.sh: no commit $1" >&2; exit 2; } ;;
esac
changed=() listing='' have=0
if [ $mode = commit ]; then
  [ "$(git rev-list --parents -n 1 "$target" | wc -w)" -le 2 ] || { echo "protected area: a merge, judged through its own commits"; exit 0; }
  while IFS= read -r -d '' f; do changed+=("$f"); done < <(git diff-tree -r --root --no-renames --no-commit-id --name-only -z --relative "$target")
  msg=$(git log -1 --format=%B "$target")
  if git cat-file -e "$target:./$list" 2> /dev/null; then have=1 listing=$(git show "$target:./$list"); fi
else
  while IFS= read -r -d '' e; do
    f=${e:3}
    case "$f" in "$prefix"*) changed+=("${f#"$prefix"}") ;; esac
  done < <(git status --porcelain=v1 -z --no-renames --untracked-files=all -- .)
  msg=$(cat "$target")
  if [ -f "$list" ]; then have=1 listing=$(cat "$list"); fi
fi
[ ${#changed[@]} -gt 0 ] || { echo "protected area: nothing changed"; exit 0; }
hits=()
for f in "${changed[@]}"; do
  if [ "$f" = "$list" ] || [ "$f" = "$self" ]; then hits+=("$f"); continue; fi
  [ $have = 1 ] || continue
  while IFS= read -r p; do
    p=${p%$'\r'}
    [ -n "$p" ] || continue
    case "$p" in
      */) case "$f" in "$p"*) hits+=("$f"); break ;; esac ;;
      *) if [ "$f" = "$p" ]; then hits+=("$f"); break; fi ;;
    esac
  done <<< "$listing"
done
if [ ${#hits[@]} = 0 ]; then
  if [ $have = 1 ]; then echo "protected area: none of ${#changed[@]} changed file(s) is listed"; else echo "protected area: not judged, no $list in this tree"; fi
  exit 0
fi
shown=${hits[0]}
[ ${#hits[@]} -le 1 ] || shown="$shown (+$((${#hits[@]} - 1)) more)"
if printf '%s\n' "$msg" | grep -qE "$phrase"; then
  echo "protected area: $shown changed, the message carries the approval phrase"
  exit 0
fi
echo "protected area: $shown changed without \"protected area, approved (...)\" or \"DESIGN §2 change, approved (...)\" in the message (CLAUDE.md: a commit of its own, with the person's words)"
[ $mode = commit ] || echo "NOT COMMITTED: put the approval phrase and the person's words into the message, or leave the protected file out"
exit 1
