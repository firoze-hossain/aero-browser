# Real-Site Offline Snapshot Harness (`P1`)

Replaces synthetic/mock site tests with **real recorded web pages** (HTML + inlined CSS/JS/images) compared against headless Chromium.

## Current Recorded Corpus (`tools/ssim_corpus_real/` + `tools/ssim_goldens_real/`)
- `01_example_org.html` + `01_example_org.png`
- `02_hacker_news.html` + `02_hacker_news.png`
- `03_rust_lang.html` + `03_rust_lang.png`
- `04_github_home.html` (6.8 MB real GitHub capture) + `04_github_home.png`
- `05_rust_std.html` + `05_rust_std.png`

Any `.html` + `.png` (and optional `.layout.json`) placed in `tools/snapshots/` is also automatically picked up by `real_site_harness`.

## Capturing Additional Live Sites (YouTube, GitHub, Gmail, bdjobs, Facebook)
On a machine with network access and Playwright/Chromium:

```bash
# 1. Save complete single-file offline HTML (or use Brave/Chrome Save Page As -> Webpage, Complete):
monolith "https://github.com" -o tools/snapshots/github_live.html

# 2. Capture Chromium 800x600 reference PNG:
python3 tools/make_goldens.py --corpus tools/snapshots --out tools/snapshots --width 800 --height 600

# 3. Run Aero trace + layout dump + screenshot:
cargo run --release -p aero-app -- --trace-url "file://$PWD/tools/snapshots/github_live.html" --dump-layout /tmp/gh.layout.txt --screenshot /tmp/gh.png
```

## Running the Real-Site Harness
```bash
cargo run --release -p aero-engine --example real_site_harness
# Optional filter for a single page:
cargo run --release -p aero-engine --example real_site_harness -- --filter 04_github_home
```

## Target Gates per Recorded Page
- **Layout-box match**: `>= 90%` vs Chromium `getBoundingClientRect`
- **Visual SSIM**: `>= 0.90` vs Chromium PNG
- **JS execution**: `0` uncaught JS exceptions during hydration
- **Speed budget**: GitHub `<= 1500 ms`, YouTube shell `<= 2500 ms`
