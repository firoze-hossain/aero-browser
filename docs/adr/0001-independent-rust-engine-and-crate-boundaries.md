# ADR 0001: Independent Rust Engine & Crate Boundaries

## Status
Accepted

## Context
Aero Browser must remain completely independent of Chromium, Blink, WebKit, Gecko, CEF, and `wry`, while still shipping a fast, maintainable, standards-progressive browser.

## Decision
1. All browser engine subsystems live in `crates/aero-engine` with a `no_std + alloc` core so the same engine powers both desktop (`std`) and NovaOS targets.
2. Vetted pure-Rust ecosystem crates (`boa_engine`, `wasmi`, `rav1d`, `symphonia`, `reqwest`/`rustls`, `quinn`/`h3`, `winit`, `softbuffer`) are wrapped behind Aero's own module/crate boundaries (`aero_engine::js`, `aero_engine::media`, `aero_engine::net`, `aero_ui`) so any component can be replaced in-house over time without breaking consumers.
