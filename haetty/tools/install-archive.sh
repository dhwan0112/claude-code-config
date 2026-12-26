#!/usr/bin/env bash
ia_prepare() {
  local archive=$1 commit=$2 dir=$3 here real v
  here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  [ -f "$archive" ] || { echo "install-archive: no archive $archive" >&2; return 1; }
  real=$(command -v cargo) || { echo "install-archive: no cargo on PATH" >&2; return 1; }
  mkdir -p "$dir/bin" "$dir/x" || return 1
  { tar -tzf "$archive" 2> /dev/null | grep -qx haetty; } || { echo "install-archive: $archive is not a tar.gz that holds haetty" >&2; return 1; }
  tar -xzf "$archive" -C "$dir/x" haetty || return 1
  v=$(env -u DISPLAY -u WAYLAND_DISPLAY HAETTY_INSTANCE=probe "$dir/x/haetty" --version 2>&1)
  case "$v" in
    *"commit ${commit:0:12},"*) ;;
    *) echo "install-archive: the haetty in $archive reports \"$v\", not commit ${commit:0:12}" >&2; return 1 ;;
  esac
  install -m 755 "$here/archive-cargo.sh" "$dir/bin/cargo" || return 1
  export IA_COMMIT=$commit IA_BIN=$dir/x/haetty IA_REAL=$real
  PATH=$dir/bin:$PATH
  export PATH
}
