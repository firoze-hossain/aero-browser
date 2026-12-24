//! # AeroEngine Unified WebPage Runtime
//!
//! Coordinates the full enterprise browser engine pipeline in pure Rust (`no_std + alloc`):
//! 1. Enterprise Security & Privacy (`ShieldEngine`, `ContentSecurityPolicy`, `allows_mixed_content`, `CookieJar`)
//! 2. Resource loading & caching (`ResourceCache`, `BlobStore`, `DataUri`, `ResourceFetcher`)
//! 3. HTML5 DOM parsing (`HtmlParser` -> `Rc<RefCell<Node>>`)
//! 4. JavaScript execution (`AeroJS` `JsRuntime` with live DOM bindings & timers)
//! 5. Incremental Dirty-Bit Style & Layout Caching (skips reflow on pure scroll!)
//! 6. DisplayList generation & viewport-culled software rasterization (`DisplayList::paint`)
//! 7. Media playback (`MediaPlayer` for `<video>` / `<audio>`)

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, rc::Rc, string::String, vec::Vec};
#[cfg(feature = "std")]
use std::rc::Rc;

use core::cell::RefCell;

use crate::css::{self, Color, CssParser, StyleSheet};
use crate::dom::ArenaDom;
use crate::extensions::{ExtensionManager, ExtensionNetAction, RunAt};
use crate::html::HtmlParser;
#[cfg(feature = "std")]
use crate::js::JsEngineBackend;
use crate::layout::{build_layout_tree, Dimensions};
use crate::media::MediaPlayer;
use crate::net::{BlobStore, CookieJar, ResourceCache, ResourceFetcher, Url};
use crate::reader::{ArticleContent, ReaderEngine};
use crate::render::{
    build_display_list, build_display_list_with_images, DisplayList, ImageResolver,
};
use crate::security::{
    allows_mixed_content, ContentSecurityPolicy, Origin, PermissionPolicy, ResourceKind,
};
use crate::shields::{ShieldEngine, UrlAction};
use crate::style::build_style_tree;

/// Performance & telemetry metrics for DevTools and enterprise diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct EngineMetrics {
    pub dom_nodes: usize,
    pub style_rules: usize,
    pub display_items: usize,
    pub reflow_count: u64,
    pub paint_count: u64,
    pub blocked_mixed_content: u64,
    pub blocked_csp: u64,
}

/// Complete, self-contained enterprise browser page engine instance.
pub struct WebPage {
    pub url: Option<Url>,
    pub origin: Option<Origin>,
    pub title: String,
    pub dom: Rc<RefCell<ArenaDom>>,
    pub stylesheet: StyleSheet,
    #[cfg(feature = "std")]
    pub js: Option<Box<dyn JsEngineBackend>>,
    pub shields: ShieldEngine,
    pub extensions: ExtensionManager,
    pub csp: ContentSecurityPolicy,
    pub permissions: PermissionPolicy,
    pub cookies: CookieJar,
    pub cache: ResourceCache,
    pub blobs: BlobStore,
    pub media_players: Vec<MediaPlayer>,
    pub scroll_y: f32,
    pub content_height: f32,
    pub metrics: EngineMetrics,
    // Incremental dirty-bit cache
    dirty_layout: bool,
    cached_viewport: (usize, usize),
    cached_display_list: DisplayList,
    cached_bg_color: Color,
    external_css_texts: Vec<String>,
}

