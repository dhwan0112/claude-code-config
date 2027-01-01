#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/titlerun; haetty_guard $W; mkdir -p $W/rt $W/cfg $W/home $W/claude; chmod 700 $W/rt
export HOME=$W/home CLAUDE_CONFIG_DIR=$W/claude HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg HAETTY_LOG=info
export HAETTY_DUMP_FRAME=$W/f.ppm HAETTY_LOG_FILE=$W/gui.log HAETTY_TITLE_BUTTONS="appmenu:minimize,maximize,close"
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
logged() { grep -c "$1" $W/gui.log; }
sizes() { HAETTY_LOG=warn $BIN status --json | python3 -I "$E2E/sizes.py"; }
setsid $BIN --cols 60 --rows 10 --restore-tabs false --start-folder launch --decorations integrated sh -c 'printf "$ ls\nCargo.toml  docs\n$ "; exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!; own_hold $GP
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
eval "$(xdotool getwindowgeometry --shell $GW)"
grep -q "decorations: Integrated on X11 -> Integrated" $W/gui.log && ok "integrated on request (X11)" || bad "decorations" "$(grep decorations: $W/gui.log)"
grep -m1 "title buttons from" $W/gui.log | sed 's/^/  /'
s=$(sizes); [ "$s" = "sh=60x10" ] && ok "the program keeps its 60x10 (the title row is extra)" || bad "size" "$s"
CW=$(( (WIDTH - 20) / 60 )); CH=$(( (HEIGHT - 12) / 11 )); OX=$(( (WIDTH - 60*CW) / 2 )); OY=$(( (HEIGHT - 11*CH) / 2 ))
ty=$(( OY + CH/2 )); btn() { echo $(( OX + (60 - 9 + 3*$1 + 1) * CW + CW/2 )); }
echo "  window ${WIDTH}x${HEIGHT}, cell ${CW}x${CH}, origin $OX,$OY"
[ -n "$OUT" ] && pnmtopng $W/f.ppm > "$OUT/linux-x11-integrated-one-tab.png"
close_ink() { python3 -I - $W/f.ppm $(( OX + 57*CW )) $OY $(( 3*CW )) $CH <<'EOF'
import sys
hdr = open(sys.argv[1], "rb").read().split(b"\n", 3); w = int(hdr[1].split()[0]); px = hdr[3]
x0, y0, cw, ch = map(int, sys.argv[2:])
fg, bg = 0xce, 0x14
dim = (fg * 135 + bg * 120) // 255
v = [max(px[(y*w + x)*3:(y*w + x)*3 + 3]) for y in range(y0, y0 + ch) for x in range(x0, x0 + cw)]
print(max(v), sum(1 for c in v if c > dim), bg, dim, fg)
EOF
}
read -r m0 n0 BG DIM FG < <(close_ink)
xdotool mousemove --window $GW "$(btn 2)" $ty; sleep 0.8
read -r m1 n1 _ _ _ < <(close_ink)
echo "  close cells: brightest $m0 unhovered, $m1 under the pointer (bg $BG, dim $DIM, fg $FG)"
[ "$m0" -gt "$BG" ] && [ "$n0" = 0 ] && [ "$m1" -ge $(( (DIM + FG) / 2 )) ] && ok "close glyph: dim, brightens toward the foreground under the pointer ($m0 -> $m1, $n1 px above dim)" || bad "hover" "brightest $m0 -> $m1, above dim $n0 -> $n1"
[ -n "$OUT" ] && pnmtopng $W/f.ppm > "$OUT/linux-x11-integrated-hover-close.png"
xdotool mousemove --window $GW "$(btn 1)" "$ty" click 1; sleep 0.5
[ "$(logged 'maximize button -> maximized true')" -ge 1 ] && ok "maximize button: set_maximized(true)" || bad "maximize" "$(grep 'title bar' $W/gui.log | tail -2)"
xdotool mousemove --window $GW "$(btn 0)" "$ty" click 1; sleep 0.5
[ "$(logged 'title bar: minimize')" -ge 1 ] && ok "minimize button: set_minimized" || bad "minimize" "$(grep 'title bar' $W/gui.log | tail -2)"
xdotool mousemove --window $GW $(( OX + 20*CW )) "$ty" mousedown 1 mousemove --window $GW "$(btn 2)" "$ty" mouseup 1; sleep 0.5
[ "$(logged 'title bar: close')" = 0 ] && kill -0 $GP 2>/dev/null && ok "press on the title, release on close: nothing closes" || bad "release elsewhere" "closed"
xdotool mousemove --window $GW $(( OX + 30*CW )) "$ty" click 1; sleep 0.6
d0=$(logged 'title bar: drag_window'); [ "$d0" -ge 1 ] && ok "press on empty title space: drag_window" || bad "drag" "$d0"
xdotool mousemove --window $GW $(( OX + 30*CW )) "$ty" click --repeat 2 --delay 120 1; sleep 0.5
[ "$(logged 'double click -> maximized')" -ge 1 ] && ok "double click: maximize toggled" || bad "double click" "$(grep 'title bar' $W/gui.log | tail -2)"
xdotool mousemove --window $GW 2 $(( HEIGHT / 2 )) click 1; sleep 0.5
[ "$(logged 'drag_resize_window West')" -ge 1 ] && ok "left edge: drag_resize_window West" || bad "edge" "$(grep 'title bar' $W/gui.log | tail -2)"
xdotool mousemove --window $GW $(( WIDTH - 2 )) $(( HEIGHT - 2 )) click 1; sleep 0.5
[ "$(logged 'drag_resize_window SouthEast')" -ge 1 ] && ok "corner: drag_resize_window SouthEast" || bad "corner" "$(grep 'title bar' $W/gui.log | tail -2)"
n0=$(grep -c 'title bar' $W/gui.log)
xdotool mousemove --window $GW $(( OX + 30*CW )) "$ty" click 3; sleep 0.4
[ "$(grep -c 'title bar' $W/gui.log)" = "$n0" ] && kill -0 $GP 2>/dev/null && ok "right click on the title row: no action ($n0 title-bar lines before and after)" || bad "right click" "$(grep 'title bar' $W/gui.log | tail -2)"
xdotool windowfocus $GW; sleep 0.3; xdotool key ctrl+shift+t; sleep 1.5
xdotool mousemove --window $GW $(( OX + 2*CW )) "$ty" click 1; sleep 0.6
[ -n "$OUT" ] && pnmtopng $W/f.ppm > "$OUT/linux-x11-integrated-two-tabs.png"
s=$(sizes); [ "$s" = "sh=60x10 sh=60x10" ] && ok "second tab: same 60x10, no resize of the first (the title row was already there)" || bad "two tabs" "$s"
xdotool mousemove --window $GW "$(btn 2)" "$ty" click 1
for i in $(seq 1 20); do kill -0 $GP 2>/dev/null || break; sleep 0.2; done
kill -0 $GP 2>/dev/null && bad "close button" "window still there" || ok "close button: the window closed ($(logged 'title bar: close') close)"
own_kill $GP; haetty_reap 20 $GP
python3 -I "$E2E/fake-wm.py" > $W/wm.log 2>&1 & WMP=$!; own_hold $WMP
for _ in $(seq 50); do grep -q listening $W/wm.log && break; sleep 0.1; done
for ov in settings:ctrl+comma sessions:ctrl+shift+o palette:ctrl+shift+p; do
  name=${ov%%:*}
  setsid $BIN --cols 60 --rows 10 --restore-tabs false --start-folder launch --decorations integrated sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!; own_hold $GP
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 1.5
  xdotool windowfocus --sync $GW; sleep 0.3; xdotool key --clearmodifiers ${ov#*:}; sleep 0.8
  [ -n "$OUT" ] && pnmtopng $W/f.ppm > "$OUT/linux-x11-integrated-$name-open.png"
  case $name in settings) seen='settings: opened' ;; sessions) seen='sessions: ' ;; *) seen='' ;; esac
  [ -z "$seen" ] || { [ "$(logged "$seen")" -ge 1 ] && ok "$name: opened" || bad "$name" "not opened"; }
  xdotool mousemove --window $GW "$(btn 1)" "$ty" click 1; sleep 0.6
  xprop -id $GW _NET_WM_STATE | grep -q _NET_WM_STATE_MAXIMIZED_HORZ && ok "$name open: maximize button -> _NET_WM_STATE has MAXIMIZED" || bad "$name maximize" "$(xprop -id $GW _NET_WM_STATE; grep 'title bar' $W/gui.log | tail -1)"
  xdotool mousemove --window $GW "$(btn 1)" "$ty" click 1; sleep 0.6
  xprop -id $GW _NET_WM_STATE | grep -q MAXIMIZED && bad "$name restore" "$(xprop -id $GW _NET_WM_STATE)" || ok "$name open: maximize again -> restored"
  xdotool mousemove --window $GW "$(btn 0)" "$ty" click 1; sleep 0.6
  xwininfo -id $GW | grep -q IsUnMapped && xprop -id $GW WM_STATE | grep -q Iconic && ok "$name open: minimize button -> the window hides (Iconic)" || bad "$name minimize" "$(xwininfo -id $GW | grep 'Map State')"
  xdotool windowmap --sync $GW; sleep 0.8
  xdotool mousemove --window $GW "$(btn 2)" "$ty" click 1
  for i in $(seq 1 25); do kill -0 $GP 2>/dev/null || break; sleep 0.2; done
  kill -0 $GP 2>/dev/null && bad "$name close" "window still there" || ok "$name open: close button -> the window closed"
  own_kill $GP; haetty_reap 20 $GP
done
own_kill $WMP; haetty_reap 10 $WMP
haetty_stop_daemon "$BIN"
echo "TOTAL titlerun: $P passed, $F failed"
HAETTY_TITLE_BUTTONS="close,minimize,maximize:" setsid $BIN --cols 60 --rows 6 --restore-tabs false --start-folder launch --decorations integrated sh -c 'exec sleep 600' > /dev/null 2>&1 < /dev/null & GP=$!; own_hold $GP
timeout 10 xdotool search --sync --onlyvisible --pid $GP > /dev/null; sleep 2
grep "title buttons from" $W/gui.log | tail -1 | sed 's/^/  /'
[ -n "$OUT" ] && pnmtopng $W/f.ppm > "$OUT/linux-x11-integrated-buttons-left.png"
own_kill $GP; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"
exit $((F > 0))
