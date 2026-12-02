# AERO BROWSER — 10-PHASE ENTERPRISE PROJECT PLAN

> **Mission:** Build **Aero**, a fast, lightweight, secure, enterprise-grade web browser and rendering engine in **100% Rust**, completely independent of Chromium, Blink, WebKit, Gecko, CEF, or `wry`.
> **Pragmatic Independence Rule:** Zero Big-Tech C++ browser engines. We use vetted **pure-Rust ecosystem crates** (such as `rustls`, `winit`, `wgpu`, `html5ever`, `taffy`, `parley`, `boa_engine`, `quinn`/`h3`, `wasmi`, `rav1d`) where appropriate, wrapped behind Aero's own crate boundaries (`aero-net`, `aero-dom`, `aero-layout`, `aero-js`, `aero-gfx`, etc.) so any subsystem can be swapped or replaced in-house over time without breaking the browser.
> **Feature Benchmark:** **1) Brave** (Privacy & Shields), **2) Chrome** (UX, DevTools, Extensions, Multi-Process), **3) Firefox** (Reader Mode, Containers, Customization).

---

## Architecture Overview (Target Workspace)

```text
aero-platform   OS glue: windowing (winit), audio (CoreAudio/ALSA/WASAPI), HW video decode, sandbox
aero-html       HTML5 tokenizer/tree-builder, encoding sniffing, quirks mode (html5ever-backed -> in-house)
aero-css        CSS4 tokenizer, selectors, cascade, @layer/@media/@font-face/@keyframes, var(), calc()
aero-dom        Single-arena live DOM (NodeId), Shadow DOM, events, ranges, mutation observers (no HTML round-trip)
aero-font       Font discovery, WOFF/WOFF2, @font-face, Unicode bidi/line-break, shaping (Bengali/Arabic/CJK)
aero-layout     Constraint-space -> fragment layout: BFC, IFC, floats, sticky, tables, Flexbox, Grid
aero-gfx        Retained display list, damage tracking, wgpu GPU compositor + CPU fallback
aero-js         ES2024 runtime (boa_engine -> Aero bytecode/JIT), event loop, WebIDL bindings, WebAssembly
aero-net        In-process DNS, HTTP/1.1, HTTP/2, HTTP/3 (QUIC), TLS (rustls), Fetch/CORS/CSP, RFC 9111 cache
aero-shields    ABP/uBO filter engine, fingerprint farbling, CHIPS storage partitioning, HTTPS upgrade
aero-media      MSE/SourceBuffer, AV1/VP9/H.264/Opus/AAC + OS HW decode, A/V clock, WebAudio
aero-ipc        Multi-process IPC, site isolation, renderer/GPU/network process lifecycle, crash recovery
aero-ui         Browser chrome, tabs, omnibox, Reader Mode, PDF viewer, DevTools (CDP), MV3 Extensions
aero-enterprise Policy engine (GPO/MDM/JSON), DLP, SSO (SAML/OIDC/Kerberos), audit logs, auto-updater
aero-app        Desktop binary + aero-embed SDK + NovaOS target
```

---

