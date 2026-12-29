#!/usr/bin/env python3
"""Step 8: 50-Site Real-Site Harness (Chromium goldens vs Aero trace/layout/SSIM/blank-ratio)."""

import argparse
import base64
import json
import os
import re
import shutil
import statistics
import subprocess
import sys
import urllib.request
from PIL import Image

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
SITES_JSON = os.path.join(ROOT, "tools", "sites_50.json")
OUT_DIR = os.path.join(ROOT, "tools", "corpus_50")
FAILED_SCRIPTS_DIR = os.path.join(OUT_DIR, "failed_scripts")
AERO_BIN = os.path.join(ROOT, "target", "release", "aero")


def find_chromium():
    for name in ("brave-browser", "chromium", "chromium-browser", "google-chrome"):
        p = shutil.which(name)
        if p:
            return p
    return None


def compute_blank_ratio(png_path: str) -> float:
    if not os.path.exists(png_path):
        return 1.0
    try:
        im = Image.open(png_path).convert("RGB").resize((320, 180))
        px = list(im.getdata())
        bg = px[0]
        same = sum(1 for p in px if abs(p[0] - bg[0]) <= 3 and abs(p[1] - bg[1]) <= 3 and abs(p[2] - bg[2]) <= 3)
        return round(same / len(px), 4)
    except Exception:
        return 1.0


def compute_ssim_luma(path_a: str, path_b: str) -> float:
    if not (os.path.exists(path_a) and os.path.exists(path_b)):
        return 0.0
    try:
        w, h = 320, 180
        ia = list(Image.open(path_a).convert("L").resize((w, h)).getdata())
        ib = list(Image.open(path_b).convert("L").resize((w, h)).getdata())
        c1, c2 = 6.5025, 58.5225
        tot = 0.0
        cnt = 0
        for by in range(0, h, 8):
            for bx in range(0, w, 8):
                vals_a = []
                vals_b = []
                for y in range(by, min(by + 8, h)):
                    row = y * w
                    for x in range(bx, min(bx + 8, w)):
                        vals_a.append(ia[row + x])
                        vals_b.append(ib[row + x])
                n = len(vals_a)
                ma = sum(vals_a) / n
                mb = sum(vals_b) / n
                va = sum((v - ma) ** 2 for v in vals_a) / n
                vb = sum((v - mb) ** 2 for v in vals_b) / n
                cov = sum((a - ma) * (b - mb) for a, b in zip(vals_a, vals_b)) / n
                num = (2 * ma * mb + c1) * (2 * cov + c2)
                den = (ma * ma + mb * mb + c1) * (va + vb + c2)
                tot += (num / den) if den > 0 else 1.0
                cnt += 1
        return round(tot / max(1, cnt), 4)
    except Exception:
        return 0.0


def parse_aero_boxes(layout_txt: str) -> int:
    return sum(1 for line in layout_txt.splitlines() if "[x=" in line)


def save_failed_scripts(sid: str, js_issues: list) -> list:
    os.makedirs(FAILED_SCRIPTS_DIR, exist_ok=True)
    saved = []
    seen_urls = set()
    for idx, issue in enumerate(js_issues):
        script_url = issue.get("url", "") or ""
        msg = issue.get("message", "") or ""
        # Extract script URL from "<url>:<line>: <err>" if issue.url is page URL
        m = re.match(r"^(https?://[^\s:]+(?::\d+)?/[^\s:]*|data:[^:]+):(\d+):", msg)
        target_url = m.group(1) if m else script_url
        if not target_url or target_url in seen_urls:
            continue
        seen_urls.add(target_url)
        out_path = os.path.join(FAILED_SCRIPTS_DIR, f"{sid}_{len(saved)}.js")
        if os.path.exists(out_path) and os.path.getsize(out_path) > 64:
            saved.append(os.path.relpath(out_path, ROOT))
            continue
        body = ""
        if target_url.startswith("data:") and "base64," in target_url:
            try:
                body = base64.b64decode(target_url.split("base64,", 1)[1]).decode("utf-8", errors="replace")
            except Exception as e:
                body = f"// base64 decode failed: {e}\n"
        elif target_url.startswith(("http://", "https://")):
            try:
                req = urllib.request.Request(
                    target_url,
                    headers={"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"},
                )
                with urllib.request.urlopen(req, timeout=5) as resp:
                    raw = resp.read(2 * 1024 * 1024)
                    body = raw.decode("utf-8", errors="replace")
            except Exception as e:
                body = f"// fetch failed: {e}\n"
        header = f"// SITE: {sid}\n// URL: {target_url}\n// ERROR: {msg}\n"
        with open(out_path, "w", encoding="utf-8", errors="replace") as f:
            f.write(header + body)
        saved.append(os.path.relpath(out_path, ROOT))
    return saved


