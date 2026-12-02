//! # Pure-Rust WebM Stream Demuxer + VP9 & Opus Decoders
//!
//! Incremental EBML/Matroska demuxer paired with `filmcraft-vp9` (VP9 video)
//! and `opus-pure` (Opus audio) for zero-GStreamer native Rust playback.

use std::collections::VecDeque;

use filmcraft_vp9::{Decoder as Vp9Decoder, Picture};
use opus_pure::OpusDecoder;

/// A single demuxed elementary frame from a WebM `SimpleBlock` / `Block`.
#[derive(Debug, Clone)]
pub struct WebmFrame {
    pub track_number: u64,
    pub pts_ms: u64,
    pub data: Vec<u8>,
}

/// Streaming Matroska/WebM EBML demuxer for incremental network byte chunks.
pub struct WebmStreamDemuxer {
    buf: Vec<u8>,
    pos: usize,
    timecode_scale_ns: u64,
    cluster_timecode: u64,
    pending_frames: VecDeque<WebmFrame>,
}

impl Default for WebmStreamDemuxer {
    fn default() -> Self {
        Self::new()
    }
}

impl WebmStreamDemuxer {
    pub fn new() -> Self {
        Self {
            buf: Vec::new(),
            pos: 0,
            timecode_scale_ns: 1_000_000,
            cluster_timecode: 0,
            pending_frames: VecDeque::new(),
        }
    }

    /// Appends incoming WebM bytes and compacts consumed prefix bytes.
    pub fn push(&mut self, chunk: &[u8]) {
        if self.pos > 65_536 && self.pos >= self.buf.len() / 2 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        self.buf.extend_from_slice(chunk);
    }

    /// Extracts the next elementary frame (`SimpleBlock` / `Block`), returning `None`
    /// when more bytes are needed.
    pub fn next_frame(&mut self) -> Option<WebmFrame> {
        if let Some(f) = self.pending_frames.pop_front() {
            return Some(f);
        }
        loop {
            let rem = self.buf.get(self.pos..)?;
            if rem.len() < 4 {
                return None;
            }
            let (id, id_len) = read_ebml_id(rem)?;
            let (sz, sz_len, unknown_sz) = read_ebml_vint_size(rem.get(id_len..)?)?;
            let hdr_len = id_len + sz_len;

            // Container master elements: step directly into their children
            match id {
                // EBML (0x1A45DFA3), Segment (0x18538067), Cluster (0x1F43B675), BlockGroup (0xA0)
                0x1A45_DFA3 | 0x1853_8067 | 0x1F43_B675 | 0xA0 => {
                    self.pos += hdr_len;
                    continue;
                }
                _ => {}
            }

            if unknown_sz {
                self.pos += hdr_len;
                continue;
            }
            let sz_usize = sz as usize;
            if rem.len() < hdr_len + sz_usize {
                return None;
            }
            let payload_start = self.pos + hdr_len;
            let payload_end = payload_start + sz_usize;
            self.pos = payload_end;

            match id {
                // TimecodeScale (0x2AD7B1)
                0x002A_D7B1 => {
                    let s = read_uint(&self.buf[payload_start..payload_end]);
                    if s > 0 {
                        self.timecode_scale_ns = s;
                    }
                }
                // Cluster Timecode (0xE7)
                0xE7 => {
                    self.cluster_timecode = read_uint(&self.buf[payload_start..payload_end]);
                }
                // SimpleBlock (0xA3) or Block (0xA1)
                0xA3 | 0xA1 => {
                    self.push_block_frames_range(payload_start, payload_end);
                    if let Some(frame) = self.pending_frames.pop_front() {
                        return Some(frame);
                    }
                }
                _ => {}
            }
        }
    }

