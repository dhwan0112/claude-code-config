#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/windowsrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/claude $W/state $W/cfg $W/work $W/work2
chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log CLAUDE_CONFIG_DIR=$W/claude HOME=$W/home
export PATH=$W/bin:$PATH SHELL=/bin/sh ENV='' PS1='$ '
for _uv in $(env | grep -oE '^(CLAUDE_CODE_[A-Z_]*|CLAUDECODE|CLAUDE_[A-Z_]*SESSION[A-Z_]*)='); do unset "${_uv%=}" 2>/dev/null; done; unset _uv
unset HAETTY_WINDOW HAETTY_ATTACH HAETTY_DUMP_FRAME
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
R=$W/work R2=$W/work2 T=$W/state/tabs
LASTF=$T/last.tsv WTSV=$T/last/windows.tsv W1F=$T/last/w1.tsv W2F=$T/last/w2.tsv
BINR=$(readlink -f "$BIN")
TP=$W/bin/tabprog
printf '#!/bin/sh\necho "$*" >> %s/claude.log\nexec sleep 100000\n' $W > $W/bin/claude
printf '#!/bin/sh\nexec sleep 100000\n' > $TP
chmod +x $W/bin/claude $TP
printf 'sidebar = hide\nobserve-new-tabs = true\nstart-folder = launch\nprofile.pa.command = %s one\nprofile.pb.command = %s two\nprofile.pc.command = %s three\n' $TP $TP $TP > $W/cfg/config
GENV=()
read -r -d '' WMPY <<'EOF'
import ctypes
import ctypes.util
import sys

x = ctypes.cdll.LoadLibrary(ctypes.util.find_library("X11") or "libX11.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XOpenDisplay.argtypes = [ctypes.c_char_p]
x.XDefaultRootWindow.restype = ctypes.c_ulong
x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x.XInternAtom.restype = ctypes.c_ulong
x.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
x.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p]
x.XFlush.argtypes = [ctypes.c_void_p]
x.XCloseDisplay.argtypes = [ctypes.c_void_p]


class ClientMessage(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("send_event", ctypes.c_int),
                ("display", ctypes.c_void_p), ("window", ctypes.c_ulong), ("message_type", ctypes.c_ulong),
                ("format", ctypes.c_int), ("l", ctypes.c_long * 5)]


class Event(ctypes.Union):
    _fields_ = [("type", ctypes.c_int), ("client", ClientMessage), ("pad", ctypes.c_long * 24)]


d = x.XOpenDisplay(None)
if not d:
    sys.exit("wm: no display")
what, win = sys.argv[1], int(sys.argv[2])
atom = lambda n: x.XInternAtom(d, n.encode(), 0)
ev = Event()
m = ev.client
m.type, m.send_event, m.display, m.window, m.format = 33, 1, d, win, 32
if what == "close":
    m.message_type = atom("WM_PROTOCOLS")
    m.l[0], m.l[1] = atom("WM_DELETE_WINDOW"), 0
    to, mask = win, 0
else:
    m.message_type = atom("_NET_WM_STATE")
    m.l[0], m.l[1], m.l[2], m.l[3] = 1, atom("_NET_WM_STATE_MAXIMIZED_VERT"), atom("_NET_WM_STATE_MAXIMIZED_HORZ"), 1
    to, mask = x.XDefaultRootWindow(d), (1 << 19) | (1 << 20)
sent = x.XSendEvent(d, to, 0, mask, ctypes.byref(ev))
x.XFlush(d)
x.XCloseDisplay(d)
sys.exit(0 if sent else 1)
EOF

