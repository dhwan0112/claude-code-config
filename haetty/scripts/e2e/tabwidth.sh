#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
OUT=${1:-}
W=$HAETTY_RUN/tabwidthrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/home $W/claude $W/state $W/cfg $W/work
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HAETTY_DUMP_FRAME=$W/f.ppm CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export HAETTY_TITLE_BUTTONS="appmenu:minimize,maximize,close" SHELL=/bin/sh ENV='' PS1='$ '
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
printf 'restore-tabs = false\nsidebar = hide\nobserve-new-tabs = true\n' > $W/cfg/config
J() { HAETTY_LOG=warn $BIN status --json; }
sid() { J | python3 -Ic "import json,sys; s=sorted(json.load(sys.stdin)['sessions'], key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
scr() { HAETTY_LOG=warn $BIN screen "$1" 2> /dev/null; }
logged() { grep -c -- "$1" $W/gui.log; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 20 "$1"; sleep 0.6; }
pal() { key ctrl+shift+p; typ "$1"; key Return; }
name() { key ctrl+shift+r; typ "$1"; key Return; }
shot() { [ -n "$OUT" ] && sleep 0.5 && pnmtopng $W/f.ppm > "$OUT/tabwidth-$1.png" 2> /dev/null; }
hash() { sha1sum $W/f.ppm | cut -c1-40; }
start() {
  setsid $BIN "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2
  for _i in 1 2 3 4 5 6 7 8 9 10; do xdotool windowfocus --sync $GW 2> /dev/null; [ "$(xdotool getwindowfocus)" = "$GW" ] && break; sleep 0.3; done
  eval "$(xdotool getwindowgeometry --shell $GW)"
  CW=$(( (WIDTH - 20) / CC )); CH=$(( (HEIGHT - 12) / RR )); OX=$(( (WIDTH - CC*CW) / 2 )); OY=$(( (HEIGHT - RR*CH) / 2 ))
  TY=$(( OY + CH/2 ))
  echo "INFO window ${WIDTH}x${HEIGHT}, $CC x $RR cells of ${CW}x${CH}, origin $OX,$OY"
}
cx() { echo $(( OX + $1*CW + CW/2 )); }
at() { xdotool mousemove --window $GW "$(cx $1)" $TY; sleep 0.4; }
press_at() { at $1; xdotool click 1; sleep 0.8; }
drag() {
  local from=$1 by=$2 i
  at $from; xdotool mousedown 1; sleep 0.4; H0=$(hash)
  for i in $(seq 1 $by); do xdotool mousemove --window $GW "$(cx $(( from + i )))" $TY; sleep 0.15; done
  sleep 0.6; H1=$(hash)
  xdotool mousemove --window $GW "$(cx $(( from + by )))" $(( OY + 6*CH )); sleep 0.4
  xdotool mouseup 1; sleep 0.8
}
col14() { grep -v '^#' $W/state/tabs/last.tsv 2> /dev/null | awk -F'\t' -v n="$1" '$1 == n { print $14 }'; }
grip_base() { grep -o "tab width: grip tab $1 at [0-9]*" $W/gui.log | tail -1 | awk '{print $NF}'; }
stop() { kill $GP 2> /dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"; sleep 0.6; }

cd $W/work || exit 2
CC=100 RR=11
start --cols 100 --rows 10 --restore-tabs false --start-folder launch --decorations integrated
grep -q "decorations: Integrated on X11 -> Integrated" $W/gui.log && ok "(A) the integrated title bar" || bad "(A) decorations" "$(grep decorations: $W/gui.log)"
name alpha; key ctrl+shift+t; name bravo; key ctrl+shift+t; name charlie
S1=$(sid 1); S2=$(sid 2); S3=$(sid 3)
[ -n "$S3" ] && ok "(A) three tabs named alpha, bravo, charlie" || bad "(A) tabs" "sessions '$S1' '$S2' '$S3'"
shot three
W1=11
at 4; at $(( W1 - 1 ))
[ "$(logged 'pointer: ColResize')" -ge 1 ] && ok "(A) over tab 1's right edge the pointer is the column-resize cursor" || bad "(A) cursor" "$(grep 'pointer:' $W/gui.log | tail -2)"
at 4
grep 'pointer:' $W/gui.log | tail -1 | grep -q Default && ok "(A) back on the tab's body: the default cursor" || bad "(A) cursor back" "$(grep 'pointer:' $W/gui.log | tail -2)"
dw0=$(logged 'title bar: drag_window'); mx0=$(logged 'double click -> maximized')
drag $(( W1 - 1 )) 6
base=$(grip_base 1)
[ "$base" = "$W1" ] && ok "(A) the press on the edge grips tab 1 at its automatic width $W1" || bad "(A) grip" "$(grep 'tab width:' $W/gui.log | tail -3)"
[ "$H0" != "$H1" ] && ok "(A) the row is drawn again while the button is held (live)" || bad "(A) live" "the frame did not change during the drag"
[ "$(logged "tab width: tab 1 manual $(( W1 + 6 )) (mouse)")" = 1 ] && ok "(A) dragged 6 cells right, ending below the row: tab 1 manual $(( W1 + 6 ))" || bad "(A) drag" "$(grep 'tab width:' $W/gui.log | tail -3)"
[ "$(col14 alpha)" = "$(( W1 + 6 ))" ] && ok "(A) last.tsv saves alpha's width $(( W1 + 6 )) (column 14) after the release" || bad "(A) saved width" "column 14 of alpha: '$(col14 alpha)'"
[ "$(logged 'title bar: drag_window')" = "$dw0" ] && ok "(A) the press on the edge did not start the window drag" || bad "(A) window drag" "$(grep 'title bar' $W/gui.log | tail -2)"
grep 'pointer:' $W/gui.log | tail -1 | grep -q Default && ok "(A) after the release below the row: the default cursor again" || bad "(A) cursor after" "$(grep 'pointer:' $W/gui.log | tail -2)"
typ M3; scr "$S3" | grep -q M3 && ! scr "$S1" | grep -q M3 && ok "(A) the press on tab 1's edge did not select tab 1 (keys still reach tab 3)" || bad "(A) selected" "$(scr "$S1" | tail -2)"
shot dragged
press_at 14
typ M1; scr "$S1" | grep -q M1 && ok "(A) column 14, bravo's body before, now selects the wider tab 1" || bad "(A) wider select" "$(scr "$S2" | tail -2)"
at $(( W1 + 6 - 1 )); xdotool click --repeat 2 --delay 120 1; sleep 0.8
[ "$(logged 'tab width: tab 1 automatic (double click)')" = 1 ] && ok "(A) a double click on the edge: tab 1 automatic again" || bad "(A) double click" "$(grep 'tab width:' $W/gui.log | tail -3)"
grep -v '^#' $W/state/tabs/last.tsv | awk -F'\t' '$1 == "alpha"' | grep -q . && [ -z "$(col14 alpha)" ] && ok "(A) after the double click last.tsv saves alpha automatic (column 14 empty)" || bad "(A) saved automatic" "column 14 of alpha: '$(col14 alpha)'"
[ "$(logged 'double click -> maximized')" = "$mx0" ] && [ "$(logged 'title bar: drag_window')" = "$dw0" ] && ok "(A) the double click on the edge neither maximized nor moved the window" || bad "(A) double maximize" "$(grep 'title bar' $W/gui.log | tail -2)"
press_at 14
typ M2; scr "$S2" | grep -q M2 && ! scr "$S1" | grep -q M2 && ok "(A) column 14 is bravo's again and a press on its body selects it" || bad "(A) body select" "$(scr "$S1" | tail -2)"
pal "tab wider"
[ "$(logged "tab width: tab 2 manual $(( W1 + 4 )) (palette)")" = 1 ] && ok "(A) palette Tab wider: the active tab 2 is 4 cells wider" || bad "(A) wider" "$(grep 'tab width:' $W/gui.log | tail -2)"
[ "$(col14 bravo)" = "$(( W1 + 4 ))" ] && ok "(A) last.tsv saves bravo's width $(( W1 + 4 )) after the palette step" || bad "(A) saved palette width" "column 14 of bravo: '$(col14 bravo)'"
pal "tab narrower"; pal "tab narrower"
[ "$(logged "tab width: tab 2 manual $(( W1 - 4 )) (palette)")" = 1 ] && ok "(A) palette Tab narrower twice: $(( W1 - 4 ))" || bad "(A) narrower" "$(grep 'tab width:' $W/gui.log | tail -2)"
pal "width: automatic"
[ "$(logged 'tab width: tab 2 automatic (palette)')" = 1 ] && ok "(A) palette Tab width: automatic" || bad "(A) auto" "$(grep 'tab width:' $W/gui.log | tail -2)"
key ctrl+shift+p; sleep 0.3; n0=$(logged 'tab width: grip'); at $(( W1 - 1 )); xdotool click 1; sleep 0.6; key Escape
[ "$(logged 'tab width: grip')" = "$n0" ] && ok "(A) with the palette open the edge does not grip" || bad "(A) overlay" "$(grep 'tab width:' $W/gui.log | tail -2)"
press_at 60; at 60; xdotool click --repeat 2 --delay 120 1; sleep 0.8
[ "$(logged 'title bar: drag_window')" -gt "$dw0" ] && [ "$(logged 'double click -> maximized')" -gt "$mx0" ] && ok "(A) free title space still drags the window and a double click there still maximizes" || bad "(A) free space" "$(grep 'title bar' $W/gui.log | tail -3)"
stop

CC=200 RR=12
start --cols 200 --rows 12 --restore-tabs false --start-folder launch --decorations native
key ctrl+shift+backslash; key ctrl+shift+t; name delta; key ctrl+shift+t; name echo
T1=$(sid 1); T2=$(sid 2); T3=$(sid 3)
LC=$(( (CC - 1) / 2 )); RX=$(( LC + 1 ))
[ -n "$T3" ] && ok "(B) two panes; the right one has delta and echo, its tab row from column $RX" || bad "(B) panes" "sessions '$T1' '$T2' '$T3'"
key ctrl+shift+Left
shot panes
drag $(( RX + W1 - 1 )) 5
[ "$(grip_base 2)" = "$W1" ] && [ "$(logged "tab width: tab 2 manual $(( W1 + 5 )) (mouse)")" = 1 ] && ok "(B) the right pane's row: delta's edge dragged 5 cells, manual $(( W1 + 5 ))" || bad "(B) pane drag" "$(grep 'tab width:' $W/gui.log | tail -3)"
typ L1; scr "$T1" | grep -q L1 && ! scr "$T3" | grep -q L1 && ok "(B) the focus stayed in the left pane" || bad "(B) focus" "$(scr "$T3" | tail -2)"
at $(( RX + W1 + 5 - 1 )); xdotool click --repeat 2 --delay 120 1; sleep 0.8
[ "$(logged 'tab width: tab 2 automatic (double click)')" = 1 ] && ok "(B) a double click on delta's edge: automatic again" || bad "(B) double" "$(grep 'tab width:' $W/gui.log | tail -3)"
press_at $(( RX + 3 ))
typ R2; scr "$T2" | grep -q R2 && ok "(B) a press on delta's body selects it and focuses the right pane" || bad "(B) select" "$(scr "$T2" | tail -2)"
key ctrl+shift+Left; key ctrl+shift+t; name foxtrot
T4=$(sid 4)
[ -n "$T4" ] && ok "(C) the left pane has two tabs too, so both panes' rows share the first line" || bad "(C) left tabs" "sessions '$T4'"
shot panes-both
g0=$(logged 'tab width: grip')
drag $(( RX + W1 - 1 )) 3
[ "$(logged 'tab width: grip')" -gt "$g0" ] && [ "$(grep -cE "tab width: tab [0-9]+ manual $(( W1 + 3 )) \(mouse\)" $W/gui.log)" = 1 ] && ok "(C) the right pane's grip still works beside the left pane's row: delta manual $(( W1 + 3 ))" || bad "(C) right grip" "$(grep 'tab width:' $W/gui.log | tail -3)"
typ F1; scr "$T4" | grep -q F1 && ok "(C) the focus stayed in the left pane" || bad "(C) focus" "$(scr "$T4" | tail -2)"
stop
grep -E 'tab width:' $W/gui.log | grep -qiE 'alpha|bravo|charlie|delta|echo' && bad "log" "a tab name in a tab width line" || ok "no tab name in the tab width lines"
echo "TOTAL tabwidth.sh: $P passed, $F failed"
[ $F = 0 ]
