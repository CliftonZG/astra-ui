#!/usr/bin/env bash
# Signs and verifies a macOS `.app` bundle (ad-hoc by default, or with a Developer ID identity).
# Inspired by `tauri-macos-sign`.
# Usage: ./scripts/sign_macos.sh <path/to/App.app> [identity] [entitlements.plist]
set -euo pipefail

APP_PATH="${1:-}"
IDENTITY="${2:--}"
ENTITLEMENTS="${3:-}"

if [[ -z "${APP_PATH}" || ! -d "${APP_PATH}" ]]; then
  echo "Usage: $0 <path/to/App.app> [identity='-'] [entitlements.plist]" >&2
  exit 1
fi

if ! command -v codesign >/dev/null 2>&1; then
  echo "Error: requires macOS 'codesign'." >&2
  exit 1
fi

ARGS=(--force --deep --options runtime --sign "${IDENTITY}")
if [[ "${IDENTITY}" == "-" ]]; then
  # Ad-hoc signing does not use hardened runtime notarization flags by default.
  ARGS=(--force --deep --sign "-")
fi
if [[ -n "${ENTITLEMENTS}" ]]; then
  ARGS+=(--entitlements "${ENTITLEMENTS}")
fi

codesign "${ARGS[@]}" "${APP_PATH}"
codesign --verify --deep --strict --verbose=2 "${APP_PATH}"
echo "Signed and verified: ${APP_PATH}"
