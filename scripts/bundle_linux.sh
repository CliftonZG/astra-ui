#!/usr/bin/env bash
# Packages an Astra release binary into a Freedesktop AppDir ready for `appimagetool`.
# Usage: ./scripts/bundle_linux.sh [example_name] [display_name] [categories]
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
DISPLAY_NAME="${2:-Astra App}"
CATEGORIES="${3:-Utility;}"
OUT_DIR="target/bundle"
APP_DIR="${OUT_DIR}/${EXAMPLE}.AppDir"

echo "Building '${EXAMPLE}' (--release)..."
CARGO_INCREMENTAL=0 cargo build --release -p astra-app --example "${EXAMPLE}"

rm -rf "${APP_DIR}"
mkdir -p "${APP_DIR}/usr/bin"
cp "target/release/examples/${EXAMPLE}" "${APP_DIR}/usr/bin/${EXAMPLE}"
chmod +x "${APP_DIR}/usr/bin/${EXAMPLE}"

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
EOF

echo "Bundled AppDir: ${APP_DIR}"
echo "If appimagetool is installed: appimagetool '${APP_DIR}' '${OUT_DIR}/${EXAMPLE}.AppImage'"