impl WebPage {
    pub fn new() -> Self {
        let dom = Rc::new(RefCell::new(ArenaDom::new()));
        WebPage {
            url: None,
            origin: None,
            title: "New Tab".to_owned(),
            dom,
            stylesheet: css::default_user_agent_stylesheet(),
            #[cfg(feature = "std")]
            js: None,
            shields: ShieldEngine::new(),
            extensions: ExtensionManager::new(),
            csp: ContentSecurityPolicy::default(),
            permissions: PermissionPolicy::default(),
            cookies: CookieJar::new(),
            cache: ResourceCache::new(),
            blobs: BlobStore::new(),
            media_players: Vec::new(),
            scroll_y: 0.0,
            content_height: 0.0,
            metrics: EngineMetrics::default(),
            dirty_layout: true,
            cached_viewport: (0, 0),
            cached_display_list: DisplayList::new(),
            cached_bg_color: Color::rgb(11, 15, 25),
            external_css_texts: Vec::new(),
        }
    }

    /// Marks the page layout/style as dirty so the next `render()` performs a full reflow.
    pub fn invalidate(&mut self) {
        self.dirty_layout = true;
    }

    /// Scrolls vertically, clamped to `[0, max_scroll]`, reusing cached DisplayList.
    pub fn scroll_by(&mut self, delta_y: f32, viewport_h: usize) {
        let max_scroll = (self.content_height - viewport_h as f32).max(0.0);
        self.scroll_y = (self.scroll_y + delta_y).clamp(0.0, max_scroll);
    }

    /// Evaluates Security (CSP + Mixed Content) and Privacy (Shields) before loading a subresource.
    fn can_load_subresource(&mut self, resolved_url: &str, kind: ResourceKind) -> Option<String> {
        let current_host = self.url.as_ref().map(|u| u.host.as_str()).unwrap_or("");
        let target_url = Url::parse(resolved_url)?;

        if let Some(ref page_origin) = self.origin {
            if !allows_mixed_content(page_origin, &target_url, kind) {
                self.metrics.blocked_mixed_content += 1;
                return None;
            }
            if !self.csp.allows(kind, &target_url, page_origin) {
                self.metrics.blocked_csp += 1;
                return None;
            }
        }

        if let ExtensionNetAction::Block { .. } = self.extensions.evaluate_request(resolved_url) {
            return None;
        }

        match self.shields.evaluate_url(resolved_url, current_host) {
            UrlAction::Allow(u) | UrlAction::UpgradeHttps(u) => Some(u),
            UrlAction::Block { .. } => None,
        }
    }

