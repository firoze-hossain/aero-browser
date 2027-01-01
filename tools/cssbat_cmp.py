#!/usr/bin/env python3
"""Phase 3 Layout Box Parity: compare Aero --dump-layout boxes vs Chromium CDP getBoundingClientRect()."""

import argparse
import base64
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
AERO_BIN = os.path.join(ROOT, "target", "release", "aero")

REF_SITES = [
    ("30_hacker_news", "https://news.ycombinator.com/"),
    ("31_rust_lang", "https://www.rust-lang.org/"),
    ("32_docs_rs", "https://docs.rs/"),
    ("35_example_org", "https://example.org/"),
    ("49_arxiv", "https://arxiv.org/"),
]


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


def ws_recv(sock):
    def read_exact(k):
        b = bytearray()
        while len(b) < k:
            chunk = sock.recv(k - len(b))
            if not chunk:
                raise EOFError("ws closed")
            b.extend(chunk)
        return bytes(b)

    while True:
        b1, b2 = read_exact(2)
        op = b1 & 0x0F
        ln = b2 & 0x7F
        if ln == 126:
            ln = struct.unpack("!H", read_exact(2))[0]
        elif ln == 127:
            ln = struct.unpack("!Q", read_exact(8))[0]
        if b2 & 0x80:
            _ = read_exact(4)
        payload = read_exact(ln)
        if op == 8:
            raise EOFError("ws close")
        if op == 9:
            continue
        return json.loads(payload.decode("utf-8", "replace"))