J() { HAETTY_LOG=warn $BIN status --json 2> /dev/null; }
jq_() { J | python3 -Ic "import json,sys; s=json.load(sys.stdin)['sessions']; $1" 2> /dev/null; }
sid() { jq_ "s=sorted(s, key=lambda x: x['created_ms']); print(s[$1-1]['id'] if len(s) >= $1 else '')"; }
field() { jq_ "m=[x for x in s if x['id']=='$1']; print(m[0]['$2'] if m else '')"; }
grid() { echo "$(field "$1" cols)x$(field "$1" rows)"; }
nrun() { jq_ "print(sum(1 for x in s if x['state']=='running'))"; }
nrun_is() { [ "$(nrun)" = "$1" ]; }
running_ids() { jq_ "print(' '.join(sorted(x['id'] for x in s if x['state']=='running')))"; }
allone() { [ "$(jq_ "r=[x for x in s if x['state']=='running']; print(bool(r) and all(x['attached']==1 for x in r))")" = True ]; }
attached_is() { [ "$(field "$1" attached)" = "$2" ]; }
not_running() { [ "$(field "$1" state)" != running ]; }
dpid() { J | sed -n 's/.*"daemon_pid":\([0-9][0-9]*\).*/\1/p'; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
pal() { key ctrl+shift+p; xdotool type --delay 30 "$1"; sleep 0.3; key Return; }
waitfor() { local n=$(( $1 * 5 )); shift; until "$@"; do n=$((n - 1)); [ $n -gt 0 ] || return 1; sleep 0.2; done; }

body() { grep -v '^#' "$1" 2> /dev/null | grep .; }
tabs_of() { body "$1" | wc -l; }
tabs_are() { [ "$(tabs_of "$1")" = "$2" ]; }
rows4() { body "$1" | cut -f1-4 | sort; }
sess_of() { body "$1" | cut -f13 | grep . | sort | tr '\n' ' '; }
rowf() { awk -F'\t' -v id="$1" -v c="$2" '!/^#/ && $1 == id { print $c; exit }' "${3:-$WTSV}" 2> /dev/null; }
row_is() { [ "$(rowf "$1" "$2")" = "$3" ]; }
ids() { awk -F'\t' '!/^#/ && NF { printf "%s ", $1 }' "$WTSV" 2> /dev/null; }
winline() { grep -m1 '^#windows ' "$1" 2> /dev/null; }
pmd() { md5sum < "$T/previous.tsv" 2> /dev/null || echo absent; }
closed_in() { awk -F'\t' -v d="$1" '!/^#/ && $2 == d' "$T/closed.tsv" 2> /dev/null | wc -l; }

st() { sed 's/.*) //' "/proc/$1/stat" 2> /dev/null | cut -d' ' -f1; }
gone() { [ ! -e "/proc/$1" ] || [ "$(st "$1")" = Z ]; }
guipid() {
  [ -n "$1" ] && [ "$1" != 0 ] && [ "$(readlink -f "/proc/$1/exe" 2> /dev/null)" = "$BINR" ] && ! gone "$1" \
    && [ "$(tr '\0' '\n' < "/proc/$1/cmdline" 2> /dev/null | sed -n 2p)" != daemon ]
}
gpids() {
  local w p
  for w in $({ xdotool search --onlyvisible --name . ; xdotool search --onlyvisible --class . ; } 2> /dev/null | sort -u); do
    p=$(xdotool getwindowpid "$w" 2> /dev/null) && guipid "$p" && echo "$p"
  done | sort -un
}
ngui() { gpids | grep -c .; }
ngui_is() { [ "$(ngui)" = "$1" ]; }
tsvpids() { awk -F'\t' '!/^#/ && NF { print $2 }' "$WTSV" 2> /dev/null; }
allgui() { { gpids; for _p in $(tsvpids); do guipid "$_p" && echo "$_p"; done; } | sort -un; }
inlist() { case " $2 " in *" $1 "*) return 0 ;; esac; return 1; }
newpid() { local p; for p in $(gpids); do inlist "$p" "$*" || { echo "$p"; return 0; }; done; }
winof() { xdotool search --onlyvisible --pid "$1" 2> /dev/null | head -1; }
geom() { eval "$(xdotool getwindowgeometry --shell "$1")"; }
focus() {
  local i
  for i in 1 2 3 4 5 6 7 8 9 10; do
    timeout 3 xdotool windowfocus --sync "$1" 2> /dev/null
    [ "$(xdotool getwindowfocus 2> /dev/null)" = "$1" ] && return 0
    sleep 0.3
  done
  return 1
}
reap() {
  local p
  for p in "$@"; do
    waitfor 20 gone "$p" || { guipid "$p" && kill -KILL "$p" 2> /dev/null; waitfor 5 gone "$p"; }
    [ -e "/proc/$p" ] || haetty_reap 1 "$p" 2> /dev/null
  done
}
wm() { python3 -Ic "$WMPY" "$1" "$2"; }
closewin() { local w; w=$(winof "$1"); [ -n "$w" ] && wm close "$w"; waitfor 15 gone "$1"; }
start_gui() {
  setsid env "${GENV[@]}" "$BIN" "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GENV=()
  GW=$(timeout 15 xdotool search --sync --onlyvisible --pid $GP 2> /dev/null | head -1); sleep 2
  [ -n "$GW" ] && focus "$GW"
}
stop_guis() { local l; l=$(allgui); [ -n "$l" ] || return 0; kill $l 2> /dev/null; reap $l; }
stop_daemon() { local d; d=$(dpid); [ -n "$d" ] || return 0; haetty_stop_daemon "$BIN"; waitfor 15 gone "$d"; }
teardown() { stop_guis; stop_daemon; sleep 0.5; }
rss() { awk '/^VmRSS:/ { printf "%.1f", $2 / 1024 }' "/proc/$1/status" 2> /dev/null; }
pss() { awk '/^Pss:/ { printf "%.1f", $2 / 1024 }' "/proc/$1/smaps_rollup" 2> /dev/null; }

