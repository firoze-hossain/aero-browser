# ADR 0003: In-Process Media Pipeline & Zero Subprocess Hacks

## Status
Accepted

## Context
Spawning external binaries (`curl`, `yt-dlp`, `pw-cat`, `aplay`, `kill`) introduces fragile OS dependencies, latency, process leaks, and non-portable failure modes.

## Decision
1. All HTTP/2, HTTP/3, and Range media streaming runs in-process via `reqwest`/`rustls` and `quinn`/`h3`.
2. Video/audio demuxing & decoding runs in-process (`WebmStreamDemuxer`, `Mp4FragmentDemuxer`, `PureVp9Decoder`, `PureAv1Decoder` (`rav1d`), `H264Decoder` (`openh264`), `PureOpusDecoder`, `symphonia`).
3. Audio output runs in-process via `DirectAudioSink` (`dlopen("libpulse-simple.so.0")` on Linux) and `WebAudioMixer`.
