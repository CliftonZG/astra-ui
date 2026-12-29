#!/usr/bin/env bash
# Packages an Astra binary into a runnable macOS `.app` bundle (with optional icon, signing, and SHA-256).
# Usage: ./scripts/bundle_macos.sh [example_name] [bundle_id] [display_name] [icon_icns]
# Env:   VERSION=0.1.0  PROFILE=release-hardened  SIGN_IDENTITY=...  ENTITLEMENTS=scripts/entitlements.macos.plist
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
BUNDLE_ID="${2:-dev.astra.${EXAMPLE}}"
DISPLAY_NAME="${3:-Astra App}"
ICON_ICNS="${4:-${ICON_PATH:-}}"
VERSION="${VERSION:-0.1.0}"
PROFILE="${PROFILE:-release-hardened}"
SIGN_IDENTITY="${SIGN_IDENTITY:-}"
ENTITLEMENTS="${ENTITLEMENTS:-scripts/entitlements.macos.plist}"
OUT_DIR="target/bundle"
APP_DIR="${OUT_DIR}/${DISPLAY_NAME}.app"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

echo "Building '${EXAMPLE}' (--profile ${PROFILE})..."
CARGO_INCREMENTAL=0 cargo build --profile "${PROFILE}" -p astra-app --example "${EXAMPLE}"

BIN_SRC="target/${PROFILE}/examples/${EXAMPLE}"
if [[ ! -f "${BIN_SRC}" ]]; then
  echo "Error: expected binary not found at ${BIN_SRC}" >&2
  exit 1
fi

rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/Contents/MacOS" "${APP_DIR}/Contents/Resources"
cp "${BIN_SRC}" "${APP_DIR}/Contents/MacOS/${EXAMPLE}"
chmod +x "${APP_DIR}/Contents/MacOS/${EXAMPLE}"

ICON_PLIST=""
if [[ -n "${ICON_ICNS}" && -f "${ICON_ICNS}" ]]; then
  cp "${ICON_ICNS}" "${APP_DIR}/Contents/Resources/AppIcon.icns"
  ICON_PLIST=$'  <key>CFBundleIconFile</key>\n  <string>AppIcon</string>'
elif [[ -n "${ICON_ICNS}" ]]; then
  echo "WARN: icon file not found at '${ICON_ICNS}', continuing without icon." >&2
fi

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
${ICON_PLIST}
</dict>
</plist>
EOF

if [[ -n "${SIGN_IDENTITY}" && -x "${SCRIPT_DIR}/sign_macos.sh" ]]; then
  if [[ -f "${ENTITLEMENTS}" ]]; then
    "${SCRIPT_DIR}/sign_macos.sh" "${APP_DIR}" "${SIGN_IDENTITY}" "${ENTITLEMENTS}"
  else
    "${SCRIPT_DIR}/sign_macos.sh" "${APP_DIR}" "${SIGN_IDENTITY}"
  fi
fi

if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "${APP_DIR}/Contents/MacOS/${EXAMPLE}" > "${APP_DIR}.binary.sha256"
  echo "SHA-256 manifest: ${APP_DIR}.binary.sha256"
elif command -v shasum >/dev/null 2>&1; then
  shasum -a 256 "${APP_DIR}/Contents/MacOS/${EXAMPLE}" > "${APP_DIR}.binary.sha256"
  echo "SHA-256 manifest: ${APP_DIR}.binary.sha256"
fi

echo "Bundled: ${APP_DIR}"
