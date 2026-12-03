//! # Aero Adaptive Streaming & Captions Engine
//!
//! Pure-Rust, `no_std + alloc` HLS (`.m3u8`), DASH (`.mpd`), MediaSource Extensions (MSE),
//! Adaptive Bitrate (ABR) selector, and WebVTT (`.vtt`) caption parser.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, string::String, vec::Vec};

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

/// Standard HTML5 `TimeRanges` holding sorted, coalesced `[start, end]` intervals in seconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimeRanges {
    pub ranges: Vec<(f64, f64)>,
}

impl TimeRanges {
    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn start(&self, index: usize) -> Option<f64> {
        self.ranges.get(index).map(|r| r.0)
    }

    pub fn end(&self, index: usize) -> Option<f64> {
        self.ranges.get(index).map(|r| r.1)
    }

    pub fn add_range(&mut self, start: f64, end: f64) {
        if !(start.is_finite() && end.is_finite()) || end <= start {
            return;
        }
        let mut s = start.max(0.0);
        let mut e = end;
        let mut merged = Vec::with_capacity(self.ranges.len() + 1);
        let mut inserted = false;
        for &(rs, re) in &self.ranges {
            if re + 1e-4 < s {
                merged.push((rs, re));
            } else if e + 1e-4 < rs {
                if !inserted {
                    merged.push((s, e));
                    inserted = true;
                }
                merged.push((rs, re));
            } else {
                s = s.min(rs);
                e = e.max(re);
            }
        }
        if !inserted {
            merged.push((s, e));
        }
        self.ranges = merged;
    }

    pub fn remove_range(&mut self, start: f64, end: f64) {
        if end <= start {
            return;
        }
        let mut out = Vec::with_capacity(self.ranges.len());
        for &(rs, re) in &self.ranges {
            if re <= start || rs >= end {
                out.push((rs, re));
            } else {
                if rs < start {
                    out.push((rs, start));
                }
                if re > end {
                    out.push((end, re));
                }
            }
        }
        self.ranges = out;
    }

    pub fn contains_time(&self, t: f64) -> bool {
        self.ranges.iter().any(|&(s, e)| t >= s && t <= e)
    }
}

/// MediaSource Extensions (MSE) `SourceBuffer` state machine with MP4/WebM segment parsing.
#[derive(Debug, Clone, Default)]
pub struct MediaSourceBuffer {
    pub mime_type: String,
    pub updating: bool,
    pub mode: String,
    pub timestamp_offset: f64,
    pub append_window_start: f64,
    pub append_window_end: f64,
    pub init_timescale: u32,
    pub init_duration_sec: f64,
    pub buffered: TimeRanges,
    pub total_bytes_buffered: usize,
    pub segments: Vec<Vec<u8>>,
}

impl MediaSourceBuffer {
    pub fn new(mime_type: &str) -> Self {
        MediaSourceBuffer {
            mime_type: mime_type.to_owned(),
            updating: false,
            mode: "segments".to_owned(),
            timestamp_offset: 0.0,
            append_window_start: 0.0,
            append_window_end: f64::INFINITY,
            init_timescale: 0,
            init_duration_sec: 0.0,
            buffered: TimeRanges::default(),
            total_bytes_buffered: 0,
            segments: Vec::new(),
        }
    }

    pub fn append_buffer(&mut self, data: Vec<u8>) {
        if data.is_empty() {
            return;
        }
        let mut info = crate::media::container::parse_container_metadata(&data);
        if info.timescale > 0 && self.init_timescale == 0 {
            self.init_timescale = info.timescale;
        } else if info.timescale == 0 && self.init_timescale > 0 {
            info.timescale = self.init_timescale;
        }
        if info.duration_seconds() > 0.0 && self.init_duration_sec == 0.0 {
            self.init_duration_sec = info.duration_seconds();
        }
        let frag_dur = info.fragment_duration_seconds();
        if frag_dur > 0.0 {
            let mut seg_start = self.timestamp_offset + info.fragment_start_seconds();
            if self.mode == "sequence" {
                seg_start = self
                    .buffered
                    .ranges
                    .last()
                    .map(|r| r.1)
                    .unwrap_or(self.timestamp_offset);
            }
            let seg_end = seg_start + frag_dur;
            let clipped_s = seg_start.max(self.append_window_start);
            let clipped_e = seg_end.min(self.append_window_end);
            if clipped_e > clipped_s {
                self.buffered.add_range(clipped_s, clipped_e);
            }
        }
        self.total_bytes_buffered += data.len();
        self.segments.push(data);
    }

    pub fn remove(&mut self, start_sec: f64, end_sec: f64) {
        self.buffered.remove_range(start_sec, end_sec);
    }

    pub fn clear(&mut self) {
        self.segments.clear();
        self.total_bytes_buffered = 0;
        self.buffered.ranges.clear();
    }
}

/// W3C `MediaSource` state machine managing `SourceBuffer`s and stream duration.
#[derive(Debug, Clone)]
pub struct MediaSource {
    pub ready_state: String,
    pub duration: f64,
    pub source_buffers: Vec<MediaSourceBuffer>,
}

impl Default for MediaSource {
    fn default() -> Self {
        Self::new()
    }
}

impl MediaSource {
    pub fn new() -> Self {
        MediaSource {
            ready_state: "closed".to_owned(),
            duration: f64::NAN,
            source_buffers: Vec::new(),
        }
    }

    pub fn add_source_buffer(&mut self, mime_type: &str) -> Result<usize, &'static str> {
        if !crate::media::container::is_type_supported(mime_type) {
            return Err("NotSupportedError: unsupported MSE MIME/codec type");
        }
        let idx = self.source_buffers.len();
        self.source_buffers.push(MediaSourceBuffer::new(mime_type));
        Ok(idx)
    }

    pub fn remove_source_buffer(&mut self, idx: usize) {
        if idx < self.source_buffers.len() {
            self.source_buffers.remove(idx);
        }
    }

    pub fn end_of_stream(&mut self) {
        self.ready_state = "ended".to_owned();
        if self.duration.is_nan() {
            let max_end = self
                .source_buffers
                .iter()
                .filter_map(|sb| sb.buffered.ranges.last().map(|r| r.1))
                .fold(0.0f64, f64::max);
            if max_end > 0.0 {
                self.duration = max_end;
            }
        }
    }

    pub fn buffered(&self) -> TimeRanges {
        let mut out = TimeRanges::default();
        for sb in &self.source_buffers {
            for &(s, e) in &sb.buffered.ranges {
                out.add_range(s, e);
            }
        }
        out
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
        if let Some(&mpd_id) = doc.get_elements_by_tag_name("mpd").first() {
            if let Some(dur) = doc
                .element_data(mpd_id)
                .and_then(|e| e.get_attr("mediapresentationduration"))
            {
                manifest.media_presentation_duration_sec = parse_iso8601_duration(dur);
            }
        }
        for rep_id in doc.get_elements_by_tag_name("representation") {
            if let Some(elem) = doc.element_data(rep_id) {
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
                let uri = doc
                    .get_elements_by_tag_name_from(rep_id, "baseurl")
                    .first()
                    .map(|&uid| doc.text_content(uid).trim().to_owned())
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
