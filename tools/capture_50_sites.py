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


def capture_chromium_cdp(sites, chromium_bin, out_dir, refresh=False, only_blank=False):
    import base64, socket, struct, tempfile, time
    targets = []
    for s in sites:
        ch_png = os.path.join(out_dir, s["id"], "chromium.png")
        os.makedirs(os.path.join(out_dir, s["id"]), exist_ok=True)
        if refresh or not os.path.exists(ch_png) or (only_blank and compute_blank_ratio(ch_png) > 0.90):
            targets.append((s, ch_png))
    if not targets or not chromium_bin:
        return

    def ws_connect(ws_url):
        hostport, path = ws_url[5:].split("/", 1)
        host, port = hostport.split(":")
        sock = socket.create_connection((host, int(port)), timeout=20)
        key = base64.b64encode(os.urandom(16)).decode()
        req = (
            f"GET /{path} HTTP/1.1\r\nHost: {hostport}\r\n"
            f"Upgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        )
        sock.sendall(req.encode())
        buf = b""
        while b"\r\n\r\n" not in buf:
            buf += sock.recv(4096)
        return sock

    def ws_send(sock, obj):
        data = json.dumps(obj).encode()
        mask = os.urandom(4)
        hdr = bytearray([0x81])
        n = len(data)
        if n < 126:
            hdr.append(0x80 | n)
        elif n < 65536:
            hdr.append(0x80 | 126)
            hdr.extend(struct.pack("!H", n))
        else:
            hdr.append(0x80 | 127)
            hdr.extend(struct.pack("!Q", n))
        hdr.extend(mask)
        sock.sendall(bytes(hdr) + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def ws_recv(sock, timeout_s=15):
        sock.settimeout(timeout_s)
        def read_exact(n):
            out = bytearray()
            while len(out) < n:
                c = sock.recv(n - len(out))
                if not c:
                    raise EOFError()
                out.extend(c)
            return bytes(out)
        while True:
            b1, b2 = read_exact(2)
            op = b1 & 0x0f
            ln = b2 & 0x7f
            if ln == 126:
                ln = struct.unpack("!H", read_exact(2))[0]
            elif ln == 127:
                ln = struct.unpack("!Q", read_exact(8))[0]
            if b2 & 0x80:
                read_exact(4)
            payload = read_exact(ln)
            if op == 8:
                raise EOFError()
            if op == 9:
                continue
            if op == 1:
                return json.loads(payload.decode())

    prof = tempfile.mkdtemp(prefix="aero_cdp_goldens_")
    port = 9244
    cmd = [
        chromium_bin,
        f"--remote-debugging-port={port}",
        f"--user-data-dir={prof}",
        "--window-size=1280,720",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-blink-features=AutomationControlled",
    ]
    if not os.environ.get("DISPLAY"):
        cmd.append("--headless=new")
    cmd.append("about:blank")
    proc = subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        ws_url = None
        for _ in range(40):
            try:
                pages = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=2).read())
                for pg in pages:
                    if pg.get("type") == "page":
                        ws_url = pg["webSocketDebuggerUrl"]
                        break
                if ws_url:
                    break
            except Exception:
                time.sleep(0.25)
        if not ws_url:
            return
        sock = ws_connect(ws_url)
        mid = 1
        ws_send(sock, {"id": mid, "method": "Page.enable"})
        mid += 1
        ws_send(sock, {"id": mid, "method": "Emulation.setDeviceMetricsOverride", "params": {"width": 1280, "height": 720, "deviceScaleFactor": 1, "mobile": False}})
        for s, ch_png in targets:
            try:
                mid += 1
                nav_id = mid
                ws_send(sock, {"id": nav_id, "method": "Page.navigate", "params": {"url": s["url"]}})
                t0 = time.time()
                loaded = False
                while time.time() - t0 < 12.0:
                    try:
                        msg = ws_recv(sock, timeout_s=2.0)
                        if msg.get("method") == "Page.loadEventFired":
                            loaded = True
                            break
                    except Exception:
                        break
                time.sleep(3.0 if loaded else 4.0)
                mid += 1
                cap_id = mid
                ws_send(sock, {"id": cap_id, "method": "Page.captureScreenshot", "params": {"format": "png"}})
                t1 = time.time()
                while time.time() - t1 < 10.0:
                    msg = ws_recv(sock, timeout_s=3.0)
                    if msg.get("id") == cap_id and "result" in msg and "data" in msg["result"]:
                        with open(ch_png, "wb") as f:
                            f.write(base64.b64decode(msg["result"]["data"]))
                        print(f"[CDP] {s['id']} blank={compute_blank_ratio(ch_png):.2f}", flush=True)
                        break
            except Exception as e:
                print(f"[CDP] {s['id']} err={e}", flush=True)
        sock.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
        shutil.rmtree(prof, ignore_errors=True)


def probe_site(site, chromium_bin, timeout_s=60, recompute_only=False):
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
    hang_diag = None
    fp_ms = None
    tti_ms = None
    boxes_count = 0
    failed_scripts = []

    data = None
    if not recompute_only and os.path.exists(AERO_BIN):
        env = os.environ.copy()
        env.setdefault("AERO_TRACE_MAX_MS", "12000")
        env.setdefault("AERO_DEBUG_TRACE", "1")
        try:
            res = subprocess.run(
                [AERO_BIN, "--trace-url", url, "--dump-layout", aero_layout_path, "--screenshot", aero_png],
                capture_output=True, text=True, timeout=timeout_s, env=env,
            )
            txt = res.stdout
            if "{" in txt:
                try:
                    data = json.loads(txt[txt.find("{"):])
                    with open(aero_trace_path, "w") as f:
                        json.dump(data, f, indent=2)
                except Exception:
                    data = None
            if data is None:
                dbg = [ln for ln in (res.stderr or "").splitlines() if "[DEBUG_" in ln or "[NAV]" in ln]
                hang_diag = "; ".join(dbg[-3:])[:200] if dbg else f"rc={res.returncode}"
        except subprocess.TimeoutExpired as te:
            err_txt = te.stderr.decode("utf-8", "replace") if isinstance(te.stderr, bytes) else (te.stderr or "")
            dbg = [ln for ln in err_txt.splitlines() if "[DEBUG_" in ln or "[NAV]" in ln]
            hang_diag = f"timeout_{timeout_s}s: " + ("; ".join(dbg[-3:])[:180] if dbg else "no_debug_lines")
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
        "hang_diag": hang_diag,
        "failed_scripts": failed_scripts,
        "aero_boxes": boxes_count,
        "blank_ratio": blank_ratio,
        "chromium_blank_ratio": chromium_blank_ratio,
        "ssim": ssim,
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--limit", type=int, default=50)
    ap.add_argument("--timeout", type=int, default=60)
    ap.add_argument("--enforce-gate", action="store_true")
    ap.add_argument("--recompute-from-disk", action="store_true")
    ap.add_argument("--refresh-chromium", action="store_true")
    ap.add_argument("--refresh-blank-chromium", action="store_true")
    args = ap.parse_args()

    sites = json.load(open(SITES_JSON))[: args.limit]
    chromium_bin = find_chromium()
    os.makedirs(OUT_DIR, exist_ok=True)
    if args.refresh_chromium or args.refresh_blank_chromium:
        capture_chromium_cdp(sites, chromium_bin, OUT_DIR, refresh=args.refresh_chromium, only_blank=args.refresh_blank_chromium)
    report = []
    for s in sites:
        try:
            r = probe_site(s, chromium_bin, timeout_s=args.timeout, recompute_only=args.recompute_from_disk)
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
