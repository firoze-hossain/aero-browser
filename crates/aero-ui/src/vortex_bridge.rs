//! Native Vortex Studio IDM Bridge & Floating Video Badge Overlay for Aero Browser.
//!
//! Renders an IDM-style floating `"Download with Vortex"` pill on watch/media pages
//! and communicates asynchronously with `http://127.0.0.1:47391` when `std` is enabled.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use aero_engine::css::Color;
use aero_engine::font::render_text;

use crate::browser::LayoutGeometry;
use crate::devtools::{draw_border, fill_rect, fill_rounded_rect};

pub const VORTEX_BRIDGE_URL: &str = "http://127.0.0.1:47391";

/// Downloadable stream option displayed in the floating Vortex quality menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VortexStreamOption {
    pub label: String,
    pub quality: String,
    pub url: String,
    pub size_label: String,
    pub size_bytes: u64,
    pub is_hls: bool,
}

#[cfg(feature = "std")]
#[derive(Debug, Clone)]
enum VortexWorkerEvent {
    PreviewReady {
        page_url: String,
        options: Vec<VortexStreamOption>,
    },
    PreviewError {
        page_url: String,
    },
    DownloadQueued {
        ok: bool,
        message: String,
    },
}

/// Interactive state for the floating Vortex IDM badge and quality dropdown.
pub struct VortexOverlayState {
    pub dropdown_open: bool,
    pub status_text: Option<String>,
    pub status_is_error: bool,
    pub status_ticks: u16,
    pub options: Vec<VortexStreamOption>,
    pub cached_url: String,
    pub is_fetching: bool,
    #[cfg(feature = "std")]
    rx: Option<std::sync::mpsc::Receiver<VortexWorkerEvent>>,
}

impl Default for VortexOverlayState {
    fn default() -> Self {
        Self::new()
    }
}

impl VortexOverlayState {
    pub fn new() -> Self {
        Self {
            dropdown_open: false,
            status_text: None,
            status_is_error: false,
            status_ticks: 0,
            options: Vec::new(),
            cached_url: String::new(),
            is_fetching: false,
            #[cfg(feature = "std")]
            rx: None,
        }
    }

    pub fn has_pending(&self) -> bool {
        self.is_fetching || self.status_ticks > 0
    }

    pub fn reset_for_url(&mut self, url: &str) {
        if self.cached_url != url {
            self.dropdown_open = false;
            self.options.clear();
            self.cached_url.clear();
            self.is_fetching = false;
        }
    }

    /// Returns true if the URL represents a playable media/watch page where the IDM badge should appear.
    pub fn should_show_on_url(url: &str) -> bool {
        url.contains("watch?v=")
            || url.contains("/watch")
            || url.contains(".mp4")
            || url.contains(".m3u8")
            || url.contains(".webm")
    }

    /// Computes `(x, y, w, h)` of the floating pill docked cleanly in the right sidebar header strip
    /// (outside the video canvas so it never overlaps the playing stream or player controls).
    pub fn pill_rect(geo: &LayoutGeometry) -> (i32, i32, i32, i32) {
        let vp_x = geo.vp_x as i32;
        let vp_y = geo.vp_y as i32;
        let vp_w = geo.vp_w as i32;
        let pill_w = 198;
        let pill_h = 26;
        let x = (vp_x + vp_w - pill_w - 24).max(vp_x + 16);
        let y = vp_y + 56;
        (x, y, pill_w, pill_h)
    }

    /// Computes `(x, y, w, h)` of the expanded quality selection menu.
    pub fn dropdown_rect(geo: &LayoutGeometry, item_count: usize) -> (i32, i32, i32, i32) {
        let (px, py, pw, ph) = Self::pill_rect(geo);
        let dd_w = 276;
        let rows = item_count.clamp(1, 6) as i32;
        let dd_h = 28 + rows * 28 + 8;
        let dd_x = (px + pw - dd_w).max(geo.vp_x as i32 + 12);
        let dd_y = py + ph + 4;
        (dd_x, dd_y, dd_w, dd_h)
    }

