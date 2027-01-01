#!/usr/bin/env bash
HAETTY_REAL_HOME=${HAETTY_REAL_HOME:-$HOME}
HAETTY_REAL_XDG_CONFIG_HOME=${HAETTY_REAL_XDG_CONFIG_HOME-${XDG_CONFIG_HOME:-}}
HAETTY_REAL_XDG_DATA_HOME=${HAETTY_REAL_XDG_DATA_HOME-${XDG_DATA_HOME:-}}
HAETTY_REAL_XDG_STATE_HOME=${HAETTY_REAL_XDG_STATE_HOME-${XDG_STATE_HOME:-}}
HAETTY_REAL_APPDATA=${HAETTY_REAL_APPDATA-${APPDATA:-}}
HAETTY_REAL_LOCALAPPDATA=${HAETTY_REAL_LOCALAPPDATA-${LOCALAPPDATA:-}}
HAETTY_REAL_USERPROFILE=${HAETTY_REAL_USERPROFILE-${USERPROFILE:-}}
export HAETTY_REAL_HOME HAETTY_REAL_XDG_CONFIG_HOME HAETTY_REAL_XDG_DATA_HOME HAETTY_REAL_XDG_STATE_HOME \
  HAETTY_REAL_APPDATA HAETTY_REAL_LOCALAPPDATA HAETTY_REAL_USERPROFILE
if [ -n "${WSL_DISTRO_NAME:-}" ] && [ -z "${HAETTY_REAL_WINHOME:-}" ] && command -v cmd.exe >/dev/null; then
  HAETTY_REAL_WINHOME=$(cd /mnt/c 2>/dev/null && cmd.exe /c 'echo %USERPROFILE%' 2>/dev/null | tr -d '\r')
  [ -n "$HAETTY_REAL_WINHOME" ] && HAETTY_REAL_WINHOME=$(wslpath -u "$HAETTY_REAL_WINHOME" 2>/dev/null)
fi

