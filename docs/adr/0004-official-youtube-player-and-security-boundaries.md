# ADR 0004: Official YouTube Player & Strict Security Boundaries

## Status
Accepted

## Context
YouTube enforces BotGuard/`poToken` attestation on unauthenticated streams and serves complex Polymer/WebComponents/`MSE` JS (`base.js`, `kevlar_base`).

## Decision
1. Never bypass BotGuard, forge `poToken`s, spoof client attestation, or disable TLS certificate validation.
2. Load YouTube's official unmodified web player (`m.youtube.com`, `/shorts/`, `official=1`) through Aero's standard `JsTabSession`, `CookieJar`, `MSE`, `WebAudio`, and `DirectAudioSink` pipeline, surfacing HTTP 401/403/network errors directly.
3. Gate legacy synthetic YouTube shortcuts behind an optional disabled-by-default feature flag where applicable.
