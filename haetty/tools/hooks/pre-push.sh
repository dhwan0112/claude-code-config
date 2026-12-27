#!/usr/bin/env bash
set -u
top=$(git rev-parse --show-toplevel 2> /dev/null) || exit 0
[ -z "${GIT_DIR:-}" ] || export GIT_WORK_TREE=$top
cd "$top/haetty" 2> /dev/null || exit 0
head=$(git rev-parse HEAD)
needs_build() {
  local names f list='' n=0 nl=$'\n'
  names=$(git -c core.quotePath=off diff --name-only --no-renames --relative "$1" "$2" -- .) || return 0
  while IFS= read -r f; do
    n=$((n + 1))
    case "$f" in
      crates/* | *.rs | Cargo.toml | */Cargo.toml | Cargo.lock | */Cargo.lock | tools/hooks/build-reads) return 0 ;;
      docs/* | *.md) ;;
      scripts/* | tools/*)
        [ -n "$list" ] || list=$(git show "$2:./tools/hooks/build-reads" 2> /dev/null) || return 0
        [ -n "$list" ] || return 0
        case "$nl${list//$'\r'/}$nl" in *"$nl$f$nl"*) return 0 ;; esac
        ;;
      *) return 0 ;;
    esac
  done <<< "$names"
  [ $n = 0 ]
}
need=0 light=0 other=
while read -r lref lsha _ rsha; do
  case "$lsha" in *[!0]*) ;; *) continue ;; esac
  lsha=$(git rev-parse -q --verify "$lsha^{commit}" 2> /dev/null) || continue
  base=
  case "$rsha" in *[!0]*) git cat-file -e "$rsha^{commit}" 2> /dev/null && base=$rsha ;; esac
  [ -n "$base" ] || base=$(git merge-base "$lsha" refs/remotes/origin/HEAD 2> /dev/null) || base=
  if [ -n "$base" ] && git diff --quiet "$base" "$lsha" -- .; then continue; fi
  if [ -n "$base" ] && ! needs_build "$base" "$lsha"; then light=1; continue; fi
  need=1
  [ "$lsha" = "$head" ] || other="$other $lref"
done
[ $light = 0 ] || echo "pre-push: only documents and scripts changed in a pushed ref, no build for it (RULES 160); each changed script must have been run"
[ $need = 1 ] || exit 0
if [ -n "$other" ] || ! git diff --quiet HEAD -- .; then
  echo "pre-push: the build and the unit tests run on this checkout, so it must be the pushed commit with nothing changed under haetty/; push$other from a clean checkout of it"
  exit 1
fi
bash tools/heavy.sh --label "pre-push build+unit tests $PWD" -- env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_PREFIX bash tools/hooks/cargo-checks.sh push && exit 0
echo "pre-push: NOT PUSHED. Fix it and push again; never git push --no-verify."
exit 1