COLS12="name, folder, program, args (U+001F-separated), Claude Code session id, active, custom name, claude's arguments (U+001F-separated), host, remote session, tailnet address"
hdr() { printf '# haetty tabs "%s": %s tab(s). Columns: %s, pane (0 or 1)' "$1" "$2" "$COLS12"; }
whdr() { printf '# haetty tabs "last/%s": %s tab(s). Columns: %s, pane (0 to 3), session' "$1" "$2" "$COLS12"; }
rhdr() { printf '# haetty windows "last": %s window(s). Columns: id, process id, x, y (outer position from the monitor'"'"'s top-left, physical px; empty = unknown), columns, rows, width, height (inner size, physical px), monitor, scale, maximized, closed (ms since 1970; 0 = not closed), ended (1 = ended without the person closing it)' "$1"; }
fixture_one() {
  rm -rf "$T"; mkdir -p "$T/last"
  printf '%s\n#windows w1\nsh\t%s\t/bin/sh\t\t\t1\t0\t\t\t\t\t0\n' "$(hdr last 1)" "$R" > "$LASTF"
  printf '%s\nsh\t%s\t/bin/sh\t\t\t1\t0\t\t\t\t\t0\t\n' "$(whdr w1 1)" "$R" > "$W1F"
  printf '%s\n%s\n' "$(rhdr 1)" "$1" > "$WTSV"
}
pids_are() { row_is w1 2 "$1" && row_is w2 2 "$2"; }
rows_live() {
  local a p1 p2
  a=$(gpids | tr '\n' ' '); p1=$(rowf w1 2); p2=$(rowf w2 2)
  [ -n "$p1" ] && [ -n "$p2" ] && [ "$p1" != "$p2" ] && inlist "$p1" "$a" && inlist "$p2" "$a"
}
same_sess() { [ "$(sess_of "$W1F")" = "$1" ] && [ "$(sess_of "$W2F")" = "$2" ]; }
mirror_is_w1() { [ "$(winline "$LASTF")" = "#windows w1,w2" ] && [ "$(body "$LASTF" | cut -f1-12)" = "$(body "$W1F" | cut -f1-12)" ]; }
xprop_max() { xprop -id "$1" _NET_WM_STATE 2> /dev/null | grep -q _NET_WM_STATE_MAXIMIZED_VERT && xprop -id "$1" _NET_WM_STATE 2> /dev/null | grep -q _NET_WM_STATE_MAXIMIZED_HORZ; }

cd $R || exit 2
read -r DW DH < <(xdotool getdisplaygeometry)
echo "INFO display ${DW}x$DH; xdotool $(xdotool version 2> /dev/null | awk '{print $NF}'); xrandr outputs: $(xrandr 2> /dev/null | awk '$2 == "connected" { printf "%s ", $1 }')"

