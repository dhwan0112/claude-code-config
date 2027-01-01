#!/usr/bin/env bash
set -euo pipefail
die() { echo "macos-app: $*" >&2; exit 1; }
[ "$(uname -s)" = Darwin ] || die "macOS only"
here=$(cd "$(dirname "$0")/.." && pwd)
app=${1:-$HOME/Applications/haetty.app}
case "$app" in /*.app) ;; *) die "usage: tools/macos-app.sh [/ABSOLUTE/PATH/haetty.app]" ;; esac
if [ -e "$app" ]; then
  id=$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist" 2>/dev/null || true)
  [ "$id" = io.github.dhwan0112.haetty ] || die "$app exists and is not haetty's"
fi
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p' "$here/Cargo.toml" | head -1)
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cat > "$app/Contents/Info.plist.new" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>io.github.dhwan0112.haetty</string>
<key>CFBundleName</key><string>haetty</string>
<key>CFBundleExecutable</key><string>haetty</string>
<key>CFBundleIconFile</key><string>haetty</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
mv "$app/Contents/Info.plist.new" "$app/Contents/Info.plist"
cp "$here/assets/icon/macos/haetty.icns" "$app/Contents/Resources/haetty.icns"
cat > "$app/Contents/MacOS/haetty" <<'SH'
#!/bin/sh
cd "$HOME" || exit 1
[ ! -x /usr/libexec/path_helper ] || eval "$(/usr/libexec/path_helper -s)"
export LANG="${LANG:-en_US.UTF-8}" PATH="$HOME/.local/bin:$PATH"
exec "$HOME/.local/bin/haetty" "$@"
SH
chmod 755 "$app/Contents/MacOS/haetty"
codesign --force -s - "$app"
echo "written: $app (runs ~/.local/bin/haetty)"
