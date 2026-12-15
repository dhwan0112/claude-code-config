#!/usr/bin/env bash
set -eu
ZIG=${ZIG:-$(command -v zig || true)}
[ -n "$ZIG" ] || { echo "zig-cc-glibc.sh: no zig on PATH (set ZIG; a build without Zig sets CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=cc)" >&2; exit 1; }
a=()
for x in "$@"; do
  case "$x" in
    -lgcc_s) a+=(-lunwind) ;;
    -Wl,-O1) ;;
    *) a+=("$x") ;;
  esac
done
exec "$ZIG" cc -target "x86_64-linux-gnu.${HAETTY_GLIBC:-2.35}" "${a[@]}"