def cdp_collect_boxes(urls):
    chromium = next(
        (shutil.which(b) for b in ("brave-browser", "chromium", "chromium-browser", "google-chrome") if shutil.which(b)),
        None,
    )
    if not chromium:
        raise RuntimeError("No Chromium/Brave binary found")
    port = 9249
    prof = tempfile.mkdtemp(prefix="aero_cssbat_cdp_")
    env = os.environ.copy()
    env.setdefault("DISPLAY", ":0")
    proc = subprocess.Popen(
        [
            chromium,
            f"--remote-debugging-port={port}",
            f"--user-data-dir={prof}",
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-gpu",
            "--no-sandbox",
            "--hide-scrollbars",
            "--window-size=1280,720",
            "about:blank",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        env=env,
    )
    out = {}
    try:
        ws_url = None
        for _ in range(40):
            try:
                pages = json.loads(urllib.request.urlopen(f"http://127.0.0.1:{port}/json/list", timeout=1).read())
                if pages:
                    ws_url = pages[0]["webSocketDebuggerUrl"]
                    break
            except Exception:
                time.sleep(0.25)
        if not ws_url:
            raise RuntimeError("CDP did not start")
        sock = ws_connect(ws_url)
        msg_id = 1

        def call(method, params=None):
            nonlocal msg_id
            cid = msg_id
            msg_id += 1
            ws_send(sock, {"id": cid, "method": method, "params": params or {}})
            while True:
                msg = ws_recv(sock)
                if msg.get("id") == cid:
                    return msg

        call("Page.enable")
        call("Emulation.setDeviceMetricsOverride", {"width": 1280, "height": 720, "deviceScaleFactor": 1, "mobile": False})
        js = r"""(() => {
            const res = [];
            for (const el of document.querySelectorAll('body, header, nav, main, footer, h1, h2, h3, p, a, button, input, table, form, div, span, section, article')) {
                const r = el.getBoundingClientRect();
                if (r.width <= 0 || r.height <= 0) continue;
                const tag = el.tagName.toLowerCase();
                const id = el.id ? ('#' + el.id) : '';
                res.push({ tag: tag + id, x: +r.left.toFixed(1), y: +r.top.toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) });
                if (res.length >= 250) break;
            }
            return res;
        })()"""
        for sid, url in urls:
            call("Page.navigate", {"url": url})
            deadline = time.time() + 15.0
            while time.time() < deadline:
                msg = ws_recv(sock)
                if msg.get("method") == "Page.loadEventFired":
                    break
            time.sleep(1.0)
            ev = call("Runtime.evaluate", {"expression": js, "returnByValue": True})
            boxes = ev.get("result", {}).get("result", {}).get("value", [])
            out[sid] = boxes
        sock.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except Exception:
            proc.kill()
        shutil.rmtree(prof, ignore_errors=True)
    return out


def parse_aero_layout(path):
    boxes = []
    rx_bbox = re.compile(r"^\s*\S+\s+<([^>\s]+)>\s+.*?\bbbox=\[x=([-\d.]+)\s+y=([-\d.]+)\s+w=([-\d.]+)\s+h=([-\d.]+)\]")
    rx = re.compile(r"^\s*\S+\s+<([^>\s]+)>\s+\[x=([-\d.]+)\s+y=([-\d.]+)\s+w=([-\d.]+)\s+h=([-\d.]+)\]")
    with open(path, "r", encoding="utf-8", errors="replace") as f:
        for line in f:
            m = rx_bbox.match(line) or rx.match(line)
            if not m:
                continue
            tag = m.group(1)
            x, y, w, h = float(m.group(2)), float(m.group(3)), float(m.group(4)), float(m.group(5))
            if w <= 0 or h <= 0 or tag.startswith("#"):
                continue
            boxes.append({"tag": tag, "x": x, "y": y, "w": w, "h": h})
    return boxes


def compare_boxes(chr_boxes, aero_boxes):
    matched = 0
    within_2px = 0
    used = set()
    diffs = []
    for cb in chr_boxes:
        best_i = None
        best_d = 1e9
        for i, ab in enumerate(aero_boxes):
            if i in used or ab["tag"] != cb["tag"]:
                continue
            d = abs(ab["x"] - cb["x"]) + abs(ab["y"] - cb["y"]) + abs(ab["w"] - cb["w"]) + abs(ab["h"] - cb["h"])
            if d < best_d:
                best_d = d
                best_i = i
        if best_i is not None:
            used.add(best_i)
            matched += 1
            ab = aero_boxes[best_i]
            max_err = max(abs(ab["x"] - cb["x"]), abs(ab["y"] - cb["y"]), abs(ab["w"] - cb["w"]), abs(ab["h"] - cb["h"]))
            if max_err <= 2.0:
                within_2px += 1
            else:
                diffs.append((max_err, cb, ab))
    diffs.sort(key=lambda t: -t[0])
    pct = (100.0 * within_2px / matched) if matched else 0.0
    return matched, within_2px, pct, diffs[:5]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--capture-aero", action="store_true", help="Re-run aero --dump-layout on reference sites")
    args = ap.parse_args()

    if args.capture_aero:
        for sid, url in REF_SITES:
            out_path = os.path.join(ROOT, "tools", "corpus_50", sid, "aero_layout.txt")
            os.makedirs(os.path.dirname(out_path), exist_ok=True)
            subprocess.run([AERO_BIN, "--trace-url", url, "--dump-layout", out_path], capture_output=True, timeout=30)

    chr_map = cdp_collect_boxes(REF_SITES)
    total_m = 0
    total_w = 0
    for sid, _ in REF_SITES:
        lpath = os.path.join(ROOT, "tools", "corpus_50", sid, "aero_layout.txt")
        if not os.path.exists(lpath):
            print(f"{sid}: missing {lpath}")
            continue
        aero_boxes = parse_aero_layout(lpath)
        m, w, pct, top_diffs = compare_boxes(chr_map.get(sid, []), aero_boxes)
        total_m += m
        total_w += w
        print(f"{sid:18s} matched={m:3d} within_2px={w:3d} ({pct:5.1f}%)")
        for err, cb, ab in top_diffs[:3]:
            print(f"   diff={err:.1f}px tag={cb['tag']} chr=({cb['x']},{cb['y']},{cb['w']},{cb['h']}) aero=({ab['x']},{ab['y']},{ab['w']},{ab['h']})")
    overall = (100.0 * total_w / total_m) if total_m else 0.0
    print(f"OVERALL: {total_w}/{total_m} ({overall:.1f}%) within 2px")


if __name__ == "__main__":
    main()
