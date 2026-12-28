# Aero Browser — Generated CI Verification Report

- **Commit**: `26ec553`
- **Generated At**: 2026-12-28 14:10:10 UTC
- **Generator**: `python3 tools/generate_ci_report.py`

| Check | Result | Details |
|---|---|---|
| `js_perf` | measured | loop3e7=31ms, fib35=149ms, map5e5_prekey=592ms |
| `test262` (`--no-skip-features --sample 200`) | 93.9% | 3843/4094 |
| `real_world_libs` | 17/17 | exit=0 |
| `fetch_unit_tests` | ok | 2 passed, 0 failed |
| `wpt_subsets` | ok | 5 passed, 0 failed |
| `ipc_and_sandbox` | ok | 12 passed, 0 failed |
| `ssim_corpus_gate` | ok | 1 passed, 0 failed |
