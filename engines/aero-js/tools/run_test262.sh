#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
T262_DIR="${1:-$ROOT/tests/test262/test/language/expressions}"

if [ ! -d "$T262_DIR" ]; then
  echo "test262 not found at $T262_DIR; run ./tools/fetch_test262.sh first" >&2
  exit 1
fi

cargo run --release -p aero-js-cli -- --test262 "$T262_DIR"