start_gui
G1=$GP W1=$GW
key ctrl+shift+1; key ctrl+shift+2
waitfor 10 tabs_are "$W1F" 3
[ -n "$W1" ] && tabs_are "$W1F" 3 && nrun_is 3 && ok "(1) setup: window w1 with 3 tabs, saved in last/w1.tsv" || bad "(1) setup" "window '$W1', $(tabs_of "$W1F") rows in w1.tsv, $(nrun) sessions"
MOVED=$(body "$W1F" | awk -F'\t' '$6 == 1' | cut -f1-4)
MS=$(body "$W1F" | awk -F'\t' '$6 == 1 { print $13 }')
[ -n "$MS" ] || MS=$(sid 3)
g0=$(grid "$MS")
pal "move tab to new window"
waitfor 15 ngui_is 2
G2=$(newpid "$G1"); W2=$(winof "$G2")
[ -n "$G2" ] && [ -n "$W2" ] && [ "$G2" != "$G1" ] && ok "(1) Move tab to new window: a second window (pid $G2, the first $G1)" || bad "(1) move" "$(ngui) windows: $(gpids | tr '\n' ' ')"
waitfor 10 tabs_are "$W2F" 1; waitfor 10 tabs_are "$W1F" 2
tabs_are "$W1F" 2 && tabs_are "$W2F" 1 && [ -n "$MOVED" ] && [ "$(rows4 "$W2F")" = "$MOVED" ] && ok "(1) last/w1.tsv 2 rows, last/w2.tsv 1 row: the moved tab (name, folder, program, args as in w1.tsv before)" || bad "(1) tab files" "w1 $(tabs_of "$W1F"), w2 $(tabs_of "$W2F"): '$(rows4 "$W2F")' vs '$MOVED'"
waitfor 10 pids_are "$G1" "$G2"
[ "$(ids)" = "w1 w2 " ] && pids_are "$G1" "$G2" && ok "(1) windows.tsv: rows w1, w2 with the two live pids" || bad "(1) windows.tsv" "ids '$(ids)', pids $(rowf w1 2)/$(rowf w2 2) vs $G1/$G2"
waitfor 10 mirror_is_w1
mirror_is_w1 && ok "(1) last.tsv: #windows w1,w2 and only w1's rows" || bad "(1) mirror" "$(winline "$LASTF"); $(tabs_of "$LASTF") rows"
sleep 1
[ "$(grid "$MS")" = "$g0" ] && ok "(1) the moved session keeps its grid ($g0)" || bad "(1) moved grid" "$g0 -> $(grid "$MS")"
[ "$(sess_of "$W2F")" = "$MS " ] && ok "(1) w2.tsv's session column names the moved session" || bad "(1) w2 session" "'$(sess_of "$W2F")' vs $MS"
focus "$W2"; key ctrl+shift+3
waitfor 10 tabs_are "$W2F" 2
tabs_are "$W2F" 2 && tabs_are "$W1F" 2 && ok "(1) a new tab in w2: w2.tsv 2 rows, w1.tsv still 2" || bad "(1) w2 tab" "w1 $(tabs_of "$W1F"), w2 $(tabs_of "$W2F")"

waitfor 10 eval '[ "$(body "$W2F" | cut -f13 | grep -c .)" = 2 ]'
B1=$(sess_of "$W1F") B2=$(sess_of "$W2F") N0=$(nrun) R1=$(rows4 "$W1F") R2W=$(rows4 "$W2F")
echo "INFO before the kill: w1 sessions $B1; w2 sessions $B2; $N0 sessions"
kill "$G1" "$G2" 2> /dev/null; reap "$G1" "$G2"
start_gui
waitfor 20 ngui_is 2
waitfor 10 rows_live
ngui_is 2 && [ "$(ids)" = "w1 w2 " ] && rows_live && ok "(1a) GUIs killed, daemon alive, one start: two windows, windows.tsv w1, w2 with their pids" || bad "(1a) restore" "$(ngui) windows ($(gpids | tr '\n' ' ')), ids '$(ids)', pids $(rowf w1 2)/$(rowf w2 2)"
waitfor 15 same_sess "$B1" "$B2"
same_sess "$B1" "$B2" && ok "(1a) each window's session column holds the same sessions as before" || bad "(1a) sessions" "w1 '$(sess_of "$W1F")' w2 '$(sess_of "$W2F")'"
nrun_is "$N0" && allone && ok "(1a) $N0 sessions, none reopened, each attached once" || bad "(1a) attach" "$(nrun) sessions, attached: $(jq_ "print([x['attached'] for x in s])")"

