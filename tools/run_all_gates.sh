#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

if [[ ! -x "engines/aero-js/target/release/aero-js-cli" ]] || [[ "${1:-}" == "--build" ]]; then
  cargo build --release --manifest-path engines/aero-js/Cargo.toml --bin aero-js-cli
fi
if [[ ! -x "target/release/aero" ]] || [[ "${1:-}" == "--build" ]]; then
  cargo build --release --bin aero
fi

EXTRA_ARGS=()
if [[ "${1:-}" == "--live-50" ]] || [[ "${2:-}" == "--live-50" ]]; then
  EXTRA_ARGS+=("--live-50")
fi

python3 tools/generate_gates_report.py "${EXTRA_ARGS[@]}"
python3 tools/verify_gates_honesty.py
