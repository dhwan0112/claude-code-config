#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/newtabrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/state $W/cfg; chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
for n in fakea fakeb; do
  printf '#!/bin/sh\necho "$*" >> %s/%s.log\nexec sleep 600\n' $W $n > $W/bin/$n
  chmod +x $W/bin/$n
done
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
starts() { [ -f $W/$1.log ] && wc -l < $W/$1.log || echo 0; }
saved() { grep -v '^#' $W/state/tabs/last.tsv 2>/dev/null | cut -f3 | sed "s|$W/bin/||" | paste -sd'|'; }
begin() {
  rm -f $W/fakea.log $W/fakeb.log
  cd $W || exit 2
  setsid $BIN --cols 100 --rows 24 "$@" > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
}
finish() { kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"; }
export SHELL=$W/bin/fakeb

: > $W/cfg/config
begin --restore-tabs false --start-folder launch
[ "$(starts fakeb)" = 1 ] && [ "$(saved)" = fakeb ] && ok "unset: the first tab runs \$SHELL as before" || bad "unset first tab" "$(starts fakeb) / $(saved)"
key ctrl+shift+t
[ "$(starts fakeb)" = 2 ] && [ "$(saved)" = "fakeb|fakeb" ] && ok "unset: a new tab runs \$SHELL as before" || bad "unset new tab" "$(starts fakeb) / $(saved)"
finish

printf 'new-tab-program = "%s/bin/fakea" -x "two words"\n' $W > $W/cfg/config
begin --restore-tabs false --start-folder launch
[ "$(cat $W/fakea.log)" = "-x two words" ] && [ "$(starts fakeb)" = 0 ] && ok "set: the first tab runs the program with its arguments" || bad "set first tab" "$(cat $W/fakea.log 2>&1) / $(starts fakeb)"
key ctrl+shift+t
[ "$(starts fakea)" = 2 ] && [ "$(saved)" = "fakea|fakea" ] && ok "set: a new tab runs it too" || bad "set new tab" "$(starts fakea) / $(saved)"
finish

printf 'new-tab-program = %s/bin/fakeb\n' $W > $W/cfg/config
begin --start-folder launch
[ "$(starts fakea)" = 2 ] && [ "$(starts fakeb)" = 0 ] && ok "a saved tab set keeps the program its tabs had after the setting changed" || bad "restore" "a=$(starts fakea) b=$(starts fakeb) $(saved)"
key ctrl+shift+t
[ "$(starts fakeb)" = 1 ] && [ "$(saved)" = "fakea|fakea|fakeb" ] && ok "the new tab follows the changed setting" || bad "changed setting" "b=$(starts fakeb) $(saved)"
finish

printf 'new-tab-program = /no/such/prog -l\n' > $W/cfg/config
begin --restore-tabs false --start-folder launch
[ "$(starts fakeb)" = 1 ] && ok "a program that is not found: the default shell opens, no dead tab" || bad "not found" "b=$(starts fakeb)"
grep -q 'new-tab-program: "/no/such/prog" is not a file' $W/gui.log && ok "and the log says why" || bad "not found log" "$(grep new-tab $W/gui.log | head -2)"
[ "$(saved)" = fakeb ] && ok "the saved tab is the default shell, not the missing program" || bad "not found saved" "$(saved)"
finish

printf 'new-tab-program = %s/bin/fakea\n' $W > $W/cfg/config
begin --restore-tabs false --start-folder launch -- $W/bin/fakeb
key ctrl+shift+t
[ "$(starts fakeb)" = 2 ] && [ "$(starts fakea)" = 0 ] && ok "a window started with a program keeps opening that program" || bad "explicit program" "a=$(starts fakea) b=$(starts fakeb)"
finish
echo "TOTAL newtabrun: $P passed, $F failed"
exit $((F > 0))