def probe_site(site, chromium_bin, timeout_s=20, recompute_only=False):
    sid = site["id"]
    url = site["url"]
    site_dir = os.path.join(OUT_DIR, sid)
    os.makedirs(site_dir, exist_ok=True)
    ch_png = os.path.join(site_dir, "chromium.png")
    aero_png = os.path.join(site_dir, "aero.png")
    aero_trace_path = os.path.join(site_dir, "aero_trace.json")
    aero_layout_path = os.path.join(site_dir, "aero_layout.txt")

    if not recompute_only and chromium_bin and not os.path.exists(ch_png):
        try:
            subprocess.run(
                [chromium_bin, "--headless=new", "--disable-gpu", "--no-sandbox",
                 "--window-size=1280,720", f"--screenshot={ch_png}", url],
                capture_output=True, timeout=timeout_s, check=False,
            )
        except Exception:
            pass

    aero_ok = False
    js_errors = -1
    first_js_exception = None
    first_failing_request = None
    fp_ms = None
    tti_ms = None
    boxes_count = 0
    failed_scripts = []

    data = None
    if not recompute_only and os.path.exists(AERO_BIN):
        env = os.environ.copy()
        env.setdefault("AERO_TRACE_MAX_MS", "12000")
        res = subprocess.run(
            [AERO_BIN, "--trace-url", url, "--dump-layout", aero_layout_path, "--screenshot", aero_png],
            capture_output=True, text=True, timeout=timeout_s + 10, env=env,
        )
        txt = res.stdout
        if "{" in txt:
            try:
                data = json.loads(txt[txt.find("{"):])
                with open(aero_trace_path, "w") as f:
                    json.dump(data, f, indent=2)
            except Exception:
                data = None
    elif recompute_only and os.path.exists(aero_trace_path):
        try:
            data = json.load(open(aero_trace_path))
        except Exception:
            data = None

    if data is not None:
        fp_ms = data.get("html_first_paint_ms")
        tti_ms = data.get("total_ready_ms")
        issues = data.get("issues", [])
        js_issues = [i for i in issues if i.get("category") == "JS"]
        js_errors = len(js_issues)
        if js_issues:
            first_js_exception = js_issues[0].get("message", "")[:160]
            failed_scripts = save_failed_scripts(sid, js_issues)
        for r in data.get("resources", []):
            st = r.get("status", 0)
            if r.get("error") or st == 0 or st >= 400:
                first_failing_request = f"{st} {r.get('url', '')[:100]} ({r.get('error')})"
                break
        if first_failing_request is None:
            net_issues = [i for i in issues if i.get("category") == "NET"]
            if net_issues:
                first_failing_request = net_issues[0].get("message", "")[:160]
        aero_ok = True

    if os.path.exists(aero_layout_path):
        boxes_count = parse_aero_boxes(open(aero_layout_path).read())

    blank_ratio = compute_blank_ratio(aero_png)
    chromium_blank_ratio = compute_blank_ratio(ch_png) if os.path.exists(ch_png) else 1.0
    measurable = os.path.exists(ch_png) and chromium_blank_ratio <= 0.90 and aero_ok
    unmeasurable_reason = None
    if not os.path.exists(ch_png):
        unmeasurable_reason = "missing_chromium_golden"
    elif chromium_blank_ratio > 0.90:
        unmeasurable_reason = "blank_chromium_golden"
    elif not aero_ok:
        unmeasurable_reason = "aero_timeout_or_error"

    ssim = compute_ssim_luma(aero_png, ch_png) if measurable else 0.0

    return {
        "id": sid,
        "url": url,
        "aero_ok": aero_ok,
        "measurable": measurable,
        "unmeasurable_reason": unmeasurable_reason,
        "fp_ms": fp_ms,
        "tti_ms": tti_ms,
        "js_errors": js_errors,
        "first_js_exception": first_js_exception,
        "first_failing_request": first_failing_request,
        "failed_scripts": failed_scripts,
        "aero_boxes": boxes_count,
        "blank_ratio": blank_ratio,
        "chromium_blank_ratio": chromium_blank_ratio,
        "ssim": ssim,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=50)
    ap.add_argument("--enforce-gate", action="store_true")
    ap.add_argument("--recompute-from-disk", action="store_true")
    args = ap.parse_args()

    sites = json.load(open(SITES_JSON))[: args.limit]
    chromium_bin = find_chromium()
    os.makedirs(OUT_DIR, exist_ok=True)
    report = []
    for s in sites:
        try:
            r = probe_site(s, chromium_bin, recompute_only=args.recompute_from_disk)
        except Exception as e:
            r = {
                "id": s["id"],
                "url": s["url"],
                "aero_ok": False,
                "measurable": False,
                "unmeasurable_reason": "probe_exception",
                "error": str(e),
                "blank_ratio": 1.0,
                "chromium_blank_ratio": 1.0,
                "ssim": 0.0,
                "js_errors": -1,
            }
        print(json.dumps(r), flush=True)
        report.append(r)

    with open(os.path.join(OUT_DIR, "report.json"), "w") as f:
        json.dump(report, f, indent=2)

    measurable_rows = [r for r in report if r.get("measurable")]
    ssims = [r["ssim"] for r in measurable_rows]
    mean_ssim = round(sum(ssims) / len(ssims), 4) if ssims else 0.0
    blanks = sum(1 for r in report if r.get("blank_ratio", 1.0) >= 0.90)
    top25_js_err = sum(1 for r in report[:25] if r.get("js_errors", 0) > 0)
    ttis = [r["tti_ms"] for r in report if isinstance(r.get("tti_ms"), (int, float))]
    median_tti = round(statistics.median(ttis), 1) if ttis else None
    sites_gt_10s = sum(1 for t in ttis if t > 10000.0)
    summary = {
        "total": len(report),
        "measurable": len(measurable_rows),
        "unmeasurable": len(report) - len(measurable_rows),
        "mean_ssim": mean_ssim,
        "blank_pages": blanks,
        "top25_with_js_errors": top25_js_err,
        "median_tti_ms": median_tti,
        "sites_gt_10s": sites_gt_10s,
    }
    print("SUMMARY:", json.dumps(summary), flush=True)
    if args.enforce_gate:
        assert mean_ssim >= 0.90, f"mean_ssim {mean_ssim} < 0.90"
        assert blanks == 0, f"blank_pages {blanks} != 0"
        assert top25_js_err == 0, f"top25_with_js_errors {top25_js_err} != 0"


if __name__ == "__main__":
    main()
