//! # Aero Browser Controller
//!
//! Orchestrates the multi-tab manager, Omnibox, navigation controls,
//! Brave Shields privacy flyout, Chrome DevTools inspector, and layout renderer.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
#[cfg(feature = "std")]
use std::collections::BTreeMap;

use aero_engine::css::Color;
use aero_engine::dom::Node;
use aero_engine::html::HtmlParser;
use aero_engine::net::Url;
use aero_engine::{render_html_to_surface, render_html_to_surface_with_images, DisplayList, HitAction};
use aero_engine::shields::ShieldEngine;

use crate::bookmarks::{BookmarkItem, BookmarkManager};
use crate::chrome::{
    hit_test_chrome, render_bookmark_folder_dropdown, render_chrome, render_main_toggle_menu,
    render_more_tools_submenu, ChromeClickTarget, BOOKMARKS_HEIGHT, NAVBAR_HEIGHT,
    TAB_STRIP_HEIGHT, TOTAL_CHROME_HEIGHT,
};
use crate::devtools::{
    draw_border, fill_rect, fill_rounded_rect, hit_test_devtools, render_devtools_panel,
    DevToolsClickTarget, DevToolsDragMode, DevToolsState, DevToolsTab, DockSide,
};
use crate::shields_panel::render_shields_flyout;
use crate::tab::{Tab, TabManager};
use crate::vortex_bridge::{render_vortex_overlay, VortexOverlayState};

/// Per-tab independent background video/audio playback & UI state
/// so background tabs keep playing smoothly like Chrome, Brave, and Firefox.
#[derive(Debug, Clone)]
pub struct TabMediaSession {
    pub url: String,
    pub video_playing: bool,
    pub playback_sec: u32,
    pub playback_total_sec: u32,
    pub playback_frame: usize,
    pub is_subscribed: bool,
    pub likes: u32,
    pub video_quality: String,
    pub available_qualities: Vec<String>,
    pub video_muted: bool,
    pub volume_pct: u8,
    pub video_fullscreen: bool,
    pub desc_expanded: bool,
    #[cfg(feature = "std")]
    pub live_stream_frame: Option<std::sync::Arc<std::sync::Mutex<Option<Vec<u32>>>>>,
    #[cfg(feature = "std")]
    pub live_stream_dims: Option<std::sync::Arc<std::sync::Mutex<(usize, usize)>>>,
    #[cfg(feature = "std")]
    pub live_stream_qualities: Option<std::sync::Arc<std::sync::Mutex<Vec<String>>>>,
    #[cfg(feature = "std")]
    pub live_stream_paused: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_volume: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    #[cfg(feature = "std")]
    pub live_stream_clock_ms: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
}

/// Pointer cursor hint for smooth native OS cursor feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AeroCursor {
    Default,
    Pointer,
    Text,
    ResizeEW,
    ResizeNS,
    ResizeNWSE,
    ResizeNESW,
}

/// Configurable web search engine (defaults to Google; switchable dynamically).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchEngine {
    Google,
    Brave,
    DuckDuckGo,
    Bing,
    Aero,
}

impl SearchEngine {
    pub fn name(&self) -> &'static str {
        match self {
            SearchEngine::Google => "Google",
            SearchEngine::Brave => "Brave Search",
            SearchEngine::DuckDuckGo => "DuckDuckGo",
            SearchEngine::Bing => "Bing",
            SearchEngine::Aero => "Aero Search",
        }
    }

    pub fn search_url(&self, query: &str) -> String {
        let encoded = query.trim().replace(' ', "+");
        match self {
            SearchEngine::Google => format!("https://www.google.com/search?q={}", encoded),
            SearchEngine::Brave => format!("https://search.brave.com/search?q={}", encoded),
            SearchEngine::DuckDuckGo => format!("https://duckduckgo.com/?q={}", encoded),
            SearchEngine::Bing => format!("https://www.bing.com/search?q={}", encoded),
            SearchEngine::Aero => format!("about:search?q={}", encoded),
        }
    }
}

/// Window control action requested by the browser chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Minimize,
    ToggleMaximize,
    Close,
    DragStart,
}

/// Layout geometry computed for browser viewport and DevTools panel across all 4 dock orientations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutGeometry {
    pub vp_x: usize,
    pub vp_y: usize,
    pub vp_w: usize,
    pub vp_h: usize,
    pub dt_x: i32,
    pub dt_y: i32,
    pub dt_w: i32,
    pub dt_h: i32,
}

/// The primary Aero Browser state controller.
pub struct AeroBrowser {
    pub tab_mgr: TabManager,
    pub bookmarks: BookmarkManager,
    pub shields: ShieldEngine,
    pub devtools: DevToolsState,
    pub show_shields_flyout: bool,
    pub show_main_menu: bool,
    pub show_more_tools_submenu: bool,
    pub open_bookmark_folder: Option<usize>,
    pub omnibox_text: String,
    pub omnibox_focused: bool,
    pub omnibox_cursor: usize,
    pub omnibox_select_all: bool,
    pub clipboard_text: String,
    pub cached_dom: Option<Node>,
    pub cached_display_list: Option<DisplayList>,
    pub cached_vp_pixels: Option<(usize, usize, i32, String, usize, bool, Vec<u32>, f32)>,
    // In-page interactive YouTube search and streaming playback state
    pub page_input_focused: bool,
    pub page_search_query: String,
    pub search_cursor_visible: bool,
    pub video_playing: bool,
    pub playback_sec: u32,
    pub playback_total_sec: u32,
    pub playback_frame: usize,
    pub is_subscribed: bool,
    pub likes: u32,
    pub video_quality: String,
    pub available_qualities: Vec<String>,
    pub quality_menu_open: bool,
    pub video_fullscreen: bool,
    pub desc_expanded: bool,
    pub video_muted: bool,
    pub volume_pct: u8,
    pub vortex: VortexOverlayState,
    pub pending_window_action: Option<WindowAction>,
    pub is_maximized: bool,
    pub hovered_chrome_target: ChromeClickTarget,
    pub search_engine: SearchEngine,
    pub yt_search_history: Vec<String>,
    #[cfg(feature = "std")]
    pub live_stream_frame: Option<std::sync::Arc<std::sync::Mutex<Option<Vec<u32>>>>>,
    #[cfg(feature = "std")]
    pub live_stream_dims: Option<std::sync::Arc<std::sync::Mutex<(usize, usize)>>>,
    #[cfg(feature = "std")]
    pub live_stream_qualities: Option<std::sync::Arc<std::sync::Mutex<Vec<String>>>>,
    #[cfg(feature = "std")]
    pub live_stream_paused: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_volume: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    #[cfg(feature = "std")]
    pub live_stream_clock_ms: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    /// Per-tab media sessions keyed by `Tab::id` so background tabs stay active across tab switches.
    pub tab_media: BTreeMap<usize, TabMediaSession>,
}

impl AeroBrowser {
    /// Initializes a new browser session with default homepage tab and bookmarks.
    pub fn new() -> Self {
        let shields = ShieldEngine::new();
        let tab_mgr = TabManager::new(&shields.stats);
        let bookmarks = BookmarkManager::new();
        let devtools = DevToolsState::default();
        let omnibox_text = tab_mgr.active_tab().url.clone();

        AeroBrowser {
            tab_mgr,
            bookmarks,
            shields,
            devtools,
            show_shields_flyout: false,
            show_main_menu: false,
            show_more_tools_submenu: false,
            open_bookmark_folder: None,
            omnibox_text: omnibox_text.clone(),
            omnibox_focused: false,
            omnibox_cursor: omnibox_text.chars().count(),
            omnibox_select_all: false,
            clipboard_text: String::new(),
            cached_dom: None,
            cached_display_list: None,
            cached_vp_pixels: None,
            page_input_focused: false,
            page_search_query: String::new(),
            search_cursor_visible: true,
            video_playing: true,
            playback_sec: 0,
            playback_total_sec: 240,
            playback_frame: 0,
            is_subscribed: false,
            likes: 4300,
            video_quality: "720p".to_owned(),
            available_qualities: vec![
                "1080p".to_owned(),
                "720p".to_owned(),
                "480p".to_owned(),
                "360p".to_owned(),
            ],
            quality_menu_open: false,
            video_fullscreen: false,
            desc_expanded: false,
            video_muted: false,
            volume_pct: 85,
            vortex: VortexOverlayState::new(),
            pending_window_action: None,
            is_maximized: false,
            hovered_chrome_target: ChromeClickTarget::None,
            search_engine: SearchEngine::Google,
            yt_search_history: vec![
                "rust osdev novaos".to_owned(),
                "4k nature documentary".to_owned(),
                "lofi hip hop radio".to_owned(),
            ],
            #[cfg(feature = "std")]
            live_stream_frame: None,
            #[cfg(feature = "std")]
            live_stream_dims: None,
            #[cfg(feature = "std")]
            live_stream_qualities: None,
            #[cfg(feature = "std")]
            live_stream_paused: None,
            #[cfg(feature = "std")]
            live_stream_stop: None,
            #[cfg(feature = "std")]
            live_stream_volume: None,
            #[cfg(feature = "std")]
            live_stream_clock_ms: None,
            tab_media: BTreeMap::new(),
        }
    }

    /// Re-renders the active tab's HTML using dynamic in-page state (typing query, focus, live playback).
    pub fn refresh_current_page(&mut self) {
        let active_url = self.tab_mgr.active_tab().url.clone();
        if active_url.contains("youtube.com") || active_url.contains("youtube") {
            #[cfg(feature = "std")]
            {
                let (title, html) = Tab::build_youtube_page_html_with_player_opts(
                    &active_url,
                    &self.page_search_query,
                    self.page_input_focused,
                    self.search_cursor_visible,
                    self.video_playing,
                    self.is_subscribed,
                    self.likes,
                    self.playback_sec,
                    self.playback_frame,
                    &self.yt_search_history,
                    &self.video_quality,
                    self.video_muted,
                    self.volume_pct,
                    self.desc_expanded,
                );
                if let Some(vid) = active_url.split("v=").nth(1).and_then(|s| s.split('&').next()) {
                    let v = Tab::get_video_by_id(vid);
                    self.playback_total_sec = Tab::parse_duration_to_sec(&v.duration).max(1);
                }
                let tab = self.tab_mgr.active_tab_mut();
                tab.title = title;
                tab.html_source = html;
                self.cached_dom = None;
                self.cached_vp_pixels = None;
            }
        }
    }

