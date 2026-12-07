#!/usr/bin/env python3
"""Update engines/aero-js/docs/JS_STATUS.md from real measured CLI/test outputs."""
import argparse
import datetime
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
STATUS_MD = ROOT / "docs" / "JS_STATUS.md"


def run_cmd(cmd: list[str]) -> str:
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=False)
    return (res.stdout + "\n" + res.stderr).strip()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--skip-bench", action="store_true")
    args = parser.parse_args()

    test_out = run_cmd(["cargo", "test", "--workspace"])
    passed_lines = [ln for ln in test_out.splitlines() if "test result:" in ln]

    bench_lines = []
    if not args.skip_bench:
        bench_out = run_cmd(["cargo", "run", "--release", "-p", "aero-js-cli", "--", "--bench"])
        for ln in bench_out.splitlines():
            if ln.startswith("bench_"):
                bench_lines.append(ln)

    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    content = [
        "# AeroJS Status",
        "",
        f"Last updated: `{now}`",
        "",
        "## Test Results (`cargo test --workspace`)",
        "",
    ]
    for ln in passed_lines:
        content.append(f"- `{ln}`")
    if not passed_lines:
        content.append("- (no test summary captured)")

    content += ["", "## Release Microbenchmarks (`aero-js-cli --bench`)", ""]
    for ln in bench_lines:
        content.append(f"- `{ln}`")
    if not bench_lines:
        content.append("- (skipped)")

    content += [
        "",
        "## Implemented Milestones (M0-M7)",
        "",
        "- M0-M2: 8-byte NaN-boxed `Value`, tracing `GcHeap`, UTF-16/Latin-1/O(1) Rope `JsString`, Shapes + Monomorphic ICs, Lexer/Parser/Compiler/Register VM",
        "- M3-M4: `Symbol`, `BigInt`, `Promise` + `JobQueue` microtasks, `async`/`await`, ES Modules (`import`/`export` + namespace linking)",
        "- M5: `RegExp` backtracking VM, `JSON.parse`/`stringify`, `Proxy` + `Reflect`, `Map`/`Set`/`WeakMap`/`WeakSet`, `Date`, `Intl`",
        "- M6-M7: Source-hash bytecode cache + snapshot header, Baseline x86_64 native JIT (`sys_mmap` on Linux x86_64)",
        "",
    ]
    STATUS_MD.write_text("\n".join(content), encoding="utf-8")
    print(f"Updated {STATUS_MD}")


if __name__ == "__main__":
    main()
