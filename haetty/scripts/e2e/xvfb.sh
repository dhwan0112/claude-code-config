#!/usr/bin/env bash
[ -n "${HAETTY_HEAVY_SLOT:-}" ] || exec "$(dirname "$0")/../../tools/heavy.sh" --label "xvfb.sh $*" -- bash "$0" "$@"
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP || exit 3
n=$((100 + $$ % 800))
while [ -e /tmp/.X11-unix/X$n ] || [ -e /tmp/.X$n-lock ] || grep -q "@/tmp/.X11-unix/X$n\b" /proc/net/unix 2>/dev/null; do
  n=$((n + 1))
done
export HAETTY_XVFB=:$n
if command -v Xvfb > /dev/null && [ -w /tmp/.X11-unix ]; then
  Xvfb :$n -screen 0 1600x1000x24 -dpi 96 -nolisten tcp > "$HAETTY_RUN/xvfb.log" 2>&1 &
  XP=$!
  unset WAYLAND_DISPLAY; export DISPLAY=:$n HAETTY_XVFB=:$n WINIT_X11_SCALE_FACTOR=1
  for i in $(seq 1 20); do xdotool getdisplaygeometry > /dev/null 2>&1 && break; sleep 0.25; done
  "$@"; rc=$?
  kill $XP 2>/dev/null; haetty_reap 20 $XP; exit $rc
fi
X=${HAETTY_XROOT:-}
[ -n "$X" ] && [ -x "$X/usr/bin/Xvfb" ] || { echo "xvfb.sh: no usable Xvfb (install xvfb, or set HAETTY_XROOT)" >&2; exit 77; }
XNS_UID=$(id -u); XNS_GID=$(id -g); export XNS_UID XNS_GID XNS_X=$X XNS_RUN=$HAETTY_RUN XNS_N=$n
exec unshare -rm sh -c '
  mkdir -p $XNS_RUN/xns-up; cp $XNS_X/usr/bin/xkbcomp $XNS_RUN/xns-up/
  mount -t overlay overlay -o lowerdir=$XNS_RUN/xns-up:/usr/bin /usr/bin || { echo OVERLAY_FAIL; exit 1; }
  mount -t tmpfs none "$(readlink -f /tmp/.X11-unix)" || echo X11UNIX_FAIL
  for d in $XNS_HIDE; do mount -t tmpfs none "$d" || echo "HIDE_FAIL $d"; done
  exec unshare -U --map-user=$XNS_UID --map-group=$XNS_GID sh -c '"'"'
    LD_LIBRARY_PATH=$XNS_X/usr/lib/x86_64-linux-gnu $XNS_X/usr/bin/Xvfb :$XNS_N -screen 0 1600x1000x24 -dpi 96 -nolisten tcp -fp $XNS_X/usr/share/fonts/X11/misc > $XNS_RUN/xvfb.log 2>&1 &
    XP=$!
    unset WAYLAND_DISPLAY
    export DISPLAY=:$XNS_N HAETTY_XVFB=:$XNS_N WINIT_X11_SCALE_FACTOR=1
    for i in 1 2 3 4 5 6 7 8 9 10 11 12; do xdotool getdisplaygeometry >/dev/null 2>&1 && break; sleep 0.25; done
    "$@"; rc=$?
    kill $XP 2>/dev/null; exit $rc
  '"'"' xns "$@"
' xns "$@"
