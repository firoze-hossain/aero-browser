#!/usr/bin/env python3
"""Step 1: Ground-truth gate runner generating docs/GATES_LATEST.md and docs/GATES_LATEST.json."""

import argparse
import datetime
import functools
import http.server
import json
import os
import re
import shutil
import socketserver
import statistics
import subprocess
import sys
import tempfile
import threading

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
JS_CLI = os.path.join(ROOT, "engines", "aero-js", "target", "release", "aero-js-cli")
AERO_BIN = os.path.join(ROOT, "target", "release", "aero")


def run_cmd(cmd, env=None, timeout=240):
    merged = os.environ.copy()
    if env:
        merged.update(env)
    p = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=merged, timeout=timeout)
    return p.returncode, p.stdout + "\n" + p.stderr


def run_vite_tla_fixture():
    if not os.path.exists(AERO_BIN):
        return {"status": "MISSING_BIN", "passed": False, "details": "target/release/aero not built"}
    src_dir = os.path.join(ROOT, "real_site_repros", "vite_module_tla")
    with tempfile.TemporaryDirectory() as tmp:
        vite_dir = os.path.join(tmp, "vite")
        shutil.copytree(src_dir, vite_dir)
        handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=tmp)
        class QuietHandler(http.server.SimpleHTTPRequestHandler):
            def __init__(self, *a, **kw):
                super().__init__(*a, directory=tmp, **kw)
            def log_message(self, *a):
                pass
        with socketserver.TCPServer(("127.0.0.1", 0), QuietHandler) as httpd:
            port = httpd.server_address[1]
            t = threading.Thread(target=httpd.serve_forever, daemon=True)
            t.start()
            layout_out = os.path.join(tmp, "layout.txt")
            try:
                rc, out = run_cmd([
                    AERO_BIN,
                    "--trace-url", f"http://127.0.0.1:{port}/vite/index.html",
                    "--dump-layout", layout_out,
                ], timeout=30)
            finally:
                httpd.shutdown()
            layout_txt = open(layout_out).read() if os.path.exists(layout_out) else ""
            has_h1 = "<h1>" in layout_txt and "Hello world" in layout_txt
            return {
                "status": "PASS" if (rc == 0 and has_h1) else "FAIL",
                "passed": bool(rc == 0 and has_h1),
                "details": "<h1>Hello world</h1> rendered" if has_h1 else "#app empty (TLA after fetch not resumed)",
            }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--live-50", action="store_true", help="Re-run live 50-site capture instead of recomputing from disk")
    args = ap.parse_args()

    sha = subprocess.check_output(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, text=True).strip()
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")

    gates = {}

    # 1. engine_repros.js
    repros_js = os.path.join(ROOT, "real_site_repros", "engine_repros.js")
    if os.path.exists(JS_CLI):
        rc, out = run_cmd([JS_CLI, repros_js], timeout=60)
        fails = [ln.strip() for ln in out.splitlines() if ln.startswith("FAIL ")]
        all_pass = "ALL PASS" in out and rc == 0
        gates["engine_repros"] = {
            "status": "PASS" if all_pass else "FAIL",
            "passed": all_pass,
            "fail_count": len(fails),
            "details": "15/15 PASS" if all_pass else f"{len(fails)} failed ({'; '.join(fails[:3])})",
        }
    else:
        gates["engine_repros"] = {"status": "MISSING_BIN", "passed": False, "details": "aero-js-cli not built"}

    # 2. vite_module_tla
    gates["vite_module_tla"] = run_vite_tla_fixture()

    # 3. fetchfix (26-case Chromium battery) + aero-js-bridge fetch tests
    rc, out = run_cmd(["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "step1_"], timeout=180)
    m1 = re.search(r"test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed", out)
    rc2, out2 = run_cmd(["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "step2_"], timeout=180)
    m2 = re.search(r"test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed", out2)
    p1, f1 = (int(m1.group(2)), int(m1.group(3))) if m1 else (0, 1)
    p2, f2 = (int(m2.group(2)), int(m2.group(3))) if m2 else (0, 1)
    ff_cmp = os.path.join(ROOT, "tools", "fetchfix", "cmp.py")
    rc_ff, out_ff = run_cmd(["python3", ff_cmp], timeout=120) if os.path.exists(ff_cmp) else (1, "")
    m_ff = re.search(r"FETCHFIX:\s+(\d+)/(\d+)", out_ff)
    ff_p, ff_t = (int(m_ff.group(1)), int(m_ff.group(2))) if m_ff else (0, 26)
    gates["fetch_battery"] = {
        "status": "PASS" if (rc == 0 and rc2 == 0 and f1 + f2 == 0 and rc_ff == 0 and ff_p == ff_t) else "FAIL",
        "passed": bool(rc == 0 and rc2 == 0 and f1 + f2 == 0 and rc_ff == 0 and ff_p == ff_t),
        "details": f"fetchfix {ff_p}/{ff_t} + bridge {p1 + p2} passed, {f1 + f2} failed",
    }

    # 3c. cssbat (CSS fidelity battery)
    rc_css, out_css = run_cmd(["cargo", "test", "--release", "-p", "aero-engine", "--test", "css_fidelity_battery"], timeout=180)
    m_css = re.search(r"test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed", out_css)
    pc, fc = (int(m_css.group(2)), int(m_css.group(3))) if m_css else (0, 1)
    gates["cssbat"] = {
        "status": "PASS" if (rc_css == 0 and pc >= 1 and fc == 0) else "FAIL",
        "passed": bool(rc_css == 0 and pc >= 1 and fc == 0),
        "details": f"{pc} passed, {fc} failed",
    }

    # 3b. P1 input_events_battery (exact Chromium 29-event match)
    rc_inp, out_inp = run_cmd(["cargo", "test", "--release", "-p", "aero-js-bridge", "--lib", "p1_input_events_battery_exact_chromium_match"], timeout=180)
    m_inp = re.search(r"test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed", out_inp)
    pi, fi = (int(m_inp.group(2)), int(m_inp.group(3))) if m_inp else (0, 1)
    gates["input_events_battery"] = {
        "status": "PASS" if (rc_inp == 0 and pi >= 1 and fi == 0) else "FAIL",
        "passed": bool(rc_inp == 0 and pi >= 1 and fi == 0),
        "details": f"{pi} passed, {fi} failed (29/29 Chromium events)",
    }

    # 4. 17 real-world JS libs
    libs_sh = os.path.join(ROOT, "engines", "aero-js", "tests", "real_world", "run_real_world_libs.sh")
    if os.path.exists(libs_sh) and os.path.exists(JS_CLI):
        rc, out = run_cmd(["bash", libs_sh, JS_CLI], timeout=120)
        m = re.search(r"REAL-WORLD LIBS:\s+(\d+)/(\d+)", out)
        p, t = (int(m.group(1)), int(m.group(2))) if m else (0, 17)
        gates["real_world_libs"] = {
            "status": "PASS" if (rc == 0 and p == t) else "FAIL",
            "passed": bool(rc == 0 and p == t),
            "details": f"{p}/{t}",
        }

    # 5. test262 (--no-skip-features --sample 200)
    t262 = os.path.join(ROOT, "tools", "test262_aero.py")
    if os.path.exists(t262):
        rc, out = run_cmd(["python3", t262, "--no-skip-features", "--sample", "200"], timeout=240)
        m = re.search(r"TOTAL:\s+(\d+)/(\d+)\s+\(([\d.]+)%\)", out)
        p, t, pct = (int(m.group(1)), int(m.group(2)), float(m.group(3))) if m else (0, 0, 0.0)
        gates["test262_sample200"] = {
            "status": "PASS" if pct >= 95.0 else "FAIL",
            "passed": pct >= 95.0,
            "pct": pct,
            "details": f"{p}/{t} ({pct}%)",
        }

    # 6. js_perf (plain loop3e7 + loop_let + fib35 + map5e5)
    if os.path.exists(JS_CLI):
        rc, out = run_cmd([
            JS_CLI, "-e",
            "function loop_plain(n){let s=0;for(let i=0;i<n;i++)s+=i;return s;}"
            "function loop_let(n){let s=0;for(let i=0;i<n;i++)s+=(i&7);return s;}"
            "function fib(n){if(n<=1)return n;return fib(n-1)+fib(n-2);}"
            "let t0=Date.now();let r0=loop_plain(30000000);let t0b=Date.now();"
            "let r1=loop_let(30000000);let t1=Date.now();"
            "let r2=fib(35);let t2=Date.now();"
            "let m=new Map();let keys=[];for(let i=0;i<500000;i++)keys.push('k'+i);"
            "let t3=Date.now();for(let i=0;i<500000;i++)m.set(keys[i],i);"
            "let sum=0;for(let i=0;i<500000;i++)sum+=m.get(keys[i]);let t4=Date.now();"
            "console.log(JSON.stringify({loop3e7_plain_ms:t0b-t0,loop3e7_let_ms:t1-t0b,fib35_ms:t2-t1,map5e5_prekey_ms:t4-t3}));"
        ], timeout=60)
        m = re.search(r"\{.*\}", out)
        jp = json.loads(m.group(0)) if m else {}
        plain_ms = jp.get("loop3e7_plain_ms", 99999)
        gates["js_perf"] = {
            "status": "PASS" if plain_ms <= 150 else "FAIL",
            "passed": plain_ms <= 150,
            **jp,
            "details": f"loop3e7_plain={jp.get('loop3e7_plain_ms')}ms, loop3e7_let={jp.get('loop3e7_let_ms')}ms, fib35={jp.get('fib35_ms')}ms, map5e5={jp.get('map5e5_prekey_ms')}ms",
        }

    # 7. 50-site corpus
    cap_cmd = ["python3", os.path.join(ROOT, "tools", "capture_50_sites.py"), "--limit", "50"]
    if not args.live_50:
        cap_cmd.append("--recompute-from-disk")
    rc, out = run_cmd(cap_cmd, timeout=2400)
    report_path = os.path.join(ROOT, "tools", "corpus_50", "report.json")
    sites = json.load(open(report_path)) if os.path.exists(report_path) else []
    measurable = [r for r in sites if r.get("measurable")]
    mean_ssim = round(sum(r["ssim"] for r in measurable) / len(measurable), 4) if measurable else 0.0
    blanks = sum(1 for r in sites if r.get("blank_ratio", 1.0) >= 0.90)
    top25_err = sum(1 for r in sites[:25] if r.get("js_errors", 0) > 0)
    ttis = [r["tti_ms"] for r in sites if isinstance(r.get("tti_ms"), (int, float))]
    med_tti = round(statistics.median(ttis), 1) if ttis else None
    sites_gt_10s = sum(1 for t in ttis if t > 10000.0)
    corpus_pass = (mean_ssim >= 0.90 and blanks == 0 and top25_err == 0)
    gates["corpus_50"] = {
        "status": "PASS" if corpus_pass else "FAIL",
        "passed": corpus_pass,
        "total": len(sites),
        "measurable": len(measurable),
        "unmeasurable": len(sites) - len(measurable),
        "mean_ssim": mean_ssim,
        "blank_pages": blanks,
        "top25_with_js_errors": top25_err,
        "median_tti_ms": med_tti,
        "sites_gt_10s": sites_gt_10s,
        "details": f"measurable={len(measurable)}/{len(sites)}, mean_ssim={mean_ssim}, blank={blanks}, top25_js_err={top25_err}, median_tti={med_tti}ms",
    }

    doc = {"commit": sha, "generated_at": now, "gates": gates, "sites": sites}
    with open(os.path.join(ROOT, "docs", "GATES_LATEST.json"), "w") as f:
        json.dump(doc, f, indent=2)

    lines = [
        "# Aero Browser — Ground-Truth Gates Report",
        "",
        f"- **Commit**: `{sha}`",
        f"- **Generated At**: {now}",
        "- **Generator**: `bash tools/run_all_gates.sh`",
        "",
        "## Gate Summary",
        "",
        "| Gate | Status | Measured | Target |",
        "|---|---|---|---|",
        f"| `engine_repros.js` | {gates['engine_repros']['status']} | {gates['engine_repros']['details']} | 15/15 PASS |",
        f"| `vite_module_tla` | {gates['vite_module_tla']['status']} | {gates['vite_module_tla']['details']} | `<h1>Hello world</h1>` rendered |",
        f"| `fetch_battery` | {gates['fetch_battery']['status']} | {gates['fetch_battery']['details']} | fetchfix 26/26, 0 failed |",
        f"| `cssbat` | {gates.get('cssbat', {}).get('status', 'SKIP')} | {gates.get('cssbat', {}).get('details', '-')} | 0 failed |",
        f"| `input_events_battery` | {gates.get('input_events_battery', {}).get('status', 'SKIP')} | {gates.get('input_events_battery', {}).get('details', '-')} | 29/29 Chromium events |",
        f"| `real_world_libs` | {gates.get('real_world_libs', {}).get('status', 'SKIP')} | {gates.get('real_world_libs', {}).get('details', '-')} | 17/17 |",
        f"| `test262_sample200` | {gates.get('test262_sample200', {}).get('status', 'SKIP')} | {gates.get('test262_sample200', {}).get('details', '-')} | >= 95.0% |",
        f"| `js_perf` | {gates.get('js_perf', {}).get('status', 'SKIP')} | {gates.get('js_perf', {}).get('details', '-')} | loop3e7_plain <= 150ms |",
        f"| `corpus_50` | {gates['corpus_50']['status']} | {gates['corpus_50']['details']} | mean_ssim >= 0.90, blank=0, top25_err=0 |",
        "",
        "## 50-Site Breakdown (`tools/corpus_50/report.json`)",
        "",
        "| Site | Measurable | SSIM | Blank | Chromium Blank | TTI (ms) | JS Errors | First JS Error |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for r in sites:
        meas = "yes" if r.get("measurable") else f"no ({r.get('unmeasurable_reason')})"
        tti = f"{r['tti_ms']:.0f}" if isinstance(r.get("tti_ms"), (int, float)) else "timeout"
        err = (r.get("first_js_exception") or "").replace("|", "\\|")[:80]
        lines.append(
            f"| `{r['id']}` | {meas} | {r.get('ssim', 0.0):.4f} | {r.get('blank_ratio', 1.0):.2f} | {r.get('chromium_blank_ratio', 1.0):.2f} | {tti} | {r.get('js_errors', -1)} | {err} |"
        )

    md_path = os.path.join(ROOT, "docs", "GATES_LATEST.md")
    with open(md_path, "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"Wrote {md_path}")


if __name__ == "__main__":
    main()
