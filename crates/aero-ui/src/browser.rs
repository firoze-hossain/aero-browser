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
use aero_engine::dom::ArenaDom;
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
/// so background tabs keep playing smoothly.
#[derive(Debug, Clone)]
pub struct TabMediaSession {
    pub url: String,
    pub video_playing: bool,
    pub playback_sec: u32,
    pub playback_total_sec: u32,
    pub playback_frame: usize,
    pub video_muted: bool,
    pub volume_pct: u8,
    #[cfg(feature = "std")]
    pub live_stream_frame: Option<std::sync::Arc<std::sync::Mutex<Option<Vec<u32>>>>>,
    #[cfg(feature = "std")]
    pub live_stream_dims: Option<std::sync::Arc<std::sync::Mutex<(usize, usize)>>>,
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
pub type CachedDisplayListMeta = (usize, usize, String, usize, bool, f32, u64);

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
    pub vertical_tabs_collapsed: bool,
    pub speedreader_enabled: bool,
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
    pub cached_dom: Option<ArenaDom>,
    pub cached_display_list: Option<DisplayList>,
    pub cached_dl_meta: Option<CachedDisplayListMeta>,
    pub cached_vp_pixels: Option<CachedViewportPixels>,
    pub compositor_backend: aero_gfx::backend::BackendKind,
    #[cfg(feature = "std")]
    pub compositor: std::boxed::Box<dyn aero_gfx::backend::GfxCompositor>,
    pub retained_compositor: aero_gfx::compositor::RetainedCompositor,
    pub viewport_w: usize,
    pub viewport_h: usize,
    pub scale_factor: f64,
    pub last_image_epoch: u64,
    // Interactive in-page input focus & generic media state
    pub page_input_focused: bool,
    pub focused_element_id: Option<String>,
    pub pending_link_href: Option<String>,
    pub video_playing: bool,
    pub playback_sec: u32,
    pub playback_total_sec: u32,
    pub playback_frame: usize,
    pub video_muted: bool,
    pub volume_pct: u8,
    pub vortex: VortexOverlayState,
    pub pending_window_action: Option<WindowAction>,
    pub is_maximized: bool,
    pub hovered_chrome_target: ChromeClickTarget,
    pub search_engine: SearchEngine,
    #[cfg(feature = "std")]
    pub live_stream_frame: Option<std::sync::Arc<std::sync::Mutex<Option<Vec<u32>>>>>,
    #[cfg(feature = "std")]
    pub live_stream_dims: Option<std::sync::Arc<std::sync::Mutex<(usize, usize)>>>,
    #[cfg(feature = "std")]
    pub live_stream_paused: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_stop: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    #[cfg(feature = "std")]
    pub live_stream_volume: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    #[cfg(feature = "std")]
    pub live_stream_clock_ms: Option<std::sync::Arc<std::sync::atomic::AtomicU64>>,
    #[cfg(feature = "std")]
    pub mse_clock_start: Option<std::time::Instant>,
    #[cfg(feature = "std")]
    pub live_stream_pids: Option<std::sync::Arc<std::sync::Mutex<Vec<u32>>>>,
    /// Per-tab media sessions keyed by `Tab::id` so background tabs stay active across tab switches.
    pub tab_media: BTreeMap<usize, TabMediaSession>,
    pub cookie_jar: aero_engine::net::CookieJar,
    #[cfg(feature = "std")]
    pub shared_jar: aero_engine::js::SharedCookieJar,
    #[cfg(feature = "std")]
    pub container_jars: BTreeMap<u32, aero_engine::js::SharedCookieJar>,
    pub downloads: Vec<DownloadItem>,
    /// Strict site isolation, OOPIF router, and renderer hang watchdog (Phase 8).
    pub site_isolation: aero_ipc::SiteIsolationManager,
    pub oopif_router: aero_ipc::OopifRouter,
    pub renderer_watchdog: aero_ipc::RendererWatchdog,
    #[cfg(feature = "std")]
    pub supervisor: aero_ipc::supervisor::ProcessSupervisor,
    #[cfg(feature = "std")]
    pub subprocess_exe: Option<std::path::PathBuf>,
    /// Phase 9: Tab groups, Firefox-style containers, Find-in-page, MV3 extensions, Identity/Sync, A11y & i18n/IME.
    pub tab_groups: Vec<TabGroup>,
    pub containers: Vec<ContainerContext>,
    pub find_state: FindInPageState,
    pub extension_mgr: aero_engine::extensions::ExtensionManager,
    pub profile_mgr: aero_engine::identity::ProfileManager,
    pub password_vault: aero_engine::identity::PasswordVault,
    pub passkeys: aero_engine::identity::PasskeyStore,
    pub spellchecker: aero_engine::identity::SpellChecker,
    pub locale: aero_engine::i18n::Locale,
    pub ime_state: aero_engine::i18n::ImeCompositionState,
    /// Phase 10: Enterprise Policy Engine & DLP Audit Log.
    pub policy_catalog: aero_enterprise::PolicyCatalog,
    pub audit_log: aero_enterprise::AuditLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    Downloading,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub id: u64,
    pub url: String,
    pub filename: String,
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub state: DownloadState,
}

