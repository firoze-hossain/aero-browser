#!/usr/bin/env python3
"""Generate fixed-viewport golden screenshots using Playwright Chromium/Brave (S0.4)."""

import argparse
import pathlib
import sys


def main() -> int:
    parser = argparse.ArgumentParser(description="Capture golden PNGs for SSIM fixtures")
    parser.add_argument("--corpus", default="tools/ssim_corpus_real")
    parser.add_argument("--out", default="tools/ssim_goldens_real")
    parser.add_argument("--width", type=int, default=800)
    parser.add_argument("--height", type=int, default=600)
    args = parser.parse_args()

    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        print("Playwright not installed. Run: pip install playwright && playwright install chromium", file=sys.stderr)
        return 1

    corpus_dir = pathlib.Path(args.corpus).resolve()
    out_dir = pathlib.Path(args.out).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    htmls = sorted(corpus_dir.glob("*.html"))
    if not htmls:
        print(f"No .html fixtures found in {corpus_dir}")
        return 0

    with sync_playwright() as p:
        browser = p.chromium.launch()
        page = browser.new_page(viewport={"width": args.width, "height": args.height})
        for html_path in htmls:
            page.goto(html_path.as_uri(), wait_until="load")
            page.wait_for_timeout(150)
            out_png = out_dir / f"{html_path.stem}.png"
            page.screenshot(path=str(out_png), full_page=False)
            print(f"Captured {out_png}")
        browser.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