    pub fn sync_live_playback_controls(&mut self) {
        let paused = !self.video_playing;
        let eff_vol = if self.video_muted { 0 } else { self.volume_pct.min(100) };
        #[cfg(feature = "std")]
        {
            if let Some(ref p) = self.live_stream_paused {
                p.store(paused, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(ref v) = self.live_stream_volume {
                v.store(eff_vol, std::sync::atomic::Ordering::Relaxed);
            }
        }
        self.save_active_media_session();
        self.sync_tab_audio_indicators();
    }

    pub fn set_volume_pct(&mut self, pct: u8) {
        let clamped = pct.min(100);
        self.volume_pct = clamped;
        self.video_muted = clamped == 0;
        self.sync_live_playback_controls();
        self.refresh_current_page();
    }

    pub fn adjust_volume(&mut self, delta: i16) {
        let base = if self.video_muted && delta > 0 { 0 } else { self.volume_pct as i16 };
        let next = (base + delta).clamp(0, 100) as u8;
        self.set_volume_pct(next);
    }

    fn sync_tab_audio_indicators(&mut self) -> bool {
        let active_id = self.tab_mgr.active_tab().id;
        let mut any_changed = false;
        for tab in &mut self.tab_mgr.tabs {
            let playing_audio = if let Some(sess) = self.tab_media.get(&tab.id) {
                sess.video_playing && !sess.video_muted
            } else if tab.id == active_id {
                (tab.url.contains("watch?v=") || tab.url.contains("/watch"))
                    && self.video_playing
                    && !self.video_muted
            } else {
                false
            };
            if tab.has_playing_audio != playing_audio {
                tab.has_playing_audio = playing_audio;
                any_changed = true;
            }
        }
        any_changed
    }

    pub fn save_active_media_session(&mut self) {
        let active_id = self.tab_mgr.active_tab().id;
        let active_url = self.tab_mgr.active_tab().url.clone();
        let is_watch = active_url.contains("watch?v=") || active_url.contains("/watch");
        if !is_watch && !self.tab_media.contains_key(&active_id) {
            return;
        }
        let sess = TabMediaSession {
            url: active_url,
            video_playing: self.video_playing,
            playback_sec: self.playback_sec,
            playback_total_sec: self.playback_total_sec,
            playback_frame: self.playback_frame,
            is_subscribed: self.is_subscribed,
            likes: self.likes,
            video_quality: self.video_quality.clone(),
            available_qualities: self.available_qualities.clone(),
            video_muted: self.video_muted,
            volume_pct: self.volume_pct,
            video_fullscreen: self.video_fullscreen,
            desc_expanded: self.desc_expanded,
            #[cfg(feature = "std")]
            live_stream_frame: self.live_stream_frame.clone(),
            #[cfg(feature = "std")]
            live_stream_dims: self.live_stream_dims.clone(),
            #[cfg(feature = "std")]
            live_stream_qualities: self.live_stream_qualities.clone(),
            #[cfg(feature = "std")]
            live_stream_paused: self.live_stream_paused.clone(),
            #[cfg(feature = "std")]
            live_stream_stop: self.live_stream_stop.clone(),
            #[cfg(feature = "std")]
            live_stream_volume: self.live_stream_volume.clone(),
            #[cfg(feature = "std")]
            live_stream_clock_ms: self.live_stream_clock_ms.clone(),
        };
        self.tab_media.insert(active_id, sess);
    }

    pub fn restore_active_media_session(&mut self) {
        let active_id = self.tab_mgr.active_tab().id;
        if let Some(sess) = self.tab_media.get(&active_id).cloned() {
            self.video_playing = sess.video_playing;
            self.playback_sec = sess.playback_sec;
            self.playback_total_sec = sess.playback_total_sec;
            self.playback_frame = sess.playback_frame;
            self.is_subscribed = sess.is_subscribed;
            self.likes = sess.likes;
            self.video_quality = sess.video_quality;
            self.available_qualities = sess.available_qualities;
            self.video_muted = sess.video_muted;
            self.volume_pct = sess.volume_pct;
            self.video_fullscreen = sess.video_fullscreen;
            self.desc_expanded = sess.desc_expanded;
            #[cfg(feature = "std")]
            {
                self.live_stream_frame = sess.live_stream_frame;
                self.live_stream_dims = sess.live_stream_dims;
                self.live_stream_qualities = sess.live_stream_qualities;
                self.live_stream_paused = sess.live_stream_paused;
                self.live_stream_stop = sess.live_stream_stop;
                self.live_stream_volume = sess.live_stream_volume;
                self.live_stream_clock_ms = sess.live_stream_clock_ms;
            }
        } else {
            // Reset active view without stopping background tabs' running streams
            self.video_fullscreen = false;
            self.quality_menu_open = false;
            #[cfg(feature = "std")]
            {
                self.live_stream_stop = None;
                self.live_stream_paused = None;
                self.live_stream_frame = None;
                self.live_stream_dims = None;
                self.live_stream_qualities = None;
                self.live_stream_volume = None;
                self.live_stream_clock_ms = None;
            }
        }
    }

    #[cfg(feature = "std")]
    pub fn stop_media_for_tab(&mut self, tab_id: usize) {
        if let Some(sess) = self.tab_media.remove(&tab_id) {
            if let Some(ref stop) = sess.live_stream_stop {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        if self.tab_mgr.active_tab().id == tab_id {
            if let Some(ref stop) = self.live_stream_stop {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            self.live_stream_stop = None;
            self.live_stream_paused = None;
            self.live_stream_frame = None;
            self.live_stream_dims = None;
            self.live_stream_qualities = None;
            self.live_stream_volume = None;
            self.live_stream_clock_ms = None;
        }
    }

    #[cfg(not(feature = "std"))]
    pub fn stop_media_for_tab(&mut self, tab_id: usize) {
        self.tab_media.remove(&tab_id);
    }

    /// Switches active tab cleanly while preserving background playback across all tabs.
    pub fn switch_to_tab(&mut self, idx: usize) {
        if idx >= self.tab_mgr.tabs.len() {
            return;
        }
        self.save_active_media_session();
        self.tab_mgr.switch_tab(idx);
        self.restore_active_media_session();
        self.sync_tab_audio_indicators();
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = false;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        self.omnibox_focused = false;
        self.page_input_focused = false;
        self.quality_menu_open = false;
        self.refresh_current_page();
    }

    /// Closes tab at `idx`, stopping only that tab's background stream without disturbing other tabs.
    pub fn close_tab_at(&mut self, idx: usize) {
        if self.tab_mgr.tabs.len() <= 1 || idx >= self.tab_mgr.tabs.len() {
            return;
        }
        let closed_id = self.tab_mgr.tabs[idx].id;
        let active_id = self.tab_mgr.active_tab().id;
        if closed_id != active_id {
            self.save_active_media_session();
        }
        self.stop_media_for_tab(closed_id);
        self.tab_mgr.close_tab(idx);
        self.restore_active_media_session();
        self.sync_tab_audio_indicators();
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = false;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        self.omnibox_focused = false;
        self.page_input_focused = false;
        self.refresh_current_page();
    }

    /// Returns true if the active or any background tab has active live animations/media playback or Vortex polling.
    pub fn is_animating(&self) -> bool {
        if self.vortex.has_pending() {
            return true;
        }
        if self.tab_media.values().any(|s| s.video_playing) {
            return true;
        }
        let active_url = self.active_tab().url.as_str();
        let is_yt = active_url.contains("youtube.com") || active_url.contains("youtube");
        if is_yt {
            let is_watch = active_url.contains("watch?v=") || active_url.contains("/watch");
            (is_watch && self.video_playing) || self.page_input_focused
        } else {
            false
        }
    }

    /// Advances live playback timers and streams for ALL tabs so background YouTube keeps playing smoothly.
    pub fn tick_animation(&mut self) -> bool {
        let vortex_dirty = self.vortex.poll();
        let active_id = self.tab_mgr.active_tab().id;
        let active_url = self.active_tab().url.clone();
        let active_is_watch = active_url.contains("watch?v=") || active_url.contains("/watch");

        if active_is_watch {
            if let Some(sess) = self.tab_media.get_mut(&active_id) {
                sess.video_playing = self.video_playing;
                sess.playback_sec = self.playback_sec;
                sess.playback_total_sec = self.playback_total_sec;
                sess.video_quality = self.video_quality.clone();
                sess.video_muted = self.video_muted;
                sess.volume_pct = self.volume_pct;
                sess.video_fullscreen = self.video_fullscreen;
                sess.desc_expanded = self.desc_expanded;
                sess.is_subscribed = self.is_subscribed;
                sess.likes = self.likes;
            }
        }

        let mut changed = vortex_dirty;
        let mut need_html_refresh = false;
        let mut active_in_media = false;
        let mut active_playing_tick = false;

        for (&tid, sess) in self.tab_media.iter_mut() {
            sess.playback_frame = sess.playback_frame.wrapping_add(1);
            #[cfg(feature = "std")]
            if let Some(ref paused) = sess.live_stream_paused {
                paused.store(!sess.video_playing, std::sync::atomic::Ordering::Relaxed);
            }
            #[cfg(feature = "std")]
            if let Some(ref vol) = sess.live_stream_volume {
                let eff = if sess.video_muted { 0 } else { sess.volume_pct.min(100) };
                vol.store(eff, std::sync::atomic::Ordering::Relaxed);
            }
            #[cfg(feature = "std")]
            if let Some(ref q_arc) = sess.live_stream_qualities {
                if let Ok(mut q_guard) = q_arc.try_lock() {
                    if !q_guard.is_empty() && *q_guard != sess.available_qualities {
                        sess.available_qualities = q_guard.clone();
                        q_guard.clear();
                        if tid == active_id {
                            self.available_qualities = sess.available_qualities.clone();
                            changed = true;
                        }
                    }
                }
            }
            if sess.video_playing {
                #[cfg(feature = "std")]
                let clock_sec = sess
                    .live_stream_clock_ms
                    .as_ref()
                    .map(|c| (c.load(std::sync::atomic::Ordering::Relaxed) / 1000) as u32)
                    .unwrap_or(0);
                #[cfg(not(feature = "std"))]
                let clock_sec = 0u32;

                if clock_sec > 0 {
                    let capped = clock_sec.min(sess.playback_total_sec);
                    if capped != sess.playback_sec {
                        sess.playback_sec = capped;
                        if tid == active_id {
                            need_html_refresh = true;
                        }
                    }
                } else if sess.playback_frame % 10 == 0 && sess.playback_sec < sess.playback_total_sec {
                    sess.playback_sec = sess.playback_sec.saturating_add(1);
                    if tid == active_id {
                        need_html_refresh = true;
                    }
                }
                if tid == active_id {
                    active_playing_tick = true;
                }
            }
            if tid == active_id {
                active_in_media = true;
                self.playback_sec = sess.playback_sec;
                self.playback_frame = sess.playback_frame;
                self.playback_total_sec = sess.playback_total_sec;
            }
        }

        if active_in_media {
            if active_playing_tick {
                changed = true;
            }
        } else {
            let is_yt = active_url.contains("youtube.com") || active_url.contains("youtube");
            if is_yt {
                self.playback_frame = self.playback_frame.wrapping_add(1);
                #[cfg(feature = "std")]
                if let Some(ref paused) = self.live_stream_paused {
                    paused.store(!self.video_playing, std::sync::atomic::Ordering::Relaxed);
                }
                #[cfg(feature = "std")]
                if let Some(ref q_arc) = self.live_stream_qualities {
                    if let Ok(mut q_guard) = q_arc.try_lock() {
                        if !q_guard.is_empty() && *q_guard != self.available_qualities {
                            self.available_qualities = q_guard.clone();
                            q_guard.clear();
                            changed = true;
                        }
                    }
                }
                if active_is_watch && self.video_playing {
                    if self.playback_frame % 10 == 0 && self.playback_sec < self.playback_total_sec {
                        self.playback_sec = self.playback_sec.saturating_add(1);
                        need_html_refresh = true;
                    }
                    changed = true;
                }
            }
        }

        if self.page_input_focused {
            if !active_in_media {
                self.playback_frame = self.playback_frame.wrapping_add(1);
            }
            let new_cursor = (self.playback_frame % 6) < 3;
            if new_cursor != self.search_cursor_visible {
                self.search_cursor_visible = new_cursor;
                changed = true;
                need_html_refresh = true;
            }
        }

        if self.sync_tab_audio_indicators() {
            changed = true;
        }
        if need_html_refresh {
            self.refresh_current_page();
        }
        changed
    }

    /// Calculates the layout geometry for the webpage viewport and DevTools panel based on dock side.
    pub fn layout_geometry(&self, width: usize, height: usize) -> LayoutGeometry {
        let chrome_h = TOTAL_CHROME_HEIGHT as usize;
        if !self.devtools.is_open {
            return LayoutGeometry {
                vp_x: 0,
                vp_y: chrome_h,
                vp_w: width,
                vp_h: height.saturating_sub(chrome_h),
                dt_x: 0,
                dt_y: 0,
                dt_w: 0,
                dt_h: 0,
            };
        }

        match self.devtools.dock_side {
            DockSide::Bottom => {
                let max_h = (height.saturating_sub(chrome_h + 80) as i32).max(120);
                let dt_h = self.devtools.panel_height.clamp(120, max_h);
                let vp_h = height.saturating_sub(chrome_h + dt_h as usize);
                let dt_y = (height as i32) - dt_h;
                LayoutGeometry {
                    vp_x: 0,
                    vp_y: chrome_h,
                    vp_w: width,
                    vp_h,
                    dt_x: 0,
                    dt_y,
                    dt_w: width as i32,
                    dt_h,
                }
            }
            DockSide::Right => {
                let max_w = (width.saturating_sub(180) as i32).max(260);
                let dt_w = self.devtools.panel_width.clamp(260, max_w);
                let vp_w = width.saturating_sub(dt_w as usize);
                let dt_x = (width as i32) - dt_w;
                let dt_h = (height.saturating_sub(chrome_h)) as i32;
                LayoutGeometry {
                    vp_x: 0,
                    vp_y: chrome_h,
                    vp_w,
                    vp_h: height.saturating_sub(chrome_h),
                    dt_x,
                    dt_y: chrome_h as i32,
                    dt_w,
                    dt_h,
                }
            }
            DockSide::Left => {
                let max_w = (width.saturating_sub(180) as i32).max(260);
                let dt_w = self.devtools.panel_width.clamp(260, max_w);
                let vp_w = width.saturating_sub(dt_w as usize);
                let dt_h = (height.saturating_sub(chrome_h)) as i32;
                LayoutGeometry {
                    vp_x: dt_w as usize,
                    vp_y: chrome_h,
                    vp_w,
                    vp_h: height.saturating_sub(chrome_h),
                    dt_x: 0,
                    dt_y: chrome_h as i32,
                    dt_w,
                    dt_h,
                }
            }
            DockSide::Undocked => {
                let dt_w = self.devtools.undocked_w.clamp(360, (width as i32 - 40).max(360));
                let dt_h = self.devtools.undocked_h.clamp(240, (height as i32 - chrome_h as i32 - 40).max(240));
                let dt_x = self.devtools.undocked_x.clamp(20, (width as i32 - dt_w - 20).max(20));
                let dt_y = self.devtools.undocked_y.clamp(chrome_h as i32 + 10, (height as i32 - dt_h - 20).max(chrome_h as i32 + 10));
                LayoutGeometry {
                    vp_x: 0,
                    vp_y: chrome_h,
                    vp_w: width,
                    vp_h: height.saturating_sub(chrome_h),
                    dt_x,
                    dt_y,
                    dt_w,
                    dt_h,
                }
            }
        }
    }

    /// Handles mouse button down for DevTools resizing or moving.
    pub fn handle_mouse_down(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
        if !self.devtools.is_open {
            return false;
        }

        let geo = self.layout_geometry(width, height);

        match self.devtools.dock_side {
            DockSide::Bottom => {
                // Splitter bar hit test (thickness: 8px around border)
                if y >= geo.dt_y - 6 && y <= geo.dt_y + 4 && x >= 0 && x < width as i32 {
                    self.devtools.is_dragging = true;
                    self.devtools.drag_mode = DevToolsDragMode::ResizeBottom;
                    self.devtools.drag_start_y = y;
                    self.devtools.drag_start_dim = self.devtools.panel_height;
                    return true;
                }
            }
            DockSide::Right => {
                // Splitter bar hit test (thickness: 8px around left edge of panel)
                if x >= geo.dt_x - 6 && x <= geo.dt_x + 4 && y >= geo.dt_y && y < height as i32 {
                    self.devtools.is_dragging = true;
                    self.devtools.drag_mode = DevToolsDragMode::ResizeRight;
                    self.devtools.drag_start_x = x;
                    self.devtools.drag_start_dim = self.devtools.panel_width;
                    return true;
                }
            }
            DockSide::Left => {
                // Splitter bar hit test (thickness: 8px around right edge of panel)
                if x >= geo.dt_w - 4 && x <= geo.dt_w + 6 && y >= geo.dt_y && y < height as i32 {
                    self.devtools.is_dragging = true;
                    self.devtools.drag_mode = DevToolsDragMode::ResizeLeft;
                    self.devtools.drag_start_x = x;
                    self.devtools.drag_start_dim = self.devtools.panel_width;
                    return true;
                }
            }
            DockSide::Undocked => {
                // Undocked Title Bar at geo.dt_y .. geo.dt_y + 26
                if x >= geo.dt_x && x < geo.dt_x + geo.dt_w && y >= geo.dt_y && y < geo.dt_y + 26 {
                    // Re-dock to bottom button [⬓]
                    if x >= geo.dt_x + geo.dt_w - 52 && x < geo.dt_x + geo.dt_w - 28 {
                        self.devtools.dock_side = DockSide::Bottom;
                        return true;
                    }
                    // Close button [✕]
                    if x >= geo.dt_x + geo.dt_w - 26 && x < geo.dt_x + geo.dt_w - 4 {
                        self.devtools.is_open = false;
                        return true;
                    }
                    // Moving floating window
                    self.devtools.is_dragging = true;
                    self.devtools.drag_mode = DevToolsDragMode::MoveUndocked;
                    self.devtools.drag_start_x = x - geo.dt_x;
                    self.devtools.drag_start_y = y - geo.dt_y;
                    return true;
                }
                // Resize bottom-right corner
                if x >= geo.dt_x + geo.dt_w - 14 && x <= geo.dt_x + geo.dt_w && y >= geo.dt_y + geo.dt_h - 14 && y <= geo.dt_y + geo.dt_h {
                    self.devtools.is_dragging = true;
                    self.devtools.drag_mode = DevToolsDragMode::ResizeUndockedCorner;
                    return true;
                }
            }
        }

        false
    }

    /// Handles mouse motion to update DevTools size or position while dragging.
    pub fn handle_mouse_move(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
        if !self.devtools.is_dragging {
            return false;
        }

        let chrome_h = TOTAL_CHROME_HEIGHT as i32;

        match self.devtools.drag_mode {
            DevToolsDragMode::ResizeBottom => {
                let delta_y = y - self.devtools.drag_start_y;
                let new_h = self.devtools.drag_start_dim - delta_y;
                let max_h = (height as i32 - chrome_h - 60).max(120);
                self.devtools.panel_height = new_h.clamp(120, max_h);
                true
            }
            DevToolsDragMode::ResizeRight => {
                let delta_x = x - self.devtools.drag_start_x;
                let new_w = self.devtools.drag_start_dim - delta_x;
                let max_w = (width as i32 - 180).max(260);
                self.devtools.panel_width = new_w.clamp(260, max_w);
                true
            }
            DevToolsDragMode::ResizeLeft => {
                let delta_x = x - self.devtools.drag_start_x;
                let new_w = self.devtools.drag_start_dim + delta_x;
                let max_w = (width as i32 - 180).max(260);
                self.devtools.panel_width = new_w.clamp(260, max_w);
                true
            }
            DevToolsDragMode::MoveUndocked => {
                self.devtools.undocked_x = (x - self.devtools.drag_start_x).clamp(0, (width as i32 - 100).max(0));
                self.devtools.undocked_y = (y - self.devtools.drag_start_y).clamp(chrome_h, (height as i32 - 80).max(chrome_h));
                true
            }
            DevToolsDragMode::ResizeUndockedCorner => {
                let new_w = x - self.devtools.undocked_x;
                let new_h = y - self.devtools.undocked_y;
                self.devtools.undocked_w = new_w.clamp(360, (width as i32 - 20).max(360));
                self.devtools.undocked_h = new_h.clamp(240, (height as i32 - chrome_h - 20).max(240));
                true
            }
            DevToolsDragMode::None => false,
        }
    }

    /// Handles mouse button release to finalize dragging.
    pub fn handle_mouse_up(&mut self, _x: i32, _y: i32, _width: usize, _height: usize) -> bool {
        if self.devtools.is_dragging {
            self.devtools.is_dragging = false;
            self.devtools.drag_mode = DevToolsDragMode::None;
            return true;
        }
        false
    }

    /// Returns a reference to the active tab.
    pub fn active_tab(&self) -> &Tab {
        self.tab_mgr.active_tab()
    }

    /// Returns a mutable reference to the active tab.
    pub fn active_tab_mut(&mut self) -> &mut Tab {
        self.tab_mgr.active_tab_mut()
    }

    /// Navigates the current active tab to a new URL.
    pub fn navigate(&mut self, url: &str) {
        let domain = Url::parse(url).map(|u| u.host).unwrap_or_default();
        let action = self.shields.evaluate_url(url, &domain);
        let target_url = match action {
            aero_engine::shields::UrlAction::Allow(u) => u,
            aero_engine::shields::UrlAction::UpgradeHttps(u) => u,
            aero_engine::shields::UrlAction::Block { reason } => {
                format!("about:shields?blocked={}", reason)
            }
        };

        let active_id = self.tab_mgr.active_tab().id;
        self.tab_mgr.navigate_active(&target_url, &self.shields.stats);
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.cached_dom = None;
        self.quality_menu_open = false;
        if target_url.contains("watch?v=") || target_url.contains("/watch") {
            self.stop_media_for_tab(active_id);
            self.video_playing = true;
            self.playback_sec = 0;
            self.playback_frame = 0;
            self.desc_expanded = false;
            #[cfg(feature = "std")]
            self.start_live_video_stream(&target_url);
            self.save_active_media_session();
        } else {
            self.video_fullscreen = false;
            self.stop_media_for_tab(active_id);
        }
        self.sync_tab_audio_indicators();
        self.vortex.reset_for_url(&target_url);
        if VortexOverlayState::should_show_on_url(&target_url) {
            self.vortex.request_preview(&target_url);
        }
        self.refresh_current_page();
    }

    /// Navigates back in history for the active tab.
    pub fn go_back(&mut self) -> bool {
        let active_id = self.tab_mgr.active_tab().id;
        let stats = &self.shields.stats;
        let res = self.tab_mgr.active_tab_mut().go_back(stats);
        if res {
            let new_url = self.tab_mgr.active_tab().url.clone();
            self.omnibox_text = new_url.clone();
            self.cached_dom = None;
            self.stop_media_for_tab(active_id);
            if new_url.contains("watch?v=") || new_url.contains("/watch") {
                self.video_playing = true;
                self.playback_sec = 0;
                #[cfg(feature = "std")]
                self.start_live_video_stream(&new_url);
                self.save_active_media_session();
            }
            self.sync_tab_audio_indicators();
        }
        res
    }

    /// Navigates forward in history for the active tab.
    pub fn go_forward(&mut self) -> bool {
        let active_id = self.tab_mgr.active_tab().id;
        let stats = &self.shields.stats;
        let res = self.tab_mgr.active_tab_mut().go_forward(stats);
        if res {
            let new_url = self.tab_mgr.active_tab().url.clone();
            self.omnibox_text = new_url.clone();
            self.cached_dom = None;
            self.stop_media_for_tab(active_id);
            if new_url.contains("watch?v=") || new_url.contains("/watch") {
                self.video_playing = true;
                self.playback_sec = 0;
                #[cfg(feature = "std")]
                self.start_live_video_stream(&new_url);
                self.save_active_media_session();
            }
            self.sync_tab_audio_indicators();
        }
        res
    }

    /// Opens a new tab with given URL and focuses the Omnibox for immediate typing,
    /// without pausing or interrupting media playing in existing tabs.
    pub fn new_tab(&mut self, url: &str) -> usize {
        self.save_active_media_session();
        let idx = self.tab_mgr.new_tab(url, &self.shields.stats);
        let target_url = self.tab_mgr.active_tab().url.clone();
        self.restore_active_media_session();
        if target_url.contains("watch?v=") || target_url.contains("/watch") {
            self.video_playing = true;
            self.playback_sec = 0;
            self.playback_frame = 0;
            #[cfg(feature = "std")]
            self.start_live_video_stream(&target_url);
            self.save_active_media_session();
        }
        self.sync_tab_audio_indicators();
        self.omnibox_text = target_url;
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = url == "about:newtab" || url.is_empty();
        self.omnibox_focused = url == "about:newtab" || url.is_empty();
        self.page_input_focused = false;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        idx
    }

    /// Returns the appropriate native OS cursor icon for `(x, y)` (smooth Pointer/Text/Resize feedback).
    pub fn cursor_icon_at(&self, x: i32, y: i32, width: usize, height: usize) -> AeroCursor {
        let w = width as i32;
        let h = height as i32;
        let m = 6;
        if (x <= m && y <= m) || (x >= w - m && y >= h - m) {
            return AeroCursor::ResizeNWSE;
        }
        if (x >= w - m && y <= m) || (x <= m && y >= h - m) {
            return AeroCursor::ResizeNESW;
        }
        if x <= m || x >= w - m {
            return AeroCursor::ResizeEW;
        }
        if y <= m || y >= h - m {
            return AeroCursor::ResizeNS;
        }
        match hit_test_chrome(x, y, width, &self.tab_mgr, &self.bookmarks) {
            ChromeClickTarget::OmniboxFocus => return AeroCursor::Text,
            ChromeClickTarget::None | ChromeClickTarget::WindowDrag => {}
            _ => return AeroCursor::Pointer,
        }
        if y >= TOTAL_CHROME_HEIGHT {
            let vy = y - TOTAL_CHROME_HEIGHT;
            let active_url = self.active_tab().url.as_str();
            if active_url.contains("youtube.com") || active_url.contains("youtube") {
                if vy <= 56 && x >= 240 && x <= 740 {
                    return AeroCursor::Text;
                }
                if vy <= 56 && x > 740 && x <= 820 {
                    return AeroCursor::Pointer;
                }
                if vy > 56 {
                    return AeroCursor::Pointer;
                }
            } else if let Some(ref dl) = self.cached_display_list {
                let y_doc = vy as f32 + self.active_tab().scroll_y;
                if let Some(action) = dl.hit_test_action(x as f32, y_doc) {
                    return match action {
                        HitAction::Link(_) | HitAction::SubmitButton { .. } => AeroCursor::Pointer,
                        HitAction::Input { .. } => AeroCursor::Text,
                    };
                }
            }
        }
        AeroCursor::Default
    }

    /// Updates hover state for chrome buttons (window controls, etc.).
    pub fn handle_hover(&mut self, x: i32, y: i32, width: usize, _height: usize) -> bool {
        let target = hit_test_chrome(x, y, width, &self.tab_mgr, &self.bookmarks);
        let mapped = match target {
            ChromeClickTarget::WindowMinimize
            | ChromeClickTarget::WindowMaximize
            | ChromeClickTarget::WindowClose => target,
            _ => ChromeClickTarget::None,
        };
        if mapped != self.hovered_chrome_target {
            self.hovered_chrome_target = mapped;
            true
        } else {
            false
        }
    }

    /// Handles mouse clicks at `(x, y)` inside the browser window.
    pub fn handle_click(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
        let w = width as i32;
        let h = height as i32;

        // 1. More Tools Submenu Click Handling (if open) - Image 5
        if self.show_more_tools_submenu {
            let sub_w = 260;
            let sub_h = 330;
            let main_menu_w = 350;
            let menu_x = w - main_menu_w - 12;
            let sub_x = menu_x - sub_w - 4;
            let sub_y = TOTAL_CHROME_HEIGHT + 236;

            if x >= sub_x && x < sub_x + sub_w && y >= sub_y && y < sub_y + sub_h {
                let rel_y = y - sub_y - 8;
                if rel_y >= 55 && rel_y < 79 {
                    // Sync
                    self.navigate("about:settings?category=sync");
                    self.show_main_menu = false;
                    self.show_more_tools_submenu = false;
                    return true;
                } else if rel_y >= 237 && rel_y < 261 {
                    // Developer tools (Ctrl+Shift+I)
                    self.devtools.is_open = !self.devtools.is_open;
                    self.show_main_menu = false;
                    self.show_more_tools_submenu = false;
                    return true;
                } else if rel_y >= 261 && rel_y < 285 {
                    // Task manager (Shift+Esc)
                    self.navigate("about:shields");
                    self.show_main_menu = false;
                    self.show_more_tools_submenu = false;
                    return true;
                }
                return true;
            } else {
                self.show_more_tools_submenu = false;
            }
        }

        // 2. Main Menu Click Handling (if open) - Image 3
        if self.show_main_menu {
            let menu_w = 350;
            let menu_h = 574;
            let menu_x = w - menu_w - 12;
            let menu_y = TOTAL_CHROME_HEIGHT - 4;

            if x >= menu_x && x < menu_x + menu_w && y >= menu_y && y < menu_y + menu_h {
                let rel_y = y - menu_y - 8;
                if rel_y >= 0 && rel_y < 24 {
                    // New tab
                    self.new_tab("about:newtab");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 24 && rel_y < 72 {
                    // New window / private
                    self.new_tab("about:newtab");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 103 && rel_y < 127 {
                    // Leo AI
                    self.navigate("https://search.brave.com/ai");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 127 && rel_y < 151 {
                    // Wallet
                    self.navigate("about:settings?category=web3");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 189 && rel_y < 213 {
                    // Passwords
                    self.navigate("about:settings?category=autofill");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 213 && rel_y < 237 {
                    // History
                    self.navigate("about:history");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 237 && rel_y < 261 {
                    // Bookmarks and lists
                    self.open_bookmark_folder = Some(self.bookmarks.items.len().saturating_sub(1));
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 261 && rel_y < 285 {
                    // Downloads
                    self.navigate("about:downloads");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 285 && rel_y < 309 {
                    // Extensions
                    self.navigate("about:settings?category=extensions");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 309 && rel_y < 333 {
                    // Delete browsing data
                    self.navigate("about:settings?category=privacy");
                    self.show_main_menu = false;
                    return true;
                } else if rel_y >= 443 && rel_y < 467 {
                    // More tools >
                    self.show_more_tools_submenu = !self.show_more_tools_submenu;
                    return true;
                } else if rel_y >= 498 && rel_y < 522 {
                    // Settings
                    self.navigate("about:settings");
                    self.show_main_menu = false;
                    self.show_more_tools_submenu = false;
                    return true;
                } else if rel_y >= 522 && rel_y < 546 {
                    // Exit
                    self.show_main_menu = false;
                    return true;
                }
                return true;
            } else {
                self.show_main_menu = false;
                self.show_more_tools_submenu = false;
            }
        }

        // 3. Bookmark Folder Dropdown Popover Click Handling (if open) - Image 2
        if let Some(folder_idx) = self.open_bookmark_folder {
            if folder_idx < self.bookmarks.items.len() {
                let mut fx = 12;
                for (i, bm) in self.bookmarks.items.iter().enumerate() {
                    if i == folder_idx {
                        break;
                    }
                    fx += (bm.title().len() * 8) as i32 + 28;
                }
                if folder_idx == self.bookmarks.items.len() - 1 {
                    fx = (w - 120).max(10);
                }

                let dd_w = 320;
                let dd_x = fx.min(w - dd_w - 8).max(8);
                let dd_y = TOTAL_CHROME_HEIGHT;
                let folder_item = &self.bookmarks.items[folder_idx];

                if let Some(children) = folder_item.children() {
                    let item_h = 30;
                    let dd_h = (children.len() as i32 * item_h) + 12;

                    if x >= dd_x && x < dd_x + dd_w && y >= dd_y && y < dd_y + dd_h {
                        let clicked_idx = ((y - dd_y - 6) / item_h) as usize;
                        if clicked_idx < children.len() {
                            let child = &children[clicked_idx];
                            let target_opt = child.url().map(|u| u.to_owned());
                            let folder_title = if child.is_folder() {
                                Some(child.title().to_owned())
                            } else {
                                None
                            };

                            self.open_bookmark_folder = None;

                            if let Some(target_url) = target_opt {
                                self.navigate(&target_url);
                                return true;
                            } else if let Some(title) = folder_title {
                                if title == "novaos" {
                                    self.navigate("https://github.com/firoze-hossain/novaos");
                                } else if title == "roze" {
                                    self.navigate("https://github.com/firoze-hossain/roze");
                                } else if title == "stratosdb" {
                                    self.navigate("https://github.com/firoze-hossain/stratosdb");
                                }
                                return true;
                            }
                        }
                        return true;
                    } else {
                        self.open_bookmark_folder = None;
                    }
                }
            }
        }

        // 4. If Shields Flyout is open, hit-test against it first
        if self.show_shields_flyout {
            let panel_w = 320;
            let panel_h = 290;
            let px = (w - panel_w - 14).max(10);
            let py = TOTAL_CHROME_HEIGHT + 2;

            if x >= px && x < px + panel_w && y >= py && y < py + panel_h {
                // Check if the toggle pill button was clicked
                let toggle_btn_w = 80;
                let toggle_btn_h = 24;
                let toggle_x = px + panel_w - toggle_btn_w - 14;
                let toggle_y = py + 12;

                if x >= toggle_x && x < toggle_x + toggle_btn_w && y >= toggle_y && y < toggle_y + toggle_btn_h {
                    let domain = Url::parse(&self.active_tab().url)
                        .map(|u| u.host)
                        .unwrap_or_default();
                    self.shields.toggle_shields_for_domain(&domain);
                }
                return true;
            } else {
                // Clicked outside shields flyout -> dismiss it
                self.show_shields_flyout = false;
            }
        }

        // 2. DevTools click test if open
        if self.devtools.is_open {
            let geo = self.layout_geometry(width, height);
            let (dt_panel_x, dt_panel_y, dt_panel_w, dt_panel_h) = if self.devtools.dock_side == DockSide::Undocked {
                // If clicked on undocked title bar
                if x >= geo.dt_x && x < geo.dt_x + geo.dt_w && y >= geo.dt_y && y < geo.dt_y + 26 {
                    if x >= geo.dt_x + geo.dt_w - 52 && x < geo.dt_x + geo.dt_w - 28 {
                        self.devtools.dock_side = DockSide::Bottom;
                        return true;
                    }
                    if x >= geo.dt_x + geo.dt_w - 26 && x < geo.dt_x + geo.dt_w - 4 {
                        self.devtools.is_open = false;
                        return true;
                    }
                    return true;
                }
                (geo.dt_x, geo.dt_y + 26, geo.dt_w, geo.dt_h - 26)
            } else {
                (geo.dt_x, geo.dt_y, geo.dt_w, geo.dt_h)
            };

            if x >= dt_panel_x && x < dt_panel_x + dt_panel_w && y >= dt_panel_y && y < dt_panel_y + dt_panel_h {
                let target = hit_test_devtools(x, y, dt_panel_x, dt_panel_y, dt_panel_w, dt_panel_h, &self.devtools);
                match target {
                    DevToolsClickTarget::SelectTab(tab) => {
                        self.devtools.active_tab = tab;
                        self.devtools.show_more_options = false;
                        return true;
                    }
                    DevToolsClickTarget::ToggleInspectElement => {
                        self.devtools.inspect_element_mode = !self.devtools.inspect_element_mode;
                        return true;
                    }
                    DevToolsClickTarget::ToggleResponsive => {
                        self.devtools.responsive_mode = !self.devtools.responsive_mode;
                        return true;
                    }
                    DevToolsClickTarget::ToggleMoreOptions => {
                        self.devtools.show_more_options = !self.devtools.show_more_options;
                        return true;
                    }
                    DevToolsClickTarget::CloseDevTools => {
                        self.devtools.is_open = false;
                        self.devtools.show_more_options = false;
                        return true;
                    }
                    DevToolsClickTarget::SetDockSide(dock) => {
                        self.devtools.dock_side = dock;
                        self.devtools.show_more_options = false;
                        return true;
                    }
                    DevToolsClickTarget::SetNetworkFilter(filter) => {
                        self.devtools.network_type_filter = filter;
                        return true;
                    }
                    DevToolsClickTarget::SetMemoryProfileType(idx) => {
                        self.devtools.memory_profiling_type = idx;
                        return true;
                    }
                    DevToolsClickTarget::SetAppSelectedItem(item) => {
                        self.devtools.app_selected_item = item;
                        return true;
                    }
                    DevToolsClickTarget::ToggleRecord => {
                        if self.devtools.active_tab == DevToolsTab::Network {
                            self.devtools.network_recording = !self.devtools.network_recording;
                        } else if self.devtools.active_tab == DevToolsTab::Performance {
                            self.devtools.perf_recording = !self.devtools.perf_recording;
                        }
                        return true;
                    }
                    DevToolsClickTarget::ClearData | DevToolsClickTarget::TakeSnapshot => {
                        return true;
                    }
                    DevToolsClickTarget::None => {
                        if self.devtools.show_more_options {
                            self.devtools.show_more_options = false;
                        }
                        return true;
                    }
                }
            }
        }

        // 3. Browser Chrome click targets (Tabs, Omnibox, Navigation, Bookmarks)
        let target = hit_test_chrome(x, y, width, &self.tab_mgr, &self.bookmarks);
        match target {
            ChromeClickTarget::TabSelect(idx) => {
                self.switch_to_tab(idx);
                true
            }
            ChromeClickTarget::TabClose(idx) => {
                self.close_tab_at(idx);
                true
            }
            ChromeClickTarget::NewTab => {
                self.new_tab("about:newtab");
                true
            }
            ChromeClickTarget::NavBack => {
                self.go_back();
                self.omnibox_focused = false;
                true
            }
            ChromeClickTarget::NavForward => {
                self.go_forward();
                self.omnibox_focused = false;
                true
            }
            ChromeClickTarget::NavReload => {
                let url = self.tab_mgr.active_tab().url.clone();
                self.navigate(&url);
                true
            }
            ChromeClickTarget::NavHome => {
                self.navigate("about:newtab");
                true
            }
            ChromeClickTarget::OmniboxFocus => {
                self.omnibox_focused = true;
                self.omnibox_select_all = true;
                self.omnibox_cursor = self.omnibox_text.chars().count();
                self.page_input_focused = false;
                self.refresh_current_page();
                true
            }
            ChromeClickTarget::ToggleShields => {
                self.show_shields_flyout = !self.show_shields_flyout;
                true
            }
            ChromeClickTarget::ToggleReader => {
                self.tab_mgr.active_tab_mut().toggle_reader_mode();
                self.cached_dom = None;
                self.cached_vp_pixels = None;
                true
            }
            ChromeClickTarget::ToggleDevTools => {
                self.devtools.is_open = !self.devtools.is_open;
                true
            }
            ChromeClickTarget::ToggleMainMenu => {
                self.show_main_menu = !self.show_main_menu;
                if !self.show_main_menu {
                    self.show_more_tools_submenu = false;
                }
                self.open_bookmark_folder = None;
                self.show_shields_flyout = false;
                true
            }
            ChromeClickTarget::BookmarkFolderClick(idx) => {
                self.open_bookmark_folder = if self.open_bookmark_folder == Some(idx) {
                    None
                } else {
                    Some(idx)
                };
                self.show_main_menu = false;
                self.show_more_tools_submenu = false;
                self.show_shields_flyout = false;
                true
            }
            ChromeClickTarget::BookmarkClick(url) => {
                self.navigate(&url);
                self.open_bookmark_folder = None;
                self.show_main_menu = false;
                self.show_more_tools_submenu = false;
                self.omnibox_focused = false;
                true
            }
            ChromeClickTarget::WindowMinimize => {
                self.pending_window_action = Some(WindowAction::Minimize);
                true
            }
            ChromeClickTarget::WindowMaximize => {
                self.pending_window_action = Some(WindowAction::ToggleMaximize);
                true
            }
            ChromeClickTarget::WindowClose => {
                self.pending_window_action = Some(WindowAction::Close);
                true
            }
            ChromeClickTarget::WindowDrag => {
                self.pending_window_action = Some(WindowAction::DragStart);
                true
            }
            ChromeClickTarget::None => {
                // Click was in viewport
                self.omnibox_focused = false;
                let active_url = self.active_tab().url.clone();

                // 0. Web Search Engine Results Page (Google / Brave / DuckDuckGo / Bing / Aero)
                if active_url.contains("google.com/search?")
                    || active_url.contains("search.brave.com/search?")
                    || active_url.contains("duckduckgo.com/?q=")
                    || active_url.contains("bing.com/search?")
                    || active_url.starts_with("about:search?")
                {
                    let vy = y - TOTAL_CHROME_HEIGHT + self.active_tab().scroll_y as i32;
                    let links: Vec<String> = {
                        let dom = self.cached_dom.get_or_insert_with(|| {
                            HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                        });
                        dom.get_elements_by_tag_name("a")
                            .into_iter()
                            .filter_map(|a| a.element_data()?.href().map(|s| s.to_owned()))
                            .collect()
                    };
                    // Cards start around vy = 92, each ~108px tall
                    if vy >= 80 && !links.is_empty() {
                        let card_idx = ((vy - 80) / 108) as usize;
                        if let Some(target_href) = links.get(card_idx).or_else(|| links.first()) {
                            let target = target_href.clone();
                            self.navigate(&target);
                            return true;
                        }
                    }
                    return false;
                }

                // Interactive Settings Page Navigation (Image 4)
                if active_url.starts_with("about:settings") || active_url.starts_with("brave://settings") {
                    let vy = y - TOTAL_CHROME_HEIGHT;
                    if x >= 20 && x <= 270 && vy >= 56 && vy <= 56 + (17 * 32) {
                        let cat_idx = ((vy - 56) / 32) as usize;
                        let categories = [
                            "get-started",
                            "appearance",
                            "content",
                            "shields",
                            "privacy",
                            "web3",
                            "leo",
                            "sync",
                            "search-engine",
                            "extensions",
                            "autofill",
                            "languages",
                            "downloads",
                            "accessibility",
                            "system",
                            "reset",
                            "about",
                        ];
                        if cat_idx < categories.len() {
                            let slug = categories[cat_idx];
                            self.navigate(&format!("about:settings?category={}", slug));
                            return true;
                        }
                    }
                }
                if active_url == "about:newtab" || active_url.is_empty() {
                    let box_x = (width as i32 - 640).max(0) / 2;
                    let search_x = box_x + (640 - 580) / 2;

                    // Click on Search Box -> focus & clear Omnibox
                    if x >= search_x && x < search_x + 580 && y >= 210 && y <= 270 {
                        self.omnibox_focused = true;
                        self.omnibox_text.clear();
                        return true;
                    }

                    // Click on Shortcuts Row
                    if y >= 275 && y <= 370 {
                        let step = 102; // 86px width + 16px margin
                        let row_start = box_x + (640 - (6 * step)) / 2;
                        if x >= row_start && x < row_start + step {
                            self.navigate("https://www.youtube.com");
                            return true;
                        } else if x >= row_start + step && x < row_start + 2 * step {
                            self.navigate("https://github.com");
                            return true;
                        } else if x >= row_start + 2 * step && x < row_start + 3 * step {
                            self.navigate("https://www.google.com");
                            return true;
                        } else if x >= row_start + 3 * step && x < row_start + 4 * step {
                            self.navigate("https://www.wikipedia.org");
                            return true;
                        } else if x >= row_start + 4 * step && x < row_start + 5 * step {
                            self.navigate("https://duckduckgo.com");
                            return true;
                        } else if x >= row_start + 5 * step && x < row_start + 6 * step {
                            self.navigate("https://www.reddit.com");
                            return true;
                        }
                    }
                }

                // Floating Vortex IDM Video Badge & Quality Dropdown (hidden during Fullscreen and docked above Up Next at scroll top)
                let geo = self.layout_geometry(width, height);
                let page_title = self.active_tab().title.clone();
                let show_floating_vortex = !(self.video_fullscreen && active_url.contains("watch?v="))
                    && (self.active_tab().scroll_y < 40.0 || self.vortex.dropdown_open);
                if show_floating_vortex && self.vortex.handle_click(x, y, &geo, &active_url, &page_title) {
                    return true;
                }

                // YouTube Interactive Navigation & Click Handling
                if active_url.contains("youtube.com") || active_url.contains("youtube") {
                    let vy = y - TOTAL_CHROME_HEIGHT;
                    let vx = x;
                    let sc_x = ((geo.vp_w as i32 - 540).max(400) / 2).min(240.max((geo.vp_w as i32 - 540) / 2));

                    // 1. YouTube Top Bar (vy: 0..52)
                    if vy >= 0 && vy <= 52 {
                        if vx >= 10 && vx <= sc_x.min(220) {
                            // Logo or hamburger -> Live Dynamic Home Feed
                            self.page_input_focused = false;
                            self.navigate("https://www.youtube.com?feed=true");
                            return true;
                        } else if vx > sc_x.min(220) && vx <= sc_x + 434 {
                            // In-page search textbox clicked!
                            self.omnibox_focused = false;
                            self.page_input_focused = true;
                            self.search_cursor_visible = true;
                            self.refresh_current_page();
                            return true;
                        } else if vx > sc_x + 434 && vx <= sc_x + 494 {
                            // Search button clicked!
                            self.page_input_focused = false;
                            let q = if self.page_search_query.trim().is_empty() {
                                "trending"
                            } else {
                                self.page_search_query.trim()
                            };
                            let q_owned = q.to_owned();
                            self.record_yt_search(&q_owned);
                            let url = format!("https://www.youtube.com/results?search_query={}", q_owned.replace(' ', "+"));
                            self.navigate(&url);
                            return true;
                        } else if vx > sc_x + 494 && vx <= sc_x + 548 {
                            // Mic button clicked!
                            self.page_input_focused = false;
                            self.navigate("https://www.youtube.com/results?search_query=music");
                            return true;
                        } else if vx >= (geo.vp_w as i32 - 140).max(800) {
                            // Sign in pill
                            return true;
                        }
                    }

                    // 2. Left Sidebar (vx: 0..200, vy: 53..600 on non-Watch pages)
                    let is_watch_url = active_url.contains("watch?v=") || active_url.contains("/watch");
                    if !is_watch_url && vx >= 0 && vx <= 200 && vy >= 53 {
                        self.page_input_focused = false;
                        if let Some(HitAction::Link(href)) = self
                            .cached_display_list
                            .as_ref()
                            .and_then(|dl| dl.hit_test_action(x as f32, vy as f32 + self.active_tab().scroll_y))
                            .cloned()
                        {
                            self.navigate(&href);
                            return true;
                        }
                        if vy >= 53 && vy <= 95 {
                            self.navigate("https://www.youtube.com?feed=true");
                            return true;
                        } else if vy > 95 && vy <= 135 {
                            self.navigate("https://www.youtube.com/results?search_query=shorts");
                            return true;
                        } else if vy > 135 && vy <= 175 {
                            self.navigate("https://www.youtube.com/results?search_query=subscriptions");
                            return true;
                        } else if vy > 175 && vy <= 265 {
                            self.navigate("https://www.youtube.com?clean=true");
                            return true;
                        } else if vy > 290 && vy <= 335 {
                            self.navigate("https://www.youtube.com/results?search_query=music");
                            return true;
                        } else if vy > 335 && vy <= 375 {
                            self.navigate("https://www.youtube.com/results?search_query=gaming");
                            return true;
                        } else if vy > 375 && vy <= 415 {
                            self.navigate("https://www.youtube.com/results?search_query=news");
                            return true;
                        } else if vy > 415 && vy <= 460 {
                            self.navigate("https://www.youtube.com/results?search_query=podcasts");
                            return true;
                        }
                    }

                    // 3. Main Content Views
                    // 3A. Watch Page: watch?v=...
                    if is_watch_url {
                        let scroll_i = self.active_tab().scroll_y as i32;
                        let vp_w = geo.vp_w as i32;
                        let vp_h = geo.vp_h as i32;
                        let (px, stage_y, pw, stage_h) = if self.video_fullscreen {
                            (0, 0, vp_w, (vp_h - 52).max(160))
                        } else {
                            (24, 69 - scroll_i, (vp_w - 410).max(320), 410)
                        };
                        let ctrl_y = stage_y + stage_h + 6;
                        let ctrl_h = 44;

                        // Quality popup selector hit-test (seeks smoothly to current playback_sec on quality switch)
                        if self.quality_menu_open {
                            let q_count = self.available_qualities.len().clamp(1, 6) as i32;
                            let qm_w = 152;
                            let qm_h = 26 + q_count * 26 + 8;
                            let qm_x = (px + pw - qm_w - 92).max(px + 12);
                            let qm_y = (ctrl_y - qm_h - 6).max(8);
                            if vx >= qm_x && vx <= qm_x + qm_w && vy >= qm_y && vy <= qm_y + qm_h {
                                let row = vy - (qm_y + 26);
                                if row >= 0 {
                                    let idx = (row / 26) as usize;
                                    if let Some(q) = self.available_qualities.get(idx).cloned() {
                                        self.video_quality = q;
                                        self.quality_menu_open = false;
                                        let resume_sec = self.playback_sec;
                                        self.refresh_current_page();
                                        #[cfg(feature = "std")]
                                        self.start_live_video_stream_at(&active_url, resume_sec);
                                        return true;
                                    }
                                }
                                return true;
                            }
                            self.quality_menu_open = false;
                            return true;
                        }

                        // Fullscreen interactive controls & timeline (zero pipeline restart when toggling or adjusting volume!)
                        if self.video_fullscreen {
                            if vy >= stage_y && vy < stage_y + stage_h {
                                self.video_playing = !self.video_playing;
                                self.sync_live_playback_controls();
                                return true;
                            }
                            if vy >= stage_y + stage_h - 4 && vy <= stage_y + stage_h + 8 {
                                let ratio = ((vx - px) as f32 / pw.max(1) as f32).clamp(0.0, 1.0);
                                let seek_sec = (ratio * self.playback_total_sec.max(1) as f32) as u32;
                                self.playback_sec = seek_sec;
                                self.refresh_current_page();
                                #[cfg(feature = "std")]
                                self.start_live_video_stream_at(&active_url, seek_sec);
                                return true;
                            }
                            if vy >= stage_y + stage_h + 8 && vy <= vp_h {
                                if vx < px + 82 {
                                    self.video_playing = !self.video_playing;
                                    self.sync_live_playback_controls();
                                } else if vx < px + 112 {
                                    self.playback_sec = 0;
                                    #[cfg(feature = "std")]
                                    self.start_live_video_stream_at(&active_url, 0);
                                } else if vx < px + 142 {
                                    let next_url = self.cached_display_list.as_ref().and_then(|dl| {
                                        dl.hit_regions.iter().find_map(|hr| match &hr.action {
                                            aero_engine::render::HitAction::Link(u) if u.contains("watch?v=") => Some(u.clone()),
                                            _ => None,
                                        })
                                    });
                                    if let Some(nu) = next_url {
                                        self.navigate(&nu);
                                    }
                                } else if vx < px + 204 {
                                    self.video_muted = !self.video_muted;
                                    self.sync_live_playback_controls();
                                } else if vx < px + 230 {
                                    self.adjust_volume(-10);
                                } else if vx < px + 292 {
                                    let pct = (((vx - (px + 232)) * 100) / 56).clamp(0, 100) as u8;
                                    self.set_volume_pct(pct);
                                } else if vx < px + 320 {
                                    self.adjust_volume(10);
                                } else if vx >= px + pw - 120 {
                                    self.video_fullscreen = false;
                                    self.quality_menu_open = false;
                                    self.save_active_media_session();
                                    self.refresh_current_page();
                                } else if vx >= px + pw - 230 {
                                    self.quality_menu_open = !self.quality_menu_open;
                                }
                                return true;
                            }
                            return true;
                        }

                        // Normal Watch Page: Stage, Timeline, Control Bar, Actions, Description, Up Next
                        if vx >= px && vx <= px + pw {
                            // 1) Timeline scrubber bar (seeks live pipeline smoothly to clicked timestamp)
                            if vy >= stage_y + stage_h - 3 && vy <= stage_y + stage_h + 8 {
                                let ratio = ((vx - px) as f32 / pw.max(1) as f32).clamp(0.0, 1.0);
                                let seek_sec = (ratio * self.playback_total_sec.max(1) as f32) as u32;
                                self.playback_sec = seek_sec;
                                self.refresh_current_page();
                                #[cfg(feature = "std")]
                                self.start_live_video_stream_at(&active_url, seek_sec);
                                return true;
                            }
                            // 2) Cinema Video Stage click -> instant Play/Pause
                            if vy >= stage_y && vy < stage_y + stage_h - 3 {
                                self.video_playing = !self.video_playing;
                                self.sync_live_playback_controls();
                                self.refresh_current_page();
                                return true;
                            }
                            // 3) Control bar (Play, Prev, Next, Mute, Volume -/Track/+, Quality, Fullscreen)
                            if vy > stage_y + stage_h + 8 && vy <= ctrl_y + ctrl_h {
                                if vx < px + 76 {
                                    self.video_playing = !self.video_playing;
                                    self.sync_live_playback_controls();
                                    self.refresh_current_page();
                                } else if vx < px + 102 {
                                    self.playback_sec = 0;
                                    self.refresh_current_page();
                                    #[cfg(feature = "std")]
                                    self.start_live_video_stream_at(&active_url, 0);
                                } else if vx < px + 128 {
                                    let dom = self.cached_dom.get_or_insert_with(|| {
                                        HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                                    });
                                    if let Some(next_href) = dom.get_elements_by_tag_name("a").into_iter().filter_map(|a| a.element_data()?.href().map(|s| s.to_owned())).find(|h| h.contains("watch?v=")) {
                                        self.navigate(&next_href);
                                    }
                                } else if vx < px + 158 {
                                    self.video_muted = !self.video_muted;
                                    self.sync_live_playback_controls();
                                    self.refresh_current_page();
                                } else if vx < px + 182 {
                                    self.adjust_volume(-10);
                                } else if vx < px + 240 {
                                    let pct = (((vx - (px + 182)) * 100) / 56).clamp(0, 100) as u8;
                                    self.set_volume_pct(pct);
                                } else if vx < px + 266 {
                                    self.adjust_volume(10);
                                } else if vx >= px + pw - 108 {
                                    // Enter Fullscreen without restarting audio/video!
                                    self.video_fullscreen = true;
                                    self.quality_menu_open = false;
                                    self.save_active_media_session();
                                } else if vx >= px + pw - 210 {
                                    self.quality_menu_open = !self.quality_menu_open;
                                }
                                return true;
                            }
                            // 4) Channel & Action pills row below title
                            if vy >= ctrl_y + ctrl_h + 36 && vy <= ctrl_y + ctrl_h + 112 {
                                if vx >= px + 170 && vx <= px + 340 {
                                    self.is_subscribed = !self.is_subscribed;
                                    self.refresh_current_page();
                                    return true;
                                } else if vx >= px + pw - 290 && vx < px + pw - 195 {
                                    self.likes = self.likes.saturating_add(1);
                                    self.refresh_current_page();
                                    return true;
                                } else if vx >= px + pw - 195 && vx < px + pw - 110 {
                                    self.clipboard_text = active_url.clone();
                                    return true;
                                } else if vx >= px + pw - 110 {
                                    self.vortex.dropdown_open = !self.vortex.dropdown_open;
                                    if self.vortex.dropdown_open {
                                        self.vortex.request_preview(&active_url);
                                    }
                                    return true;
                                }
                            }
                            // 5) Expand / Collapse Video Description box
                            if vy >= ctrl_y + ctrl_h + 114 {
                                self.desc_expanded = !self.desc_expanded;
                                self.refresh_current_page();
                                return true;
                            }
                        } else if vx > px + pw + 12 && vy >= 80 {
                            // Up Next related column (prefer exact DisplayList HitAction, fallback by row index)
                            if let Some(aero_engine::render::HitAction::Link(href)) = self
                                .cached_display_list
                                .as_ref()
                                .and_then(|dl| dl.hit_test_action(x as f32, vy as f32 + self.active_tab().scroll_y))
                                .cloned()
                            {
                                self.navigate(&href);
                                return true;
                            }
                            let links: Vec<String> = {
                                let dom = self.cached_dom.get_or_insert_with(|| {
                                    HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                                });
                                dom.get_elements_by_tag_name("a")
                                    .into_iter()
                                    .filter_map(|a| a.element_data()?.href().map(|s| s.to_owned()))
                                    .filter(|h| h.contains("watch?v="))
                                    .collect()
                            };
                            let rel_idx = ((vy + scroll_i - 108).max(0) / 98) as usize;
                            if let Some(target_url) = links.get(rel_idx) {
                                let target = target_url.clone();
                                self.navigate(&target);
                                return true;
                            }
                        }
                        return false;
                    }

                    // 3B. Search Results Page: search_query=... or ?q=...
                    if active_url.contains("search_query=") || active_url.contains("?q=") {
                        if vx >= 200 && vy >= 55 {
                            let links: Vec<String> = {
                                let dom = self.cached_dom.get_or_insert_with(|| {
                                    HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                                });
                                dom.get_elements_by_tag_name("a")
                                    .into_iter()
                                    .filter_map(|a| a.element_data()?.href().map(|s| s.to_owned()))
                                    .filter(|h| h.contains("watch?v="))
                                    .collect()
                            };
                            let card_idx = ((vy - 55) / 204) as usize;
                            if let Some(target_url) = links.get(card_idx).or_else(|| links.first()) {
                                let target = target_url.clone();
                                self.navigate(&target);
                                return true;
                            }
                        }
                        return false;
                    }

                    // 3C. Dynamic Home Feed: default root youtube.com, feed=true, or category=...
                    if !active_url.contains("clean=true")
                        && !active_url.contains("sugg=true")
                        && vx >= 200
                        && vy >= 53
                    {
                        if let Some(HitAction::Link(href)) = self
                            .cached_display_list
                            .as_ref()
                            .and_then(|dl| dl.hit_test_action(x as f32, vy as f32 + self.active_tab().scroll_y))
                            .cloned()
                        {
                            self.navigate(&href);
                            return true;
                        }
                        let links: Vec<String> = {
                            let dom = self.cached_dom.get_or_insert_with(|| {
                                HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                            });
                            dom.get_elements_by_tag_name("a")
                                .into_iter()
                                .filter_map(|a| a.element_data()?.href().map(|s| s.to_owned()))
                                .filter(|h| h.contains("watch?v="))
                                .collect()
                        };
                        if !links.is_empty() && vy >= 105 {
                            let col = ((vx - 210).max(0) / 270) as usize;
                            let row = ((vy - 105).max(0) / 280) as usize;
                            let card_idx = (row * 3 + col.min(2)).min(links.len().saturating_sub(1));
                            let target = links[card_idx].clone();
                            self.navigate(&target);
                            return true;
                        }
                        return false;
                    }

                    // 3D. Clean Landing Page & Interactive Search History Dropdown
                    if vx >= 200 {
                        // Interactive Search Dropdown when focused (History + Remove + Clear All + Live Predictions)
                        if self.page_input_focused && vx >= 240 && vx <= 760 && vy >= 56 && vy <= 260 {
                            let items = Tab::youtube_dropdown_items(&self.page_search_query, &self.yt_search_history);
                            let rel_y = vy - 60;
                            let row_idx = (rel_y / 32) as usize;
                            if row_idx < items.len() {
                                let (is_history, ref text) = items[row_idx];
                                // Clicking 'x' on the right removes this specific search from history
                                if is_history && vx >= 690 {
                                    let target = text.clone();
                                    self.yt_search_history.retain(|h| h != &target);
                                    self.refresh_current_page();
                                    return true;
                                }
                                let q = text.clone();
                                self.page_search_query = q.clone();
                                self.record_yt_search(&q);
                                self.page_input_focused = false;
                                self.navigate(&format!("https://www.youtube.com/results?search_query={}", q.replace(' ', "+")));
                                return true;
                            } else {
                                // Footer row: "Clear all history"
                                self.yt_search_history.clear();
                                self.refresh_current_page();
                                return true;
                            }
                        }

                        // Welcome card / center search pill (Image 1)
                        if vy >= 140 && vy <= 240 && vx >= 260 && vx <= 780 {
                            self.omnibox_focused = false;
                            self.page_input_focused = true;
                            self.search_cursor_visible = true;
                            self.refresh_current_page();
                            return true;
                        }

                        // Quick Pills
                        if vy >= 240 && vy <= 350 {
                            self.page_input_focused = false;
                            if vx >= 230 && vx <= 410 {
                                self.navigate("https://www.youtube.com/results?search_query=naki+in+bangla");
                                return true;
                            } else if vx > 410 && vx <= 620 {
                                self.navigate("https://www.youtube.com?feed=true");
                                return true;
                            } else if vx > 620 && vx <= 770 {
                                self.navigate("https://www.youtube.com/results?search_query=music");
                                return true;
                            } else if vx > 770 {
                                self.navigate("https://www.youtube.com/results?search_query=rust+programming");
                                return true;
                            }
                        }
                    }

                    // Clicked elsewhere on the page -> unfocus in-page input
                    if self.page_input_focused {
                        self.page_input_focused = false;
                        self.refresh_current_page();
                        return true;
                    }
                }

                // Generic interactive hit-testing for ALL websites (<a href>, <button>, <input>)
                let vy = y - TOTAL_CHROME_HEIGHT;
                if vy >= 0 {
                    let scroll_y = self.active_tab().scroll_y;
                    let target_link = self
                        .cached_display_list
                        .as_ref()
                        .and_then(|dl| dl.hit_test_action(x as f32, vy as f32 + scroll_y))
                        .cloned();
                    if let Some(HitAction::Link(href)) = target_link {
                        let resolved = Url::parse(&active_url)
                            .and_then(|base| base.resolve(&href))
                            .map(|u| u.display_string())
                            .unwrap_or(href);
                        self.navigate(&resolved);
                        return true;
                    }
                }
                false
            }
        }
    }

    /// Handles keyboard input (legacy compatibility wrapper).
    pub fn handle_key(&mut self, key_code: u8, ch: char) -> bool {
        self.handle_key_with_mods(key_code, ch, false)
    }

    /// Pastes text into the active input (Omnibox or in-page search).
    pub fn paste_text(&mut self, text: &str) -> bool {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return false;
        }
        if self.omnibox_focused {
            if self.omnibox_select_all {
                self.omnibox_text.clear();
                self.omnibox_cursor = 0;
                self.omnibox_select_all = false;
            }
            let byte_idx = char_to_byte_idx(&self.omnibox_text, self.omnibox_cursor);
            self.omnibox_text.insert_str(byte_idx, &clean);
            self.omnibox_cursor += clean.chars().count();
            return true;
        }
        if self.page_input_focused {
            self.page_search_query.push_str(&clean);
            self.refresh_current_page();
            return true;
        }
        false
    }

    /// Copies text from the active input (Omnibox or in-page search).
    pub fn copy_text(&mut self) -> Option<String> {
        if self.omnibox_focused {
            self.clipboard_text = self.omnibox_text.clone();
            return Some(self.clipboard_text.clone());
        }
        if self.page_input_focused {
            self.clipboard_text = self.page_search_query.clone();
            return Some(self.clipboard_text.clone());
        }
        None
    }

    /// Handles keyboard input with modifier keys (`ctrl`).
    /// Key codes: 8/127=Backspace, 10/13=Enter, 27=Esc, 35=End, 36=Home, 37=Left, 38=Up, 39=Right, 40=Down, 46=Delete.
    pub fn handle_key_with_mods(&mut self, key_code: u8, ch: char, ctrl: bool) -> bool {
        if ctrl {
            let lower = ch.to_ascii_lowercase();
            match lower {
                'l' => {
                    self.omnibox_focused = true;
                    self.page_input_focused = false;
                    self.omnibox_select_all = true;
                    self.omnibox_cursor = self.omnibox_text.chars().count();
                    return true;
                }
                't' => {
                    self.new_tab("about:newtab");
                    return true;
                }
                'w' => {
                    let active = self.tab_mgr.active_index;
                    self.close_tab_at(active);
                    return true;
                }
                'a' => {
                    if self.omnibox_focused {
                        self.omnibox_select_all = true;
                        self.omnibox_cursor = self.omnibox_text.chars().count();
                        return true;
                    }
                }
                'c' => {
                    return self.copy_text().is_some();
                }
                'x' => {
                    if self.omnibox_focused {
                        self.clipboard_text = self.omnibox_text.clone();
                        self.omnibox_text.clear();
                        self.omnibox_cursor = 0;
                        self.omnibox_select_all = false;
                        return true;
                    }
                }
                'v' => {
                    let clip = self.clipboard_text.clone();
                    return self.paste_text(&clip);
                }
                _ => {}
            }
        }

        if self.page_input_focused {
            match key_code {
                13 | 10 => {
                    self.page_input_focused = false;
                    let q = if self.page_search_query.trim().is_empty() {
                        "rust programming".to_owned()
                    } else {
                        self.page_search_query.trim().to_owned()
                    };
                    self.record_yt_search(&q);
                    let url = format!("https://www.youtube.com/results?search_query={}", q.replace(' ', "+"));
                    self.navigate(&url);
                    true
                }
                8 | 127 => {
                    self.page_search_query.pop();
                    self.refresh_current_page();
                    true
                }
                27 => {
                    self.page_input_focused = false;
                    self.refresh_current_page();
                    true
                }
                _ => {
                    if !ch.is_control() && ch != '\0' {
                        self.page_search_query.push(ch);
                        self.refresh_current_page();
                        true
                    } else {
                        false
                    }
                }
            }
        } else if self.omnibox_focused {
            match key_code {
                13 | 10 => {
                    self.omnibox_focused = false;
                    self.omnibox_select_all = false;
                    let input = self.omnibox_text.trim().to_owned();
                    if !input.is_empty() {
                        let final_url = if input.starts_with("about:")
                            || input.starts_with("http://")
                            || input.starts_with("https://")
                            || input.starts_with("file://")
                            || input.starts_with("data:")
                        {
                            input
                        } else if input.contains('.') && !input.contains(' ') {
                            format!("https://{}", input)
                        } else {
                            self.search_engine.search_url(&input)
                        };
                        self.navigate(&final_url);
                    }
                    true
                }
                8 | 127 => {
                    if self.omnibox_select_all {
                        self.omnibox_text.clear();
                        self.omnibox_cursor = 0;
                        self.omnibox_select_all = false;
                    } else if self.omnibox_cursor > 0 {
                        let prev = self.omnibox_cursor - 1;
                        let start = char_to_byte_idx(&self.omnibox_text, prev);
                        let end = char_to_byte_idx(&self.omnibox_text, self.omnibox_cursor);
                        self.omnibox_text.replace_range(start..end, "");
                        self.omnibox_cursor = prev;
                    }
                    true
                }
                46 if ch == '\0' => {
                    // Delete forward
                    if self.omnibox_select_all {
                        self.omnibox_text.clear();
                        self.omnibox_cursor = 0;
                        self.omnibox_select_all = false;
                    } else {
                        let len = self.omnibox_text.chars().count();
                        if self.omnibox_cursor < len {
                            let start = char_to_byte_idx(&self.omnibox_text, self.omnibox_cursor);
                            let end = char_to_byte_idx(&self.omnibox_text, self.omnibox_cursor + 1);
                            self.omnibox_text.replace_range(start..end, "");
                        }
                    }
                    true
                }
                37 if ch == '\0' => {
                    // Left arrow
                    self.omnibox_select_all = false;
                    if self.omnibox_cursor > 0 {
                        self.omnibox_cursor -= 1;
                    }
                    true
                }
                39 if ch == '\0' => {
                    // Right arrow
                    self.omnibox_select_all = false;
                    let len = self.omnibox_text.chars().count();
                    if self.omnibox_cursor < len {
                        self.omnibox_cursor += 1;
                    }
                    true
                }
                36 if ch == '\0' => {
                    // Home
                    self.omnibox_select_all = false;
                    self.omnibox_cursor = 0;
                    true
                }
                35 if ch == '\0' => {
                    // End
                    self.omnibox_select_all = false;
                    self.omnibox_cursor = self.omnibox_text.chars().count();
                    true
                }
                27 => {
                    self.omnibox_focused = false;
                    self.omnibox_select_all = false;
                    self.omnibox_text = self.tab_mgr.active_tab().url.clone();
                    self.omnibox_cursor = self.omnibox_text.chars().count();
                    true
                }
                _ => {
                    if !ch.is_control() && ch != '\0' {
                        if self.omnibox_select_all {
                            self.omnibox_text.clear();
                            self.omnibox_cursor = 0;
                            self.omnibox_select_all = false;
                        }
                        let byte_idx = char_to_byte_idx(&self.omnibox_text, self.omnibox_cursor);
                        self.omnibox_text.insert(byte_idx, ch);
                        self.omnibox_cursor += 1;
                        true
                    } else {
                        false
                    }
                }
            }
        } else {
            let is_watch = self.active_tab().url.contains("watch?v=") || self.active_tab().url.contains("/watch");
            // Escape dismisses any open menu, submenu, dropdown, shields flyout, quality menu, or fullscreen video
            if key_code == 27 {
                if self.quality_menu_open {
                    self.quality_menu_open = false;
                    return true;
                }
                if self.video_fullscreen {
                    self.video_fullscreen = false;
                    self.refresh_current_page();
                    return true;
                }
                if self.show_more_tools_submenu {
                    self.show_more_tools_submenu = false;
                    return true;
                }
                if self.show_main_menu {
                    self.show_main_menu = false;
                    return true;
                }
                if self.open_bookmark_folder.is_some() {
                    self.open_bookmark_folder = None;
                    return true;
                }
                if self.show_shields_flyout {
                    self.show_shields_flyout = false;
                    return true;
                }
            }

            if is_watch {
                if ch == 'f' || ch == 'F' {
                    self.video_fullscreen = !self.video_fullscreen;
                    self.quality_menu_open = false;
                    let u = self.active_tab().url.clone();
                    self.refresh_current_page();
                    #[cfg(feature = "std")]
                    self.start_live_video_stream(&u);
                    return true;
                }
                if ch == 'm' || ch == 'M' {
                    self.video_muted = !self.video_muted;
                    self.sync_live_playback_controls();
                    self.refresh_current_page();
                    return true;
                }
                if ch == '+' || ch == '=' {
                    self.adjust_volume(10);
                    return true;
                }
                if ch == '-' || ch == '_' {
                    self.adjust_volume(-10);
                    return true;
                }
                if key_code == b' ' {
                    self.video_playing = !self.video_playing;
                    self.sync_live_playback_controls();
                    self.refresh_current_page();
                    return true;
                }
            }

            // Viewport scrolling hotkeys
            match key_code {
                38 | b'k' => {
                    // Up arrow
                    self.handle_scroll(-40.0)
                }
                40 | b'j' => {
                    // Down arrow
                    self.handle_scroll(40.0)
                }
                33 => {
                    // Page Up
                    self.handle_scroll(-200.0)
                }
                34 | b' ' => {
                    // Page Down or Space
                    self.handle_scroll(200.0)
                }
                _ => false,
            }
        }
    }

    /// Handles scroll wheel or key navigation.
    pub fn handle_scroll(&mut self, delta_y: f32) -> bool {
        let max_scroll = self.tab_mgr.active_tab().max_scroll;
        let tab = self.tab_mgr.active_tab_mut();
        let new_scroll = (tab.scroll_y + delta_y).clamp(0.0, max_scroll);
        if (new_scroll - tab.scroll_y).abs() > 0.01 {
            tab.scroll_y = new_scroll;
            true
        } else {
            false
        }
    }

    /// Renders the complete browser interface (Chrome, Page Viewport, DevTools, Shields Flyout)
    /// into a 32-bit XRGB frame buffer surface.
    pub fn render(&mut self, surface: &mut [u32], width: usize, height: usize) {
        if width == 0 || height == 0 || surface.len() < width * height {
            return;
        }

        // 1. Render Chrome Banner (Tabs, Nav Bar, Omnibox, Bookmarks)
        crate::chrome::render_chrome_full(
            surface,
            width,
            height,
            &self.tab_mgr,
            &self.bookmarks,
            self.show_shields_flyout,
            self.show_main_menu,
            self.open_bookmark_folder,
            self.shields.stats.trackers_blocked,
            &self.omnibox_text,
            self.omnibox_focused,
            self.omnibox_cursor,
            self.omnibox_select_all,
            self.is_maximized,
            self.hovered_chrome_target.clone(),
        );

        // 2. Compute Viewport and DevTools layout geometry based on DockSide
        let geo = self.layout_geometry(width, height);

        if geo.vp_h > 0 && geo.vp_w > 0 {
            if geo.vp_x == 0 && geo.vp_w == width {
                // Viewport spans full width (Bottom dock, Undocked, or DevTools closed)
                let vp_offset = geo.vp_y * width;
                let vp_len = geo.vp_h * width;
                if surface.len() >= vp_offset + vp_len {
                    let vp_slice = &mut surface[vp_offset..vp_offset + vp_len];
                    let (cur_url, cur_html_len, cur_scroll_y, cur_reader) = {
                        let active_tab = self.tab_mgr.active_tab();
                        (
                            active_tab.url.clone(),
                            active_tab.html_source.len(),
                            active_tab.scroll_y,
                            active_tab.reader_mode,
                        )
                    };
                    let scroll_i = cur_scroll_y as i32;
                    let cache_hit = match self.cached_vp_pixels {
                        Some((cw, ch, cs, ref cu, clen, creader, ref buf, _)) => {
                            cw == width
                                && ch == geo.vp_h
                                && cs == scroll_i
                                && cu == &cur_url
                                && clen == cur_html_len
                                && creader == cur_reader
                                && buf.len() == vp_len
                        }
                        None => false,
                    };
                    let content_height = if cache_hit {
                        let (_, _, _, _, _, _, ref buf, ch) = *self.cached_vp_pixels.as_ref().unwrap();
                        vp_slice.copy_from_slice(buf);
                        ch
                    } else {
                        let active_tab = self.tab_mgr.active_tab();
                        #[cfg(feature = "std")]
                        let (ch, dl) = render_html_to_surface_with_images(
                            &active_tab.html_source,
                            vp_slice,
                            width,
                            geo.vp_h,
                            active_tab.scroll_y,
                            Some(&|src: &str| Tab::resolve_cached_image(src)),
                        );
                        #[cfg(not(feature = "std"))]
                        let (ch, dl) = render_html_to_surface(
                            &active_tab.html_source,
                            vp_slice,
                            width,
                            geo.vp_h,
                            active_tab.scroll_y,
                        );
                        self.cached_display_list = Some(dl);
                        self.cached_vp_pixels = Some((
                            width,
                            geo.vp_h,
                            scroll_i,
                            cur_url.clone(),
                            cur_html_len,
                            cur_reader,
                            vp_slice.to_vec(),
                            ch,
                        ));
                        ch
                    };
                    let is_watch = cur_url.contains("watch?v=");
                    self.tab_mgr.active_tab_mut().max_scroll = (content_height - geo.vp_h as f32).max(0.0);

                    // Composite live decoded video stream frames + smooth interactive player HUD
                    if is_watch {
                        self.paint_watch_video_overlays(
                            vp_slice,
                            width,
                            geo.vp_h,
                            cur_scroll_y as i32,
                        );
                    }
                }
            } else {
                // Viewport has custom width/offset (Right or Left dock)
                let mut vp_buffer = Vec::new();
                vp_buffer.resize(geo.vp_w * geo.vp_h, 0u32);
                let active_tab = self.tab_mgr.active_tab();
                #[cfg(feature = "std")]
                let (content_height, dl) = render_html_to_surface_with_images(
                    &active_tab.html_source,
                    &mut vp_buffer,
                    geo.vp_w,
                    geo.vp_h,
                    active_tab.scroll_y,
                    Some(&|src: &str| Tab::resolve_cached_image(src)),
                );
                #[cfg(not(feature = "std"))]
                let (content_height, dl) = render_html_to_surface(
                    &active_tab.html_source,
                    &mut vp_buffer,
                    geo.vp_w,
                    geo.vp_h,
                    active_tab.scroll_y,
                );
                self.cached_display_list = Some(dl);
                let scroll_y_val = active_tab.scroll_y;
                let cur_u = active_tab.url.clone();
                self.tab_mgr.active_tab_mut().max_scroll = (content_height - geo.vp_h as f32).max(0.0);
                if cur_u.contains("watch?v=") || cur_u.contains("/watch") {
                    self.paint_watch_video_overlays(&mut vp_buffer, geo.vp_w, geo.vp_h, scroll_y_val as i32);
                }

                // Blit row-by-row into surface
                for row in 0..geo.vp_h {
                    let src_start = row * geo.vp_w;
                    let dst_start = (geo.vp_y + row) * width + geo.vp_x;
                    if dst_start + geo.vp_w <= surface.len() {
                        surface[dst_start..dst_start + geo.vp_w].copy_from_slice(&vp_buffer[src_start..src_start + geo.vp_w]);
                    }
                }
            }
        }

        // 3. Render DevTools according to DockSide
        if self.devtools.is_open && geo.dt_w > 0 && geo.dt_h > 0 {
            match self.devtools.dock_side {
                DockSide::Bottom => {
                    // Splitter bar
                    let split_y = geo.dt_y - 3;
                    let is_resizing = self.devtools.is_dragging && self.devtools.drag_mode == DevToolsDragMode::ResizeBottom;
                    let split_col = if is_resizing { Color::rgb(56, 189, 248) } else { Color::rgb(45, 55, 75) };
                    fill_rect(surface, width, height, 0, split_y, width as i32, 3, split_col);
                    // Center grip handle
                    let grip_x = (width as i32 / 2) - 20;
                    fill_rect(surface, width, height, grip_x, split_y + 1, 40, 1, Color::rgb(148, 163, 184));

                    let dom = self.cached_dom.get_or_insert_with(|| {
                        HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                    });
                    render_devtools_panel(surface, width, height, 0, geo.dt_y, width as i32, geo.dt_h, &self.devtools, dom);
                }
                DockSide::Right => {
                    // Splitter bar
                    let split_x = geo.dt_x - 3;
                    let is_resizing = self.devtools.is_dragging && self.devtools.drag_mode == DevToolsDragMode::ResizeRight;
                    let split_col = if is_resizing { Color::rgb(56, 189, 248) } else { Color::rgb(45, 55, 75) };
                    fill_rect(surface, width, height, split_x, geo.dt_y, 3, geo.dt_h, split_col);
                    // Center grip handle
                    let grip_y = geo.dt_y + (geo.dt_h / 2) - 20;
                    fill_rect(surface, width, height, split_x + 1, grip_y, 1, 40, Color::rgb(148, 163, 184));

                    let dom = self.cached_dom.get_or_insert_with(|| {
                        HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                    });
                    render_devtools_panel(surface, width, height, geo.dt_x, geo.dt_y, geo.dt_w, geo.dt_h, &self.devtools, dom);
                }
                DockSide::Left => {
                    // Splitter bar
                    let split_x = geo.dt_w;
                    let is_resizing = self.devtools.is_dragging && self.devtools.drag_mode == DevToolsDragMode::ResizeLeft;
                    let split_col = if is_resizing { Color::rgb(56, 189, 248) } else { Color::rgb(45, 55, 75) };
                    fill_rect(surface, width, height, split_x, geo.dt_y, 3, geo.dt_h, split_col);
                    // Center grip handle
                    let grip_y = geo.dt_y + (geo.dt_h / 2) - 20;
                    fill_rect(surface, width, height, split_x + 1, grip_y, 1, 40, Color::rgb(148, 163, 184));

                    let dom = self.cached_dom.get_or_insert_with(|| {
                        HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                    });
                    render_devtools_panel(surface, width, height, 0, geo.dt_y, geo.dt_w, geo.dt_h, &self.devtools, dom);
                }
                DockSide::Undocked => {
                    // Window Drop Shadow
                    fill_rect(surface, width, height, geo.dt_x + 4, geo.dt_y + 4, geo.dt_w, geo.dt_h, Color::rgb(0, 0, 0));
                    // Outer Frame
                    fill_rounded_rect(surface, width, height, geo.dt_x, geo.dt_y, geo.dt_w, geo.dt_h, 6, Color::rgb(15, 23, 42));
                    draw_border(surface, width, height, geo.dt_x, geo.dt_y, geo.dt_w, geo.dt_h, 1, 6, Color::rgb(56, 189, 248));

                    // Window Title Bar (height: 26px)
                    fill_rect(surface, width, height, geo.dt_x, geo.dt_y, geo.dt_w, 26, Color::rgb(30, 41, 59));
                    fill_rect(surface, width, height, geo.dt_x, geo.dt_y + 25, geo.dt_w, 1, Color::rgb(51, 65, 85));
                    aero_engine::font::render_text(surface, width, height, geo.dt_x + 10, geo.dt_y + 6, "Developer Tools - Aero Browser", Color::WHITE, 12.0, true);

                    // Re-dock to bottom button [⬓]
                    aero_engine::font::render_text(surface, width, height, geo.dt_x + geo.dt_w - 48, geo.dt_y + 6, "⬓", Color::rgb(56, 189, 248), 12.0, true);
                    // Close button [✕]
                    aero_engine::font::render_text(surface, width, height, geo.dt_x + geo.dt_w - 22, geo.dt_y + 6, "✕", Color::rgb(148, 163, 184), 12.0, false);

                    // Panel Content
                    let dom = self.cached_dom.get_or_insert_with(|| {
                        HtmlParser::parse(&self.tab_mgr.active_tab().html_source)
                    });
                    render_devtools_panel(surface, width, height, geo.dt_x, geo.dt_y + 26, geo.dt_w, geo.dt_h - 26, &self.devtools, dom);

                    // Resize corner grip (bottom-right)
                    let cr_x = geo.dt_x + geo.dt_w - 10;
                    let cr_y = geo.dt_y + geo.dt_h - 10;
                    fill_rect(surface, width, height, cr_x + 4, cr_y + 6, 4, 1, Color::rgb(148, 163, 184));
                    fill_rect(surface, width, height, cr_x + 2, cr_y + 4, 6, 1, Color::rgb(148, 163, 184));
                    fill_rect(surface, width, height, cr_x, cr_y + 2, 8, 1, Color::rgb(148, 163, 184));
                }
            }
        }

        // 4. Render Brave Shields Flyout drop-down if active
        if self.show_shields_flyout {
            let domain = Url::parse(&self.active_tab().url)
                .map(|u| u.host)
                .unwrap_or_default();
            let panel_w = 320;
            let px = (width as i32 - panel_w - 14).max(10);
            let py = TOTAL_CHROME_HEIGHT + 2;

            render_shields_flyout(surface, width, height, px, py, &domain, &self.shields);
        }

        // 5. Render Bookmark Folder Dropdown Popover if active (Image 2)
        if let Some(folder_idx) = self.open_bookmark_folder {
            if folder_idx < self.bookmarks.items.len() {
                let mut fx = 12;
                for (i, bm) in self.bookmarks.items.iter().enumerate() {
                    if i == folder_idx {
                        break;
                    }
                    fx += (bm.title().len() * 8) as i32 + 28;
                }
                if folder_idx == self.bookmarks.items.len() - 1 {
                    fx = (width as i32 - 120).max(10);
                }
                render_bookmark_folder_dropdown(surface, width, height, fx, &self.bookmarks.items[folder_idx]);
            }
        }

        self.vortex.poll();
        let active_url = self.active_tab().url.clone();
        let show_vortex = !(self.video_fullscreen && active_url.contains("watch?v="))
            && (self.active_tab().scroll_y < 40.0 || self.vortex.dropdown_open || self.vortex.status_text.is_some());
        if show_vortex {
            render_vortex_overlay(surface, width, height, &geo, &self.vortex, &active_url);
        }

        // 6. Render Main Hamburger Toggle Menu if active (Image 3)
        if self.show_main_menu {
            render_main_toggle_menu(surface, width, height, self.show_more_tools_submenu);
        }

        // 7. Render "More tools >" secondary flyout submenu if active (Image 5)
        if self.show_more_tools_submenu {
            render_more_tools_submenu(surface, width, height);
        }
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

impl AeroBrowser {
    /// Records a YouTube search query at the front of `yt_search_history` (deduplicated, max 8).
    pub fn record_yt_search(&mut self, query: &str) {
        let q = query.trim();
        if q.is_empty() {
            return;
        }
        self.yt_search_history.retain(|h| !h.eq_ignore_ascii_case(q));
        self.yt_search_history.insert(0, q.to_owned());
        self.yt_search_history.truncate(8);
    }

    /// Renders live video stream frames (scaled smoothly for both embedded Cinema and Fullscreen),
    /// real-time progress scrubber + timer HUD, and popup Quality Selector without re-parsing HTML.
    fn paint_watch_video_overlays(
        &self,
        vp_slice: &mut [u32],
        vp_w: usize,
        vp_h: usize,
        scroll_i: i32,
    ) {
        let (px, stage_y, pw, stage_h) = if self.video_fullscreen {
            (0i32, 0i32, vp_w as i32, (vp_h as i32 - 52).max(160))
        } else {
            (25i32, 70 - scroll_i, ((vp_w as i32) - 412).max(320), 410i32)
        };

        if self.video_fullscreen {
            vp_slice.fill(0x00000000);
        }

        // 1. Blit live decoded stream frame with strict square-pixel aspect fit inside a clean matte box
        #[cfg(feature = "std")]
        if let Some(ref frame_arc) = self.live_stream_frame {
            let (src_w, src_h) = self
                .live_stream_dims
                .as_ref()
                .and_then(|d| d.lock().ok().map(|g| *g))
                .unwrap_or((864, 410));
            if let Ok(guard) = frame_arc.lock() {
                if let Some(ref frame_px) = *guard {
                    if src_w > 0 && src_h > 0 && frame_px.len() >= src_w * src_h {
                        fill_rect(vp_slice, vp_w, vp_h, px, stage_y, pw, stage_h, Color::BLACK);
                        let box_w = pw.max(1) as usize;
                        let box_h = stage_h.max(1) as usize;
                        let mut dst_w = box_w;
                        let mut dst_h = (box_w * src_h) / src_w;
                        if dst_h > box_h {
                            dst_h = box_h;
                            dst_w = (box_h * src_w) / src_h;
                        }
                        let dst_w = dst_w.max(1);
                        let dst_h = dst_h.max(1);
                        let off_x = px + ((box_w as i32 - dst_w as i32) / 2);
                        let off_y = stage_y + ((box_h as i32 - dst_h as i32) / 2);

                        for dy in 0..dst_h {
                            let py_i = off_y + dy as i32;
                            if py_i < 0 {
                                continue;
                            }
                            let py = py_i as usize;
                            if py >= vp_h {
                                break;
                            }
                            let sy = (dy * src_h) / dst_h;
                            let src_row = sy * src_w;
                            let row_off = py * vp_w;
                            if dst_w == src_w && off_x >= 0 {
                                let dx0 = off_x as usize;
                                let copy_w = dst_w.min(vp_w.saturating_sub(dx0));
                                if row_off + dx0 + copy_w <= vp_slice.len() {
                                    vp_slice[row_off + dx0..row_off + dx0 + copy_w]
                                        .copy_from_slice(&frame_px[src_row..src_row + copy_w]);
                                }
                            } else {
                                for dx in 0..dst_w {
                                    let px_i = off_x + dx as i32;
                                    if px_i < 0 {
                                        continue;
                                    }
                                    let ux = px_i as usize;
                                    if ux >= vp_w {
                                        break;
                                    }
                                    let sx = (dx * src_w) / dst_w;
                                    if row_off + ux < vp_slice.len() {
                                        vp_slice[row_off + ux] = frame_px[src_row + sx];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Live Progress Scrubber Bar (always crisp & in sync without DOM re-layout)
        let bar_y = stage_y + stage_h;
        let total = self.playback_total_sec.max(1);
        let pct = (self.playback_sec.min(total) as f32 / total as f32).clamp(0.0, 1.0);
        let fill_w = (pw as f32 * pct).round() as i32;
        fill_rect(vp_slice, vp_w, vp_h, px, bar_y, pw, 5, Color::rgb(51, 51, 51));
        if fill_w > 0 {
            fill_rect(vp_slice, vp_w, vp_h, px, bar_y, fill_w, 5, Color::rgb(255, 0, 0));
            let knob_x = (px + fill_w - 4).clamp(px, px + pw - 8);
            fill_rounded_rect(vp_slice, vp_w, vp_h, knob_x, bar_y - 2, 8, 9, 4, Color::rgb(255, 0, 0));
        }

        // 3. Fullscreen Bottom Cinema Control Bar
        if self.video_fullscreen {
            let cy = bar_y + 5;
            let ch = (vp_h as i32 - cy).max(40);
            fill_rect(vp_slice, vp_w, vp_h, 0, cy, vp_w as i32, ch, Color::rgb(15, 15, 15));
            let state_lbl = if self.video_playing { "Pause" } else { "Play" };
            let time_lbl = format!(
                "{:02}:{:02} / {:02}:{:02}",
                self.playback_sec / 60,
                self.playback_sec % 60,
                total / 60,
                total % 60
            );
            let eff_vol = if self.video_muted { 0 } else { self.volume_pct.min(100) };
            let mute_lbl = if self.video_muted || eff_vol == 0 { "Muted" } else { "Sound" };
            let pct_lbl = if self.video_muted { "0%".to_owned() } else { format!("{}%", eff_vol) };

            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 18, cy + 14, state_lbl, Color::WHITE, 13.0, true);
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 86, cy + 14, "|<", Color::WHITE, 13.0, true);
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 118, cy + 14, ">|", Color::WHITE, 13.0, true);
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 150, cy + 14, mute_lbl, Color::rgb(203, 213, 225), 12.5, true);

            // Interactive Volume - [====] + Pct
            fill_rounded_rect(vp_slice, vp_w, vp_h, px + 206, cy + 11, 20, 22, 4, Color::rgb(39, 39, 42));
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 213, cy + 14, "-", Color::WHITE, 13.0, true);

            fill_rounded_rect(vp_slice, vp_w, vp_h, px + 232, cy + 19, 56, 6, 3, Color::rgb(63, 63, 70));
            let vol_w = ((56 * eff_vol as i32) / 100).max(0);
            if vol_w > 0 {
                fill_rounded_rect(vp_slice, vp_w, vp_h, px + 232, cy + 19, vol_w, 6, 3, Color::WHITE);
            }
            let knob_vx = px + 232 + vol_w - 3;
            fill_rounded_rect(vp_slice, vp_w, vp_h, knob_vx, cy + 16, 6, 12, 3, Color::WHITE);

            fill_rounded_rect(vp_slice, vp_w, vp_h, px + 294, cy + 11, 20, 22, 4, Color::rgb(39, 39, 42));
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 299, cy + 14, "+", Color::WHITE, 13.0, true);
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 322, cy + 14, &pct_lbl, Color::rgb(226, 232, 240), 12.0, false);

            aero_engine::font::render_text(vp_slice, vp_w, vp_h, px + 370, cy + 14, &time_lbl, Color::rgb(226, 232, 240), 12.5, false);

            let q_btn_x = px + pw - 220;
            fill_rounded_rect(vp_slice, vp_w, vp_h, q_btn_x, cy + 9, 98, 26, 6, Color::rgb(39, 39, 42));
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, q_btn_x + 12, cy + 15, &format!("{} HD", self.video_quality), Color::WHITE, 12.0, true);

            let ex_btn_x = px + pw - 112;
            fill_rounded_rect(vp_slice, vp_w, vp_h, ex_btn_x, cy + 9, 96, 26, 6, Color::rgb(39, 39, 42));
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, ex_btn_x + 10, cy + 15, "Exit Full", Color::WHITE, 12.0, true);
        }

        // 4. Quality Selection Popup Menu
        if self.quality_menu_open {
            let count = self.available_qualities.len().clamp(1, 6) as i32;
            let qm_w = 152;
            let qm_h = 26 + count * 26 + 8;
            let qm_x = (px + pw - qm_w - 92).max(px + 12);
            let qm_y = (bar_y - qm_h - 4).max(8);
            fill_rounded_rect(vp_slice, vp_w, vp_h, qm_x, qm_y, qm_w, qm_h, 8, Color::rgb(18, 24, 38));
            draw_border(vp_slice, vp_w, vp_h, qm_x, qm_y, qm_w, qm_h, 1, 8, Color::rgb(71, 85, 105));
            aero_engine::font::render_text(vp_slice, vp_w, vp_h, qm_x + 12, qm_y + 7, "Video Quality", Color::rgb(148, 163, 184), 11.5, true);
            fill_rect(vp_slice, vp_w, vp_h, qm_x + 8, qm_y + 24, qm_w - 16, 1, Color::rgb(51, 65, 85));
            for (i, q) in self.available_qualities.iter().take(6).enumerate() {
                let ry = qm_y + 28 + (i as i32) * 26;
                let active = *q == self.video_quality;
                let row_bg = if active { Color::rgb(30, 58, 138) } else { Color::rgb(26, 34, 54) };
                fill_rounded_rect(vp_slice, vp_w, vp_h, qm_x + 6, ry, qm_w - 12, 22, 5, row_bg);
                let lbl = if active { format!("* {} HD", q) } else { format!("  {} HD", q) };
                aero_engine::font::render_text(vp_slice, vp_w, vp_h, qm_x + 12, ry + 5, &lbl, Color::WHITE, 11.5, active);
            }
        }
    }

    /// Stops the active tab's background GStreamer video/audio stream pipeline cleanly.
    #[cfg(feature = "std")]
    pub fn stop_live_video_stream(&mut self) {
        let active_id = self.tab_mgr.active_tab().id;
        self.stop_media_for_tab(active_id);
        self.sync_tab_audio_indicators();
    }

    /// Starts non-blocking live VP9 WebM + Opus Range-chunked GStreamer playback from `00:00`.
    #[cfg(feature = "std")]
    pub fn start_live_video_stream(&mut self, watch_url: &str) {
        self.start_live_video_stream_at(watch_url, 0);
    }

    /// Starts non-blocking live VP9 WebM + Opus Range-chunked GStreamer playback at `start_sec`
    /// with prefetch buffering, split-PCM live volume/pause, and audio-clock locked video sync.
    #[cfg(feature = "std")]
    pub fn start_live_video_stream_at(&mut self, watch_url: &str, start_sec: u32) {
        self.stop_live_video_stream();
        let vid = watch_url
            .split("v=")
            .nth(1)
            .unwrap_or("")
            .split('&')
            .next()
            .unwrap_or("")
            .to_owned();
        if vid.len() != 11 {
            return;
        }
        let target_w = 960usize;
        let target_h = 540usize;
        let quality_pref = self.video_quality.clone();
        let init_vol = if self.video_muted { 0 } else { self.volume_pct.min(100) };

        let frame_buf = std::sync::Arc::new(std::sync::Mutex::new(None));
        let dims_buf = std::sync::Arc::new(std::sync::Mutex::new((target_w, target_h)));
        let quals_buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let paused_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(!self.video_playing));
        let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let vol_atomic = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(init_vol));
        let clock_ms_atomic = std::sync::Arc::new(std::sync::atomic::AtomicU64::new((start_sec as u64) * 1000));

        self.live_stream_frame = Some(frame_buf.clone());
        self.live_stream_dims = Some(dims_buf.clone());
        self.live_stream_qualities = Some(quals_buf.clone());
        self.live_stream_paused = Some(paused_flag.clone());
        self.live_stream_stop = Some(stop_flag.clone());
        self.live_stream_volume = Some(vol_atomic.clone());
        self.live_stream_clock_ms = Some(clock_ms_atomic.clone());
        self.save_active_media_session();
        self.sync_tab_audio_indicators();

        std::thread::spawn(move || {
            use std::io::{Read, Write};
            use std::process::{Command, Stdio};
            use std::sync::atomic::Ordering::Relaxed;

            let Some((video_url, audio_url, avail_quals, _chosen_q)) =
                Tab::fetch_youtube_av_streams_with_quality(&vid, &quality_pref)
            else {
                return;
            };
            if let Ok(mut qg) = quals_buf.lock() {
                *qg = avail_quals;
            }
            if stop_flag.load(Relaxed) {
                return;
            }

            let ua_ios = "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X)";
            let spawn_prefetch_feeder = |url: String,
                                         mut sink: std::process::ChildStdin,
                                         stop: std::sync::Arc<std::sync::atomic::AtomicBool>| {
                let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(8);
                let stop_dl = stop.clone();
                std::thread::spawn(move || {
                    let chunk: u64 = 262_144;
                    let mut off: u64 = 0;
                    while !stop_dl.load(Relaxed) {
                        let range_hdr = format!("bytes={}-{}", off, off + chunk - 1);
                        let mut downloaded: Option<Vec<u8>> = None;
                        for attempt in 0..3 {
                            if stop_dl.load(Relaxed) {
                                return;
                            }
                            if let Ok(resp) = minreq::get(&url)
                                .with_timeout(8)
                                .with_header("User-Agent", ua_ios)
                                .with_header("Range", &range_hdr)
                                .send()
                            {
                                if (200..300).contains(&resp.status_code) && !resp.as_bytes().is_empty() {
                                    downloaded = Some(resp.as_bytes().to_vec());
                                    break;
                                }
                            }
                            let range_arg = format!("{}-{}", off, off + chunk - 1);
                            if let Ok(out) = Command::new("curl")
                                .args(["-sL", "--http1.1", "-m", "10", "-A", ua_ios, "-r", &range_arg, &url])
                                .output()
                            {
                                if out.status.success() && !out.stdout.is_empty() {
                                    downloaded = Some(out.stdout);
                                    break;
                                }
                            }
                            if attempt < 2 {
                                std::thread::sleep(std::time::Duration::from_millis(80));
                            }
                        }
                        let Some(bytes) = downloaded else {
                            break;
                        };
                        let len = bytes.len() as u64;
                        if tx.send(bytes).is_err() {
                            break;
                        }
                        off += len;
                        if len < chunk {
                            break;
                        }
                    }
                });
                std::thread::spawn(move || {
                    while let Ok(bytes) = rx.recv() {
                        if stop.load(Relaxed) || sink.write_all(&bytes).is_err() {
                            break;
                        }
                    }
                });
            };

            let seek_target_ms = (start_sec as u64) * 1000;
            let mut audio_dec_child = None;
            let mut audio_sink_child = None;
            let mut has_audio = false;

            if let Some(au) = audio_url {
                let adec = Command::new("gst-launch-1.0")
                    .args([
                        "-q",
                        "fdsrc",
                        "fd=0",
                        "!",
                        "matroskademux",
                        "!",
                        "opusdec",
                        "!",
                        "audioconvert",
                        "!",
                        "audioresample",
                        "!",
                        "audio/x-raw,format=S16LE,channels=2,rate=48000",
                        "!",
                        "fdsink",
                        "fd=1",
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
                let asink = Command::new("gst-launch-1.0")
                    .args([
                        "-q",
                        "fdsrc",
                        "fd=0",
                        "!",
                        "rawaudioparse",
                        "use-sink-caps=false",
                        "format=pcm",
                        "pcm-format=s16le",
                        "sample-rate=48000",
                        "num-channels=2",
                        "!",
                        "autoaudiosink",
                    ])
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();

                if let (Some(mut dc), Some(mut sc)) = (adec, asink) {
                    if let (Some(ain), Some(aout), Some(sin)) =
                        (dc.stdin.take(), dc.stdout.take(), sc.stdin.take())
                    {
                        has_audio = true;
                        spawn_prefetch_feeder(au, ain, stop_flag.clone());
                        let stop_a = stop_flag.clone();
                        let paused_a = paused_flag.clone();
                        let vol_a = vol_atomic.clone();
                        let clk_a = clock_ms_atomic.clone();
                        std::thread::spawn(move || {
                            let mut aout = aout;
                            let mut sin = sin;
                            let mut pcm = vec![0u8; 3840];
                            let silence = vec![0u8; 3840];
                            let mut decoded_ms: u64 = 0;

                            // Fast-drain decoded PCM up to seek_target_ms without playing stale audio
                            while decoded_ms < seek_target_ms && !stop_a.load(Relaxed) {
                                if aout.read_exact(&mut pcm).is_err() {
                                    break;
                                }
                                decoded_ms += 20;
                            }
                            clk_a.store(decoded_ms, Relaxed);

                            let frame_20ms = std::time::Duration::from_millis(20);
                            let mut next_tick = std::time::Instant::now();
                            while !stop_a.load(Relaxed) {
                                if paused_a.load(Relaxed) {
                                    // Keep sink open with quiet 20ms frames; freeze opusdec via pipe backpressure
                                    let _ = sin.write_all(&silence);
                                    next_tick += frame_20ms;
                                    let now = std::time::Instant::now();
                                    if next_tick > now {
                                        std::thread::sleep(next_tick - now);
                                    } else {
                                        next_tick = now;
                                    }
                                    continue;
                                }
                                if aout.read_exact(&mut pcm).is_err() {
                                    break;
                                }
                                let vol = vol_a.load(Relaxed) as i32;
                                if vol == 0 {
                                    if sin.write_all(&silence).is_err() {
                                        break;
                                    }
                                } else {
                                    if vol < 100 {
                                        for chunk in pcm.chunks_exact_mut(2) {
                                            let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as i32;
                                            let scaled = ((sample * vol) / 100).clamp(-32768, 32767) as i16;
                                            let b = scaled.to_le_bytes();
                                            chunk[0] = b[0];
                                            chunk[1] = b[1];
                                        }
                                    }
                                    if sin.write_all(&pcm).is_err() {
                                        break;
                                    }
                                }
                                decoded_ms += 20;
                                clk_a.store(decoded_ms, Relaxed);
                                next_tick += frame_20ms;
                                let now = std::time::Instant::now();
                                if next_tick > now {
                                    std::thread::sleep(next_tick - now);
                                } else if now.duration_since(next_tick) > std::time::Duration::from_millis(160) {
                                    next_tick = now;
                                }
                            }
                        });
                        audio_dec_child = Some(dc);
                        audio_sink_child = Some(sc);
                    } else {
                        let _ = dc.kill();
                        let _ = sc.kill();
                    }
                }
            }

            // Normalized 30fps square-pixel VP9 WebM decoder pipeline for A/V lockstep across all aspect ratios
            let caps = format!(
                "video/x-raw,format=BGRx,width={},height={},pixel-aspect-ratio=1/1,framerate=30/1",
                target_w, target_h
            );
            let Ok(mut vchild) = Command::new("gst-launch-1.0")
                .args([
                    "-q",
                    "fdsrc",
                    "fd=0",
                    "!",
                    "matroskademux",
                    "!",
                    "vp9dec",
                    "!",
                    "videoconvert",
                    "!",
                    "videorate",
                    "!",
                    "videoscale",
                    "add-borders=true",
                    "!",
                    &caps,
                    "!",
                    "fdsink",
                    "fd=1",
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                if let Some(ref mut dc) = audio_dec_child {
                    let _ = dc.kill();
                }
                if let Some(ref mut sc) = audio_sink_child {
                    let _ = sc.kill();
                }
                return;
            };

            if let Some(vin) = vchild.stdin.take() {
                spawn_prefetch_feeder(video_url, vin, stop_flag.clone());
            }

            if let Some(mut stdout) = vchild.stdout.take() {
                let frame_bytes = target_w * target_h * 4;
                let mut raw = vec![0u8; frame_bytes];
                let frame_dur = std::time::Duration::from_micros(33_333);
                let mut frame_idx: u64 = 0;

                // Fast-skip video frames up to seek_target_ms
                while (frame_idx * 1000) / 30 < seek_target_ms && !stop_flag.load(Relaxed) {
                    if stdout.read_exact(&mut raw).is_err() {
                        break;
                    }
                    frame_idx += 1;
                }

                let mut next_tick = std::time::Instant::now();
                while !stop_flag.load(Relaxed) {
                    while paused_flag.load(Relaxed) && !stop_flag.load(Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        next_tick = std::time::Instant::now();
                    }
                    if stop_flag.load(Relaxed) {
                        break;
                    }
                    if stdout.read_exact(&mut raw).is_err() {
                        break;
                    }
                    frame_idx += 1;
                    let video_ms = (frame_idx * 1000) / 30;
                    let audio_ms = clock_ms_atomic.load(Relaxed);

                    // Catch up cleanly without decoding pixels for stale frames if network stalled
                    if has_audio && video_ms + 90 < audio_ms {
                        continue;
                    }

                    let mut px = Vec::with_capacity(target_w * target_h);
                    for c in raw.chunks_exact(4) {
                        px.push(((c[2] as u32) << 16) | ((c[1] as u32) << 8) | (c[0] as u32));
                    }
                    if let Ok(mut guard) = frame_buf.lock() {
                        *guard = Some(px);
                    }

                    if has_audio {
                        while !stop_flag.load(Relaxed)
                            && !paused_flag.load(Relaxed)
                            && video_ms > clock_ms_atomic.load(Relaxed) + 25
                        {
                            std::thread::sleep(std::time::Duration::from_millis(8));
                        }
                    } else {
                        clock_ms_atomic.store(video_ms, Relaxed);
                        next_tick += frame_dur;
                        let now = std::time::Instant::now();
                        if next_tick > now {
                            std::thread::sleep(next_tick - now);
                        } else if now.duration_since(next_tick) > std::time::Duration::from_millis(200) {
                            next_tick = now;
                        }
                    }
                }
            }
            let _ = vchild.kill();
            if let Some(ref mut dc) = audio_dec_child {
                let _ = dc.kill();
            }
            if let Some(ref mut sc) = audio_sink_child {
                let _ = sc.kill();
            }
        });
    }
}
