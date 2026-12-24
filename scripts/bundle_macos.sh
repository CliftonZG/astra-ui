#!/usr/bin/env bash
# Packages an Astra release binary into a runnable macOS `.app` bundle.
# Usage: ./scripts/bundle_macos.sh [example_name] [bundle_id] [display_name]
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
BUNDLE_ID="${2:-dev.astra.${EXAMPLE}}"
DISPLAY_NAME="${3:-Astra App}"
VERSION="${VERSION:-0.1.0}"
OUT_DIR="target/bundle"
APP_DIR="${OUT_DIR}/${DISPLAY_NAME}.app"

echo "Building '${EXAMPLE}' (--release)..."
CARGO_INCREMENTAL=0 cargo build --release -p astra-app --example "${EXAMPLE}"

rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"
cp "target/release/examples/${EXAMPLE}" "${APP_DIR}/Contents/MacOS/${EXAMPLE}"
chmod +x "${APP_DIR}/Contents/MacOS/${EXAMPLE}"

cat > "${APP_DIR}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>${EXAMPLE}</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${DISPLAY_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

echo "Bundled: ${APP_DIR}"
