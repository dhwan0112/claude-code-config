#!/usr/bin/env bash
real_claude_path() {
  local c=$1 d
  case "${c##*/}" in
    claude | claude.exe) echo "$c" ;;
    *)
      d=$HAETTY_RUN/real-claude-bin
      mkdir -p "$d" && ln -sf "$c" "$d/claude" && echo "$d/claude"
      ;;
  esac
}

real_claude_trust() {
  local bin=$1 sid=$2 secs=${3:-30} i t
  for ((i = 0; i < secs * 2; i++)); do
    t=$(HAETTY_LOG=warn "$bin" screen "$sid" 2>/dev/null)
    if echo "$t" | grep -q "Yes, I trust this folder"; then
      xdotool key --clearmodifiers Down
      sleep 0.5
      if HAETTY_LOG=warn "$bin" screen "$sid" 2>/dev/null | grep -q "❯ Yes, I trust this folder"; then
        xdotool key --clearmodifiers Return
        echo "real-claude: folder-trust question answered: Down, then Enter on Yes"
        return 0
      fi
      echo "real-claude: the selection did not move to Yes; nothing confirmed" >&2
      return 1
    fi
    echo "$t" | grep -q "for shortcuts\|esc to interrupt" && return 0
    sleep 0.5
  done
  echo "real-claude: neither the trust question nor Claude Code's prompt within $secs s" >&2
  return 1
}
