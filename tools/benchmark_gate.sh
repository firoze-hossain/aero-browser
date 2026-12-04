#!/usr/bin/env bash
set -euo pipefail

cargo build --release -p aero-app
BIN="target/release/aero"

START_NS=$(date +%s%N)
"$BIN" --headless >/dev/null
END_NS=$(date +%s%N)
ELAPSED_MS=$(( (END_NS - START_NS) / 1000000 ))

RSS_KB=$(/usr/bin/time -f "%M" "$BIN" --headless 2>&1 >/dev/null | tail -n 1 || echo "0")
echo "Cold start (--headless): ${ELAPSED_MS} ms"
echo "Peak RSS (--headless):   ${RSS_KB} KB"
