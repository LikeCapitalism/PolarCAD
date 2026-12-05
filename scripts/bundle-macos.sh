#!/bin/sh
# Builds PolarCAD.app in target/release.
set -e
cd "$(dirname "$0")/.."
cargo build --release
APP=target/release/PolarCAD.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/polarcad "$APP/Contents/MacOS/PolarCAD"
cp assets/icon/PolarCAD.icns "$APP/Contents/Resources/PolarCAD.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PolarCAD</string>
  <key>CFBundleDisplayName</key><string>PolarCAD</string>
  <key>CFBundleIdentifier</key><string>de.likecapitalism.polarcad</string>
  <key>CFBundleExecutable</key><string>PolarCAD</string>
  <key>CFBundleIconFile</key><string>PolarCAD</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSLocalNetworkUsageDescription</key><string>PolarCAD talks to your Bambu Lab printer on your local network.</string>
</dict>
</plist>
PLIST
# Ad-hoc signature so macOS opens the locally built app without fuss.
codesign --force --deep -s - "$APP"
echo "Built $APP"
