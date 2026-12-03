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
    mp4_demux: Mp4FragmentDemuxer,
    vp9: Option<PureVp9Decoder>,
    av1: Option<PureAv1Decoder>,
    h264: Option<H264Decoder>,
    opus: Option<PureOpusDecoder>,
    audio_sink: Option<DirectAudioSink>,
    pub buffered_video_frames: Vec<(u64, DecodedVideoFrame)>,
    pub buffered_audio_pcm_s16le: Vec<(u64, Vec<u8>)>,
    pub master_clock: super::audio::MasterAudioClock,
    pub hw_decoder: super::video_codecs::HardwareVideoDecoder,
    pub dropped_frames: u64,
    pub presented_frames: u64,
    pub last_error: Option<String>,
}

/// Real ISO-BMFF / Fragmented-MP4 (`moov`/`avcC` + `moof`/`traf`/`tfhd`/`tfdt`/`trun` + `mdat`) demuxer.
struct Mp4FragmentDemuxer {
    timescale: u32,
    nal_len_size: usize,
    avcc_extradata_annexb: Option<Vec<u8>>,
    sent_extradata: bool,
    init_segment_bytes: Option<Vec<u8>>,
}

impl Mp4FragmentDemuxer {
    fn new() -> Self {
        Self {
            timescale: 90_000,
            nal_len_size: 4,
            avcc_extradata_annexb: None,
            sent_extradata: false,
            init_segment_bytes: None,
        }
    }

    fn parse_boxes(data: &[u8], mut f: impl FnMut(&[u8; 4], usize, &[u8])) {
        let mut off = 0usize;
        while off + 8 <= data.len() {
            let size32 =
                u32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
                    as usize;
            let box_type: [u8; 4] = [data[off + 4], data[off + 5], data[off + 6], data[off + 7]];
            let (hdr, total) = if size32 == 1 && off + 16 <= data.len() {
                let s64 = u64::from_be_bytes([
                    data[off + 8],
                    data[off + 9],
                    data[off + 10],
                    data[off + 11],
                    data[off + 12],
                    data[off + 13],
                    data[off + 14],
                    data[off + 15],
                ]) as usize;
                (16, s64)
            } else if size32 == 0 {
                (8, data.len() - off)
            } else {
                (8, size32)
            };
            if total < hdr || off + total > data.len() {
                break;
            }
            f(&box_type, off, &data[off + hdr..off + total]);
            off += total;
        }
    }

    fn scan_moov(&mut self, payload: &[u8]) {
        Self::parse_boxes(payload, |ty, _, body| match ty {
            b"trak" | b"mdia" | b"minf" | b"stbl" => self.scan_moov(body),
            b"mdhd" => {
                if body.len() >= 20 {
                    let ver = body[0];
                    let ts = if ver == 1 && body.len() >= 24 {
                        u32::from_be_bytes([body[20], body[21], body[22], body[23]])
                    } else {
                        u32::from_be_bytes([body[12], body[13], body[14], body[15]])
                    };
                    if ts > 0 {
                        self.timescale = ts;
                    }
                }
            }
            b"stsd" => {
                if body.len() > 8 {
                    self.scan_moov(&body[8..]);
                }
            }
            b"avc1" | b"avc3" => {
                if body.len() > 78 {
                    self.scan_moov(&body[78..]);
                }
            }
            b"avcC" => {
                if let Some((nal_len, annexb)) = parse_avcc_to_annexb(body) {
                    self.nal_len_size = nal_len;
                    self.avcc_extradata_annexb = Some(annexb);
                    self.sent_extradata = false;
                }
            }
            _ => {}
        });
    }

