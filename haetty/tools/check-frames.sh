#!/usr/bin/env bash
# A reference scene has its frame on both sides (RULES #142): every crates/haetty-gui/tests/reference/linux/NAME.ccrf
# has windows/NAME.ccrf, or HANDOFF's PW list names it in backticks (the Windows PC then owes the frame). It is the
# rule of reftest::every_scene_has_a_windows_frame_or_a_line_in_pw read from the files alone: that test is built on
# Unix only, so tools\gate.ps1 runs this as a step of its own (Git Bash). Prints every frame that is missing; a Windows
# frame without a Linux one belongs to a scene of the Windows build (tabs-console-host): listed, no failure.
#   tools/check-frames.sh [REFERENCE_DIR [HANDOFF]]     (default: $HAETTY_REFERENCE_DIR or the repository's folder;
#                                                       docs/HANDOFF.md)
cd "$(dirname "$0")/.." || exit 2
ref=${1:-${HAETTY_REFERENCE_DIR:-crates/haetty-gui/tests/reference}}
handoff=${2:-docs/HANDOFF.md}
pw=$(tr -d '\r' < "$handoff" | awk '!on && /^- \*\*PW: what is left on Windows\*\*/ { on = 1; print; next } on && /^( |$)/ { print; next } on { exit }')
case "$pw" in
  *windows/*) ;;
  *) echo "frames: no PW list in $handoff (a line starting with \"- **PW: what is left on Windows**\" that names the windows/ branches), so nothing was checked"; exit 1 ;;
esac
names() {
  local f
  for f in "$1"/*.ccrf; do
    [ -f "$f" ] || continue
    f=${f##*/}; echo "${f%.ccrf}"
  done
}
linux=$(names "$ref/linux")
[ -n "$linux" ] || { echo "frames: no Linux frame in $ref/linux, so nothing was checked"; exit 1; }
owed= missing= only=
for n in $linux; do
  [ -f "$ref/windows/$n.ccrf" ] && continue
  if grep -qF -- "\`$n\`" <<< "$pw"; then owed="$owed $n"; else missing="$missing $n"; fi
done
for n in $(names "$ref/windows"); do [ -f "$ref/linux/$n.ccrf" ] || only="$only $n"; done
[ -z "$only" ] || echo "frames: Windows only (a scene of the Windows build, no Linux frame):$only"
[ -z "$owed" ] || echo "frames: no Windows frame yet, named in HANDOFF's PW list (the Windows PC adds them):$owed"
if [ -n "$missing" ]; then
  echo "frames: no Windows frame and no name in HANDOFF's PW list:$missing"
  echo "a new scene fails the Windows gate until the Windows PC adds its frame: name each in the PW list of $handoff in backticks (RULES #142)"
  exit 1
fi
echo "frames: $(wc -w <<< "$linux") Linux frames, each with its Windows frame or its name in HANDOFF's PW list"