    /// Loads raw HTML (plus optional external resource fetcher for `<link>` and `<script>`),
    /// enforces CSP/Mixed-Content/Shields, executes JS, and builds the active stylesheet.
    pub fn load_html(
        &mut self,
        base_url: Option<&str>,
        html: &str,
        mut fetcher: Option<&mut dyn ResourceFetcher>,
    ) {
        self.url = base_url.and_then(Url::parse);
        self.origin = self.url.as_ref().map(Origin::from_url);
        self.scroll_y = 0.0;
        self.media_players.clear();
        self.dirty_layout = true;

        let parsed = HtmlParser::parse(html);
        self.title = parsed.title().unwrap_or_else(|| "Aero Page".to_owned());
        self.metrics.dom_nodes = parsed.nodes.len();

        let css_urls = parsed.collect_stylesheet_urls();
        let scripts = parsed.collect_scripts();

        *self.dom.borrow_mut() = parsed;

        self.external_css_texts.clear();
        let mut sheet = css::default_user_agent_stylesheet();
        if let Some(ref mut f) = fetcher {
            for href in css_urls {
                let resolved = self
                    .url
                    .as_ref()
                    .and_then(|b| b.resolve(&href))
                    .map(|u| u.display_string())
                    .unwrap_or(href);
                if let Some(u) = self.can_load_subresource(&resolved, ResourceKind::Style) {
                    if let Some(cached) = self.cache.get(&u) {
                        if let Ok(css_str) = core::str::from_utf8(&cached.body) {
                            self.external_css_texts.push(css_str.to_owned());
                            sheet.extend(CssParser::parse(css_str));
                        }
                    } else if let Ok(resp) = f.fetch(&u) {
                        if let Ok(css_str) = core::str::from_utf8(&resp.body) {
                            self.external_css_texts.push(css_str.to_owned());
                            sheet.extend(CssParser::parse(css_str));
                        }
                    }
                }
            }
        }
        crate::extract_embedded_styles(&self.dom.borrow(), &mut sheet);
        if let Some(ref page_url) = self.url {
            for ext_css in self.extensions.matching_css(page_url) {
                self.external_css_texts.push(ext_css.clone());
                sheet.extend(CssParser::parse(&ext_css));
            }
        }
        self.metrics.style_rules = sheet.rules.len();
        self.stylesheet = sheet;

        if let Some(ref page_url) = self.url {
            self.extensions
                .run_content_scripts(page_url, RunAt::DocumentStart, &self.dom);
        }

        #[cfg(feature = "std")]
        {
            if self.permissions.allow_scripts {
                let page_url_str = self
                    .url
                    .as_ref()
                    .map(|u| u.display_string())
                    .unwrap_or_else(|| "https://aero.local/".to_owned());
                let mut external_scripts: Vec<(String, String)> = Vec::new();
                for (src_opt, _inline) in &scripts {
                    if let Some(src) = src_opt {
                        let resolved = self
                            .url
                            .as_ref()
                            .and_then(|b| b.resolve(src))
                            .map(|u| u.display_string())
                            .unwrap_or_else(|| src.clone());
                        if let Some(u) = self.can_load_subresource(&resolved, ResourceKind::Script)
                        {
                            if let Some(ref mut f) = fetcher {
                                if let Ok(resp) = f.fetch(&u) {
                                    if let Ok(js_str) = core::str::from_utf8(&resp.body) {
                                        external_scripts.push((u, js_str.to_owned()));
                                    }
                                }
                            }
                        }
                    }
                }
                let http_fn: crate::js::SharedHttpFn = std::sync::Arc::new(move |_, u, _, _| {
                    external_scripts
                        .iter()
                        .find(|(eu, _)| eu == u)
                        .map(|(_, body)| {
                            crate::js::HttpFetchResponse::text(u, 200, Vec::new(), body.clone())
                        })
                });
                let html_now = {
                    let b = self.dom.borrow();
                    b.outer_html(b.doc_id)
                };
                if let Some(mut sess) =
                    crate::js::create_js_backend(&page_url_str, &html_now, 1024, 768, http_fn)
                {
                    sess.tick(16);
                    *self.dom.borrow_mut() = sess.export_dom_tree();
                    self.js = Some(sess);
                } else {
                    self.js = None;
                }
            } else {
                self.js = None;
            }
        }
        #[cfg(not(feature = "std"))]
        let _ = scripts;

        let dom_ref = self.dom.borrow();
        for tag in &["video", "audio"] {
            for nid in dom_ref.get_elements_by_tag_name(tag) {
                let mut player = MediaPlayer::new();
                if let Some(src) = dom_ref.element_data(nid).and_then(|e| e.src()) {
                    player.load(src, 0.0);
                }
                self.media_players.push(player);
            }
        }
        drop(dom_ref);

        if let Some(ref page_url) = self.url {
            self.extensions
                .run_content_scripts(page_url, RunAt::DocumentEnd, &self.dom);
        }

        #[cfg(feature = "std")]
        if let Some(ref mut sess) = self.js {
            let prev = sess.dom_mutations();
            sess.tick(16);
            if sess.dom_mutations() != prev {
                *self.dom.borrow_mut() = sess.export_dom_tree();
            }
        }

        if let Some(ref page_url) = self.url {
            self.extensions
                .run_content_scripts(page_url, RunAt::DocumentIdle, &self.dom);
        }
    }