L=$(allgui); kill $L 2> /dev/null; reap $L; stop_daemon
start_gui
waitfor 20 ngui_is 2
waitfor 15 eval 'tabs_are "$W1F" 2 && tabs_are "$W2F" 2 && nrun_is 4'
ngui_is 2 && [ "$(rows4 "$W1F")" = "$R1" ] && [ "$(rows4 "$W2F")" = "$R2W" ] && ok "(1b) GUIs and daemon stopped, one start: two windows, w1.tsv and w2.tsv rows as before" || bad "(1b) restore" "$(ngui) windows; w1 '$(rows4 "$W1F" | tr '\n' '|')' w2 '$(rows4 "$W2F" | tr '\n' '|')'"
waitfor 10 eval '[ "$(body "$W1F" | cut -f13 | grep -c .)" = 2 ] && [ "$(body "$W2F" | cut -f13 | grep -c .)" = 2 ]'
both=$(printf '%s%s' "$(sess_of "$W1F")" "$(sess_of "$W2F")" | tr ' ' '\n' | grep . | sort | tr '\n' ' ')
nrun_is 4 && [ "$both" = "$(running_ids) " ] && allone && ok "(1b) sessions = rows: 4 sessions, each reopened once and attached once" || bad "(1b) sessions" "$(nrun) running; rows '$both' vs '$(running_ids)'"
[ "$(winline "$T/previous.tsv")" = "#windows w1,w2" ] && ok "(1b) previous.tsv has #windows w1,w2" || bad "(1b) previous" "'$(winline "$T/previous.tsv")'"
teardown; rm -rf "$T"

start_gui
G1=$GP W1=$GW
key ctrl+shift+1
waitfor 10 nrun_is 2
S1=$(sid 1) S2=$(sid 2)
GENV=("HAETTY_ATTACH=$S1"); start_gui gui
G2=$GP W2=$GW
waitfor 10 row_is w2 2 "$G2"
[ -n "$W2" ] && row_is w2 2 "$G2" && attached_is "$S1" 2 && ok "(2) a window started with HAETTY_ATTACH=S1 joins as w2 and shows S1 (attached 2)" || bad "(2) join" "window '$W2', w2 pid '$(rowf w2 2)' vs $G2, S1 attached $(field "$S1" attached)"
focus "$W2"; key ctrl+shift+2
waitfor 10 nrun_is 3
S3=$(sid 3)
[ -n "$S3" ] && ok "(2) a new tab in w2 (S3)" || bad "(2) S3" "$(nrun) sessions"
closewin "$G2"
waitfor 10 attached_is "$S1" 1
gone "$G2" && [ "$(field "$S1" state)" = running ] && attached_is "$S1" 1 && ok "(2) w2 closed (WM_DELETE_WINDOW): S1 keeps running, attached 1" || bad "(2) shared" "w2 gone: $(gone "$G2" && echo yes || echo no); S1 $(field "$S1" state) attached $(field "$S1" attached)"
waitfor 10 not_running "$S3"
not_running "$S3" && ok "(2) S3, shown only in w2, was closed" || bad "(2) S3 kept" "$(field "$S3" state)"
! gone "$G1" && ngui_is 1 && ok "(2) w1 still runs" || bad "(2) w1" "$(ngui) windows"
c2=$(rowf w2 12)
[ -n "$c2" ] && [ "$c2" != 0 ] && ok "(2) windows.tsv: w2 closed ($c2)" || bad "(2) closed column" "'$c2'"
R1=$(body "$W1F" | cut -f1-4)
closewin "$G1"
waitfor 10 eval 'not_running "$S1" && not_running "$S2"'
not_running "$S1" && not_running "$S2" && ok "(2) the last window's close ends S1 and S2 (today's close)" || bad "(2) last close" "S1 $(field "$S1" state), S2 $(field "$S2" state)"
[ "$(body "$LASTF" | cut -f1-4)" = "$R1" ] && tabs_are "$LASTF" 2 && ok "(2) last.tsv still lists w1's 2 tabs" || bad "(2) set kept" "$(tabs_of "$LASTF") rows: $(body "$LASTF" | cut -f1-4 | tr '\n' '|')"
teardown; rm -rf "$T"

