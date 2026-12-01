//! # Pure-Rust WebM Stream Demuxer + VP9 & Opus Decoders
//!
//! Incremental EBML/Matroska demuxer paired with `filmcraft-vp9` (VP9 video)
//! and `opus-pure` (Opus audio) for zero-GStreamer native Rust playback.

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
                // Skip unknown-sized non-master element if any
                self.pos += hdr_len;
                continue;
            }
            let sz_usize = sz as usize;
            if rem.len() < hdr_len + sz_usize {
                return None;
            }
            let payload = &rem[hdr_len..hdr_len + sz_usize];
            self.pos += hdr_len + sz_usize;

            match id {
                // TimecodeScale (0x2AD7B1)
                0x2AD7_B1 => {
                    let s = read_uint(payload);
                    if s > 0 {
                        self.timecode_scale_ns = s;
                    }
                }
                // Cluster Timecode (0xE7)
                0xE7 => {
                    self.cluster_timecode = read_uint(payload);
                }
                // SimpleBlock (0xA3) or Block (0xA1)
                0xA3 | 0xA1 => {
                    if let Some(frame) = self.parse_block_payload(payload) {
                        return Some(frame);
                    }
                }
                _ => {}
            }
        }
    }

    fn parse_block_payload(&self, payload: &[u8]) -> Option<WebmFrame> {
        let (track_num, tr_len, _) = read_ebml_vint_size(payload)?;
        if payload.len() < tr_len + 3 {
            return None;
        }
        let rel_tc = i16::from_be_bytes([payload[tr_len], payload[tr_len + 1]]) as i64;
        let flags = payload[tr_len + 2];
        let lacing = (flags >> 1) & 0x03;
        let data_start = tr_len + 3;
        let abs_tc = (self.cluster_timecode as i64 + rel_tc).max(0) as u64;
        let pts_ms = (abs_tc.saturating_mul(self.timecode_scale_ns)) / 1_000_000;

        let raw = &payload[data_start..];
        let frame_bytes = if lacing == 0 {
            raw.to_vec()
        } else {
            // Unlace first frame or concatenated frames if laced
            unlace_first(raw, lacing).unwrap_or_else(|| raw.to_vec())
        };
        if frame_bytes.is_empty() {
            return None;
        }
        Some(WebmFrame {
            track_number: track_num,
            pts_ms,
            data: frame_bytes,
        })
    }
}

fn unlace_first(raw: &[u8], lacing: u8) -> Option<Vec<u8>> {
    let count = (*raw.first()? as usize) + 1;
    let mut pos = 1usize;
    match lacing {
        1 => {
            // Xiph lacing
            let mut first_len = 0usize;
            for i in 0..count.saturating_sub(1) {
                let mut l = 0usize;
                loop {
                    let b = *raw.get(pos)?;
                    pos += 1;
                    l += b as usize;
                    if b != 255 {
                        break;
                    }
                }
                if i == 0 {
                    first_len = l;
                }
            }
            if count == 1 {
                return Some(raw.get(pos..)?.to_vec());
            }
            Some(raw.get(pos..pos + first_len)?.to_vec())
        }
        2 => {
            // Fixed-size lacing
            let rem = raw.len().checked_sub(1)?;
            let sz = rem / count;
            Some(raw.get(1..1 + sz)?.to_vec())
        }
        _ => None,
    }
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
    pub fn decode_to_argb(&mut self, vp9_chunk: &[u8], pts_ms: i64) -> Vec<(usize, usize, Vec<u32>)> {
        let Ok(pics) = self.inner.decode(vp9_chunk, pts_ms) else {
            return Vec::new();
        };
        pics.into_iter().map(|pic| picture_to_argb(&pic)).collect()
    }
}

fn picture_to_argb(pic: &Picture) -> (usize, usize, Vec<u32>) {
    let w = pic.width as usize;
    let h = pic.height as usize;
    let mut out = vec![0u32; w * h];
    let shift = pic.bit_depth.saturating_sub(8);
    let sx = if pic.subsampling_x { 1 } else { 0 };
    let sy = if pic.subsampling_y { 1 } else { 0 };

    for y in 0..h {
        let cy = (y >> sy).min(pic.chroma_height.saturating_sub(1) as usize);
        let y_row = y * pic.y_stride;
        let uv_row = cy * pic.uv_stride;
        let out_row = y * w;
        for x in 0..w {
            let cx = (x >> sx).min(pic.chroma_width.saturating_sub(1) as usize);
            let yv = (pic.y.get(y_row + x) >> shift) as i32;
            let uv = (pic.u.get(uv_row + cx) >> shift) as i32 - 128;
            let vv = (pic.v.get(uv_row + cx) >> shift) as i32 - 128;

            let c = yv - 16;
            let r = ((298 * c + 409 * vv + 128) >> 8).clamp(0, 255) as u32;
            let g = ((298 * c - 100 * uv - 208 * vv + 128) >> 8).clamp(0, 255) as u32;
            let b = ((298 * c + 516 * uv + 128) >> 8).clamp(0, 255) as u32;
            out[out_row + x] = (r << 16) | (g << 8) | b;
        }
    }
    (w, h, out)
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
        let samples_per_ch = self.inner.decode_s16(packet, 5760, &mut self.pcm_buf).ok()?;
        let ch = 2usize;
        let total = samples_per_ch * ch;
        let mut bytes = Vec::with_capacity(total * 2);
        for &s in &self.pcm_buf[..total.min(self.pcm_buf.len())] {
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        Some(bytes)
    }
}
