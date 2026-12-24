#!/usr/bin/env bash
# Generates a macOS `.icns` and multi-size PNG icon set from a single square PNG (1024x1024 recommended).
# Inspired by `tauri icon`. Requires macOS `sips` and `iconutil`.
# Usage: ./scripts/generate_icons.sh <source.png> [out_dir]
set -euo pipefail

SRC="${1:-}"
OUT_DIR="${2:-target/icons}"

if [[ -z "${SRC}" || ! -f "${SRC}" ]]; then
  echo "Usage: $0 <source.png> [out_dir]" >&2
  exit 1
fi

if ! command -v sips >/dev/null 2>&1 || ! command -v iconutil >/dev/null 2>&1; then
  echo "Error: requires macOS 'sips' and 'iconutil'." >&2
  exit 1
fi

ICONSET="${OUT_DIR}/AppIcon.iconset"
rm -rf "${ICONSET}"
mkdir -p "${ICONSET}"

for size in 16 32 128 256 512; do
  sips -z "${size}" "${size}" "${SRC}" --out "${ICONSET}/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "${double}" "${double}" "${SRC}" --out "${ICONSET}/icon_${size}x${size}@2x.png" >/dev/null
done

iconutil -c icns "${ICONSET}" -o "${OUT_DIR}/AppIcon.icns"
echo "Generated: ${OUT_DIR}/AppIcon.icns and ${ICONSET}"
