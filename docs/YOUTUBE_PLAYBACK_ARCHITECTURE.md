# Aero Browser — Official YouTube Web Player & Media Architecture

## 1. Overall Architecture

Aero Browser is an independent, Rust-first browser engine (`aero-engine`, `aero-ui`, `aero-app`) with no Chromium, Gecko, WebKit, CEF, or Wry wrapper.

- **`crates/aero-engine`**: `no_std + alloc` core with optional `std` features:
  - HTML5 parser & DOM (`html.rs`, `dom.rs`)
  - CSS3 cascade, Flexbox/Grid layout, and software surface renderer (`css.rs`, `style.rs`, `layout.rs`, `render.rs`, `font.rs`)
  - `boa_engine` JavaScript runtime & Web APIs (`js/web_runtime.rs`, `js/web_dom.rs`, `js/webgl.rs`, `js/wasm_runtime.rs`)
  - Media demuxing, decoding, MSE, and audio I/O (`media/container.rs`, `media/streaming.rs`, `media/player.rs`, `media/webm_decode.rs`, `media/video_codecs.rs`, `media/audio.rs`, `media/mse_pipeline.rs`)
  - Networking, TLS, and CookieJar (`net.rs`, `security.rs`)
- **`crates/aero-ui`**: Tab manager, Omnibox, Bookmarks, Shields, DevTools, HTTP/2 & HTTP/3 transport, live playback UI (`tab.rs`, `browser.rs`, `http3.rs`).

## 2. Official YouTube Player Integration & Existing Feed Mode

- **Official Website Path**: Navigating to `https://m.youtube.com/`, `https://www.youtube.com/shorts/...`, or appending `official=1` routes through `Tab::fetch_live_web_with_cookies` -> `aero_engine::js::hydrate_html_with_js`, loading the unmodified YouTube HTML and `<script>`s with Aero's `CookieJar`, `MSE`, `WebAudio`, `HTMLMediaElement`, `WebGL`, and `WebAssembly` (`wasmi`).
- **Existing Desktop Feed/Watch Path**: Preserved for `https://www.youtube.com` desktop feed/search/watch compatibility so existing UI & playback features continue operating without regression.

## 3. JavaScript, DOM, MSE, & Web Audio Compatibility

| Subsystem | Status | Details |
|---|---|---|
| `Promise`, `async/await`, `fetch`, `XHR` | Implemented | Sync/async bridge in `web_runtime.rs` with binary `ArrayBuffer` support |
| `EventTarget`, `Event`, `CustomEvent`, Timers | Implemented | `setTimeout`, `setInterval`, `requestAnimationFrame`, `queueMicrotask` |
| `TextEncoder`, `TextDecoder`, `AbortController`, `URL`, `URLSearchParams` | Implemented | Including `URL.createObjectURL` / `URL.revokeObjectURL` |
| `HTMLMediaElement` / `HTMLVideoElement` | Implemented | `play()`, `pause()`, `load()`, `currentTime` seeking, `buffered`, `seekable`, `readyState`, `networkState`, `canPlayType`, lifecycle events (`loadedmetadata`, `loadeddata`, `canplay`, `canplaythrough`, `play`, `playing`, `pause`, `seeking`, `seeked`, `timeupdate`, `ended`) |
| `MediaSource` / `SourceBuffer` | Partially Implemented | `isTypeSupported`, `addSourceBuffer`, `removeSourceBuffer`, `duration`, `endOfStream(error?)`, `appendBuffer`, `remove`, `abort`, `changeType`, `MseMediaPipeline` bridge; full out-of-order MP4 `moof`/`mdat` frame-accurate PTS timeline for arbitrary `base.js` MSE segments is partial |
| `Web Audio API` | Partially Implemented | `AudioContext`, `webkitAudioContext`, `AudioBuffer`, `AudioBufferSourceNode`, `GainNode`, `AudioDestinationNode`, float32->S16LE mixing (`mix_webaudio_to_s16le`); complex DSP nodes (`BiquadFilterNode`, `AnalyserNode`, `AudioWorklet`) are not implemented |
| `WebGL` & `WebAssembly` | Implemented (Subset) | Software 3D triangle rasterizer in `webgl.rs`; `wasmi` Wasm execution in `wasm_runtime.rs` |

## 4. Audio / Video Pipeline & Supported Formats

```text
SourceBuffer.appendBuffer() / Live Range Stream
        |
        v
MseMediaPipeline / WebmStreamDemuxer / MP4 Sniffer
        |
        +-----------------------+
        |                       |
        v                       v
Video Decoders             Audio Decoders
- PureVp9Decoder           - PureOpusDecoder (opus-pure)
- PureAv1Decoder (rav1d)   - symphonia (AAC/MP3/Vorbis/FLAC/WAV)
- H264Decoder (openh264)   - Web Audio mixer (mix_webaudio_to_s16le)
        |                       |
        v                       v
  0x00RRGGBB ARGB         DirectAudioSink (dlopen libpulse-simple.so.0)
                          with pw-cat / aplay fallback
```

## 5. Cookie, Session, & Security Model

- `CookieJar` (`crates/aero-engine/src/net.rs`) enforces:
  - Domain scope matching (`host_only` vs `.domain` suffix; rejects cross-domain and single-label TLD cookies)
  - RFC 6265 `Path` boundary matching
  - `Secure` (`https://` only), `HttpOnly` (strictly excluded from `document_cookie_for_url`), `SameSite` (`Strict` / `Lax` / `None`)
  - `__Secure-` and `__Host-` prefix validation
  - `Max-Age` expiration, `Max-Age=0` deletion, `prune_expired()`, and `Browser::logout_clear_cookies()`
  - TSV persistence in `~/.local/share/aero-browser/cookies.tsv` (never logged)
- **Strict Security Policy**: Aero Browser does **not** bypass BotGuard, forge `poToken`s, spoof client attestation, or disable TLS certificate validation. When YouTube returns HTTP 401 or HTTP 403 (such as unauthenticated CDN restrictions past ~31 seconds), `Tab::fetch_live_web_with_cookies` reports the actual HTTP status error cleanly.

## 6. Known Limitations & Testing Status

- **YouTube Unauthenticated CDN 31s Gate**: Without a real signed-in session or official YouTube player attestation accepted by Google's servers, YouTube's CDN enforces HTTP 403 past ~31s on unauthenticated streams.
- **Full `base.js` Hydration**: YouTube's desktop `base.js` relies on complex dynamic Polymer/ShadowDOM/IntersectionObserver/TrustedTypes/WebComponents patterns that may still encounter partial DOM coverage in headless `hydrate_html_with_js`.
- **Real End-to-End Official Web Player Playback**: Unit tests verify `CookieJar`, `MediaSource`/`SourceBuffer`, `HTMLMediaElement`, `AudioContext`, `PureAv1Decoder`, `H264Decoder`, `DirectAudioSink`, and `MseMediaPipeline`; live YouTube official `base.js` playback beyond 31s in-engine is **NOT TESTED** end-to-end against live YouTube servers.
