#!/bin/sh
# Build Pelican Stats.app. If the pinned R installer is in packaging/vendor/, ship it inside the
# app (Contents/Resources/runtime/) so first start needs no download (docs/TASKS.md, A7).
# With --both (task A11), also make two installers in target/release/:
#   Pelican-Stats-Full.pkg     — the app with the R installer inside (needs packaging/vendor/R-*.pkg)
#   Pelican-Stats-Download.pkg — the app; its postinstall downloads and checks the pinned R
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
cp runtime/r-version.json "$APP/Contents/Resources/r-version.json"
echo "Built: $APP"

if [ "${1:-}" = "--both" ]; then
  APPVER=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
  STAGE=target/release/pkgroot
  # Download: the app without R; postinstall fetches it.
  rm -rf "$STAGE" && mkdir -p "$STAGE"
  cp -R "$APP" "$STAGE/"
  rm -f "$STAGE/Pelican Stats.app/Contents/Resources/runtime/"*.pkg
  pkgbuild --root "$STAGE" --install-location /Applications --identifier org.pelican.stats --version "$APPVER" \
    --scripts packaging/scripts target/release/Pelican-Stats-Download.pkg
  # Full: the app with the R installer inside (only when it is in packaging/vendor/).
  if [ -f "$PKG" ]; then
    rm -rf "$STAGE" && mkdir -p "$STAGE"
    cp -R "$APP" "$STAGE/"
    pkgbuild --root "$STAGE" --install-location /Applications --identifier org.pelican.stats --version "$APPVER" \
      target/release/Pelican-Stats-Full.pkg
  else
    echo "Full installer skipped: put the R installer at $PKG"
  fi
  rm -rf "$STAGE"
fi
