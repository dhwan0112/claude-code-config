#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/profilesrun; haetty_guard $W; rm -rf $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/state $W/cfg; chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
for n in fakea fakeb fakec fish; do
  printf '#!/bin/sh\necho "$*" >> %s/%s.log\nexec sleep 600\n' $W $n > $W/bin/$n
  chmod +x $W/bin/$n
done
export PATH=$W/bin:$PATH
key() { xdotool key --clearmodifiers "$@"; sleep 0.8; }
starts() { [ -f $W/$1.log ] && wc -l < $W/$1.log || echo 0; }
all() { echo "a=$(starts fakea) b=$(starts fakeb) c=$(starts fakec) f=$(starts fish)"; }
begin() {
  rm -f $W/*.log
  cd $W || exit 2
  setsid $BIN --cols 100 --rows 24 --restore-tabs false --start-folder launch > /dev/null 2>&1 < /dev/null & GP=$!
  GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2; xdotool windowfocus --sync $GW; sleep 0.3
}
finish() { kill $GP 2>/dev/null; haetty_reap 20 $GP; haetty_stop_daemon "$BIN"; }
export SHELL=$W/bin/fakec

printf 'profile.pa.command = %s/bin/fakea -x "two words"\nprofile.pb.command = %s/bin/fakeb\n' $W $W > $W/cfg/config
begin
[ "$(all)" = "a=0 b=0 c=1 f=0" ] && ok "the first tab is the login shell as before" || bad "first tab" "$(all)"
key ctrl+shift+1
[ "$(cat $W/fakea.log 2>&1)" = "-x two words" ] && ok "Ctrl+Shift+1 opens the first written profile with its arguments" || bad "profile 1" "$(all)"
key ctrl+shift+2
[ "$(all)" = "a=1 b=1 c=1 f=0" ] && ok "Ctrl+Shift+2 opens the second" || bad "profile 2" "$(all)"
key ctrl+shift+9
[ "$(all)" = "a=1 b=1 c=1 f=0" ] && ok "a number without a profile opens nothing" || bad "no profile" "$(all)"
finish

printf 'profile.pa.command = %s/bin/fakea\nprofile.pb.command = %s/bin/fakeb\nprofile-order = pb, pa\n' $W $W > $W/cfg/config
begin
key ctrl+shift+1
[ "$(all)" = "a=0 b=1 c=1 f=0" ] && ok "profile-order puts pb first: Ctrl+Shift+1 opens it" || bad "order" "$(all)"
key ctrl+shift+2
[ "$(all)" = "a=1 b=1 c=1 f=0" ] && ok "and pa is second" || bad "order 2" "$(all)"
finish

printf 'profile.pa.command = %s/bin/fakea\nprofile.pb.command = %s/bin/fakeb\nprofile.pa.hidden = true\n' $W $W > $W/cfg/config
begin
key ctrl+shift+1
[ "$(all)" = "a=0 b=1 c=1 f=0" ] && ok "a hidden profile leaves the numbering" || bad "hidden" "$(all)"
finish

printf 'profile-order = fish\n' > $W/cfg/config
begin
key ctrl+shift+1
[ "$(all)" = "a=0 b=0 c=1 f=1" ] && ok "a shell found on PATH is a profile and the order setting moves it first" || bad "found" "$(all)"
finish

printf 'profile.pb.command = %s/bin/fakeb\nnew-tab-program = pb\n' $W > $W/cfg/config
begin
[ "$(all)" = "a=0 b=1 c=0 f=0" ] && ok "new-tab-program naming a profile opens it as the first tab" || bad "named first" "$(all)"
key ctrl+shift+t
[ "$(all)" = "a=0 b=2 c=0 f=0" ] && ok "and for a new tab" || bad "named new" "$(all)"
finish

printf 'profile.gone.command = /no/such/prog -l\n' > $W/cfg/config
begin
key ctrl+shift+1
[ "$(all)" = "a=0 b=0 c=2 f=0" ] && ok "a profile whose program is missing opens the default shell" || bad "missing" "$(all)"
grep -q 'profile gone: "/no/such/prog" is not a file' $W/gui.log && ok "and the log says why" || bad "missing log" "$(grep 'profile gone' $W/gui.log | head -2)"
finish

printf 'profile.pb.command = %s/bin/fakeb\nkeybind = ctrl+shift+1=unbind\nkeybind = ctrl+alt+7=profile:1\n' $W > $W/cfg/config
begin
key ctrl+shift+1
[ "$(all)" = "a=0 b=0 c=1 f=0" ] && ok "an unbound chord opens nothing" || bad "unbound" "$(all)"
key ctrl+alt+7
[ "$(all)" = "a=0 b=1 c=1 f=0" ] && ok "another chord can be bound to profile:1" || bad "rebound" "$(all)"
finish
echo "TOTAL profilesrun: $P passed, $F failed"
exit $((F > 0))
