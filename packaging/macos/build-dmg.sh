#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:-0.1.0}"
APP_DIR="target/pkg/Aero.app"

cargo build --release -p aero-app
rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
cp target/release/aero "$APP_DIR/Contents/MacOS/aero"

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>aero</string>
  <key>CFBundleIdentifier</key><string>org.aero.browser</string>
  <key>CFBundleName</key><string>Aero Browser</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
</dict></plist>
EOF

echo "Staged macOS app bundle at $APP_DIR (run hdiutil create -srcfolder $APP_DIR target/pkg/Aero-${VERSION}.dmg on macOS)"