    /// Extracts `(pts_ms, raw_or_annexb_sample_bytes)` from a `moof` + `mdat` segment,
    /// applying `trun` `0x0800` composition-time offsets (`cts`) for B-frame PTS accuracy.
    fn extract_samples(
        &mut self,
        segment: &[u8],
        convert_avcc_to_annexb: bool,
    ) -> Vec<(u64, Vec<u8>)> {
        let mut out = Vec::new();
        let mut last_moof_off: Option<usize> = None;
        type TrunPendingRun = (u64, Vec<(u32, u32, i32)>, Option<i32>);
        let mut pending_runs: Vec<TrunPendingRun> = Vec::new();
        let mut has_moov = false;

        Self::parse_boxes(segment, |ty, box_off, body| {
            if ty == b"moov" {
                has_moov = true;
                self.scan_moov(body);
            } else if ty == b"moof" {
                last_moof_off = Some(box_off);
                pending_runs.clear();
                Self::parse_boxes(body, |cty, _, cbody| {
                    if cty == b"traf" {
                        let mut def_dur = 3000u32;
                        let mut def_size = 0u32;
                        let mut base_decode = 0u64;
                        Self::parse_boxes(cbody, |tty, _, tbody| match tty {
                            b"tfhd" => {
                                if tbody.len() >= 8 {
                                    let flags =
                                        u32::from_be_bytes([0, tbody[1], tbody[2], tbody[3]]);
                                    let mut p = 8usize;
                                    if flags & 0x01 != 0 {
                                        p += 8;
                                    }
                                    if flags & 0x02 != 0 {
                                        p += 4;
                                    }
                                    if flags & 0x08 != 0 && p + 4 <= tbody.len() {
                                        def_dur = u32::from_be_bytes([
                                            tbody[p],
                                            tbody[p + 1],
                                            tbody[p + 2],
                                            tbody[p + 3],
                                        ]);
                                        p += 4;
                                    }
                                    if flags & 0x10 != 0 && p + 4 <= tbody.len() {
                                        def_size = u32::from_be_bytes([
                                            tbody[p],
                                            tbody[p + 1],
                                            tbody[p + 2],
                                            tbody[p + 3],
                                        ]);
                                    }
                                }
                            }
                            b"tfdt" => {
                                if tbody.len() >= 8 {
                                    let ver = tbody[0];
                                    base_decode = if ver == 1 && tbody.len() >= 12 {
                                        u64::from_be_bytes([
                                            tbody[4], tbody[5], tbody[6], tbody[7], tbody[8],
                                            tbody[9], tbody[10], tbody[11],
                                        ])
                                    } else {
                                        u32::from_be_bytes([tbody[4], tbody[5], tbody[6], tbody[7]])
                                            as u64
                                    };
                                }
                            }
                            b"trun" if tbody.len() >= 8 => {
                                let ver = tbody[0];
                                let flags = u32::from_be_bytes([0, tbody[1], tbody[2], tbody[3]]);
                                let count =
                                    u32::from_be_bytes([tbody[4], tbody[5], tbody[6], tbody[7]])
                                        as usize;
                                let mut p = 8usize;
                                let data_offset = if flags & 0x0001 != 0 && p + 4 <= tbody.len() {
                                    let d = i32::from_be_bytes([
                                        tbody[p],
                                        tbody[p + 1],
                                        tbody[p + 2],
                                        tbody[p + 3],
                                    ]);
                                    p += 4;
                                    Some(d)
                                } else {
                                    None
                                };
                                if flags & 0x0004 != 0 {
                                    p += 4;
                                }
                                let mut samples = Vec::with_capacity(count.min(4096));
                                for _ in 0..count.min(4096) {
                                    let dur = if flags & 0x0100 != 0 && p + 4 <= tbody.len() {
                                        let v = u32::from_be_bytes([
                                            tbody[p],
                                            tbody[p + 1],
                                            tbody[p + 2],
                                            tbody[p + 3],
                                        ]);
                                        p += 4;
                                        v
                                    } else {
                                        def_dur
                                    };
                                    let sz = if flags & 0x0200 != 0 && p + 4 <= tbody.len() {
                                        let v = u32::from_be_bytes([
                                            tbody[p],
                                            tbody[p + 1],
                                            tbody[p + 2],
                                            tbody[p + 3],
                                        ]);
                                        p += 4;
                                        v
                                    } else {
                                        def_size
                                    };
                                    if flags & 0x0400 != 0 {
                                        p += 4;
                                    }
                                    let cts = if flags & 0x0800 != 0 && p + 4 <= tbody.len() {
                                        let raw_bytes =
                                            [tbody[p], tbody[p + 1], tbody[p + 2], tbody[p + 3]];
                                        p += 4;
                                        if ver == 1 {
                                            i32::from_be_bytes(raw_bytes)
                                        } else {
                                            u32::from_be_bytes(raw_bytes) as i32
                                        }
                                    } else {
                                        0
                                    };
                                    samples.push((dur, sz, cts));
                                }
                                pending_runs.push((base_decode, samples, data_offset));
                            }
                            _ => {}
                        });
                    }
                });
            } else if ty == b"mdat" {
                let ts = self.timescale.max(1) as u64;
                let mdat_payload_start = box_off + 8;
                for (base_dts, samples, data_offset) in &pending_runs {
                    let mut cursor = match (last_moof_off, data_offset) {
                        (Some(moof_off), Some(doff))
                            if (moof_off as isize + *doff as isize) >= 0 =>
                        {
                            (moof_off as isize + *doff as isize) as usize
                        }
                        _ => mdat_payload_start,
                    };
                    let mut dts = *base_dts;
                    for &(dur, sz, cts) in samples {
                        let ssz = sz as usize;
                        if ssz > 0 && cursor + ssz <= segment.len() {
                            let raw = &segment[cursor..cursor + ssz];
                            let pts = (dts as i64 + cts as i64).max(0) as u64;
                            let pts_ms = (pts * 1000) / ts;
                            let sample_bytes = if convert_avcc_to_annexb {
                                avcc_sample_to_annexb(raw, self.nal_len_size)
                            } else {
                                raw.to_vec()
                            };
                            if !sample_bytes.is_empty() {
                                out.push((pts_ms, sample_bytes));
                            }
                        }
                        cursor = cursor.saturating_add(ssz);
                        dts = dts.saturating_add(dur as u64);
                    }
                }
                pending_runs.clear();
            }
        });
        if has_moov && self.init_segment_bytes.is_none() {
            self.init_segment_bytes = Some(segment.to_vec());
        }
        out
    }
}

