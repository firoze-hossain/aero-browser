# Aero Browser — Phase 1 Baseline Metrics

Measured on Linux x86_64 (`dev` profile, `rustc` stable) via `cargo run -p aero-engine --example conformance_bench` and `cargo test --workspace`.

| Metric | Value | Notes |
|---|---|---|
| HTML5 parser subset (`conformance_bench`) | **5/5 passed** (`297.16 µs`) | `HtmlParser::parse` |
| 1280x720 software render (20 iters, debug) | **34.18 ms/frame** (`683.68 ms` total) | `render_html_to_surface` |
| Self-reference SSIM (1280x720) | **1.0000** | `compute_ssim_luma` |
| CSS + Style tree build | **1.25 ms** | `CssParser::parse` + `style::build_style_tree` |
| JS/WebIDL core capability check | **PASS** (`390.75 ms`) | `Promise`, `TextEncoder`, `MediaSource`, `AudioContext`, `crypto.subtle`, `customElements` |
| Subprocess calls (`curl`/`yt-dlp`/`pw-cat`/`aplay`/`kill`) | **0** | All HTTP/media/audio paths run in-process in Rust |

## Known Gaps (Target for Phases 2–10)
- External `html5lib-tests`, `WPT`, and `test262` suites are not yet downloaded/integrated into `tools/`.
- Live YouTube official `base.js` playback is still blocked on `webcomponents-sd.js` (`:197:214`) and inline script (`:5:369`) errors.
- Software CPU rendering (`softbuffer`) is used until `aero-gfx` (`wgpu`) in Phase 4.
