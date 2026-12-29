#!/usr/bin/env bash
# Builds an Astra binary and packages it into a Debian/Ubuntu `.deb` installer.
# Usage: ./scripts/bundle_deb.sh [example_name] [display_name] [version] [maintainer]
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
DISPLAY_NAME="${2:-Astra App}"
VERSION="${3:-0.1.0}"
MAINTAINER="${4:-Astra Developers <dev@astra.local>}"
PROFILE="${PROFILE:-release-hardened}"
PKG_NAME="$(echo "${EXAMPLE}" | tr '_' '-' | tr '[:upper:]' '[:lower:]')"
ARCH="$(dpkg --print-architecture 2>/dev/null || uname -m)"
OUT_DIR="target/bundle"
STAGE_DIR="${OUT_DIR}/${PKG_NAME}_${VERSION}_${ARCH}"
DEB_PATH="${STAGE_DIR}.deb"

echo "Building '${EXAMPLE}' (--profile ${PROFILE})..."
CARGO_INCREMENTAL=0 cargo build --profile "${PROFILE}" -p astra-app --example "${EXAMPLE}"

BIN_SRC="target/${PROFILE}/examples/${EXAMPLE}"
if [[ ! -f "${BIN_SRC}" ]]; then
  echo "Error: expected binary not found at ${BIN_SRC}" >&2
  exit 1
fi

rm -rf "${STAGE_DIR}" "${DEB_PATH}"
mkdir -p "${STAGE_DIR}/DEBIAN" "${STAGE_DIR}/usr/bin" "${STAGE_DIR}/usr/share/applications"

install -m 0755 "${BIN_SRC}" "${STAGE_DIR}/usr/bin/${PKG_NAME}"

cat > "${STAGE_DIR}/usr/share/applications/${PKG_NAME}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=${DISPLAY_NAME}
Exec=/usr/bin/${PKG_NAME}
Terminal=false
Categories=Utility;
EOF

INSTALLED_KB="$(du -sk "${STAGE_DIR}/usr" | awk '{print $1}')"
cat > "${STAGE_DIR}/DEBIAN/control" <<EOF
Package: ${PKG_NAME}
Version: ${VERSION}
Section: utils
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${INSTALLED_KB}
Maintainer: ${MAINTAINER}
Description: ${DISPLAY_NAME}
 Native Rust desktop application built with Astra UI (${PROFILE} profile).
EOF

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "Error: 'dpkg-deb' is required to create .deb packages." >&2
  exit 1
fi

dpkg-deb --build --root-owner-group "${STAGE_DIR}" "${DEB_PATH}"
sha256sum "${DEB_PATH}" > "${DEB_PATH}.sha256"
echo "Created installer: ${DEB_PATH}"
echo "SHA-256 manifest:  ${DEB_PATH}.sha256"
