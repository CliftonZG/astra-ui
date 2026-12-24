#!/usr/bin/env bash
# Measures release-mode windowed memory and idle %CPU for an Astra example.
# Uses `footprint` (physical footprint) on macOS when available, `PSS` on Linux, else `ps rss`.
# Usage: ./scripts/bench_windowed.sh [example_name] [idle_wait_secs]
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
WAIT_SECS="${2:-5}"

echo "Building astra-app example '${EXAMPLE}' (--release)..."
CARGO_INCREMENTAL=0 cargo build --release -p astra-app --example "${EXAMPLE}"

BIN="./target/release/examples/${EXAMPLE}"
"${BIN}" &
PID=$!
trap 'kill "${PID}" 2>/dev/null || true' EXIT

sleep "${WAIT_SECS}"

if ! ps -p "${PID}" > /dev/null 2>&1; then
  echo "Process exited before sampling (headless environment?)." >&2
  exit 1
fi

read -r RSS_KB CPU < <(ps -o rss=,%cpu= -p "${PID}")
RSS_MIB=$(awk "BEGIN { printf \"%.1f\", ${RSS_KB} / 1024 }")

EXTRA=""
if command -v footprint >/dev/null 2>&1; then
  FP=$(footprint -p "${PID}" 2>/dev/null | awk -F: '/phys_footprint:/ { gsub(/^[[:space:]]+/, "", $2); print $2; exit }' || true)
  if [[ -n "${FP}" ]]; then
    EXTRA="  phys_footprint=${FP}"
  fi
elif [[ -r "/proc/${PID}/smaps_rollup" ]]; then
  PSS_KB=$(awk '/^Pss:/ { print $2; exit }' "/proc/${PID}/smaps_rollup" || true)
  if [[ -n "${PSS_KB}" ]]; then
    PSS_MIB=$(awk "BEGIN { printf \"%.1f\", ${PSS_KB} / 1024 }")
    EXTRA="  pss_mib=${PSS_MIB}"
  fi
fi

echo "example=${EXAMPLE}  rss_mib=${RSS_MIB}${EXTRA}  idle_cpu_pct=${CPU}%"