start_gui
G1=$GP
key ctrl+shift+1
waitfor 10 nrun_is 2
S1=$(sid 1)
GENV=("HAETTY_ATTACH=$S1"); start_gui gui
G2=$GP W2=$GW
waitfor 10 attached_is "$S1" 2
focus "$W2"; key ctrl+shift+2
waitfor 10 nrun_is 3
S3=$(sid 3) A1=$(field "$S1" attached)
focus "$W2"; key alt+1; key ctrl+shift+w
waitfor 10 attached_is "$S1" 1
[ -n "$S3" ] && [ "$A1" = 2 ] && [ "$(field "$S1" state)" = running ] && attached_is "$S1" 1 && ! gone "$G1" && ! gone "$G2" && [ "$(field "$S3" state)" = running ] && ok "(2b) one Ctrl+Shift+W on S1's tab in w2: S1 keeps running in w1 (attached 2 -> 1), w2 stays with S3" || bad "(2b) shared tab" "S1 $(field "$S1" state) attached $A1 -> $(field "$S1" attached); S3 $(field "$S3" state)"
tabs_are "$T/closed.tsv" 0 && ok "(2b) the detached tab is not in the closed tabs" || bad "(2b) closed.tsv" "$(tabs_of "$T/closed.tsv") rows"
focus "$W2"; key ctrl+shift+w; sleep 4
[ "$(field "$S3" state)" = running ] && ! gone "$G2" && ok "(2b) S3, shown only in w2: one Ctrl+Shift+W still only asks" || bad "(2b) asks" "S3 $(field "$S3" state)"
focus "$W2"; key ctrl+shift+w; key ctrl+shift+w
waitfor 10 gone "$G2"; waitfor 10 not_running "$S3"
gone "$G2" && not_running "$S3" && [ "$(field "$S1" state)" = running ] && ok "(2b) a second press ends S3 and closes w2; S1 still runs" || bad "(2b) ends" "S3 $(field "$S3" state), S1 $(field "$S1" state)"
teardown

fixture_one "$(printf 'w1\t0\t3000\t2500\t0\t0\t800\t600\tHDMI-9\t1\t0\t0\t0')"
start_gui
G1=$GP
geom "$GW"
echo "INFO (3) window at $X,$Y size ${WIDTH}x$HEIGHT"
[ -n "$GW" ] && [ "$X" -ge 0 ] && [ "$Y" -ge 0 ] && [ $(( X + WIDTH )) -le "$DW" ] && [ $(( Y + HEIGHT )) -le "$DH" ] && ok "(3) saved on missing monitor HDMI-9 at 3000,2500: the window is inside the ${DW}x$DH screen" || bad "(3) placement" "$X,$Y ${WIDTH}x$HEIGHT"
closewin "$G1"
MON=$(rowf w1 9); XR=$(xrandr 2> /dev/null | awk '$2 == "connected" { print $1; exit }')
echo "INFO (3) the row names monitor '$MON' (xrandr: '$XR')"
[ -n "$MON" ] && [ "$MON" != HDMI-9 ] && { [ -z "$XR" ] || [ "$MON" = "$XR" ]; } && ok "(3) after the save its row names the Xvfb monitor" || bad "(3) monitor" "'$MON' (xrandr '$XR')"

start_gui
G1=$GP
xdotool windowmove "$GW" 310 220; xdotool windowsize "$GW" 900 600
waitfor 5 eval 'row_is w1 3 310 && row_is w1 4 220'
sleep 1.5
geom "$GW"
[ "$(rowf w1 3),$(rowf w1 4)" = "310,220" ] && ok "(4) moved to 310,220: windows.tsv x, y = 310, 220" || bad "(4) position" "row $(rowf w1 3),$(rowf w1 4)"
SW=$(rowf w1 7) SH=$(rowf w1 8)
if [ "${SW}x$SH" = 900x600 ]; then
  ok "(4) sized to 900x600: windows.tsv width, height = 900, 600"
elif [ "${SW}x$SH" = "${WIDTH}x$HEIGHT" ] && [ "$SW" != 0 ]; then
  ok "(4) sized to 900x600: windows.tsv has the window's own size ${SW}x$SH (the grid's pixel size)"
