#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "=== AeroJS Release Benchmark ==="
cargo run --release -p aero-js-cli -- --bench
