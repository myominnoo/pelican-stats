#!/bin/sh
# Build Pelican Stats.app. If the pinned R installer is in packaging/vendor/, ship it inside the
# app (Contents/Resources/runtime/) so first start needs no download (docs/TASKS.md, A7).
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/.*"r_version": *"\([^"]*\)".*/\1/p' runtime/r-version.json)
ARCH=$(uname -m); [ "$ARCH" = "x86_64" ] || ARCH=arm64
PKG="packaging/vendor/R-$VERSION-$ARCH.pkg"
APP="target/release/Pelican Stats.app"

cargo build --release
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources/runtime"
cp target/release/pelican-stats "$APP/Contents/MacOS/pelican-stats"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Pelican Stats</string>
  <key>CFBundleIdentifier</key><string>org.pelican.stats</string>
  <key>CFBundleExecutable</key><string>pelican-stats</string>
  <key>CFBundlePackageType</key><string>APPL</string>
</dict></plist>
PLIST
cp packaging/NOTICES.md "$APP/Contents/Resources/NOTICES.md"
cp assets/fonts/OFL-*.txt "$APP/Contents/Resources/"
if [ -f "$PKG" ]; then
  cp "$PKG" "$APP/Contents/Resources/runtime/"
  echo "Shipped R installer: $PKG"
else
  echo "No $PKG: the app will download R at first start."
fi
echo "Built: $APP"
