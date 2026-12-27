#!/usr/bin/env bash
set -u
dir=${HAETTY_HEAVY_DIR:-/tmp/haetty-heavy} slots=${HAETTY_HEAVY_SLOTS:-2}
mode=run label=
while [ $# -gt 0 ]; do
  case "$1" in
    --label) label=$2; shift 2 ;;
    --hold) mode=hold label=$2; shift 2 ;;
    --status) mode=status; shift ;;
    --) shift; break ;;
    -h|--help) printf '%s\n' 'usage: tools/heavy.sh [--label TEXT] [--] CMD [ARGS]' '       tools/heavy.sh --hold TEXT' '       tools/heavy.sh --status' 'details: docs/code/tools.md'; exit 0 ;;
    *) break ;;
  esac
done
[ -n "$label" ] || label="${*:-?}"
label=$(printf '%s' "$label" | tr '\t\n' '  ' | cut -c1-120)
mkdir -p "$dir" || exit 2
log() { printf '%s\t%s\tslot %s\t%s\tpid %s\t%s\n' "$(date +%FT%T)" "$1" "$2" "$3" "$$" "$label" >> "$dir/heavy.log"; }
q=$dir/queue
alive() { kill -0 "$1" 2> /dev/null || [ -d "/proc/$1" ]; }
newer() { [ -n "$(find "$q/$1" -maxdepth 0 -newermt "-$2 seconds" 2> /dev/null)" ]; }
tickets() { find "$q" -maxdepth 1 -type f -name '[ab]-*-*' -printf '%f\n' 2> /dev/null | LC_ALL=C sort; }
first_ticket() {
  local f
  while IFS= read -r f; do
    if alive "${f##*-}" && newer "$f" 5; then echo "$f"; return; fi
    alive "${f##*-}" && newer "$f" 60 || rm -f "$q/$f"
  done < <(tickets)
}
line() {
  local f ts n=0 now
  now=$(date +%s)
  while IFS= read -r f; do
    alive "${f##*-}" && newer "$f" 5 || continue
    n=$((n + 1)) ts=${f#?-}; ts=${ts%%-*}
    printf '  %s. %s (pid %s, waiting %s s%s)\n' "$n" "$(head -c 120 "$q/$f" 2> /dev/null)" "${f##*-}" "$((now - ts / 1000000000))" "$([ "${f%%-*}" = a ] && echo ', first in line')"
  done < <(tickets)
}
holders() {
  local i busy=0 who=
  for i in $(seq 1 "$slots"); do
    if ( exec 8>> "$dir/slot$i.lock"; flock -n 8 ); then who="$who slot$i:free"
    else busy=$((busy + 1)); who="$who slot$i:[$(cut -c1-80 "$dir/slot$i.who" 2>/dev/null)]"; fi
  done
  echo "$busy$who"
}
winslot() {
  local ps1 pw
  ps1=$(dirname "$0")/heavy.ps1
  pw=$(command -v pwsh 2> /dev/null || command -v powershell.exe 2> /dev/null)
  case "$(uname -s)" in
    MINGW* | MSYS*) [ -f "$ps1" ] && [ -n "$pw" ] && [ -n "${BASH:-}" ] && exec "$pw" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(cygpath -w "$ps1")" "$@" ;;
  esac
  echo "heavy: no flock here and no tools/heavy.ps1 to take a slot through: nothing run: $label" >&2
  exit 2
}
if [ $mode = status ]; then
  command -v flock > /dev/null 2>&1 || winslot -Status
  h=$(holders); busy=${h%% *}
  echo "heavy slots ($slots, $dir):${h#"$busy"}"
  w=$(line)
  if [ -n "$w" ]; then echo "waiting, in order:"; printf '%s\n' "$w"; else echo "waiting: none"; fi
  exit "$busy"
fi
if [ $mode = run ]; then
  [ $# -gt 0 ] || { echo "usage: heavy.sh [--label TEXT] [--] CMD [ARGS] | --hold TEXT | --status" >&2; exit 2; }
  [ -z "${HAETTY_HEAVY_SLOT:-}" ] || exec "$@"
  claim=$(dirname "$0")/worktree-claim.sh
  if [ -f "$claim" ]; then bash "$claim" check; [ $? != 1 ] || exit 3; fi
fi
if ! command -v flock > /dev/null 2>&1; then
  [ $mode = run ] || { echo "heavy: --hold needs flock: nothing held: $label" >&2; exit 2; }
  winslot -Label "$label" -- "$(cygpath -w "$BASH")" "$0" --label "$label" -- "$@"
fi
mkdir -p "$q" || exit 2
rank=b
[ "${HAETTY_HEAVY_FIRST:-}" != 1 ] || { rank=a; echo "heavy: first in line (HAETTY_HEAVY_FIRST=1): $label" >&2; }
ticket=$q/$rank-$(date +%s%N)-$$
trap 'rm -f "$ticket"' EXIT
printf '%s\n' "$label" > "$ticket" || exit 2
t0=$(date +%s) said=0 got=
while :; do
  [ -e "$ticket" ] && touch "$ticket" || printf '%s\n' "$label" > "$ticket"
  if [ "$(first_ticket)" = "${ticket##*/}" ]; then
    for i in $(seq 1 "$slots"); do
      exec 9>> "$dir/slot$i.lock"
      if flock -n 9; then got=$i; break 2; fi
      exec 9>&-
    done
  fi
  if [ $said = 0 ]; then
    h=$(holders)
    if [ "${h%% *}" -ge "$slots" ]; then echo "heavy: all $slots slots in use (${h#* }); waiting: $label" >&2
    else echo "heavy: waiting for its turn in line: $label" >&2; fi
    said=1
  fi
  sleep 0.3
done
rm -f "$ticket"
waited=$(( $(date +%s) - t0 ))
echo "$$ $(date +%T) $label" > "$dir/slot$got.who"
log start "$got" "waited $waited s$([ $rank = a ] && echo ', first in line')"
[ $said = 0 ] || echo "heavy: slot $got after $waited s: $label" >&2
export HAETTY_HEAVY_SLOT=$got
if [ $mode = hold ]; then
  echo "SLOT $got WAITED $waited"
  cat > /dev/null
  rc=0
else
  "$@" 9>&-; rc=$?
fi
log end "$got" "exit $rc after $(( $(date +%s) - t0 - waited )) s"
: > "$dir/slot$got.who"
exit $rc
