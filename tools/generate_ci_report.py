#!/usr/bin/env python3
"""Step 12: Generate honest CI conformance & performance report from real test runs."""

import datetime
import json
import os
import re
import subprocess
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))


def run_cmd(cmd, env=None, timeout=180):
    merged_env = os.environ.copy()
    if env:
        merged_env.update(env)
    p = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=merged_env, timeout=timeout)
    return p.returncode, p.stdout + "\n" + p.stderr


def main():
    sha = subprocess.check_output(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, text=True).strip()
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")

    report = {
        "commit": sha,
        "generated_at": now,
        "checks": {},
    }

    # 1. JS Microbenchmarks
    js_cli = os.path.join(ROOT, "engines", "aero-js", "target", "release", "aero-js-cli")
    if os.path.exists(js_cli):
        rc, out = run_cmd([
            js_cli, "-e",
            "function loop_plain(n){let s=0;for(let i=0;i<n;i++)s+=i;return s;}"
            "function loop_let(n){let s=0;for(let i=0;i<n;i++)s+=(i&7);return s;}"
            "function fib(n){if(n<=1)return n;return fib(n-1)+fib(n-2);}"
            "let t0=Date.now();let r0=loop_plain(30000000);let t0b=Date.now();"
            "let r1=loop_let(30000000);let t1=Date.now();"
            "let r2=fib(35);let t2=Date.now();"
            "let m=new Map();let keys=[];for(let i=0;i<500000;i++)keys.push('k'+i);"
            "let t3=Date.now();for(let i=0;i<500000;i++)m.set(keys[i],i);"
            "let sum=0;for(let i=0;i<500000;i++)sum+=m.get(keys[i]);let t4=Date.now();"
            "console.log(JSON.stringify({loop3e7_plain_ms:t0b-t0,loop3e7_ms:t1-t0b,fib35_ms:t2-t1,map5e5_prekey_ms:t4-t3}));"
        ])
        m = re.search(r"\{.*\}", out)
        report["checks"]["js_perf"] = json.loads(m.group(0)) if m else {"rc": rc}

    # 2. Test262 (unskipped sample 200)
    t262 = os.path.join(ROOT, "tools", "test262_aero.py")
    if os.path.exists(t262):
        rc, out = run_cmd(["python3", t262, "--no-skip-features", "--sample", "200"], timeout=180)
        m = re.search(r"TOTAL:\s+(\d+)/(\d+)\s+\(([\d.]+)%\)", out)
        report["checks"]["test262_sample200"] = {
            "rc": rc,
            "passed": int(m.group(1)) if m else 0,
            "total": int(m.group(2)) if m else 0,
            "pct": float(m.group(3)) if m else 0.0,
        }

    # 3. Real-world JS libs (17 libs)
    libs_sh = os.path.join(ROOT, "engines", "aero-js", "tests", "real_world", "run_real_world_libs.sh")
    if os.path.exists(libs_sh) and os.path.exists(js_cli):
        rc, out = run_cmd(["bash", libs_sh, js_cli], timeout=120)
        m = re.search(r"REAL-WORLD LIBS:\s+(\d+)/(\d+)", out)
        report["checks"]["real_world_libs"] = {
            "rc": rc,
            "passed": int(m.group(1)) if m else 0,
            "total": int(m.group(2)) if m else 0,
        }

    # 4. Bridge fetch + WPT + IPC + SSIM cargo tests
    for name, cmd in [
        ("fetch_unit_tests", ["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "step1_"]),
        ("wpt_subsets", ["cargo", "test", "--release", "-p", "aero-js-bridge", "--test", "wpt_web_platform_subsets", "--", "wpt_step6_", "wpt_custom_elements", "wpt_mutation_observer", "wpt_history_popstate", "day3_mse"]),
        ("ipc_and_sandbox", ["cargo", "test", "--release", "-p", "aero-ipc", "--test", "ipc_and_sandbox_tests"]),
        ("ssim_corpus_gate", ["cargo", "test", "--release", "-p", "aero-engine", "--lib", "test_step6_corpus_ssim_gates"]),
    ]:
        rc, out = run_cmd(cmd, timeout=240)
        m = re.search(r"test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed", out)
        report["checks"][name] = {
            "rc": rc,
            "status": m.group(1) if m else ("ok" if rc == 0 else "failed"),
            "passed": int(m.group(2)) if m else 0,
            "failed": int(m.group(3)) if m else 0,
        }

    json_path = os.path.join(ROOT, "docs", "CI_REPORT.json")
    with open(json_path, "w") as f:
        json.dump(report, f, indent=2)

    md_lines = [
        "# Aero Browser — Generated CI Verification Report",
        "",
        f"- **Commit**: `{sha}`",
        f"- **Generated At**: {now}",
        "- **Generator**: `python3 tools/generate_ci_report.py`",
        "",
        "| Check | Result | Details |",
        "|---|---|---|",
    ]
    for k, v in report["checks"].items():
        if k == "js_perf":
            md_lines.append(f"| `js_perf` | measured | loop3e7_plain={v.get('loop3e7_plain_ms')}ms, loop3e7_let={v.get('loop3e7_ms')}ms, fib35={v.get('fib35_ms')}ms, map5e5_prekey={v.get('map5e5_prekey_ms')}ms |")
        elif k == "test262_sample200":
            md_lines.append(f"| `test262` (`--no-skip-features --sample 200`) | {v.get('pct')}% | {v.get('passed')}/{v.get('total')} |")
        elif k == "real_world_libs":
            md_lines.append(f"| `real_world_libs` | {v.get('passed')}/{v.get('total')} | exit={v.get('rc')} |")
        else:
            md_lines.append(f"| `{k}` | {v.get('status')} | {v.get('passed')} passed, {v.get('failed')} failed |")

    md_path = os.path.join(ROOT, "docs", "CI_REPORT.md")
    with open(md_path, "w") as f:
        f.write("\n".join(md_lines) + "\n")
    print("\n".join(md_lines))


if __name__ == "__main__":
    main()
