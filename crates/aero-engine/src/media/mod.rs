//! # Aero Media & Video Platform Engine
//!
//! Pure-Rust, `no_std + alloc` media pipeline supporting:
//! - Image decoding & scaling (`ImageSurface`, PPM, BMP)
//! - Container demuxing (ISOBMFF/MP4, WebM/EBML, Ogg sniffing)
//! - Adaptive streaming (HLS `.m3u8`, ABR selector, MSE `MediaSourceBuffer`, WebVTT captions)
//! - HTML5 `<video>` / `<audio>` `MediaPlayer` state machine

pub mod container;
pub mod image;
pub mod player;
pub mod streaming;

pub use container::{
    can_play_type, is_type_supported, parse_container_metadata, parse_mp4_metadata,
    parse_webm_metadata, sniff_container, ContainerFormat, MediaContainerInfo,
};
pub use image::ImageSurface;
pub use player::{MediaError, MediaPlayer, PlaybackState};
pub use streaming::{
    parse_webvtt, CaptionCue, DashManifest, HlsPlaylist, MediaSegment, MediaSource,
    MediaSourceBuffer, StreamVariant, TimeRanges,
};
