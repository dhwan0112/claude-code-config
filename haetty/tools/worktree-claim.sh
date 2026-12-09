#!/usr/bin/env bash
# One helper per worktree (RULES #21), as far as a file can hold it: a claim on the worktree this checkout is, kept in
# that worktree's own git directory (haetty-claim and haetty-claim.log: never committed, one per worktree, gone with
# `git worktree remove`). Whoever starts helpers claims a worktree once per start, under a name of that start's own,
# and hands the name over in the start prompt; the helper's commands carry it as HAETTY_CLAIM=NAME. The door is
# tools/heavy.sh and tools/heavy.ps1: in a claimed worktree a heavy job under another name, or under none, is refused
# (exit 3). A worktree without a claim behaves as it always did.
#   tools/worktree-claim.sh claim NAME [NOTE]        take a free worktree; refused (exit 1) while it is claimed, and
#                                                    for a name an earlier start used here
#   tools/worktree-claim.sh check [NAME]             NAME (default $HAETTY_CLAIM) is the holder's: exit 0, and the claim
#                                                    counts as seen now; another name or none: exit 1 with since when
#                                                    it is claimed; no claim: exit 0 and silent
#   tools/worktree-claim.sh release NAME             the holder gives it back
#   tools/worktree-claim.sh take-over NAME REASON    NAME replaces the holder and the reason goes to the log: the
#                                                    decision of the session that started the helpers or of the person,
#                                                    never a helper's
#   tools/worktree-claim.sh status                   free, or who holds it since when and when it was last seen: the
#                                                    only output that names the holder (no refusal does)
# A claim not seen for $HAETTY_CLAIM_STALE_MIN minutes (default 120; a gate or a soak is one job, seen at its start) is
# called stale: its holder may have been cut off. That is a label for whoever decides a take-over; age lets nobody in.
# Held: another helper or session, the starting session in a helper's worktree, a replaced start that comes back.
# Not held: two copies of one helper (one name, one prompt), a party that reads the holder's name from status, the
# claim file or its log, file edits and plain git commands (they pass no door).
set -u
here=$(cd "$(dirname "$0")" && pwd) || exit 2
limit=${HAETTY_CLAIM_STALE_MIN:-120}
case "$limit" in '' | *[!0-9]*) limit=120 ;; esac
usage() {
  echo "usage: worktree-claim.sh claim NAME [NOTE] | check [NAME] | release NAME | take-over NAME REASON | status   (NAME: letters, digits, . _ -)" >&2
  exit 2
}
gitdir() {
  local d=$here g
  while [ -n "$d" ]; do
    if [ -d "$d/.git" ]; then echo "$d/.git"; return; fi
    if [ -f "$d/.git" ]; then
      IFS= read -r g < "$d/.git"
      g=${g%$'\r'}
      case "$g" in "gitdir: "*) g=${g#gitdir: } ;; *) return 1 ;; esac
      case "$g" in /* | [A-Za-z]:[/\\]*) echo "$g" ;; *) echo "$d/$g" ;; esac
      return
    fi
    d=${d%/*}
  done
  return 1
}
G=$(gitdir) || G=
F=$G/haetty-claim
holder= since= note=
load() {
  holder= since= note=
  [ -n "$G" ] && [ -f "$F" ] || return 1
  IFS=$'\t' read -r holder since note < "$F"
  return 0
}
age() {
  local seen
  seen=$(stat -c %Y "$F" 2> /dev/null) || seen=$(date +%s)
  echo $((($(date +%s) - seen) / 60))
}
held() {
  local a
  a=$(age)
  printf "claimed%s since %s, last seen %s min ago" "$1" "${since:-?}" "$a"
  [ "$a" -lt "$limit" ] || printf " (stale: over %s min, the holder may have been cut off)" "$limit"
}
log() { printf '%s\t%s\t%s\t%s\n' "$(date +%FT%T)" "$1" "$2" "$3" 2> /dev/null >> "$F.log"; }
refuse() {
  log refused "$2" "$1"
  {
    echo "worktree-claim: refused: $1"
    echo "  $G is $(held "")"
    echo "  only the start that was given the holder's name in its start prompt passes, with HAETTY_CLAIM set to that name; anyone else stops here and works in another worktree"
    echo "  taking it over is decided by the session that started the helpers or by the person, never by a helper: tools/worktree-claim.sh take-over NEWNAME REASON"
  } >&2
  exit 1
}
valid() { [[ ${1:-} =~ ^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$ ]]; }
fresh() {
  [ ! -f "$F.log" ] || ! cut -f2,3 "$F.log" | grep -qxF -e "claim"$'\t'"$1" -e "take-over"$'\t'"$1" || {
    echo "worktree-claim: refused: the name '$1' was used by an earlier start in this worktree ($F.log): every start gets a name of its own" >&2
    exit 1
  }
}
cmd=${1:-}
[ $# -eq 0 ] || shift
case "$cmd" in
  status)
    if [ -z "$G" ]; then
      echo "worktree-claim: no git directory above $here: nothing to claim"
    elif load; then
      echo "worktree-claim: $G is $(held " by '$holder'")$([ -z "$note" ] || printf '; note: %s' "$note")"
    else
      echo "worktree-claim: $G is free"
    fi
    ;;
  check)
    me=${1:-${HAETTY_CLAIM:-}}
    load || exit 0
    if [ -z "$holder" ] || [ "$me" != "$holder" ]; then
      [ -n "$me" ] && why="this command's name '$me' is not the holder's" || why="this command gave no name (HAETTY_CLAIM is not set)"
      refuse "$why" "$me"
    fi
    touch "$F" 2> /dev/null
    exit 0
    ;;
  claim | take-over)
    name=${1:-}
    [ $# -eq 0 ] || shift
    text=$(printf '%s' "$*" | tr '\t\n\r' '   ')
    valid "$name" || usage
    [ -n "$G" ] || { echo "worktree-claim: no git directory above $here: nothing to claim" >&2; exit 2; }
    line=$(printf '%s\t%s\t%s' "$name" "$(date +%FT%T)" "$text")
    if [ "$cmd" = claim ]; then
      ! load || refuse "claim by '$name': the worktree is taken" "$name"
      fresh "$name"
      (set -o noclobber; echo "$line" > "$F") 2> /dev/null || {
        load || { echo "worktree-claim: cannot write $F" >&2; exit 2; }
        refuse "claim by '$name': the worktree was taken this moment" "$name"
      }
      log claim "$name" "$text"
    else
      [ -n "$text" ] || usage
      fresh "$name"
      was="no claim was held"
      ! load || was="from '$holder' (since $since, last seen $(age) min ago)"
      echo "$line" > "$F.new" && log take-over "$name" "$was: $text" && mv -f "$F.new" "$F" || {
        echo "worktree-claim: cannot write $F or its log: nothing was taken over" >&2
        exit 2
      }
    fi
    echo "worktree-claim: '$name' holds $G; its commands carry HAETTY_CLAIM=$name"
    ;;
  release)
    name=${1:-}
    [ -n "$name" ] || usage
    load || { echo "worktree-claim: no claim to release"; exit 0; }
    [ "$name" = "$holder" ] || refuse "release by '$name', who is not the holder" "$name"
    rm -f "$F" || exit 2
    log release "$name" ""
    echo "worktree-claim: '$name' released $G"
    ;;
  *) usage ;;
esac
