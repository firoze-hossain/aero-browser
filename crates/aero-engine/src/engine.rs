//! # AeroEngine Unified WebPage Runtime
//!
//! Coordinates the full browser engine pipeline in pure Rust (`no_std + alloc`):
//! 1. Privacy & Security evaluation (`ShieldEngine`, `CookieJar`, `Url`)
//! 2. Resource loading & caching (`ResourceCache`, `ResourceFetcher`)
//! 3. HTML5 DOM parsing (`HtmlParser` -> `Rc<RefCell<Node>>`)
//! 4. JavaScript execution (`AeroJS` `JsRuntime` with live DOM bindings & timers)
//! 5. CSS3 cascade (`default_user_agent_stylesheet` + `<style>` + `<link rel="stylesheet">`)
//! 6. Layout reflow (Block, Inline, Flexbox, Grid, Table, Positioned)
//! 7. DisplayList generation & software rasterization (`DisplayList::paint`)
//! 8. Media playback (`MediaPlayer` for `<video>` / `<audio>`)

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    rc::Rc,
    string::String,
    vec::Vec,
};
#[cfg(feature = "std")]
use std::rc::Rc;

use core::cell::RefCell;

use crate::css::{self, Color, CssParser, StyleSheet};
use crate::dom::Node;
use crate::html::HtmlParser;
use crate::js::JsRuntime;
use crate::layout::{build_layout_tree, Dimensions};
use crate::media::MediaPlayer;
use crate::net::{CookieJar, ResourceCache, ResourceFetcher, Url};
use crate::reader::{ArticleContent, ReaderEngine};
use crate::render::{build_display_list, DisplayList};
use crate::shields::{ShieldEngine, UrlAction};
use crate::style::build_style_tree;

/// Complete, self-contained browser page engine instance.
pub struct WebPage {
    pub url: Option<Url>,
    pub title: String,
    pub dom: Rc<RefCell<Node>>,
    pub stylesheet: StyleSheet,
    pub js: JsRuntime,
    pub shields: ShieldEngine,
    pub cookies: CookieJar,
    pub cache: ResourceCache,
    pub media_players: Vec<MediaPlayer>,
    pub scroll_y: f32,
    pub content_height: f32,
}

impl WebPage {
    pub fn new() -> Self {
        let dom = Rc::new(RefCell::new(Node::new_document(Vec::new())));
        let js = JsRuntime::new(dom.clone());
        WebPage {
            url: None,
            title: "New Tab".to_owned(),
            dom,
            stylesheet: css::default_user_agent_stylesheet(),
            js,
            shields: ShieldEngine::new(),
            cookies: CookieJar::new(),
            cache: ResourceCache::new(),
            media_players: Vec::new(),
            scroll_y: 0.0,
            content_height: 0.0,
        }
    }