    pub fn effective_options(&self, page_url: &str) -> Vec<VortexStreamOption> {
        if !self.options.is_empty() && self.cached_url == page_url {
            return self.options.clone();
        }
        vec![
            VortexStreamOption {
                label: "1080p MP4 (Vortex Auto)".into(),
                quality: "1080p MP4".into(),
                url: page_url.to_string(),
                size_label: "Auto".into(),
                size_bytes: 0,
                is_hls: page_url.contains(".m3u8"),
            },
            VortexStreamOption {
                label: "720p HD MP4".into(),
                quality: "720p MP4".into(),
                url: page_url.to_string(),
                size_label: "HD".into(),
                size_bytes: 0,
                is_hls: false,
            },
            VortexStreamOption {
                label: "360p MP4 (Unlocked)".into(),
                quality: "360p MP4".into(),
                url: page_url.to_string(),
                size_label: "Fast".into(),
                size_bytes: 0,
                is_hls: false,
            },
            VortexStreamOption {
                label: "Audio M4A (128k)".into(),
                quality: "Audio M4A".into(),
                url: page_url.to_string(),
                size_label: "Audio".into(),
                size_bytes: 0,
                is_hls: false,
            },
        ]
    }

    /// Drains background HTTP worker messages and expires toast timers. Returns `true` if redraw is needed.
    pub fn poll(&mut self) -> bool {
        let mut dirty = false;

        #[cfg(feature = "std")]
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                dirty = true;
                match ev {
                    VortexWorkerEvent::PreviewReady { page_url, options } => {
                        self.is_fetching = false;
                        self.cached_url = page_url;
                        if !options.is_empty() {
                            self.options = options;
                        }
                    }
                    VortexWorkerEvent::PreviewError { page_url } => {
                        self.is_fetching = false;
                        self.cached_url = page_url;
                    }
                    VortexWorkerEvent::DownloadQueued { ok, message } => {
                        self.is_fetching = false;
                        self.status_text = Some(message);
                        self.status_is_error = !ok;
                        self.status_ticks = 45;
                        if ok {
                            self.dropdown_open = false;
                        }
                    }
                }
            }
        }

        if self.status_ticks > 0 {
            self.status_ticks -= 1;
            if self.status_ticks == 0 {
                self.status_text = None;
                dirty = true;
            }
        }

        dirty
    }

    /// Requests stream format analysis from Vortex Desktop (`POST /api/preview`).
    pub fn request_preview(&mut self, page_url: &str) {
        if self.cached_url == page_url && (!self.options.is_empty() || self.is_fetching) {
            return;
        }
        self.cached_url = page_url.to_string();

        #[cfg(feature = "std")]
        {
            let (tx, _rx) = self.ensure_channel();
            let target = page_url.to_string();
            self.is_fetching = true;
            std::thread::spawn(move || {
                let payload = format!(r#"{{"url":"{}"}}"#, json_escape(&target));
                let endpoint = format!("{}/api/preview", VORTEX_BRIDGE_URL);
                let res = crate::tab::Tab::http2_client()
                    .post(&endpoint)
                    .header("Content-Type", "application/json")
                    .timeout(std::time::Duration::from_secs(6))
                    .body(payload)
                    .send();

                match res {
                    Ok(resp) if resp.status().is_success() => {
                        let body = resp.text().unwrap_or_default();
                        let parsed = parse_preview_qualities(&body, &target);
                        let _ = tx.send(VortexWorkerEvent::PreviewReady {
                            page_url: target,
                            options: parsed,
                        });
                    }
                    _ => {
                        let _ = tx.send(VortexWorkerEvent::PreviewError { page_url: target });
                    }
                }
            });
        }
    }

    /// Queues a stream download directly in Vortex Desktop (`POST /api/download/stream`).
    pub fn trigger_download(&mut self, opt: &VortexStreamOption, page_url: &str, page_title: &str) {
        self.status_text = Some(format!("Sending {} to Vortex...", opt.quality));
        self.status_is_error = false;
        self.status_ticks = 40;

        #[cfg(feature = "std")]
        {
            let (tx, _rx) = self.ensure_channel();
            let req_url = opt.url.clone();
            let quality = opt.quality.clone();
            let size = opt.size_bytes;
            let is_hls = opt.is_hls;
            let title = clean_title(page_title);
            let referer = page_url.to_string();

            std::thread::spawn(move || {
                let payload = format!(
                    r#"{{"url":"{}","title":"{}","quality":"{}","size":{},"threads":8,"is_hls":{},"referer":"{}"}}"#,
                    json_escape(&req_url),
                    json_escape(&title),
                    json_escape(&quality),
                    size,
                    if is_hls { "true" } else { "false" },
                    json_escape(&referer)
                );
                let endpoint = format!("{}/api/download/stream", VORTEX_BRIDGE_URL);
                let msg = match crate::tab::Tab::http2_client()
                    .post(&endpoint)
                    .header("Content-Type", "application/json")
                    .timeout(std::time::Duration::from_secs(5))
                    .body(payload)
                    .send()
                {
                    Ok(resp) if resp.status().is_success() => {
                        let body = resp.text().unwrap_or_default();
                        let fname = extract_json_str(&body, "filename").unwrap_or(quality);
                        VortexWorkerEvent::DownloadQueued {
                            ok: true,
                            message: format!("Queued in Vortex: {}", truncate_str(&fname, 26)),
                        }
                    }
                    Ok(resp) => VortexWorkerEvent::DownloadQueued {
                        ok: false,
                        message: format!("Vortex HTTP {}", resp.status().as_u16()),
                    },
                    Err(_) => VortexWorkerEvent::DownloadQueued {
                        ok: false,
                        message: "Start Vortex App (127.0.0.1:47391)".into(),
                    },
                };
                let _ = tx.send(msg);
            });
        }

        #[cfg(not(feature = "std"))]
        {
            let _ = (page_url, page_title);
            self.status_text = Some("Vortex Bridge active on std builds".into());
            self.dropdown_open = false;
        }
    }

    /// Handles pointer click against the floating pill and dropdown menu. Returns `true` if handled.
    pub fn handle_click(
        &mut self,
        x: i32,
        y: i32,
        geo: &LayoutGeometry,
        page_url: &str,
        page_title: &str,
    ) -> bool {
        if !Self::should_show_on_url(page_url) || geo.vp_w < 320 || geo.vp_h < 220 {
            return false;
        }

        let opts = self.effective_options(page_url);

        if self.dropdown_open {
            let (dx, dy, dw, dh) = Self::dropdown_rect(geo, opts.len());
            if x >= dx && x <= dx + dw && y >= dy && y <= dy + dh {
                let row_y = y - (dy + 28);
                if row_y >= 0 {
                    let idx = (row_y / 28) as usize;
                    if let Some(chosen) = opts.get(idx) {
                        self.trigger_download(chosen, page_url, page_title);
                    }
                }
                return true;
            }
        }

        let (px, py, pw, ph) = Self::pill_rect(geo);
        if x >= px && x <= px + pw && y >= py && y <= py + ph {
            self.dropdown_open = !self.dropdown_open;
            if self.dropdown_open {
                self.request_preview(page_url);
            }
            return true;
        }

        if self.dropdown_open {
            self.dropdown_open = false;
            return true;
        }

        false
    }

    #[cfg(feature = "std")]
    fn ensure_channel(&mut self) -> (std::sync::mpsc::Sender<VortexWorkerEvent>, ()) {
        // Re-create channel per burst only if none exists yet; callers clone tx if stored, or swap.
        // Using a fresh receiver each request keeps `VortexOverlayState` simple with one outstanding burst,
        // and any in-flight prior thread safely ignores send errors.
        let (tx, rx) = std::sync::mpsc::channel();
        self.rx = Some(rx);
        (tx, ())
    }
}

