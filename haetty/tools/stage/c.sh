#!/usr/bin/env bash
D="$(dirname "$0")"
. "$D/e.sh"
. "$D/gatemark.sh"
export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-$HAETTY_TEST_BASE}
mkdir -p "$HAETTY_TEST_TMP" || exit 1
bash "$D/msg-check.sh" "$1" || exit 1
[ ! -f "$D/../check-protected.sh" ] || bash "$D/../check-protected.sh" --message "$1" || exit 1
git add -A . || exit 1
index=$(git write-tree) || exit 1
if git rev-parse -q --verify HEAD > /dev/null; then head=HEAD; else head=$(git hash-object -t tree /dev/null); fi
mapfile -t changed < <(git diff --cached --name-only --relative "$head" -- .)
mapfile -t docs < <(printf '%s\n' "${changed[@]}" | grep -E '^(docs/|.*\.md$)')
branch=$(git symbolic-ref --short -q HEAD)
if [ "${HAETTY_COMMIT_MODE:-}" = gate ] || [ "$head" != HEAD ]; then mode=gate
elif [ "$(gm_code "$index")" = "$(gm_code HEAD)" ]; then mode=documents
elif [[ $branch == haetty/* ]]; then mode=light
else mode=gate
fi
echo "c.sh: $mode commit on ${branch:-a detached HEAD}"
if [ $mode = light ] && [ -z "${HAETTY_HEAVY_SLOT:-}" ] && [ -f "$D/../heavy.sh" ]; then
  exec bash "$D/../heavy.sh" --label "c.sh light commit $PWD" -- bash "$0" "$@"
fi
ok=1
case $mode in
  documents) gm_doc_checks "${docs[@]}" || ok=0 ;;
  light)
    [ "$(git config core.hooksPath)" = haetty/tools/hooks ] || bash tools/hooks/pre-commit.sh || ok=0
    mapfile -t crates < <(printf '%s\n' "${changed[@]}" | sed -n 's|^crates/\([^/]*\)/.*|\1|p' | sort -u)
    if printf '%s\n' "${changed[@]}" | grep -qE '^(Cargo\.toml|Cargo\.lock|\.cargo/|rust-toolchain)'; then gm_cargo_test --workspace || ok=0
    elif [ ${#crates[@]} -gt 0 ]; then
      args=()
      for c in "${crates[@]}"; do args+=(-p "$c"); done
      gm_cargo_test "${args[@]}" || ok=0
    fi
    for t in $(printf '%s\n' "${changed[@]}" | sed -n -e 's|^tools/test-\([^/]*\)\.sh$|\1|p' -e 's|^tools/\([^/]*\)\.sh$|\1|p' -e 's|^tools/stage/.*|stage|p' -e 's|^tools/hooks/.*|hooks|p' | sort -u); do
      [ -f "tools/test-$t.sh" ] || continue
      echo "== self-test tools/test-$t.sh"
      bash "tools/test-$t.sh" > "$HAETTY_TEST_TMP/c-selftest-$t.log" 2>&1 || { ok=0; echo "FAILED: tools/test-$t.sh"; }
      tail -1 "$HAETTY_TEST_TMP/c-selftest-$t.log"
    done
    [ ${#docs[@]} = 0 ] || gm_doc_checks "${docs[@]}" || ok=0
    ;;
  gate) gm_gate || ok=0 ;;
esac
[ $ok = 1 ] || { echo "NOT COMMITTED"; exit 1; }
git commit -q -F "$1" || { echo "NOT COMMITTED"; exit 1; }
[ $mode != gate ] || gm_mark HEAD || echo "note: no gate pass recorded (no haetty/ tree here)"
git log --format='%h %an <%ae> %s' -1
