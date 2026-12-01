//! # Native MSE-to-Decoder Pipeline & Web Audio PCM Mixer
//!
//! Connects MSE `SourceBuffer.appendBuffer()` media segments to Aero's pure-Rust
//! demuxers and decoders (`WebmStreamDemuxer`, `PureVp9Decoder`, `PureAv1Decoder`,
//! `H264Decoder`, `PureOpusDecoder`, `symphonia`) and `DirectAudioSink`.

use super::{
    decode_audio_to_pcm_s16le, resample_to_48khz_stereo_s16le, sniff_container, ContainerFormat,
    DecodedVideoFrame, DirectAudioSink, H264Decoder, PureAv1Decoder, PureOpusDecoder,
    PureVp9Decoder, WebmStreamDemuxer,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodecKind {
    Vp9,
    Av1,
    H264,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioCodecKind {
    Opus,
    Aac,
    Vorbis,
    Unknown,
}

/// Native Rust MSE decoding pipeline bound to a `SourceBuffer` mimeType.
pub struct MseMediaPipeline {
    pub mime_type: String,
    pub video_codec: VideoCodecKind,
    pub audio_codec: AudioCodecKind,
    webm_demux: WebmStreamDemuxer,
    vp9: Option<PureVp9Decoder>,
    av1: Option<PureAv1Decoder>,
    h264: Option<H264Decoder>,
    opus: Option<PureOpusDecoder>,
    audio_sink: Option<DirectAudioSink>,
    pub buffered_video_frames: Vec<(u64, DecodedVideoFrame)>,
    pub buffered_audio_pcm_s16le: Vec<(u64, Vec<u8>)>,
    pub last_error: Option<String>,
}

impl MseMediaPipeline {
    pub fn new(mime_type: &str, open_audio_device: bool) -> Self {
        let lower = mime_type.to_ascii_lowercase();
        let video_codec = if lower.contains("vp9") || lower.contains("vp09") {
            VideoCodecKind::Vp9
        } else if lower.contains("av01") || lower.contains("av1") {
            VideoCodecKind::Av1
        } else if lower.contains("avc1") || lower.contains("h264") {
            VideoCodecKind::H264
        } else {
            VideoCodecKind::Unknown
        };
        let audio_codec = if lower.contains("opus") {
            AudioCodecKind::Opus
        } else if lower.contains("mp4a") || lower.contains("aac") {
            AudioCodecKind::Aac
        } else if lower.contains("vorbis") {
            AudioCodecKind::Vorbis
        } else {
            AudioCodecKind::Unknown
        };

        let vp9 = if video_codec == VideoCodecKind::Vp9 {
            Some(PureVp9Decoder::new())
        } else {
            None
        };
        let av1 = if video_codec == VideoCodecKind::Av1 {
            PureAv1Decoder::new()
        } else {
            None
        };
        let h264 = if video_codec == VideoCodecKind::H264 {
            H264Decoder::new()
        } else {
            None
        };
        let opus = if audio_codec == AudioCodecKind::Opus {
            PureOpusDecoder::new(48_000, 2)
        } else {
            None
        };
        let audio_sink = if open_audio_device && audio_codec != AudioCodecKind::Unknown {
            DirectAudioSink::open_48khz_stereo_s16le("Aero Browser MSE")
        } else {
            None
        };

        Self {
            mime_type: mime_type.to_owned(),
            video_codec,
            audio_codec,
            webm_demux: WebmStreamDemuxer::new(),
            vp9,
            av1,
            h264,
            opus,
            audio_sink,
            buffered_video_frames: Vec::new(),
            buffered_audio_pcm_s16le: Vec::new(),
            last_error: None,
        }
    }

    /// Switches codecs when `SourceBuffer.changeType(newMime)` is called.
    pub fn change_type(&mut self, new_mime: &str) {
        let open_dev = self.audio_sink.is_some();
        *self = Self::new(new_mime, open_dev);
    }

    /// Ingests an appended MSE segment (`bytes`) and decodes ready frames/PCM.
    /// Returns `(decoded_video_frames, decoded_audio_chunks)`.
    pub fn append_segment(&mut self, bytes: &[u8]) -> (usize, usize) {
        if bytes.is_empty() {
            return (0, 0);
        }
        let mut v_count = 0usize;
        let mut a_count = 0usize;

        let container = sniff_container(bytes);
        if matches!(container, ContainerFormat::WebM)
            || self.mime_type.to_ascii_lowercase().contains("webm")
        {
            self.webm_demux.push(bytes);
            while let Some(frame) = self.webm_demux.next_frame() {
                match self.video_codec {
                    VideoCodecKind::Vp9 => {
                        if let Some(dec) = self.vp9.as_mut() {
                            for (w, h, argb) in dec.decode_to_argb(&frame.data, frame.pts_ms as i64)
                            {
                                self.push_video_frame(
                                    frame.pts_ms,
                                    DecodedVideoFrame {
                                        width: w as u32,
                                        height: h as u32,
                                        argb,
                                    },
                                );
                                v_count += 1;
                            }
                        }
                    }
                    VideoCodecKind::Av1 => {
                        if let Some(dec) = self.av1.as_mut() {
                            if let Some(vf) = dec.decode_obu_to_argb(&frame.data) {
                                self.push_video_frame(frame.pts_ms, vf);
                                v_count += 1;
                            }
                        }
                    }
                    VideoCodecKind::H264 | VideoCodecKind::Unknown => {}
                }

                if self.audio_codec == AudioCodecKind::Opus {
                    if let Some(dec) = self.opus.as_mut() {
                        if let Some(pcm) = dec.decode_packet_s16le(&frame.data) {
                            if let Some(sink) = self.audio_sink.as_ref() {
                                let _ = sink.write_s16le(&pcm);
                            }
                            self.push_audio_pcm(frame.pts_ms, pcm);
                            a_count += 1;
                        }
                    }
                }
            }
        } else if matches!(container, ContainerFormat::Mp4)
            || self.mime_type.to_ascii_lowercase().contains("mp4")
        {
            if self.audio_codec != AudioCodecKind::Unknown {
                if let Some(dec) = decode_audio_to_pcm_s16le(bytes, Some("mp4")) {
                    let pcm = resample_to_48khz_stereo_s16le(&dec);
                    if !pcm.is_empty() {
                        if let Some(sink) = self.audio_sink.as_ref() {
                            let _ = sink.write_s16le(&pcm);
                        }
                        self.push_audio_pcm(0, pcm);
                        a_count += 1;
                    }
                }
            }
            if self.video_codec == VideoCodecKind::H264 {
                if let Some(dec) = self.h264.as_mut() {
                    if let Some(vf) = dec.decode_annexb_to_argb(bytes) {
                        self.push_video_frame(0, vf);
                        v_count += 1;
                    }
                }
            } else if self.video_codec == VideoCodecKind::Av1 {
                if let Some(dec) = self.av1.as_mut() {
                    if let Some(vf) = dec.decode_obu_to_argb(bytes) {
                        self.push_video_frame(0, vf);
                        v_count += 1;
                    }
                }
            }
        } else {
            self.last_error = Some(format!("Unsupported MSE container for {}", self.mime_type));
        }

        (v_count, a_count)
    }

    fn push_video_frame(&mut self, pts_ms: u64, frame: DecodedVideoFrame) {
        // Bounded buffer (max 120 frames) to prevent unbounded memory growth.
        if self.buffered_video_frames.len() >= 120 {
            self.buffered_video_frames.remove(0);
        }
        self.buffered_video_frames.push((pts_ms, frame));
    }

    fn push_audio_pcm(&mut self, pts_ms: u64, pcm: Vec<u8>) {
        if self.buffered_audio_pcm_s16le.len() >= 256 {
            self.buffered_audio_pcm_s16le.remove(0);
        }
        self.buffered_audio_pcm_s16le.push((pts_ms, pcm));
    }

    /// Removes buffered frames inside `[start_ms, end_ms)` when `SourceBuffer.remove` is called.
    pub fn remove_range_ms(&mut self, start_ms: u64, end_ms: u64) {
        self.buffered_video_frames
            .retain(|(pts, _)| *pts < start_ms || *pts >= end_ms);
        self.buffered_audio_pcm_s16le
            .retain(|(pts, _)| *pts < start_ms || *pts >= end_ms);
    }

    /// Returns the video frame closest to `target_ms` without exceeding it.
    pub fn frame_at_ms(&self, target_ms: u64) -> Option<&DecodedVideoFrame> {
        self.buffered_video_frames
            .iter()
            .rev()
            .find(|(pts, _)| *pts <= target_ms)
            .or_else(|| self.buffered_video_frames.first())
            .map(|(_, f)| f)
    }
}

/// Mixes float32 `[-1.0, 1.0]` Web Audio channels with gain into interleaved 48 kHz stereo `S16LE` PCM.
pub fn mix_webaudio_to_s16le(channels: &[Vec<f32>], gain: f32) -> Vec<u8> {
    if channels.is_empty() {
        return Vec::new();
    }
    let frames = channels.iter().map(|c| c.len()).max().unwrap_or(0);
    if frames == 0 {
        return Vec::new();
    }
    let ch0 = &channels[0];
    let ch1 = channels.get(1).unwrap_or(ch0);
    let mut out = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let l = (ch0.get(i).copied().unwrap_or(0.0) * gain).clamp(-1.0, 1.0);
        let r = (ch1.get(i).copied().unwrap_or(0.0) * gain).clamp(-1.0, 1.0);
        let li = (l * 32767.0) as i16;
        let ri = (r * 32767.0) as i16;
        out.extend_from_slice(&li.to_le_bytes());
        out.extend_from_slice(&ri.to_le_bytes());
    }
    out
}
