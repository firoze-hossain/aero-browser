# Real-Site Offline SSIM Fixtures (`S0.3` / `S0.4`)

Do **NOT** put tiny hand-written mock HTML files here.

Place real saved pages (via Brave / Chrome `File -> Save Page As -> Webpage, Complete`) under `tools/ssim_corpus_real/<site_slug>.html` (with companion `<site_slug>_files/` assets), then generate fixed-viewport Chromium/Brave reference PNGs via:

```bash
python3 tools/make_goldens.py --corpus tools/ssim_corpus_real --out tools/ssim_goldens_real
```

Run `cargo run --release -p aero-engine --example wpt_html5_runner` to measure SSIM against both synthetic sanity fixtures (`tools/ssim_corpus_synthetic/`) and real saved captures (`tools/ssim_corpus_real/`).