else
  bad "(4) size" "row ${SW}x$SH, window ${WIDTH}x$HEIGHT"
fi
closewin "$G1"
start_gui
G1=$GP
geom "$GW"
echo "INFO (4) after the restart: $X,$Y ${WIDTH}x$HEIGHT"
[ "$X,$Y" = "310,220" ] && ok "(4) restarted (no --cols/--rows): position 310,220 again" || bad "(4) restored position" "$X,$Y"
[ "${WIDTH}x$HEIGHT" = "${SW}x$SH" ] && ok "(4) restarted: the same size ${SW}x$SH" || bad "(4) restored size" "${WIDTH}x$HEIGHT vs ${SW}x$SH"
teardown; rm -rf "$T"

start_gui
G1=$GP W1=$GW
key ctrl+shift+1; key ctrl+shift+2
waitfor 10 nrun_is 3
sleep 3
m1=$(rss "$G1") p1=$(pss "$G1")
pal "move tab to new window"
waitfor 15 ngui_is 2
G2=$(newpid "$G1")
sleep 3
m2=$(rss "$G2") p2=$(pss "$G2")
focus "$W1"; pal "move tab to new window"
waitfor 15 ngui_is 3
G3=$(newpid "$G1" "$G2")
sleep 3
m3=$(rss "$G3") p3=$(pss "$G3")
echo "INFO memory: first window RSS $m1 MiB PSS $p1 MiB; window 2 RSS $m2 PSS $p2; window 3 RSS $m3 PSS $p3"
[ -n "$m1" ] && [ -n "$p1" ] && [ -n "$m2" ] && [ -n "$p2" ] && [ -n "$m3" ] && [ -n "$p3" ] && ok "(5) RSS and PSS read for each of the three window processes" || bad "(5) memory" "pids $G1 $G2 $G3"
waitfor 10 row_is w3 2 "$G3"
row_is w3 2 "$G3" && ok "(5) the third window takes the id w3" || bad "(5) w3" "ids '$(ids)'"
teardown; rm -rf "$T"

fixture_one "$(printf 'w1\t0\t\t\t100\t30\t3000\t2000\t\t2\t0\t0\t0')"
start_gui
waitfor 10 nrun_is 1
S1=$(sid 1)
geom "$GW"
[ "$(grid "$S1")" = 100x30 ] && ok "(6) saved at scale 2, restored at scale 1: the grid in cells (100x30)" || bad "(6) cells" "$(grid "$S1")"
[ -n "$GW" ] && [ "$WIDTH" -lt 3000 ] && ok "(6) the window is not 3000 px wide (${WIDTH}x$HEIGHT)" || bad "(6) pixels" "${WIDTH}x$HEIGHT"
teardown; rm -rf "$T"

LAYOUT='cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1'
mkdir -p "$T"
printf '%s\n#layout %s\nleft\t%s\t%s\tleft\t\t0\t0\t\t\t\t\t0\nright\t%s\t%s\tright\t\t1\t0\t\t\t\t\t1\n' "$(hdr last 2)" "$LAYOUT" "$R" "$TP" "$R" "$TP" > "$LASTF"
OLD=$(body "$LASTF" | cut -f2-4,12)
start_gui --cols 200 --rows 30
G1=$GP W1=$GW
waitfor 10 nrun_is 2
read -r c0 c1 < <(jq_ "print(' '.join(str(c) for c in sorted(x['cols'] for x in s if x['state']=='running')))")
echo "INFO (7) the two sessions: ${c0:-?} and ${c1:-?} columns"
nrun_is 2 && ngui_is 1 && [ -n "$c1" ] && [ "$c0" -ge 60 ] && [ $(( c1 - c0 )) -le 1 ] && ok "(7) an old last.tsv (MV1, #layout, panes 0 and 1): one window, its split restored (two sessions at the panes' widths $c0 and $c1)" || bad "(7) split" "$(nrun) sessions, $(ngui) windows, cols '$c0' '$c1'"
waitfor 10 tabs_are "$W1F" 2
[ "$(body "$W1F" | cut -f2-4,12)" = "$OLD" ] && grep -qxF "#layout $LAYOUT" "$W1F" && ok "(7) last/w1.tsv: the same rows and the layout" || bad "(7) w1.tsv" "$(body "$W1F" | cut -f2-4,12 | tr '\n' '|') $(grep '^#layout' "$W1F")"
[ "$(winline "$LASTF")" = "#windows w1" ] && grep -qxF "#layout $LAYOUT" "$LASTF" && ok "(7) last.tsv: #windows w1 and the #layout line" || bad "(7) mirror" "$(winline "$LASTF"); $(grep '^#layout' "$LASTF")"

