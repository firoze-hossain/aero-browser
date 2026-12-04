# Security Policy & Vulnerability Disclosure (`SECURITY.md`)

## Reporting a Vulnerability (CVE Process)
Please report security vulnerabilities privately to **security@aero-browser.dev** (do **not** open public GitHub issues for unpatched security bugs).
- **Acknowledgement SLA:** Within 48 hours.
- **Triage & Severity Assessment:** Within 5 business days (CVSS v3.1).
- **Patch & Coordinated Disclosure:** Critical sandbox/memory-safety issues are patched within 14 days; CVE IDs are coordinated with reporters upon release.

## Memory Safety & `unsafe` Audit
Aero Browser is written in **100% Rust**:
- `aero-engine`, `aero-gfx`, `aero-enterprise`, `aero-ui`: Safe Rust for all HTML5, CSS4, DOM, Layout, Network, Shields, and Policy parsing.
- `aero-ipc`: Scoped `unsafe` exclusively for OS kernel syscalls (`prctl`, `seccomp`, `landlock`, `unshare`, `shm_open`, `mmap`, `sandbox_init`, `CreateJobObjectW`).
- `aero-embed`: Scoped `unsafe` at the C ABI (`extern "C"`) boundary (`aero_embed.h`), with null-pointer and length-bounds guards on every entrypoint.

## Continuous Fuzzing (`cargo-fuzz`)
Fuzz targets under `fuzz/fuzz_targets/` continuously exercise the HTML5, CSS4, JSON, and PDF parsers:
```bash
cargo +nightly fuzz run fuzz_html_css_json
```
