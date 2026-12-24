#!/usr/bin/env bash
# Packages a macOS `.app` bundle into a compressed distributable `.dmg` disk image.
# Inspired by `tauri-bundler`. Requires macOS `hdiutil`.
# Usage: ./scripts/bundle_dmg.sh <path/to/App.app> [out.dmg] [volume_name]
set -euo pipefail

APP_PATH="${1:-}"
if [[ -z "${APP_PATH}" || ! -d "${APP_PATH}" ]]; then
  echo "Usage: $0 <path/to/App.app> [out.dmg] [volume_name]" >&2
  exit 1
fi

if ! command -v hdiutil >/dev/null 2>&1; then
  echo "Error: requires macOS 'hdiutil'." >&2
  exit 1
fi

APP_NAME="$(basename "${APP_PATH}" .app)"
OUT_DMG="${2:-target/bundle/${APP_NAME}.dmg}"
VOL_NAME="${3:-${APP_NAME}}"
STAGING="$(mktemp -d)"
trap 'rm -rf "${STAGING}"' EXIT

cp -R "${APP_PATH}" "${STAGING}/"
ln -s /Applications "${STAGING}/Applications"

mkdir -p "$(dirname "${OUT_DMG}")"
rm -f "${OUT_DMG}"
hdiutil create -volname "${VOL_NAME}" -srcfolder "${STAGING}" -ov -format UDZO "${OUT_DMG}" >/dev/null
echo "Created DMG: ${OUT_DMG}"
