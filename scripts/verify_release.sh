#!/usr/bin/env bash
# Audits a compiled Astra release binary for basic hardening/RE-resistance properties
# and optionally writes a SHA256SUMS manifest for all artifacts in a directory.
# Usage: ./scripts/verify_release.sh <binary_path> [out_sha256_file]
set -euo pipefail

BIN="${1:-}"
OUT_SHA="${2:-}"

if [[ -z "${BIN}" || ! -f "${BIN}" ]]; then
  echo "Usage: $0 <binary_path> [out_sha256_file]" >&2
  exit 1
fi

echo "==> Inspecting: ${BIN}"
ls -lh "${BIN}"
file "${BIN}" || true

if command -v nm >/dev/null 2>&1; then
  if nm "${BIN}" >/dev/null 2>&1; then
    SYM_COUNT="$(nm "${BIN}" 2>/dev/null | wc -l | tr -d ' ')"
    echo "WARN: symbol table present (${SYM_COUNT} symbols); use --profile release-hardened to strip."
  else
    echo "OK: symbol table stripped."
  fi
fi

if command -v readelf >/dev/null 2>&1; then
  HDR="$(readelf -h "${BIN}" 2>/dev/null || true)"
  if echo "${HDR}" | grep -q "DYN ("; then
    echo "OK: PIE/ASLR enabled (ET_DYN)."
  else
    echo "WARN: binary is not ET_DYN (check PIE linker flags)."
  fi
  PHDR="$(readelf -lW "${BIN}" 2>/dev/null || true)"
  if echo "${PHDR}" | grep -q "GNU_STACK.*RWE"; then
    echo "WARN: executable stack detected!"
  else
    echo "OK: non-executable stack (NX)."
  fi
  if echo "${PHDR}" | grep -q "GNU_RELRO"; then
    echo "OK: RELRO enabled."
  fi
fi

if command -v sha256sum >/dev/null 2>&1; then
  HASH="$(sha256sum "${BIN}")"
  echo "SHA-256: ${HASH}"
  if [[ -n "${OUT_SHA}" ]]; then
    echo "${HASH}" > "${OUT_SHA}"
    echo "Wrote manifest: ${OUT_SHA}"
  fi
fi
