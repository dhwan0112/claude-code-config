#!/usr/bin/env bash
set -u
cd "$(dirname "$0")/../.." || exit 2
case "$(uname -s)" in
  MINGW* | MSYS*)
    if [ -z "${CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER:-}" ]; then
      exec pwsh -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "\$ErrorActionPreference = 'Stop'; . '$(cygpath -w "$PWD/tools/windows-env.ps1")'; [void](Set-HaettyBuildEnv); & '$(cygpath -w "$BASH")' '$(cygpath -w "$PWD/tools/hooks/cargo-checks.sh")' '${1:-}'; exit \$LASTEXITCODE"
    fi
    export CARGO_BUILD_TARGET=x86_64-pc-windows-gnu
    : "${CARGO_TARGET_DIR:=$PWD/target}"
    ;;
esac
. tools/machine.sh
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HAETTY_REPO/haetty/target}
case "${1:-}" in
  commit)
    echo "== pre-commit: cargo fmt --check"
    if ! out=$(cargo fmt --all -- --check 2>&1); then
      printf '%s\n' "$out" | head -40
      echo "fmt: run cargo fmt --all"
      exit 1
    fi
    echo "== pre-commit: clippy, all targets of this platform, a warning fails"
    out=$(cargo clippy --all-targets 2>&1)
    rc=$?
    if [ $rc != 0 ] || grep -qE '^(warning|error)' <<< "$out"; then
      printf '%s\n' "$out" | grep -E '^(warning|error)' -A7 | head -80
      exit 1
    fi
    ;;
  push)
    case "$(uname -s)" in
      MINGW* | MSYS*) [ -n "${HAETTY_TEST_TMP:-}" ] || unset HAETTY_TEST_TMP ;;
      *) export HAETTY_TEST_TMP=${HAETTY_TEST_TMP:-${HAETTY_TEST_BASE:-/tmp/haetty-test}} ;;
    esac
    [ -z "${HAETTY_TEST_TMP:-}" ] || mkdir -p "$HAETTY_TEST_TMP"
    echo "== pre-push: cargo build --workspace --all-targets"
    if ! out=$(cargo build --workspace --all-targets 2>&1); then
      printf '%s\n' "$out" | grep -E '^error' -A8 | head -80
      exit 1
    fi
    echo "== pre-push: unit tests (cargo test --workspace --lib --bins)"
    out=$(cargo test --workspace --lib --bins 2>&1)
    rc=$?
    printf '%s\n' "$out" | grep -E 'FAILED|panicked' | head -20
    if [ $rc != 0 ] || ! grep -q '^test result' <<< "$out"; then
      printf '%s\n' "$out" | tail -15
      exit 1
    fi
    printf '%s\n' "$out" | awk '/^test result/ { p += $4; f += $6 } END { print "unit tests: " p " passed, " f " failed" }'
    ;;
  *)
    echo "usage: tools/hooks/cargo-checks.sh commit|push"
    exit 2
    ;;
esac