/// Renders the floating `"Download with Vortex"` pill, dropdown menu, and status toast on the watch viewport.
pub fn render_vortex_overlay(
    surface: &mut [u32],
    width: usize,
    height: usize,
    geo: &LayoutGeometry,
    state: &VortexOverlayState,
    page_url: &str,
) {
    if !VortexOverlayState::should_show_on_url(page_url) || geo.vp_w < 320 || geo.vp_h < 220 {
        return;
    }

    let (px, py, pw, ph) = VortexOverlayState::pill_rect(geo);
    // Dark glass IDM pill docked outside the video player canvas
    fill_rounded_rect(
        surface,
        width,
        height,
        px,
        py,
        pw,
        ph,
        7,
        Color::rgb(13, 21, 35),
    );
    draw_border(
        surface,
        width,
        height,
        px,
        py,
        pw,
        ph,
        1,
        7,
        Color::rgb(56, 189, 248),
    );

    // Left emerald download arrow icon box (pure pixel geometry, crisp at any DPI)
    fill_rounded_rect(
        surface,
        width,
        height,
        px + 5,
        py + 4,
        18,
        18,
        4,
        Color::rgb(16, 185, 129),
    );
    fill_rect(surface, width, height, px + 13, py + 7, 2, 7, Color::WHITE);
    fill_rect(surface, width, height, px + 11, py + 12, 6, 2, Color::WHITE);
    fill_rect(surface, width, height, px + 10, py + 16, 8, 2, Color::WHITE);

    render_text(
        surface,
        width,
        height,
        px + 29,
        py + 7,
        "Download with Vortex",
        Color::rgb(241, 245, 249),
        11.5,
        true,
    );
    fill_rect(
        surface,
        width,
        height,
        px + pw - 22,
        py + 5,
        1,
        ph - 10,
        Color::rgb(71, 85, 105),
    );
    // Crisp downward chevron for quality dropdown
    fill_rect(
        surface,
        width,
        height,
        px + pw - 15,
        py + 10,
        7,
        2,
        Color::rgb(125, 211, 252),
    );
    fill_rect(
        surface,
        width,
        height,
        px + pw - 14,
        py + 12,
        5,
        2,
        Color::rgb(125, 211, 252),
    );
    fill_rect(
        surface,
        width,
        height,
        px + pw - 13,
        py + 14,
        3,
        2,
        Color::rgb(125, 211, 252),
    );

    let opts = state.effective_options(page_url);
    if state.dropdown_open {
        let (dx, dy, dw, dh) = VortexOverlayState::dropdown_rect(geo, opts.len());
        fill_rounded_rect(
            surface,
            width,
            height,
            dx,
            dy,
            dw,
            dh,
            8,
            Color::rgb(12, 18, 30),
        );
        draw_border(
            surface,
            width,
            height,
            dx,
            dy,
            dw,
            dh,
            1,
            8,
            Color::rgb(56, 189, 248),
        );

        render_text(
            surface,
            width,
            height,
            dx + 10,
            dy + 8,
            if state.is_fetching {
                "Scanning streams..."
            } else {
                "Vortex Stream Formats"
            },
            Color::rgb(148, 163, 184),
            11.0,
            true,
        );
        fill_rect(
            surface,
            width,
            height,
            dx + 8,
            dy + 25,
            dw - 16,
            1,
            Color::rgb(30, 41, 59),
        );

        for (i, opt) in opts.iter().take(6).enumerate() {
            let ry = dy + 28 + (i as i32) * 28;
            fill_rounded_rect(
                surface,
                width,
                height,
                dx + 6,
                ry + 2,
                dw - 12,
                24,
                5,
                Color::rgb(19, 28, 49),
            );
            render_text(
                surface,
                width,
                height,
                dx + 12,
                ry + 7,
                &truncate_str(&opt.label, 27),
                Color::rgb(241, 245, 249),
                11.0,
                false,
            );
            render_text(
                surface,
                width,
                height,
                dx + dw - 54,
                ry + 7,
                &truncate_str(&opt.size_label, 7),
                Color::rgb(52, 211, 153),
                10.5,
                true,
            );
        }
    }

    if let Some(msg) = &state.status_text {
        let toast_y = if state.dropdown_open {
            let (_, dy, _, dh) = VortexOverlayState::dropdown_rect(geo, opts.len());
            dy + dh + 6
        } else {
            py + ph + 6
        };
        let bg = if state.status_is_error {
            Color::rgb(185, 28, 28)
        } else {
            Color::rgb(5, 150, 105)
        };
        let tw = 248;
        let tx = (px + pw - tw).max(geo.vp_x as i32 + 12);
        fill_rounded_rect(surface, width, height, tx, toast_y, tw, 24, 6, bg);
        render_text(
            surface,
            width,
            height,
            tx + 9,
            toast_y + 6,
            &truncate_str(msg, 34),
            Color::WHITE,
            11.0,
            true,
        );
    }
}