    /// Loads raw HTML (plus optional external resource fetcher for `<link>` and `<script>`),
    /// executes inline/external JS, and builds the active stylesheet.
    pub fn load_html(
        &mut self,
        base_url: Option<&str>,
        html: &str,
        mut fetcher: Option<&mut dyn ResourceFetcher>,
    ) {
        self.url = base_url.and_then(Url::parse);
        self.scroll_y = 0.0;
        self.media_players.clear();

        let parsed = HtmlParser::parse(html);
        self.title = parsed.title().unwrap_or_else(|| "Aero Page".to_owned());

        let css_urls = parsed.collect_stylesheet_urls();
        let scripts = parsed.collect_scripts();

        *self.dom.borrow_mut() = parsed;
        self.js = JsRuntime::new(self.dom.clone());

        // Build stylesheet: UA + external <link> + embedded <style>
        let mut sheet = css::default_user_agent_stylesheet();
        let current_host = self.url.as_ref().map(|u| u.host.as_str()).unwrap_or("");

        if let Some(ref mut f) = fetcher {
            for href in css_urls {
                let resolved = self
                    .url
                    .as_ref()
                    .and_then(|b| b.resolve(&href))
                    .map(|u| u.display_string())
                    .unwrap_or(href);
                if let UrlAction::Allow(u) | UrlAction::UpgradeHttps(u) =
                    self.shields.evaluate_url(&resolved, current_host)
                {
                    if let Some(cached) = self.cache.get(&u) {
                        if let Ok(css_str) = core::str::from_utf8(&cached.body) {
                            sheet.extend(CssParser::parse(css_str));
                        }
                    } else if let Ok(resp) = f.fetch(&u) {
                        if let Ok(css_str) = core::str::from_utf8(&resp.body) {
                            sheet.extend(CssParser::parse(css_str));
                        }
                    }
                }
            }
        }
        crate::extract_embedded_styles(&self.dom.borrow(), &mut sheet);
        self.stylesheet = sheet;

        // Execute scripts in document order
        for (src_opt, inline_code) in scripts {
            if let Some(src) = src_opt {
                let resolved = self
                    .url
                    .as_ref()
                    .and_then(|b| b.resolve(&src))
                    .map(|u| u.display_string())
                    .unwrap_or(src);
                if let UrlAction::Allow(u) | UrlAction::UpgradeHttps(u) =
                    self.shields.evaluate_url(&resolved, current_host)
                {
                    if let Some(ref mut f) = fetcher {
                        if let Ok(resp) = f.fetch(&u) {
                            if let Ok(js_str) = core::str::from_utf8(&resp.body) {
                                let _ = self.js.eval(js_str);
                            }
                        }
                    }
                }
            } else if !inline_code.trim().is_empty() {
                let _ = self.js.eval(&inline_code);
            }
        }

        // Initialize MediaPlayers for any <video> / <audio> elements
        let dom_ref = self.dom.borrow();
        for tag in &["video", "audio"] {
            for node in dom_ref.get_elements_by_tag_name(tag) {
                let mut player = MediaPlayer::new();
                if let Some(src) = node.element_data().and_then(|e| e.src()) {
                    player.load(src, 0.0);
                }
                self.media_players.push(player);
            }
        }
        drop(dom_ref);

        self.js.dispatch_event("DOMContentLoaded");
        self.js.flush_timers();
    }

    /// Advances JS timers and active media players by `delta_sec`.
    pub fn tick(&mut self, delta_sec: f64) {
        self.js.flush_timers();
        for player in &mut self.media_players {
            player.tick(delta_sec);
        }
    }

    /// Extracts Reader Mode content for the current DOM.
    pub fn extract_reader_article(&self) -> ArticleContent {
        ReaderEngine::extract(&self.dom.borrow())
    }

    /// Performs full style cascade, layout reflow, display list generation, and rasterization.
    pub fn render(
        &mut self,
        surface: &mut [u32],
        viewport_w: usize,
        viewport_h: usize,
    ) -> (f32, DisplayList) {
        let dom_ref = self.dom.borrow();
        let mut sheet = self.stylesheet.clone();
        // Re-extract embedded styles in case JS mutated <style>
        let styled_root = build_style_tree(&dom_ref, &sheet, None);
        let mut layout_root = build_layout_tree(&styled_root);

        let mut viewport_dims = Dimensions::default();
        viewport_dims.content.width = viewport_w as f32;
        layout_root.layout(viewport_dims);

        self.content_height = layout_root.dimensions.content.height.max(viewport_h as f32);
        let display_list = build_display_list(&layout_root);

        let bg_color = styled_root
            .background_color()
            .unwrap_or(Color::rgb(11, 15, 25));
        let bg_xrgb = bg_color.to_xrgb();
        for p in surface.iter_mut() {
            *p = bg_xrgb;
        }

        display_list.paint(surface, viewport_w, viewport_h, self.scroll_y);
        (self.content_height, display_list)
    }
}

impl Default for WebPage {
    fn default() -> Self {
        Self::new()
    }
}
