#!/usr/bin/env bash
. "$(dirname "$0")/lib.sh"
W=$HAETTY_RUN/titlesave; haetty_guard $W; mkdir -p $W/rt $W/xrt $W/bin $W/home $W/zd $W/state/tabs; chmod 700 $W/rt $W/xrt
export HAETTY_INSTANCE=dev HAETTY_SOCKET=$W/rt/d.sock HAETTY_STATE_DIR=$W/state HAETTY_CONFIG_DIR=$W/cfg XDG_RUNTIME_DIR=$W/xrt
export HAETTY_LOG=debug HAETTY_LOG_FILE=$W/gui.log HOME=$W/home
P=0 F=0; ok() { P=$((P+1)); echo "PASS $1"; }; bad() { F=$((F+1)); echo "FAIL $1: $2"; }
key() { xdotool key --clearmodifiers "$@"; sleep 0.6; }
typ() { xdotool type --delay 20 "$1"; sleep 0.2; key Return; }
printf '#!/bin/sh\nexec sleep 60\n' > $W/bin/fakeclaude
printf '#!/bin/sh\nZDOTDIR=%s exec zsh -i\n' $W/zd > $W/bin/zsh-t
printf '#!/bin/sh\nexec bash --noprofile --rcfile %s/bashrc -i\n' $W > $W/bin/bash-t
chmod +x $W/bin/fakeclaude $W/bin/zsh-t $W/bin/bash-t
cat > $W/zd/.zshrc <<'EOF'
PS1='%# '
preexec() { print -rn -- $'\e]0;'"$1"$'\a'; }
precmd() { print -rn -- $'\e]0;zsh idle\a'; }
EOF
cat > $W/bashrc <<'EOF'
PS1='$ '
trap 'printf "\033]0;%s\007" "$BASH_COMMAND"' DEBUG
EOF
printf '# t\n%s\t%s\t%s\t\t\t0\t0\n' 'fakeclaude --api-key=sk-ant-OLD0 "old prompt"' "$W" "$W/bin/zsh-t" > $W/state/tabs/last.tsv
leaks() { grep -rl -e "sk-ant-$1" $W/state $W/gui.log 2>/dev/null | sed "s|$W/||" | paste -sd' '; }
names() { grep -v '^#' $W/state/tabs/$1.tsv 2>/dev/null | cut -f1 | paste -sd'|'; }

cd $W || exit 2
setsid $BIN --cols 100 --rows 24 $W/bin/bash-t > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2.5; xdotool windowfocus --sync $GW; sleep 0.3
[ "$(grep -vc '^#' $W/state/tabs/last.tsv)" = 2 ] && ok "the window command and the restored zsh tab: 2 tabs" || bad "start" "$(names last)"
[ -z "$(names last | grep OLD0)" ] && ok "an old saved command line left last.tsv at the next save ($(names last))" || bad "old line" "$(names last)"
typ "$W/bin/fakeclaude --api-key=sk-ant-NEW1 \"fix the parser\""; sleep 1
case "$(xdotool getwindowname $GW)" in
  *sk-ant-NEW1*) ok "the window still shows bash's title (the running command)" ;;
  *) bad "window title" "$(xdotool getwindowname $GW)" ;;
esac
key alt+2; typ "$W/bin/fakeclaude --api-key=sk-ant-NEW2 \"second prompt\""; sleep 1
case "$(xdotool getwindowname $GW)" in
  *sk-ant-NEW2*) ok "the window still shows zsh's preexec title" ;;
  *) bad "window title zsh" "$(xdotool getwindowname $GW)" ;;
esac
l=$(leaks NEW1); [ -z "$l" ] && ok "bash DEBUG-trap title: the command line is not saved or logged" || bad "bash title saved" "$l: $(names last)"
l=$(leaks NEW2); [ -z "$l" ] && ok "zsh preexec title: the command line is not saved or logged" || bad "zsh title saved" "$l: $(names last)"
key alt+1; key ctrl+shift+w; key ctrl+shift+w; sleep 0.8
[ "$(grep -vc '^#' $W/state/tabs/closed.tsv 2>/dev/null)" = 1 ] && ok "the running bash tab closed into closed.tsv" || bad "close" "$(names closed)"
l=$(leaks NEW1); [ -z "$l" ] && ok "closed.tsv holds no command line ($(names closed))" || bad "closed saved" "$l: $(names closed)"
kill $GP 2>/dev/null; haetty_reap 20 $GP
setsid $BIN --cols 100 --rows 24 > /dev/null 2>&1 < /dev/null & GP=$!
GW=$(timeout 10 xdotool search --sync --onlyvisible --pid $GP | head -1); sleep 2.5
l=$(leaks OLD0); [ -z "$l" ] && ok "after the next start no file holds the old line (previous: $(names previous))" || bad "old line kept" "$l"
l=$(leaks 'NEW'); [ -z "$l" ] && ok "nothing of the typed command lines on disk after a restart" || bad "after restart" "$l"
kill $GP 2>/dev/null; haetty_reap 20 $GP
haetty_stop_daemon "$BIN"
echo "TOTAL titlesave: $P passed, $F failed"
exit $((F > 0))