    fn push_block_frames_range(&mut self, start: usize, end: usize) {
        let payload = &self.buf[start..end];
        let Some((track_num, tr_len, _)) = read_ebml_vint_size(payload) else {
            return;
        };
        if payload.len() < tr_len + 3 {
            return;
        }
        let rel_tc = i16::from_be_bytes([payload[tr_len], payload[tr_len + 1]]) as i64;
        let flags = payload[tr_len + 2];
        let lacing = (flags >> 1) & 0x03;
        let data_start = tr_len + 3;
        let abs_tc = (self.cluster_timecode as i64 + rel_tc).max(0) as u64;
        let pts_ms = (abs_tc.saturating_mul(self.timecode_scale_ns)) / 1_000_000;

        let raw = &payload[data_start..];
        if raw.is_empty() {
            return;
        }
        if lacing == 0 {
            self.pending_frames.push_back(WebmFrame {
                track_number: track_num,
                pts_ms,
                data: raw.to_vec(),
            });
        } else {
            let slices = unlace_all(raw, lacing);
            if slices.is_empty() {
                self.pending_frames.push_back(WebmFrame {
                    track_number: track_num,
                    pts_ms,
                    data: raw.to_vec(),
                });
            } else {
                for (idx, s) in slices.into_iter().enumerate() {
                    if !s.is_empty() {
                        self.pending_frames.push_back(WebmFrame {
                            track_number: track_num,
                            pts_ms: pts_ms + (idx as u64 * 20),
                            data: s,
                        });
                    }
                }
            }
        }
    }
}

fn read_ebml_signed_vint(data: &[u8]) -> Option<(i64, usize)> {
    let (uval, len, _) = read_ebml_vint_size(data)?;
    let bias = (1i64 << (7 * len - 1)) - 1;
    Some((uval as i64 - bias, len))
}

fn unlace_all(raw: &[u8], lacing: u8) -> Vec<Vec<u8>> {
    let Some(&cnt_m1) = raw.first() else {
        return Vec::new();
    };
    let count = cnt_m1 as usize + 1;
    let mut pos = 1usize;
    let mut sizes: Vec<usize> = Vec::with_capacity(count);

    match lacing {
        1 => {
            // Xiph lacing
            for _ in 0..count.saturating_sub(1) {
                let mut l = 0usize;
                loop {
                    let Some(&b) = raw.get(pos) else {
                        return Vec::new();
                    };
                    pos += 1;
                    l += b as usize;
                    if b != 255 {
                        break;
                    }
                }
                sizes.push(l);
            }
        }
        2 => {
            // Fixed-size lacing
            let Some(rem) = raw.len().checked_sub(1) else {
                return Vec::new();
            };
            let sz = rem / count;
            for _ in 0..count {
                sizes.push(sz);
            }
        }
        3 => {
            // EBML lacing
            let Some((first_sz, l0, _)) = read_ebml_vint_size(raw.get(pos..).unwrap_or(&[])) else {
                return Vec::new();
            };
            pos += l0;
            let mut prev = first_sz as i64;
            sizes.push(prev.max(0) as usize);
            for _ in 1..count.saturating_sub(1) {
                let Some((delta, dl)) = read_ebml_signed_vint(raw.get(pos..).unwrap_or(&[])) else {
                    return Vec::new();
                };
                pos += dl;
                prev += delta;
                sizes.push(prev.max(0) as usize);
            }
        }
        _ => return Vec::new(),
    }

    let mut out = Vec::with_capacity(count);
    if lacing == 1 || lacing == 3 {
        for sz in sizes {
            if pos + sz > raw.len() {
                return out;
            }
            out.push(raw[pos..pos + sz].to_vec());
            pos += sz;
        }
        if pos <= raw.len() {
            out.push(raw[pos..].to_vec());
        }
    } else {
        for sz in sizes {
            if pos + sz > raw.len() {
                break;
            }
            out.push(raw[pos..pos + sz].to_vec());
            pos += sz;
        }
    }
    out
}

fn read_ebml_id(data: &[u8]) -> Option<(u32, usize)> {
    let b0 = *data.first()?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 4 || data.len() < len {
        return None;
    }
    let mut val = 0u32;
    for &b in &data[..len] {
        val = (val << 8) | (b as u32);
    }
    Some((val, len))
}

fn read_ebml_vint_size(data: &[u8]) -> Option<(u64, usize, bool)> {
    let b0 = *data.first()?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 8 || data.len() < len {
        return None;
    }
    let mask = if len == 8 { 0 } else { 1u8 << (8 - len) };
    let mut val = (b0 & !mask) as u64;
    for &b in &data[1..len] {
        val = (val << 8) | (b as u64);
    }
    let all_ones = (1u64 << (7 * len)) - 1;
    Some((val, len, val == all_ones))
}

