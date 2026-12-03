#!/usr/bin/env bash
set -euo pipefail

echo "[1/4] Checking formatting..."
cargo fmt --all -- --check

echo "[2/4] Running workspace clippy..."
cargo clippy --workspace --all-targets -- -D warnings

echo "[3/4] Running workspace unit & integration tests..."
cargo test --workspace

echo "[4/5] Running Aero conformance & benchmark harness..."
cargo run -p aero-engine --example conformance_bench

echo "[5/6] Running Aero external conformance runner (uses tools/.cache if fetched)..."
cargo run -p aero-engine --example wpt_html5_runner -- --enforce-thresholds

echo "[6/6] Running Phase 4 4K@60fps & 1080p@120Hz compositor frame-time gate..."
cargo run --release -p aero-gfx --example compositor_4k_gate
