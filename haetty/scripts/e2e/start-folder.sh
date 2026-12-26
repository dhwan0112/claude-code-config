#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/startfolder; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/launch $W/other $W/third $W/state $W/cfg; chmod 700 $W/rt $W/xrt
W=$(cd $W && pwd -P)
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
printf '#!/bin/sh\npwd -P >> %s/pwd.log\n[ -f %s/osc7 ] && printf "\\033]7;file://localhost%%s\\007\\033]2;fsh %%s\\007" "$(cat %s/osc7)" "$$"\nexec sleep 600\n' $W $W $W > $W/bin/fsh
chmod +x $W/bin/fsh
export SHELL=$W/bin/fsh
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
lines() { [ -f $W/pwd.log ] && wc -l < $W/pwd.log || echo 0; }
upto() { local i; for i in $(seq 50); do [ "$(lines)" -ge "$1" ] && return 0; sleep 0.1; done; return 1; }
nth() { sed -n "${1}p" $W/pwd.log 2>/dev/null | sed "s|^$W/||"; }
saved() { grep -v '^#' $W/state/tabs/last.tsv 2>/dev/null | cut -f2 | sed "s|^$W/||" | paste -sd'|'; }
begin() {
  rm -f $W/pwd.log
  cd $W/launch || exit 2
  setsid $BIN --cols 100 --rows 24 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
  upto 1
}
newtab() { key ctrl+shift+t; upto "$1"; sleep 0.3; }
finish() { kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"; cd $W || exit 2; }
child() {
  local i p
  for i in $(seq 50); do
    for p in $(pgrep -P $GP); do
      tr '\0' ' ' < /proc/$p/cmdline 2>/dev/null | grep -q ' gui $' && { echo $p; return 0; }
    done
    sleep 0.2
  done
  return 1
}
newwin() {
  NL=$(wc -l < $W/gui.log)
  key ctrl+shift+Return; upto "$1"; sleep 0.3
  CP=$(child) && timeout 10 xdotool search --sync --onlyvisible --pid $CP > /dev/null
}
attached() { tail -n +$((NL + 1)) $W/gui.log | grep -c "reattaching session"; }

: > $W/cfg/config
echo $W/other > $W/osc7
begin --restore-tabs false
[ "$(nth 1)" = home ] && ok "default: a window's first tab opens in the home folder, not the launch folder" || bad "first tab" "$(nth 1)"
newtab 2
[ "$(nth 2)" = other ] && ok "default: a new tab opens in the active tab's folder (its OSC 7)" || bad "new tab follows" "$(nth 2)"
finish

printf 'new-tab-folder = home\n' > $W/cfg/config
begin --restore-tabs false
newtab 2
[ "$(nth 1)|$(nth 2)" = "home|home" ] && ok "new-tab-folder = home: a new tab opens at home though the active tab is elsewhere" || bad "new tab at home" "$(nth 1)|$(nth 2)"
finish

: > $W/cfg/config
rm -f $W/state/tabs/last.tsv
begin
sleep 1
CP=
if newwin 2; then
  [ "$(nth 2)" = other ] && [ "$(attached)" -ge 1 ] && ok "Ctrl+Shift+Enter: a second window (pid $CP) shows a new session in the active tab's folder" || bad "new window" "folder $(nth 2), attached $(attached)"
  sleep 1
  [ "$(saved)" = other ] && ok "the new window writes nothing to the tab set; the first window's set keeps its one tab" || bad "new window tab set" "$(saved)"
else
  bad "new window" "no second window (child '$CP', folder '$(nth 2)')"
fi
[ -n "$CP" ] && kill $CP 2>/dev/null
finish
[ -n "$CP" ] && haetty_reap 10 $CP
[ "$(saved)" = other ] && ok "after both windows closed the tab set is still the first window's" || bad "tab set after close" "$(saved)"

: > $W/cfg/config
begin --restore-tabs false
sleep 1
key ctrl+shift+backslash
CP=
if newwin 2; then
  kill $CP 2>/dev/null
  xdotool windowfocus --sync $GW; sleep 0.3
  newtab 3
  [ "$(nth 1)|$(nth 2)|$(nth 3)" = "home|other|other" ] && ok "from an empty pane the new window and a new tab both open in the last active tab's folder" || bad "empty pane" "first $(nth 1), window $(nth 2), tab $(nth 3)"
else
  bad "new window from an empty pane" "no second window (child '$CP', folder '$(nth 2)')"
fi
[ -n "$CP" ] && kill $CP 2>/dev/null
finish
[ -n "$CP" ] && haetty_reap 10 $CP

printf 'new-tab-folder = home\n' > $W/cfg/config
begin --restore-tabs false
CP=
if newwin 2; then
  [ "$(nth 1)|$(nth 2)" = "home|home" ] && ok "new-tab-folder = home: the new window's tab opens at home" || bad "new window at home" "$(nth 1)|$(nth 2)"
else
  bad "new window at home" "no second window (child '$CP', folder '$(nth 2)')"
fi
[ -n "$CP" ] && kill $CP 2>/dev/null
finish
[ -n "$CP" ] && haetty_reap 10 $CP

: > $W/cfg/config
rm -f $W/osc7
begin --restore-tabs false --start-folder launch
newtab 2
[ "$(nth 1)|$(nth 2)" = "launch|launch" ] && ok "--start-folder launch: the first tab opens where haetty was started, a new tab follows it" || bad "launch" "$(nth 1)|$(nth 2)"
finish

printf 'start-folder = launch\nnew-tab-folder = home\n' > $W/cfg/config
begin --restore-tabs false
newtab 2
[ "$(nth 1)|$(nth 2)" = "launch|home" ] && ok "the config file's start-folder and new-tab-folder are read" || bad "config file" "$(nth 1)|$(nth 2)"
finish

: > $W/cfg/config
rm -f $W/state/tabs/last.tsv
echo $W/other > $W/osc7
begin
echo $W/third > $W/osc7
newtab 2
sleep 1
[ "$(saved)" = "other|third" ] && ok "the tab set saves each tab's own folder" || bad "saved folders" "$(saved)"
finish
rm -f $W/osc7
begin
upto 2
[ "$(nth 1)|$(nth 2)" = "other|third" ] && ok "restored tabs reopen in their own folders, not at home or the active tab's" || bad "restored" "$(nth 1)|$(nth 2)"
finish
echo "TOTAL startfolder: $P passed, $F failed"