fn read_uint(data: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in data.iter().take(8) {
        v = (v << 8) | (b as u64);
    }
    v
}

/// Pure-Rust VP9 decoder (`filmcraft-vp9`) producing packed `0x00RRGGBB` frames.
pub struct PureVp9Decoder {
    inner: Vp9Decoder,
}

impl Default for PureVp9Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PureVp9Decoder {
    pub fn new() -> Self {
        Self {
            inner: Vp9Decoder::new(),
        }
    }

    /// Decodes a VP9 WebM chunk into `(width, height, argb_pixels)` frames.
    pub fn decode_to_argb(
        &mut self,
        vp9_chunk: &[u8],
        pts_ms: i64,
    ) -> Vec<(usize, usize, Vec<u32>)> {
        let Ok(pics) = self.inner.decode(vp9_chunk, pts_ms) else {
            return Vec::new();
        };
        pics.into_iter().map(|pic| picture_to_argb(&pic)).collect()
    }
}

fn picture_to_argb(pic: &Picture) -> (usize, usize, Vec<u32>) {
    let cw = pic.width as usize;
    let ch = pic.height as usize;
    let dw = if pic.render_width > 0 {
        pic.render_width as usize
    } else {
        cw
    };
    let dh = if pic.render_height > 0 {
        pic.render_height as usize
    } else {
        ch
    };
    let mut coded = vec![0u32; cw * ch];
    let shift = pic.bit_depth.saturating_sub(8);
    let sx = if pic.subsampling_x { 1 } else { 0 };
    let sy = if pic.subsampling_y { 1 } else { 0 };

    for y in 0..ch {
        let cy = (y >> sy).min(pic.chroma_height.saturating_sub(1) as usize);
        let y_row = y * pic.y_stride;
        let uv_row = cy * pic.uv_stride;
        let out_row = y * cw;
        for x in 0..cw {
            let cx = (x >> sx).min(pic.chroma_width.saturating_sub(1) as usize);
            let yv = (pic.y.get(y_row + x) >> shift) as i32;
            let uv = (pic.u.get(uv_row + cx) >> shift) as i32 - 128;
            let vv = (pic.v.get(uv_row + cx) >> shift) as i32 - 128;

            let c = yv - 16;
            let r = ((298 * c + 409 * vv + 128) >> 8).clamp(0, 255) as u32;
            let g = ((298 * c - 100 * uv - 208 * vv + 128) >> 8).clamp(0, 255) as u32;
            let b = ((298 * c + 516 * uv + 128) >> 8).clamp(0, 255) as u32;
            coded[out_row + x] = (r << 16) | (g << 8) | b;
        }
    }
    if dw == cw && dh == ch {
        return (cw, ch, coded);
    }
    // Resample to intended display aspect ratio (render_width x render_height)
    let mut out = vec![0u32; dw * dh];
    for dy in 0..dh {
        let sy_i = (dy * ch) / dh;
        let srow = sy_i * cw;
        let drow = dy * dw;
        for dx in 0..dw {
            let sx_i = (dx * cw) / dw;
            out[drow + dx] = coded[srow + sx_i];
        }
    }
    (dw, dh, out)
}

/// Pure-Rust Opus audio packet decoder (`opus-pure`) producing 48 kHz stereo `S16LE` bytes.
pub struct PureOpusDecoder {
    inner: OpusDecoder,
    pcm_buf: Vec<i16>,
}

impl PureOpusDecoder {
    pub fn new(sample_rate: usize, channels: usize) -> Option<Self> {
        let inner = OpusDecoder::new(sample_rate as i32, channels).ok()?;
        Some(Self {
            inner,
            pcm_buf: vec![0i16; 5760 * channels.max(1)],
        })
    }

    /// Decodes one raw Opus packet into interleaved `S16LE` PCM bytes.
    pub fn decode_packet_s16le(&mut self, packet: &[u8]) -> Option<Vec<u8>> {
        let samples_per_ch = self
            .inner
            .decode_s16(packet, 5760, &mut self.pcm_buf)
            .ok()?;
        let ch = 2usize;
        let total = samples_per_ch * ch;
        let mut bytes = Vec::with_capacity(total * 2);
        for &s in &self.pcm_buf[..total.min(self.pcm_buf.len())] {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        Some(bytes)
    }
}
