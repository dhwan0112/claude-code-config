#!/usr/bin/env bash
cd "$(dirname "$0")/.." || exit 2
dir=${1:-scripts/e2e}
bad=0
for f in "$dir"/*.sh; do
  case ${f##*/} in lib.sh | xvfb.sh | run-all.sh | real-claude.sh) continue ;; esac
  grep -qE '\$\{?(BIN|HL)\b' "$f" || continue
  if ! grep -qE '(^|[[:space:];])(HOME|CLAUDE_CONFIG_DIR)=|^[[:space:]]*haetty_claude_isolated([[:space:]]|$)' "$f"; then
    echo "$f: runs haetty with the real HOME and no CLAUDE_CONFIG_DIR (the daemon would read the real ~/.claude): set HOME= or CLAUDE_CONFIG_DIR= in the run folder, or call haetty_claude_isolated"
    bad=1
  fi
  if ! grep -qE '(^|[[:space:];])(HOME|HAETTY_CONFIG_DIR)=' "$f"; then
    echo "$f: runs haetty with the real HOME and no HAETTY_CONFIG_DIR (haetty would read the person's ~/.config/haetty/config): set HAETTY_CONFIG_DIR= or HOME= in the run folder"
    bad=1
  fi
done
exit $bad
