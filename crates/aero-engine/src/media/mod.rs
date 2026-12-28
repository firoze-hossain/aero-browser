//! # Aero Media & Video Platform Engine
//!
//! Pure-Rust, `no_std + alloc` media pipeline supporting:
//! - Image decoding & scaling (`ImageSurface`, PPM, BMP)
//! - Container demuxing (ISOBMFF/MP4, WebM/EBML, Ogg sniffing)
//! - Adaptive streaming (HLS `.m3u8`, ABR selector, MSE `MediaSourceBuffer`, WebVTT captions)
//! - HTML5 `<video>` / `<audio>` `MediaPlayer` state machine

#[cfg(feature = "std")]
pub mod audio;
pub mod container;
pub mod image;
#[cfg(feature = "std")]
pub mod mse_pipeline;
pub mod player;
pub mod streaming;
#[cfg(feature = "std")]
pub mod video_codecs;
#[cfg(feature = "std")]
pub mod webaudio_mixer;
#[cfg(feature = "std")]
pub mod webm_decode;

#[cfg(feature = "std")]
pub use audio::{
    decode_audio_to_pcm_s16le, resample_to_48khz_stereo_s16le, AvSyncDecision, DecodedAudio,
    DirectAudioSink, MasterAudioClock, PcmRingBuffer,
};

pub use container::{
    can_play_type, is_type_supported, parse_container_metadata, parse_mp4_metadata,
    parse_webm_metadata, sniff_container, ContainerFormat, MediaContainerInfo,
};
pub use image::ImageSurface;
#[cfg(feature = "std")]
pub use mse_pipeline::{mix_webaudio_to_s16le, AudioCodecKind, MseMediaPipeline, VideoCodecKind};
pub use player::{MediaError, MediaPlayer, PlaybackState};
pub use streaming::{
    parse_webvtt, CaptionCue, DashManifest, HlsPlaylist, MediaSegment, MediaSource,
    MediaSourceBuffer, StreamVariant, TimeRanges,
};
#[cfg(feature = "std")]
pub use video_codecs::{
    DecodedVideoFrame, H264Decoder, HardwareDecoderKind, HardwareVideoDecoder, PureAv1Decoder,
};
#[cfg(feature = "std")]
pub use webaudio_mixer::{
    AnalyserState, BiquadFilterState, BiquadFilterType, ScheduledVoice, WebAudioMixer,
};
#[cfg(feature = "std")]
pub use webm_decode::{PureOpusDecoder, PureVp9Decoder, WebmFrame, WebmStreamDemuxer};
