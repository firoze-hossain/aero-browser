//! # Aero Media Container Demuxer
//!
//! Pure-Rust, `no_std + alloc` ISOBMFF/MP4 (including fragmented MP4 `moof`/`tfdt`/`trun`/`sidx`)
//! and Matroska/WebM EBML parser + MIME/codec support matcher.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, string::String, vec::Vec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerFormat {
    Mp4,
    WebM,
    Ogg,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mp4Box {
    pub kind: [u8; 4],
    pub offset: usize,
    pub size: u64,
}

impl Mp4Box {
    pub fn type_str(&self) -> &str {
        core::str::from_utf8(&self.kind).unwrap_or("????")
    }
}

#[derive(Debug, Clone, Default)]
pub struct MediaContainerInfo {
    pub format: Option<ContainerFormat>,
    pub brand: String,
    pub timescale: u32,
    pub duration_units: u64,
    pub track_count: usize,
    pub codecs: Vec<String>,
    pub fragment_sequence: u32,
    pub fragment_base_decode_time: u64,
    pub fragment_duration_units: u64,
    pub has_moof: bool,
    pub webm_timecode_scale_ns: u64,
    pub webm_cluster_timecodes: Vec<u64>,
    pub boxes: Vec<Mp4Box>,
}

impl MediaContainerInfo {
    pub fn duration_seconds(&self) -> f64 {
        if self.timescale == 0 {
            0.0
        } else {
            self.duration_units as f64 / self.timescale as f64
        }
    }

    pub fn fragment_start_seconds(&self) -> f64 {
        if self.timescale > 0 && self.has_moof {
            self.fragment_base_decode_time as f64 / self.timescale as f64
        } else if let Some(&tc) = self.webm_cluster_timecodes.first() {
            let scale = if self.webm_timecode_scale_ns == 0 {
                1_000_000.0
            } else {
                self.webm_timecode_scale_ns as f64
            };
            (tc as f64 * scale) / 1_000_000_000.0
        } else {
            0.0
        }
    }

    pub fn fragment_duration_seconds(&self) -> f64 {
        if self.timescale > 0 && self.fragment_duration_units > 0 {
            self.fragment_duration_units as f64 / self.timescale as f64
        } else if self.webm_cluster_timecodes.len() >= 2 {
            let scale = if self.webm_timecode_scale_ns == 0 {
                1_000_000.0
            } else {
                self.webm_timecode_scale_ns as f64
            };
            let first = self.webm_cluster_timecodes[0];
            let last = *self.webm_cluster_timecodes.last().unwrap_or(&first);
            ((last.saturating_sub(first)) as f64 * scale) / 1_000_000_000.0
        } else {
            0.0
        }
    }
}

/// Sniffs container format from initial magic bytes.
pub fn sniff_container(data: &[u8]) -> ContainerFormat {
    if data.len() >= 8 {
        let tag = &data[4..8];
        if tag == b"ftyp" || tag == b"styp" || tag == b"moof" || tag == b"sidx" || tag == b"moov" {
            return ContainerFormat::Mp4;
        }
    }
    if data.len() >= 4
        && (data[0..4] == [0x1A, 0x45, 0xDF, 0xA3] || data[0..4] == [0x1F, 0x43, 0xB6, 0x75])
    {
        return ContainerFormat::WebM;
    }
    if data.len() >= 4 && &data[0..4] == b"OggS" {
        return ContainerFormat::Ogg;
    }
    ContainerFormat::Unknown
}

