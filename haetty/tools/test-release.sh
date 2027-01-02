#!/usr/bin/env bash
here=$(cd "$(dirname "$0")" && pwd)
. "$here/../scripts/test-guard.sh"
for v in $(git rev-parse --local-env-vars); do unset "$v"; done
unset HAETTY_PROJ HAETTY_HEAVY_SLOT HAETTY_GATE_INNER HAETTY_TEST_TMP_MAX_MB HAETTY_KEEP_HOURS HAETTY_KEEP_RUN HAETTY_RUN HAETTY_RELEASE_TARGET HAETTY_MINISIGN_KEY TMPDIR
haetty_guard_init HAETTY_TEST_TMP || exit 3
pass=0 fail=0
ok() { if [ "$1" = 1 ]; then pass=$((pass + 1)); echo "PASS $2"; else fail=$((fail + 1)); echo "FAIL $2"; fi; }
R=$HAETTY_RUN/repo F=$HAETTY_RUN/fake
mkdir -p "$R/haetty/tools" "$R/haetty/docs" "$F" "$HAETTY_RUN/tmp"
cp "$here/release.sh" "$R/haetty/tools/release.sh"
: > "$R/haetty/tools/machine.sh"
printf '#!/bin/sh\necho "$@" >> "%s/cargo.log"\nexit 1\n' "$HAETTY_RUN" > "$F/cargo"; chmod +x "$F/cargo"
printf '[workspace.package]\nversion = "1.2.3"\n' > "$R/haetty/Cargo.toml"
git init -q "$R"
c=0
release() {
  local desc=$1 want=$2 want_out=$3 ref=${4:-HEAD}
  c=$((c + 1))
  rm -f "$HAETTY_RUN/cargo.log"; rm -rf "$HAETTY_RUN/out$c"
  (cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN TMPDIR="$HAETTY_RUN/tmp" PATH="$F:/usr/bin:/bin" HOME="$HAETTY_RUN" \
    bash haetty/tools/release.sh "$ref" --out "$HAETTY_RUN/out$c") > "$HAETTY_RUN/out.txt" 2>&1
  local rc=$? built=0 refused=0
  [ -f "$HAETTY_RUN/cargo.log" ] && built=1
  grep -q 'has no line "Windows: verified' "$HAETTY_RUN/out.txt" && refused=1
  if [ "$want" = refuse ]; then
    ok "$([ $rc = 1 ] && [ $refused = 1 ] && [ $built = 0 ] && [ ! -e "$HAETTY_RUN/out$c" ] && grep -q "nothing was built" "$HAETTY_RUN/out.txt" && echo 1 || echo 0)" "refused before the build, no output folder: $desc"
  else
    ok "$([ $refused = 0 ] && [ $built = 1 ] && echo 1 || echo 0)" "goes on to the build: $desc"
  fi
  [ "$want_out" = show ] && [ "$fail" != 0 ] && cat "$HAETTY_RUN/out.txt"
}
commit() {
  printf '%s' "$1" > "$R/haetty/docs/CHANGELOG.md"
  git -C "$R" add -A && git -C "$R" -c user.name=t -c user.email=t@example.invalid -c commit.gpgsign=false commit -q -m "$2"
}
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n## 1.2.2 (2025-12-01)\n\n**Windows: verified.**\n' c1
release "no Windows line in its own section; the older section has one" refuse hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n- Windows is fine.\n\n## 1.2.2\n' c2
release "a line that says Windows but no verdict" refuse hide
commit $'# Changelog\n\n## 1.2.2 (2026-01-01)\n\n**Windows: verified.**\n' c3
release "no section of the version at all" refuse hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n**Windows: verified:** the gate.\n\n## 1.2.2\n' c4
release "**Windows: verified:** in bold" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n\n**Windows, unverified:** everything.\n' c5
release "**Windows, unverified:**" go hide
commit $'# Changelog\n\n## 1.2.3\n\n- Windows: unverified. It builds.\n' c6
release "a list item and a heading without a date" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n**Windows:** what the next section says (verified, unverified, known problems).\n' c7
release "Windows: with the three words after it" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- Windows: Known problems: none.\n' c8
release "Windows: known problems" go hide
git -C "$R" tag haetty-v1.2.3
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n' c9
git -C "$R" tag -f haetty-v1.2.3 > /dev/null
release "the tag of a commit without the line" refuse hide haetty-v1.2.3
sed -n '/^## 0\.10\.0 /,/^## 0\.9\.0 /p' "$here/../docs/CHANGELOG.md" | sed 's/^## 0\.10\.0 /## 1.2.3 /' > "$HAETTY_RUN/real.md"
commit "$(printf '# Changelog\n\n'; cat "$HAETTY_RUN/real.md")"$'\n' c10
release "the repository's own 0.10.0 section" go hide
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n- A change.\n' c11
release "after the fixes, a section without the line is refused again" refuse hide
commit "$(printf '# Changelog\n\n## 1.2.3 (2026-01-01)\n\n**Windows: verified:** the gate.\n\n## 1.2.2\n\n'; for i in $(seq 1 6000); do echo "- an older line $i of an older section, long enough to fill a pipe"; done)"$'\n' c12
release "a section with 300 KiB of older sections after it" go hide
python3 -I -c 'import tarfile' 2> /dev/null || { echo "FAIL python3 does not run here: the whole run with and without --macos was not tried"; fail=$((fail + 1)); }
cp "$here/macos-archive.py" "$R/haetty/tools/"
printf '#!/usr/bin/env bash\necho "shape: ok"\n' > "$R/haetty/tools/check-build-shape.sh"
mkdir -p "$R/haetty/crates/haetty-proto/src"
echo 'pub const VERSION: u32 = 41;' > "$R/haetty/crates/haetty-proto/src/wire.rs"
echo licence > "$R/haetty/LICENSE"; echo notices > "$R/haetty/THIRD-PARTY-NOTICES.md"
commit $'# Changelog\n\n## 1.2.3 (2026-01-01)\n\n**Windows: verified:** the gate.\n' c13
git -C "$R" tag -f haetty-v1.2.3 > /dev/null
C=$(git -C "$R" rev-parse HEAD)
W=$HAETTY_RUN/whole B=$HAETTY_RUN/built M=$HAETTY_RUN/mac
mkdir -p "$W" "$B" "$M"
cat > "$B/haetty" <<EOF
#!/bin/sh
case "\$1" in
  --help) echo "release-manifest" ;;
  release-manifest) shift; for a; do printf 'arg %s\n' "\$a"; [ "\$last" != --notes ] || cp "\$a" "$HAETTY_RUN/given.md"; last=\$a; done ;;
