#!/usr/bin/env bash
# Packages an Astra binary into a Freedesktop AppDir ready for `appimagetool` (with optional icon & SHA-256).
# Usage: ./scripts/bundle_linux.sh [example_name] [display_name] [categories] [icon_png]
# Env:   PROFILE=release-hardened
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
DISPLAY_NAME="${2:-Astra App}"
CATEGORIES="${3:-Utility;}"
ICON_PNG="${4:-${ICON_PATH:-}}"
PROFILE="${PROFILE:-release-hardened}"
OUT_DIR="target/bundle"
APP_DIR="${OUT_DIR}/${EXAMPLE}.AppDir"

echo "Building '${EXAMPLE}' (--profile ${PROFILE})..."
CARGO_INCREMENTAL=0 cargo build --profile "${PROFILE}" -p astra-app --example "${EXAMPLE}"

BIN_SRC="target/${PROFILE}/examples/${EXAMPLE}"
if [[ ! -f "${BIN_SRC}" ]]; then
  echo "Error: expected binary not found at ${BIN_SRC}" >&2
  exit 1
fi

rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/usr/bin"
install -m 0755 "${BIN_SRC}" "${APP_DIR}/usr/bin/${EXAMPLE}"

ICON_LINE=""
if [[ -n "${ICON_PNG}" && -f "${ICON_PNG}" ]]; then
  cp "${ICON_PNG}" "${APP_DIR}/${EXAMPLE}.png"
  cp "${ICON_PNG}" "${APP_DIR}/.DirIcon"
  ICON_LINE="Icon=${EXAMPLE}"
elif [[ -n "${ICON_PNG}" ]]; then
  echo "WARN: icon file not found at '${ICON_PNG}', continuing without icon." >&2
fi

cat > "${APP_DIR}/AppRun" <<EOF
#!/usr/bin/env sh
HERE="\$(dirname "\$(readlink -f "\$0")")"
exec "\${HERE}/usr/bin/${EXAMPLE}" "\$@"
EOF
chmod +x "${APP_DIR}/AppRun"

cat > "${APP_DIR}/${EXAMPLE}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${DISPLAY_NAME}
Exec=${EXAMPLE}
Terminal=false
Categories=${CATEGORIES}
${ICON_LINE}
EOF

if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "${APP_DIR}/usr/bin/${EXAMPLE}" > "${APP_DIR}.binary.sha256"
  echo "SHA-256 manifest: ${APP_DIR}.binary.sha256"
fi

echo "Bundled AppDir: ${APP_DIR}"
echo "If appimagetool is installed: appimagetool '${APP_DIR}' '${OUT_DIR}/${EXAMPLE}.AppImage'"
