//! # Aero Browser Controller
//!
//! Orchestrates the multi-tab manager, Omnibox, navigation controls,
//! Brave Shields privacy flyout, Chrome DevTools inspector, and layout renderer.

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
#[cfg(not(feature = "std"))]
use aero_engine::render_dom_to_surface;
use aero_engine::shields::ShieldEngine;
use aero_engine::{
    render_dom_to_surface_with_images, render_html_to_surface_with_images, DisplayList, HitAction,
};

use crate::bookmarks::{BookmarkItem, BookmarkManager};
use crate::chrome::{
    hit_test_chrome_with_opts, render_bookmark_context_menu, render_bookmark_dialog,
    render_bookmark_folder_dropdown_at, render_bookmarks_submenu, render_chrome_with_opts,
    render_find_bar, render_left_quick_sidebar, render_main_toggle_menu_with_state,
    render_more_tools_submenu, render_quick_overlay, render_save_share_submenu, ChromeClickTarget,
    MenuSubmenuKind, SidebarMode, BOOKMARKS_HEIGHT, NAVBAR_HEIGHT, TAB_STRIP_HEIGHT,
    TOTAL_CHROME_HEIGHT,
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
    #[cfg(feature = "std")]
    pub live_stream_pids: Option<std::sync::Arc<std::sync::Mutex<Vec<u32>>>>,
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
    ToggleFullscreen,
    NewWindow,
    Close,
    DragStart,
}