    /// Advances JS timers and active media players by `delta_sec`.
    pub fn tick(&mut self, delta_sec: f64) {
        #[cfg(feature = "std")]
        if let Some(ref mut sess) = self.js {
            let prev = sess.dom_mutations();
            let ms = (delta_sec.max(0.0) * 1000.0) as u64;
            sess.tick(ms.max(1));
            if sess.dom_mutations() != prev {
                *self.dom.borrow_mut() = sess.export_dom_tree();
                self.dirty_layout = true;
            }
        }
        for player in &mut self.media_players {
            player.tick(delta_sec);
        }
    }

    /// Extracts Reader Mode content for the current DOM.
    pub fn extract_reader_article(&self) -> ArticleContent {
        ReaderEngine::extract(&self.dom.borrow())
    }

    /// Performs incremental style cascade, layout reflow (only when dirty or resized),
    /// and viewport-culled rasterization.
    pub fn render(
        &mut self,
        surface: &mut [u32],
        viewport_w: usize,
        viewport_h: usize,
    ) -> (f32, &DisplayList) {
        self.render_with_images(surface, viewport_w, viewport_h, None)
    }

    /// Renders the page with an optional external image resolver (`<img>`, CSS `url(...)`).
    pub fn render_with_images(
        &mut self,
        surface: &mut [u32],
        viewport_w: usize,
        viewport_h: usize,
        image_resolver: Option<ImageResolver<'_>>,
    ) -> (f32, &DisplayList) {
        if self.dirty_layout || self.cached_viewport != (viewport_w, viewport_h) {
            let dom_ref = self.dom.borrow();
            if self.cached_viewport != (viewport_w, viewport_h) {
                let mut rebuilt = css::default_user_agent_stylesheet();
                for css_txt in &self.external_css_texts {
                    rebuilt.extend(CssParser::parse_with_viewport(
                        css_txt,
                        viewport_w as f32,
                        viewport_h as f32,
                    ));
                }
                crate::extract_embedded_styles_with_viewport(
                    &dom_ref,
                    &mut rebuilt,
                    viewport_w as f32,
                    viewport_h as f32,
                );
                self.metrics.style_rules = rebuilt.rules.len();
                self.stylesheet = rebuilt;
            }
            let styled_root = build_style_tree(&dom_ref, &self.stylesheet, None);
            let mut layout_root = build_layout_tree(&styled_root);

            let mut viewport_dims = Dimensions::default();
            viewport_dims.content.width = viewport_w as f32;
            viewport_dims.content.height = viewport_h as f32;
            layout_root.layout_with_quirks(
                viewport_dims,
                (viewport_w as f32, viewport_h as f32),
                dom_ref.quirks_mode,
            );

            self.content_height = layout_root.dimensions.content.height.max(viewport_h as f32);
            self.cached_display_list = match image_resolver {
                Some(res) => build_display_list_with_images(&layout_root, res),
                None => build_display_list(&layout_root),
            };
            self.cached_bg_color = styled_root
                .background_color()
                .or_else(|| {
                    for c in &styled_root.children {
                        if matches!(c.node.tag_name(), Some("body") | Some("html")) {
                            if let Some(bg) = c.background_color() {
                                return Some(bg);
                            }
                        }
                        for gc in &c.children {
                            if gc.node.tag_name() == Some("body") {
                                if let Some(bg) = gc.background_color() {
                                    return Some(bg);
                                }
                            }
                        }
                    }
                    None
                })
                .unwrap_or(Color::WHITE);
            self.cached_viewport = (viewport_w, viewport_h);
            self.dirty_layout = false;
            self.metrics.reflow_count += 1;
            self.metrics.display_items = self.cached_display_list.items.len();
        }

        let bg_xrgb = self.cached_bg_color.to_xrgb();
        for p in surface.iter_mut() {
            *p = bg_xrgb;
        }

        self.cached_display_list
            .paint(surface, viewport_w, viewport_h, self.scroll_y);
        self.metrics.paint_count += 1;

        (self.content_height, &self.cached_display_list)
    }
}

impl Default for WebPage {
    fn default() -> Self {
        Self::new()
    }
}