/// Validates MIME + optional `codecs="..."` string for MSE `MediaSource.isTypeSupported`.
pub fn is_type_supported(mime: &str) -> bool {
    let lower = mime.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    let mut parts = lower.split(';');
    let base = parts.next().unwrap_or("").trim();
    let mut codecs_param: Option<&str> = None;
    for p in parts {
        let pt = p.trim();
        if let Some(rest) = pt.strip_prefix("codecs=") {
            codecs_param = Some(rest.trim_matches('"').trim_matches('\''));
        }
    }

    let (is_mp4, is_webm) = match base {
        "video/mp4" | "audio/mp4" => (true, false),
        "video/webm" | "audio/webm" => (false, true),
        _ => return false,
    };

    let Some(codecs) = codecs_param else {
        return true;
    };
    if codecs.trim().is_empty() {
        return false;
    }
    for raw_c in codecs.split(',') {
        let c = raw_c.trim();
        let ok = if is_mp4 {
            c.starts_with("avc1")
                || c.starts_with("avc3")
                || c.starts_with("hev1")
                || c.starts_with("hvc1")
                || c.starts_with("vp09")
                || c.starts_with("av01")
                || c.starts_with("mp4a")
                || c == "opus"
        } else if is_webm {
            c == "vp8"
                || c == "vp9"
                || c.starts_with("vp09")
                || c.starts_with("av01")
                || c == "opus"
                || c == "vorbis"
        } else {
            false
        };
        if !ok {
            return false;
        }
    }
    true
}

/// Standard `HTMLMediaElement.canPlayType(mime)` return value (`"probably"`, `"maybe"`, or `""`).
pub fn can_play_type(mime: &str) -> &'static str {
    if !is_type_supported(mime) {
        ""
    } else if mime.to_ascii_lowercase().contains("codecs=") {
        "probably"
    } else {
        "maybe"
    }
}

/// Parses MP4 (init + fragmented `moof`/`sidx`) or WebM/EBML metadata from `data`.
pub fn parse_container_metadata(data: &[u8]) -> MediaContainerInfo {
    match sniff_container(data) {
        ContainerFormat::WebM => parse_webm_metadata(data),
        _ => parse_mp4_metadata(data),
    }
}

/// Parses top-level, `moov`, and `moof` ISOBMFF/MP4 boxes to extract duration, timescale,
/// codecs, and fragmented media timestamps.
pub fn parse_mp4_metadata(data: &[u8]) -> MediaContainerInfo {
    let mut info = MediaContainerInfo {
        format: Some(sniff_container(data)),
        ..Default::default()
    };
    parse_mp4_boxes(data, 0, data.len(), &mut info);
    info
}

