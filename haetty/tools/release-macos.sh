#!/usr/bin/env bash
set -euo pipefail
die() { echo "release-macos: $*" >&2; exit 1; }
HERE=$(cd "$(dirname "$0")" && pwd); PROJECT=$(cd "$HERE/.." && pwd)
REF='' OUT=''
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=${2:?}; shift 2 ;;
    -h|--help) printf '%s\n' 'usage: tools/release-macos.sh haetty-vX.Y.Z|COMMIT --out DIR' 'details: docs/code/tools.md'; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [ -z "$REF" ] || die "one REF only"; REF=$1; shift ;;
  esac
done
[ -n "$REF" ] && [ -n "$OUT" ] || die "usage: tools/release-macos.sh haetty-vX.Y.Z|COMMIT --out DIR"
[ "$(uname -s)" = Darwin ] || die "macOS only"
python3 -I -c 'import tarfile' 2> /dev/null || die "python3 is needed to pack the file and does not run here: nothing was built"
REPO=$(git -C "$PROJECT" rev-parse --show-toplevel)
command -v cargo > /dev/null || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
. "$HERE/machine.sh"
COMMIT=$(git -C "$REPO" rev-parse --verify --quiet "$REF^{commit}") || die "no such tag or commit: $REF"
VERSION=$(git -C "$REPO" show "$COMMIT:haetty/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' | head -1)
case "$REF" in haetty-v[0-9]*) [ "${REF#haetty-v}" = "$VERSION" ] || die "tag $REF points at a commit whose version is $VERSION" ;; esac
EPOCH=$(git -C "$REPO" show -s --format=%ct "$COMMIT")
if [ -n "${HAETTY_TEST_TMP:-}${HAETTY_RUN:-}" ]; then . "$PROJECT/scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP; haetty_guard "$OUT"; fi
mkdir -p "$OUT"
[ -z "$(ls -A "$OUT")" ] || die "$OUT is not empty"
OUT=$(cd "$OUT" && pwd)
echo "macOS file of $VERSION from ${COMMIT:0:12} into $OUT"

TRIPLE=x86_64-apple-darwin
WT=$(mktemp -d "${TMPDIR:-/tmp}/haetty-release.XXXXXX"); WT=$(cd "$WT" && pwd -P)
trap 'git -C "$REPO" worktree remove --force "$WT/src" > /dev/null 2>&1 || true; rm -rf "$WT"' EXIT
git -C "$REPO" worktree add --detach --quiet "$WT/src" "$COMMIT"
SRC=$WT/src/haetty
TARGET_DIR=${HAETTY_RELEASE_TARGET:-$PROJECT/target/release-build}
echo "building $TRIPLE"
( cd "$SRC" && HAETTY_BUILD_COMMIT=$COMMIT SOURCE_DATE_EPOCH=$EPOCH CARGO_TARGET_DIR=$TARGET_DIR \
    RUSTFLAGS="--remap-path-prefix=$WT/src=/src --remap-path-prefix=$HOME=/home" \
    nice -n 5 cargo build --locked --profile dist --target "$TRIPLE" -p haetty-gui -p haetty-headless --bin haetty --bin haetty-headless )
S=$WT/mac; mkdir -p "$S"
cp "$TARGET_DIR/$TRIPLE/dist/haetty" "$TARGET_DIR/$TRIPLE/dist/haetty-headless" "$SRC/LICENSE" "$SRC/THIRD-PARTY-NOTICES.md" "$S/"
for b in haetty haetty-headless; do
  libs=$(otool -L "$S/$b" | sed -n 's/^[[:space:]][[:space:]]*\([^ ].*\) (compatibility version.*/\1/p')
  [ -n "$libs" ] || die "$b: no library list read with otool, so nothing was checked"
  bad=$(grep -vE '^(/System/Library/|/usr/lib/)' <<< "$libs" | paste -sd' ' -) || true
  [ -z "$bad" ] || die "$b needs libraries beyond the system's own: $bad"
done
TAR=haetty-$VERSION-x86_64-macos.tar.gz
python3 -I "$HERE/macos-archive.py" pack "$S" "$WT/$TAR" "$EPOCH"
python3 -I "$HERE/macos-archive.py" check "$WT/$TAR" "$VERSION" "$COMMIT" || die "the packed file failed its check"
mv "$WT/$TAR" "$OUT/$TAR"
( cd "$OUT" && shasum -a 256 "$TAR" )
echo "not signed and not uploaded: take it to the machine that runs tools/release.sh, and give it there as --macos FILE"
