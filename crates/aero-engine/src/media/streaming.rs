//! # Aero Adaptive Streaming & Captions Engine
//!
//! Pure-Rust, `no_std + alloc` HLS (`.m3u8`), DASH (`.mpd`), MediaSource Extensions (MSE),
//! Adaptive Bitrate (ABR) selector, and WebVTT (`.vtt`) caption parser.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    string::String,
    vec::Vec,
};

/// A bitrate variant in an HLS/DASH adaptive stream.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamVariant {
    pub bandwidth_bps: u64,
    pub width: u32,
    pub height: u32,
    pub codecs: String,
    pub uri: String,
}

/// A media segment in a playlist.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaSegment {
    pub duration_sec: f64,
    pub uri: String,
}

/// Parsed HLS playlist (master or media).
#[derive(Debug, Clone, Default)]
pub struct HlsPlaylist {
    pub is_master: bool,
    pub variants: Vec<StreamVariant>,
    pub segments: Vec<MediaSegment>,
    pub target_duration: f64,
}

impl HlsPlaylist {
    /// Parses an `#EXTM3U` HLS playlist string.
    pub fn parse(src: &str) -> Self {
        let mut pl = HlsPlaylist::default();
        let mut pending_bw = 0u64;
        let mut pending_res = (0u32, 0u32);
        let mut pending_codecs = String::new();
        let mut pending_dur: Option<f64> = None;
        let mut expect_variant_uri = false;

        for raw_line in src.lines() {
            let line = raw_line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
                pl.target_duration = rest.trim().parse::<f64>().unwrap_or(0.0);
            } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
                pl.is_master = true;
                expect_variant_uri = true;
                pending_bw = 0;
                pending_res = (0, 0);
                pending_codecs.clear();
                for attr in rest.split(',') {
                    let a = attr.trim();
                    if let Some(bw) = a.strip_prefix("BANDWIDTH=") {
                        pending_bw = bw.parse::<u64>().unwrap_or(0);
                    } else if let Some(res) = a.strip_prefix("RESOLUTION=") {
                        if let Some((w, h)) = res.split_once('x') {
                            pending_res = (w.parse().unwrap_or(0), h.parse().unwrap_or(0));
                        }
                    } else if let Some(c) = a.strip_prefix("CODECS=") {
                        pending_codecs = c.trim_matches('"').to_owned();
                    }
                }
            } else if let Some(rest) = line.strip_prefix("#EXTINF:") {
                let dur_str = rest.split(',').next().unwrap_or("0").trim();
                pending_dur = Some(dur_str.parse::<f64>().unwrap_or(0.0));
            } else if !line.starts_with('#') {
                if expect_variant_uri {
                    pl.variants.push(StreamVariant {
                        bandwidth_bps: pending_bw,
                        width: pending_res.0,
                        height: pending_res.1,
                        codecs: pending_codecs.clone(),
                        uri: line.to_owned(),
                    });
                    expect_variant_uri = false;
                } else if let Some(dur) = pending_dur.take() {
                    pl.segments.push(MediaSegment {
                        duration_sec: dur,
                        uri: line.to_owned(),
                    });
                }
            }
        }
        pl
    }

    /// Selects the highest-quality variant that fits within `max_bandwidth_bps`.
    pub fn select_variant_abr(&self, max_bandwidth_bps: u64) -> Option<&StreamVariant> {
        self.variants
            .iter()
            .filter(|v| v.bandwidth_bps <= max_bandwidth_bps)
            .max_by_key(|v| v.bandwidth_bps)
            .or_else(|| self.variants.iter().min_by_key(|v| v.bandwidth_bps))
    }
}

/// WebVTT / SRT subtitle cue.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptionCue {
    pub start_sec: f64,
    pub end_sec: f64,
    pub text: String,
}

/// Parses WebVTT (`WEBVTT`) subtitle tracks.
pub fn parse_webvtt(src: &str) -> Vec<CaptionCue> {
    let mut cues = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.contains("-->") {
            let mut parts = line.split("-->");
            if let (Some(s_str), Some(e_str)) = (parts.next(), parts.next()) {
                let start_sec = parse_vtt_timestamp(s_str.trim());
                let end_sec = parse_vtt_timestamp(e_str.split_whitespace().next().unwrap_or("0"));
                i += 1;
                let mut text = String::new();
                while i < lines.len() && !lines[i].trim().is_empty() {
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(lines[i].trim());
                    i += 1;
                }
                cues.push(CaptionCue {
                    start_sec,
                    end_sec,
                    text,
                });
                continue;
            }
        }
        i += 1;
    }
    cues
}