fn parse_mp4_boxes(data: &[u8], start: usize, end: usize, info: &mut MediaContainerInfo) {
    let mut pos = start;
    while pos + 8 <= end {
        let size32 =
            u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as u64;
        let kind = [data[pos + 4], data[pos + 5], data[pos + 6], data[pos + 7]];
        let (box_size, header_len) = if size32 == 1 && pos + 16 <= end {
            let ext = u64::from_be_bytes([
                data[pos + 8],
                data[pos + 9],
                data[pos + 10],
                data[pos + 11],
                data[pos + 12],
                data[pos + 13],
                data[pos + 14],
                data[pos + 15],
            ]);
            (ext, 16usize)
        } else if size32 == 0 {
            ((end - pos) as u64, 8usize)
        } else {
            (size32, 8usize)
        };

        if box_size < header_len as u64 || pos + (box_size as usize) > end {
            break;
        }
        let box_end = pos + box_size as usize;
        info.boxes.push(Mp4Box {
            kind,
            offset: pos,
            size: box_size,
        });

        let payload = pos + header_len;
        match &kind {
            b"ftyp" | b"styp" if payload + 4 <= box_end => {
                info.brand = core::str::from_utf8(&data[payload..payload + 4])
                    .unwrap_or("")
                    .to_owned();
            }
            b"moov" | b"mdia" | b"minf" | b"stbl" | b"traf" => {
                parse_mp4_boxes(data, payload, box_end, info);
            }
            b"moof" => {
                info.has_moof = true;
                parse_mp4_boxes(data, payload, box_end, info);
            }
            b"trak" => {
                info.track_count += 1;
                parse_mp4_boxes(data, payload, box_end, info);
            }
            b"stsd" if payload + 8 <= box_end => {
                parse_mp4_boxes(data, payload + 8, box_end, info);
            }
            b"avc1" | b"avc3" | b"hev1" | b"hvc1" | b"vp09" | b"av01" | b"mp4a" | b"Opus" => {
                let c = core::str::from_utf8(&kind).unwrap_or("").to_owned();
                if !c.is_empty() && !info.codecs.contains(&c) {
                    info.codecs.push(c);
                }
            }
            b"mvhd" | b"mdhd" if payload + 20 <= box_end => {
                let version = data[payload];
                if version == 0 && payload + 20 <= box_end {
                    let ts = u32::from_be_bytes([
                        data[payload + 12],
                        data[payload + 13],
                        data[payload + 14],
                        data[payload + 15],
                    ]);
                    let dur = u32::from_be_bytes([
                        data[payload + 16],
                        data[payload + 17],
                        data[payload + 18],
                        data[payload + 19],
                    ]) as u64;
                    if ts > 0 && (info.timescale == 0 || &kind == b"mdhd") {
                        info.timescale = ts;
                        if dur > 0 {
                            info.duration_units = dur;
                        }
                    }
                } else if version == 1 && payload + 32 <= box_end {
                    let ts = u32::from_be_bytes([
                        data[payload + 20],
                        data[payload + 21],
                        data[payload + 22],
                        data[payload + 23],
                    ]);
                    let dur = u64::from_be_bytes([
                        data[payload + 24],
                        data[payload + 25],
                        data[payload + 26],
                        data[payload + 27],
                        data[payload + 28],
                        data[payload + 29],
                        data[payload + 30],
                        data[payload + 31],
                    ]);
                    if ts > 0 && (info.timescale == 0 || &kind == b"mdhd") {
                        info.timescale = ts;
                        if dur > 0 {
                            info.duration_units = dur;
                        }
                    }
                }
            }
            b"mfhd" if payload + 8 <= box_end => {
                info.fragment_sequence = u32::from_be_bytes([
                    data[payload + 4],
                    data[payload + 5],
                    data[payload + 6],
                    data[payload + 7],
                ]);
            }
            b"tfdt" if payload + 8 <= box_end => {
                let version = data[payload];
                if version == 0 {
                    info.fragment_base_decode_time = u32::from_be_bytes([
                        data[payload + 4],
                        data[payload + 5],
                        data[payload + 6],
                        data[payload + 7],
                    ]) as u64;
                } else if version == 1 && payload + 12 <= box_end {
                    info.fragment_base_decode_time = u64::from_be_bytes([
                        data[payload + 4],
                        data[payload + 5],
                        data[payload + 6],
                        data[payload + 7],
                        data[payload + 8],
                        data[payload + 9],
                        data[payload + 10],
                        data[payload + 11],
                    ]);
                }
            }
            b"trun" if payload + 8 <= box_end => {
                let flags = u32::from_be_bytes([
                    0,
                    data[payload + 1],
                    data[payload + 2],
                    data[payload + 3],
                ]);
                let sample_count = u32::from_be_bytes([
                    data[payload + 4],
                    data[payload + 5],
                    data[payload + 6],
                    data[payload + 7],
                ]) as usize;
                let mut cur = payload + 8;
                if flags & 0x000001 != 0 {
                    cur += 4;
                } // data_offset
                if flags & 0x000004 != 0 {
                    cur += 4;
                } // first_sample_flags
                let has_dur = flags & 0x000100 != 0;
                let has_size = flags & 0x000200 != 0;
                let has_sflags = flags & 0x000400 != 0;
                let has_cto = flags & 0x000800 != 0;
                let entry_sz = (if has_dur { 4 } else { 0 })
                    + (if has_size { 4 } else { 0 })
                    + (if has_sflags { 4 } else { 0 })
                    + (if has_cto { 4 } else { 0 });
                if entry_sz > 0 && has_dur {
                    for _ in 0..sample_count {
                        if cur + entry_sz > box_end {
                            break;
                        }
                        let sdur = u32::from_be_bytes([
                            data[cur],
                            data[cur + 1],
                            data[cur + 2],
                            data[cur + 3],
                        ]) as u64;
                        info.fragment_duration_units =
                            info.fragment_duration_units.saturating_add(sdur);
                        cur += entry_sz;
                    }
                }
            }
            b"sidx" if payload + 12 <= box_end => {
                let ts = u32::from_be_bytes([
                    data[payload + 8],
                    data[payload + 9],
                    data[payload + 10],
                    data[payload + 11],
                ]);
                if ts > 0 && info.timescale == 0 {
                    info.timescale = ts;
                }
            }
            _ => {}
        }

        pos = box_end;
    }
}

