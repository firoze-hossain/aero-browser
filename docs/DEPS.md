# Aero Dependency Policy & Crate Audit

Per Section 4 of the project dependency policy:
- **General-purpose libraries** (TLS, HTTP, image/font/audio/video codecs, GPU/windowing) are allowed.
- **Browser/engine components** (`html5ever`, `taffy`, `cssparser`, `selectors`, `servo-*`, `cef`, `wry`, `blitz`) are prohibited in the default build.

## Audit Status
- `html5ever`: **REMOVED** from `crates/aero-engine/Cargo.toml` and source (`html_spec.rs` is the sole HTML5 tokenizer and tree builder in all feature configurations).
- `taffy`: **REMOVED** from `crates/aero-engine/Cargo.toml` and source (`layout.rs` owns in-house block, inline, table, flexbox, and grid layout).
- `boa_engine` / `boa_gc`: **Temporary JS VM bridge** pending S3.6 in-house bytecode compiler & VM. Not claimed as an in-house JS VM.

## Workspace External Dependencies

| Crate | Purpose | Classification |
|---|---|---|
| `ab_glyph` | TrueType/OpenType glyph outline rasterization (`font.rs`) | Font rasterizer library, not an engine |
| `arboard` | OS clipboard text access (`aero-app`) | OS utility library, not an engine |
| `boa_engine`, `boa_gc` | ES2024 JS bytecode VM & garbage collector (`aero-engine/js`) | Temporary JS VM bridge (tracked for replacement in S3.6) |
| `brotli` | Brotli decompression for WOFF2 & compressed streams (`font.rs`) | Compression library, not an engine |
| `bytes` | Contiguous byte buffer utility (`aero-ui`) | Utility library, not an engine |
| `criterion` | Dev-only benchmark harness (`aero-engine` dev-dependencies) | Dev test library, not an engine |
| `filmcraft-vp9` | Pure-Rust VP9 software video frame decode (`video_codecs.rs`) | Media codec library, not an engine |
| `h3`, `h3-quinn`, `quinn` | QUIC / HTTP/3 transport framing (`http3.rs`) | Network transport library, not an engine |
| `http` | HTTP status/header type definitions (`aero-ui`) | Protocol types library, not an engine |
| `image` | PNG/JPEG/WebP/GIF/BMP/ICO decoding (`media/mod.rs`) | Image codec library, not an engine |
| `libc` | POSIX/macOS syscall FFI bindings (`aero-ipc`, `aero-engine`) | System FFI library, not an engine |
| `openh264` | H.264 video decoding (`video_codecs.rs`) | Media codec library, not an engine |
| `opus-pure` | Opus audio packet decoding (`media/mod.rs`) | Media codec library, not an engine |
| `rav1d` | AV1 video decoding (`video_codecs.rs`) | Media codec library, not an engine |
| `reqwest` | HTTP/1.1 & HTTP/2 client transport & connection pooling (`tab.rs`) | Network client library, not an engine |
| `rustls`, `webpki-roots` | TLS 1.2/1.3 & root certificate validation (`aero-ui`) | Cryptography/TLS library, not an engine |
| `rustybuzz` | OpenType text shaping (`font.rs`, HarfBuzz port) | Text-shaping library, not an engine |
| `softbuffer` | Cross-platform window framebuffer blit (`aero-app`) | Windowing library, not an engine |
| `symphonia` | MP3/AAC/Vorbis/FLAC/MP4 demux & PCM decode (`media/mod.rs`) | Audio codec library, not an engine |
| `tiny-skia` | 2D antialiased path & SVG rasterization helper (`render.rs`) | 2D rasterizer library, not an engine |
| `tokio` | Async I/O runtime for QUIC / HTTP/3 (`aero-ui`) | Async I/O library, not an engine |
| `wasmi` | WebAssembly MVP/2.0 execution engine (`wasm.rs`) | Wasm runtime library, not a browser engine |
| `wgpu` | GPU shader/texture compositing backend (`aero-gfx`) | Graphics API library, not an engine |
| `winit` | Window & OS input event loop (`aero-app`) | Windowing library, not an engine |