fn clean_title(raw: &str) -> String {
    raw.trim_end_matches(" - YouTube").trim().to_string()
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let cut: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{}...", cut)
    }
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(feature = "std")]
fn extract_json_str(json: &str, key: &str) -> Option<String> {
    let pat = format!("\"{}\":", key);
    let idx = json.find(&pat)?;
    let rest = json[idx + pat.len()..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let mut chars = rest[1..].chars();
    let mut val = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(esc) = chars.next() {
                val.push(esc);
            }
        } else if c == '"' {
            return Some(val);
        } else {
            val.push(c);
        }
    }
    None
}

#[cfg(feature = "std")]
fn extract_json_u64(json: &str, key: &str) -> u64 {
    let pat = format!("\"{}\":", key);
    let Some(idx) = json.find(&pat) else {
        return 0;
    };
    let rest = json[idx + pat.len()..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(0)
}

#[cfg(feature = "std")]
fn parse_preview_qualities(body: &str, fallback_url: &str) -> Vec<VortexStreamOption> {
    let Some(q_idx) = body.find("\"qualities\":") else {
        return Vec::new();
    };
    let after = &body[q_idx..];
    let mut items = Vec::new();
    let mut cursor = after;

    while let Some(obj_start) = cursor.find('{') {
        let slice = &cursor[obj_start..];
        let Some(obj_end) = slice.find('}') else {
            break;
        };
        let obj = &slice[..=obj_end];
        let label = extract_json_str(obj, "label").unwrap_or_else(|| "Stream".into());
        let url = extract_json_str(obj, "url").unwrap_or_else(|| fallback_url.to_string());
        let size = extract_json_u64(obj, "estimated_size_bytes");
        let is_hls = obj.contains("\"is_hls\":true") || url.contains(".m3u8");
        let size_label = if size >= 1024 * 1024 {
            format!("{} MB", size / (1024 * 1024))
        } else if size >= 1024 {
            format!("{} KB", size / 1024)
        } else if label.contains("[PO-Token Gated]") {
            "Gated".into()
        } else {
            "Stream".into()
        };

        items.push(VortexStreamOption {
            quality: label.clone(),
            label,
            url,
            size_label,
            size_bytes: size,
            is_hls,
        });
        cursor = &slice[obj_end + 1..];
        if items.len() >= 8 {
            break;
        }
    }

    // Unlocked streams first
    items.sort_by_key(|x| x.label.contains("[PO-Token Gated]"));
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::browser::AeroBrowser;

    fn sample_geo() -> LayoutGeometry {
        AeroBrowser::new().layout_geometry(1024, 720)
    }

    #[test]
    fn test_vortex_badge_visibility_and_click_flow() {
        assert!(VortexOverlayState::should_show_on_url(
            "https://www.youtube.com/watch?v=bY1cozLiK14"
        ));
        assert!(!VortexOverlayState::should_show_on_url(
            "https://www.youtube.com?feed=true"
        ));

        let geo = sample_geo();
        let (px, py, pw, ph) = VortexOverlayState::pill_rect(&geo);
        assert!(pw > 150 && ph > 20);

        let mut state = VortexOverlayState::new();
        assert!(!state.dropdown_open);

        // Clicking inside the floating pill opens the IDM format selector
        let clicked = state.handle_click(
            px + 10,
            py + 10,
            &geo,
            "https://www.youtube.com/watch?v=bY1cozLiK14",
            "Test Video - YouTube",
        );
        assert!(clicked);
        assert!(state.dropdown_open);

        // Clicking an option row inside the dropdown sets toast feedback cleanly
        let (dx, dy, _, _) = VortexOverlayState::dropdown_rect(&geo, 4);
        let row_clicked = state.handle_click(
            dx + 20,
            dy + 34,
            &geo,
            "https://www.youtube.com/watch?v=bY1cozLiK14",
            "Test Video - YouTube",
        );
        assert!(row_clicked);
        assert!(state.status_text.is_some());
    }

    #[test]
    fn test_vortex_overlay_renders_into_surface() {
        let geo = sample_geo();
        let mut surface = vec![0u32; 1024 * 720];
        let mut state = VortexOverlayState::new();
        state.dropdown_open = true;
        render_vortex_overlay(
            &mut surface,
            1024,
            720,
            &geo,
            &state,
            "https://www.youtube.com/watch?v=bY1cozLiK14",
        );
        // Verify non-zero pixels rendered inside pill bounds
        let (px, py, _, _) = VortexOverlayState::pill_rect(&geo);
        let idx = (py as usize + 5) * 1024 + (px as usize + 10);
        assert_ne!(surface[idx], 0);
    }
}