/// Parses Matroska/WebM EBML elements (`Info`, `Tracks`, `Cluster`) for codecs and cluster timecodes.
pub fn parse_webm_metadata(data: &[u8]) -> MediaContainerInfo {
    let mut info = MediaContainerInfo {
        format: Some(ContainerFormat::WebM),
        webm_timecode_scale_ns: 1_000_000,
        ..Default::default()
    };
    parse_ebml_elements(data, 0, data.len(), &mut info, 0);
    info
}

fn read_ebml_id(data: &[u8], pos: usize) -> Option<(u32, usize)> {
    let b0 = *data.get(pos)?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 4 || pos + len > data.len() {
        return None;
    }
    let mut val = 0u32;
    for i in 0..len {
        val = (val << 8) | (data[pos + i] as u32);
    }
    Some((val, len))
}

fn read_ebml_vint_size(data: &[u8], pos: usize) -> Option<(u64, usize)> {
    let b0 = *data.get(pos)?;
    if b0 == 0 {
        return None;
    }
    let len = b0.leading_zeros() as usize + 1;
    if len > 8 || pos + len > data.len() {
        return None;
    }
    let mask = if len == 8 { 0 } else { 1u8 << (8 - len) };
    let mut val = (b0 & !mask) as u64;
    for i in 1..len {
        val = (val << 8) | (data[pos + i] as u64);
    }
    Some((val, len))
}

fn read_ebml_uint(data: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in data.iter().take(8) {
        v = (v << 8) | (b as u64);
    }
    v
}

fn parse_ebml_elements(
    data: &[u8],
    start: usize,
    end: usize,
    info: &mut MediaContainerInfo,
    depth: usize,
) {
    if depth > 6 {
        return;
    }
    let mut pos = start;
    while pos < end {
        let Some((id, id_len)) = read_ebml_id(data, pos) else {
            break;
        };
        let Some((sz, sz_len)) = read_ebml_vint_size(data, pos + id_len) else {
            break;
        };
        let payload = pos + id_len + sz_len;
        let is_unknown_sz = sz == u64::MAX || payload.saturating_add(sz as usize) > end;
        let elem_end = if is_unknown_sz {
            end
        } else {
            payload + sz as usize
        };

        match id {
            // Segment (0x18538067), Info (0x1549A966), Tracks (0x1654AE6B), TrackEntry (0xAE), Cluster (0x1F43B675)
            0x1853_8067 | 0x1549_A966 | 0x1654_AE6B | 0xAE | 0x1F43_B675 => {
                if id == 0xAE {
                    info.track_count += 1;
                }
                parse_ebml_elements(data, payload, elem_end, info, depth + 1);
            }
            // TimecodeScale (0x2AD7B1)
            0x002A_D7B1 if payload < elem_end => {
                let s = read_ebml_uint(&data[payload..elem_end]);
                if s > 0 {
                    info.webm_timecode_scale_ns = s;
                }
            }
            // CodecID (0x86)
            0x86 if payload < elem_end => {
                if let Ok(cid) = core::str::from_utf8(&data[payload..elem_end]) {
                    let c = cid.trim_end_matches('\0').to_owned();
                    if !c.is_empty() && !info.codecs.contains(&c) {
                        info.codecs.push(c);
                    }
                }
            }
            // Cluster Timecode (0xE7)
            0xE7 if payload < elem_end => {
                info.webm_cluster_timecodes
                    .push(read_ebml_uint(&data[payload..elem_end]));
            }
            _ => {}
        }

        if elem_end <= pos || is_unknown_sz {
            break;
        }
        pos = elem_end;
    }
}
