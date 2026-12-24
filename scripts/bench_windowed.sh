#!/usr/bin/env bash
# Measures release-mode windowed RSS (MiB) and idle %CPU for an Astra example.
# Usage: ./scripts/bench_windowed.sh [example_name] [idle_wait_secs]
set -euo pipefail

EXAMPLE="${1:-hello_astra}"
WAIT_SECS="${2:-3}"

echo "Building astra-app example '${EXAMPLE}' (--release)..."
CARGO_INCREMENTAL=0 cargo build --release -p astra-app --example "${EXAMPLE}"

BIN="./target/release/examples/${EXAMPLE}"
"${BIN}" &
PID=$!
trap 'kill "${PID}" 2>/dev/null || true' EXIT

sleep "${WAIT_SECS}"

if ps -p "${PID}" > /dev/null 2>&1; then
  read -r RSS_KB CPU < <(ps -o rss=,%cpu= -p "${PID}")
  RSS_MIB=$(awk "BEGIN { printf \"%.1f\", ${RSS_KB} / 1024 }")
  echo "example=${EXAMPLE}  rss_mib=${RSS_MIB}  idle_cpu_pct=${CPU}%"
else
  echo "Process exited before sampling (headless environment?)." >&2
  exit 1
fi
