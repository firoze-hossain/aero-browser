# Aero Browser Conformance & Benchmark Tools

- `run_conformance.sh`: Runs formatting, strict clippy (`-D warnings`), workspace tests, and `aero-engine`'s `conformance_bench` example (HTML5 parser subset, 1280x720 render latency, SSIM self-check, JS/WebIDL core APIs).
- Run locally:
  ```bash
  bash tools/run_conformance.sh
  ```