esac
EOF
chmod +x "$B/haetty"
cat > "$W/cargo" <<EOF
#!/bin/sh
echo built >> "$HAETTY_RUN/cargo.log"
while [ \$# -gt 0 ]; do [ "\$1" = --target ] && t=\$2; shift; done
d=\$CARGO_TARGET_DIR/\$t/dist; mkdir -p "\$d"
for b in haetty haetty-headless haetty.exe haetty-headless.exe; do cp "$B/haetty" "\$d/\$b"; done
[ ! -f "$HAETTY_RUN/spoil" ] || echo changed > "\$(cat "$HAETTY_RUN/spoil")"
EOF
printf '#!/bin/sh\necho packed\n' > "$W/tar"
printf '#!/bin/sh\necho 2026-01-01T00:00:00Z\n' > "$W/date"
printf '#!/bin/sh\nfor f; do [ -f "$f" ] && echo "sum $f"; done\n' > "$W/sha256sum"
chmod +x "$W"/*
whole() {
  local ref=$1
  shift
  rm -rf "$HAETTY_RUN/whole-out" "$HAETTY_RUN/cargo.log" "$HAETTY_RUN/given.md"
  (cd "$R" && env -u HAETTY_TEST_TMP -u HAETTY_RUN CLAUDECODE=1 TMPDIR="$HAETTY_RUN/tmp" PATH="$W:/usr/bin:/bin" HOME="$HAETTY_RUN" \
    bash haetty/tools/release.sh "$ref" --out "$HAETTY_RUN/whole-out" "$@") > "$HAETTY_RUN/whole.txt" 2>&1
  rc=$?
  {
    cat "$HAETTY_RUN/whole.txt"
    echo "-- manifest"; cat "$HAETTY_RUN/whole-out/manifest.json" 2> /dev/null
    echo "-- files"; ls "$HAETTY_RUN/whole-out" 2> /dev/null
  } | sed -e "s|$HAETTY_RUN/whole-out|OUT|g" -e "s|$HAETTY_RUN/tmp/haetty-release\.[A-Za-z0-9]*|WT|g" -e "s|$C|COMMIT|g" -e "s|${C:0:12}|SHORT|g" > "$HAETTY_RUN/seen.txt"
}
expected() {
  local mac=$1
  cat <<EOF
release 1.2.3 from SHORT (haetty-v1.2.3) into OUT
building x86_64-unknown-linux-gnu
building x86_64-pc-windows-gnu
shape: ok
sum haetty-1.2.3-x86_64-linux.tar.gz
sum haetty-1.2.3-x86_64-windows.zip
EOF
  [ -z "$mac" ] || echo "sum $mac"
  cat <<EOF
sum manifest.json
stopped before signing: this is a Claude Code session. Signing and the draft are yours; in your own terminal:
  cd OUT
  minisign -Sm manifest.json        # asks for your key's password
  gh release create haetty-v1.2.3 haetty-1.2.3-x86_64-linux.tar.gz haetty-1.2.3-x86_64-windows.zip${mac:+ $mac} manifest.json manifest.json.minisig --draft --title "haetty 1.2.3" --notes-file notes.md
-- manifest
EOF
  printf 'arg %s\n' --version 1.2.3 --commit COMMIT --built 2026-01-01T00:00:00Z --protocol 41 --min-update-from 0.0.0 --notes WT/notes.md \
    --asset "x86_64-linux=OUT/haetty-1.2.3-x86_64-linux.tar.gz:haetty,haetty-headless,LICENSE,THIRD-PARTY-NOTICES.md" \
    --asset "x86_64-windows=OUT/haetty-1.2.3-x86_64-windows.zip:haetty.exe,haetty-headless.exe,LICENSE,THIRD-PARTY-NOTICES.md"
  [ -z "$mac" ] || printf 'arg %s\n' --asset "x86_64-macos=OUT/$mac:haetty,haetty-headless,LICENSE,THIRD-PARTY-NOTICES.md"
  echo "-- files"
  echo haetty-1.2.3-x86_64-linux.tar.gz
  [ -z "$mac" ] || echo "$mac"
  printf '%s\n' haetty-1.2.3-x86_64-windows.zip manifest.json notes.md
}
same() {
  expected "${2:-}" > "$HAETTY_RUN/want.txt"
  ok "$([ $rc = 0 ] && cmp -s "$HAETTY_RUN/want.txt" "$HAETTY_RUN/seen.txt" && echo 1 || echo 0)" "$1"
  diff "$HAETTY_RUN/want.txt" "$HAETTY_RUN/seen.txt"
}
notes() {
  printf '%s' "$2" > "$HAETTY_RUN/notes-want.md"
  ok "$(cmp -s "$HAETTY_RUN/notes-want.md" "$HAETTY_RUN/whole-out/notes.md" && cmp -s "$HAETTY_RUN/notes-want.md" "$HAETTY_RUN/given.md" && echo 1 || echo 0)" "$1"
}
MAC=haetty-1.2.3-x86_64-macos.tar.gz
program() { printf '\317\372\355\376\007\000\000\001%s' "$2" > "$M/$1"; }
packed() { rm -f "$M"/*.tar.gz; python3 -I "$here/macos-archive.py" pack "$M" "$M/${1:-$MAC}" 1000; }
packed_by_hand() {
  rm -f "$M"/*.tar.gz
  python3 -I -c '
import sys, tarfile
folder, out, last = sys.argv[1:]
with tarfile.open(out, "w:gz", format=tarfile.USTAR_FORMAT) as t:
    for n in ("haetty", "haetty-headless", "LICENSE"):
        t.add(f"{folder}/{n}", n)
    if last == "link":
        link = tarfile.TarInfo("THIRD-PARTY-NOTICES.md")
        link.type, link.linkname = tarfile.SYMTYPE, "LICENSE"
        t.addfile(link)
' "$M" "$M/$MAC" "$1"
}
refused() {
  whole haetty-v1.2.3 --macos "$M/${3:-$MAC}"
  ok "$([ $rc = 1 ] && [ ! -e "$HAETTY_RUN/cargo.log" ] && [ ! -e "$HAETTY_RUN/whole-out" ] && grep -q "nothing was built" "$HAETTY_RUN/whole.txt" && grep -qF -- "$2" "$HAETTY_RUN/whole.txt" && echo 1 || echo 0)" "--macos refused before the build, no output folder: $1"
}
cp "$R/haetty/LICENSE" "$R/haetty/THIRD-PARTY-NOTICES.md" "$M/"
program haetty "${C:0:12}"; program haetty-headless 1.2.3; packed
whole haetty-v1.2.3
same "without --macos: the output, the manifest's arguments and the files are those of before the option"
notes "a heading without a title: the notes are the section and nothing else" $'\n**Windows: verified:** the gate.\n'
whole haetty-v1.2.3 --macos "$M/$MAC"
same "--macos: the third asset in the manifest, the sums and the line for the draft" "$MAC"
ok "$(cmp -s "$M/$MAC" "$HAETTY_RUN/whole-out/$MAC" && echo 1 || echo 0)" "--macos: the file goes into the release as it was given"
refused "no such file" "cannot be read" "none/$MAC"
packed haetty-1.2.2-x86_64-macos.tar.gz
refused "the file of another version" "not $MAC" haetty-1.2.2-x86_64-macos.tar.gz
program haetty 0123456789ab; packed
refused "a program of another commit" "haetty does not name the commit"
program haetty "${C:0:12}"; program haetty-headless "TEST-ONLY"; packed
refused "a program with the tests' key" "haetty-headless holds the TEST-ONLY key"
echo elf > "$M/haetty-headless"; packed
refused "a program of another system" "haetty-headless is not a 64-bit Intel macOS program"
program haetty-headless 1.2.3
packed_by_hand nothing
refused "a file with a part missing" "not the plain files"
packed_by_hand link
refused "a link in the place of a file" "not the plain files"
packed; head -c 100 "$M/$MAC" > "$M/cut"; mv "$M/cut" "$M/$MAC"
refused "a file cut short" "cannot be read"
packed; echo "$M/$MAC" > "$HAETTY_RUN/spoil"
whole haetty-v1.2.3 --macos "$M/$MAC"
rm "$HAETTY_RUN/spoil"
ok "$([ $rc = 1 ] && grep -q "changed while the other files were built" "$HAETTY_RUN/whole.txt" && [ ! -e "$HAETTY_RUN/whole-out/manifest.json" ] && echo 1 || echo 0)" "--macos: a file that changed during the build stops the release before the manifest"
commit $'# Changelog\n\n## 1.2.3 (2026-01-01, candidate): one thing, `two`: and more\n\n**Protocol 41** is spoken.\n\n**Windows: verified:** the gate.\n\n## 1.2.2 (2025-12-01): an older title\n\n- Old.\n' c14
git -C "$R" tag -f haetty-v1.2.3 > /dev/null
C=$(git -C "$R" rev-parse HEAD)
whole haetty-v1.2.3
same "a heading with a title: nothing but the notes differs"
notes "a heading with a title: it is the first line of the notes, without the date, then an empty line and the section" $'one thing, `two`: and more\n\n**Protocol 41** is spoken.\n\n**Windows: verified:** the gate.\n\n'
echo "TOTAL release: $pass passed, $fail failed"
[ "$fail" = 0 ]