_haetty_norm() {
  local p=$1 lead=
  if command -v cygpath >/dev/null 2>&1; then
    [[ $p =~ ^[/\\]{2}[?.][/\\]([A-Za-z]:[/\\].*)$ ]] && p=${BASH_REMATCH[1]}
    p=$(cygpath -m -a "$p" 2>/dev/null) || p=$1
    p=${p,,}
    lead=${p%%/*}; p=${p#*/}
  else
    case "$p" in /*) ;; *) p=$PWD/$p ;; esac
  fi
  local IFS=/ segs=() part
  for part in $p; do
    case "$part" in ''|.) ;; ..) [ ${#segs[@]} -gt 0 ] && segs=("${segs[@]:0:${#segs[@]}-1}") ;; *) segs+=("$part") ;; esac
  done
  printf '%s' "$lead"; printf '/%s' "${segs[@]}"
}

_haetty_protected() {
  local h=$HAETTY_REAL_HOME d
  for d in "$h" "$h/.config" "$h/.local" "$h/.claude" "$HAETTY_REAL_XDG_CONFIG_HOME" "$HAETTY_REAL_XDG_DATA_HOME" "$HAETTY_REAL_XDG_STATE_HOME" "$HAETTY_REAL_APPDATA" "$HAETTY_REAL_LOCALAPPDATA" "$HAETTY_REAL_USERPROFILE" "${HAETTY_REAL_WINHOME:-}"; do
    [ -n "$d" ] && _haetty_norm "$d" && echo
  done
}

_haetty_indexed() {
  command -v cygpath >/dev/null 2>&1 || return 0
  local d
  for d in "${SYSTEMDRIVE:+$SYSTEMDRIVE/Users}" "${PUBLIC:-}"; do
    [ -n "$d" ] && _haetty_norm "$d" && echo
  done
  return 0
}

_haetty_inside() {
  local p d; p=$(_haetty_norm "$1"); d=$(_haetty_norm "$2")
  [ "$p" = "$d" ] || case "$p" in "$d"/*) true ;; *) false ;; esac
}

_haetty_refuse() { echo "test-guard: refusing: $*" >&2; exit 3; }

haetty_guard_base() {
  local name=$1 base=$2
  [ -n "$base" ] || _haetty_refuse "\$$name is unset or empty"
  case "$base" in
    /*) ;;
    [A-Za-z]:[/\\]*) command -v cygpath >/dev/null 2>&1 || _haetty_refuse "\$$name=$base is not an absolute path here" ;;
    *) _haetty_refuse "\$$name=$base is not an absolute path" ;;
  esac
  local d
  while read -r d; do
    [ -n "$d" ] && _haetty_inside "$base" "$d" && _haetty_refuse "\$$name=$base is (inside) the real $d"
  done < <(_haetty_protected)
  while read -r d; do
    [ -n "$d" ] && _haetty_inside "$base" "$d" && _haetty_refuse "\$$name=$base is (inside) $d; Windows Search adds a rule for every git repository there. Name a folder elsewhere, such as ${SYSTEMDRIVE:-C:}/haetty-test"
  done < <(_haetty_indexed)
  return 0
}

haetty_guard_init() {
  local name=$1 base
  base=${!name:-}
  haetty_guard_base "$name" "$base"
  if [ -n "${HAETTY_RUN:-}" ] && [ -d "$HAETTY_RUN" ] && _haetty_inside "$HAETTY_RUN" "$base" \
     && [ "$(_haetty_norm "$HAETTY_RUN")" != "$(_haetty_norm "$base")" ]; then
    export HAETTY_RUN; return 0
  fi
  mkdir -p "$base" || _haetty_refuse "cannot create $base"
  haetty_sweep "$base" || exit 3
  HAETTY_RUN=$(mktemp -d "$base/haetty-run.XXXXXX") || _haetty_refuse "mktemp in $base failed"
  [ -n "$HAETTY_RUN" ] && [ -d "$HAETTY_RUN" ] || _haetty_refuse "no run directory"
  _haetty_own_number > "$HAETTY_RUN/.owner"
  export HAETTY_RUN
  trap _haetty_cleanup EXIT
}

_haetty_cleanup() {
  local rc=$?
  if [ $rc = 0 ] && [ -z "${HAETTY_KEEP_RUN:-}" ] && [ -n "${HAETTY_RUN:-}" ] && [ -d "$HAETTY_RUN" ]; then
    chmod -R u+w "$HAETTY_RUN" 2>/dev/null
    rm -rf "$HAETTY_RUN"
  elif [ -n "${HAETTY_RUN:-}" ] && [ -d "$HAETTY_RUN" ]; then
    echo "test-guard: kept $HAETTY_RUN (exit $rc)" >&2
  fi
  return $rc
}

_haetty_on_windows() { case "$OSTYPE" in msys*|cygwin*) true ;; *) false ;; esac; }

_haetty_own_number() {
  if _haetty_on_windows; then cat "/proc/$$/winpid" 2>/dev/null || echo $$; else echo $$; fi
}

_haetty_windows_alive() {
  local pid=${1%$'\r'} list self
  [[ $pid =~ ^[0-9]+$ ]] || return 1
  [ -d "/proc/$pid" ] && return 0
  if [ -z "${winpids:-}" ]; then
    self=$(cat "/proc/$$/winpid" 2>/dev/null)
    list=$(ps -W 2>/dev/null) && winpids=" $(awk '{ sub(/^[A-Z] +/, ""); printf "%s ", $4 }' <<< "$list")"
    if [ -z "$self" ] || [[ "$winpids" != *" $self "* ]]; then
      winpids=unknown
      echo "test-guard: Windows could not be asked which processes run (ps -W): folders with an owner are kept" >&2
    fi
  fi
  [ "$winpids" = unknown ] || [[ "$winpids" == *" $pid "* ]]
}

_haetty_alive() {
  if _haetty_on_windows; then _haetty_windows_alive "$1"; return; fi
  if [ "$(uname -s)" = Darwin ]; then
    [ -n "$1" ] || return 1
    ps -p "$1" >/dev/null 2>&1 && return 0
    ! ps -p $$ >/dev/null 2>&1
    return
  fi
  [ -n "$1" ] && [ -d /proc/1 ] && [ -d "/proc/$1" ]
}

haetty_sweep() {
  local base=$1 hours=${HAETTY_KEEP_HOURS:-24} max=${HAETTY_TEST_TMP_MAX_MB:-4096} d pid mb gone=0
  local winpids=
  [ -d "$base" ] || return 0
  while IFS= read -r d; do
    pid=$(cat "$d/.owner" 2>/dev/null) || true
    _haetty_alive "$pid" && continue
    chmod -R u+w "$d" 2>/dev/null
    rm -rf "$d" && gone=$((gone + 1))
  done < <(find "$base" -mindepth 1 -maxdepth 1 -type d -name 'haetty-run.*' -mmin +$((hours * 60)) 2>/dev/null)
  while IFS= read -r d; do
    pid=${d##*/haetty-test-}; pid=${pid%%-*}
    if [ "$(uname -s)" != Linux ] && [ "$(uname -s)" != Darwin ]; then find "$d" -maxdepth 0 -mmin +$((hours * 60)) | grep -q . || continue; else _haetty_alive "$pid" && continue; fi
    chmod -R u+w "$d" 2>/dev/null
    rm -rf "$d" && gone=$((gone + 1))
  done < <(find "$base" -mindepth 1 -maxdepth 1 -type d -name 'haetty-test-*-*' -mmin +60 2>/dev/null)
  [ $gone = 0 ] || echo "test-guard: removed $gone old test folder(s) in $base" >&2
  mb=$(du -sm "$base" 2>/dev/null | cut -f1)
  if [ "${mb:-0}" -ge "$max" ]; then
    echo "test-guard: refusing: $base holds $mb MB (limit $max MB, HAETTY_TEST_TMP_MAX_MB); remove kept haetty-run.* folders" >&2
    return 1
  fi
}

