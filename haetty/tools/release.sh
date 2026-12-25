#!/usr/bin/env bash
set -euo pipefail
die() { echo "release: $*" >&2; exit 1; }
HERE=$(cd "$(dirname "$0")" && pwd); PROJECT=$(cd "$HERE/.." && pwd)
REPO=$(git -C "$PROJECT" rev-parse --show-toplevel)
command -v cargo > /dev/null || { [ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"; }
. "$HERE/machine.sh"
REF='' OUT='' MIN=0.0.0
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=${2:?}; shift 2 ;;
    --min-update-from) MIN=${2:?}; shift 2 ;;
    -h|--help) printf '%s\n' 'usage: tools/release.sh haetty-vX.Y.Z [--out DIR] [--min-update-from V]' '       tools/release.sh COMMIT --out DIR    (a dry run: assets and manifest only)' 'details: docs/code/tools.md'; exit 0 ;;
    -*) die "unknown option $1" ;;
    *) [ -z "$REF" ] || die "one REF only"; REF=$1; shift ;;
  esac
done
[ -n "$REF" ] || die "usage: tools/release.sh haetty-vX.Y.Z [--out DIR] | COMMIT --out DIR"
TAG=
case "$REF" in haetty-v[0-9]*) TAG=$REF ;; esac
COMMIT=$(git -C "$REPO" rev-parse --verify --quiet "$REF^{commit}") || die "no such tag or commit: $REF"
VERSION=$(git -C "$REPO" show "$COMMIT:haetty/Cargo.toml" | sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' | head -1)
[ -z "$TAG" ] || [ "${TAG#haetty-v}" = "$VERSION" ] || die "tag $TAG points at a commit whose version is $VERSION"
section_of() { awk -v v="$VERSION" '!d && (index($0, "## " v " ") == 1 || $0 == "## " v) {f=1; next} f && /^## / {f=0; d=1} f'; }
sec=$(git -C "$REPO" show "$COMMIT:haetty/docs/CHANGELOG.md" 2> /dev/null | section_of) || sec=
grep -qiE '^ *([-*] +)?(\*\*)?Windows[:,].*(verified|known problem)' <<< "$sec" \
  || die "the CHANGELOG section of $VERSION in ${COMMIT:0:12} has no line \"Windows: verified / unverified / known problems\" (RULES #46): nothing was built"
EPOCH=$(git -C "$REPO" show -s --format=%ct "$COMMIT")
OUT=${OUT:-$PWD/release-$VERSION}
if [ -n "${HAETTY_TEST_TMP:-}${HAETTY_RUN:-}" ]; then . "$PROJECT/scripts/test-guard.sh"; haetty_guard_init HAETTY_TEST_TMP; haetty_guard "$OUT"; fi
mkdir -p "$OUT"
[ -z "$(ls -A "$OUT")" ] || die "$OUT is not empty"
echo "release $VERSION from ${COMMIT:0:12} (${TAG:-dry run}) into $OUT"

WT=$(mktemp -d "${TMPDIR:-/tmp}/haetty-release.XXXXXX")
trap 'git -C "$REPO" worktree remove --force "$WT/src" > /dev/null 2>&1 || true; rm -rf "$WT"' EXIT
git -C "$REPO" worktree add --detach --quiet "$WT/src" "$COMMIT"
SRC=$WT/src/haetty
TARGET_DIR=${HAETTY_RELEASE_TARGET:-$PROJECT/target/release-build}
mingw_libs() {
  local k
  MINGW_LIBS=$TARGET_DIR/x86_64-pc-windows-gnu/mingw-lib
  k=$(x86_64-w64-mingw32-gcc -print-file-name=libkernel32.a 2> /dev/null) || k=
  case "$k" in /*) [ -f "$k" ] ;; *) false ;; esac || die "x86_64-w64-mingw32-gcc names no libkernel32.a: no MinGW import libraries to link"
  rm -rf "$MINGW_LIBS"; mkdir -p "$MINGW_LIBS"
  ln -s "$(dirname "$k")"/lib*.a "$MINGW_LIBS/"
}
for triple in x86_64-unknown-linux-gnu x86_64-pc-windows-gnu; do
  echo "building $triple"
  flags="--remap-path-prefix=$WT/src=/src --remap-path-prefix=$HOME=/home"
  if [ "$triple" = x86_64-pc-windows-gnu ]; then mingw_libs; flags="$flags -Clink-arg=-L$MINGW_LIBS"; fi
  ( cd "$SRC" && HAETTY_BUILD_COMMIT=$COMMIT SOURCE_DATE_EPOCH=$EPOCH CARGO_TARGET_DIR=$TARGET_DIR \
      RUSTFLAGS="$flags" \
      nice -n 5 cargo build --locked --profile dist --target "$triple" -p haetty-gui -p haetty-headless --bin haetty --bin haetty-headless )
done
LIN=$TARGET_DIR/x86_64-unknown-linux-gnu/dist WIN=$TARGET_DIR/x86_64-pc-windows-gnu/dist
for b in "$LIN/haetty" "$WIN/haetty.exe"; do
  if grep -aqE 'TEST-ONLY|RWRURVNUT05M' "$b"; then die "$b holds the TEST-ONLY key or CA: not a release build"; fi
done
HAETTY_SHAPE_ELF="$LIN/haetty $LIN/haetty-headless" HAETTY_SHAPE_EXE="$WIN/haetty.exe $WIN/haetty-headless.exe" \
  bash "$PROJECT/tools/check-build-shape.sh" "$TARGET_DIR" || die "the release's build shape or glibc floor failed"
DOCS="LICENSE THIRD-PARTY-NOTICES.md"

S=$WT/lin; mkdir -p "$S"
cp "$LIN/haetty" "$LIN/haetty-headless" "$S/"; for f in $DOCS; do cp "$SRC/$f" "$S/"; done
chmod 0755 "$S/haetty" "$S/haetty-headless"; chmod 0644 "$S/LICENSE" "$S/THIRD-PARTY-NOTICES.md"
LTAR=haetty-$VERSION-x86_64-linux.tar.gz
( cd "$S" && tar --format=ustar --owner=0 --group=0 --numeric-owner --mtime="@$EPOCH" --sort=name \
    -cf - haetty haetty-headless $DOCS ) | gzip -n -9 > "$OUT/$LTAR"
S=$WT/win; mkdir -p "$S"
cp "$WIN/haetty.exe" "$WIN/haetty-headless.exe" "$S/"; for f in $DOCS; do cp "$SRC/$f" "$S/"; done
WZIP=haetty-$VERSION-x86_64-windows.zip
python3 -I - "$S" "$OUT/$WZIP" "$EPOCH" haetty.exe haetty-headless.exe $DOCS <<'PY'
import sys, time, zipfile
src, out, epoch, names = sys.argv[1], sys.argv[2], int(sys.argv[3]), sorted(sys.argv[4:])
t = time.gmtime(max(epoch, 315532800))[:6]
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for n in names:
        i = zipfile.ZipInfo(n, t)
        i.compress_type = zipfile.ZIP_DEFLATED
        i.external_attr = 0
        i.create_system = 0
        z.writestr(i, open(f"{src}/{n}", "rb").read())
PY

section_of < "$SRC/docs/CHANGELOG.md" > "$WT/notes.md"
PROTO=$(sed -n 's/^pub const VERSION: u32 = \([0-9]*\);.*/\1/p' "$SRC/crates/haetty-proto/src/wire.rs")
hb() { env -u DISPLAY -u WAYLAND_DISPLAY HAETTY_INSTANCE=release "$LIN/haetty" "$@"; }
hb --help 2>&1 | grep -q "release-manifest" || die "$REF's haetty has no release-manifest (a commit before stage PU): no release from it"
hb release-manifest --version "$VERSION" --commit "$COMMIT" --built "$(date -u -d "@$EPOCH" +%Y-%m-%dT%H:%M:%SZ)" \
  --protocol "$PROTO" --min-update-from "$MIN" --notes "$WT/notes.md" \
  --asset "x86_64-linux=$OUT/$LTAR:haetty,haetty-headless,LICENSE,THIRD-PARTY-NOTICES.md" \
  --asset "x86_64-windows=$OUT/$WZIP:haetty.exe,haetty-headless.exe,LICENSE,THIRD-PARTY-NOTICES.md" > "$OUT/manifest.json"
( cd "$OUT" && sha256sum "$LTAR" "$WZIP" manifest.json )

cp "$WT/notes.md" "$OUT/notes.md"
claude=$(env | grep -cE '^(CLAUDECODE|CLAUDE_CODE_[A-Z_]*)=' || true)
if [ -z "$TAG" ]; then
  echo "dry run (not a tag): no signature, no upload"
  exit 0
fi
if [ "$claude" != 0 ]; then
  cat <<EOF
stopped before signing: this is a Claude Code session. Signing and the draft are yours; in your own terminal:
  cd $OUT
  minisign -Sm manifest.json${HAETTY_MINISIGN_KEY:+ -s "\$HAETTY_MINISIGN_KEY"}        # asks for your key's password
  gh release create $TAG $LTAR $WZIP manifest.json manifest.json.minisig --draft --title "haetty $VERSION" --notes-file notes.md
EOF
  exit 0
fi
SIGN=minisign; command -v minisign > /dev/null || SIGN=rsign
command -v "$SIGN" > /dev/null || die "neither minisign nor rsign2 is installed (SELF-HOSTING.md, \"Releases\")"
echo "signing manifest.json with $SIGN (it asks for your key's password)"
if [ "$SIGN" = minisign ]; then
  ( cd "$OUT" && minisign -S ${HAETTY_MINISIGN_KEY:+-s "$HAETTY_MINISIGN_KEY"} -m manifest.json )
else
  ( cd "$OUT" && rsign sign ${HAETTY_MINISIGN_KEY:+-s "$HAETTY_MINISIGN_KEY"} manifest.json )
fi
[ -f "$OUT/manifest.json.minisig" ] || die "no manifest.json.minisig"
gh release create "$TAG" "$OUT/$LTAR" "$OUT/$WZIP" "$OUT/manifest.json" "$OUT/manifest.json.minisig" \
  --draft --title "haetty $VERSION" --notes-file "$OUT/notes.md"
echo "draft created: check it on GitHub, then publish it there"
