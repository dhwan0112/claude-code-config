#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/.." || exit 2
want=haetty/tools/hooks
cur=$(git config --get core.hooksPath)
case "${1:-}" in
  "") ;;
  --off)
    [ "$cur" != "$want" ] || git config --unset core.hooksPath
    echo "hooks: off"
    exit 0
    ;;
  *)
    echo "usage: tools/install-hooks.sh [--off]"
    exit 2
    ;;
esac
[ "$cur" != "$want" ] || { echo "hooks: on ($want)"; exit 0; }
[ -z "$cur" ] || { echo "hooks: core.hooksPath is already $cur; left as it is"; exit 1; }
own=$(find "$(git rev-parse --git-common-dir)/hooks" -maxdepth 1 -type f ! -name '*.sample' 2> /dev/null)
[ -z "$own" ] || { printf 'hooks: the repository has hooks of its own, which core.hooksPath would turn off:\n%s\n' "$own"; exit 1; }
git config core.hooksPath "$want" && echo "hooks: on ($want): pre-commit, commit-msg, pre-push"
