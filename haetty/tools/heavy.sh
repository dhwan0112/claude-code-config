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
locker=
if command -v flock > /dev/null 2>&1; then locker=flock
elif command -v lockf > /dev/null 2>&1; then
  ( exec 8>> "$dir/probe.lock"; lockf -s -t 0 8 2> /dev/null )
  case $? in 0 | 75) locker=lockf ;; esac
fi
take() { if [ "$locker" = flock ]; then flock -n "$1"; else lockf -s -t 0 "$1"; fi; }
holders() {
  local i busy=0 who=
  for i in $(seq 1 "$slots"); do
    if ( exec 8>> "$dir/slot$i.lock"; take 8 ); then who="$who slot$i:free"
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
  echo "heavy: no flock or lockf that locks here and no tools/heavy.ps1 to take a slot through: nothing run: $label" >&2
  exit 2
}
if [ $mode = status ]; then
  [ -n "$locker" ] || winslot -Status
  h=$(holders); busy=${h%% *}
  echo "heavy slots ($slots, $dir):${h#"$busy"}"
  exit "$busy"
fi
if [ $mode = run ]; then
  [ $# -gt 0 ] || { echo "usage: heavy.sh [--label TEXT] [--] CMD [ARGS] | --hold TEXT | --status" >&2; exit 2; }
  [ -z "${HAETTY_HEAVY_SLOT:-}" ] || exec "$@"
  claim=$(dirname "$0")/worktree-claim.sh
  if [ -f "$claim" ]; then bash "$claim" check; [ $? != 1 ] || exit 3; fi
fi
if [ -z "$locker" ]; then
  [ $mode = run ] || { echo "heavy: --hold needs flock or lockf: nothing held: $label" >&2; exit 2; }
  winslot -Label "$label" -- "$(cygpath -w "$BASH" 2> /dev/null)" "$0" --label "$label" -- "$@"
fi
t0=$(date +%s) said=0 got=
while :; do
  for i in $(seq 1 "$slots"); do
    exec 9>> "$dir/slot$i.lock"
    if take 9; then got=$i; break 2; fi
    exec 9>&-
  done
  if [ $said = 0 ]; then
    h=$(holders); echo "heavy: all $slots slots in use (${h#* }); waiting: $label" >&2; said=1
  fi
  sleep 2
done
waited=$(( $(date +%s) - t0 ))
echo "$$ $(date +%T) $label" > "$dir/slot$got.who"
log start "$got" "waited $waited s"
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