fn parse_vtt_timestamp(ts: &str) -> f64 {
    let parts: Vec<&str> = ts.split(':').collect();
    match parts.len() {
        3 => {
            let h = parts[0].parse::<f64>().unwrap_or(0.0);
            let m = parts[1].parse::<f64>().unwrap_or(0.0);
            let s = parts[2].replace(',', ".").parse::<f64>().unwrap_or(0.0);
            h * 3600.0 + m * 60.0 + s
        }
        2 => {
            let m = parts[0].parse::<f64>().unwrap_or(0.0);
            let s = parts[1].replace(',', ".").parse::<f64>().unwrap_or(0.0);
            m * 60.0 + s
        }
        _ => 0.0,
    }
}

/// MediaSource Extensions (MSE) buffered segment queue.
#[derive(Debug, Clone, Default)]
pub struct MediaSourceBuffer {
    pub mime_type: String,
    pub total_bytes_buffered: usize,
    pub segments: Vec<Vec<u8>>,
}

impl MediaSourceBuffer {
    pub fn new(mime_type: &str) -> Self {
        MediaSourceBuffer {
            mime_type: mime_type.to_owned(),
            total_bytes_buffered: 0,
            segments: Vec::new(),
        }
    }

    pub fn append_buffer(&mut self, data: Vec<u8>) {
        self.total_bytes_buffered += data.len();
        self.segments.push(data);
    }

    pub fn clear(&mut self) {
        self.segments.clear();
        self.total_bytes_buffered = 0;
    }
}

/// Parsed MPEG-DASH (`.mpd`) manifest representation.
#[derive(Debug, Clone, Default)]
pub struct DashManifest {
    pub media_presentation_duration_sec: f64,
    pub representations: Vec<StreamVariant>,
}

impl DashManifest {
    /// Parses an MPEG-DASH `.mpd` XML manifest into adaptive representations.
    pub fn parse(xml: &str) -> Self {
        let mut manifest = DashManifest::default();
        let doc = crate::html::HtmlParser::parse(xml);
        if let Some(mpd) = doc.get_elements_by_tag_name("mpd").first() {
            if let Some(dur) = mpd.element_data().and_then(|e| e.get_attr("mediapresentationduration")) {
                manifest.media_presentation_duration_sec = parse_iso8601_duration(dur);
            }
        }
        for rep in doc.get_elements_by_tag_name("representation") {
            if let Some(elem) = rep.element_data() {
                let bw = elem
                    .get_attr("bandwidth")
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let w = elem
                    .get_attr("width")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                let h = elem
                    .get_attr("height")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                let codecs = elem.get_attr("codecs").unwrap_or("").to_owned();
                let uri = rep
                    .get_elements_by_tag_name("baseurl")
                    .first()
                    .map(|n| n.text_content().trim().to_owned())
                    .unwrap_or_default();
                manifest.representations.push(StreamVariant {
                    bandwidth_bps: bw,
                    width: w,
                    height: h,
                    codecs,
                    uri,
                });
            }
        }
        manifest
    }

    pub fn select_variant_abr(&self, max_bandwidth_bps: u64) -> Option<&StreamVariant> {
        self.representations
            .iter()
            .filter(|v| v.bandwidth_bps <= max_bandwidth_bps)
            .max_by_key(|v| v.bandwidth_bps)
            .or_else(|| self.representations.iter().min_by_key(|v| v.bandwidth_bps))
    }
}

fn parse_iso8601_duration(s: &str) -> f64 {
    // Handles e.g. "PT1M30.5S" or "PT45S"
    let s = s.trim().trim_start_matches("PT");
    let mut total = 0.0f64;
    let mut num = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let v = num.parse::<f64>().unwrap_or(0.0);
            num.clear();
            match c {
                'H' | 'h' => total += v * 3600.0,
                'M' | 'm' => total += v * 60.0,
                'S' | 's' => total += v,
                _ => {}
            }
        }
    }
    total
}
