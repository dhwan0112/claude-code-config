#!/usr/bin/env bash
# The Linux linker for a release that runs on an older glibc (design/16 item 29): Zig's cc with a glibc-versioned
# target. Rust's -lgcc_s becomes Zig's -lunwind; -Wl,-O1, which lld ignores with a warning, is dropped.
# HAETTY_GLIBC picks the version (default 2.35). The Linux linker of every build: .cargo/config.toml.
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