PM0=$(pmd); B=$(sess_of "$W1F")
cd $R2 || exit 2
start_gui
cd $R || exit 2
G2=$GP W2=$GW
waitfor 10 row_is w2 2 "$G2"
waitfor 10 tabs_are "$W2F" 1
ngui_is 2 && row_is w2 2 "$G2" && tabs_are "$W2F" 1 && [ "$(body "$W2F" | cut -f2)" = "$R2" ] && ok "(8) haetty started while w1 runs: a second window w2 with one fresh tab" || bad "(8) join" "$(ngui) windows, w2 pid '$(rowf w2 2)' vs $G2, w2.tsv: $(body "$W2F" | cut -f1-3 | tr '\n' '|')"
[ "$(pmd)" = "$PM0" ] && ok "(8) previous.tsv unchanged (no rotation)" || bad "(8) rotation" "previous.tsv changed"
a=1; for s in $B; do attached_is "$s" 1 || a=0; done
[ -n "$B" ] && [ $a = 1 ] && nrun_is 3 && ok "(8) every w1 session still attached once; 3 sessions" || bad "(8) attach" "w1 '$B': $(for s in $B; do field "$s" attached; done | tr '\n' ' '); $(nrun) sessions"

wm close "$W2"; wm close "$W1"
waitfor 15 gone "$G2"; waitfor 15 gone "$G1"
echo "INFO (9) closed: w1 at $(rowf w1 12), w2 at $(rowf w2 12)"
start_gui
waitfor 20 ngui_is 2
waitfor 10 rows_live
ngui_is 2 && [ "$(ids)" = "w1 w2 " ] && rows_live && ok "(9) two windows closed within 1 s: both reopened" || bad "(9) together" "$(ngui) windows, ids '$(ids)'"
G1=$(rowf w1 2) G2=$(rowf w2 2)
closewin "$G2"; sleep 6; closewin "$G1"
cc0=$(closed_in "$R2")
start_gui
sleep 5
ngui_is 1 && [ "$(winline "$LASTF")" = "#windows w1" ] && ok "(9) w2 closed, w1 closed 6 s later: only w1 reopened" || bad "(9) alone" "$(ngui) windows, $(winline "$LASTF")"
[ "$(closed_in "$R2")" -gt "$cc0" ] && ok "(9) w2's tab is in closed.tsv (Reopen a closed tab)" || bad "(9) closed.tsv" "$cc0 -> $(closed_in "$R2") rows in $R2"

G1=$GP W1=$GW
python3 -I "$E2E/fake-wm.py" > $W/wm.log 2>&1 & WMP=$!
if waitfor 3 grep -q listening $W/wm.log && [ -n "$W1" ]; then
  wm max "$W1"
  waitfor 3 xprop_max "$W1"
  if xprop_max "$W1"; then
    closewin "$G1"
    row_is w1 11 1 && ok "(10) maximized (fake-wm.py) and closed: windows.tsv maximized = 1" || bad "(10) saved" "maximized '$(rowf w1 11)'"
    start_gui
    waitfor 5 xprop_max "$GW"
    xprop_max "$GW" && ok "(10) restarted: the window is maximized again (_NET_WM_STATE)" || bad "(10) restored" "$(xprop -id "$GW" _NET_WM_STATE 2>&1)"
  else
    echo "INFO (10) skipped: fake-wm.py did not set _NET_WM_STATE ($(tail -1 $W/wm.log))"
  fi
else
  echo "INFO (10) skipped: fake-wm.py did not start ($(tail -1 $W/wm.log 2> /dev/null))"
fi
kill $WMP 2> /dev/null; haetty_reap 10 $WMP

teardown
echo "TOTAL windows.sh: $P passed, $F failed"
[ $F = 0 ]
