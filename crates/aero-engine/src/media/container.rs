//! # Aero Media Container Demuxer
//!
//! Pure-Rust, `no_std + alloc` ISOBMFF/MP4 box parser and WebM/EBML header sniffer.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    string::String,
    vec::Vec,
};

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
}

/// Sniffs container format from initial magic bytes.
pub fn sniff_container(data: &[u8]) -> ContainerFormat {
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        return ContainerFormat::Mp4;
    }
    if data.len() >= 4 && data[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return ContainerFormat::WebM;
    }
    if data.len() >= 4 && &data[0..4] == b"OggS" {
        return ContainerFormat::Ogg;
    }
    ContainerFormat::Unknown
}

/// Parses top-level and `moov` ISOBMFF/MP4 boxes to extract duration, timescale, and tracks.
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
        let size32 = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as u64;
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

        match &kind {
            b"ftyp" if pos + header_len + 4 <= box_end => {
                info.brand = core::str::from_utf8(&data[pos + header_len..pos + header_len + 4])
                    .unwrap_or("")
                    .to_owned();
            }
            b"moov" | b"mdia" => {
                parse_mp4_boxes(data, pos + header_len, box_end, info);
            }
            b"trak" => {
                info.track_count += 1;
                parse_mp4_boxes(data, pos + header_len, box_end, info);
            }
            b"mvhd" if pos + header_len + 20 <= box_end => {
                let p = pos + header_len;
                let version = data[p];
                if version == 0 && p + 20 <= box_end {
                    info.timescale = u32::from_be_bytes([data[p + 12], data[p + 13], data[p + 14], data[p + 15]]);
                    info.duration_units = u32::from_be_bytes([data[p + 16], data[p + 17], data[p + 18], data[p + 19]]) as u64;
                } else if version == 1 && p + 32 <= box_end {
                    info.timescale = u32::from_be_bytes([data[p + 20], data[p + 21], data[p + 22], data[p + 23]]);
                    info.duration_units = u64::from_be_bytes([
                        data[p + 24],
                        data[p + 25],
                        data[p + 26],
                        data[p + 27],
                        data[p + 28],
                        data[p + 29],
                        data[p + 30],
                        data[p + 31],
                    ]);
                }
            }
            _ => {}
        }

        pos = box_end;
    }
}
