# Aero Browser — Honest Implementation Status Matrix

Updated: 2026-12-05 (every item marks actual default-build wiring, never aspirational claims).

Legend:
- **wired**: Active in the default `std`/`gpu` desktop build and tested.
- **partial**: Active in default build with measured conformance gaps against real sites.
- **stub**: Interface or command handler exists, but returns mock/echo/probe values rather than full execution.
- **missing**: Not yet implemented.

| Subsystem / Plan Item | Status | Reality / Evidence |
|---|---|---|
| In-house HTML5 tokenizer & tree builder (`html_spec.rs`) | **wired (92.65% / 96.73% std HTML5)** | Default `std` and `no_std` builds run `html_spec.rs` directly (`html5ever` removed). Tokenizer `99.59%`, tree-construction `92.65%` (`1815/1959`, or `96.73%` excluding non-HTML5 `processing-instructions.dat`). |
| In-house CSS3/4 cascade, variables, selectors (`css.rs`, `style.rs`) | **partial** | Cascade, `:is/:where/:not/:has`, `--var`/`var()`, `calc()/min()/max()/clamp()` run in-house; WPT CSS2/Selectors pass rates remain below 90% target. |
| In-house block, inline, table, flexbox, grid layout (`layout.rs`) | **partial** | `taffy` removed from `Cargo.toml` & build; `layout.rs` owns all layout modes in `std` and `no_std`. Flexbox Level 1 §9 freeze loop, `align-content`, `wrap-reverse`, `baseline`, `auto` margins, column flex, `writing-mode`, and Grid `grid-template-areas`/auto-placement/`minmax()` wired; WPT CSS2 & Flexbox/Grid conformance gaps remain. |
| Fonts, WOFF2 Brotli decode & shaping (`font.rs`, `opentype.rs`, `rustybuzz`) | **wired (partial)** | `@font-face` WOFF2/TTF download & registration wired; `ab_glyph` rasterization + `rustybuzz` HarfBuzz-port shaping allowed as general libraries (`docs/DEPS.md`). |
| Retained compositor & `wgpu` Metal/Vulkan backend (`aero-gfx`) | **wired** | Default GPU compositor (`wgpu`) with automatic `no_std` CPU fallback; scroll re-paints from `cached_display_list` with fixed/sticky layer split. |
| Binary-safe HTTP/Fetch/XHR/sendBeacon (`tab.rs`, `web_runtime.rs`) | **wired** | `SharedHttpFn` accepts raw `Option<&[u8]>` request bodies and returns `HttpFetchResponse` raw `Vec<u8>` + `final_url` + headers (zero `from_utf8_lossy` on binary payloads). `fetch`, `XHR.send`, and `navigator.sendBeacon` serialize `Uint8Array`, `ArrayBuffer`, `DataView`, `Blob`, `FormData`, and `URLSearchParams` into raw bytes with `Content-Type`; `Response.arrayBuffer/bytes/blob` & `XHR` are binary-backed. |
| Preload scanner & `async`/`defer`/`module` script scheduling (`web_runtime.rs`) | **wired (partial)** | Background bounded-wave preloader + `async`/`defer`/`module`/classic queues; `is_noise_script_url` removed. Complex live SPA API coverage gaps still remain. |
| JavaScript VM & WebIDL DOM/APIs (`aero_vm`, `web_runtime.rs`, `web_dom.rs`) | **partial (`aero_vm` + `boa_engine` bridge)** | In-house `aero_vm` (`no_std + alloc` lexer, Pratt parser, bytecode compiler, stack VM, and Linux x86_64 `mmap` baseline JIT implementing `JsEngineBackend`) is wired and tested; live DOM/YouTube/GitHub tabs still run on the `boa_engine` WebIDL host until `aero_vm` reaches full ES2022+ / `test262` parity. |
| DevTools Issues Panel & `aero.log` (`diagnostics.rs`, `devtools.rs`, `chrome.rs`) | **wired** | JS exceptions, aborted `<script>`/microtask/timer errors, unsupported API errors, fetch/XHR HTTP errors, CSP violations, and Shields blocks recorded in `Tab::issues`, surfaced as a clickable toolbar `"N script error(s)"` badge, rendered in `DevToolsTab::Issues`, and appended to `aero.log` (skipped for Private/Tor). |
| `IntersectionObserver` & `ResizeObserver` (`web_runtime.rs`) | **wired (layout-rect backed)** | Evaluates `getBoundingClientRect()` against `root`/`rootMargin`/`thresholds` and tracks size changes on `observe()`, event-loop turns, and `resize`. |
| Load Trace & Failure Forensics (`diagnostics.rs`, `main.rs`, `tab.rs`, `web_runtime.rs`) | **wired** | `--trace-url <URL>` (with optional `--dump-layout <path>` and `--screenshot <path>`) prints JSON timeline + `issues` (including HTTP >= 400 req/resp previews and JS `±100`-char source excerpts) + site-agnostic `boot_checklist` (plus host-gated YouTube checks) to stdout and `aero.log` (printing log path on stderr). |
| SSIM Visual Regression (`tools/`) | **partial (synthetic only)** | `tools/ssim_corpus_synthetic/` clearly separated/renamed; `tools/ssim_corpus_real/` awaiting owner Brave "Save as complete" captures (`tools/make_goldens.py`). |
| Hardware Video Decode (`video_codecs.rs`) | **stub (probe only)** | `HardwareVideoDecoder::probe()` only checks library/framework symbol presence (`dlopen`); does **not** create a `VTDecompressionSession` or deliver `CVPixelBuffer` frames yet (uses software `openh264`/`rav1d`/`filmcraft-vp9`). |
| CoreAudio / macOS live audio output & live YouTube ABR | **partial / unverified** | Software decoders & MSE pipeline types compile and pass unit tests; live end-to-end macOS CoreAudio playback + live YouTube MSE/ABR test **missing**. |
| Multi-process Renderer & Sandboxing (`aero-app/src/main.rs`, `aero-ipc`) | **stub (echo handler)** | Subprocess `--aero-subprocess-role renderer` only echoes `Navigate` (`"Renderer: {url}"`), echoes `RenderFrame`, and returns empty `200 []` for `NetworkFetch`; normal desktop tabs run in-process. OS Seatbelt/seccomp attack test **missing**. |
| Enterprise / Policy / Embed (`aero-enterprise`, `aero-embed`) | **partial / unverified** | Policy structs & C ABI symbols compile, not integrated with MDM/signed-update CI gates. |
