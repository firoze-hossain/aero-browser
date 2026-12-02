# Aero Browser Conformance & Benchmark Tools

- `run_conformance.sh`: Runs formatting, strict clippy (`-D warnings`), workspace tests, `conformance_bench`, and `wpt_html5_runner`.
- `fetch_conformance_suites.sh`: Fetches shallow sparse checkouts of `html5lib-tests`, `wpt` (CSS/DOM subsets), and `test262` into `tools/.cache/` (gitignored).
- Criterion micro-benchmarks: `cargo bench -p aero-engine`.
- Run locally:
  ```bash
  bash tools/run_conformance.sh
  # Optional: fetch external WPT / html5lib / test262 suites
  bash tools/fetch_conformance_suites.sh
  cargo run -p aero-engine --example wpt_html5_runner
  ```