haetty_reap() {
  local secs=$1 p i rc=0
  shift
  for p in "$@"; do
    for ((i = 0; i < secs * 5; i++)); do kill -0 "$p" 2>/dev/null || break; sleep 0.2; done
    if ! kill -0 "$p" 2>/dev/null; then
      :
    elif [ -n "${_OWN_START[$p]:-}" ] && [ "$(_own_start "$p")" != "${_OWN_START[$p]}" ]; then
      echo "test-guard: $p is no longer the process started here: nothing sent" >&2
    else
      echo "test-guard: $p still running after $secs s: killed" >&2
      kill -KILL "$p" 2>/dev/null
    fi
    wait "$p" 2>/dev/null
    rc=$?
  done
  return $rc
}

haetty_guard_claude() {
  local d kept=() zig
  [ -n "${HAETTY_RUN:-}" ] || _haetty_refuse "haetty_guard_init was not called"
  zig=$(command -v zig 2>/dev/null || true)
  local IFS=:
  for d in $PATH; do
    if [ -n "$d" ] && { [ -x "$d/claude" ] || [ -x "$d/claude.cmd" ]; } && ! _haetty_inside "$d" "$HAETTY_RUN"; then
      continue
    fi
    kept+=("$d")
  done
  PATH="${kept[*]}"
  export PATH
  unset IFS
  if [ -n "$zig" ] && ! command -v zig > /dev/null 2>&1; then
    mkdir -p "$HAETTY_RUN/.zig" && ln -sf "$(readlink -f "$zig")" "$HAETTY_RUN/.zig/zig" && PATH=$PATH:$HAETTY_RUN/.zig
  fi
  local c
  c=$(command -v claude 2>/dev/null || true)
  [ -z "$c" ] || _haetty_inside "$c" "$HAETTY_RUN" || _haetty_refuse "a claude outside the run directory is on PATH: $c"
}

haetty_guard() {
  [ -n "${1:-}" ] || _haetty_refuse "empty path"
  [ -n "${HAETTY_RUN:-}" ] || _haetty_refuse "haetty_guard_init was not called"
  local d
  while read -r d; do
    [ -n "$d" ] && _haetty_inside "$1" "$d" && _haetty_refuse "$1 is (inside) the real $d"
  done < <(_haetty_protected)
  _haetty_inside "$1" "$HAETTY_RUN" || _haetty_refuse "$1 is outside this run's directory $HAETTY_RUN"
}

haetty_stop_daemon() {
  local bin=$1 sig=${2:-TERM} sock pid
  [ -n "${HAETTY_RUN:-}" ] || _haetty_refuse "haetty_guard_init was not called"
  sock=${HAETTY_SOCKET:-${CCTERM_SOCKET:-${XDG_RUNTIME_DIR:-}}}
  [ -n "$sock" ] && _haetty_inside "$sock" "$HAETTY_RUN" \
    || _haetty_refuse "haetty_stop_daemon: the socket ($sock) is not this run's — set HAETTY_SOCKET inside $HAETTY_RUN"
  pid=$(HAETTY_LOG=warn CCTERM_LOG=warn "$bin" status --json 2>/dev/null | sed -n 's/.*"daemon_pid":\([0-9][0-9]*\).*/\1/p')
  [ -n "$pid" ] || return 0
  kill -s "$sig" "$pid" 2>/dev/null
}