pub type CachedViewportPixels = (usize, usize, i32, String, usize, bool, Vec<u32>, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickOverlayMode {
    TabSearch,
    QuickCommands,
    NameWindow,
    RenameFolder(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarkContextMenuState {
    pub x: i32,
    pub y: i32,
    pub item_idx: Option<usize>,
    pub is_folder: bool,
    pub folder_link_count: usize,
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
    pub active_submenu: MenuSubmenuKind,
    pub show_bookmarks_bar: bool,
    pub sidebar_mode: SidebarMode,
    pub zoom_pct: u16,
    pub active_profile: String,
    pub vertical_tabs: bool,
    pub window_title_override: String,
    pub bookmark_dialog_open: bool,
    pub bookmark_dialog_title: String,
    pub bookmark_dialog_url: String,
    pub bookmark_dialog_folder_idx: Option<usize>,
    pub bookmark_dialog_input_focused: bool,
    pub bookmark_context_menu: Option<BookmarkContextMenuState>,
    pub bookmark_clipboard: Option<BookmarkItem>,
    pub show_all_bookmarks_btn: bool,
    pub history_entries: Vec<(String, String)>,
    pub saved_passwords: Vec<(String, String, String)>,
    pub extensions_list: Vec<(String, String, bool)>,
    pub saved_files: Vec<(String, String)>,
    pub find_bar_open: bool,
    pub find_query: String,
    pub find_match_idx: usize,
    pub quick_overlay: Option<QuickOverlayMode>,
    pub quick_overlay_query: String,
    pub last_non_internal_url: String,
    pub last_non_internal_title: String,
    pub open_bookmark_folder: Option<usize>,
    pub omnibox_text: String,
    pub omnibox_focused: bool,
    pub omnibox_cursor: usize,
    pub omnibox_select_all: bool,
    pub clipboard_text: String,
    pub cached_dom: Option<Node>,
    pub cached_display_list: Option<DisplayList>,
    pub cached_vp_pixels: Option<CachedViewportPixels>,
    pub compositor_backend: aero_gfx::backend::BackendKind,
    pub retained_compositor: aero_gfx::compositor::RetainedCompositor,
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
    pub settings_submenu_quality: bool,
    pub player_annotations: bool,
    pub player_captions_on: bool,
    pub sleep_timer_mins: u16,
    pub playback_speed_x100: u16,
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
    #[cfg(feature = "std")]
    pub live_stream_pids: Option<std::sync::Arc<std::sync::Mutex<Vec<u32>>>>,
    /// Per-tab media sessions keyed by `Tab::id` so background tabs stay active across tab switches.
    pub tab_media: BTreeMap<usize, TabMediaSession>,
    pub cookie_jar: aero_engine::net::CookieJar,
    #[cfg(feature = "std")]
    pub shared_jar: aero_engine::js::SharedCookieJar,
}

impl Default for AeroBrowser {
    fn default() -> Self {
        Self::new()
    }
}

impl AeroBrowser {
    #[cfg(feature = "std")]
    fn cookies_path() -> std::path::PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_owned());
        std::path::PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("aero-browser")
            .join("cookies.tsv")
    }

    #[cfg(feature = "std")]
    fn history_wal_path() -> std::path::PathBuf {
        Self::cookies_path().with_file_name("history.wal")
    }

    #[cfg(feature = "std")]
    fn load_history_wal() -> Vec<(String, String)> {
        let path = Self::history_wal_path();
        if let Ok(wal) = aero_engine::net::WalLog::open_or_recover_file(&path) {
            if let Some(bytes) = wal.get("history_tsv") {
                if let Ok(txt) = core::str::from_utf8(bytes) {
                    return txt
                        .lines()
                        .filter_map(|line| line.split_once('\t'))
                        .map(|(t, u)| (t.to_owned(), u.to_owned()))
                        .collect();
                }
            }
        }
        Vec::new()
    }

    fn save_history_wal(&self) {
        #[cfg(feature = "std")]
        {
            let path = Self::history_wal_path();
            if let Ok(mut wal) = aero_engine::net::WalLog::open_or_recover_file(&path) {
                let mut tsv = String::new();
                for (t, u) in &self.history_entries {
                    let clean_t = t.replace(['\t', '\n', '\r'], " ");
                    let clean_u = u.replace(['\t', '\n', '\r'], "");
                    tsv.push_str(&clean_t);
                    tsv.push('\t');
                    tsv.push_str(&clean_u);
                    tsv.push('\n');
                }
                wal.put("history_tsv", tsv.as_bytes());
                let _ = wal.flush_to_file(&path);
            }
        }
    }

    /// Syncs `self.cookie_jar` from the thread-safe `shared_jar`.
    pub fn sync_cookie_jar(&mut self) {
        #[cfg(feature = "std")]
        if let Ok(g) = self.shared_jar.lock() {
            self.cookie_jar = g.clone();
        }
    }

    /// Returns `true` if `cookie_jar` holds at least one session cookie for YouTube or Google.
    pub fn has_youtube_session(&self) -> bool {
        self.cookie_jar
            .cookies
            .iter()
            .any(|c| c.domain.ends_with("youtube.com") || c.domain.ends_with("google.com"))
    }

    /// Clears all persisted session cookies (logout / privacy reset).
    pub fn logout_clear_cookies(&mut self) {
        self.cookie_jar.clear();
        #[cfg(feature = "std")]
        {
            if let Ok(mut g) = self.shared_jar.lock() {
                g.clear();
            }
            self.cookie_jar.save_to_file(&Self::cookies_path());
        }
    }

    /// Initializes a new browser session with default homepage tab and bookmarks.
    pub fn new() -> Self {
        let shields = ShieldEngine::new();
        let tab_mgr = TabManager::new(&shields.stats);
        let bookmarks = BookmarkManager::new();
        let devtools = DevToolsState::default();
        let omnibox_text = tab_mgr.active_tab().url.clone();
        #[cfg(feature = "std")]
        let cookie_jar = aero_engine::net::CookieJar::load_from_file(&Self::cookies_path());
        #[cfg(not(feature = "std"))]
        let cookie_jar = aero_engine::net::CookieJar::new();
        #[cfg(feature = "std")]
        let shared_jar = std::sync::Arc::new(std::sync::Mutex::new(cookie_jar.clone()));

        #[cfg(feature = "std")]
        let history_entries = Self::load_history_wal();
        #[cfg(not(feature = "std"))]
        let history_entries = Vec::new();

        #[cfg(feature = "std")]
        let compositor_backend = aero_gfx::backend::create_compositor(1280, 720).kind();
        #[cfg(not(feature = "std"))]
        let compositor_backend = aero_gfx::backend::BackendKind::SoftwareCpu;
        let retained_compositor = aero_gfx::compositor::RetainedCompositor::new();

        AeroBrowser {
            tab_mgr,
            bookmarks,
            shields,
            devtools,
            show_shields_flyout: false,
            show_main_menu: false,
            show_more_tools_submenu: false,
            active_submenu: MenuSubmenuKind::None,
            show_bookmarks_bar: true,
            sidebar_mode: SidebarMode::Off,
            zoom_pct: 100,
            active_profile: "Default".to_owned(),
            vertical_tabs: false,
            window_title_override: String::new(),
            bookmark_dialog_open: false,
            bookmark_dialog_title: String::new(),
            bookmark_dialog_url: String::new(),
            bookmark_dialog_folder_idx: None,
            bookmark_dialog_input_focused: false,
            bookmark_context_menu: None,
            bookmark_clipboard: None,
            show_all_bookmarks_btn: true,
            history_entries,
            saved_passwords: vec![
                (
                    "github.com".to_owned(),
                    "firoze-hossain".to_owned(),
                    "••••••••••••".to_owned(),
                ),
                (
                    "novaos.org".to_owned(),
                    "admin@novaos.org".to_owned(),
                    "••••••••••".to_owned(),
                ),
            ],
            extensions_list: vec![
                (
                    "Aero Shields Ad & Tracker Blocker".to_owned(),
                    "Built-in Rust content & script blocker".to_owned(),
                    true,
                ),
                (
                    "Vortex Media Downloader Bridge".to_owned(),
                    "Detects live video streams & quality options".to_owned(),
                    true,
                ),
                (
                    "Firefox-Style Reader View".to_owned(),
                    "Clean distraction-free article extraction".to_owned(),
                    true,
                ),
            ],
            saved_files: Vec::new(),
            find_bar_open: false,
            find_query: String::new(),
            find_match_idx: 0,
            quick_overlay: None,
            quick_overlay_query: String::new(),
            last_non_internal_url: "https://www.youtube.com".to_owned(),
            last_non_internal_title: "YouTube".to_owned(),
            open_bookmark_folder: None,
            omnibox_text: omnibox_text.clone(),
            omnibox_focused: false,
            omnibox_cursor: omnibox_text.chars().count(),
            omnibox_select_all: false,
            clipboard_text: String::new(),
            cached_dom: None,
            cached_display_list: None,
            cached_vp_pixels: None,
            compositor_backend,
            retained_compositor,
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
            settings_submenu_quality: false,
            player_annotations: true,
            player_captions_on: false,
            sleep_timer_mins: 0,
            playback_speed_x100: 100,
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
            #[cfg(feature = "std")]
            live_stream_pids: None,
            tab_media: BTreeMap::new(),
            cookie_jar,
            #[cfg(feature = "std")]
            shared_jar,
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
                if let Some(vid) = active_url
                    .split("v=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                {
                    let v = Tab::get_video_by_id(vid);
                    self.playback_total_sec = Tab::parse_duration_to_sec(&v.duration).max(1);
                }
                let tab = self.tab_mgr.active_tab_mut();
                tab.title = title;
                tab.html_source = html;
                self.cached_dom = None;
                self.cached_vp_pixels = None;
            }
        } else if active_url.starts_with("about:bookmarks")
            || active_url.starts_with("about:history")
            || active_url.starts_with("about:downloads")
            || active_url.starts_with("about:passwords")
            || active_url.starts_with("about:extensions")
            || active_url.starts_with("about:wallet")
            || active_url.starts_with("about:ai")
            || active_url.starts_with("about:clear-data")
            || active_url.starts_with("about:print")
            || active_url.starts_with("about:apps")
            || active_url.starts_with("about:performance")
            || active_url.starts_with("about:task-manager")
            || active_url.starts_with("about:sync")
            || active_url.starts_with("about:help")
        {
            let (title, html) = self.build_dynamic_about_page(&active_url);
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = title;
            tab.html_source = html;
            self.cached_dom = None;
            self.cached_vp_pixels = None;
        }
    }

    pub fn chrome_height(&self) -> usize {
        (TAB_STRIP_HEIGHT
            + NAVBAR_HEIGHT
            + if self.show_bookmarks_bar {
                BOOKMARKS_HEIGHT
            } else {
                0
            }) as usize
    }

    pub fn active_profile_badge(&self) -> Option<String> {
        let t = self.tab_mgr.active_tab();
        if t.is_tor {
            Some("Tor".to_owned())
        } else if t.is_private {
            Some("Private".to_owned())
        } else if self.active_profile != "Default" {
            Some(self.active_profile.clone())
        } else {
            None
        }
    }

    fn build_dynamic_about_page(&self, url: &str) -> (String, String) {
        if url.starts_with("about:bookmarks") {
            let mut body = String::from(
                "<div style=\"margin-bottom:16px;\">\
                 <a href=\"about:bookmarks?add_current=1\" class=\"btn\">+ Bookmark Last Page</a>\
                 <a href=\"about:bookmarks?new_folder=1\" class=\"btn btn-muted\">+ New Folder</a>\
                 </div>",
            );
            for (i, item) in self.bookmarks.items.iter().enumerate() {
                match item {
                    BookmarkItem::Link { title, url: u, .. } => {
                        body.push_str(&format!(
                            "<div class=\"card\"><div><div class=\"card-title\"><a href=\"{}\">{}</a></div>\
                             <div class=\"card-meta\">{}</div></div>\
                             <div><a href=\"{}\" class=\"btn\">Open</a>\
                             <a href=\"about:bookmarks?remove={}\" class=\"btn btn-danger\">Delete</a></div></div>",
                            u, title, u, u, u
                        ));
                    }
                    BookmarkItem::Folder { title, children } => {
                        if title == "All Bookmarks" {
                            continue;
                        }
                        body.push_str(&format!(
                            "<div style=\"margin:16px 0 8px 0; font-size:15px; font-weight:bold; color:#93c5fd;\">Folder: {} ({}) <a href=\"about:bookmarks?rm_folder={}\" style=\"font-size:11px; color:#f87171; margin-left:8px;\">[Delete folder]</a></div>",
                            title, children.len(), i
                        ));
                        for (ci, c) in children.iter().enumerate() {
                            if let Some(cu) = c.url() {
                                body.push_str(&format!(
                                    "<div class=\"card\"><div><div class=\"card-title\"><a href=\"{}\">{}</a></div>\
                                     <div class=\"card-meta\">{}</div></div>\
                                     <div><a href=\"{}\" class=\"btn\">Open</a>\
                                     <a href=\"about:bookmarks?rm_item={}:{}\" class=\"btn btn-danger\">Delete</a></div></div>",
                                    cu, c.title(), cu, cu, i, ci
                                ));
                            } else {
                                body.push_str(&format!(
                                    "<div class=\"card\"><div><div class=\"card-title\">Folder: {}</div></div></div>",
                                    c.title()
                                ));
                            }
                        }
                    }
                }
            }
            return (
                "Bookmarks - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Bookmarks Manager",
                    &format!(
                        "{} top-level entries • Persisted automatically",
                        self.bookmarks.items.len()
                    ),
                    &body,
                ),
            );
        }

        if url.starts_with("about:history") {
            let mut body = String::from(
                "<div style=\"margin-bottom:16px;\"><a href=\"about:history?clear=1\" class=\"btn btn-danger\">Clear History</a></div>",
            );
            if self.history_entries.is_empty() {
                body.push_str("<div class=\"card\"><div class=\"card-title\">No browsing history recorded yet in this session.</div></div>");
            } else {
                for (i, (t, u)) in self.history_entries.iter().enumerate() {
                    body.push_str(&format!(
                        "<div class=\"card\"><div><div class=\"card-title\"><a href=\"{}\">{}</a></div>\
                         <div class=\"card-meta\">{}</div></div>\
                         <div><a href=\"{}\" class=\"btn\">Visit</a>\
                         <a href=\"about:history?rm={}\" class=\"btn btn-danger\">Remove</a></div></div>",
                        u, t, u, u, i
                    ));
                }
            }
            return (
                "History - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Browsing History",
                    &format!("{} visited pages", self.history_entries.len()),
                    &body,
                ),
            );
        }

        if url.starts_with("about:downloads") {
            let mut body = String::from(
                "<div style=\"margin-bottom:16px;\"><a href=\"about:downloads?clear=1\" class=\"btn btn-muted\">Clear Download List</a></div>",
            );
            if self.saved_files.is_empty() && self.vortex.status_text.is_none() {
                body.push_str("<div class=\"card\"><div class=\"card-title\">No downloads yet. Use Save Page As (Ctrl+S), Print, or Vortex Download.</div></div>");
            } else {
                for (fname, src) in &self.saved_files {
                    body.push_str(&format!(
                        "<div class=\"card\"><div><div class=\"card-title\">{}</div><div class=\"card-meta\">Saved from {}</div></div><span class=\"btn\">Saved</span></div>",
                        fname, src
                    ));
                }
                if let Some(ref st) = self.vortex.status_text {
                    body.push_str(&format!(
                        "<div class=\"card\"><div><div class=\"card-title\">Vortex Download</div><div class=\"card-meta\">{}</div></div><span class=\"btn\">Vortex</span></div>",
                        st
                    ));
                }
            }
            return (
                "Downloads - Aero".to_owned(),
                Tab::build_aero_shell_page("Downloads", "Saved files & Vortex media queue", &body),
            );
        }

        if url.starts_with("about:passwords") {
            let mut body = String::from(
                "<div style=\"margin-bottom:16px;\"><a href=\"about:passwords?add=1\" class=\"btn\">+ Save Sample Credential</a></div>",
            );
            for (i, (site, user, pass)) in self.saved_passwords.iter().enumerate() {
                body.push_str(&format!(
                    "<div class=\"card\"><div><div class=\"card-title\">{}</div><div class=\"card-meta\">Username: {} • Password: {}</div></div>\
                     <div><a href=\"about:passwords?rm={}\" class=\"btn btn-danger\">Remove</a></div></div>",
                    site, user, pass, i
                ));
            }
            return (
                "Passwords & Autofill - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Passwords and Autofill",
                    "Saved site credentials",
                    &body,
                ),
            );
        }

        if url.starts_with("about:extensions") {
            let mut body = String::new();
            for (i, (name, desc, enabled)) in self.extensions_list.iter().enumerate() {
                let (cls, lbl) = if *enabled {
                    ("btn", "Enabled")
                } else {
                    ("btn btn-muted", "Disabled")
                };
                body.push_str(&format!(
                    "<div class=\"card\"><div><div class=\"card-title\">{}</div><div class=\"card-meta\">{}</div></div>\
                     <a href=\"about:extensions?toggle={}\" class=\"{}\">{}</a></div>",
                    name, desc, i, cls, lbl
                ));
            }
            return (
                "Extensions - Aero".to_owned(),
                Tab::build_aero_shell_page("Extensions", "Manage built-in browser modules", &body),
            );
        }

        if url.starts_with("about:wallet") {
            let body = "<div class=\"card\"><div><div class=\"card-title\">Aero Local Vault (Mainnet / Testnet)</div><div class=\"card-meta\">Network: Ethereum • Solana • Base | Status: Ready (Non-custodial)</div></div><span class=\"btn\">Connected</span></div>\
                        <div class=\"card\"><div><div class=\"card-title\">Quick Actions</div><div class=\"card-meta\">Hardware ledger, dApp permissions, and Web3 RPC</div></div><a href=\"about:shields\" class=\"btn btn-muted\">Security</a></div>";
            return (
                "Aero Wallet".to_owned(),
                Tab::build_aero_shell_page(
                    "Aero Wallet",
                    "Non-custodial multi-chain Web3 status",
                    body,
                ),
            );
        }

        if url.starts_with("about:ai") {
            let q = url.split("q=").nth(1).unwrap_or("").replace('+', " ");
            let mut body = format!(
                "<div class=\"card\"><div><div class=\"card-title\">Ask Leo AI</div><div class=\"card-meta\">Active Page: {}</div></div>\
                 <div><a href=\"about:ai?q=rust+programming\" class=\"btn\">Rust Summary</a>\
                 <a href=\"about:ai?q=quantum+computing\" class=\"btn btn-muted\">Quantum Info</a></div></div>",
                self.last_non_internal_url
            );
            if !q.is_empty() {
                let answer = format!(
                    "Live Leo AI Brief for \"{}\": Synthesized web & DuckDuckGo knowledge ready. Open full web search below for sources.",
                    q
                );
                body.push_str(&format!(
                    "<div class=\"card\"><div><div class=\"card-title\">{}</div><div class=\"card-meta\"><a href=\"https://search.brave.com/search?q={}\">Verify sources on Brave Search</a></div></div></div>",
                    answer, q.replace(' ', "+")
                ));
            }
            return (
                "Leo AI - Aero".to_owned(),
                Tab::build_aero_shell_page("Leo AI", "Local + Live Web Assistant", &body),
            );
        }

        if url.starts_with("about:clear-data") {
            let body = format!(
                "<div class=\"card\"><div><div class=\"card-title\">Browsing History ({} entries)</div><div class=\"card-meta\">Visited URLs and titles</div></div></div>\
                 <div class=\"card\"><div><div class=\"card-title\">YouTube Search History ({} entries)</div><div class=\"card-meta\">Recent queries</div></div></div>\
                 <div class=\"card\"><div><div class=\"card-title\">Downloads & Saved Files ({} entries)</div><div class=\"card-meta\">Local download records</div></div></div>\
                 <div style=\"margin-top:16px;\"><a href=\"about:clear-data?confirm=1\" class=\"btn btn-danger\">Delete All Browsing Data Now</a></div>",
                self.history_entries.len(),
                self.yt_search_history.len(),
                self.saved_files.len() + usize::from(self.vortex.status_text.is_some())
            );
            return (
                "Delete Browsing Data - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Delete Browsing Data",
                    "Wipe local history, downloads, and caches",
                    &body,
                ),
            );
        }

        if url.starts_with("about:print") {
            let body = format!(
                "<div class=\"card\"><div><div class=\"card-title\">Target Page: {}</div><div class=\"card-meta\">URL: {}</div></div>\
                 <a href=\"about:print?save=1\" class=\"btn\">Save Printable HTML to Downloads</a></div>\
                 <div class=\"card\"><div><div class=\"card-title\">Print Settings</div><div class=\"card-meta\">Zoom: {}% • Scale: Fit Page • Color: Full</div></div></div>",
                self.last_non_internal_title, self.last_non_internal_url, self.zoom_pct
            );
            return (
                "Print Preview - Aero".to_owned(),
                Tab::build_aero_shell_page("Print...", "Print preview & HTML export", &body),
            );
        }

        if url.starts_with("about:apps") {
            let body = "<div class=\"card\"><div><div class=\"card-title\">YouTube</div><div class=\"card-meta\">Streaming & Media PWA</div></div><a href=\"https://www.youtube.com\" class=\"btn\">Launch</a></div>\
                        <div class=\"card\"><div><div class=\"card-title\">GitHub</div><div class=\"card-meta\">Repositories & Code Hosting</div></div><a href=\"https://github.com\" class=\"btn\">Launch</a></div>\
                        <div class=\"card\"><div><div class=\"card-title\">Wikipedia</div><div class=\"card-meta\">Free Encyclopedia</div></div><a href=\"https://en.wikipedia.org\" class=\"btn\">Launch</a></div>";
            return (
                "Web Apps - Aero".to_owned(),
                Tab::build_aero_shell_page("Apps", "Installed Progressive Web Apps", body),
            );
        }

        if url.starts_with("about:performance") {
            let body = format!(
                "<div class=\"card\"><div><div class=\"card-title\">Open Tabs: {} | Active Media Streams: {}</div><div class=\"card-meta\">Trackers Blocked: {} | Current Zoom: {}%</div></div><span class=\"btn\">Healthy</span></div>\
                 <div class=\"card\"><div><div class=\"card-title\">Engine Mode</div><div class=\"card-meta\">Pure-Rust Layout + GStreamer A/V Pipeline | Vertical Tabs: {}</div></div></div>",
                self.tab_mgr.tabs.len(),
                self.tab_media.len(),
                self.shields.stats.trackers_blocked,
                self.zoom_pct,
                if self.vertical_tabs { "On" } else { "Off" }
            );
            return (
                "Performance - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Performance",
                    "Real-time browser resource diagnostics",
                    &body,
                ),
            );
        }

        if url.starts_with("about:task-manager") {
            let mut body = String::new();
            for (idx, t) in self.tab_mgr.tabs.iter().enumerate() {
                let status = if t.has_playing_audio {
                    "Playing Audio/Video"
                } else if t.is_private {
                    "Private Tab"
                } else {
                    "Active"
                };
                let kill_btn = if self.tab_mgr.tabs.len() > 1 {
                    format!("<a href=\"about:task-manager?kill={}\" class=\"btn btn-danger\">End Task</a>", idx)
                } else {
                    String::new()
                };
                body.push_str(&format!(
                    "<div class=\"card\"><div><div class=\"card-title\">Tab #{}: {}</div><div class=\"card-meta\">{} • {}</div></div><div>{}</div></div>",
                    t.id, t.title, t.url, status, kill_btn
                ));
            }
            return (
                "Task Manager - Aero".to_owned(),
                Tab::build_aero_shell_page(
                    "Task Manager",
                    &format!("{} running tab processes", self.tab_mgr.tabs.len()),
                    &body,
                ),
            );
        }

        if url.starts_with("about:sync") {
            let body = format!(
                "<div class=\"card\"><div><div class=\"card-title\">Profile: {}</div><div class=\"card-meta\">Bookmarks: {} | History: {} | Tabs: {}</div></div><span class=\"btn\">Synced Locally</span></div>",
                self.active_profile, self.bookmarks.items.len(), self.history_entries.len(), self.tab_mgr.tabs.len()
            );
            return (
                "Aero Sync".to_owned(),
                Tab::build_aero_shell_page(
                    "Sync",
                    "Local profile & bookmark synchronization",
                    &body,
                ),
            );
        }

        if url.starts_with("about:help") {
            let body = "<div class=\"card\"><div><div class=\"card-title\">Keyboard Shortcuts</div><div class=\"card-meta\">Ctrl+T New Tab • Ctrl+W Close Tab • Ctrl+D Bookmark • Ctrl+F Find • Ctrl+H History • Ctrl+J Downloads • Ctrl+Shift+B Bookmarks Bar • Ctrl+Space Quick Commands</div></div></div>\
                        <div class=\"card\"><div><div class=\"card-title\">Aero Browser v0.1</div><div class=\"card-meta\">Pure-Rust DOM/CSS/JS Engine + GStreamer Live Media</div></div><a href=\"about:version\" class=\"btn\">Version Info</a></div>";
            return (
                "Help - Aero".to_owned(),
                Tab::build_aero_shell_page("Help", "Shortcuts & Aero Browser Documentation", body),
            );
        }

        (
            "Aero Browser".to_owned(),
            Tab::build_aero_shell_page("Aero Browser", url, "<p>Ready.</p>"),
        )
    }

    pub fn sync_live_playback_controls(&mut self) {
        let paused = !self.video_playing;
        let eff_vol = if self.video_muted {
            0
        } else {
            self.volume_pct.min(100)
        };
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
        let base = if self.video_muted && delta > 0 {
            0
        } else {
            self.volume_pct as i16
        };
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
            #[cfg(feature = "std")]
            live_stream_pids: self.live_stream_pids.clone(),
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
                self.live_stream_pids = sess.live_stream_pids;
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
                self.live_stream_pids = None;
            }
        }
    }

    #[cfg(feature = "std")]
    fn kill_stream_pids(pids: &std::sync::Arc<std::sync::Mutex<Vec<u32>>>) {
        if let Ok(mut list) = pids.lock() {
            list.clear();
        }
    }

    #[cfg(feature = "std")]
    pub fn stop_media_for_tab(&mut self, tab_id: usize) {
        if let Some(sess) = self.tab_media.remove(&tab_id) {
            if let Some(ref stop) = sess.live_stream_stop {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(ref pids) = sess.live_stream_pids {
                Self::kill_stream_pids(pids);
            }
        }
        if self.tab_mgr.active_tab().id == tab_id {
            if let Some(ref stop) = self.live_stream_stop {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(ref pids) = self.live_stream_pids {
                Self::kill_stream_pids(pids);
            }
            self.live_stream_stop = None;
            self.live_stream_paused = None;
            self.live_stream_frame = None;
            self.live_stream_dims = None;
            self.live_stream_qualities = None;
            self.live_stream_volume = None;
            self.live_stream_clock_ms = None;
            self.live_stream_pids = None;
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
                let eff = if sess.video_muted {
                    0
                } else {
                    sess.volume_pct.min(100)
                };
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
                } else if sess.playback_frame % 10 == 0
                    && sess.playback_sec < sess.playback_total_sec
                {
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
                    if self.playback_frame.is_multiple_of(10)
                        && self.playback_sec < self.playback_total_sec
                    {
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

        #[cfg(feature = "std")]
        if let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() {
            let updated_dom = if let Ok(mut s) = js_sess.0.try_borrow_mut() {
                let prev_mut = s.dom_mutations();
                s.tick(16);
                if s.dom_mutations() != prev_mut {
                    Some(s.export_dom_tree())
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(dom) = updated_dom {
                let tab = self.tab_mgr.active_tab_mut();
                tab.live_dom = Some(dom);
                tab.dom_version = tab.dom_version.wrapping_add(1);
                need_html_refresh = true;
                changed = true;
            }
            if let Some((mw, mh, margb)) =
                aero_engine::js::latest_mse_video_frame((self.playback_sec as u64) * 1000)
            {
                if self.live_stream_frame.is_none() {
                    self.live_stream_frame = Some(std::sync::Arc::new(std::sync::Mutex::new(None)));
                }
                if self.live_stream_dims.is_none() {
                    self.live_stream_dims = Some(std::sync::Arc::new(std::sync::Mutex::new((
                        mw as usize,
                        mh as usize,
                    ))));
                }
                if let Some(ref d_arc) = self.live_stream_dims {
                    if let Ok(mut dg) = d_arc.lock() {
                        *dg = (mw as usize, mh as usize);
                    }
                }
                if let Some(ref f_arc) = self.live_stream_frame {
                    if let Ok(mut fg) = f_arc.lock() {
                        *fg = Some(margb);
                        changed = true;
                    }
                }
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

    /// Returns a tab's live DOM tree if hydrated, avoiding HTML re-parsing.
    fn tab_dom_node(tab: &Tab) -> aero_engine::dom::Node {
        tab.live_dom
            .clone()
            .unwrap_or_else(|| HtmlParser::parse(&tab.html_source))
    }

    /// Dispatches a DOM event into the active tab's persistent `JsTabSession` and syncs any DOM updates.
    #[cfg(feature = "std")]
    pub fn dispatch_active_js_event(&mut self, element_id: &str, event_type: &str) -> bool {
        let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() else {
            return false;
        };
        let (handled, updated_dom) = {
            let Ok(mut s) = js_sess.0.try_borrow_mut() else {
                return false;
            };
            let prev_mut = s.dom_mutations();
            let handled = s.dispatch_event(element_id, event_type);
            s.tick(16);
            let dom = if s.dom_mutations() != prev_mut {
                Some(s.export_dom_tree())
            } else {
                None
            };
            (handled, dom)
        };
        if let Some(dom) = updated_dom {
            let tab = self.tab_mgr.active_tab_mut();
            tab.live_dom = Some(dom);
            tab.dom_version = tab.dom_version.wrapping_add(1);
            self.refresh_current_page();
        }
        handled
    }

    /// Calculates the layout geometry for the webpage viewport and DevTools panel based on dock side.
    pub fn layout_geometry(&self, width: usize, height: usize) -> LayoutGeometry {
        let chrome_h = self.chrome_height();
        let sb_w = if self.sidebar_mode == SidebarMode::On {
            44
        } else {
            0
        };
        let avail_w = width.saturating_sub(sb_w);
        if !self.devtools.is_open {
            return LayoutGeometry {
                vp_x: sb_w,
                vp_y: chrome_h,
                vp_w: avail_w,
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
                    vp_x: sb_w,
                    vp_y: chrome_h,
                    vp_w: avail_w,
                    vp_h,
                    dt_x: sb_w as i32,
                    dt_y,
                    dt_w: avail_w as i32,
                    dt_h,
                }
            }
            DockSide::Right => {
                let max_w = (avail_w.saturating_sub(180) as i32).max(260);
                let dt_w = self.devtools.panel_width.clamp(260, max_w);
                let vp_w = avail_w.saturating_sub(dt_w as usize);
                let dt_x = (width as i32) - dt_w;
                let dt_h = (height.saturating_sub(chrome_h)) as i32;
                LayoutGeometry {
                    vp_x: sb_w,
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
                let max_w = (avail_w.saturating_sub(180) as i32).max(260);
                let dt_w = self.devtools.panel_width.clamp(260, max_w);
                let vp_w = avail_w.saturating_sub(dt_w as usize);
                let dt_h = (height.saturating_sub(chrome_h)) as i32;
                LayoutGeometry {
                    vp_x: sb_w + dt_w as usize,
                    vp_y: chrome_h,
                    vp_w,
                    vp_h: height.saturating_sub(chrome_h),
                    dt_x: sb_w as i32,
                    dt_y: chrome_h as i32,
                    dt_w,
                    dt_h,
                }
            }
            DockSide::Undocked => {
                let dt_w = self
                    .devtools
                    .undocked_w
                    .clamp(360, (width as i32 - 40).max(360));
                let dt_h = self
                    .devtools
                    .undocked_h
                    .clamp(240, (height as i32 - chrome_h as i32 - 40).max(240));
                let dt_x = self
                    .devtools
                    .undocked_x
                    .clamp(20, (width as i32 - dt_w - 20).max(20));
                let dt_y = self.devtools.undocked_y.clamp(
                    chrome_h as i32 + 10,
                    (height as i32 - dt_h - 20).max(chrome_h as i32 + 10),
                );
                LayoutGeometry {
                    vp_x: sb_w,
                    vp_y: chrome_h,
                    vp_w: avail_w,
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
                if x >= geo.dt_x + geo.dt_w - 14
                    && x <= geo.dt_x + geo.dt_w
                    && y >= geo.dt_y + geo.dt_h - 14
                    && y <= geo.dt_y + geo.dt_h
                {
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

        let chrome_h = TOTAL_CHROME_HEIGHT;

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
                self.devtools.undocked_x =
                    (x - self.devtools.drag_start_x).clamp(0, (width as i32 - 100).max(0));
                self.devtools.undocked_y = (y - self.devtools.drag_start_y)
                    .clamp(chrome_h, (height as i32 - 80).max(chrome_h));
                true
            }
            DevToolsDragMode::ResizeUndockedCorner => {
                let new_w = x - self.devtools.undocked_x;
                let new_h = y - self.devtools.undocked_y;
                self.devtools.undocked_w = new_w.clamp(360, (width as i32 - 20).max(360));
                self.devtools.undocked_h =
                    new_h.clamp(240, (height as i32 - chrome_h - 20).max(240));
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

    pub fn new_private_tab(&mut self, is_tor: bool) {
        self.save_active_media_session();
        let idx = self.tab_mgr.add_tab("about:newtab", &self.shields.stats);
        self.tab_mgr.tabs[idx].is_private = true;
        self.tab_mgr.tabs[idx].is_tor = is_tor;
        self.tab_mgr.tabs[idx].title = if is_tor {
            "Private (Tor)".to_owned()
        } else {
            "Private Tab".to_owned()
        };
        self.restore_active_media_session();
        self.sync_tab_audio_indicators();
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = false;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        self.omnibox_focused = false;
        self.page_input_focused = false;
    }

    pub fn open_bookmark_dialog(&mut self) {
        let cur_url = self.active_tab().url.clone();
        let cur_title = self.active_tab().title.clone();
        if let Some((saved_title, fidx)) = self.bookmarks.find_bookmark_location(&cur_url) {
            self.bookmark_dialog_title = saved_title;
            self.bookmark_dialog_folder_idx = fidx;
        } else {
            self.bookmark_dialog_title = if cur_title.is_empty() {
                cur_url.clone()
            } else {
                cur_title
            };
            self.bookmark_dialog_folder_idx = None;
        }
        self.bookmark_dialog_url = cur_url;
        self.bookmark_dialog_open = true;
        self.bookmark_dialog_input_focused = true;
        self.show_main_menu = false;
        self.active_submenu = MenuSubmenuKind::None;
        self.show_more_tools_submenu = false;
        self.open_bookmark_folder = None;
    }

    pub fn save_active_page_to_downloads(&mut self) -> String {
        let title = self.active_tab().title.clone();
        let url = self.active_tab().url.clone();
        let html = self.active_tab().html_source.clone();
        let slug: String = title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .take(36)
            .collect();
        let fname = format!("{}.html", if slug.is_empty() { "aero_page" } else { &slug });
        #[cfg(feature = "std")]
        if !cfg!(test) {
            if let Some(home) = std::env::var_os("HOME") {
                let dir = std::path::PathBuf::from(home).join("Downloads");
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::fs::write(dir.join(&fname), html);
            }
        }
        self.saved_files.insert(0, (fname.clone(), url));
        fname
    }

    pub fn find_match_count(&self) -> usize {
        let q = self.find_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return 0;
        }
        self.active_tab()
            .html_source
            .to_ascii_lowercase()
            .matches(&q)
            .count()
    }

    /// Navigates the current active tab to a new URL (handling dynamic `about:*` actions & history).
    pub fn navigate(&mut self, url: &str) {
        // Handle dynamic interactive action URLs cleanly before navigation
        if url.starts_with("about:bookmarks?") {
            if let Some(rm) = url.split("remove=").nth(1) {
                self.bookmarks.remove_bookmark_url(rm);
            } else if let Some(pair) = url.split("rm_item=").nth(1) {
                let mut parts = pair.split(':');
                if let (Some(fi), Some(ci)) = (
                    parts.next().and_then(|s| s.parse().ok()),
                    parts.next().and_then(|s| s.parse().ok()),
                ) {
                    self.bookmarks.remove_item_at(Some(fi), ci);
                }
            } else if let Some(fi) = url
                .split("rm_folder=")
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
            {
                self.bookmarks.remove_item_at(None, fi);
            } else if url.contains("add_current=1") {
                let t = self.last_non_internal_title.clone();
                let u = self.last_non_internal_url.clone();
                self.bookmarks.add_bookmark(&t, &u, None);
            } else if url.contains("new_folder=1") {
                let n = self.bookmarks.folder_names().len() + 1;
                self.bookmarks.add_folder(&format!("Folder {}", n));
            }
            self.tab_mgr.active_tab_mut().url = "about:bookmarks".to_owned();
            self.omnibox_text = "about:bookmarks".to_owned();
            self.refresh_current_page();
            return;
        }
        if url.starts_with("about:history?") {
            if url.contains("clear=1") {
                self.history_entries.clear();
            } else if let Some(idx) = url
                .split("rm=")
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
            {
                if idx < self.history_entries.len() {
                    self.history_entries.remove(idx);
                }
            }
            self.save_history_wal();
            self.tab_mgr.active_tab_mut().url = "about:history".to_owned();
            self.omnibox_text = "about:history".to_owned();
            self.refresh_current_page();
            return;
        }
        if url == "about:downloads?clear=1" {
            self.saved_files.clear();
            self.vortex.status_text = None;
            self.tab_mgr.active_tab_mut().url = "about:downloads".to_owned();
            self.omnibox_text = "about:downloads".to_owned();
            self.refresh_current_page();
            return;
        }
        if url.starts_with("about:passwords?") {
            if url.contains("add=1") {
                let host = Url::parse(&self.last_non_internal_url)
                    .map(|u| u.host)
                    .unwrap_or_else(|| "example.com".to_owned());
                self.saved_passwords.push((
                    host,
                    "user@aero.dev".to_owned(),
                    "••••••••••••".to_owned(),
                ));
            } else if let Some(idx) = url
                .split("rm=")
                .nth(1)
                .and_then(|s| s.parse::<usize>().ok())
            {
                if idx < self.saved_passwords.len() {
                    self.saved_passwords.remove(idx);
                }
            }
            self.tab_mgr.active_tab_mut().url = "about:passwords".to_owned();
            self.omnibox_text = "about:passwords".to_owned();
            self.refresh_current_page();
            return;
        }
        if let Some(idx) = url
            .strip_prefix("about:extensions?toggle=")
            .and_then(|s| s.parse::<usize>().ok())
        {
            if let Some(ext) = self.extensions_list.get_mut(idx) {
                ext.2 = !ext.2;
            }
            self.tab_mgr.active_tab_mut().url = "about:extensions".to_owned();
            self.omnibox_text = "about:extensions".to_owned();
            self.refresh_current_page();
            return;
        }
        if url == "about:logout" || url == "about:signout" {
            self.logout_clear_cookies();
            self.navigate("https://www.youtube.com");
            return;
        }
        if url == "about:clear-data?confirm=1" {
            self.history_entries.clear();
            self.save_history_wal();
            self.yt_search_history.clear();
            self.saved_files.clear();
            self.logout_clear_cookies();
            self.vortex.status_text = None;
            self.tab_mgr.active_tab_mut().url = "about:clear-data".to_owned();
            self.omnibox_text = "about:clear-data".to_owned();
            self.refresh_current_page();
            return;
        }
        if url == "about:print?save=1" {
            self.save_active_page_to_downloads();
            self.navigate("about:downloads");
            return;
        }
        if let Some(idx) = url
            .strip_prefix("about:task-manager?kill=")
            .and_then(|s| s.parse::<usize>().ok())
        {
            self.close_tab_at(idx);
            self.tab_mgr.active_tab_mut().url = "about:task-manager".to_owned();
            self.omnibox_text = "about:task-manager".to_owned();
            self.refresh_current_page();
            return;
        }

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
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        #[cfg(feature = "std")]
        {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            self.tab_mgr.active_tab_mut().navigate_with_cookies(
                &target_url,
                &self.shields.stats,
                jar_opt,
                path_opt,
            );
            self.sync_cookie_jar();
        }
        #[cfg(not(feature = "std"))]
        self.tab_mgr
            .navigate_active(&target_url, &self.shields.stats);
        let new_title = self.tab_mgr.active_tab().title.clone();
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        if !target_url.starts_with("about:") {
            self.last_non_internal_url = target_url.clone();
            self.last_non_internal_title = new_title.clone();
            if !is_priv {
                self.history_entries.retain(|(_, u)| u != &target_url);
                self.history_entries
                    .insert(0, (new_title, target_url.clone()));
                self.history_entries.truncate(50);
                self.save_history_wal();
            }
        }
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
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        let stats = self.shields.stats;
        #[cfg(feature = "std")]
        let res = {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            self.tab_mgr
                .active_tab_mut()
                .go_back_with_cookies(&stats, jar_opt, path_opt)
        };
        #[cfg(not(feature = "std"))]
        let res = self.tab_mgr.active_tab_mut().go_back(&stats);
        if res {
            self.sync_cookie_jar();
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
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        let stats = self.shields.stats;
        #[cfg(feature = "std")]
        let res = {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            self.tab_mgr
                .active_tab_mut()
                .go_forward_with_cookies(&stats, jar_opt, path_opt)
        };
        #[cfg(not(feature = "std"))]
        let res = self.tab_mgr.active_tab_mut().go_forward(&stats);
        if res {
            self.sync_cookie_jar();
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

        // Active modal/menu popovers get pointer/text cursor cleanly
        if self.bookmark_dialog_open {
            let right_actions_w = 270;
            let omni_w = (w - 112 - right_actions_w).max(220);
            let star_x = 112 + omni_w - 20;
            let dlg_x = (star_x - 340 + 30).clamp(12, w - 352);
            let dlg_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT + 2;
            if x >= dlg_x && x < dlg_x + 340 && y >= dlg_y && y < dlg_y + 196 {
                if x >= dlg_x + 76 && y >= dlg_y + 42 && y <= dlg_y + 70 {
                    return AeroCursor::Text;
                }
                return AeroCursor::Pointer;
            }
        }
        if self.bookmark_context_menu.is_some()
            || self.show_main_menu
            || self.open_bookmark_folder.is_some()
            || self.show_shields_flyout
            || self.quick_overlay.is_some()
        {
            return AeroCursor::Pointer;
        }

        match hit_test_chrome_with_opts(
            x,
            y,
            width,
            &self.tab_mgr,
            &self.bookmarks,
            self.show_bookmarks_bar,
        ) {
            ChromeClickTarget::OmniboxFocus => return AeroCursor::Text,
            ChromeClickTarget::BookmarkStar => return AeroCursor::Pointer,
            ChromeClickTarget::None | ChromeClickTarget::WindowDrag => {}
            _ => return AeroCursor::Pointer,
        }

        let chrome_h = self.chrome_height() as i32;
        if self.sidebar_mode == SidebarMode::On && (0..44).contains(&x) && y >= chrome_h {
            return AeroCursor::Pointer;
        }

        if y >= chrome_h {
            let vy = y - chrome_h;
            let geo = self.layout_geometry(width, height);
            let vp_w = geo.vp_w as i32;
            let active_url = self.active_tab().url.as_str();
            if active_url.contains("youtube.com") || active_url.contains("youtube") {
                if self.video_fullscreen
                    && (active_url.contains("watch?v=") || active_url.contains("/watch"))
                {
                    return AeroCursor::Pointer;
                }
                let sc_x = ((vp_w - 540).max(400) / 2).min(240.max((vp_w - 540) / 2));
                if vy <= 52 {
                    if x >= 10 && x <= sc_x.min(220) {
                        // Hamburger toggle & YouTube Logo -> hand cursor!
                        return AeroCursor::Pointer;
                    }
                    if x > sc_x.min(220) && x <= sc_x + 434 {
                        return AeroCursor::Text;
                    }
                    if x > sc_x + 434 && x <= sc_x + 548 {
                        return AeroCursor::Pointer;
                    }
                    if x >= (vp_w - 140).max(800) {
                        return AeroCursor::Pointer;
                    }
                    return AeroCursor::Default;
                }
                if active_url.contains("watch?v=") || active_url.contains("/watch") {
                    let scroll_i = self.active_tab().scroll_y as i32;
                    let pw = (vp_w - 410).max(320);
                    let stage_y = 69 - scroll_i;
                    let ctrl_y = stage_y + 410 + 6;
                    // Stage + Scrubber + Control bar + Action pills + Desc box
                    if x >= 24 && x <= 24 + pw && vy >= stage_y && vy <= ctrl_y + 180 {
                        return AeroCursor::Pointer;
                    }
                    // Up Next column
                    if x > 24 + pw + 12 && vy >= 80 {
                        return AeroCursor::Pointer;
                    }
                } else {
                    // Home / Search / Clean: sidebar & content cards/chips
                    if x <= 200 && vy >= 53 {
                        return AeroCursor::Pointer;
                    }
                }
            }
            if let Some(ref dl) = self.cached_display_list {
                let y_doc = vy as f32 + self.active_tab().scroll_y;
                if let Some(action) = dl.hit_test_action((x - geo.vp_x as i32).max(0) as f32, y_doc)
                {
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
        let target = hit_test_chrome_with_opts(
            x,
            y,
            width,
            &self.tab_mgr,
            &self.bookmarks,
            self.show_bookmarks_bar,
        );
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

    /// Handles right mouse button clicks (e.g. Brave-style Bookmarks Bar link/folder context menu).
    pub fn handle_right_click(&mut self, x: i32, y: i32, width: usize, _height: usize) -> bool {
        self.show_main_menu = false;
        self.show_more_tools_submenu = false;
        self.active_submenu = MenuSubmenuKind::None;
        self.open_bookmark_folder = None;
        self.bookmark_dialog_open = false;

        if self.show_bookmarks_bar {
            let bm_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT;
            if y >= bm_y && y < bm_y + BOOKMARKS_HEIGHT {
                let w = width as i32;
                let all_bm_x = w - 118;
                let last_idx = self.bookmarks.items.len().saturating_sub(1);
                let mut item_idx: Option<usize> = None;
                let mut is_folder = false;
                let mut folder_link_count = 0usize;

                if x >= all_bm_x && !self.bookmarks.items.is_empty() {
                    item_idx = Some(last_idx);
                    is_folder = true;
                    folder_link_count = self.bookmarks.items[last_idx]
                        .children()
                        .map(|c| c.len())
                        .unwrap_or(0);
                } else {
                    let mut bm_x = 12;
                    for (idx, bm) in self.bookmarks.items.iter().enumerate() {
                        if idx == last_idx {
                            continue;
                        }
                        let item_w = (bm.title().len() * 8) as i32 + 28;
                        if x >= bm_x && x < bm_x + item_w {
                            item_idx = Some(idx);
                            is_folder = bm.is_folder();
                            folder_link_count = bm
                                .children()
                                .map(|c| c.iter().filter(|k| k.url().is_some()).count())
                                .unwrap_or(0);
                            break;
                        }
                        bm_x += item_w;
                    }
                }

                self.bookmark_context_menu = Some(BookmarkContextMenuState {
                    x,
                    y,
                    item_idx,
                    is_folder,
                    folder_link_count,
                });
                return true;
            }
        }
        if self.bookmark_context_menu.is_some() {
            self.bookmark_context_menu = None;
            return true;
        }
        false
    }

    /// Handles mouse clicks at `(x, y)` inside the browser window.
    pub fn handle_click(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
        let w = width as i32;
        let h = height as i32;

        // 00. Bookmark Right-Click Context Menu Handling (Image 1 & Image 3)
        if let Some(ctx) = self.bookmark_context_menu.clone() {
            let menu_w = 248;
            let item_h = 24;
            let is_empty_bar = ctx.item_idx.is_none();
            let menu_h = if is_empty_bar { 176 } else { 418 };
            let mx = ctx.x.clamp(8, (w - menu_w - 8).max(8));
            let my = ctx.y.clamp(
                TAB_STRIP_HEIGHT + 4,
                (h - menu_h - 8).max(TAB_STRIP_HEIGHT + 4),
            );

            if x >= mx && x < mx + menu_w && y >= my && y < my + menu_h {
                let mut cy = my + 8;
                self.bookmark_context_menu = None;

                if let Some(idx) = ctx.item_idx {
                    let target_item = self.bookmarks.items.get(idx).cloned();
                    // Row 1: Open in new tab / Open all (N)
                    if y >= cy && y < cy + item_h {
                        if let Some(item) = target_item {
                            if let Some(u) = item.url() {
                                self.new_tab(u);
                            } else if let Some(children) = item.children() {
                                for c in children {
                                    if let Some(cu) = c.url() {
                                        self.new_tab(cu);
                                    }
                                }
                            }
                        }
                        return true;
                    }
                    cy += item_h;
                    // Row 2: Open in new window / Open all (N) in new window
                    if y >= cy && y < cy + item_h {
                        self.pending_window_action = Some(WindowAction::NewWindow);
                        return true;
                    }
                    cy += item_h;
                    // Row 3: Open in Private window / Open all (N) in Private window
                    if y >= cy && y < cy + item_h {
                        if let Some(item) = target_item {
                            if let Some(u) = item.url() {
                                self.new_private_tab(false);
                                self.navigate(u);
                            } else if let Some(children) = item.children() {
                                for c in children {
                                    if let Some(cu) = c.url() {
                                        self.new_private_tab(false);
                                        self.navigate(cu);
                                    }
                                }
                            }
                        }
                        return true;
                    }
                    cy += item_h + 7;
                    // Row 4: Edit... (Link) / Rename... (Folder)
                    if y >= cy && y < cy + item_h {
                        if ctx.is_folder {
                            self.quick_overlay = Some(QuickOverlayMode::RenameFolder(idx));
                            self.quick_overlay_query = self
                                .bookmarks
                                .items
                                .get(idx)
                                .map(|b| b.title().to_owned())
                                .unwrap_or_default();
                        } else if let Some(BookmarkItem::Link { title, url, .. }) = target_item {
                            self.bookmark_dialog_title = title;
                            self.bookmark_dialog_url = url;
                            self.bookmark_dialog_folder_idx = None;
                            self.bookmark_dialog_open = true;
                            self.bookmark_dialog_input_focused = true;
                        }
                        return true;
                    }
                    cy += item_h + 7;
                    // Row 5: Cut
                    if y >= cy && y < cy + item_h {
                        if let Some(item) = target_item {
                            self.bookmark_clipboard = Some(item);
                            self.bookmarks.remove_item_at(None, idx);
                        }
                        return true;
                    }
                    cy += item_h;
                    // Row 6: Copy
                    if y >= cy && y < cy + item_h {
                        if let Some(item) = target_item {
                            self.bookmark_clipboard = Some(item);
                        }
                        return true;
                    }
                    cy += item_h;
                    // Row 7: Paste
                    if y >= cy && y < cy + item_h {
                        if let Some(clip) = self.bookmark_clipboard.clone() {
                            let dest = if ctx.is_folder { Some(idx) } else { None };
                            self.bookmarks.insert_cloned_item(dest, clip);
                        }
                        return true;
                    }
                    cy += item_h + 7;
                    // Row 8: Delete
                    if y >= cy && y < cy + item_h {
                        self.bookmarks.remove_item_at(None, idx);
                        return true;
                    }
                    cy += item_h + 7;
                } else if self.bookmark_clipboard.is_some() {
                    if y >= cy && y < cy + item_h {
                        if let Some(clip) = self.bookmark_clipboard.clone() {
                            self.bookmarks.insert_cloned_item(None, clip);
                        }
                        return true;
                    }
                    cy += item_h;
                }

                // Common bottom section: Add page..., Add folder..., Open bookmarks manager, Show bookmark bar, Show all bookmarks button
                if y >= cy && y < cy + item_h {
                    self.open_bookmark_dialog();
                    if ctx.is_folder {
                        self.bookmark_dialog_folder_idx = ctx.item_idx;
                    }
                    return true;
                }
                cy += item_h;
                if y >= cy && y < cy + item_h {
                    let n = self.bookmarks.folder_names().len() + 1;
                    let fidx = self.bookmarks.add_folder(&format!("Folder {}", n));
                    self.quick_overlay = Some(QuickOverlayMode::RenameFolder(fidx));
                    self.quick_overlay_query = format!("Folder {}", n);
                    return true;
                }
                cy += item_h + 7;
                if y >= cy && y < cy + item_h {
                    self.navigate("about:bookmarks");
                    return true;
                }
                cy += item_h;
                if y >= cy && y < cy + item_h {
                    self.show_bookmarks_bar = !self.show_bookmarks_bar;
                    return true;
                }
                cy += item_h;
                if y >= cy && y < cy + item_h {
                    self.show_all_bookmarks_btn = !self.show_all_bookmarks_btn;
                    return true;
                }
                return true;
            } else {
                self.bookmark_context_menu = None;
            }
        }

        // 0A. Bookmark Star Dialog Click Handling (if open)
        if self.bookmark_dialog_open {
            let dlg_w = 340;
            let dlg_h = 196;
            let right_actions_w = 270;
            let omni_w = (w - 112 - right_actions_w).max(220);
            let star_x = 112 + omni_w - 20;
            let dlg_x = (star_x - dlg_w + 30).clamp(12, w - dlg_w - 12);
            let dlg_y = TAB_STRIP_HEIGHT + NAVBAR_HEIGHT + 2;

            if x >= dlg_x && x < dlg_x + dlg_w && y >= dlg_y && y < dlg_y + dlg_h {
                if y >= dlg_y + 40 && y <= dlg_y + 72 && x >= dlg_x + 76 {
                    self.bookmark_dialog_input_focused = true;
                    return true;
                }
                if y >= dlg_y + 82 && y <= dlg_y + 114 && x >= dlg_x + 76 {
                    // Cycle target folder: Bookmarks Bar (None) -> folder 0..N
                    let folder_count = self.bookmarks.folder_names().len();
                    self.bookmark_dialog_folder_idx = match self.bookmark_dialog_folder_idx {
                        None if folder_count > 0 => Some(0),
                        Some(i) if i + 1 < folder_count => Some(i + 1),
                        _ => None,
                    };
                    self.bookmark_dialog_input_focused = false;
                    return true;
                }
                if y >= dlg_y + 142 && y <= dlg_y + 178 {
                    if x >= dlg_x + 16 && x < dlg_x + 100 {
                        // More... -> Bookmarks Manager
                        self.bookmark_dialog_open = false;
                        self.navigate("about:bookmarks");
                        return true;
                    } else if x >= dlg_x + 164 && x < dlg_x + 246 {
                        // Remove
                        let url = self.bookmark_dialog_url.clone();
                        self.bookmarks.remove_bookmark_url(&url);
                        self.bookmark_dialog_open = false;
                        return true;
                    } else if x >= dlg_x + 250 {
                        // Done
                        let url = self.bookmark_dialog_url.clone();
                        let title = self.bookmark_dialog_title.clone();
                        let fidx = self.bookmark_dialog_folder_idx;
                        self.bookmarks.update_bookmark(&url, &title, fidx);
                        self.bookmark_dialog_open = false;
                        return true;
                    }
                }
                return true;
            } else {
                self.bookmark_dialog_open = false;
                self.bookmark_dialog_input_focused = false;
            }
        }

        // 0B. Quick Overlay (Tab Search / Quick Commands / Name Window)
        if let Some(mode) = self.quick_overlay {
            let ov_w = 460;
            let ov_x = (w - ov_w) / 2;
            let ov_y = TOTAL_CHROME_HEIGHT + 24;
            let ov_h = 310;
            if x >= ov_x && x < ov_x + ov_w && y >= ov_y && y < ov_y + ov_h {
                let row_y = y - (ov_y + 74);
                if row_y >= 0 {
                    let row_idx = (row_y / 32) as usize;
                    match mode {
                        QuickOverlayMode::TabSearch => {
                            if row_idx < self.tab_mgr.tabs.len() {
                                self.switch_to_tab(row_idx);
                                self.quick_overlay = None;
                                return true;
                            }
                        }
                        QuickOverlayMode::QuickCommands => {
                            let cmds = [
                                "about:bookmarks",
                                "about:history",
                                "about:downloads",
                                "about:extensions",
                                "about:task-manager",
                                "about:performance",
                                "about:help",
                            ];
                            if let Some(&target) = cmds.get(row_idx) {
                                self.quick_overlay = None;
                                self.navigate(target);
                                return true;
                            }
                        }
                        QuickOverlayMode::NameWindow => {
                            self.window_title_override = self.quick_overlay_query.trim().to_owned();
                            self.quick_overlay = None;
                            return true;
                        }
                        QuickOverlayMode::RenameFolder(fidx) => {
                            let new_name = self.quick_overlay_query.clone();
                            self.bookmarks.rename_folder(fidx, &new_name);
                            self.quick_overlay = None;
                            return true;
                        }
                    }
                }
                return true;
            } else {
                self.quick_overlay = None;
            }
        }

        // 0C. Find-in-Page Bar (Ctrl+F)
        if self.find_bar_open {
            let top_y = self.chrome_height() as i32;
            let fb_w = 340;
            let fb_h = 38;
            let fb_x = w - fb_w - 20;
            let fb_y = top_y + 8;
            if x >= fb_x && x < fb_x + fb_w && y >= fb_y && y < fb_y + fb_h {
                if x >= fb_x + 296 {
                    self.find_bar_open = false;
                } else if x >= fb_x + 264 {
                    let total = self.find_match_count().max(1);
                    self.find_match_idx = (self.find_match_idx + 1) % total;
                    self.handle_scroll(120.0);
                } else if x >= fb_x + 236 {
                    let total = self.find_match_count().max(1);
                    self.find_match_idx = if self.find_match_idx == 0 {
                        total - 1
                    } else {
                        self.find_match_idx - 1
                    };
                    self.handle_scroll(-120.0);
                }
                return true;
            }
        }

        // 0D. Left Quick-Access Sidebar (when SidebarMode::On)
        let top_y = self.chrome_height() as i32;
        if self.sidebar_mode == SidebarMode::On && (0..44).contains(&x) && y >= top_y {
            let idx = ((y - top_y - 12) / 44).max(0) as usize;
            let targets = [
                "about:bookmarks",
                "about:history",
                "about:downloads",
                "about:extensions",
                "about:ai",
                "about:shields",
            ];
            if let Some(&target) = targets.get(idx) {
                self.navigate(target);
                return true;
            }
        }

        // 1A. Bookmarks Submenu Flyout
        if self.active_submenu == MenuSubmenuKind::Bookmarks {
            let sub_w = 270;
            let sub_h = 114;
            let sub_x = (w - 350 - 12) - sub_w - 4;
            let sub_y = TOTAL_CHROME_HEIGHT + 216;
            if x >= sub_x && x < sub_x + sub_w && y >= sub_y && y < sub_y + sub_h {
                let rel_y = y - sub_y - 8;
                if (0..24).contains(&rel_y) {
                    self.open_bookmark_dialog();
                } else if (24..48).contains(&rel_y) {
                    let fidx = self.bookmarks.add_folder("Saved Tabs");
                    let tabs: Vec<(String, String)> = self
                        .tab_mgr
                        .tabs
                        .iter()
                        .map(|t| (t.title.clone(), t.url.clone()))
                        .collect();
                    for (t, u) in tabs {
                        self.bookmarks.add_bookmark(&t, &u, Some(fidx));
                    }
                    self.show_main_menu = false;
                    self.active_submenu = MenuSubmenuKind::None;
                } else if (48..72).contains(&rel_y) {
                    self.show_bookmarks_bar = !self.show_bookmarks_bar;
                    self.show_main_menu = false;
                    self.active_submenu = MenuSubmenuKind::None;
                } else if rel_y >= 72 {
                    self.show_main_menu = false;
                    self.active_submenu = MenuSubmenuKind::None;
                    self.navigate("about:bookmarks");
                }
                return true;
            }
        }

        // 1B. Save & Share Submenu Flyout
        if self.active_submenu == MenuSubmenuKind::SaveShare {
            let sub_w = 240;
            let sub_h = 90;
            let sub_x = (w - 350 - 12) - sub_w - 4;
            let sub_y = TOTAL_CHROME_HEIGHT + 408;
            if x >= sub_x && x < sub_x + sub_w && y >= sub_y && y < sub_y + sub_h {
                let rel_y = y - sub_y - 8;
                self.show_main_menu = false;
                self.active_submenu = MenuSubmenuKind::None;
                if (0..24).contains(&rel_y) {
                    self.save_active_page_to_downloads();
                    self.navigate("about:downloads");
                } else if (24..48).contains(&rel_y) {
                    self.clipboard_text = self.active_tab().url.clone();
                } else {
                    self.clipboard_text = self.active_tab().url.clone();
                    self.navigate(&format!(
                        "about:ai?q={}",
                        self.active_tab().title.replace(' ', "+")
                    ));
                }
                return true;
            }
        }

        // 1. More Tools Submenu Click Handling (ALL items dynamic!)
        if self.show_more_tools_submenu || self.active_submenu == MenuSubmenuKind::MoreTools {
            let sub_w = 260;
            let sub_h = 330;
            let main_menu_w = 350;
            let menu_x = w - main_menu_w - 12;
            let sub_x = menu_x - sub_w - 4;
            let sub_y = TOTAL_CHROME_HEIGHT + 236;

            if x >= sub_x && x < sub_x + sub_w && y >= sub_y && y < sub_y + sub_h {
                let rel_y = y - sub_y - 8;
                self.show_main_menu = false;
                self.show_more_tools_submenu = false;
                self.active_submenu = MenuSubmenuKind::None;
                if (0..24).contains(&rel_y) {
                    self.active_profile = "Profile 2".to_owned();
                } else if (24..48).contains(&rel_y) {
                    self.active_profile = "Guest".to_owned();
                } else if (55..79).contains(&rel_y) {
                    self.navigate("about:sync");
                } else if (86..110).contains(&rel_y) {
                    self.quick_overlay = Some(QuickOverlayMode::TabSearch);
                    self.quick_overlay_query.clear();
                } else if (110..134).contains(&rel_y) {
                    self.quick_overlay = Some(QuickOverlayMode::NameWindow);
                    self.quick_overlay_query = self.window_title_override.clone();
                } else if (134..158).contains(&rel_y) {
                    self.quick_overlay = Some(QuickOverlayMode::QuickCommands);
                    self.quick_overlay_query.clear();
                } else if (158..182).contains(&rel_y) {
                    self.navigate("about:apps");
                } else if (182..206).contains(&rel_y) {
                    self.vertical_tabs = !self.vertical_tabs;
                } else if (213..237).contains(&rel_y) {
                    self.navigate("about:performance");
                } else if (237..261).contains(&rel_y) {
                    self.devtools.is_open = !self.devtools.is_open;
                } else if (261..285).contains(&rel_y) {
                    self.navigate("about:task-manager");
                }
                return true;
            } else {
                self.show_more_tools_submenu = false;
                if self.active_submenu == MenuSubmenuKind::MoreTools {
                    self.active_submenu = MenuSubmenuKind::None;
                }
            }
        }

        // 2. Main Menu Click Handling (ALL options dynamic except Settings!)
        if self.show_main_menu {
            let menu_w = 350;
            let menu_h = 574;
            let menu_x = w - menu_w - 12;
            let menu_y = TOTAL_CHROME_HEIGHT - 4;

            if x >= menu_x && x < menu_x + menu_w && y >= menu_y && y < menu_y + menu_h {
                let rel_y = y - menu_y - 8;
                if (0..24).contains(&rel_y) {
                    self.new_tab("about:newtab");
                    self.show_main_menu = false;
                    return true;
                } else if (24..48).contains(&rel_y) {
                    self.pending_window_action = Some(WindowAction::NewWindow);
                    self.show_main_menu = false;
                    return true;
                } else if (48..72).contains(&rel_y) {
                    self.new_private_tab(false);
                    self.show_main_menu = false;
                    return true;
                } else if (72..96).contains(&rel_y) {
                    self.new_private_tab(true);
                    self.show_main_menu = false;
                    return true;
                } else if (103..127).contains(&rel_y) {
                    self.navigate("about:ai");
                    self.show_main_menu = false;
                    return true;
                } else if (127..151).contains(&rel_y) {
                    self.navigate("about:wallet");
                    self.show_main_menu = false;
                    return true;
                } else if (158..182).contains(&rel_y) {
                    // Sidebar pill: On | Autohide | Off
                    let pill_x = menu_x + menu_w - 128;
                    if x >= pill_x && x < pill_x + 28 {
                        self.sidebar_mode = SidebarMode::On;
                    } else if x >= pill_x + 28 && x < pill_x + 80 {
                        self.sidebar_mode = SidebarMode::Autohide;
                    } else if x >= pill_x + 80 {
                        self.sidebar_mode = SidebarMode::Off;
                    }
                    return true;
                } else if (189..213).contains(&rel_y) {
                    self.navigate("about:passwords");
                    self.show_main_menu = false;
                    return true;
                } else if (213..237).contains(&rel_y) {
                    self.navigate("about:history");
                    self.show_main_menu = false;
                    return true;
                } else if (237..261).contains(&rel_y) {
                    // Bookmarks and lists > submenu
                    self.active_submenu = if self.active_submenu == MenuSubmenuKind::Bookmarks {
                        MenuSubmenuKind::None
                    } else {
                        MenuSubmenuKind::Bookmarks
                    };
                    self.show_more_tools_submenu = false;
                    return true;
                } else if (261..285).contains(&rel_y) {
                    self.navigate("about:downloads");
                    self.show_main_menu = false;
                    return true;
                } else if (285..309).contains(&rel_y) {
                    self.navigate("about:extensions");
                    self.show_main_menu = false;
                    return true;
                } else if (309..333).contains(&rel_y) {
                    self.navigate("about:clear-data");
                    self.show_main_menu = false;
                    return true;
                } else if (340..364).contains(&rel_y) {
                    // Zoom: - {zoom_pct}% + []
                    let zoom_x = menu_x + menu_w - 104;
                    if x >= zoom_x - 6 && x < zoom_x + 18 {
                        self.zoom_pct = self.zoom_pct.saturating_sub(10).max(50);
                    } else if x >= zoom_x + 54 && x < zoom_x + 78 {
                        self.zoom_pct = (self.zoom_pct + 10).min(200);
                    } else if x >= zoom_x + 78 {
                        self.pending_window_action = Some(WindowAction::ToggleFullscreen);
                        self.show_main_menu = false;
                    }
                    return true;
                } else if (371..395).contains(&rel_y) {
                    self.navigate("about:print");
                    self.show_main_menu = false;
                    return true;
                } else if (395..419).contains(&rel_y) {
                    self.find_bar_open = true;
                    self.show_main_menu = false;
                    return true;
                } else if (419..443).contains(&rel_y) {
                    self.active_submenu = if self.active_submenu == MenuSubmenuKind::SaveShare {
                        MenuSubmenuKind::None
                    } else {
                        MenuSubmenuKind::SaveShare
                    };
                    self.show_more_tools_submenu = false;
                    return true;
                } else if (443..467).contains(&rel_y) {
                    let next = !self.show_more_tools_submenu;
                    self.show_more_tools_submenu = next;
                    self.active_submenu = if next {
                        MenuSubmenuKind::MoreTools
                    } else {
                        MenuSubmenuKind::None
                    };
                    return true;
                } else if (474..498).contains(&rel_y) {
                    self.navigate("about:help");
                    self.show_main_menu = false;
                    return true;
                } else if (498..522).contains(&rel_y) {
                    // Settings (kept untouched as requested)
                    self.navigate("about:settings");
                    self.show_main_menu = false;
                    self.show_more_tools_submenu = false;
                    self.active_submenu = MenuSubmenuKind::None;
                    return true;
                } else if (522..546).contains(&rel_y) {
                    // Exit
                    self.show_main_menu = false;
                    self.active_submenu = MenuSubmenuKind::None;
                    self.pending_window_action = Some(WindowAction::Close);
                    return true;
                }
                return true;
            } else {
                self.show_main_menu = false;
                self.show_more_tools_submenu = false;
                self.active_submenu = MenuSubmenuKind::None;
            }
        }

        // 3. Clean Left-Click Bookmark Folder Dropdown Popover Handling (Image 2)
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
                let dd_y = self.chrome_height() as i32;
                let children_len = self.bookmarks.items[folder_idx]
                    .children()
                    .map(|c| c.len())
                    .unwrap_or(0);
                let rows = children_len.max(1);
                let item_h = 30;
                let dd_h = (rows as i32 * item_h) + 12;

                if x >= dd_x && x < dd_x + dd_w && y >= dd_y && y < dd_y + dd_h {
                    let clicked_idx = ((y - dd_y - 6) / item_h) as usize;
                    if clicked_idx < children_len {
                        let (target_opt, first_nested_url) = {
                            let child =
                                &self.bookmarks.items[folder_idx].children().unwrap()[clicked_idx];
                            let nested = child.children().and_then(|nc| {
                                nc.iter().find_map(|c| c.url().map(|u| u.to_owned()))
                            });
                            (child.url().map(|u| u.to_owned()), nested)
                        };
                        self.open_bookmark_folder = None;
                        if let Some(target_url) = target_opt.or(first_nested_url) {
                            self.navigate(&target_url);
                        }
                        return true;
                    }
                    self.open_bookmark_folder = None;
                    return true;
                } else {
                    self.open_bookmark_folder = None;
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

                if x >= toggle_x
                    && x < toggle_x + toggle_btn_w
                    && y >= toggle_y
                    && y < toggle_y + toggle_btn_h
                {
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
            let (dt_panel_x, dt_panel_y, dt_panel_w, dt_panel_h) = if self.devtools.dock_side
                == DockSide::Undocked
            {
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

            if x >= dt_panel_x
                && x < dt_panel_x + dt_panel_w
                && y >= dt_panel_y
                && y < dt_panel_y + dt_panel_h
            {
                let target = hit_test_devtools(
                    x,
                    y,
                    dt_panel_x,
                    dt_panel_y,
                    dt_panel_w,
                    dt_panel_h,
                    &self.devtools,
                );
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
        let target = hit_test_chrome_with_opts(
            x,
            y,
            width,
            &self.tab_mgr,
            &self.bookmarks,
            self.show_bookmarks_bar,
        );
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
                self.bookmark_dialog_open = false;
                self.refresh_current_page();
                true
            }
            ChromeClickTarget::BookmarkStar => {
                self.omnibox_focused = false;
                self.page_input_focused = false;
                self.open_bookmark_dialog();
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
                        let dom = self
                            .cached_dom
                            .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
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
                if active_url.starts_with("about:settings")
                    || active_url.starts_with("brave://settings")
                {
                    let vy = y - TOTAL_CHROME_HEIGHT;
                    if (20..=270).contains(&x) && (56..=56 + (17 * 32)).contains(&vy) {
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
                    if x >= search_x && x < search_x + 580 && (210..=270).contains(&y) {
                        self.omnibox_focused = true;
                        self.omnibox_text.clear();
                        return true;
                    }

                    // Click on Shortcuts Row
                    if (275..=370).contains(&y) {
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
                let show_floating_vortex = !(self.video_fullscreen
                    && active_url.contains("watch?v="))
                    && (self.active_tab().scroll_y < 40.0 || self.vortex.dropdown_open);
                if show_floating_vortex
                    && self
                        .vortex
                        .handle_click(x, y, &geo, &active_url, &page_title)
                {
                    return true;
                }

                // YouTube Interactive Navigation & Click Handling
                if active_url.contains("youtube.com") || active_url.contains("youtube") {
                    let vy = y - TOTAL_CHROME_HEIGHT;
                    let vx = x;
                    let sc_x = ((geo.vp_w as i32 - 540).max(400) / 2)
                        .min(240.max((geo.vp_w as i32 - 540) / 2));

                    // 1. YouTube Top Bar (vy: 0..52)
                    if (0..=52).contains(&vy) {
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
                            let url = format!(
                                "https://www.youtube.com/results?search_query={}",
                                q_owned.replace(' ', "+")
                            );
                            self.navigate(&url);
                            return true;
                        } else if vx > sc_x + 494 && vx <= sc_x + 548 {
                            // Mic button clicked!
                            self.page_input_focused = false;
                            self.navigate("https://www.youtube.com/results?search_query=music");
                            return true;
                        } else if vx >= (geo.vp_w as i32 - 140).max(800) {
                            // Sign in / Sign out pill
                            if self.has_youtube_session() {
                                self.logout_clear_cookies();
                                self.refresh_current_page();
                            } else {
                                self.navigate("https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fwww.youtube.com%2F");
                            }
                            return true;
                        }
                    }

                    // 2. Left Sidebar (vx: 0..200, vy: 53..600 on non-Watch pages)
                    let is_watch_url =
                        active_url.contains("watch?v=") || active_url.contains("/watch");
                    if !is_watch_url && (0..=200).contains(&vx) && vy >= 53 {
                        self.page_input_focused = false;
                        if let Some(HitAction::Link(href)) = self
                            .cached_display_list
                            .as_ref()
                            .and_then(|dl| {
                                dl.hit_test_action(x as f32, vy as f32 + self.active_tab().scroll_y)
                            })
                            .cloned()
                        {
                            self.navigate(&href);
                            return true;
                        }
                        if (53..=95).contains(&vy) {
                            self.navigate("https://www.youtube.com?feed=true");
                            return true;
                        } else if vy > 95 && vy <= 135 {
                            self.navigate("https://www.youtube.com/results?search_query=shorts");
                            return true;
                        } else if vy > 135 && vy <= 175 {
                            self.navigate(
                                "https://www.youtube.com/results?search_query=subscriptions",
                            );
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
                            (24, 69 - scroll_i, (vp_w - 410).max(320), 488)
                        };
                        let ctrl_y = stage_y + stage_h + 6;
                        let ctrl_h = 44;

                        // Brave-style YouTube Settings Gear & Quality Submenu hit-test
                        if self.quality_menu_open {
                            if self.settings_submenu_quality {
                                let q_count = self.available_qualities.len().clamp(1, 6) as i32;
                                let qm_w = 180;
                                let qm_h = 30 + q_count * 26 + 8;
                                let qm_x = (px + pw - qm_w - 72).max(px + 12);
                                let qm_y = (ctrl_y - qm_h - 6).max(8);
                                if vx >= qm_x
                                    && vx <= qm_x + qm_w
                                    && vy >= qm_y
                                    && vy <= qm_y + qm_h
                                {
                                    let row = vy - (qm_y + 30);
                                    if row < 0 {
                                        self.settings_submenu_quality = false;
                                        return true;
                                    }
                                    let idx = (row / 26) as usize;
                                    if let Some(q) = self.available_qualities.get(idx).cloned() {
                                        self.video_quality = q;
                                        self.quality_menu_open = false;
                                        self.settings_submenu_quality = false;
                                        let resume_sec = self.playback_sec;
                                        self.refresh_current_page();
                                        #[cfg(feature = "std")]
                                        self.start_live_video_stream_at(&active_url, resume_sec);
                                        return true;
                                    }
                                    return true;
                                }
                            } else {
                                let sm_w = 246;
                                let sm_h = 162;
                                let sm_x = (px + pw - sm_w - 60).max(px + 12);
                                let sm_y = (ctrl_y - sm_h - 6).max(8);
                                if vx >= sm_x
                                    && vx <= sm_x + sm_w
                                    && vy >= sm_y
                                    && vy <= sm_y + sm_h
                                {
                                    let rel_y = vy - (sm_y + 10);
                                    if rel_y >= 0 {
                                        match rel_y / 30 {
                                            0 => self.player_annotations = !self.player_annotations,
                                            1 => self.player_captions_on = !self.player_captions_on,
                                            2 => {
                                                self.sleep_timer_mins = match self.sleep_timer_mins
                                                {
                                                    0 => 15,
                                                    15 => 30,
                                                    30 => 60,
                                                    _ => 0,
                                                };
                                            }
                                            3 => {
                                                self.playback_speed_x100 =
                                                    match self.playback_speed_x100 {
                                                        50 => 75,
                                                        75 => 100,
                                                        100 => 125,
                                                        125 => 150,
                                                        150 => 200,
                                                        _ => 50,
                                                    };
                                            }
                                            4 => {
                                                self.settings_submenu_quality = true;
                                            }
                                            _ => {}
                                        }
                                    }
                                    return true;
                                }
                            }
                            self.quality_menu_open = false;
                            self.settings_submenu_quality = false;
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
                                let seek_sec =
                                    (ratio * self.playback_total_sec.max(1) as f32) as u32;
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
                                    let next_url =
                                        self.cached_display_list.as_ref().and_then(|dl| {
                                            dl.hit_regions.iter().find_map(|hr| match &hr.action {
                                                aero_engine::render::HitAction::Link(u)
                                                    if u.contains("watch?v=") =>
                                                {
                                                    Some(u.clone())
                                                }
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
                                let seek_sec =
                                    (ratio * self.playback_total_sec.max(1) as f32) as u32;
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
                                        Self::tab_dom_node(self.tab_mgr.active_tab())
                                    });
                                    if let Some(next_href) = dom
                                        .get_elements_by_tag_name("a")
                                        .into_iter()
                                        .filter_map(|a| {
                                            a.element_data()?.href().map(|s| s.to_owned())
                                        })
                                        .find(|h| h.contains("watch?v="))
                                    {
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
                                .and_then(|dl| {
                                    dl.hit_test_action(
                                        x as f32,
                                        vy as f32 + self.active_tab().scroll_y,
                                    )
                                })
                                .cloned()
                            {
                                self.navigate(&href);
                                return true;
                            }
                            let links: Vec<String> = {
                                let dom = self.cached_dom.get_or_insert_with(|| {
                                    Self::tab_dom_node(self.tab_mgr.active_tab())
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
                            if let Some(HitAction::Link(href)) = self
                                .cached_display_list
                                .as_ref()
                                .and_then(|dl| {
                                    dl.hit_test_action(
                                        x as f32,
                                        vy as f32 + self.active_tab().scroll_y,
                                    )
                                })
                                .cloned()
                            {
                                self.navigate(&href);
                                return true;
                            }
                            let links: Vec<String> = {
                                let dom = self.cached_dom.get_or_insert_with(|| {
                                    Self::tab_dom_node(self.tab_mgr.active_tab())
                                });
                                dom.get_elements_by_tag_name("a")
                                    .into_iter()
                                    .filter_map(|a| a.element_data()?.href().map(|s| s.to_owned()))
                                    .filter(|h| h.contains("watch?v="))
                                    .collect()
                            };
                            let scroll_y_i = self.active_tab().scroll_y as i32;
                            let card_idx = ((vy + scroll_y_i - 104).max(0) / 184) as usize;
                            if let Some(target_url) = links.get(card_idx).or_else(|| links.first())
                            {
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
                            .and_then(|dl| {
                                dl.hit_test_action(x as f32, vy as f32 + self.active_tab().scroll_y)
                            })
                            .cloned()
                        {
                            self.navigate(&href);
                            return true;
                        }
                        let links: Vec<String> = {
                            let dom = self.cached_dom.get_or_insert_with(|| {
                                Self::tab_dom_node(self.tab_mgr.active_tab())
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
                            let card_idx =
                                (row * 3 + col.min(2)).min(links.len().saturating_sub(1));
                            let target = links[card_idx].clone();
                            self.navigate(&target);
                            return true;
                        }
                        return false;
                    }

                    // 3D. Clean Landing Page & Interactive Search History Dropdown
                    if vx >= 200 {
                        // Interactive Search Dropdown when focused (History + Remove + Clear All + Live Predictions)
                        if self.page_input_focused
                            && (240..=760).contains(&vx)
                            && (56..=260).contains(&vy)
                        {
                            let items = Tab::youtube_dropdown_items(
                                &self.page_search_query,
                                &self.yt_search_history,
                            );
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
                                self.navigate(&format!(
                                    "https://www.youtube.com/results?search_query={}",
                                    q.replace(' ', "+")
                                ));
                                return true;
                            } else {
                                // Footer row: "Clear all history"
                                self.yt_search_history.clear();
                                self.refresh_current_page();
                                return true;
                            }
                        }

                        // Welcome card / center search pill (Image 1)
                        if (140..=240).contains(&vy) && (260..=780).contains(&vx) {
                            self.omnibox_focused = false;
                            self.page_input_focused = true;
                            self.search_cursor_visible = true;
                            self.refresh_current_page();
                            return true;
                        }

                        // Quick Pills
                        if (240..=350).contains(&vy) {
                            self.page_input_focused = false;
                            if (230..=410).contains(&vx) {
                                self.navigate(
                                    "https://www.youtube.com/results?search_query=naki+in+bangla",
                                );
                                return true;
                            } else if vx > 410 && vx <= 620 {
                                self.navigate("https://www.youtube.com?feed=true");
                                return true;
                            } else if vx > 620 && vx <= 770 {
                                self.navigate("https://www.youtube.com/results?search_query=music");
                                return true;
                            } else if vx > 770 {
                                self.navigate(
                                    "https://www.youtube.com/results?search_query=rust+programming",
                                );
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
                    let target_action = self
                        .cached_display_list
                        .as_ref()
                        .and_then(|dl| dl.hit_test_action(x as f32, vy as f32 + scroll_y))
                        .cloned();
                    match target_action {
                        Some(HitAction::Link(href)) => {
                            let resolved = Url::parse(&active_url)
                                .and_then(|base| base.resolve(&href))
                                .map(|u| u.display_string())
                                .unwrap_or(href);
                            self.navigate(&resolved);
                            return true;
                        }
                        Some(HitAction::Input {
                            name, input_type, ..
                        }) => {
                            self.page_input_focused = true;
                            if !name.is_empty() {
                                #[cfg(feature = "std")]
                                {
                                    self.dispatch_active_js_event(&name, "focus");
                                    self.dispatch_active_js_event(&name, "click");
                                }
                            }
                            if input_type == "checkbox" || input_type == "radio" {
                                self.refresh_current_page();
                            }
                            return true;
                        }
                        Some(HitAction::SubmitButton { .. }) => {
                            #[cfg(feature = "std")]
                            if let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() {
                                if let Ok(mut s) = js_sess.0.try_borrow_mut() {
                                    let _ = s.eval("document.activeElement && document.activeElement.click && document.activeElement.click()");
                                    s.tick(16);
                                }
                            }
                            return true;
                        }
                        None => {}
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
                'd' => {
                    self.open_bookmark_dialog();
                    return true;
                }
                'f' => {
                    self.find_bar_open = !self.find_bar_open;
                    return true;
                }
                'h' => {
                    self.navigate("about:history");
                    return true;
                }
                'j' => {
                    self.navigate("about:downloads");
                    return true;
                }
                'p' => {
                    self.navigate("about:print");
                    return true;
                }
                's' => {
                    self.save_active_page_to_downloads();
                    self.navigate("about:downloads");
                    return true;
                }
                '+' | '=' => {
                    self.zoom_pct = (self.zoom_pct + 10).min(200);
                    return true;
                }
                '-' | '_' => {
                    self.zoom_pct = self.zoom_pct.saturating_sub(10).max(50);
                    return true;
                }
                '0' => {
                    self.zoom_pct = 100;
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

        if self.bookmark_dialog_open && self.bookmark_dialog_input_focused {
            match key_code {
                13 | 10 => {
                    let url = self.bookmark_dialog_url.clone();
                    let title = self.bookmark_dialog_title.clone();
                    let fidx = self.bookmark_dialog_folder_idx;
                    self.bookmarks.update_bookmark(&url, &title, fidx);
                    self.bookmark_dialog_open = false;
                    return true;
                }
                8 | 127 => {
                    self.bookmark_dialog_title.pop();
                    return true;
                }
                27 => {
                    self.bookmark_dialog_open = false;
                    return true;
                }
                _ => {
                    if !ch.is_control() && ch != '\0' {
                        self.bookmark_dialog_title.push(ch);
                        return true;
                    }
                    return false;
                }
            }
        } else if self.find_bar_open {
            match key_code {
                13 | 10 => {
                    let total = self.find_match_count().max(1);
                    self.find_match_idx = (self.find_match_idx + 1) % total;
                    self.handle_scroll(120.0);
                    return true;
                }
                8 | 127 => {
                    self.find_query.pop();
                    self.find_match_idx = 0;
                    return true;
                }
                27 => {
                    self.find_bar_open = false;
                    return true;
                }
                _ => {
                    if !ch.is_control() && ch != '\0' {
                        self.find_query.push(ch);
                        self.find_match_idx = 0;
                        return true;
                    }
                    return false;
                }
            }
        } else if let Some(mode) = self.quick_overlay {
            match key_code {
                13 | 10 => {
                    if mode == QuickOverlayMode::NameWindow {
                        self.window_title_override = self.quick_overlay_query.trim().to_owned();
                    } else if let QuickOverlayMode::RenameFolder(fidx) = mode {
                        let new_name = self.quick_overlay_query.clone();
                        self.bookmarks.rename_folder(fidx, &new_name);
                    }
                    self.quick_overlay = None;
                    return true;
                }
                8 | 127 => {
                    self.quick_overlay_query.pop();
                    return true;
                }
                27 => {
                    self.quick_overlay = None;
                    return true;
                }
                _ => {
                    if !ch.is_control() && ch != '\0' {
                        self.quick_overlay_query.push(ch);
                        return true;
                    }
                    return false;
                }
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
                    let url = format!(
                        "https://www.youtube.com/results?search_query={}",
                        q.replace(' ', "+")
                    );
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
            let is_watch = self.active_tab().url.contains("watch?v=")
                || self.active_tab().url.contains("/watch");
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
        let profile_badge = self.active_profile_badge();
        render_chrome_with_opts(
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
            self.show_bookmarks_bar,
            profile_badge.as_deref(),
        );

        // 1B. Render Left Quick-Sidebar when SidebarMode::On
        if self.sidebar_mode == SidebarMode::On {
            render_left_quick_sidebar(
                surface,
                width,
                height,
                self.chrome_height() as i32,
                &self.active_tab().url,
            );
        }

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
                            active_tab
                                .html_source
                                .len()
                                .wrapping_add(active_tab.dom_version as usize),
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
                        let (_, _, _, _, _, _, ref buf, ch) =
                            *self.cached_vp_pixels.as_ref().unwrap();
                        vp_slice.copy_from_slice(buf);
                        ch
                    } else {
                        let active_tab = self.tab_mgr.active_tab();
                        #[cfg(feature = "std")]
                        let (ch, dl) = if let Some(ref dom) = active_tab.live_dom {
                            render_dom_to_surface_with_images(
                                dom,
                                vp_slice,
                                width,
                                geo.vp_h,
                                active_tab.scroll_y,
                                Some(&|src: &str| Tab::resolve_cached_image(src)),
                            )
                        } else {
                            render_html_to_surface_with_images(
                                &active_tab.html_source,
                                vp_slice,
                                width,
                                geo.vp_h,
                                active_tab.scroll_y,
                                Some(&|src: &str| Tab::resolve_cached_image(src)),
                            )
                        };
                        #[cfg(not(feature = "std"))]
                        let (ch, dl) = if let Some(ref dom) = active_tab.live_dom {
                            render_dom_to_surface(
                                dom,
                                vp_slice,
                                width,
                                geo.vp_h,
                                active_tab.scroll_y,
                            )
                        } else {
                            render_html_to_surface(
                                &active_tab.html_source,
                                vp_slice,
                                width,
                                geo.vp_h,
                                active_tab.scroll_y,
                            )
                        };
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
                    self.tab_mgr.active_tab_mut().max_scroll =
                        (content_height - geo.vp_h as f32).max(0.0);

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
                let mut vp_buffer = vec![0; geo.vp_w * geo.vp_h];
                let active_tab = self.tab_mgr.active_tab();
                #[cfg(feature = "std")]
                let (content_height, dl) = if let Some(ref dom) = active_tab.live_dom {
                    render_dom_to_surface_with_images(
                        dom,
                        &mut vp_buffer,
                        geo.vp_w,
                        geo.vp_h,
                        active_tab.scroll_y,
                        Some(&|src: &str| Tab::resolve_cached_image(src)),
                    )
                } else {
                    render_html_to_surface_with_images(
                        &active_tab.html_source,
                        &mut vp_buffer,
                        geo.vp_w,
                        geo.vp_h,
                        active_tab.scroll_y,
                        Some(&|src: &str| Tab::resolve_cached_image(src)),
                    )
                };
                #[cfg(not(feature = "std"))]
                let (content_height, dl) = if let Some(ref dom) = active_tab.live_dom {
                    render_dom_to_surface(
                        dom,
                        &mut vp_buffer,
                        geo.vp_w,
                        geo.vp_h,
                        active_tab.scroll_y,
                    )
                } else {
                    render_html_to_surface(
                        &active_tab.html_source,
                        &mut vp_buffer,
                        geo.vp_w,
                        geo.vp_h,
                        active_tab.scroll_y,
                    )
                };
                self.cached_display_list = Some(dl);
                let scroll_y_val = active_tab.scroll_y;
                let cur_u = active_tab.url.clone();
                self.tab_mgr.active_tab_mut().max_scroll =
                    (content_height - geo.vp_h as f32).max(0.0);
                if cur_u.contains("watch?v=") || cur_u.contains("/watch") {
                    self.paint_watch_video_overlays(
                        &mut vp_buffer,
                        geo.vp_w,
                        geo.vp_h,
                        scroll_y_val as i32,
                    );
                }

                // Blit row-by-row into surface
                for row in 0..geo.vp_h {
                    let src_start = row * geo.vp_w;
                    let dst_start = (geo.vp_y + row) * width + geo.vp_x;
                    if dst_start + geo.vp_w <= surface.len() {
                        surface[dst_start..dst_start + geo.vp_w]
                            .copy_from_slice(&vp_buffer[src_start..src_start + geo.vp_w]);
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
                    let is_resizing = self.devtools.is_dragging
                        && self.devtools.drag_mode == DevToolsDragMode::ResizeBottom;
                    let split_col = if is_resizing {
                        Color::rgb(56, 189, 248)
                    } else {
                        Color::rgb(45, 55, 75)
                    };
                    fill_rect(
                        surface,
                        width,
                        height,
                        0,
                        split_y,
                        width as i32,
                        3,
                        split_col,
                    );
                    // Center grip handle
                    let grip_x = (width as i32 / 2) - 20;
                    fill_rect(
                        surface,
                        width,
                        height,
                        grip_x,
                        split_y + 1,
                        40,
                        1,
                        Color::rgb(148, 163, 184),
                    );

                    let dom = self
                        .cached_dom
                        .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
                    render_devtools_panel(
                        surface,
                        width,
                        height,
                        0,
                        geo.dt_y,
                        width as i32,
                        geo.dt_h,
                        &self.devtools,
                        dom,
                    );
                }
                DockSide::Right => {
                    // Splitter bar
                    let split_x = geo.dt_x - 3;
                    let is_resizing = self.devtools.is_dragging
                        && self.devtools.drag_mode == DevToolsDragMode::ResizeRight;
                    let split_col = if is_resizing {
                        Color::rgb(56, 189, 248)
                    } else {
                        Color::rgb(45, 55, 75)
                    };
                    fill_rect(
                        surface, width, height, split_x, geo.dt_y, 3, geo.dt_h, split_col,
                    );
                    // Center grip handle
                    let grip_y = geo.dt_y + (geo.dt_h / 2) - 20;
                    fill_rect(
                        surface,
                        width,
                        height,
                        split_x + 1,
                        grip_y,
                        1,
                        40,
                        Color::rgb(148, 163, 184),
                    );

                    let dom = self
                        .cached_dom
                        .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
                    render_devtools_panel(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y,
                        geo.dt_w,
                        geo.dt_h,
                        &self.devtools,
                        dom,
                    );
                }
                DockSide::Left => {
                    // Splitter bar
                    let split_x = geo.dt_w;
                    let is_resizing = self.devtools.is_dragging
                        && self.devtools.drag_mode == DevToolsDragMode::ResizeLeft;
                    let split_col = if is_resizing {
                        Color::rgb(56, 189, 248)
                    } else {
                        Color::rgb(45, 55, 75)
                    };
                    fill_rect(
                        surface, width, height, split_x, geo.dt_y, 3, geo.dt_h, split_col,
                    );
                    // Center grip handle
                    let grip_y = geo.dt_y + (geo.dt_h / 2) - 20;
                    fill_rect(
                        surface,
                        width,
                        height,
                        split_x + 1,
                        grip_y,
                        1,
                        40,
                        Color::rgb(148, 163, 184),
                    );

                    let dom = self
                        .cached_dom
                        .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
                    render_devtools_panel(
                        surface,
                        width,
                        height,
                        0,
                        geo.dt_y,
                        geo.dt_w,
                        geo.dt_h,
                        &self.devtools,
                        dom,
                    );
                }
                DockSide::Undocked => {
                    // Window Drop Shadow
                    fill_rect(
                        surface,
                        width,
                        height,
                        geo.dt_x + 4,
                        geo.dt_y + 4,
                        geo.dt_w,
                        geo.dt_h,
                        Color::rgb(0, 0, 0),
                    );
                    // Outer Frame
                    fill_rounded_rect(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y,
                        geo.dt_w,
                        geo.dt_h,
                        6,
                        Color::rgb(15, 23, 42),
                    );
                    draw_border(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y,
                        geo.dt_w,
                        geo.dt_h,
                        1,
                        6,
                        Color::rgb(56, 189, 248),
                    );

                    // Window Title Bar (height: 26px)
                    fill_rect(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y,
                        geo.dt_w,
                        26,
                        Color::rgb(30, 41, 59),
                    );
                    fill_rect(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y + 25,
                        geo.dt_w,
                        1,
                        Color::rgb(51, 65, 85),
                    );
                    aero_engine::font::render_text(
                        surface,
                        width,
                        height,
                        geo.dt_x + 10,
                        geo.dt_y + 6,
                        "Developer Tools - Aero Browser",
                        Color::WHITE,
                        12.0,
                        true,
                    );

                    // Re-dock to bottom button [⬓]
                    aero_engine::font::render_text(
                        surface,
                        width,
                        height,
                        geo.dt_x + geo.dt_w - 48,
                        geo.dt_y + 6,
                        "⬓",
                        Color::rgb(56, 189, 248),
                        12.0,
                        true,
                    );
                    // Close button [✕]
                    aero_engine::font::render_text(
                        surface,
                        width,
                        height,
                        geo.dt_x + geo.dt_w - 22,
                        geo.dt_y + 6,
                        "✕",
                        Color::rgb(148, 163, 184),
                        12.0,
                        false,
                    );

                    // Panel Content
                    let dom = self
                        .cached_dom
                        .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
                    render_devtools_panel(
                        surface,
                        width,
                        height,
                        geo.dt_x,
                        geo.dt_y + 26,
                        geo.dt_w,
                        geo.dt_h - 26,
                        &self.devtools,
                        dom,
                    );

                    // Resize corner grip (bottom-right)
                    let cr_x = geo.dt_x + geo.dt_w - 10;
                    let cr_y = geo.dt_y + geo.dt_h - 10;
                    fill_rect(
                        surface,
                        width,
                        height,
                        cr_x + 4,
                        cr_y + 6,
                        4,
                        1,
                        Color::rgb(148, 163, 184),
                    );
                    fill_rect(
                        surface,
                        width,
                        height,
                        cr_x + 2,
                        cr_y + 4,
                        6,
                        1,
                        Color::rgb(148, 163, 184),
                    );
                    fill_rect(
                        surface,
                        width,
                        height,
                        cr_x,
                        cr_y + 2,
                        8,
                        1,
                        Color::rgb(148, 163, 184),
                    );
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

        // 5. Render Bookmark Folder Dropdown Popover if active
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
                render_bookmark_folder_dropdown_at(
                    surface,
                    width,
                    height,
                    fx,
                    self.chrome_height() as i32,
                    &self.bookmarks.items[folder_idx],
                );
            }
        }

        // 5B. Render Bookmark Star Dialog if open
        if self.bookmark_dialog_open {
            let folder_names = self.bookmarks.folder_names();
            let folder_lbl = self
                .bookmark_dialog_folder_idx
                .and_then(|i| folder_names.get(i))
                .map(|s| s.as_str())
                .unwrap_or("Bookmarks Bar");
            let already = self.bookmarks.is_bookmarked(&self.bookmark_dialog_url);
            render_bookmark_dialog(
                surface,
                width,
                height,
                &self.bookmark_dialog_title,
                folder_lbl,
                already,
                self.bookmark_dialog_input_focused,
            );
        }

        // 5C. Render Find-in-Page Bar if open
        if self.find_bar_open {
            let total = self.find_match_count();
            render_find_bar(
                surface,
                width,
                height,
                self.chrome_height() as i32,
                &self.find_query,
                self.find_match_idx,
                total,
            );
        }

        // 5D. Render Quick Overlay (Tab Search / Quick Commands / Name Window)
        if let Some(mode) = self.quick_overlay {
            let q_lower = self.quick_overlay_query.to_ascii_lowercase();
            let (title, rows): (&str, Vec<(String, String)>) = match mode {
                QuickOverlayMode::TabSearch => (
                    "Tab Search (Ctrl+Shift+A)",
                    self.tab_mgr
                        .tabs
                        .iter()
                        .filter(|t| {
                            q_lower.is_empty()
                                || t.title.to_ascii_lowercase().contains(&q_lower)
                                || t.url.to_ascii_lowercase().contains(&q_lower)
                        })
                        .map(|t| (t.title.clone(), t.url.clone()))
                        .collect(),
                ),
                QuickOverlayMode::QuickCommands => (
                    "Quick Commands (Ctrl+Space)",
                    vec![
                        (
                            "Open Bookmark Manager".to_owned(),
                            "about:bookmarks".to_owned(),
                        ),
                        (
                            "Open Browsing History".to_owned(),
                            "about:history".to_owned(),
                        ),
                        ("Open Downloads".to_owned(), "about:downloads".to_owned()),
                        ("Open Extensions".to_owned(), "about:extensions".to_owned()),
                        (
                            "Open Task Manager".to_owned(),
                            "about:task-manager".to_owned(),
                        ),
                        (
                            "Open Performance Monitor".to_owned(),
                            "about:performance".to_owned(),
                        ),
                        ("Help & Shortcuts".to_owned(), "about:help".to_owned()),
                    ],
                ),
                QuickOverlayMode::NameWindow => (
                    "Name Window (Press Enter to apply)",
                    vec![(
                        "Apply window label".to_owned(),
                        self.quick_overlay_query.clone(),
                    )],
                ),
                QuickOverlayMode::RenameFolder(_) => (
                    "Rename Folder (Press Enter to apply)",
                    vec![(
                        "Apply folder name".to_owned(),
                        self.quick_overlay_query.clone(),
                    )],
                ),
            };
            render_quick_overlay(
                surface,
                width,
                height,
                title,
                &self.quick_overlay_query,
                &rows,
            );
        }

        // 5E. Render Bookmark Right-Click Context Menu (Image 1 & Image 3)
        if let Some(ref ctx) = self.bookmark_context_menu {
            render_bookmark_context_menu(
                surface,
                width,
                height,
                ctx.x,
                ctx.y,
                ctx.is_folder,
                ctx.item_idx.is_none(),
                ctx.folder_link_count,
                self.bookmark_clipboard.is_some(),
                self.show_bookmarks_bar,
                self.show_all_bookmarks_btn,
            );
        }

        self.vortex.poll();
        let active_url = self.active_tab().url.clone();
        let show_vortex = !(self.video_fullscreen && active_url.contains("watch?v="))
            && (self.active_tab().scroll_y < 40.0
                || self.vortex.dropdown_open
                || self.vortex.status_text.is_some());
        if show_vortex {
            render_vortex_overlay(surface, width, height, &geo, &self.vortex, &active_url);
        }

        // 6. Render Main Hamburger Toggle Menu if active
        if self.show_main_menu {
            let sub = if self.show_more_tools_submenu {
                MenuSubmenuKind::MoreTools
            } else {
                self.active_submenu
            };
            render_main_toggle_menu_with_state(
                surface,
                width,
                height,
                sub,
                self.sidebar_mode,
                self.zoom_pct,
            );
            match sub {
                MenuSubmenuKind::Bookmarks => {
                    render_bookmarks_submenu(surface, width, height, self.show_bookmarks_bar)
                }
                MenuSubmenuKind::SaveShare => render_save_share_submenu(surface, width, height),
                MenuSubmenuKind::MoreTools => render_more_tools_submenu(surface, width, height),
                MenuSubmenuKind::None => {}
            }
        } else if self.show_more_tools_submenu {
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
        self.yt_search_history
            .retain(|h| !h.eq_ignore_ascii_case(q));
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
            (25i32, 70 - scroll_i, ((vp_w as i32) - 412).max(320), 488i32)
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
        fill_rect(
            vp_slice,
            vp_w,
            vp_h,
            px,
            bar_y,
            pw,
            5,
            Color::rgb(51, 51, 51),
        );
        if fill_w > 0 {
            fill_rect(
                vp_slice,
                vp_w,
                vp_h,
                px,
                bar_y,
                fill_w,
                5,
                Color::rgb(255, 0, 0),
            );
            let knob_x = (px + fill_w - 4).clamp(px, px + pw - 8);
            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                knob_x,
                bar_y - 2,
                8,
                9,
                4,
                Color::rgb(255, 0, 0),
            );
        }

        // 3. Fullscreen Bottom Cinema Control Bar
        if self.video_fullscreen {
            let cy = bar_y + 5;
            let ch = (vp_h as i32 - cy).max(40);
            fill_rect(
                vp_slice,
                vp_w,
                vp_h,
                0,
                cy,
                vp_w as i32,
                ch,
                Color::rgb(15, 15, 15),
            );
            let state_lbl = if self.video_playing { "Pause" } else { "Play" };
            let time_lbl = format!(
                "{:02}:{:02} / {:02}:{:02}",
                self.playback_sec / 60,
                self.playback_sec % 60,
                total / 60,
                total % 60
            );
            let eff_vol = if self.video_muted {
                0
            } else {
                self.volume_pct.min(100)
            };
            let mute_lbl = if self.video_muted || eff_vol == 0 {
                "Muted"
            } else {
                "Sound"
            };
            let pct_lbl = if self.video_muted {
                "0%".to_owned()
            } else {
                format!("{}%", eff_vol)
            };

            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 18,
                cy + 14,
                state_lbl,
                Color::WHITE,
                13.0,
                true,
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 86,
                cy + 14,
                "|<",
                Color::WHITE,
                13.0,
                true,
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 118,
                cy + 14,
                ">|",
                Color::WHITE,
                13.0,
                true,
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 150,
                cy + 14,
                mute_lbl,
                Color::rgb(203, 213, 225),
                12.5,
                true,
            );

            // Interactive Volume - [====] + Pct
            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                px + 206,
                cy + 11,
                20,
                22,
                4,
                Color::rgb(39, 39, 42),
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 213,
                cy + 14,
                "-",
                Color::WHITE,
                13.0,
                true,
            );

            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                px + 232,
                cy + 19,
                56,
                6,
                3,
                Color::rgb(63, 63, 70),
            );
            let vol_w = ((56 * eff_vol as i32) / 100).max(0);
            if vol_w > 0 {
                fill_rounded_rect(
                    vp_slice,
                    vp_w,
                    vp_h,
                    px + 232,
                    cy + 19,
                    vol_w,
                    6,
                    3,
                    Color::WHITE,
                );
            }
            let knob_vx = px + 232 + vol_w - 3;
            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                knob_vx,
                cy + 16,
                6,
                12,
                3,
                Color::WHITE,
            );

            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                px + 294,
                cy + 11,
                20,
                22,
                4,
                Color::rgb(39, 39, 42),
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 299,
                cy + 14,
                "+",
                Color::WHITE,
                13.0,
                true,
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 322,
                cy + 14,
                &pct_lbl,
                Color::rgb(226, 232, 240),
                12.0,
                false,
            );

            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                px + 370,
                cy + 14,
                &time_lbl,
                Color::rgb(226, 232, 240),
                12.5,
                false,
            );

            let q_btn_x = px + pw - 220;
            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                q_btn_x,
                cy + 9,
                98,
                26,
                6,
                Color::rgb(39, 39, 42),
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                q_btn_x + 12,
                cy + 15,
                &format!("{} HD", self.video_quality),
                Color::WHITE,
                12.0,
                true,
            );

            let ex_btn_x = px + pw - 112;
            fill_rounded_rect(
                vp_slice,
                vp_w,
                vp_h,
                ex_btn_x,
                cy + 9,
                96,
                26,
                6,
                Color::rgb(39, 39, 42),
            );
            aero_engine::font::render_text(
                vp_slice,
                vp_w,
                vp_h,
                ex_btn_x + 10,
                cy + 15,
                "Exit Full",
                Color::WHITE,
                12.0,
                true,
            );
        }

        // 4. Brave-style YouTube Settings Gear Popup & Quality Submenu
        if self.quality_menu_open {
            if self.settings_submenu_quality {
                let count = self.available_qualities.len().clamp(1, 6) as i32;
                let qm_w = 180;
                let qm_h = 30 + count * 26 + 8;
                let qm_x = (px + pw - qm_w - 72).max(px + 12);
                let qm_y = (bar_y - qm_h - 4).max(8);
                fill_rounded_rect(
                    vp_slice,
                    vp_w,
                    vp_h,
                    qm_x,
                    qm_y,
                    qm_w,
                    qm_h,
                    10,
                    Color::rgba(24, 24, 27, 240),
                );
                draw_border(
                    vp_slice,
                    vp_w,
                    vp_h,
                    qm_x,
                    qm_y,
                    qm_w,
                    qm_h,
                    1,
                    10,
                    Color::rgb(63, 63, 70),
                );
                aero_engine::font::render_text(
                    vp_slice,
                    vp_w,
                    vp_h,
                    qm_x + 12,
                    qm_y + 8,
                    "<  Quality",
                    Color::WHITE,
                    12.0,
                    true,
                );
                fill_rect(
                    vp_slice,
                    vp_w,
                    vp_h,
                    qm_x + 8,
                    qm_y + 27,
                    qm_w - 16,
                    1,
                    Color::rgb(63, 63, 70),
                );
                for (i, q) in self.available_qualities.iter().take(6).enumerate() {
                    let ry = qm_y + 32 + (i as i32) * 26;
                    let active = *q == self.video_quality;
                    let row_bg = if active {
                        Color::rgb(39, 39, 42)
                    } else {
                        Color::rgb(24, 24, 27)
                    };
                    fill_rounded_rect(vp_slice, vp_w, vp_h, qm_x + 6, ry, qm_w - 12, 22, 5, row_bg);
                    let lbl = if active {
                        format!("*  {} HD", q)
                    } else {
                        format!("   {} HD", q)
                    };
                    aero_engine::font::render_text(
                        vp_slice,
                        vp_w,
                        vp_h,
                        qm_x + 12,
                        ry + 5,
                        &lbl,
                        Color::WHITE,
                        11.5,
                        active,
                    );
                }
            } else {
                let sm_w = 246;
                let sm_h = 162;
                let sm_x = (px + pw - sm_w - 60).max(px + 12);
                let sm_y = (bar_y - sm_h - 4).max(8);
                fill_rounded_rect(
                    vp_slice,
                    vp_w,
                    vp_h,
                    sm_x,
                    sm_y,
                    sm_w,
                    sm_h,
                    12,
                    Color::rgba(24, 24, 27, 242),
                );
                draw_border(
                    vp_slice,
                    vp_w,
                    vp_h,
                    sm_x,
                    sm_y,
                    sm_w,
                    sm_h,
                    1,
                    12,
                    Color::rgb(63, 63, 70),
                );

                let speed_lbl = if self.playback_speed_x100 == 100 {
                    "Normal >".to_owned()
                } else {
                    format!("{:.2}x >", self.playback_speed_x100 as f32 / 100.0)
                };
                let sleep_lbl = if self.sleep_timer_mins == 0 {
                    "Off >".to_owned()
                } else {
                    format!("{}m >", self.sleep_timer_mins)
                };
                let rows = [
                    (
                        "Annotations",
                        if self.player_annotations { "ON" } else { "OFF" },
                    ),
                    (
                        "Subtitles/CC",
                        if self.player_captions_on {
                            "English >"
                        } else {
                            "Off >"
                        },
                    ),
                    ("Sleep timer", sleep_lbl.as_str()),
                    ("Playback speed", speed_lbl.as_str()),
                    ("Quality", &format!("Auto ({}) >", self.video_quality)),
                ];
                for (i, (label, val)) in rows.iter().enumerate() {
                    let ry = sm_y + 10 + (i as i32) * 30;
                    aero_engine::font::render_text(
                        vp_slice,
                        vp_w,
                        vp_h,
                        sm_x + 16,
                        ry + 7,
                        label,
                        Color::WHITE,
                        12.0,
                        false,
                    );
                    let val_col = if *label == "Annotations" && self.player_annotations {
                        Color::rgb(56, 189, 248)
                    } else {
                        Color::rgb(203, 213, 225)
                    };
                    aero_engine::font::render_text(
                        vp_slice,
                        vp_w,
                        vp_h,
                        sm_x + sm_w - 88,
                        ry + 7,
                        val,
                        val_col,
                        11.5,
                        true,
                    );
                }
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
        let init_vol = if self.video_muted {
            0
        } else {
            self.volume_pct.min(100)
        };

        let frame_buf = std::sync::Arc::new(std::sync::Mutex::new(None));
        let dims_buf = std::sync::Arc::new(std::sync::Mutex::new((target_w, target_h)));
        let quals_buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let paused_flag =
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(!self.video_playing));
        let stop_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let vol_atomic = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(init_vol));
        let clock_ms_atomic =
            std::sync::Arc::new(std::sync::atomic::AtomicU64::new((start_sec as u64) * 1000));
        let pids_arc = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

        self.live_stream_frame = Some(frame_buf.clone());
        self.live_stream_dims = Some(dims_buf.clone());
        self.live_stream_qualities = Some(quals_buf.clone());
        self.live_stream_paused = Some(paused_flag.clone());
        self.live_stream_stop = Some(stop_flag.clone());
        self.live_stream_volume = Some(vol_atomic.clone());
        self.live_stream_clock_ms = Some(clock_ms_atomic.clone());
        self.live_stream_pids = Some(pids_arc.clone());
        self.save_active_media_session();
        self.sync_tab_audio_indicators();

        std::thread::spawn(move || {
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

            let ua_ios = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
            let spawn_range_channel = |url: String,
                                       stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
                                       _pids: std::sync::Arc<std::sync::Mutex<Vec<u32>>>|
             -> std::sync::mpsc::Receiver<Vec<u8>> {
                // Bounded Range-chunked stream: 512 KB initial chunk for fast preroll,
                // then 1 MB chunks into an 8-slot ring channel. Tracks exact `clen=` /
                // `Content-Range` total length so partial CDN responses never stop playback early.
                let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(8);
                std::thread::spawn(move || {
                    let mut total_len: Option<u64> = url
                        .split("clen=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<u64>().ok())
                        .filter(|&v| v > 0);
                    let mut off: u64 = 0;
                    let mut first_chunk = true;
                    while !stop.load(Relaxed) {
                        if let Some(t) = total_len {
                            if off >= t {
                                break;
                            }
                        }
                        let chunk: u64 = if first_chunk { 524_288 } else { 1_048_576 };
                        first_chunk = false;
                        let mut end = off + chunk - 1;
                        if let Some(t) = total_len {
                            end = end.min(t - 1);
                        }
                        let range_hdr = format!("bytes={}-{}", off, end);
                        let mut downloaded: Option<Vec<u8>> = None;
                        static STREAM_H2: std::sync::OnceLock<reqwest::blocking::Client> =
                            std::sync::OnceLock::new();
                        let h2_client = STREAM_H2.get_or_init(|| {
                            reqwest::blocking::Client::builder()
                                .timeout(std::time::Duration::from_secs(12))
                                .http2_adaptive_window(true)
                                .build()
                                .unwrap_or_else(|_| reqwest::blocking::Client::new())
                        });
                        for attempt in 0..4 {
                            if stop.load(Relaxed) {
                                return;
                            }
                            if let Ok(resp) = h2_client
                                .get(&url)
                                .header("User-Agent", ua_ios)
                                .header("Range", &range_hdr)
                                .send()
                            {
                                let code = resp.status().as_u16();
                                if total_len.is_none() {
                                    if let Some(cr) = resp
                                        .headers()
                                        .get("content-range")
                                        .and_then(|v| v.to_str().ok())
                                    {
                                        if let Some(tot) = cr
                                            .split('/')
                                            .nth(1)
                                            .and_then(|s| s.trim().parse::<u64>().ok())
                                        {
                                            if tot > 0 {
                                                total_len = Some(tot);
                                            }
                                        }
                                    }
                                }
                                if code == 416 {
                                    return;
                                }
                                if (200..300).contains(&code) {
                                    if let Ok(b) = resp.bytes() {
                                        if !b.is_empty() {
                                            downloaded = Some(b.to_vec());
                                            break;
                                        }
                                    }
                                }
                            }
                            if attempt < 3 {
                                std::thread::sleep(std::time::Duration::from_millis(120));
                            }
                        }
                        let Some(bytes) = downloaded else {
                            break;
                        };
                        let len = bytes.len() as u64;
                        if len == 0 || tx.send(bytes).is_err() {
                            break;
                        }
                        off += len;
                    }
                });
                rx
            };

            let seek_target_ms = (start_sec as u64) * 1000;
            let audio_alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

            // Pure-Rust WebM + Opus audio decoder feeding direct in-process PipeWire/PulseAudio PCM sink
            if let Some(au) = audio_url {
                if let Some(out) =
                    aero_engine::media::DirectAudioSink::open_48khz_stereo_s16le("Aero Browser")
                {
                    audio_alive.store(true, Relaxed);
                    let audio_alive_a = audio_alive.clone();
                    let audio_rx = spawn_range_channel(au, stop_flag.clone(), pids_arc.clone());
                    let stop_a = stop_flag.clone();
                    let paused_a = paused_flag.clone();
                    let vol_a = vol_atomic.clone();
                    let clk_a = clock_ms_atomic.clone();
                    std::thread::spawn(move || {
                        let mut demux = aero_engine::media::WebmStreamDemuxer::new();
                        let Some(mut dec) = aero_engine::media::PureOpusDecoder::new(48_000, 2)
                        else {
                            audio_alive_a.store(false, Relaxed);
                            out.drain();
                            return;
                        };
                        let silence = vec![0u8; 3840];
                        'outer: while let Ok(chunk) = audio_rx.recv() {
                            if stop_a.load(Relaxed) {
                                break;
                            }
                            demux.push(&chunk);
                            while let Some(frame) = demux.next_frame() {
                                if stop_a.load(Relaxed) {
                                    break 'outer;
                                }
                                if frame.pts_ms < seek_target_ms {
                                    continue;
                                }
                                while paused_a.load(Relaxed) && !stop_a.load(Relaxed) {
                                    if !out.write_s16le(&silence) {
                                        break 'outer;
                                    }
                                    std::thread::sleep(std::time::Duration::from_millis(20));
                                }
                                let Some(mut pcm) = dec.decode_packet_s16le(&frame.data) else {
                                    continue;
                                };
                                let vol = vol_a.load(Relaxed) as i32;
                                if vol == 0 {
                                    let sil = vec![0u8; pcm.len()];
                                    if !out.write_s16le(&sil) {
                                        break 'outer;
                                    }
                                } else {
                                    if vol < 100 {
                                        for c in pcm.as_chunks_mut::<2>().0 {
                                            let sample = i16::from_le_bytes([c[0], c[1]]) as i32;
                                            let scaled =
                                                ((sample * vol) / 100).clamp(-32768, 32767) as i16;
                                            let b = scaled.to_le_bytes();
                                            c[0] = b[0];
                                            c[1] = b[1];
                                        }
                                    }
                                    if !out.write_s16le(&pcm) {
                                        break 'outer;
                                    }
                                }
                                clk_a.store(frame.pts_ms, Relaxed);
                            }
                        }
                        audio_alive_a.store(false, Relaxed);
                        out.drain();
                    });
                }
            }

            // Pure-Rust WebM + VP9 video decoder (`filmcraft-vp9`)
            let video_rx = spawn_range_channel(video_url, stop_flag.clone(), pids_arc.clone());
            let mut vdemux = aero_engine::media::WebmStreamDemuxer::new();
            let mut vdec = aero_engine::media::PureVp9Decoder::new();
            let mut start_instant = std::time::Instant::now();
            let mut base_pts_ms: Option<u64> = None;

            'vouter: while let Ok(chunk) = video_rx.recv() {
                if stop_flag.load(Relaxed) {
                    break;
                }
                vdemux.push(&chunk);
                while let Some(frame) = vdemux.next_frame() {
                    while paused_flag.load(Relaxed) && !stop_flag.load(Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        if !audio_alive.load(Relaxed) {
                            start_instant = std::time::Instant::now();
                            base_pts_ms = Some(frame.pts_ms);
                        }
                    }
                    if stop_flag.load(Relaxed) {
                        break 'vouter;
                    }
                    let pics = vdec.decode_to_argb(&frame.data, frame.pts_ms as i64);
                    if frame.pts_ms < seek_target_ms {
                        continue;
                    }
                    for (pw, ph, px) in pics {
                        if let Ok(mut dg) = dims_buf.lock() {
                            *dg = (pw, ph);
                        }
                        if let Ok(mut guard) = frame_buf.lock() {
                            *guard = Some(px);
                        }
                    }
                    if audio_alive.load(Relaxed) {
                        while !stop_flag.load(Relaxed)
                            && !paused_flag.load(Relaxed)
                            && audio_alive.load(Relaxed)
                            && frame.pts_ms > clock_ms_atomic.load(Relaxed) + 20
                        {
                            std::thread::sleep(std::time::Duration::from_millis(4));
                        }
                    } else {
                        let b = *base_pts_ms.get_or_insert_with(|| {
                            start_instant = std::time::Instant::now();
                            frame.pts_ms
                        });
                        let target_el = frame.pts_ms.saturating_sub(b);
                        let el = start_instant.elapsed().as_millis() as u64;
                        if target_el > el {
                            std::thread::sleep(std::time::Duration::from_millis(
                                (target_el - el).min(50),
                            ));
                        }
                        clock_ms_atomic.store(frame.pts_ms, Relaxed);
                    }
                }
            }
            Self::kill_stream_pids(&pids_arc);
        });
    }
}

#[cfg(feature = "std")]
impl Drop for AeroBrowser {
    fn drop(&mut self) {
        if let Some(ref stop) = self.live_stream_stop {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(ref pids) = self.live_stream_pids {
            Self::kill_stream_pids(pids);
        }
        for (_, sess) in std::mem::take(&mut self.tab_media) {
            if let Some(ref stop) = sess.live_stream_stop {
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(ref pids) = sess.live_stream_pids {
                Self::kill_stream_pids(pids);
            }
        }
        self.cookie_jar.save_to_file(&Self::cookies_path());
    }
}
