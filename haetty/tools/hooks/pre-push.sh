#!/usr/bin/env bash
set -u
top=$(git rev-parse --show-toplevel 2> /dev/null) || exit 0
[ -z "${GIT_DIR:-}" ] || export GIT_WORK_TREE=$top
cd "$top/haetty" 2> /dev/null || exit 0
head=$(git rev-parse HEAD)
need=0 other=
while read -r lref lsha _ rsha; do
  case "$lsha" in *[!0]*) ;; *) continue ;; esac
  lsha=$(git rev-parse -q --verify "$lsha^{commit}" 2> /dev/null) || continue
  base=
  case "$rsha" in *[!0]*) git cat-file -e "$rsha^{commit}" 2> /dev/null && base=$rsha ;; esac
  [ -n "$base" ] || base=$(git merge-base "$lsha" refs/remotes/origin/HEAD 2> /dev/null) || base=
  if [ -n "$base" ] && git diff --quiet "$base" "$lsha" -- .; then continue; fi
  need=1
  [ "$lsha" = "$head" ] || other="$other $lref"
done
[ $need = 1 ] || exit 0
if [ -n "$other" ] || ! git diff --quiet HEAD -- .; then
  echo "pre-push: the build and the unit tests run on this checkout, so it must be the pushed commit with nothing changed under haetty/; push$other from a clean checkout of it"
  exit 1
fi
bash tools/heavy.sh --label "pre-push build+unit tests $PWD" -- env -u GIT_DIR -u GIT_WORK_TREE -u GIT_INDEX_FILE -u GIT_PREFIX bash tools/hooks/cargo-checks.sh push && exit 0
echo "pre-push: NOT PUSHED. Fix it and push again; never git push --no-verify."
exit 1