## Phase 1: Foundations, CI, Hygiene & Quick Wins
**Goal:** Make the codebase clean, measurable, fast to iterate on, and free of subprocess hacks.
- **1.1 CI & Repo Hygiene:** Add `.github/workflows/ci.yml` (macOS, Linux, Windows: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo deny`, `cargo audit`), `rust-toolchain.toml`, and `.gitignore` updates. Remove `#![allow(unused)]` across all files and fix warnings.
- **1.2 Conformance & Benchmark Harness (`tools/`):** Add automated runners for `html5lib-tests`, Web Platform Tests (`WPT` subsets), `test262`, screenshot SSIM ref-tests against Brave, and `criterion` benchmarks. Record baseline metrics in `docs/BASELINE.md`.
- **1.3 Truthful Docs & ADRs:** Update `README.md` and `docs/` to accurately reflect dependencies and architecture. Add `docs/adr/` for core architectural decisions.
- **1.4 Immediate Rendering Quick Wins:**
  - Thread real viewport dimensions & HiDPI `scale_factor` into `layout.rs`, `css.rs`, and `aero-app` (eliminate hardcoded `1280.0 x 720.0`).
  - Remove `cached_display_list.clone()` in `engine.rs` (use `Arc` / borrow).
  - Only mark `dirty_layout` when DOM or styles actually mutate, not on every tick.
- **1.5 Remove Subprocess Hacks:** Replace all `Command::new("curl" | "yt-dlp" | "pw-cat" | "aplay" | "kill")` with in-process Rust paths. Gate synthetic YouTube code behind a disabled-by-default feature flag and remove iOS UA spoofing.
- **Gate:** CI green on 3 OSes, zero warnings, `grep -rn "Command::new" crates/` clean outside tests.

---

## Phase 2: Spec-Compliant Document Pipeline (HTML5, Live Arena DOM, CSS4)
**Goal:** Eliminate the "snapshot HTML string round-trip" (`export_html()`) so pages have a real, live DOM.
- **2.1 Single-Arena Live DOM (`aero-dom`):** Replace string serialization (`fetch_live_web_session` -> `export_html()`) with a unified `NodeId(u32)` arena shared by HTML parsing, CSS styling, layout, and JS.
- **2.2 HTML5 Parsing (`aero-html`):** Integrate `html5ever`-compatible WHATWG parsing, encoding sniffing (UTF-8, UTF-16, windows-1252, Bangla legacy), `<template>`, foreign content (SVG/MathML), and DOCTYPE quirks/limited-quirks mode.
- **2.3 Modern CSS Engine (`aero-css`):** Full CSS Syntax & Selectors L4 (`:is`, `:where`, `:has`, `:not`, `:nth-*`), cascade with `@layer` and `!important`, `var()`, `calc()` math, `@media`, `@supports`, `@container`, `@font-face`, `@keyframes`, and Color L4 (`rgb`, `hsl`, `oklch`, `color-mix`).
- **Gate:** `html5lib-tests` >= 99%, WPT CSS Syntax/Selectors >= 85%, zero DOM-to-HTML-string round-trips.

---

## Phase 3: International Typography (Bengali/Arabic/CJK) & Layout Engine
**Goal:** Render static and complex-script websites (Wikipedia, MDN, BBC Bangla, bdjobs) accurately.
- **3.1 Unicode & Complex Text Shaping (`aero-font`):** Full UAX#9 Bidi, UAX#14 line breaking, UAX#29 grapheme segmentation. Pure-Rust shaping (`parley` / HarfBuzz-compatible GSUB/GPOS) supporting **Bengali** (`যুক্তাক্ষর`, pre-base matras, reph), Arabic joining, and CJK.
- **3.2 Font Loading:** System font discovery (macOS/Linux/Windows), WOFF/WOFF2 decompression, `@font-face` with `unicode-range` and `font-display`, bundled fallback fonts (Noto Sans / Noto Sans Bengali / Emoji).
- **3.3 Full CSS Layout (`aero-layout`):** Constraint-space -> immutable fragment tree:
  - Block Formatting Context (margin collapsing), Inline Formatting Context (line boxes, baselines, `vertical-align`, `text-overflow`).
  - Floats + `clear`, `position: relative | absolute | fixed | sticky`, CSS2.1 stacking contexts, `overflow: auto | scroll` inner scroll containers.
  - Tables (auto/fixed), Quirks mode layout rules, Flexbox & CSS Grid (`taffy`-backed or in-house spec implementation).
- **3.4 Native Form Controls:** Real interactive widgets (`input`, `textarea`, `select`, `checkbox`, `radio`, `button`, `date`, `file`) with focus rings, caret, selection, and IME support.
- **Gate:** WPT CSS2 >= 85%, Flexbox/Grid WPT >= 80%, Bengali corpus glyph tests pass, SSIM >= 0.92 vs Brave on 30 static/news/bdjobs pages.

---

## Phase 4: GPU-Accelerated Graphics & Compositor (`aero-gfx`)
**Goal:** Achieve smooth 60/120 fps scrolling, animations, and crisp HiDPI rendering.
- **4.1 GPU Backend:** Build `aero-gfx` on `wgpu` (Vulkan / Metal / D3D12) with a software CPU fallback for headless/NovaOS targets.
- **4.2 Visual Effects:** Analytic anti-aliased paths, linear/radial/conic gradients, Gaussian `box-shadow` & `text-shadow`, CSS `filter` (blur, brightness, drop-shadow), blend modes, clip masks, and subpixel text rendering.
- **4.3 Retained Layer Compositor:** Tiled retained layers with damage tracking; compositor-thread handling of scrolling and `transform` (2D/3D) + `opacity` animations (`transition`, `@keyframes`, `will-change`).
- **Gate:** 60 fps @ 4K / 120 fps @ 120 Hz scroll benchmarks pass; CSS Transforms/Animations reftests pass.

---

## Phase 5: JavaScript Runtime, Event Loop & Web APIs
**Goal:** Make modern SPAs (GitHub, Reddit, React/Vue/Svelte apps, Gmail) genuinely interactive.
- **5.1 Spec Event Loop & Real Events:** Task queues, microtasks, `requestAnimationFrame` synced to vsync, `requestIdleCallback`. Real capture/target/bubble event dispatch, `preventDefault`, `stopPropagation`, passive listeners, layout hit-testing, `focus`/`blur`/`click`/`scrollIntoView`. Remove all no-op stubs in `web_dom.rs` and `web_runtime.rs`.
- **5.2 JS Engine (`aero-js`):** Consolidate on a single JS runtime (remove duplicate tree-walker `js/vm.rs`; use `boa_engine` with Aero's WebIDL binding layer, and design `aero-js` traits so a custom bytecode/JIT engine can replace it cleanly). Support WebAssembly via `wasmi`.
- **5.3 Web APIs & DOM Features:**
  - `MutationObserver`, `IntersectionObserver`, `ResizeObserver`, `getBoundingClientRect`, `getComputedStyle`.
  - Shadow DOM, Custom Elements, `<dialog>`, `<details>`, `popover`, `<iframe>` (`srcdoc`, `sandbox`, `postMessage`).
  - `fetch`, `ReadableStream`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `WebStorage`, `IndexedDB`, `WebWorkers`, `ServiceWorker`, `BroadcastChannel`, `WebCrypto`, `contenteditable` + Clipboard/Drag-and-Drop.
  - Canvas 2D and WebGL2/WebGPU integration on `aero-gfx`.
- **Gate:** `test262` >= 90% (on runtime), UIEvents/DOM WPT >= 75%, React/Vue/Svelte TodoMVC + GitHub (logged out) + Gmail compose pass automated E2E tests.

---

## Phase 6: Networking, Security Model & Brave-Grade Shields v2
**Goal:** Beat Chrome on privacy and match modern standards on security and speed.
- **6.1 In-Process Network Stack (`aero-net`):** DNS resolver (DoH/DoT, Happy Eyeballs v2), HTTP/1.1, HTTP/2, HTTP/3 over QUIC (`quinn`/`h3`), `rustls` TLS with OS trust store + HSTS preload + Certificate Transparency, system/PAC/SOCKS5 proxies.
- **6.2 Fetch & Web Security:** Literal Fetch Standard implementation, CORS + preflight cache, CSP Level 3, SRI, COOP/COEP/CORP, Mixed Content blocking, `Sec-Fetch-*`, Trusted Types, Referrer-Policy.
- **6.3 Cache & Crash-Safe Storage:** RFC 9111 HTTP disk cache (partitioned by top-frame site), crash-safe embedded storage with WAL for cookies, history, and IndexedDB.
- **6.4 Shields v2 (`aero-shields`):**
  - Compiled ABP/uBO filter engine (network rules, cosmetic `##`/`#@#`, procedural filters, scriptlets `+js()`) matching 100k rules in < 1 µs/request.
  - Signed list auto-updater (EasyList, EasyPrivacy, Brave lists).
  - Fingerprint farbling (Canvas, WebGL, Audio, HardwareConcurrency, UA-CH) seeded per site+session.
  - CHIPS cookie & ephemeral third-party storage partitioning, tracking-param stripping, HTTPS-First upgrades.
- **Gate:** WPT `fetch`/`CORS`/`CSP` >= 75%; Shields blocks >= Brave defaults on 50-site corpus.

---

## Phase 7: Native Media Platform & Real Streaming
**Goal:** Play real YouTube (1080p60) and Spotify Web natively with synced audio and low CPU.
- **7.1 Media Element & MSE (`aero-media`):** Spec-compliant `HTMLMediaElement`, `MediaSource`/`SourceBuffer` (fMP4/WebM coded-frame processing, B-frame PTS reordering, eviction), `TimeRanges`, `MediaSession`, Picture-in-Picture, Fullscreen.
- **7.2 Hardware & Software Codecs:** OS hardware decode (VideoToolbox on macOS, VA-API on Linux, MediaFoundation on Windows) feeding GPU textures directly; pure-Rust SW fallbacks (`rav1d` AV1, VP9, H.264, `opus-pure`, AAC-LC, Vorbis).
- **7.3 Native Audio & A/V Sync:** Ring-buffered OS audio output (CoreAudio / ALSA / PipeWire / WASAPI), sample-accurate master clock, frame drop/dup policy, WebAudio graph + `AudioWorklet`.
- **7.4 Zero-Copy GPU Video:** Direct YUV -> RGB shader conversion in `aero-gfx` compositor layer.
- **Gate:** Real `youtube.com` loads via standard engine (no special-casing), plays 1080p60 with in-sync audio, seek < 500 ms, <= 5% dropped frames, < 25% CPU with HW decode.

---

## Phase 8: Multi-Process Architecture, OS Sandboxing & Crash Isolation
**Goal:** Enterprise-grade security and stability — a crashed or compromised tab never takes down the browser.
- **8.1 Process Split (`aero-ipc`):** Separate **Browser Process** (UI/storage/policy), **Renderer Processes** (per-site/origin), **Network Process**, **GPU Process**, and **Utility Processes** communicating over fast shared-memory rings + OS pipes/sockets.
- **8.2 Site Isolation & Watchdogs:** Strict Site Isolation + Out-of-Process Iframes (OOPIF), renderer hang watchdog, graceful "Tab Crashed" recovery page.
- **8.3 OS Sandboxing:**
  - **macOS:** Seatbelt sandbox profiles (no direct FS/network from renderer).
  - **Linux:** User/PID/Net namespaces + `seccomp-bpf` + Landlock.
  - **Windows:** AppContainer + Restricted Tokens + Job Objects.
- **Gate:** `kill -9` on any renderer leaves UI and other tabs unaffected; sandbox escape test suite passes on all 3 OSes.

---

## Phase 9: Browser Product, DevTools (CDP), Extensions & Accessibility
**Goal:** Deliver a complete, polished daily-driver browser experience.
- **9.1 Modern Browser UI:** GPU-rendered chrome with tab groups, vertical tabs, tab search, memory-saver tab discard, audio indicators, Omnibox (history/bookmarks/search autocomplete), Downloads manager, Find-in-Page, Print + built-in PDF viewer, Session Restore, and Firefox-style Reader Mode + Containers.
- **9.2 Chrome DevTools Protocol (CDP) & DevTools UI:** Implement CDP server (`DOM`, `CSS`, `Network`, `Runtime`, `Debugger`, `Page`, `Performance`, `Input`) so Playwright/Puppeteer work out of the box, plus Aero's Elements/Console/Network/Sources/Performance/Memory panels.
- **9.3 WebExtensions (MV3):** Manifest V3 parser, content scripts, background service workers, `chrome.*`/`browser.*` APIs (`storage`, `tabs`, `scripting`, `declarativeNetRequest`), permissions UI. Verify uBlock Origin Lite and a password manager run.
- **9.4 Identity & Sync:** Profiles, Password Manager, Autofill, WebAuthn/Passkeys, E2E zero-knowledge encrypted Sync, Hunspell-compatible spellcheck.
- **9.5 Accessibility & Localization:** Full web + UI accessibility tree wired to NSAccessibility / AT-SPI / UIA, WCAG 2.2 AA compliance, RTL UI support, **Bengali + multi-language UI**, IME support.
- **Gate:** Playwright smoke suite passes against Aero via CDP; NVDA/VoiceOver/Orca screen-reader audit passes; MV3 extensions load.

---

## Phase 10: Enterprise Grade, Distribution & NovaOS Integration
**Goal:** Make Aero deployable, manageable, auditable, and supportable in enterprise environments (and NovaOS).
- **10.1 Policy & MDM Engine (`aero-enterprise`):** 200+ managed policies via Windows GPO/ADMX, macOS `.mobileconfig` MDM profiles, and Linux `/etc/aero/policies.json`, plus `aero://policy` diagnostics page.
- **10.2 Enterprise Security & Identity:** SSO (SAML, OIDC, Kerberos/NTLM, Windows Integrated Auth), smart-card/client certificates, DLP hooks (clipboard/print/upload/screenshot restrictions), audit logging, optional FIPS-validated crypto (`aws-lc-rs`).
- **10.3 Signed Updates & Packaging:** Differential auto-updater with cryptographic signatures, staged rollout, and automatic rollback. Installers for PKG/DMG, MSI/winget, DEB/RPM/Flatpak, Homebrew, CycloneDX SBOM, and reproducible builds.
- **10.4 Security Program & Diagnostics:** Continuous OSS-Fuzz/cargo-fuzz on all parsers, `unsafe` audit, third-party pentest readiness, `SECURITY.md` CVE process, `aero://gpu`, `aero://net-internals`, `aero://memory`, `aero://processes`, opt-in crash minidumps.
- **10.5 Embeddable SDK & NovaOS:** `aero-embed` crate + C ABI for third-party apps and native [NovaOS](https://github.com/firoze-hossain/novaos) integration.
- **Gate:** Full Appendix A Enterprise Checklist signed off; cold start < 400 ms, idle RSS < 150 MB, Speedometer 3 >= 90% of Brave.