fn parse_avcc_to_annexb(avcc: &[u8]) -> Option<(usize, Vec<u8>)> {
    if avcc.len() < 7 {
        return None;
    }
    let nal_len_size = ((avcc[4] & 0x03) + 1) as usize;
    let num_sps = (avcc[5] & 0x1F) as usize;
    let mut p = 6usize;
    let mut out = Vec::new();
    for _ in 0..num_sps {
        if p + 2 > avcc.len() {
            return None;
        }
        let len = u16::from_be_bytes([avcc[p], avcc[p + 1]]) as usize;
        p += 2;
        if p + len > avcc.len() {
            return None;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&avcc[p..p + len]);
        p += len;
    }
    if p < avcc.len() {
        let num_pps = avcc[p] as usize;
        p += 1;
        for _ in 0..num_pps {
            if p + 2 > avcc.len() {
                break;
            }
            let len = u16::from_be_bytes([avcc[p], avcc[p + 1]]) as usize;
            p += 2;
            if p + len > avcc.len() {
                break;
            }
            out.extend_from_slice(&[0, 0, 0, 1]);
            out.extend_from_slice(&avcc[p..p + len]);
            p += len;
        }
    }
    Some((nal_len_size, out))
}

fn avcc_sample_to_annexb(sample: &[u8], nal_len_size: usize) -> Vec<u8> {
    if sample.starts_with(&[0, 0, 0, 1]) || sample.starts_with(&[0, 0, 1]) {
        return sample.to_vec();
    }
    let lsz = nal_len_size.clamp(1, 4);
    let mut p = 0usize;
    let mut out = Vec::with_capacity(sample.len() + 16);
    while p + lsz <= sample.len() {
        let mut nal_len = 0usize;
        for i in 0..lsz {
            nal_len = (nal_len << 8) | (sample[p + i] as usize);
        }
        p += lsz;
        if nal_len == 0 || p + nal_len > sample.len() {
            break;
        }
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[p..p + nal_len]);
        p += nal_len;
    }
    out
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
            mp4_demux: Mp4FragmentDemuxer::new(),
            vp9,
            av1,
            h264,
            opus,
            audio_sink,
            buffered_video_frames: Vec::new(),
            buffered_audio_pcm_s16le: Vec::new(),
            master_clock: super::audio::MasterAudioClock::default(),
            hw_decoder: super::video_codecs::HardwareVideoDecoder::probe(),
            dropped_frames: 0,
            presented_frames: 0,
            last_error: None,
        }
    }

    /// Enforces a bounded MSE frame buffer quota by evicting oldest frames when exceeding `max_frames`.
    pub fn evict_if_over_quota(&mut self, max_frames: usize) {
        if self.buffered_video_frames.len() > max_frames {
            let excess = self.buffered_video_frames.len() - max_frames;
            self.buffered_video_frames.drain(0..excess);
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
                let samples = self.mp4_demux.extract_samples(bytes, false);
                if self.audio_codec == AudioCodecKind::Opus && !samples.is_empty() {
                    let mut decoded_pcm = Vec::new();
                    if let Some(dec) = self.opus.as_mut() {
                        for (pts_ms, pkt) in samples {
                            if let Some(pcm) = dec.decode_packet_s16le(&pkt) {
                                decoded_pcm.push((pts_ms, pcm));
                            }
                        }
                    }
                    for (pts_ms, pcm) in decoded_pcm {
                        if let Some(sink) = self.audio_sink.as_ref() {
                            let _ = sink.write_s16le(&pcm);
                        }
                        self.push_audio_pcm(pts_ms, pcm);
                        a_count += 1;
                    }
                } else {
                    let first_pts = samples.first().map(|(p, _)| *p).unwrap_or(0);
                    let mut combined;
                    let audio_input = if let Some(ref init) = self.mp4_demux.init_segment_bytes {
                        if !samples.is_empty() {
                            combined = Vec::with_capacity(init.len() + bytes.len());
                            combined.extend_from_slice(init);
                            combined.extend_from_slice(bytes);
                            combined.as_slice()
                        } else {
                            bytes
                        }
                    } else {
                        bytes
                    };
                    if let Some(dec) = decode_audio_to_pcm_s16le(audio_input, Some("mp4")) {
                        let pcm = resample_to_48khz_stereo_s16le(&dec);
                        if !pcm.is_empty() {
                            if let Some(sink) = self.audio_sink.as_ref() {
                                let _ = sink.write_s16le(&pcm);
                            }
                            self.push_audio_pcm(first_pts, pcm);
                            a_count += 1;
                        }
                    }
                }
            }
            let mut decoded_frames: Vec<(u64, DecodedVideoFrame)> = Vec::new();
            if self.video_codec == VideoCodecKind::H264 {
                let samples = self.mp4_demux.extract_samples(bytes, true);
                if let Some(dec) = self.h264.as_mut() {
                    if !self.mp4_demux.sent_extradata {
                        if let Some(extra) = self.mp4_demux.avcc_extradata_annexb.as_ref() {
                            let _ = dec.decode_annexb_to_argb(extra);
                            self.mp4_demux.sent_extradata = true;
                        }
                    }
                    if samples.is_empty() {
                        if let Some(vf) = dec.decode_annexb_to_argb(bytes) {
                            decoded_frames.push((0, vf));
                        }
                    } else {
                        for (pts_ms, annexb) in samples {
                            if let Some(vf) = dec.decode_annexb_to_argb(&annexb) {
                                decoded_frames.push((pts_ms, vf));
                            }
                        }
                    }
                }
            } else if self.video_codec == VideoCodecKind::Av1 {
                let samples = self.mp4_demux.extract_samples(bytes, false);
                if let Some(dec) = self.av1.as_mut() {
                    if samples.is_empty() {
                        if let Some(vf) = dec.decode_obu_to_argb(bytes) {
                            decoded_frames.push((0, vf));
                        }
                    } else {
                        for (pts_ms, obu) in samples {
                            if let Some(vf) = dec.decode_obu_to_argb(&obu) {
                                decoded_frames.push((pts_ms, vf));
                            }
                        }
                    }
                }
            }
            for (pts_ms, vf) in decoded_frames {
                self.push_video_frame(pts_ms, vf);
                v_count += 1;
            }
        } else {
            self.last_error = Some(format!("Unsupported MSE container for {}", self.mime_type));
        }

        (v_count, a_count)
    }

    /// Exposes extracted `(pts_ms, sample_bytes)` from a fragmented MP4 segment.
    pub fn extract_mp4_samples(
        &mut self,
        segment: &[u8],
        convert_avcc_to_annexb: bool,
    ) -> Vec<(u64, Vec<u8>)> {
        self.mp4_demux
            .extract_samples(segment, convert_avcc_to_annexb)
    }

    fn push_video_frame(&mut self, pts_ms: u64, frame: DecodedVideoFrame) {
        // Bounded buffer (max 120 frames) to prevent unbounded memory growth,
        // inserted in presentation-timestamp (`pts_ms`) order for B-frame reordering.
        if self.buffered_video_frames.len() >= 120 {
            self.buffered_video_frames.remove(0);
        }
        let pos = self
            .buffered_video_frames
            .partition_point(|(p, _)| *p <= pts_ms);
        self.buffered_video_frames.insert(pos, (pts_ms, frame));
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

    /// Selects the next video frame using the sample-accurate `MasterAudioClock`
    /// and applies frame-drop (>40ms late) / frame-hold (>20ms early) A/V sync policy.
    pub fn next_video_frame_synced(
        &mut self,
        clock: &super::audio::MasterAudioClock,
    ) -> (super::audio::AvSyncDecision, Option<&DecodedVideoFrame>) {
        let audio_ms = clock.audio_pts_ms();
        while self.buffered_video_frames.len() > 1 {
            let pts = self.buffered_video_frames[0].0;
            if clock.sync_video_frame(pts) == super::audio::AvSyncDecision::Drop {
                self.buffered_video_frames.remove(0);
            } else {
                break;
            }
        }
        if let Some((pts, _)) = self.buffered_video_frames.first() {
            let decision = clock.sync_video_frame(*pts);
            let frame = self.frame_at_ms(audio_ms);
            (decision, frame)
        } else {
            (super::audio::AvSyncDecision::Present, None)
        }
    }
}

/// Dynamic ABR variant selector based on player CSS box size, devicePixelRatio, and measured bandwidth.
pub fn choose_abr_height_for_viewport(
    css_width: f32,
    css_height: f32,
    dpr: f32,
    estimated_bps: u64,
    available_heights: &[u32],
) -> u32 {
    if available_heights.is_empty() {
        return 720;
    }
    let target_px_h = (css_height.max(180.0) * dpr.max(1.0)).round() as u32;
    let max_bw_height = if estimated_bps >= 8_000_000 {
        2160
    } else if estimated_bps >= 4_000_000 {
        1080
    } else if estimated_bps >= 2_000_000 {
        720
    } else if estimated_bps >= 900_000 {
        480
    } else {
        360
    };
    let _ = css_width;
    let cap = target_px_h.min(max_bw_height);
    let mut best = *available_heights.iter().min().unwrap_or(&360);
    for &h in available_heights {
        if h <= cap && h > best {
            best = h;
        }
    }
    best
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