impl DownloadItem {
    pub fn progress_pct(&self) -> u8 {
        if self.total_bytes == 0 {
            if self.state == DownloadState::Completed {
                100
            } else {
                0
            }
        } else {
            ((self.received_bytes.saturating_mul(100)) / self.total_bytes).min(100) as u8
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabGroup {
    pub id: u32,
    pub name: String,
    pub color_rgb: u32,
    pub collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerContext {
    pub id: u32,
    pub name: String,
    pub color_rgb: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FindInPageState {
    pub active: bool,
    pub query: String,
    pub match_count: usize,
    pub current_match: usize,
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

    /// Returns `true` if `cookie_jar` holds at least one session cookie for `domain` (or subdomains).
    pub fn has_session_for_domain(&self, domain: &str) -> bool {
        self.cookie_jar
            .cookies
            .iter()
            .any(|c| c.domain == domain || c.domain.ends_with(&format!(".{domain}")))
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
            aero_engine::js::clear_all_ephemeral_storage();
        }
    }

    /// Initializes a new browser session with default viewport dimensions.
    pub fn new() -> Self {
        Self::with_viewport(1200, 780, 1.0)
    }

    /// Initializes a new browser session for an explicit logical viewport & DPR.
    pub fn with_viewport(viewport_w: usize, viewport_h: usize, scale_factor: f64) -> Self {
        #[cfg(feature = "std")]
        aero_js_bridge::install_default_backend();
        let viewport_w = viewport_w.max(320);
        let viewport_h = viewport_h.max(240);
        let scale_factor = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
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
        let compositor = aero_gfx::backend::create_compositor(viewport_w as u32, viewport_h as u32);
        #[cfg(feature = "std")]
        let compositor_backend = compositor.kind();
        #[cfg(not(feature = "std"))]
        let compositor_backend = aero_gfx::backend::BackendKind::SoftwareCpu;
        let retained_compositor = aero_gfx::compositor::RetainedCompositor::new();
        #[cfg(feature = "std")]
        let last_image_epoch = Tab::image_cache_epoch();
        #[cfg(not(feature = "std"))]
        let last_image_epoch = 0u64;

        #[cfg(feature = "std")]
        let mut policy_catalog = aero_enterprise::PolicyCatalog::new();
        #[cfg(feature = "std")]
        {
            let _ = policy_catalog.load_from_os_default_paths();
        }
        #[cfg(not(feature = "std"))]
        let policy_catalog = aero_enterprise::PolicyCatalog::new();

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
            vertical_tabs_collapsed: false,
            speedreader_enabled: false,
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
            last_non_internal_url: "about:newtab".to_owned(),
            last_non_internal_title: "New Tab".to_owned(),
            open_bookmark_folder: None,
            omnibox_text: omnibox_text.clone(),
            omnibox_focused: false,
            omnibox_cursor: omnibox_text.chars().count(),
            omnibox_select_all: false,
            clipboard_text: String::new(),
            cached_dom: None,
            cached_display_list: None,
            cached_dl_meta: None,
            cached_vp_pixels: None,
            compositor_backend,
            #[cfg(feature = "std")]
            compositor,
            retained_compositor,
            viewport_w,
            viewport_h,
            scale_factor,
            last_image_epoch,
            page_input_focused: false,
            focused_element_id: None,
            pending_link_href: None,
            video_playing: false,
            playback_sec: 0,
            playback_total_sec: 240,
            playback_frame: 0,
            video_muted: false,
            volume_pct: 85,
            vortex: VortexOverlayState::new(),
            pending_window_action: None,
            is_maximized: false,
            hovered_chrome_target: ChromeClickTarget::None,
            search_engine: SearchEngine::Google,
            #[cfg(feature = "std")]
            live_stream_frame: None,
            #[cfg(feature = "std")]
            live_stream_dims: None,
            #[cfg(feature = "std")]
            live_stream_paused: None,
            #[cfg(feature = "std")]
            live_stream_stop: None,
            #[cfg(feature = "std")]
            live_stream_volume: None,
            #[cfg(feature = "std")]
            live_stream_clock_ms: None,
            #[cfg(feature = "std")]
            mse_clock_start: None,
            #[cfg(feature = "std")]
            live_stream_pids: None,
            tab_media: BTreeMap::new(),
            cookie_jar,
            #[cfg(feature = "std")]
            shared_jar,
            #[cfg(feature = "std")]
            container_jars: BTreeMap::new(),
            downloads: Vec::new(),
            site_isolation: aero_ipc::SiteIsolationManager::new(),
            oopif_router: aero_ipc::OopifRouter::new(),
            renderer_watchdog: aero_ipc::RendererWatchdog::new(5000),
            #[cfg(feature = "std")]
            supervisor: aero_ipc::supervisor::ProcessSupervisor::new(5000),
            #[cfg(feature = "std")]
            subprocess_exe: None,
            tab_groups: Vec::new(),
            containers: vec![
                ContainerContext {
                    id: 0,
                    name: "Default".to_owned(),
                    color_rgb: 0xFF64_748B,
                },
                ContainerContext {
                    id: 1,
                    name: "Work".to_owned(),
                    color_rgb: 0xFF25_63EB,
                },
                ContainerContext {
                    id: 2,
                    name: "Personal".to_owned(),
                    color_rgb: 0xFF16_A34A,
                },
                ContainerContext {
                    id: 3,
                    name: "Banking".to_owned(),
                    color_rgb: 0xFFD9_7706,
                },
            ],
            find_state: FindInPageState::default(),
            extension_mgr: aero_engine::extensions::ExtensionManager::new(),
            profile_mgr: aero_engine::identity::ProfileManager::new(),
            password_vault: aero_engine::identity::PasswordVault::new(),
            passkeys: aero_engine::identity::PasskeyStore::new(),
            spellchecker: aero_engine::identity::SpellChecker::with_builtin_en(),
            locale: aero_engine::i18n::Locale::EnUs,
            ime_state: aero_engine::i18n::ImeCompositionState::default(),
            policy_catalog,
            audit_log: aero_enterprise::AuditLog::new(),
        }
    }

    /// Updates logical viewport dimensions and device pixel ratio, syncing active JS `window` geometry.
    pub fn set_viewport(&mut self, width: usize, height: usize, scale_factor: f64) {
        let nw = width.max(320);
        let nh = height.max(240);
        let ndpr = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            self.scale_factor
        };
        if nw != self.viewport_w || nh != self.viewport_h || (ndpr - self.scale_factor).abs() > 0.01
        {
            self.viewport_w = nw;
            self.viewport_h = nh;
            self.scale_factor = ndpr;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            #[cfg(feature = "std")]
            {
                let geo = self.layout_geometry(nw, nh);
                if let Some(worker) = self.tab_mgr.active_tab().js_worker.clone() {
                    let _ = worker
                        .cmd_tx
                        .send(crate::tab::JsWorkerCmd::SetViewport(geo.vp_w, geo.vp_h, ndpr));
                } else if let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() {
                    if let Ok(mut s) = js_sess.0.try_borrow_mut() {
                        s.set_viewport(geo.vp_w, geo.vp_h, ndpr);
                    }
                }
            }
        }
    }

    /// Re-renders internal `about:` pages cleanly from current browser state.
    pub fn refresh_current_page(&mut self) {
        let active_url = self.tab_mgr.active_tab().url.clone();
        if active_url.starts_with("about:bookmarks")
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
                 <div class=\"card\"><div><div class=\"card-title\">Downloads & Saved Files ({} entries)</div><div class=\"card-meta\">Local download records</div></div></div>\
                 <div style=\"margin-top:16px;\"><a href=\"about:clear-data?confirm=1\" class=\"btn btn-danger\">Delete All Browsing Data Now</a></div>",
                self.history_entries.len(),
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
                self.video_playing && !self.video_muted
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
        #[cfg(feature = "std")]
        let has_live = self.live_stream_frame.is_some();
        #[cfg(not(feature = "std"))]
        let has_live = false;
        if !self.video_playing && !has_live && !self.tab_media.contains_key(&active_id) {
            return;
        }
        let sess = TabMediaSession {
            url: active_url,
            video_playing: self.video_playing,
            playback_sec: self.playback_sec,
            playback_total_sec: self.playback_total_sec,
            playback_frame: self.playback_frame,
            video_muted: self.video_muted,
            volume_pct: self.volume_pct,
            #[cfg(feature = "std")]
            live_stream_frame: self.live_stream_frame.clone(),
            #[cfg(feature = "std")]
            live_stream_dims: self.live_stream_dims.clone(),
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
            self.video_muted = sess.video_muted;
            self.volume_pct = sess.volume_pct;
            #[cfg(feature = "std")]
            {
                self.live_stream_frame = sess.live_stream_frame;
                self.live_stream_dims = sess.live_stream_dims;
                self.live_stream_paused = sess.live_stream_paused;
                self.live_stream_stop = sess.live_stream_stop;
                self.live_stream_volume = sess.live_stream_volume;
                self.live_stream_clock_ms = sess.live_stream_clock_ms;
                self.live_stream_pids = sess.live_stream_pids;
            }
        } else {
            self.video_playing = false;
            #[cfg(feature = "std")]
            {
                self.live_stream_stop = None;
                self.live_stream_paused = None;
                self.live_stream_frame = None;
                self.live_stream_dims = None;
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
        let stats = self.shields.stats;
        self.tab_mgr.active_tab_mut().restore_if_discarded(&stats);
        self.restore_active_media_session();
        self.sync_tab_audio_indicators();
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = false;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        self.omnibox_focused = false;
        self.page_input_focused = false;
        self.focused_element_id = None;
        self.refresh_current_page();
    }

    /// Closes tab at `idx`, stopping only that tab's background stream without disturbing other tabs.
    pub fn close_tab_at(&mut self, idx: usize) {
        if self.tab_mgr.tabs.len() <= 1 || idx >= self.tab_mgr.tabs.len() {
            return;
        }
        let closed_id = self.tab_mgr.tabs[idx].id;
        let closed_private = self.tab_mgr.tabs[idx].is_private || self.tab_mgr.tabs[idx].is_tor;
        let closed_site = Url::parse(&self.tab_mgr.tabs[idx].url)
            .map(|u| u.host)
            .unwrap_or_default();
        let active_id = self.tab_mgr.active_tab().id;
        if closed_id != active_id {
            self.save_active_media_session();
        }
        self.stop_media_for_tab(closed_id);
        #[cfg(feature = "std")]
        if closed_private && !closed_site.is_empty() {
            aero_engine::js::clear_ephemeral_storage_for_site(&closed_site);
        }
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
        self.focused_element_id = None;
        self.refresh_current_page();
    }

    /// Returns true if the active or any background tab has active animations, pending JS work, decoded images, or media.
    pub fn is_animating(&self) -> bool {
        if self.vortex.has_pending() || !self.retained_compositor.animations.is_empty() {
            return true;
        }
        if self.tab_media.values().any(|s| s.video_playing) || self.video_playing {
            return true;
        }
        #[cfg(feature = "std")]
        {
            if self.tab_mgr.active_tab().is_loading
                || self.tab_mgr.active_tab().pending_nav.is_some()
            {
                return true;
            }
            if Tab::image_cache_epoch() != self.last_image_epoch {
                return true;
            }
            if self.tab_mgr.active_tab().js_worker.is_some() {
                return true;
            }
            if let Some(ref js_sess) = self.tab_mgr.active_tab().js_session {
                if let Ok(s) = js_sess.0.try_borrow() {
                    if s.has_pending_work() {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Advances JS event loops, CSS/script timers, background decoded images, and active media frames.
    pub fn tick_animation(&mut self) -> bool {
        #[cfg(feature = "std")]
        let crash_dirty = self.poll_subprocesses();
        #[cfg(not(feature = "std"))]
        let crash_dirty = false;
        let vortex_dirty = self.vortex.poll();
        let active_id = self.tab_mgr.active_tab().id;
        let mut changed = vortex_dirty || crash_dirty;
        if !self.retained_compositor.animations.is_empty() {
            self.retained_compositor.tick_animations(16.0);
            changed = true;
        }
        let mut active_in_media = false;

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
            if sess.video_playing && tid == active_id {
                changed = true;
            }
            if tid == active_id {
                active_in_media = true;
                self.playback_sec = sess.playback_sec;
                self.playback_frame = sess.playback_frame;
                self.playback_total_sec = sess.playback_total_sec;
            }
        }

        let _ = active_in_media;

        #[cfg(feature = "std")]
        {
            if self.tab_mgr.active_tab_mut().poll_navigation() {
                self.cached_dom = None;
                self.cached_vp_pixels = None;
                self.cached_display_list = None;
                self.cached_dl_meta = None;
                let active_url = self.tab_mgr.active_tab().url.clone();
                let active_title = self.tab_mgr.active_tab().title.clone();
                if !active_url.starts_with("about:") {
                    self.last_non_internal_title = active_title;
                }
                {
                    let tab = self.tab_mgr.active_tab();
                    self.devtools.issues = tab.issues.clone();
                    self.devtools.nav_trace = Some(tab.nav_trace.clone());
                }
                self.sync_cookie_jar();
                self.refresh_current_page();
                changed = true;
            }
            let img_epoch = Tab::image_cache_epoch();
            if img_epoch != self.last_image_epoch {
                self.last_image_epoch = img_epoch;
                self.cached_vp_pixels = None;
                self.cached_display_list = None;
                self.cached_dl_meta = None;
                changed = true;
            }

            if let Some(worker) = self.tab_mgr.active_tab().js_worker.clone() {
                let mut latest_snap = None;
                let mut pending_nav: Option<String> = None;
                if let Ok(rx) = worker.snap_rx.try_lock() {
                    while let Ok(mut snap) = rx.try_recv() {
                        if let Some(u) = snap.pending_nav.take() {
                            pending_nav = Some(u);
                        }
                        latest_snap = Some(snap);
                    }
                }
                if let Some(snap) = latest_snap {
                    let tab = self.tab_mgr.active_tab_mut();
                    let spa_url_changed = tab.apply_spa_nav_events(&snap.spa_events);
                    Tab::prefetch_dom_images(&tab.url, &snap.dom);
                    tab.live_dom = Some(snap.dom);
                    if let Some(t) = snap.title {
                        tab.title = t;
                    }
                    if let Some(fav) = snap.favicon {
                        tab.favicon_url = Some(fav);
                    }
                    tab.record_issues(&snap.issues);
                    tab.dom_version = tab.dom_version.wrapping_add(1);
                    let active_url = tab.url.clone();
                    self.devtools.issues = tab.issues.clone();
                    self.devtools.nav_trace = Some(tab.nav_trace.clone());
                    if spa_url_changed && !self.omnibox_focused {
                        self.omnibox_text = active_url;
                        self.omnibox_cursor = self.omnibox_text.chars().count();
                    }
                    self.cached_dom = None;
                    self.cached_vp_pixels = None;
                    changed = true;
                    if let Some(next_url) = pending_nav {
                        self.navigate(&next_url);
                    }
                }
                if let Some(elapsed_ms) = worker.unresponsive_ms() {
                    let tab = self.tab_mgr.active_tab_mut();
                    tab.record_issues(&[aero_engine::diagnostics::BrowserIssue::new(
                        aero_engine::diagnostics::IssueSeverity::Warning,
                        aero_engine::diagnostics::IssueCategory::JsException,
                        &tab.url.clone(),
                        0,
                        format!("Page unresponsive ({}s) — user may wait or stop script", elapsed_ms / 1000),
                    )]);
                    self.devtools.issues = tab.issues.clone();
                    // Reset window so warning is emitted at most once per 30s if user continues waiting.
                    worker.continue_waiting();
                    changed = true;
                }
                if let Some(ref telem) = self.tab_mgr.active_tab().nav_telemetry.clone() {
                    let (new_issues, resources) = if let Ok(mut g) = telem.lock() {
                        (
                            std::mem::take(&mut g.0),
                            (!g.1.is_empty()).then(|| g.1.clone()),
                        )
                    } else {
                        (Vec::new(), None)
                    };
                    if !new_issues.is_empty() || resources.is_some() {
                        let tab = self.tab_mgr.active_tab_mut();
                        if let Some(res) = resources {
                            tab.nav_trace.resources = res;
                        }
                        if !new_issues.is_empty() {
                            tab.record_issues(&new_issues);
                        }
                        self.devtools.issues = tab.issues.clone();
                        self.devtools.nav_trace = Some(tab.nav_trace.clone());
                    }
                }
                if self.poll_mse_video_frame() {
                    self.cached_vp_pixels = None;
                    changed = true;
                }
            } else if let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() {
                let (updated_dom, spa_events, new_title, new_favicon) = if let Ok(mut s) = js_sess.0.try_borrow_mut() {
                    let prev_mut = s.dom_mutations();
                    let _ = s.step_scripts(8);
                    s.tick(8);
                    let spa_events = s.take_spa_nav_events();
                    let dom_opt = if s.dom_mutations() != prev_mut {
                        Some(s.export_dom_tree())
                    } else {
                        None
                    };
                    let title = s.document_title();
                    let fav = s.document_favicon();
                    (dom_opt, spa_events, title, fav)
                } else {
                    (None, Vec::new(), None, None)
                };
                if updated_dom.is_some() || !spa_events.is_empty() {
                    let tab = self.tab_mgr.active_tab_mut();
                    let spa_url_changed = tab.apply_spa_nav_events(&spa_events);
                    if let Some(dom) = updated_dom {
                        tab.live_dom = Some(dom);
                        tab.dom_version = tab.dom_version.wrapping_add(1);
                    }
                    if let Some(t) = new_title {
                        tab.title = t;
                    }
                    if let Some(fav) = new_favicon {
                        tab.favicon_url = Some(fav);
                    }
                    let active_url = tab.url.clone();
                    if spa_url_changed && !self.omnibox_focused {
                        self.omnibox_text = active_url;
                        self.omnibox_cursor = self.omnibox_text.chars().count();
                    }
                    self.cached_dom = None;
                    self.cached_vp_pixels = None;
                    changed = true;
                }
                if self.poll_mse_video_frame() {
                    self.cached_vp_pixels = None;
                    changed = true;
                }
            }
        }

        if self.sync_tab_audio_indicators() {
            changed = true;
        }
        changed
    }

    #[cfg(feature = "std")]
    fn poll_mse_video_frame(&mut self) -> bool {
        if aero_engine::js::active_mse_pipeline_count() == 0 {
            self.mse_clock_start = None;
            return false;
        }
        let target_ms = if let Some(ref clk) = self.live_stream_clock_ms {
            clk.load(std::sync::atomic::Ordering::Relaxed)
        } else {
            let t0 = *self
                .mse_clock_start
                .get_or_insert_with(std::time::Instant::now);
            t0.elapsed().as_millis() as u64
        };
        let Some((mw, mh, margb)) = aero_engine::js::latest_mse_video_frame(target_ms) else {
            return false;
        };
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
                return true;
            }
        }
        false
    }

    /// Returns a tab's live DOM arena if hydrated, avoiding HTML re-parsing.
    fn tab_dom_node(tab: &Tab) -> aero_engine::dom::ArenaDom {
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
            let handled = s.dispatch_dom_event(element_id, event_type);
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

    /// Dispatches IME composition events (`start`, `update`, `end`) to the active page input.
    pub fn handle_ime(&mut self, phase: &str, text: &str) -> bool {
        if self.omnibox_focused {
            if phase == "end" && !text.is_empty() {
                let clean: String = text.chars().filter(|&c| c != '\n' && c != '\r').collect();
                let byte_idx = self
                    .omnibox_text
                    .char_indices()
                    .nth(self.omnibox_cursor)
                    .map(|(i, _)| i)
                    .unwrap_or(self.omnibox_text.len());
                self.omnibox_text.insert_str(byte_idx, &clean);
                self.omnibox_cursor += clean.chars().count();
                return true;
            }
            return false;
        }
        if self.page_input_focused {
            #[cfg(feature = "std")]
            {
                let escaped = text.replace('\\', "\\\\").replace('\'', "\\'");
                let script = format!(
                    "globalThis.__aeroDispatchComposition('{phase}', '{escaped}')"
                );
                return self.sync_active_js_session_dom(&script);
            }
        }
        false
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

        let chrome_h = self.chrome_height() as i32;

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

    /// Handles mouse button release to finalize dragging and dispatch pointerup/mouseup/click.
    pub fn handle_mouse_up(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
        if self.devtools.is_dragging {
            self.devtools.is_dragging = false;
            self.devtools.drag_mode = DevToolsDragMode::None;
            return true;
        }
        let chrome_h = self.chrome_height() as i32;
        if y >= chrome_h {
            let geo = self.layout_geometry(width, height);
            let vx = (x - geo.vp_x as i32).max(0) as f32;
            let vy = (y - chrome_h).max(0) as f32;
            let scroll_y = self.tab_mgr.active_tab().scroll_y;
            let nid = self
                .cached_display_list
                .as_ref()
                .and_then(|dl| dl.hit_test_node_vp(vx, vy, scroll_y));
            let target_action = self
                .cached_display_list
                .as_ref()
                .and_then(|dl| dl.hit_test_action_vp(vx, vy, scroll_y))
                .cloned();
            let mut changed = false;
            if let Some(dom) = self.tab_mgr.active_tab_mut().live_dom.as_mut() {
                if dom.active_node.is_some() {
                    dom.active_node = None;
                    changed = true;
                }
            }
            let pending_href = self.pending_link_href.take();
            let mut link_handled_by_js = false;
            #[cfg(feature = "std")]
            {
                let nid_arg = nid.map(|n| n as i64).unwrap_or(-1);
                let script = format!(
                    "globalThis.__aeroDispatchMouse('mouseup', {vx}, {vy}, 0, 0, 1, false, false, false, false, {nid_arg})"
                );
                if self.sync_active_js_session_dom(&script) {
                    changed = true;
                    link_handled_by_js = true;
                }
            }
            if !matches!(target_action, Some(HitAction::Input { .. })) {
                self.page_input_focused = false;
            }
            if let Some(resolved) = pending_href {
                if !link_handled_by_js || self.tab_mgr.active_tab().js_worker.is_none() && self.tab_mgr.active_tab().js_session.is_none() {
                    self.navigate(&resolved);
                    return true;
                }
                // Even with JS active, if it's a standard link and JS didn't call preventDefault(),
                // we still let JS handle it via SPA router or pending_nav; if JS doesn't, fallback?
                // Wait: in async js_worker mode, sync_active_js_session_dom only queues Eval;
                // if we want normal <a href> links to ALWAYS navigate when not SPA-intercepted,
                // we check if the active page has no js_worker/js_session OR let JS <a href> default click navigate!
            }
            if changed {
                self.refresh_current_page();
                return true;
            }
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
        self.focused_element_id = None;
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
            self.navigate("about:newtab");
            return;
        }
        if url == "about:clear-data?confirm=1" {
            self.history_entries.clear();
            self.save_history_wal();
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
        if url == "aero://policy" || url == "about:policy" {
            let html = self.render_policy_page_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Enterprise Policies".to_owned();
            tab.url = url.to_owned();
            tab.html_source = html;
            self.omnibox_text = url.to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if url == "aero://gpu" || url == "about:gpu" {
            let html = self.render_gpu_diag_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "GPU Internals".to_owned();
            tab.url = url.to_owned();
            tab.html_source = html;
            self.omnibox_text = url.to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if url == "aero://net-internals" || url == "about:net-internals" {
            let html = self.render_net_internals_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Net Internals".to_owned();
            tab.url = url.to_owned();
            tab.html_source = html;
            self.omnibox_text = url.to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if url == "aero://memory" || url == "about:memory" {
            let html = self.render_memory_diag_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Memory Diagnostics".to_owned();
            tab.url = url.to_owned();
            tab.html_source = html;
            self.omnibox_text = url.to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if url == "aero://processes" || url == "about:processes" {
            let html = self.render_processes_diag_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Process Explorer".to_owned();
            tab.url = url.to_owned();
            tab.html_source = html;
            self.omnibox_text = url.to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if let Some(blocklist) = self
            .policy_catalog
            .get("URLBlocklist")
            .and_then(|v| v.as_list())
        {
            if blocklist
                .iter()
                .any(|pat| !pat.is_empty() && url.contains(pat.as_str()))
            {
                self.audit_log.record(
                    "user",
                    "navigate",
                    url,
                    false,
                    "Blocked by URLBlocklist policy",
                );
                let tab = self.tab_mgr.active_tab_mut();
                tab.title = "Blocked by Enterprise Policy".to_owned();
                tab.url = "about:shields?blocked=EnterprisePolicy".to_owned();
                tab.html_source = "<!doctype html><html><body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:40px\"><h1>Blocked by Enterprise Policy</h1><p>This URL is restricted by your organization's URLBlocklist policy.</p></body></html>".to_owned();
                self.omnibox_text = tab.url.clone();
                self.cached_dom = None;
                self.cached_vp_pixels = None;
                self.cached_display_list = None;
                self.cached_dl_meta = None;
                return;
            }
        }
        if url == "about:extensions" {
            let ext_html = self.render_extensions_page_html();
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Extensions".to_owned();
            tab.url = "about:extensions".to_owned();
            tab.html_source = ext_html;
            self.omnibox_text = "about:extensions".to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        if url.starts_with("about:crashed") {
            let crashed_url = self.last_non_internal_url.clone();
            let crashed_title = self.last_non_internal_title.clone();
            let active_tab_id = self.tab_mgr.active_tab().id as u64;
            if let Some(rid) = self.site_isolation.renderer_for_tab(active_tab_id) {
                self.site_isolation.mark_renderer_crashed(rid);
                self.renderer_watchdog.remove_renderer(rid);
            }
            let crashed_html =
                aero_ipc::tab_crashed_html(&crashed_title, &crashed_url, "Renderer SIGKILL");
            let tab = self.tab_mgr.active_tab_mut();
            tab.title = "Tab Crashed".to_owned();
            tab.url = "about:crashed".to_owned();
            tab.html_source = crashed_html;
            self.omnibox_text = "about:crashed".to_owned();
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            return;
        }
        let action = self.shields.evaluate_url(url, &domain);
        let mut target_url = match action {
            aero_engine::shields::UrlAction::Allow(u) => u,
            aero_engine::shields::UrlAction::UpgradeHttps(u) => u,
            aero_engine::shields::UrlAction::Block { reason } => {
                format!("about:shields?blocked={}", reason)
            }
        };
        match self.extension_mgr.evaluate_request(&target_url) {
            aero_engine::extensions::ExtensionNetAction::Allow => {}
            aero_engine::extensions::ExtensionNetAction::Block { extension_id } => {
                target_url = format!("about:shields?blocked=Extension:{extension_id}");
            }
            aero_engine::extensions::ExtensionNetAction::Redirect { to_url } => {
                if !to_url.is_empty() {
                    target_url = to_url;
                }
            }
        }

        let active_id = self.tab_mgr.active_tab().id;
        let (renderer_id, _site_key) = self
            .site_isolation
            .assign_tab(active_id as u64, &target_url);
        self.renderer_watchdog.record_heartbeat(renderer_id, 0);
        #[cfg(feature = "std")]
        if let Some(ref exe) = self.subprocess_exe {
            if let Ok((rid, _pid)) =
                self.supervisor
                    .ensure_renderer_for_site(exe, active_id as u64, &target_url)
            {
                let _ = self.supervisor.send_to_child(
                    rid,
                    &aero_ipc::IpcMessage::Navigate {
                        tab_id: active_id as u64,
                        url: target_url.clone(),
                    },
                );
                let _ = self.supervisor.recv_from_child(rid);
            }
        }
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        let geo = self.layout_geometry(self.viewport_w, self.viewport_h);
        let vp_w = geo.vp_w.max(320);
        let vp_h = geo.vp_h.max(240);
        let dpr = self.scale_factor;
        #[cfg(feature = "std")]
        {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            if Tab::is_live_web_url(&target_url) {
                self.tab_mgr.active_tab_mut().start_navigation_async(
                    &target_url,
                    jar_opt,
                    path_opt,
                    vp_w,
                    vp_h,
                    dpr,
                );
            } else {
                self.tab_mgr.active_tab_mut().navigate_with_viewport(
                    &target_url,
                    &self.shields.stats,
                    jar_opt,
                    path_opt,
                    vp_w,
                    vp_h,
                    dpr,
                );
                self.sync_cookie_jar();
            }
        }
        #[cfg(not(feature = "std"))]
        self.tab_mgr
            .navigate_active(&target_url, &self.shields.stats);
        if crate::pdf::is_pdf_bytes(self.tab_mgr.active_tab().html_source.as_bytes()) {
            let raw_pdf = self.tab_mgr.active_tab().html_source.as_bytes().to_vec();
            let title_hint = self.tab_mgr.active_tab().title.clone();
            self.open_pdf_bytes(&title_hint, &raw_pdf);
        }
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
        self.cached_vp_pixels = None;
        self.cached_display_list = None;
        self.cached_dl_meta = None;
        self.page_input_focused = false;
        self.focused_element_id = None;
        self.stop_media_for_tab(active_id);
        self.sync_tab_audio_indicators();
        self.vortex.reset_for_url(&target_url);
        if VortexOverlayState::should_show_on_url(&target_url) {
            self.vortex.request_preview(&target_url);
        }
        self.sync_oopifs_for_active_tab();
        self.refresh_current_page();
    }

    /// Enables real OS subprocess spawning (Renderer, Network, GPU, Utility) using `exe`.
    #[cfg(feature = "std")]
    pub fn enable_multiprocess_spawning(&mut self, exe: std::path::PathBuf) {
        let _ =
            self.supervisor
                .ensure_service_process(&exe, aero_ipc::ProcessRole::Network, 10_001);
        let _ = self
            .supervisor
            .ensure_service_process(&exe, aero_ipc::ProcessRole::Gpu, 10_002);
        let _ = self.supervisor.ensure_service_process(
            &exe,
            aero_ipc::ProcessRole::Utility {
                kind: "decoder".to_owned(),
            },
            10_003,
        );
        self.subprocess_exe = Some(exe);
    }

    /// Polls isolated child processes for crashes (`SIGKILL`/exit) and updates affected tabs
    /// to the graceful "Tab Crashed" recovery page without affecting other tabs or browser UI.
    #[cfg(feature = "std")]
    pub fn poll_subprocesses(&mut self) -> bool {
        let crashes = self.supervisor.poll_crashes();
        if crashes.is_empty() {
            return false;
        }
        let mut updated = false;
        for (rid, affected_tabs, default_html) in crashes {
            self.site_isolation.mark_renderer_crashed(rid);
            self.renderer_watchdog.remove_renderer(rid);
            let reason = if default_html.contains("OOM") {
                "Renderer Out of Memory (OOM) — isolated process terminated"
            } else {
                "Renderer process terminated unexpectedly"
            };
            for tid in affected_tabs {
                for tab in &mut self.tab_mgr.tabs {
                    if tab.id as u64 == tid {
                        let orig_url = tab.url.clone();
                        let orig_title = tab.title.clone();
                        tab.title = "Tab Crashed".to_owned();
                        tab.url = "about:crashed".to_owned();
                        tab.html_source =
                            aero_ipc::tab_crashed_html(&orig_title, &orig_url, reason);
                        updated = true;
                    }
                }
            }
        }
        if updated {
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
        }
        updated
    }

    /// Routes cross-site `<iframe>` elements in the active tab to out-of-process renderers (OOPIF).
    pub fn sync_oopifs_for_active_tab(&mut self) {
        let tab = self.tab_mgr.active_tab();
        let tab_id = tab.id as u64;
        let top_url = tab.url.clone();
        let html = tab.html_source.clone();
        let mut search_from = 0usize;
        while let Some(rel) = html[search_from..].find("<iframe") {
            let tag_start = search_from + rel;
            let Some(tag_end_rel) = html[tag_start..].find('>') else {
                break;
            };
            let tag = &html[tag_start..tag_start + tag_end_rel + 1];
            if let Some(src_pos) = tag.find("src=\"") {
                let rest = &tag[src_pos + 5..];
                if let Some(end_q) = rest.find('"') {
                    let iframe_url = &rest[..end_q];
                    if !iframe_url.is_empty() {
                        self.oopif_router.route_iframe(
                            &mut self.site_isolation,
                            tab_id,
                            &top_url,
                            iframe_url,
                        );
                    }
                }
            }
            search_from = tag_start + tag_end_rel + 1;
        }
    }

    // =========================================================================
    // Phase 9: Tab Groups, Containers, Memory-Saver, Find-in-Page, PDF, Session,
    //          Omnibox Autocomplete, Extensions UI, A11y, Localization & IME
    // =========================================================================

    pub fn create_tab_group(&mut self, name: &str, color_rgb: u32) -> u32 {
        let id = self.tab_groups.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        self.tab_groups.push(TabGroup {
            id,
            name: name.to_owned(),
            color_rgb,
            collapsed: false,
        });
        id
    }

    pub fn assign_tab_to_group(&mut self, tab_idx: usize, group_id: Option<u32>) -> bool {
        if let Some(tab) = self.tab_mgr.tabs.get_mut(tab_idx) {
            tab.group_id = group_id;
            true
        } else {
            false
        }
    }

    pub fn toggle_tab_group_collapse(&mut self, group_id: u32) {
        if let Some(g) = self.tab_groups.iter_mut().find(|g| g.id == group_id) {
            g.collapsed = !g.collapsed;
        }
    }

    pub fn toggle_vertical_tabs_collapsed(&mut self) {
        self.vertical_tabs = true;
        self.vertical_tabs_collapsed = !self.vertical_tabs_collapsed;
    }

    pub fn vertical_tab_strip_width(&self) -> usize {
        if !self.vertical_tabs {
            0
        } else if self.vertical_tabs_collapsed {
            44
        } else {
            220
        }
    }

    pub fn toggle_speedreader(&mut self) {
        self.speedreader_enabled = !self.speedreader_enabled;
        if self.speedreader_enabled {
            let idx = self.tab_mgr.active_index;
            self.maybe_apply_speedreader(idx);
        }
    }

    pub fn maybe_apply_speedreader(&mut self, tab_idx: usize) -> bool {
        if !self.speedreader_enabled {
            return false;
        }
        if let Some(tab) = self.tab_mgr.tabs.get_mut(tab_idx) {
            let parsed = aero_engine::html::HtmlParser::parse(&tab.html_source);
            let article = aero_engine::reader::ReaderEngine::extract(&parsed);
            let word_count: usize = article
                .paragraphs
                .iter()
                .map(|p| p.split_whitespace().count())
                .sum();
            if word_count >= 120 && !tab.reader_mode {
                tab.toggle_reader_mode();
                return true;
            }
        }
        false
    }

    pub fn search_tabs(&self, query: &str) -> Vec<(usize, String, String)> {
        let q = query.trim().to_ascii_lowercase();
        self.tab_mgr
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                q.is_empty()
                    || t.title.to_ascii_lowercase().contains(&q)
                    || t.url.to_ascii_lowercase().contains(&q)
            })
            .map(|(i, t)| (i, t.title.clone(), t.url.clone()))
            .collect()
    }

    pub fn discard_inactive_tab(&mut self, idx: usize) -> bool {
        if idx == self.tab_mgr.active_index || idx >= self.tab_mgr.tabs.len() {
            return false;
        }
        self.tab_mgr.tabs[idx].discard();
        true
    }

    pub fn new_tab_in_container(&mut self, url: &str, container_id: u32) -> usize {
        self.new_tab(url);
        let idx = self.tab_mgr.active_index;
        #[cfg(feature = "std")]
        let _container_jar = self.jar_for_container(container_id);
        if let Some(tab) = self.tab_mgr.tabs.get_mut(idx) {
            tab.container_id = container_id;
        }
        idx
    }

    #[cfg(feature = "std")]
    pub fn jar_for_container(&mut self, container_id: u32) -> aero_engine::js::SharedCookieJar {
        if container_id == 0 {
            return self.shared_jar.clone();
        }
        self.container_jars
            .entry(container_id)
            .or_insert_with(|| {
                std::sync::Arc::new(std::sync::Mutex::new(aero_engine::net::CookieJar::new()))
            })
            .clone()
    }

    pub fn switch_profile(&mut self, profile_name: &str) {
        let name = if profile_name.trim().is_empty() {
            "Default"
        } else {
            profile_name.trim()
        };
        self.active_profile = name.to_owned();
        let _ = self.profile_mgr.switch_or_create_profile(name);
        #[cfg(feature = "std")]
        {
            self.shared_jar =
                std::sync::Arc::new(std::sync::Mutex::new(aero_engine::net::CookieJar::new()));
            self.container_jars.clear();
        }
    }

    pub fn start_download(&mut self, url: &str, filename: &str, total_bytes: u64) -> u64 {
        let id = self.downloads.iter().map(|d| d.id).max().unwrap_or(0) + 1;
        self.downloads.push(DownloadItem {
            id,
            url: url.to_owned(),
            filename: filename.to_owned(),
            received_bytes: 0,
            total_bytes,
            state: DownloadState::Downloading,
        });
        self.saved_files.push((filename.to_owned(), url.to_owned()));
        id
    }

    pub fn advance_download(&mut self, id: u64, bytes: u64) -> bool {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            if d.state != DownloadState::Downloading {
                return false;
            }
            d.received_bytes = d.received_bytes.saturating_add(bytes);
            if d.total_bytes > 0 && d.received_bytes >= d.total_bytes {
                d.received_bytes = d.total_bytes;
                d.state = DownloadState::Completed;
            }
            true
        } else {
            false
        }
    }

    pub fn pause_download(&mut self, id: u64) -> bool {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            if d.state == DownloadState::Downloading {
                d.state = DownloadState::Paused;
                return true;
            }
        }
        false
    }

    pub fn resume_download(&mut self, id: u64) -> bool {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            if d.state == DownloadState::Paused {
                d.state = DownloadState::Downloading;
                return true;
            }
        }
        false
    }

    pub fn cancel_download(&mut self, id: u64) -> bool {
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            d.state = DownloadState::Cancelled;
            return true;
        }
        false
    }

    pub fn find_in_page(&mut self, query: &str) -> usize {
        let q = query.to_owned();
        if q.is_empty() {
            self.find_state = FindInPageState::default();
            return 0;
        }
        let hay = self.tab_mgr.active_tab().html_source.to_ascii_lowercase();
        let needle = q.to_ascii_lowercase();
        let count = hay.matches(&needle).count();
        self.find_state = FindInPageState {
            active: true,
            query: q,
            match_count: count,
            current_match: usize::from(count > 0),
        };
        count
    }

    pub fn find_next(&mut self) -> usize {
        if self.find_state.match_count > 0 {
            self.find_state.current_match =
                (self.find_state.current_match % self.find_state.match_count) + 1;
        }
        self.find_state.current_match
    }

    pub fn find_prev(&mut self) -> usize {
        if self.find_state.match_count > 0 {
            self.find_state.current_match = if self.find_state.current_match <= 1 {
                self.find_state.match_count
            } else {
                self.find_state.current_match - 1
            };
        }
        self.find_state.current_match
    }

    pub fn omnibox_suggestions(&self, query: &str) -> Vec<(String, String)> {
        let q = query.trim().to_ascii_lowercase();
        let mut out = Vec::new();
        for b in &self.bookmarks.items {
            let b_title = b.title();
            let b_url = b.url().unwrap_or("");
            if !b_url.is_empty()
                && (q.is_empty()
                    || b_title.to_ascii_lowercase().contains(&q)
                    || b_url.to_ascii_lowercase().contains(&q))
            {
                out.push((b_title.to_owned(), b_url.to_owned()));
            }
        }
        for (title, url) in &self.history_entries {
            if (q.is_empty()
                || title.to_ascii_lowercase().contains(&q)
                || url.to_ascii_lowercase().contains(&q))
                && !out.iter().any(|(_, u)| u == url)
            {
                out.push((title.clone(), url.clone()));
            }
        }
        for tab in &self.tab_mgr.tabs {
            if (q.is_empty()
                || tab.title.to_ascii_lowercase().contains(&q)
                || tab.url.to_ascii_lowercase().contains(&q))
                && !out.iter().any(|(_, u)| u == &tab.url)
            {
                out.push((format!("Tab: {}", tab.title), tab.url.clone()));
            }
        }
        if !q.is_empty() {
            out.push((
                format!("Search: {}", query.trim()),
                self.search_engine.search_url(query.trim()),
            ));
        }
        out.truncate(8);
        out
    }

    pub fn export_session_json(&self) -> String {
        let mut tabs_json = String::from("[");
        for (i, t) in self.tab_mgr.tabs.iter().enumerate() {
            if i > 0 {
                tabs_json.push(',');
            }
            let u = t.url.replace('"', "\\\"");
            let gid = t
                .group_id
                .map(|g| g.to_string())
                .unwrap_or_else(|| "null".to_owned());
            tabs_json.push_str(&format!(
                "{{\"url\":\"{u}\",\"container_id\":{},\"group_id\":{gid}}}",
                t.container_id
            ));
        }
        tabs_json.push(']');
        format!(
            "{{\"active_idx\":{},\"tabs\":{tabs_json}}}",
            self.tab_mgr.active_index
        )
    }

    pub fn restore_session_json(&mut self, json: &str) -> bool {
        let Some(val) = aero_engine::json::parse_json(json) else {
            return false;
        };
        let Some(obj) = val.as_object() else {
            return false;
        };
        let Some(tabs_arr) = obj.get("tabs").and_then(|v| v.as_array()) else {
            return false;
        };
        if tabs_arr.is_empty() {
            return false;
        }
        let active_idx = obj
            .get("active_idx")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as usize;
        self.tab_mgr.tabs.clear();
        for (idx, item) in tabs_arr.iter().enumerate() {
            let Some(tobj) = item.as_object() else {
                continue;
            };
            let url = tobj
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("about:newtab");
            let container_id = tobj
                .get("container_id")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as u32;
            let group_id = tobj
                .get("group_id")
                .and_then(|v| v.as_f64())
                .map(|n| n as u32);
            let mut tab = Tab::new(idx + 1, url, &self.shields.stats);
            tab.container_id = container_id;
            tab.group_id = group_id;
            self.tab_mgr.tabs.push(tab);
        }
        if self.tab_mgr.tabs.is_empty() {
            return false;
        }
        self.tab_mgr.active_index = active_idx.min(self.tab_mgr.tabs.len() - 1);
        self.omnibox_text = self.tab_mgr.active_tab().url.clone();
        self.refresh_current_page();
        true
    }

    #[cfg(feature = "std")]
    pub fn save_session_wal(&self) {
        if let Some(home) = std::env::var_os("HOME") {
            let path = std::path::PathBuf::from(home).join(".aero_session.json");
            let _ = std::fs::write(path, self.export_session_json());
        }
    }

    #[cfg(feature = "std")]
    pub fn load_session_wal(&mut self) -> bool {
        if let Some(home) = std::env::var_os("HOME") {
            let path = std::path::PathBuf::from(home).join(".aero_session.json");
            if let Ok(json) = std::fs::read_to_string(path) {
                return self.restore_session_json(&json);
            }
        }
        false
    }

    pub fn open_pdf_bytes(&mut self, title: &str, data: &[u8]) {
        let html = crate::pdf::parse_pdf_to_html(data, title);
        let tab = self.tab_mgr.active_tab_mut();
        tab.title = format!("{title} (PDF)");
        tab.html_source = html;
        self.cached_dom = None;
        self.cached_vp_pixels = None;
        self.cached_display_list = None;
        self.cached_dl_meta = None;
    }

    pub fn print_active_tab_pdf(&mut self) -> Vec<u8> {
        let url = self.tab_mgr.active_tab().url.clone();
        if let aero_enterprise::DlpDecision::Block { .. } =
            aero_enterprise::DlpEnforcer::check_print(
                &self.policy_catalog,
                &mut self.audit_log,
                &url,
            )
        {
            return Vec::new();
        }
        let tab = self.tab_mgr.active_tab();
        crate::pdf::generate_pdf_from_text(&tab.title, &[&tab.url, "Printed from Aero Browser"])
    }

    pub fn render_policy_page_html(&self) -> String {
        let mut rows = String::new();
        for entry in self.policy_catalog.policies.values() {
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                entry.name,
                entry.category,
                entry.value.display_string(),
                entry.source.as_str()
            ));
        }
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Enterprise Policies - Aero</title></head>\
             <body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:24px\">\
             <h1>Aero Enterprise Policies ({} managed)</h1>\
             <table border=\"1\" cellspacing=\"0\" cellpadding=\"6\" style=\"border-collapse:collapse;width:100%\">\
             <tr><th>Policy</th><th>Category</th><th>Value</th><th>Source</th></tr>{rows}</table></body></html>",
            self.policy_catalog.count()
        )
    }

    pub fn render_gpu_diag_html(&self) -> String {
        format!(
            "<!doctype html><html><body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:24px\">\
             <h1>Aero GPU Internals</h1>\
             <p>Backend: {:?}</p><p>Viewport: {}x{} (DPR {:.2})</p><p>Retained Layers: {}</p></body></html>",
            self.compositor_backend,
            self.viewport_w,
            self.viewport_h,
            self.scale_factor,
            self.retained_compositor.layers.len()
        )
    }

    pub fn render_net_internals_html(&self) -> String {
        format!(
            "<!doctype html><html><body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:24px\">\
             <h1>Aero Net Internals</h1>\
             <p>DoH Enabled: {}</p><p>HTTP/3 QUIC: {}</p><p>Cookies in Jar: {}</p></body></html>",
            self.policy_catalog.get_bool("DnsOverHttpsEnabled", true),
            self.policy_catalog.get_bool("Http3QuicEnabled", true),
            self.cookie_jar.cookies.len()
        )
    }

    pub fn render_memory_diag_html(&self) -> String {
        let discarded = self.tab_mgr.tabs.iter().filter(|t| t.discarded).count();
        format!(
            "<!doctype html><html><body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:24px\">\
             <h1>Aero Memory Diagnostics</h1>\
             <p>Open Tabs: {}</p><p>Discarded (Memory-Saver): {}</p></body></html>",
            self.tab_mgr.tabs.len(),
            discarded
        )
    }

    pub fn render_processes_diag_html(&self) -> String {
        #[cfg(feature = "std")]
        let proc_count = self.supervisor.children.len() + 1;
        #[cfg(not(feature = "std"))]
        let proc_count = 1usize;
        format!(
            "<!doctype html><html><body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:24px\">\
             <h1>Aero Multi-Process Explorer</h1>\
             <p>Active OS Processes: {proc_count}</p><p>Site Isolation: Strict (OOPIF enabled)</p></body></html>"
        )
    }

    pub fn write_crash_minidump(&self, reason: &str) -> Option<String> {
        if !self.policy_catalog.get_bool("CrashMinidumpOptIn", false) {
            return None;
        }
        Some(format!(
            "{{\"browser\":\"Aero/1.0\",\"reason\":\"{}\",\"tabs\":{},\"active_url\":\"{}\"}}",
            reason.replace('"', "\\\""),
            self.tab_mgr.tabs.len(),
            self.tab_mgr.active_tab().url.replace('"', "\\\"")
        ))
    }

    pub fn render_extensions_page_html(&self) -> String {
        let mut cards = String::new();
        for ext in &self.extension_mgr.extensions {
            let perms = ext.manifest.permissions.join(", ");
            let state = if ext.enabled { "Enabled" } else { "Disabled" };
            cards.push_str(&format!(
                "<div class=\"card\"><h3>{} v{} (MV{})</h3><p>{}</p><p>Permissions: {}</p><p>Status: {}</p></div>",
                ext.manifest.name,
                ext.manifest.version,
                ext.manifest.manifest_version,
                ext.manifest.description,
                perms,
                state
            ));
        }
        if cards.is_empty() {
            cards.push_str("<p>No MV3 extensions installed.</p>");
        }
        format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><title>Extensions - Aero</title></head>\
             <body style=\"font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:28px\">\
             <h1>Aero Extensions (MV3)</h1>{cards}</body></html>"
        )
    }

    pub fn active_a11y_tree(&self) -> aero_engine::a11y::A11yTree {
        let dom = aero_engine::html::HtmlParser::parse(&self.tab_mgr.active_tab().html_source);
        aero_engine::a11y::build_a11y_tree(&dom)
    }

    pub fn audit_active_a11y(&self) -> Vec<String> {
        let tree = self.active_a11y_tree();
        aero_engine::a11y::audit_a11y_tree(&tree)
    }

    pub fn set_locale(&mut self, locale: aero_engine::i18n::Locale) {
        self.locale = locale;
    }

    pub fn ui_label(&self, key: aero_engine::i18n::UiStringKey) -> &'static str {
        aero_engine::i18n::tr(self.locale, key)
    }

    pub fn is_rtl_ui(&self) -> bool {
        self.locale.is_rtl()
    }

    pub fn handle_ime_preedit(&mut self, text: &str, cursor_chars: usize) {
        self.ime_state.update_preedit(text, cursor_chars);
    }

    pub fn handle_ime_commit(&mut self, text: &str) {
        let committed = self.ime_state.commit(text);
        for ch in committed.chars() {
            self.handle_key(0, ch);
        }
    }

    /// Navigates back in history for the active tab.
    pub fn go_back(&mut self) -> bool {
        let active_id = self.tab_mgr.active_tab().id;
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        let stats = self.shields.stats;
        let geo = self.layout_geometry(self.viewport_w, self.viewport_h);
        let vp_w = geo.vp_w.max(320);
        let vp_h = geo.vp_h.max(240);
        let dpr = self.scale_factor;
        #[cfg(feature = "std")]
        let res = {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            self.tab_mgr
                .active_tab_mut()
                .go_back_with_viewport(&stats, jar_opt, path_opt, vp_w, vp_h, dpr)
        };
        #[cfg(not(feature = "std"))]
        let res = self.tab_mgr.active_tab_mut().go_back(&stats);
        if res {
            self.sync_cookie_jar();
            let new_url = self.tab_mgr.active_tab().url.clone();
            self.omnibox_text = new_url;
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            self.page_input_focused = false;
            self.focused_element_id = None;
            self.stop_media_for_tab(active_id);
            self.sync_tab_audio_indicators();
        }
        res
    }

    /// Navigates forward in history for the active tab.
    pub fn go_forward(&mut self) -> bool {
        let active_id = self.tab_mgr.active_tab().id;
        let is_priv = self.tab_mgr.active_tab().is_private || self.tab_mgr.active_tab().is_tor;
        let stats = self.shields.stats;
        let geo = self.layout_geometry(self.viewport_w, self.viewport_h);
        let vp_w = geo.vp_w.max(320);
        let vp_h = geo.vp_h.max(240);
        let dpr = self.scale_factor;
        #[cfg(feature = "std")]
        let res = {
            let (jar_opt, path_opt) = if is_priv {
                (None, None)
            } else {
                (Some(self.shared_jar.clone()), Some(Self::cookies_path()))
            };
            self.tab_mgr
                .active_tab_mut()
                .go_forward_with_viewport(&stats, jar_opt, path_opt, vp_w, vp_h, dpr)
        };
        #[cfg(not(feature = "std"))]
        let res = self.tab_mgr.active_tab_mut().go_forward(&stats);
        if res {
            self.sync_cookie_jar();
            let new_url = self.tab_mgr.active_tab().url.clone();
            self.omnibox_text = new_url;
            self.cached_dom = None;
            self.cached_vp_pixels = None;
            self.cached_display_list = None;
            self.cached_dl_meta = None;
            self.page_input_focused = false;
            self.focused_element_id = None;
            self.stop_media_for_tab(active_id);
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
        self.sync_tab_audio_indicators();
        self.omnibox_text = target_url;
        self.omnibox_cursor = self.omnibox_text.chars().count();
        self.omnibox_select_all = url == "about:newtab" || url.is_empty();
        self.omnibox_focused = url == "about:newtab" || url.is_empty();
        self.page_input_focused = false;
        self.focused_element_id = None;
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

    /// Updates hover state for chrome buttons and webpage `:hover` / `mousemove` / `pointermove`.
    pub fn handle_hover(&mut self, x: i32, y: i32, width: usize, height: usize) -> bool {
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
        let mut changed = if mapped != self.hovered_chrome_target {
            self.hovered_chrome_target = mapped;
            true
        } else {
            false
        };
        let chrome_h = self.chrome_height() as i32;
        if y >= chrome_h {
            let geo = self.layout_geometry(width, height);
            let vx = (x - geo.vp_x as i32).max(0) as f32;
            let vy = (y - chrome_h).max(0) as f32;
            let scroll_y = self.tab_mgr.active_tab().scroll_y;
            let nid = self
                .cached_display_list
                .as_ref()
                .and_then(|dl| dl.hit_test_node(vx, vy + scroll_y))
                .map(|id| aero_engine::dom::NodeId(id as u32));
            let hover_diff = if let Some(dom) = self.tab_mgr.active_tab_mut().live_dom.as_mut() {
                if dom.hovered_node != nid {
                    dom.hovered_node = nid;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if hover_diff {
                self.refresh_current_page();
                changed = true;
            }
            #[cfg(feature = "std")]
            {
                let nid_arg = nid.map(|n| n.0 as i64).unwrap_or(-1);
                let script = format!(
                    "globalThis.__aeroDispatchMouse('mousemove', {vx}, {vy}, 0, 0, 0, false, false, false, false, {nid_arg})"
                );
                if self.sync_active_js_session_dom(&script) {
                    changed = true;
                }
            }
        }
        changed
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
                self.focused_element_id = None;
                self.bookmark_dialog_open = false;
                self.refresh_current_page();
                true
            }
            ChromeClickTarget::BookmarkStar => {
                self.omnibox_focused = false;
                self.page_input_focused = false;
                self.focused_element_id = None;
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
            ChromeClickTarget::ToggleIssues => {
                self.devtools.is_open = true;
                self.devtools.active_tab = DevToolsTab::Issues;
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
                    let vy = y - self.chrome_height() as i32 + self.active_tab().scroll_y as i32;
                    let links: Vec<String> = {
                        let dom = self
                            .cached_dom
                            .get_or_insert_with(|| Self::tab_dom_node(self.tab_mgr.active_tab()));
                        dom.get_elements_by_tag_name("a")
                            .into_iter()
                            .filter_map(|aid| dom.element_data(aid)?.href().map(|s| s.to_owned()))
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
                    let vy = y - self.chrome_height() as i32;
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

                // Floating Vortex IDM Video Badge & Quality Dropdown
                let geo = self.layout_geometry(width, height);
                let page_title = self.active_tab().title.clone();
                let show_floating_vortex =
                    self.active_tab().scroll_y < 40.0 || self.vortex.dropdown_open;
                if show_floating_vortex
                    && self
                        .vortex
                        .handle_click(x, y, &geo, &active_url, &page_title)
                {
                    return true;
                }

                // Generic interactive hit-testing for ALL websites (<a href>, <button>, <input>)
                let vy = y - self.chrome_height() as i32;
                if vy >= 0 {
                    let scroll_y = self.active_tab().scroll_y;
                    let vx = (x - geo.vp_x as i32).max(0) as f32;
                    let vy_f = vy as f32;
                    let nid = self
                        .cached_display_list
                        .as_ref()
                        .and_then(|dl| dl.hit_test_node_vp(vx, vy_f, scroll_y));
                    let target_action = self
                        .cached_display_list
                        .as_ref()
                        .and_then(|dl| dl.hit_test_action_vp(vx, vy_f, scroll_y))
                        .cloned();
                    self.pending_link_href = None;
                    #[cfg(feature = "std")]
                    {
                        let nid_arg = nid.map(|n| n as i64).unwrap_or(-1);
                        let script = format!(
                            "globalThis.__aeroDispatchMouse('mousedown', {vx}, {vy_f}, 0, 1, 1, false, false, false, false, {nid_arg})"
                        );
                        self.sync_active_js_session_dom(&script);
                    }
                    match target_action {
                        Some(HitAction::Link(href)) => {
                            self.page_input_focused = false;
                            self.focused_element_id = None;
                            let resolved = Url::parse(&active_url)
                                .and_then(|base| base.resolve(&href))
                                .map(|u| u.display_string())
                                .unwrap_or(href);
                            if self.tab_mgr.active_tab().js_worker.is_none()
                                && self.tab_mgr.active_tab().js_session.is_none()
                            {
                                self.navigate(&resolved);
                            } else {
                                self.pending_link_href = Some(resolved);
                            }
                            return true;
                        }
                        Some(HitAction::Input {
                            name, input_type, ..
                        }) => {
                            self.page_input_focused = true;
                            self.focused_element_id = if name.is_empty() {
                                None
                            } else {
                                Some(name.clone())
                            };
                            if !name.is_empty() {
                                #[cfg(feature = "std")]
                                {
                                    self.dispatch_active_js_event(&name, "focus");
                                }
                            }
                            if input_type == "checkbox" || input_type == "radio" {
                                self.refresh_current_page();
                            }
                            return true;
                        }
                        Some(HitAction::SubmitButton { .. }) => {
                            return true;
                        }
                        None => {
                            return nid.is_some();
                        }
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

    #[cfg(feature = "std")]
    fn sync_active_js_session_dom(&mut self, script: &str) -> bool {
        if let Some(worker) = self.tab_mgr.active_tab().js_worker.clone() {
            return worker
                .cmd_tx
                .send(crate::tab::JsWorkerCmd::Eval(script.to_owned()))
                .is_ok();
        }
        let Some(js_sess) = self.tab_mgr.active_tab().js_session.clone() else {
            return false;
        };
        let (ok, updated_dom) = if let Ok(mut s) = js_sess.0.try_borrow_mut() {
            let prev_mut = s.dom_mutations();
            let res = s.eval_script(script);
            s.tick(16);
            let dom = if s.dom_mutations() != prev_mut {
                Some(s.export_dom_tree())
            } else {
                None
            };
            (res.is_ok(), dom)
        } else {
            (false, None)
        };
        if let Some(dom) = updated_dom {
            let tab = self.tab_mgr.active_tab_mut();
            tab.live_dom = Some(dom);
            tab.dom_version = tab.dom_version.wrapping_add(1);
            self.cached_dom = None;
            self.cached_vp_pixels = None;
        }
        ok
    }

    /// Pastes text into the active input (Omnibox or focused DOM input).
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
            #[cfg(feature = "std")]
            {
                let escaped = clean.replace('\\', "\\\\").replace('\'', "\\'");
                let script = format!("globalThis.__aeroDispatchPaste('{}')", escaped);
                return self.sync_active_js_session_dom(&script);
            }
        }
        false
    }

    /// Copies text from the active input (Omnibox), enforcing enterprise DLP policy.
    pub fn copy_text(&mut self) -> Option<String> {
        let url = self.tab_mgr.active_tab().url.clone();
        if let aero_enterprise::DlpDecision::Block { .. } =
            aero_enterprise::DlpEnforcer::check_clipboard_copy(
                &self.policy_catalog,
                &mut self.audit_log,
                &url,
            )
        {
            return None;
        }
        if self.omnibox_focused {
            self.clipboard_text = self.omnibox_text.clone();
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
                    self.focused_element_id = None;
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
            if key_code == 27 {
                self.page_input_focused = false;
                if let Some(prev_id) = self.focused_element_id.take() {
                    #[cfg(feature = "std")]
                    self.dispatch_active_js_event(&prev_id, "blur");
                    let _ = prev_id;
                }
                return true;
            }
            #[cfg(feature = "std")]
            {
                let mut buf = [0u8; 4];
                let ch_str = if !ch.is_control() && ch != '\0' {
                    ch.encode_utf8(&mut buf)
                        .replace('\\', "\\\\")
                        .replace('\'', "\\'")
                } else {
                    String::new()
                };
                let script = format!(
                    "globalThis.__aeroDispatchKey({},'{}',{},{},{},{})",
                    key_code, ch_str, ctrl, false, false, false
                );
                self.sync_active_js_session_dom(&script);
            }
            return true;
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
            // Escape dismisses any open menu, submenu, or shields flyout
            if key_code == 27 {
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

            #[cfg(feature = "std")]
            {
                let mut buf = [0u8; 4];
                let ch_str = if !ch.is_control() && ch != '\0' {
                    ch.encode_utf8(&mut buf)
                        .replace('\\', "\\\\")
                        .replace('\'', "\\'")
                } else {
                    String::new()
                };
                let script = format!(
                    "globalThis.__aeroDispatchKey({},'{}',{},{},{},{})",
                    key_code, ch_str, ctrl, false, false, false
                );
                let _ = self.sync_active_js_session_dom(&script);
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

    /// Handles scroll wheel or key navigation and dispatches `wheel` and `scroll` DOM events.
    pub fn handle_scroll(&mut self, delta_y: f32) -> bool {
        #[cfg(feature = "std")]
        {
            let script = format!(
                "globalThis.__aeroDispatchWheel(0, 0, 0, {delta_y}, 0, false, false, false, false, -1)"
            );
            let _ = self.sync_active_js_session_dom(&script);
        }
        let max_scroll = self.tab_mgr.active_tab().max_scroll;
        let tab = self.tab_mgr.active_tab_mut();
        let new_scroll = (tab.scroll_y + delta_y).clamp(0.0, max_scroll);
        if (new_scroll - tab.scroll_y).abs() > 0.01 {
            tab.scroll_y = new_scroll;
            #[cfg(feature = "std")]
            {
                let sync_script = format!(
                    "if (typeof globalThis.__aeroSyncScroll === 'function') globalThis.__aeroSyncScroll(window.scrollX || 0, {new_scroll});"
                );
                let _ = self.sync_active_js_session_dom(&sync_script);
            }
            true
        } else {
            false
        }
    }

    fn sync_compositor_layers_and_present(
        &mut self,
        dl: &DisplayList,
        vp_slice: &mut [u32],
        vp_w: usize,
        vp_h: usize,
        scroll_y: f32,
        paint_all_now: bool,
    ) {
        let tab_id = self.tab_mgr.active_tab().id as u64;
        self.retained_compositor.layers.clear();
        if let Some((y0, y1)) = dl.fixed_sticky_band(vp_h, scroll_y) {
            let mut flow_buf = vec![0xFF_FF_FF_FF; vp_w * vp_h];
            dl.paint_layer_band(&mut flow_buf, vp_w, vp_h, vp_h, scroll_y, 0.0, false);

            let band_h = y1 - y0;
            let mut band_buf = flow_buf[y0 * vp_w..y1 * vp_w].to_vec();
            dl.paint_layer_band(&mut band_buf, vp_w, band_h, vp_h, scroll_y, y0 as f32, true);

            let mut base_layer = aero_gfx::compositor::RetainedLayer::new(
                tab_id,
                0.0,
                0.0,
                vp_w as u32,
                vp_h as u32,
                0xFF_FF_FF_FF,
            );
            base_layer.pixels = flow_buf;
            base_layer.clear_damage();
            self.retained_compositor.layers.push(base_layer);

            let mut fixed_layer = aero_gfx::compositor::RetainedLayer::new(
                tab_id | (1u64 << 32),
                0.0,
                y0 as f32,
                vp_w as u32,
                band_h as u32,
                0xFF_FF_FF_FF,
            );
            fixed_layer.pixels = band_buf;
            fixed_layer.clear_damage();
            self.retained_compositor.layers.push(fixed_layer);
        } else {
            if paint_all_now {
                vp_slice.fill(0xFF_FF_FF_FF);
                dl.paint(vp_slice, vp_w, vp_h, scroll_y);
            }
            let mut layer = aero_gfx::compositor::RetainedLayer::new(
                tab_id,
                0.0,
                0.0,
                vp_w as u32,
                vp_h as u32,
                0xFF_FF_FF_FF,
            );
            layer.pixels = vp_slice.to_vec();
            layer.clear_damage();
            self.retained_compositor.layers.push(layer);
        }

        #[cfg(feature = "std")]
        {
            self.compositor.resize(vp_w as u32, vp_h as u32);
            self.compositor
                .composite_to_xrgb(&self.retained_compositor, vp_slice);
        }
        #[cfg(not(feature = "std"))]
        self.retained_compositor
            .composite_to_surface(vp_slice, vp_w, vp_h);
    }

    fn render_viewport_surface(&mut self, vp_slice: &mut [u32], vp_w: usize, vp_h: usize) -> f32 {
        let vp_len = vp_w * vp_h;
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
        if let Some((cw, ch, cs, ref cu, clen, creader, ref buf, content_h)) = self.cached_vp_pixels
        {
            if cw == vp_w
                && ch == vp_h
                && cs == scroll_i
                && cu == &cur_url
                && clen == cur_html_len
                && creader == cur_reader
                && buf.len() == vp_len
            {
                vp_slice.copy_from_slice(buf);
                #[cfg(feature = "std")]
                {
                    self.compositor.resize(vp_w as u32, vp_h as u32);
                    self.compositor
                        .composite_to_xrgb(&self.retained_compositor, vp_slice);
                }
                #[cfg(not(feature = "std"))]
                self.retained_compositor
                    .composite_to_surface(vp_slice, vp_w, vp_h);
                return content_h;
            }
        }

        let dl_cache_hit = match (&self.cached_display_list, &self.cached_dl_meta) {
            (Some(_), Some((dw, dh, du, dlen, dreader, _, depoch))) => {
                *dw == vp_w
                    && *dh == vp_h
                    && du == &cur_url
                    && *dlen == cur_html_len
                    && *dreader == cur_reader
                    && *depoch == self.last_image_epoch
            }
            _ => false,
        };

        if dl_cache_hit {
            let content_h = self.cached_dl_meta.as_ref().map(|m| m.5).unwrap_or(0.0);
            if let Some(dl) = self.cached_display_list.take() {
                self.sync_compositor_layers_and_present(
                    &dl,
                    vp_slice,
                    vp_w,
                    vp_h,
                    cur_scroll_y,
                    true,
                );
                self.cached_display_list = Some(dl);
                self.cached_vp_pixels = Some((
                    vp_w,
                    vp_h,
                    scroll_i,
                    cur_url,
                    cur_html_len,
                    cur_reader,
                    vp_slice.to_vec(),
                    content_h,
                ));
                return content_h;
            }
        }

        let (ch, dl) = {
            let active_tab = self.tab_mgr.active_tab();
            #[cfg(feature = "std")]
            {
                let mse_frame = self.live_stream_frame.as_ref().and_then(|f| f.lock().ok().and_then(|g| g.clone()));
                let mse_dims = self.live_stream_dims.as_ref().and_then(|d| d.lock().ok().map(|g| *g));
                let resolve_img = |src: &str| -> Option<aero_engine::media::ImageSurface> {
                    if src == "__aero_mse_video__" {
                        if let (Some(pixels), Some((w, h))) = (&mse_frame, mse_dims) {
                            if w > 0 && h > 0 && pixels.len() >= w * h {
                                return Some(aero_engine::media::ImageSurface {
                                    width: w,
                                    height: h,
                                    pixels: pixels.clone(),
                                });
                            }
                        }
                        return None;
                    }
                    Tab::resolve_cached_image_for_base(&cur_url, src)
                };
                if let Some(ref dom) = active_tab.live_dom {
                    render_dom_to_surface_with_images(
                        dom,
                        vp_slice,
                        vp_w,
                        vp_h,
                        cur_scroll_y,
                        Some(&resolve_img),
                    )
                } else {
                    render_html_to_surface_with_images(
                        &active_tab.html_source,
                        vp_slice,
                        vp_w,
                        vp_h,
                        cur_scroll_y,
                        Some(&resolve_img),
                    )
                }
            }
            #[cfg(not(feature = "std"))]
            {
                if let Some(ref dom) = active_tab.live_dom {
                    render_dom_to_surface(dom, vp_slice, vp_w, vp_h, cur_scroll_y)
                } else {
                    render_html_to_surface(
                        &active_tab.html_source,
                        vp_slice,
                        vp_w,
                        vp_h,
                        cur_scroll_y,
                    )
                }
            }
        };
        self.sync_compositor_layers_and_present(&dl, vp_slice, vp_w, vp_h, cur_scroll_y, false);
        self.cached_display_list = Some(dl);
        self.cached_dl_meta = Some((
            vp_w,
            vp_h,
            cur_url.clone(),
            cur_html_len,
            cur_reader,
            ch,
            self.last_image_epoch,
        ));
        self.cached_vp_pixels = Some((
            vp_w,
            vp_h,
            scroll_i,
            cur_url,
            cur_html_len,
            cur_reader,
            vp_slice.to_vec(),
            ch,
        ));
        ch
    }

    /// Renders the complete browser interface (Chrome, Page Viewport, DevTools, Shields Flyout)
    /// into a 32-bit XRGB frame buffer surface.
    pub fn render(&mut self, surface: &mut [u32], width: usize, height: usize) {
        if width == 0 || height == 0 || surface.len() < width * height {
            return;
        }
        self.set_viewport(width, height, self.scale_factor);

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
                    let content_height = self.render_viewport_surface(vp_slice, width, geo.vp_h);
                    self.tab_mgr.active_tab_mut().max_scroll =
                        (content_height - geo.vp_h as f32).max(0.0);
                }
            } else {
                // Viewport has custom width/offset (Right or Left dock)
                let mut vp_buffer = vec![0; geo.vp_w * geo.vp_h];
                let content_height =
                    self.render_viewport_surface(&mut vp_buffer, geo.vp_w, geo.vp_h);
                self.tab_mgr.active_tab_mut().max_scroll =
                    (content_height - geo.vp_h as f32).max(0.0);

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
        let show_vortex = self.active_tab().scroll_y < 40.0
            || self.vortex.dropdown_open
            || self.vortex.status_text.is_some();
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
    /// Stops the active tab's background video/audio stream pipeline cleanly.
    #[cfg(feature = "std")]
    pub fn stop_live_video_stream(&mut self) {
        let active_id = self.tab_mgr.active_tab().id;
        self.stop_media_for_tab(active_id);
        self.sync_tab_audio_indicators();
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
