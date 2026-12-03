//! # Aero Tab Manager
//!
//! Handles multi-tab session state, navigation history stack, scroll offsets,
//! and page loading lifecycle for Aero Browser.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec::Vec,
};

use aero_engine::net::{InternalPages, Url};
use aero_engine::shields::ShieldStats;

/// Video metadata representation for authentic YouTube experience.
#[derive(Debug, Clone)]
pub struct YouTubeVideo {
    pub video_id: String,
    pub title: String,
    pub channel: String,
    pub views: String,
    pub duration: String,
    pub published: String,
    pub description: String,
    pub verified: bool,
}

/// Live YouTube comment item displayed below the video description.
#[derive(Debug, Clone)]
pub struct YouTubeComment {
    pub author: String,
    pub published: String,
    pub text: String,
    pub likes: String,
    pub replies: String,
}

#[cfg(feature = "std")]
#[derive(Clone)]
pub struct SharedJsSession(pub std::rc::Rc<std::cell::RefCell<aero_engine::js::JsTabSession>>);

#[cfg(feature = "std")]
impl SharedJsSession {
    pub fn new(session: aero_engine::js::JsTabSession) -> Self {
        Self(std::rc::Rc::new(std::cell::RefCell::new(session)))
    }
}

#[cfg(feature = "std")]
impl std::fmt::Debug for SharedJsSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedJsSession").finish()
    }
}

/// A single browser tab instance.
#[derive(Debug, Clone)]
pub struct Tab {
    pub id: usize,
    pub title: String,
    pub url: String,
    pub html_source: String,
    pub scroll_y: f32,
    pub max_scroll: f32,
    pub is_loading: bool,
    pub history: Vec<String>,
    pub history_index: usize,
    pub reader_mode: bool,
    pub has_playing_audio: bool,
    pub is_private: bool,
    pub is_tor: bool,
    #[cfg(feature = "std")]
    pub js_session: Option<SharedJsSession>,
    pub live_dom: Option<aero_engine::dom::Node>,
    pub dom_version: u64,
}

impl Tab {
    pub fn new(id: usize, url: &str, stats: &ShieldStats) -> Self {
        #[cfg(feature = "std")]
        let (title, html, js_session) = Self::load_page_with_session(url, stats, None, None);
        #[cfg(feature = "std")]
        let live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        #[cfg(not(feature = "std"))]
        let (title, html) = Self::load_page(url, stats);
        #[cfg(not(feature = "std"))]
        let live_dom = None;
        Tab {
            id,
            title,
            url: url.to_owned(),
            html_source: html,
            scroll_y: 0.0,
            max_scroll: 0.0,
            is_loading: false,
            history: vec![url.to_owned()],
            history_index: 0,
            reader_mode: false,
            has_playing_audio: false,
            is_private: false,
            is_tor: false,
            #[cfg(feature = "std")]
            js_session,
            live_dom,
            dom_version: 0,
        }
    }

    pub fn navigate(&mut self, url: &str, stats: &ShieldStats) {
        #[cfg(feature = "std")]
        self.navigate_with_cookies(url, stats, None, None);
        #[cfg(not(feature = "std"))]
        {
            let (title, html) = Self::load_page(url, stats);
            self.url = url.to_owned();
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            if self.history_index + 1 < self.history.len() {
                self.history.truncate(self.history_index + 1);
            }
            self.history.push(url.to_owned());
            self.history_index = self.history.len() - 1;
        }
    }

    #[cfg(feature = "std")]
    pub fn navigate_with_cookies(
        &mut self,
        url: &str,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) {
        let (title, html, js_session) =
            Self::load_page_with_session(url, stats, cookie_jar, cookies_path);
        self.url = url.to_owned();
        self.title = title;
        self.html_source = html;
        self.scroll_y = 0.0;
        self.reader_mode = false;
        self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        self.dom_version = self.dom_version.wrapping_add(1);
        self.js_session = js_session;

        // Truncate forward history if navigating to new URL
        if self.history_index + 1 < self.history.len() {
            self.history.truncate(self.history_index + 1);
        }
        self.history.push(url.to_owned());
        self.history_index = self.history.len() - 1;
    }

    pub fn can_go_back(&self) -> bool {
        self.history_index > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_index + 1 < self.history.len()
    }

    pub fn go_back(&mut self, stats: &ShieldStats) -> bool {
        #[cfg(feature = "std")]
        return self.go_back_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        if self.can_go_back() {
            self.history_index -= 1;
            let url = self.history[self.history_index].clone();
            let (title, html) = Self::load_page(&url, stats);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            true
        } else {
            false
        }
    }

    #[cfg(feature = "std")]
    pub fn go_back_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> bool {
        if self.can_go_back() {
            self.history_index -= 1;
            let url = self.history[self.history_index].clone();
            let (title, html, js_session) =
                Self::load_page_with_session(&url, stats, cookie_jar, cookies_path);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
            self.dom_version = self.dom_version.wrapping_add(1);
            self.js_session = js_session;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self, stats: &ShieldStats) -> bool {
        #[cfg(feature = "std")]
        return self.go_forward_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        if self.can_go_forward() {
            self.history_index += 1;
            let url = self.history[self.history_index].clone();
            let (title, html) = Self::load_page(&url, stats);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            true
        } else {
            false
        }
    }

    #[cfg(feature = "std")]
    pub fn go_forward_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> bool {
        if self.can_go_forward() {
            self.history_index += 1;
            let url = self.history[self.history_index].clone();
            let (title, html, js_session) =
                Self::load_page_with_session(&url, stats, cookie_jar, cookies_path);
            self.url = url;
            self.title = title;
            self.html_source = html;
            self.scroll_y = 0.0;
            self.reader_mode = false;
            self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
            self.dom_version = self.dom_version.wrapping_add(1);
            self.js_session = js_session;
            true
        } else {
            false
        }
    }

    pub fn reload(&mut self, stats: &ShieldStats) {
        #[cfg(feature = "std")]
        self.reload_with_cookies(stats, None, None);
        #[cfg(not(feature = "std"))]
        {
            let (title, html) = Self::load_page(&self.url, stats);
            self.title = title;
            self.html_source = html;
        }
    }

    #[cfg(feature = "std")]
    pub fn reload_with_cookies(
        &mut self,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) {
        let (title, html, js_session) =
            Self::load_page_with_session(&self.url, stats, cookie_jar, cookies_path);
        self.title = title;
        self.html_source = html;
        self.live_dom = js_session.as_ref().map(|s| s.0.borrow().export_dom_tree());
        self.dom_version = self.dom_version.wrapping_add(1);
        self.js_session = js_session;
    }

    pub fn toggle_reader_mode(&mut self) {
        self.reader_mode = !self.reader_mode;
    }

    #[cfg(feature = "std")]
    #[cfg(feature = "std")]
    fn css_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, String>>,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    #[cfg(feature = "std")]
    fn js_asset_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<std::collections::HashMap<String, String>>,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    #[cfg(feature = "std")]
    fn image_cache() -> &'static std::sync::Mutex<
        std::collections::HashMap<String, Option<aero_engine::media::ImageSurface>>,
    > {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<
                std::collections::HashMap<String, Option<aero_engine::media::ImageSurface>>,
            >,
        > = std::sync::OnceLock::new();
        CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
    }

    /// Resolves a cached (or live-fetched) external image URL into an `ImageSurface`.
    #[cfg(feature = "std")]
    pub fn resolve_cached_image(src: &str) -> Option<aero_engine::media::ImageSurface> {
        let key = src.trim();
        if key.is_empty() || key.starts_with("data:") {
            return None;
        }
        if let Ok(guard) = Self::image_cache().lock() {
            if let Some(cached) = guard.get(key) {
                return cached.clone();
            }
        }
        None
    }

    #[cfg(feature = "std")]
    fn find_attr_value<'a>(
        tag_slice: &'a str,
        tag_lower: &str,
        attr_name: &str,
    ) -> Option<&'a str> {
        let mut search = 0usize;
        while let Some(pos) = tag_lower[search..].find(attr_name) {
            let abs = search + pos;
            let prev = if abs > 0 {
                tag_lower.as_bytes()[abs - 1]
            } else {
                b' '
            };
            if prev.is_ascii_whitespace() || prev == b'<' {
                let after = &tag_slice[abs + attr_name.len()..];
                let quote = after.chars().next().unwrap_or('"');
                let val = if quote == '"' || quote == '\'' {
                    after[1..].split(quote).next().unwrap_or("")
                } else {
                    after.split_whitespace().next().unwrap_or("")
                };
                return Some(val);
            }
            search = abs + attr_name.len();
        }
        None
    }

    #[cfg(feature = "std")]
    fn rewrite_css_urls(base_css_url: &str, css: &str) -> String {
        let mut out = String::with_capacity(css.len());
        let lower = css.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("url(") {
            let start = pos + rel;
            out.push_str(&css[pos..start + 4]);
            let after = &css[start + 4..];
            if let Some(end_rel) = after.find(')') {
                let raw_inner = after[..end_rel].trim();
                let quote = if raw_inner.starts_with('"')
                    && raw_inner.ends_with('"')
                    && raw_inner.len() >= 2
                {
                    "\""
                } else if raw_inner.starts_with('\'')
                    && raw_inner.ends_with('\'')
                    && raw_inner.len() >= 2
                {
                    "'"
                } else {
                    ""
                };
                let unquoted = raw_inner.trim_matches(|c| c == '"' || c == '\'').trim();
                if !unquoted.is_empty()
                    && !unquoted.starts_with("data:")
                    && !unquoted.starts_with('#')
                {
                    let abs = Self::resolve_web_url(base_css_url, unquoted);
                    out.push_str(quote);
                    out.push_str(&abs);
                    out.push_str(quote);
                } else {
                    out.push_str(raw_inner);
                }
                out.push(')');
                pos = start + 4 + end_rel + 1;
            } else {
                out.push_str(after);
                pos = css.len();
                break;
            }
        }
        if pos < css.len() {
            out.push_str(&css[pos..]);
        }
        out
    }

    #[cfg(feature = "std")]
    fn resolve_web_url(base: &str, rel: &str) -> String {
        let r = rel.trim();
        if r.starts_with("http://") || r.starts_with("https://") || r.starts_with("data:") {
            return r.to_owned();
        }
        if r.starts_with("//") {
            let scheme = if base.starts_with("http://") {
                "http:"
            } else {
                "https:"
            };
            return format!("{}{}", scheme, r);
        }
        if let Some(u) = Url::parse(base) {
            let port_part =
                if (u.scheme == "https" && u.port == 443) || (u.scheme == "http" && u.port == 80) {
                    String::new()
                } else {
                    format!(":{}", u.port)
                };
            let origin = format!("{}://{}{}", u.scheme, u.host, port_part);
            if r.starts_with('/') {
                return format!("{}{}", origin, r);
            }
            let dir = match u.path.rfind('/') {
                Some(idx) => &u.path[..=idx],
                None => "/",
            };
            return format!("{}{}{}", origin, dir, r);
        }
        r.to_owned()
    }

    #[cfg(feature = "std")]
    fn inject_external_stylesheets_and_urls(base_url: &str, html: &str) -> String {
        let mut candidates: Vec<(i32, String)> = Vec::new();
        let mut inline_data_css = String::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel_idx) = lower[pos..].find("<link") {
            let tag_start = pos + rel_idx;
            let Some(tag_end_rel) = lower[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + tag_end_rel + 1;
            let tag_slice = &html[tag_start..tag_end];
            let tag_lower = &lower[tag_start..tag_end];
            let is_print_only = (tag_lower.contains("media=\"print\"")
                || tag_lower.contains("media='print'"))
                && !tag_lower.contains("onload");
            if tag_lower.contains("stylesheet")
                && !is_print_only
                && !tag_lower.contains("media=\"not all\"")
            {
                if let Some(url_raw) = Self::find_attr_value(tag_slice, tag_lower, "href=") {
                    if url_raw.starts_with("data:text/css") {
                        if let Some((_, payload)) = url_raw.split_once(',') {
                            let decoded = aero_engine::net::percent_decode(payload);
                            if let Ok(s) = String::from_utf8(decoded) {
                                inline_data_css.push_str(&s);
                                inline_data_css.push('\n');
                            }
                        }
                    } else if !url_raw.is_empty() {
                        let abs = Self::resolve_web_url(base_url, url_raw);
                        let abs_l = abs.to_ascii_lowercase();
                        // Skip only alternate accessibility / dark themes (keep primitives & all main/light sheets!)
                        if !abs_l.contains("high_contrast")
                            && !abs_l.contains("colorblind")
                            && !abs_l.contains("tritanopia")
                            && !abs_l.contains("dark_dimmed")
                            && !abs_l.contains("/dark-")
                        {
                            let priority = if abs_l.contains("primitives") {
                                0
                            } else if abs_l.contains("/light-") {
                                1
                            } else if abs_l.contains("primer")
                                || abs_l.contains("global")
                                || abs_l.contains("site")
                                || abs_l.contains("styles-")
                                || abs_l.contains("main")
                                || abs_l.contains("app")
                            {
                                2
                            } else {
                                3
                            };
                            if !candidates.iter().any(|(_, u)| u == &abs) {
                                candidates.push((priority, abs));
                            }
                        }
                    }
                }
            }
            pos = tag_end;
        }
        candidates.sort_by_key(|(p, _)| *p);
        candidates.truncate(64);

        let fetched_css: Vec<String> = std::thread::scope(|s| {
            let handles: Vec<_> = candidates
                .iter()
                .map(|(_, abs)| {
                    let abs = abs.clone();
                    s.spawn(move || {
                        if let Some(c) = Self::css_cache().lock().ok().and_then(|m| m.get(&abs).cloned()) {
                            return Some(c);
                        }
                        let fetched_txt = Self::http2_client()
                            .get(&abs)
                            .timeout(std::time::Duration::from_secs(4))
                            .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                            .header("Accept", "text/css,*/*;q=0.1")
                            .send()
                            .ok()
                            .filter(|r| r.status().is_success() || r.status().is_redirection())
                            .and_then(|r| r.text().ok());
                        if let Some(txt) = fetched_txt {
                            let owned = if txt.len() > 1_500_000 {
                                let mut end = 1_500_000;
                                while end > 0 && !txt.is_char_boundary(end) {
                                    end -= 1;
                                }
                                let slice = &txt[..end];
                                if let Some(brace) = slice.rfind('}') {
                                    slice[..=brace].to_owned()
                                } else {
                                    String::new()
                                }
                            } else {
                                txt
                            };
                            let rewritten = Self::rewrite_css_urls(&abs, &owned);
                            if let Ok(mut m) = Self::css_cache().lock() {
                                m.insert(abs, rewritten.clone());
                            }
                            return Some(rewritten);
                        }
                        None
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().ok().flatten())
                .collect()
        });

        let mut combined_css = inline_data_css;
        for css in fetched_css {
            if combined_css.len() >= 6_000_000 {
                break;
            }
            combined_css.push_str(&css);
            combined_css.push('\n');
        }

        // Rewrite protocol-relative and root-relative src/href so external images and links resolve
        let mut out = html.to_owned();
        if let Some(u) = Url::parse(base_url) {
            let port_part =
                if (u.scheme == "https" && u.port == 443) || (u.scheme == "http" && u.port == 80) {
                    String::new()
                } else {
                    format!(":{}", u.port)
                };
            let origin = format!("{}://{}{}", u.scheme, u.host, port_part);
            let proto = format!("{}:", u.scheme);
            out = out
                .replace("src=\"//", &format!("src=\"{}//", proto))
                .replace("href=\"//", &format!("href=\"{}//", proto))
                .replace("src='//", &format!("src='{}//", proto))
                .replace("href='//", &format!("href='{}//", proto))
                .replace("src=\"/", &format!("src=\"{}/", origin))
                .replace("href=\"/", &format!("href=\"{}/", origin))
                .replace("src='/", &format!("src='{}/", origin))
                .replace("href='/", &format!("href='{}/", origin));
            out = Self::resolve_relative_img_srcs(base_url, &out);
        }

        if !combined_css.is_empty() {
            let style_block = format!("<style>\n{}\n</style>", combined_css);
            if let Some(head_end) = out.to_ascii_lowercase().find("</head>") {
                out.insert_str(head_end, &style_block);
            } else {
                out = format!("{}{}", style_block, out);
            }
        }
        Self::prefetch_page_images(base_url, &out);
        out
    }

    #[cfg(feature = "std")]
    fn prefetch_page_images(base_url: &str, html: &str) {
        let mut urls: Vec<String> = Vec::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel) = lower[pos..].find("<img") {
            let start = pos + rel;
            let Some(end_rel) = lower[start..].find('>') else {
                break;
            };
            let end = start + end_rel + 1;
            let slice = &html[start..end];
            let lslice = &lower[start..end];
            if let Some(src) = Self::find_attr_value(slice, lslice, "src=").or_else(|| {
                Self::find_attr_value(slice, lslice, "srcset=")
                    .and_then(|ss| ss.split(',').next())
                    .and_then(|first| first.split_whitespace().next())
            }) {
                if !src.is_empty() && !src.starts_with("data:") {
                    let abs = Self::resolve_web_url(base_url, src);
                    if !urls.contains(&abs) {
                        urls.push(abs);
                    }
                }
            }
            pos = end;
            if urls.len() >= 48 {
                break;
            }
        }

        // Also scan CSS url(...) image assets
        let mut cpos = 0usize;
        while urls.len() < 48 {
            let Some(rel) = lower[cpos..].find("url(") else {
                break;
            };
            let start = cpos + rel + 4;
            let Some(end_rel) = html[start..].find(')') else {
                break;
            };
            let raw = html[start..start + end_rel]
                .trim()
                .trim_matches(|c| c == '"' || c == '\'');
            let rl = raw.to_ascii_lowercase();
            if (rl.starts_with("http://") || rl.starts_with("https://"))
                && !rl.ends_with(".woff2")
                && !rl.ends_with(".woff")
                && !rl.ends_with(".ttf")
                && !rl.ends_with(".eot")
                && !rl.ends_with(".css")
                && !rl.ends_with(".js")
                && !urls.iter().any(|u| u == raw)
            {
                urls.push(raw.to_owned());
            }
            cpos = start + end_rel + 1;
        }

        let missing: Vec<String> = {
            let Ok(guard) = Self::image_cache().lock() else {
                return;
            };
            let shields = Self::shields_v2_engine();
            urls.into_iter()
                .filter(|u| {
                    !guard.contains_key(u)
                        && !shields.should_block(
                            u,
                            "",
                            aero_engine::shields::RequestResourceType::Image,
                        )
                })
                .collect()
        };
        if missing.is_empty() {
            return;
        }

        std::thread::scope(|s| {
            let handles: Vec<_> = missing
                .into_iter()
                .map(|img_url| {
                    s.spawn(move || {
                        let decoded = Self::http2_client()
                            .get(&img_url)
                            .timeout(std::time::Duration::from_secs(3))
                            .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                            .header("Accept", "image/png,image/jpeg,image/webp,image/gif,image/svg+xml,*/*;q=0.8")
                            .send()
                            .ok()
                            .filter(|r| r.status().is_success() || r.status().is_redirection())
                            .and_then(|r| r.bytes().ok())
                            .and_then(|b| aero_engine::media::ImageSurface::decode_auto(&b));
                        (img_url, decoded)
                    })
                })
                .collect();
            if let Ok(mut guard) = Self::image_cache().lock() {
                for h in handles {
                    if let Ok((u, surf)) = h.join() {
                        guard.insert(u, surf);
                    }
                }
            }
        });
    }

    #[cfg(feature = "std")]
    #[cfg(feature = "std")]
    fn extract_base_url(final_url: &str, html: &str) -> String {
        let scan_len = html.len().min(32_768);
        let slice = &html[..scan_len];
        let lower = slice.to_ascii_lowercase();
        if let Some(pos) = lower.find("<base") {
            if let Some(end_rel) = lower[pos..].find('>') {
                let tag_slice = &slice[pos..pos + end_rel + 1];
                let tag_lower = &lower[pos..pos + end_rel + 1];
                if let Some(href) = Self::find_attr_value(tag_slice, tag_lower, "href=") {
                    let trimmed = href.trim();
                    if !trimmed.is_empty() {
                        return Self::resolve_web_url(final_url, trimmed);
                    }
                }
            }
        }
        final_url.to_owned()
    }

    #[cfg(feature = "std")]
    fn resolve_relative_img_srcs(base_url: &str, html: &str) -> String {
        let lower = html.to_ascii_lowercase();
        let mut out = String::with_capacity(html.len());
        let mut cursor = 0usize;
        while let Some(rel) = lower[cursor..].find("<img") {
            let tag_start = cursor + rel;
            let Some(end_rel) = lower[tag_start..].find('>') else {
                break;
            };
            let tag_end = tag_start + end_rel + 1;
            out.push_str(&html[cursor..tag_start]);
            let tag_slice = &html[tag_start..tag_end];
            let tag_lower = &lower[tag_start..tag_end];
            let mut replaced = None;
            if let Some(raw_src) = Self::find_attr_value(tag_slice, tag_lower, "src=") {
                let s = raw_src.trim();
                if !s.is_empty()
                    && !s.starts_with("http://")
                    && !s.starts_with("https://")
                    && !s.starts_with("data:")
                    && !s.starts_with("//")
                    && !s.starts_with('/')
                {
                    let abs = Self::resolve_web_url(base_url, s);
                    if let Some(pos) = tag_slice.find(raw_src) {
                        let mut new_tag = String::with_capacity(tag_slice.len() + abs.len());
                        new_tag.push_str(&tag_slice[..pos]);
                        new_tag.push_str(&abs);
                        new_tag.push_str(&tag_slice[pos + raw_src.len()..]);
                        replaced = Some(new_tag);
                    }
                }
            }
            if let Some(nt) = replaced {
                out.push_str(&nt);
            } else {
                out.push_str(tag_slice);
            }
            cursor = tag_end;
        }
        out.push_str(&html[cursor..]);
        out
    }

    #[cfg(feature = "std")]
    pub fn http3_request(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
    ) -> Option<HttpTextResponse> {
        let (status, hdrs, bytes) =
            crate::http3::request_h3(method, url, body.map(|s| s.as_bytes()), headers, 6)?;
        Some((status, hdrs, String::from_utf8_lossy(&bytes).into_owned()))
    }

    #[cfg(feature = "std")]
    pub fn shields_v2_engine() -> &'static aero_engine::shields::CompiledFilterEngine {
        static ENGINE: std::sync::OnceLock<aero_engine::shields::CompiledFilterEngine> =
            std::sync::OnceLock::new();
        ENGINE.get_or_init(|| {
            aero_engine::shields::CompiledFilterEngine::compile(
                "||doubleclick.net^\n\
                 ||googlesyndication.com^\n\
                 ||google-analytics.com^$script\n\
                 ||googletagmanager.com^$script\n\
                 ||scorecardresearch.com^\n\
                 ||taboola.com^\n\
                 ||outbrain.com^\n\
                 ||facebook.net/en_US/fbevents.js\n",
            )
        })
    }

    #[cfg(feature = "std")]
    pub fn partitioned_http_cache(
    ) -> &'static std::sync::Mutex<aero_engine::net::PartitionedHttpCache> {
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<aero_engine::net::PartitionedHttpCache>,
        > = std::sync::OnceLock::new();
        CACHE
            .get_or_init(|| std::sync::Mutex::new(aero_engine::net::PartitionedHttpCache::new(512)))
    }

    #[cfg(feature = "std")]
    pub fn resolve_dot(domain: &str) -> Result<Vec<String>, String> {
        use std::io::{Read, Write};
        use std::sync::Arc;

        let mut root_store = rustls::RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = Arc::new(
            rustls::ClientConfig::builder()
                .with_root_certificates(root_store)
                .with_no_client_auth(),
        );
        let server_name = rustls::pki_types::ServerName::try_from("cloudflare-dns.com")
            .map_err(|e| format!("DoT SNI error: {e}"))?;
        let conn = rustls::ClientConnection::new(config, server_name)
            .map_err(|e| format!("DoT TLS error: {e}"))?;
        let tcp = std::net::TcpStream::connect_timeout(
            &"1.1.1.1:853".parse().unwrap(),
            std::time::Duration::from_secs(4),
        )
        .map_err(|e| format!("DoT TCP connect failed: {e}"))?;
        let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(4)));
        let _ = tcp.set_write_timeout(Some(std::time::Duration::from_secs(4)));
        let mut tls = rustls::StreamOwned::new(conn, tcp);

        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        for (qtype, is_v6) in [
            (aero_engine::net::DnsRecordType::Aaaa, true),
            (aero_engine::net::DnsRecordType::A, false),
        ] {
            let pkt = aero_engine::net::build_dns_query_packet(domain, qtype, 0x4454);
            let len_prefix = (pkt.len() as u16).to_be_bytes();
            tls.write_all(&len_prefix)
                .and_then(|_| tls.write_all(&pkt))
                .and_then(|_| tls.flush())
                .map_err(|e| format!("DoT write failed: {e}"))?;
            let mut rlen_buf = [0u8; 2];
            if tls.read_exact(&mut rlen_buf).is_ok() {
                let rlen = u16::from_be_bytes(rlen_buf) as usize;
                let mut rbuf = vec![0u8; rlen.min(4096)];
                if tls.read_exact(&mut rbuf).is_ok() {
                    let (mut r6, mut r4) = aero_engine::net::parse_dns_response_ips(&rbuf);
                    if is_v6 {
                        v6.append(&mut r6);
                    } else {
                        v4.append(&mut r4);
                    }
                }
            }
        }
        let ordered = aero_engine::net::happy_eyeballs_order(&v6, &v4);
        if ordered.is_empty() {
            Err(format!("DoT resolution returned no records for {}", domain))
        } else {
            Ok(ordered)
        }
    }

    #[cfg(feature = "std")]
    pub fn resolve_proxy_for_host(host: &str) -> String {
        aero_engine::net::ProxyConfig::from_env().resolve_for_host(host)
    }

    #[cfg(feature = "std")]
    pub fn resolve_doh(domain: &str) -> Result<Vec<String>, String> {
        let q_a = aero_engine::net::build_dns_query_packet(
            domain,
            aero_engine::net::DnsRecordType::A,
            0x4145,
        );
        let q_aaaa = aero_engine::net::build_dns_query_packet(
            domain,
            aero_engine::net::DnsRecordType::Aaaa,
            0x4146,
        );
        let client = Self::http2_client();
        let mut v4 = Vec::new();
        let mut v6 = Vec::new();
        for (pkt, is_v6) in [(q_aaaa, true), (q_a, false)] {
            if let Ok(resp) = client
                .post("https://cloudflare-dns.com/dns-query")
                .header("Content-Type", "application/dns-message")
                .header("Accept", "application/dns-message")
                .body(pkt)
                .send()
            {
                if let Ok(bytes) = resp.bytes() {
                    let (mut r6, mut r4) = aero_engine::net::parse_dns_response_ips(&bytes);
                    if is_v6 {
                        v6.append(&mut r6);
                    } else {
                        v4.append(&mut r4);
                    }
                }
            }
        }
        let ordered = aero_engine::net::happy_eyeballs_order(&v6, &v4);
        if ordered.is_empty() {
            Err(format!("DoH resolution returned no records for {}", domain))
        } else {
            Ok(ordered)
        }
    }

    #[cfg(feature = "std")]
    pub(crate) fn http2_client() -> &'static reqwest::blocking::Client {
        static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
        CLIENT.get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::limited(8))
                .http2_adaptive_window(true)
                .build()
                .unwrap_or_else(|_| reqwest::blocking::Client::new())
        })
    }

    /// Executes an HTTP request forwarding and persisting `CookieJar` cookies (never logged).
    #[cfg(feature = "std")]
    pub fn http_request_with_cookies(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
        cookie_jar: Option<&aero_engine::js::SharedCookieJar>,
        cookies_path: Option<&std::path::Path>,
    ) -> Option<HttpTextResponse> {
        let mut merged_headers = headers.to_vec();
        let has_cookie_hdr = merged_headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("cookie"));
        if !has_cookie_hdr {
            if let (Some(jar_arc), Some(parsed)) = (cookie_jar, Url::parse(url)) {
                if let Ok(jar) = jar_arc.lock() {
                    if let Some(hdr) = jar.header_for_url(&parsed) {
                        merged_headers.push(("Cookie".to_owned(), hdr));
                    }
                }
            }
        }
        let resp = Self::http_request_raw(method, url, body, &merged_headers)?;
        if let (Some(jar_arc), Some(parsed)) = (cookie_jar, Url::parse(url)) {
            let mut updated = false;
            if let Ok(mut jar) = jar_arc.lock() {
                let now = aero_engine::net::CookieJar::current_epoch_secs();
                jar.prune_expired(now);
                for (k, v) in &resp.1 {
                    if k.eq_ignore_ascii_case("set-cookie") {
                        jar.set_from_header_for_url(v, &parsed, now, false, false);
                        updated = true;
                    }
                }
                if updated {
                    if let Some(path) = cookies_path {
                        jar.save_to_file(path);
                    }
                }
            }
        }
        Some(resp)
    }

    #[cfg(feature = "std")]
    pub fn http_request_raw(
        method: &str,
        url: &str,
        body: Option<&str>,
        headers: &[(String, String)],
    ) -> Option<HttpTextResponse> {
        let method_up = method.trim().to_ascii_uppercase();
        let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
        let is_static_js = method_up == "GET"
            && (path_part.ends_with(".js") || path_part.ends_with(".mjs"))
            && headers.is_empty();
        if is_static_js {
            if let Ok(guard) = Self::js_asset_cache().lock() {
                if let Some(cached) = guard.get(url) {
                    return Some((
                        200,
                        vec![(
                            "content-type".to_owned(),
                            "application/javascript".to_owned(),
                        )],
                        cached.clone(),
                    ));
                }
            }
        }

        // Primary: pooled native Rust HTTP/2 + rustls client (reqwest/hyper/h2)
        if let Ok(rmethod) = reqwest::Method::from_bytes(method_up.as_bytes()) {
            let mut rreq = Self::http2_client().request(rmethod, url);
            let mut has_ua = false;
            for (k, v) in headers {
                if k.eq_ignore_ascii_case("user-agent") {
                    has_ua = true;
                }
                rreq = rreq.header(k.as_str(), v.as_str());
            }
            if !has_ua {
                rreq = rreq.header(
                    "User-Agent",
                    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                );
            }
            if let Some(b) = body {
                rreq = rreq.body(b.as_bytes().to_vec());
            }
            if let Ok(resp) = rreq.send() {
                let status = resp.status().as_u16();
                let hdrs: Vec<(String, String)> = resp
                    .headers()
                    .iter()
                    .map(|(k, v)| {
                        (
                            k.as_str().to_ascii_lowercase(),
                            v.to_str().unwrap_or("").to_owned(),
                        )
                    })
                    .collect();
                if let Ok(bytes) = resp.bytes() {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    let result = (status, hdrs, text);
                    if is_static_js && (200..=299).contains(&result.0) && !result.2.is_empty() {
                        if let Ok(mut guard) = Self::js_asset_cache().lock() {
                            if guard.len() > 256 {
                                guard.clear();
                            }
                            guard.insert(url.to_owned(), result.2.clone());
                        }
                    }
                    return Some(result);
                }
            }
        }
        None
    }

    #[cfg(feature = "std")]
    pub fn fetch_live_web_with_logs(url: &str) -> Option<(String, String, Vec<String>)> {
        Self::fetch_live_web_with_cookies(url, None).ok()
    }

    /// Fetches a live web page using Aero's HTTP/2 + TLS client, forwarding & persisting
    /// `CookieJar` session cookies (never logged) and returning structured errors on HTTP 401/403
    /// or network failure.
    #[cfg(feature = "std")]
    pub fn fetch_live_web_with_cookies(
        url: &str,
        cookie_jar: Option<&mut aero_engine::net::CookieJar>,
    ) -> Result<(String, String, Vec<String>), String> {
        let shared = cookie_jar
            .as_ref()
            .map(|j| std::sync::Arc::new(std::sync::Mutex::new((*j).clone())));
        let res = Self::fetch_live_web_session(url, shared.clone(), None);
        if let (Some(dst), Some(src)) = (cookie_jar, shared) {
            if let Ok(g) = src.lock() {
                *dst = g.clone();
            }
        }
        res.map(|(t, b, l, _)| (t, b, l))
    }

    /// Fetches a live web page and returns `(title, html, js_logs, persistent_js_session)`,
    /// forwarding & persisting `CookieJar` session cookies across navigation, `fetch()`, `XHR`,
    /// and `document.cookie` (never logging cookie values).
    #[cfg(feature = "std")]
    pub fn fetch_live_web_session(
        url: &str,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> Result<(String, String, Vec<String>, Option<SharedJsSession>), String> {
        let mut target = url.to_owned();
        if !target.starts_with("http://") && !target.starts_with("https://") {
            target = format!("https://{}", target);
        }
        target = aero_engine::shields::strip_tracking_params(&target);
        static HSTS_STORE: std::sync::OnceLock<std::sync::Mutex<aero_engine::net::HstsStore>> =
            std::sync::OnceLock::new();
        let hsts_arc =
            HSTS_STORE.get_or_init(|| std::sync::Mutex::new(aero_engine::net::HstsStore::new()));
        let now_secs = aero_engine::net::CookieJar::current_epoch_secs();
        if let Ok(hsts) = hsts_arc.lock() {
            target = hsts.upgrade_url(&target, now_secs);
        }

        let site_key = Url::parse(&target)
            .map(|u| u.host)
            .unwrap_or_else(|| target.clone());
        let _proxy_route = Self::resolve_proxy_for_host(&site_key);
        let mut cache_hit_body: Option<String> = None;
        let mut revalidate_etag: Option<String> = None;
        let mut stale_cached_body: Option<String> = None;
        if let Ok(cache) = Self::partitioned_http_cache().lock() {
            match cache.lookup(&site_key, &target, now_secs) {
                aero_engine::net::CacheLookup::Hit(resp) => {
                    cache_hit_body = String::from_utf8(resp.body).ok();
                }
                aero_engine::net::CacheLookup::Revalidate { etag, stale } => {
                    revalidate_etag = etag;
                    stale_cached_body = String::from_utf8(stale.body).ok();
                }
                aero_engine::net::CacheLookup::Miss => {}
            }
        }

        let mut http_err: Option<String> = None;
        let h2_res = if let Some(hit_body) = cache_hit_body {
            Some((target.clone(), hit_body))
        } else {
            let mut req = Self::http2_client()
                .get(&target)
                .timeout(std::time::Duration::from_secs(8))
                .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
                .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
                .header("Accept-Language", "en-US,en;q=0.9")
                .header("Sec-Fetch-Dest", "document")
                .header("Sec-Fetch-Mode", "navigate")
                .header("Sec-Fetch-Site", "none")
                .header("Sec-Fetch-User", "?1")
                .header("Upgrade-Insecure-Requests", "1");
            if let Some(ref et) = revalidate_etag {
                req = req.header("If-None-Match", et.as_str());
            }

            if let (Some(ref jar_arc), Some(parsed)) = (&cookie_jar, Url::parse(&target)) {
                if let Ok(jar) = jar_arc.lock() {
                    if let Some(hdr) = jar.header_for_url(&parsed) {
                        req = req.header("Cookie", hdr);
                    }
                }
            }

            match req.send() {
                Ok(resp) => {
                    let st = resp.status().as_u16();
                    let final_url = resp.url().as_str().to_owned();
                    if let Some(sts_hdr) = resp
                        .headers()
                        .get("strict-transport-security")
                        .and_then(|v| v.to_str().ok())
                    {
                        if let Some(parsed_final) = Url::parse(&final_url) {
                            if parsed_final.scheme.eq_ignore_ascii_case("https") {
                                if let Ok(mut hsts) = hsts_arc.lock() {
                                    hsts.record_header(&parsed_final.host, sts_hdr, now_secs);
                                }
                            }
                        }
                    }
                    if let (Some(ref jar_arc), Some(parsed)) = (&cookie_jar, Url::parse(&final_url))
                    {
                        if let Ok(mut jar) = jar_arc.lock() {
                            let now = aero_engine::net::CookieJar::current_epoch_secs();
                            jar.prune_expired(now);
                            let mut updated = false;
                            for val in resp.headers().get_all("set-cookie") {
                                if let Ok(sc_str) = val.to_str() {
                                    jar.set_from_header_for_url(sc_str, &parsed, now, false, false);
                                    updated = true;
                                }
                            }
                            if updated {
                                if let Some(ref path) = cookies_path {
                                    jar.save_to_file(path);
                                }
                            }
                        }
                    }
                    if st == 304 {
                        stale_cached_body.map(|s| (final_url, s))
                    } else if (200..400).contains(&st) {
                        let cc_hdr = resp
                            .headers()
                            .get("cache-control")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .to_owned();
                        let etag_hdr = resp
                            .headers()
                            .get("etag")
                            .and_then(|v| v.to_str().ok())
                            .map(|s| s.to_owned());
                        resp.text().ok().map(|s| {
                            if let Ok(mut cache) = Self::partitioned_http_cache().lock() {
                                cache.store(
                                    &site_key,
                                    &final_url,
                                    st,
                                    s.as_bytes().to_vec(),
                                    &cc_hdr,
                                    etag_hdr,
                                    now_secs,
                                );
                            }
                            (final_url, s)
                        })
                    } else if st == 401 {
                        http_err = Some("HTTP 401 Unauthorized: Authentication failed or session expired. Please sign in again.".to_owned());
                        None
                    } else if st == 403 {
                        http_err = Some("HTTP 403 Forbidden: Access denied or security verification required by the origin server.".to_owned());
                        None
                    } else {
                        http_err = Some(format!("HTTP {} error returned by {}", st, final_url));
                        None
                    }
                }
                Err(e) => {
                    http_err = Some(format!("Network/TLS request failed: {}", e));
                    None
                }
            }
        };

        let (final_url, raw_body) = match h2_res {
            Some(pair) => pair,
            None => {
                if let Some(err_msg) = http_err {
                    return Err(err_msg);
                } else {
                    return Err("Unable to load page: empty or unreadable response.".to_owned());
                }
            }
        };
        let effective_url = Self::extract_base_url(&final_url, &raw_body);
        let body = Self::inject_external_stylesheets_and_urls(&effective_url, &raw_body);

        let (live_title, js_logs, js_session) = if body.to_ascii_lowercase().contains("<script") {
            let jar_for_http = cookie_jar.clone();
            let path_for_http = cookies_path.clone();
            let http_fn: aero_engine::js::SharedHttpFn = std::sync::Arc::new(move |m, u, b, h| {
                Self::http_request_with_cookies(
                    m,
                    u,
                    b,
                    h,
                    jar_for_http.as_ref(),
                    path_for_http.as_deref(),
                )
            });
            let mut session = aero_engine::js::JsTabSession::new_with_cookies(
                &effective_url,
                &body,
                1280,
                720,
                http_fn,
                cookie_jar,
            );
            session.tick(350);
            let dom_title = session.export_dom_tree().title();
            let logs = session.logs();
            (dom_title, logs, Some(SharedJsSession::new(session)))
        } else {
            (None, Vec::new(), None)
        };

        let title = live_title
            .or_else(|| Self::extract_title_from_html(&body))
            .or_else(|| Self::extract_title_from_html(&raw_body))
            .unwrap_or_else(|| {
                Url::parse(&final_url)
                    .map(|u| u.host)
                    .unwrap_or_else(|| "Aero Web".to_owned())
            });
        Ok((title, body, js_logs, js_session))
    }

    #[cfg(feature = "std")]
    pub fn fetch_live_web(url: &str) -> Option<(String, String)> {
        Self::fetch_live_web_with_logs(url).map(|(title, body, _logs)| (title, body))
    }

    #[cfg(feature = "std")]
    #[cfg(feature = "std")]
    pub fn fetch_youtube_feed_live(category: &str) -> Vec<YouTubeVideo> {
        let cat = category.trim();
        let cache_key = format!("feed:{}", if cat.is_empty() { "All" } else { cat });
        if let Some(cached) = yt_feed_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(&cache_key).cloned())
        {
            if !cached.is_empty() {
                return cached;
            }
        }
        let mut videos = if cat.is_empty() || cat.eq_ignore_ascii_case("All") {
            let mut found = Vec::new();
            if let Some((code, _, body)) =
                Self::http_request_raw("GET", "https://www.youtube.com/", None, &[])
            {
                if (200..400).contains(&code) {
                    found = Self::parse_youtube_videos_from_html(&body);
                }
            }
            if found.len() < 6 {
                for extra_q in ["trending today", "music video official", "tech news coding"] {
                    if let Some(live) = Self::fetch_youtube_search_live(extra_q) {
                        for v in live {
                            if !found.iter().any(|e| e.video_id == v.video_id) {
                                found.push(v);
                            }
                        }
                    }
                    if found.len() >= 8 {
                        break;
                    }
                }
            }
            found
        } else {
            Self::fetch_youtube_search_live(cat).unwrap_or_default()
        };
        if videos.is_empty() {
            videos = vec![
                Self::get_video_by_id("yt_humble"),
                Self::get_video_by_id("yt_mashrafe"),
                Self::get_video_by_id("yt_noman2"),
                Self::get_video_by_id("yt_parliament"),
                Self::get_video_by_id("yt_barsha"),
                Self::get_video_by_id("4NlKj7Saogc"),
            ];
        } else if let Ok(mut map) = yt_feed_cache().lock() {
            map.insert(cache_key, videos.clone());
        }
        videos
    }

    pub fn get_default_home_feed() -> Vec<YouTubeVideo> {
        Self::fetch_youtube_feed_live("All")
    }

    #[cfg(feature = "std")]
    pub fn get_default_search_results(query: &str) -> Vec<YouTubeVideo> {
        let q = query.trim();
        let display_q = if q.is_empty() { "Trending" } else { q };
        let cache_key = format!("search:{}", display_q.to_lowercase());
        if let Some(cached) = yt_feed_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(&cache_key).cloned())
        {
            if !cached.is_empty() {
                return cached;
            }
        }
        // Attempt live YouTube search extraction first (InnerTube + HTML fallback)
        if let Some(live) = Self::fetch_youtube_search_live(display_q) {
            if !live.is_empty() {
                if let Ok(mut map) = yt_feed_cache().lock() {
                    map.insert(cache_key, live.clone());
                }
                return live;
            }
        }
        let search_url = format!(
            "https://www.youtube.com/results?search_query={}",
            display_q.replace(' ', "+")
        );
        if let Some((code, _, body)) = Self::http_request_raw("GET", &search_url, None, &[]) {
            if (200..400).contains(&code) {
                let parsed = Self::parse_youtube_videos_from_html(&body);
                if !parsed.is_empty() {
                    if let Ok(mut map) = yt_feed_cache().lock() {
                        map.insert(cache_key, parsed.clone());
                    }
                    return parsed;
                }
            }
        }
        // Dynamic query-matched fallback when offline
        vec![
            YouTubeVideo {
                video_id: "dQw4w9WgXcQ".to_owned(),
                title: format!("{} — Complete Guide & Live Overview", display_q),
                channel: "Aero Stream Network".to_owned(),
                views: "412K views".to_owned(),
                duration: "14:28".to_owned(),
                published: "2d ago".to_owned(),
                description: format!("Live stream and in-depth breakdown for {}.", display_q),
                verified: true,
            },
            YouTubeVideo {
                video_id: "jNQXAC9IVRw".to_owned(),
                title: format!("{} (HD Stream • Live Session)", display_q),
                channel: "Global Media Hub".to_owned(),
                views: "128K views".to_owned(),
                duration: "09:45".to_owned(),
                published: "5d ago".to_owned(),
                description: format!("High-definition playback for {}.", display_q),
                verified: true,
            },
            YouTubeVideo {
                video_id: "aqz-KE-bpKQ".to_owned(),
                title: format!("Top {} Highlights & Deep Dive", display_q),
                channel: "Tech & Culture".to_owned(),
                views: "89K views".to_owned(),
                duration: "21:10".to_owned(),
                published: "1w ago".to_owned(),
                description: format!("Curated highlights and analysis for {}.", display_q),
                verified: false,
            },
        ]
    }

    /// Fetches live YouTube search results over HTTPS via YouTube InnerTube `/youtubei/v1/search`.
    #[cfg(feature = "std")]
    pub fn fetch_youtube_search_live(query: &str) -> Option<Vec<YouTubeVideo>> {
        let q_clean = query.trim().replace('"', "");
        if q_clean.is_empty() {
            return None;
        }
        let payload = format!(
            "{{\"context\":{{\"client\":{{\"clientName\":\"WEB\",\"clientVersion\":\"2.20240101.00.00\"}}}},\"query\":\"{}\"}}",
            q_clean
        );
        let resp = Self::http2_client()
            .post("https://www.youtube.com/youtubei/v1/search")
            .timeout(std::time::Duration::from_secs(4))
            .header("Content-Type", "application/json")
            .header("User-Agent", "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .body(payload)
            .send()
            .ok()?;
        let body_str = resp.text().ok()?;
        let body = body_str.as_str();
        let mut videos = Self::parse_youtube_videos_from_html(body);
        if !videos.is_empty() {
            return Some(videos);
        }
        let mut search_pos = 0usize;
        while videos.len() < 10 {
            let (rel, needle_len) = if let Some(i) = body[search_pos..].find("\"videoId\": \"") {
                (i, 12)
            } else if let Some(i) = body[search_pos..].find("\"videoId\":\"") {
                (i, 11)
            } else {
                break;
            };
            let vid_start = search_pos + rel + needle_len;
            let vid_end = match body[vid_start..].find('"') {
                Some(i) => vid_start + i,
                None => break,
            };
            let video_id = body[vid_start..vid_end].to_owned();
            if video_id.len() != 11 || videos.iter().any(|v: &YouTubeVideo| v.video_id == video_id)
            {
                search_pos = vid_end + 1;
                continue;
            }
            let mut window_end = (vid_end + 4500).min(body.len());
            while window_end > vid_end && !body.is_char_boundary(window_end) {
                window_end -= 1;
            }
            let slice = &body[vid_end..window_end];

            let title = extract_json_text_after(slice, "\"title\"")
                .or_else(|| extract_json_text_after(slice, "\"headline\""))
                .map(|s| Self::unescape_yt_json_text(&s))
                .filter(|t| {
                    let tl = t.trim().to_ascii_lowercase();
                    !tl.is_empty()
                        && tl != "add to queue"
                        && tl != "watch later"
                        && tl != "now playing"
                });
            let Some(title) = title.filter(|t| {
                let tl = t.trim().to_ascii_lowercase();
                !matches!(
                    tl.as_str(),
                    "" | "add to queue"
                        | "watch later"
                        | "now playing"
                        | "send feedback"
                        | "report"
                        | "not interested"
                        | "share"
                )
            }) else {
                search_pos = vid_end + 1;
                continue;
            };
            let channel = extract_json_text_after(slice, "\"ownerText\"")
                .or_else(|| extract_json_text_after(slice, "\"longBylineText\""))
                .map(|s| Self::unescape_yt_json_text(&s))
                .unwrap_or_else(|| "YouTube".to_owned());
            let duration = extract_json_simple_after(slice, "\"lengthText\"")
                .unwrap_or_else(|| "4:20".to_owned());
            let views = extract_json_simple_after(slice, "\"viewCountText\"")
                .unwrap_or_else(|| "Live".to_owned());
            let published = extract_json_simple_after(slice, "\"publishedTimeText\"")
                .unwrap_or_else(|| "YouTube".to_owned());

            let description = format!("{} • {} • {}", channel, views, published);
            let v = YouTubeVideo {
                video_id: video_id.clone(),
                title,
                channel,
                views,
                duration,
                published,
                description,
                verified: true,
            };
            if let Ok(mut map) = yt_video_cache().lock() {
                map.insert(video_id, v.clone());
            }
            videos.push(v);
            search_pos = vid_end + 1;
        }
        if videos.is_empty() {
            None
        } else {
            Some(videos)
        }
    }

    /// Fetches a real YouTube video thumbnail (`mqdefault.jpg`) as a `data:image/jpeg;base64,...` URI (cached).
    #[cfg(feature = "std")]
    pub fn fetch_youtube_thumbnail_data_uri(video_id: &str) -> Option<String> {
        if video_id.len() != 11 {
            return None;
        }
        if let Some(cached) = yt_thumb_cache().lock().ok()?.get(video_id).cloned() {
            return Some(cached);
        }
        let url = format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", video_id);
        let resp = Self::http2_client()
            .get(&url)
            .timeout(std::time::Duration::from_secs(2))
            .send()
            .ok()?;
        if resp.status().is_success() {
            let bytes = resp.bytes().ok()?;
            if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
                let b64 = aero_engine::net::encode_base64(&bytes);
                let uri = format!("data:image/jpeg;base64,{}", b64);
                if let Ok(mut map) = yt_thumb_cache().lock() {
                    map.insert(video_id.to_owned(), uri.clone());
                }
                return Some(uri);
            }
        }
        None
    }

    #[cfg(feature = "std")]
    fn unescape_yt_json_text(raw: &str) -> String {
        let s = raw
            .replace("\\n", "\n")
            .replace("\\r", "")
            .replace("\\\"", "\"")
            .replace("\\/", "/")
            .replace("\\u0026", "&");
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    #[cfg(feature = "std")]
    fn format_view_count(raw: &str) -> String {
        if raw.chars().all(|c| c.is_ascii_digit()) && !raw.is_empty() {
            let mut out = String::new();
            for (i, ch) in raw.chars().rev().enumerate() {
                if i > 0 && i % 3 == 0 {
                    out.push(',');
                }
                out.push(ch);
            }
            out.chars().rev().collect::<String>() + " views"
        } else if raw.contains("view") {
            raw.to_owned()
        } else {
            format!("{} views", raw)
        }
    }

    /// Fetches live YouTube video metadata via InnerTube `/youtubei/v1/player` (cached).
    #[cfg(feature = "std")]
    pub fn fetch_youtube_video_live(vid: &str) -> Option<YouTubeVideo> {
        if vid.len() != 11 {
            return None;
        }
        let payload = format!(
            "{{\"context\":{{\"client\":{{\"clientName\":\"IOS\",\"clientVersion\":\"20.10.4\",\"deviceMake\":\"Apple\",\"deviceModel\":\"iPhone16,2\",\"osName\":\"iPhone\",\"osVersion\":\"18.3.2.22D82\"}}}},\"videoId\":\"{}\"}}",
            vid
        );
        let resp = Self::http2_client()
            .post("https://www.youtube.com/youtubei/v1/player")
            .timeout(std::time::Duration::from_secs(4))
            .header("Content-Type", "application/json")
            .header(
                "User-Agent",
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X)",
            )
            .body(payload)
            .send()
            .ok()?;
        let body_str = resp.text().ok()?;
        let body = body_str.as_str();
        let mut parsed_meta: Option<(String, String, String, u32, String, String)> = None;
        if let Some(aero_engine::js::JsValue::Object(root)) =
            aero_engine::js::vm::parse_json_str(body)
        {
            let root_ref = root.borrow();
            if let Some(aero_engine::js::JsValue::Object(vd)) = root_ref.props.get("videoDetails") {
                let v = vd.borrow();
                let title = v
                    .props
                    .get("title")
                    .map(|x| x.to_js_string())
                    .unwrap_or_default();
                if !title.is_empty() {
                    let channel = v
                        .props
                        .get("author")
                        .map(|x| x.to_js_string())
                        .unwrap_or_else(|| "YouTube".to_owned());
                    let view_raw = v
                        .props
                        .get("viewCount")
                        .map(|x| x.to_js_string())
                        .unwrap_or_else(|| "0".to_owned());
                    let secs = v
                        .props
                        .get("lengthSeconds")
                        .map(|x| x.to_js_string())
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(240);
                    let raw_desc = v
                        .props
                        .get("shortDescription")
                        .map(|x| x.to_js_string())
                        .unwrap_or_else(|| {
                            format!("Watching {} by {} on YouTube.", title, channel)
                        });
                    let pub_date = root_ref
                        .props
                        .get("microformat")
                        .and_then(|m| {
                            if let aero_engine::js::JsValue::Object(mo) = m {
                                Some(mo)
                            } else {
                                None
                            }
                        })
                        .and_then(|mo| mo.borrow().props.get("playerMicroformatRenderer").cloned())
                        .and_then(|pm| {
                            if let aero_engine::js::JsValue::Object(po) = pm {
                                po.borrow()
                                    .props
                                    .get("publishDate")
                                    .map(|d| d.to_js_string())
                            } else {
                                None
                            }
                        })
                        .unwrap_or_else(|| "YouTube".to_owned());
                    parsed_meta = Some((title, channel, view_raw, secs, raw_desc, pub_date));
                }
            }
        }
        let (title, channel, view_raw, secs, raw_desc, pub_date) = if let Some(m) = parsed_meta {
            m
        } else {
            let details_pos = body.find("\"videoDetails\"")?;
            let slice = &body[details_pos..body.len().min(details_pos + 6500)];
            let title = extract_json_field(slice, "\"title\": \"")
                .or_else(|| extract_json_field(slice, "\"title\":\""))?;
            let channel = extract_json_field(slice, "\"author\": \"")
                .or_else(|| extract_json_field(slice, "\"author\":\""))
                .unwrap_or_else(|| "YouTube".to_owned());
            let view_raw = extract_json_field(slice, "\"viewCount\": \"")
                .or_else(|| extract_json_field(slice, "\"viewCount\":\""))
                .unwrap_or_else(|| "0".to_owned());
            let secs: u32 = extract_json_field(slice, "\"lengthSeconds\": \"")
                .or_else(|| extract_json_field(slice, "\"lengthSeconds\":\""))
                .and_then(|s| s.parse().ok())
                .unwrap_or(240);
            let pub_date = extract_json_field(body, "\"publishDate\": \"")
                .or_else(|| extract_json_field(body, "\"publishDate\":\""))
                .unwrap_or_else(|| "YouTube".to_owned());
            let raw_desc = extract_json_field(slice, "\"shortDescription\": \"")
                .or_else(|| extract_json_field(slice, "\"shortDescription\":\""))
                .unwrap_or_else(|| format!("Watching {} by {} on YouTube.", title, channel));
            (title, channel, view_raw, secs, raw_desc, pub_date)
        };
        let duration = format!("{}:{:02}", secs / 60, secs % 60);
        let desc = raw_desc
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let existing_pub = yt_video_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(vid).map(|v| v.published.clone()))
            .filter(|p| !p.is_empty() && p != "YouTube" && p != "Recent")
            .unwrap_or(pub_date);
        let video = YouTubeVideo {
            video_id: vid.to_owned(),
            title: title
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
            channel: channel
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;"),
            views: Self::format_view_count(&view_raw),
            duration,
            published: existing_pub,
            description: desc.chars().take(1200).collect(),
            verified: true,
        };
        if let Ok(mut map) = yt_video_cache().lock() {
            map.insert(vid.to_owned(), video.clone());
        }
        Some(video)
    }

    /// Returns dynamic YouTube search suggestions for `query_input` (0ms cached + async background fetch).
    #[cfg(feature = "std")]
    pub fn dynamic_youtube_suggestions(query_input: &str) -> Vec<String> {
        let q = query_input.trim();
        if q.is_empty() {
            return vec![
                "rust programming".to_owned(),
                "novaos kernel".to_owned(),
                "live music stream".to_owned(),
                "tech news 2026".to_owned(),
            ];
        }
        let key = q.to_lowercase();
        if let Some(cached) = yt_suggest_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(&key).cloned())
        {
            return cached;
        }
        // Spawn non-blocking background fetch so typing and cursor blinking stay 60fps smooth
        let q_bg = q.to_owned();
        let key_bg = key.clone();
        std::thread::spawn(move || {
            let url = format!(
                "https://suggestqueries.google.com/complete/search?client=firefox&ds=yt&q={}",
                q_bg.replace(' ', "+")
            );
            if let Ok(resp) = Self::http2_client()
                .get(&url)
                .timeout(std::time::Duration::from_secs(2))
                .send()
            {
                if let Ok(body_str) = resp.text() {
                    let body = body_str.as_str();
                    if let Some(aero_engine::js::JsValue::Array(root)) =
                        aero_engine::js::vm::parse_json_str(body)
                    {
                        if let Some(aero_engine::js::JsValue::Array(suggs)) = root.borrow().get(1) {
                            let live: Vec<String> = suggs
                                .borrow()
                                .iter()
                                .take(5)
                                .map(|v| v.to_js_string())
                                .filter(|s| !s.is_empty())
                                .collect();
                            if !live.is_empty() {
                                if let Ok(mut map) = yt_suggest_cache().lock() {
                                    map.insert(key_bg, live);
                                }
                            }
                        }
                    }
                }
            }
        });
        vec![
            q.to_owned(),
            format!("{} song", q),
            format!("{} video", q),
            format!("{} live", q),
        ]
    }

    /// Resolves direct playable VP9/VP8 WebM video + Opus audio URLs plus all available qualities for `vid`.
    #[cfg(feature = "std")]
    pub fn fetch_youtube_av_streams_with_quality(
        vid: &str,
        preferred_quality: &str,
    ) -> Option<ResolvedYtStream> {
        if vid.len() != 11 {
            return None;
        }
        static STREAMS_CACHE: std::sync::OnceLock<std::sync::Mutex<YtStreamCacheMap>> =
            std::sync::OnceLock::new();
        let cache_key = format!("{}|{}", vid, preferred_quality);
        if let Some((ts, cached)) = STREAMS_CACHE
            .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
            .lock()
            .ok()
            .and_then(|m| m.get(&cache_key).cloned())
        {
            if ts.elapsed() < std::time::Duration::from_secs(600) {
                return Some(cached);
            }
        }
        let pref_h: u32 = preferred_quality
            .trim_end_matches(" HD")
            .trim_end_matches('p')
            .parse()
            .unwrap_or(720);

        // 1. Primary (fast ~200ms): InnerTube iOS 20.10.4 via pooled HTTP/2 client
        let payload = format!(
            "{{\"context\":{{\"client\":{{\"clientName\":\"IOS\",\"clientVersion\":\"20.10.4\",\"deviceMake\":\"Apple\",\"deviceModel\":\"iPhone16,2\",\"osName\":\"iPhone\",\"osVersion\":\"18.3.2.22D82\"}}}},\"videoId\":\"{}\"}}",
            vid
        );
        if let Some(body) = Self::http2_client()
            .post("https://www.youtube.com/youtubei/v1/player")
            .timeout(std::time::Duration::from_secs(5))
            .header("Content-Type", "application/json")
            .header(
                "User-Agent",
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X)",
            )
            .body(payload)
            .send()
            .ok()
            .and_then(|r| r.text().ok())
        {
            let mut video_streams: Vec<(u32, String, String)> = Vec::new();
            let mut best_audio: Option<(u32, String)> = None;

            if let Some(aero_engine::js::JsValue::Object(root)) =
                aero_engine::js::vm::parse_json_str(&body)
            {
                let root_ref = root.borrow();
                if let Some(aero_engine::js::JsValue::Object(sd)) =
                    root_ref.props.get("streamingData")
                {
                    let sd_ref = sd.borrow();
                    for list_key in ["adaptiveFormats", "formats"] {
                        if let Some(aero_engine::js::JsValue::Array(arr)) =
                            sd_ref.props.get(list_key)
                        {
                            for item in arr.borrow().iter() {
                                if let aero_engine::js::JsValue::Object(obj) = item {
                                    let o = obj.borrow();
                                    let mime = o
                                        .props
                                        .get("mimeType")
                                        .map(|v| v.to_js_string())
                                        .unwrap_or_default();
                                    let url = o
                                        .props
                                        .get("url")
                                        .map(|v| v.to_js_string())
                                        .unwrap_or_default();
                                    if !url.starts_with("http") {
                                        continue;
                                    }
                                    if mime.contains("video/webm") {
                                        let h = o
                                            .props
                                            .get("height")
                                            .map(|v| v.to_number() as u32)
                                            .unwrap_or(0);
                                        let label = o
                                            .props
                                            .get("qualityLabel")
                                            .map(|v| v.to_js_string())
                                            .unwrap_or_else(|| format!("{}p", h));
                                        if h > 0 && !video_streams.iter().any(|(eh, _, _)| *eh == h)
                                        {
                                            video_streams.push((h, label, url));
                                        }
                                    } else if mime.contains("audio/webm") && mime.contains("opus") {
                                        let br = o
                                            .props
                                            .get("bitrate")
                                            .map(|v| v.to_number() as u32)
                                            .unwrap_or(0);
                                        if best_audio.as_ref().is_none_or(|(b, _)| br > *b) {
                                            best_audio = Some((br, url));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            video_streams.sort_by_key(|b| std::cmp::Reverse(b.0));
            if !video_streams.is_empty() {
                let avail_labels: Vec<String> =
                    video_streams.iter().map(|(_, l, _)| l.clone()).collect();
                let chosen = video_streams
                    .iter()
                    .find(|(h, _, _)| *h == pref_h)
                    .or_else(|| video_streams.iter().find(|(h, _, _)| *h <= pref_h))
                    .unwrap_or(&video_streams[0]);
                let res = (
                    chosen.2.clone(),
                    best_audio.map(|(_, u)| u),
                    avail_labels,
                    chosen.1.clone(),
                );
                if let Ok(mut m) = STREAMS_CACHE
                    .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
                    .lock()
                {
                    m.insert(cache_key, (std::time::Instant::now(), res.clone()));
                }
                return Some(res);
            }
        }

        // 2. Fallback: yt-dlp if installed on host
        None
    }

    /// Resolves direct playable video + optional audio stream URLs for `vid` (VP9/VP8 WebM + Opus).
    #[cfg(feature = "std")]
    pub fn fetch_youtube_av_streams(vid: &str) -> Option<(String, Option<String>)> {
        Self::fetch_youtube_av_streams_with_quality(vid, "720p").map(|(v, a, _, _)| (v, a))
    }

    /// Attempts to resolve a direct playable MP4/WebM/HLS stream URL for `vid`.
    #[cfg(feature = "std")]
    pub fn fetch_youtube_stream_url(vid: &str) -> Option<String> {
        Self::fetch_youtube_av_streams(vid).map(|(v, _)| v)
    }

    #[cfg(feature = "std")]
    pub fn get_video_by_id(vid: &str) -> YouTubeVideo {
        match vid {
            "yt_humble" => YouTubeVideo {
                video_id: "yt_humble".to_owned(),
                title: "Chupchap Shobaike Chere Dite Shikhun | Powerful Motivational Speech | Motiversity".to_owned(),
                channel: "Motiversity Bangla".to_owned(),
                views: "143K views".to_owned(),
                duration: "18:26".to_owned(),
                published: "3w ago".to_owned(),
                description: "Powerful motivational speech on self-respect, inner peace, and letting go of negative surroundings.".to_owned(),
                verified: true,
            },
            "yt_mashrafe" => YouTubeVideo {
                video_id: "yt_mashrafe".to_owned(),
                title: "Boyosko Chehara Niye Deshe Ferar Akuti Mashrafe Bin Mortaza | Celebrity News BD".to_owned(),
                channel: "Celebrity News BD".to_owned(),
                views: "2M views".to_owned(),
                duration: "2:09".to_owned(),
                published: "1d ago".to_owned(),
                description: "Mashrafe Mortaza opens up about his journey, physical fitness, and heartfelt emotional message to the country.".to_owned(),
                verified: true,
            },
            "yt_noman2" => YouTubeVideo {
                video_id: "yt_noman2".to_owned(),
                title: "Asokti: Nofske Niyontron Korar Upay | Dr. Nouman Ali Khan Bangla Dubbing".to_owned(),
                channel: "Al Quran & Hidayat".to_owned(),
                views: "186K views".to_owned(),
                duration: "19:15".to_owned(),
                published: "7mo ago".to_owned(),
                description: "Dr. Nouman Ali Khan provides powerful Quranic guidance on overcoming desires, discipline, and spiritual growth.".to_owned(),
                verified: true,
            },
            "yt_parliament" => YouTubeVideo {
                video_id: "yt_parliament".to_owned(),
                title: "Mugdho Puro Sangsad (Historic Parliament Debate) | ATN News".to_owned(),
                channel: "ATN News".to_owned(),
                views: "1.2M views".to_owned(),
                duration: "22:34".to_owned(),
                published: "2d ago".to_owned(),
                description: "Historic parliament address and floor speeches broadcast live from Jatiya Sangsad Bhaban.".to_owned(),
                verified: true,
            },
            "yt_barsha" => YouTubeVideo {
                video_id: "yt_barsha".to_owned(),
                title: "Barita Aji Chere Dite Hobe || Investigation".to_owned(),
                channel: "ATN News".to_owned(),
                views: "106K views".to_owned(),
                duration: "1:14".to_owned(),
                published: "23h ago".to_owned(),
                description: "Special investigative report by ATN News Investigation Unit.".to_owned(),
                verified: true,
            },
            "4NlKj7Saogc" => YouTubeVideo {
                video_id: "4NlKj7Saogc".to_owned(),
                title: "Muslim Torunder Uddesshe Kichu Kotha || Nouman Ali Khan (NAKInBangla)".to_owned(),
                channel: "NAKInBangla".to_owned(),
                views: "155K views".to_owned(),
                duration: "56:31".to_owned(),
                published: "1y ago".to_owned(),
                description: "Advice and spiritual guidance for Muslim youth facing modern challenges by Dr. Nouman Ali Khan.".to_owned(),
                verified: true,
            },
            "bY1cozLiK14" => YouTubeVideo {
                video_id: "bY1cozLiK14".to_owned(),
                title: "Vlad and Niki explore new ice cream truck adventure (Kids Fun)".to_owned(),
                channel: "Niki TV".to_owned(),
                views: "11M views".to_owned(),
                duration: "4:47".to_owned(),
                published: "5y ago".to_owned(),
                description: "Vlad and Niki explore new ice cream truck adventure for kids with giant gelato cones!".to_owned(),
                verified: true,
            },
            "pagi23" => YouTubeVideo {
                video_id: "pagi23".to_owned(),
                title: "Pagol Naki Song (Original) | WAQAS Official Lyric Video".to_owned(),
                channel: "WAQAS".to_owned(),
                views: "348K views".to_owned(),
                duration: "2:38".to_owned(),
                published: "2w ago".to_owned(),
                description: "Pagol Naki official acoustic studio session | Bengali Diaries Volume 1 by WAQAS.".to_owned(),
                verified: true,
            },
            "LWzPB04DhCg" => YouTubeVideo {
                video_id: "LWzPB04DhCg".to_owned(),
                title: "Vul Naki Prem | ভুল নাকি প্রেম | Arosh Khan | Bangla Natok 2026".to_owned(),
                channel: "G Series Bangla Natok".to_owned(),
                views: "3.9M views".to_owned(),
                duration: "44:59".to_owned(),
                published: "6mo ago".to_owned(),
                description: "Special Eid romantic drama 'Vul Naki Prem' starring Arosh Khan and Tania Bristy.".to_owned(),
                verified: true,
            },
            "XsNGS_bxzwg" => YouTubeVideo {
                video_id: "XsNGS_bxzwg".to_owned(),
                title: "Building NovaOS 2.0: Writing an Operating System in Pure Rust".to_owned(),
                channel: "NovaOS Engineering".to_owned(),
                views: "542K views".to_owned(),
                duration: "42:15".to_owned(),
                published: "3d ago".to_owned(),
                description: "Deep dive into building NovaOS 2.0 kernel, nova_uring async rings, and Aero browser engine in pure Rust.".to_owned(),
                verified: true,
            },
            "rel_marriage" => YouTubeVideo {
                video_id: "rel_marriage".to_owned(),
                title: "Biyer Purbe Kichu Proyojonio Poramosho • Nouman Ali Khan".to_owned(),
                channel: "Bangla Waz".to_owned(),
                views: "304K views".to_owned(),
                duration: "30:32".to_owned(),
                published: "1mo ago".to_owned(),
                description: "Essential pre-marital advice and Islamic wisdom for youth by Dr. Nouman Ali Khan.".to_owned(),
                verified: true,
            },
            "rel_hajj" => YouTubeVideo {
                video_id: "rel_hajj".to_owned(),
                title: "Hojjer Pothe Nobiji Part 4 || Nouman Ali Khan".to_owned(),
                channel: "NAKInBangla".to_owned(),
                views: "19K views".to_owned(),
                duration: "45:59".to_owned(),
                published: "1y ago".to_owned(),
                description: "The sacred journey of the Prophet Muhammad (PBUH) on Hajj.".to_owned(),
                verified: true,
            },
            "rel_sirah" => YouTubeVideo {
                video_id: "rel_sirah".to_owned(),
                title: "Sobar Jibonei Sukher Obhinoy Keno Eto Mikhut? - Nouman Ali Khan".to_owned(),
                channel: "Sirah".to_owned(),
                views: "1.3K views".to_owned(),
                duration: "38:57".to_owned(),
                published: "1d ago".to_owned(),
                description: "Why does everyone pretend to be happy? Profound reflections by Dr. Nouman Ali Khan.".to_owned(),
                verified: true,
            },
            "rel_destroy" => YouTubeVideo {
                video_id: "rel_destroy".to_owned(),
                title: "Amra Nijekey Dhongsho Kore Felchi? | Nouman Ali Khan Bangla".to_owned(),
                channel: "Islam Daily".to_owned(),
                views: "2.3K views".to_owned(),
                duration: "24:10".to_owned(),
                published: "1y ago".to_owned(),
                description: "Are we destroying our own spiritual well-being? Islamic reminders.".to_owned(),
                verified: true,
            },
            _ => {
                if let Some(cached) = yt_video_cache().lock().ok().and_then(|m| m.get(vid).cloned()) {
                    let needs_full_desc = cached.description.is_empty()
                        || cached.description == format!("{} • {} • {}", cached.channel, cached.views, cached.published);
                    if !needs_full_desc {
                        return cached;
                    }
                }
                if let Some(live) = Self::fetch_youtube_video_live(vid) {
                    return live;
                }
                if let Some(cached) = yt_video_cache().lock().ok().and_then(|m| m.get(vid).cloned()) {
                    return cached;
                }
                YouTubeVideo {
                    video_id: vid.to_owned(),
                    title: format!("YouTube Video ({})", vid),
                    channel: "YouTube".to_owned(),
                    views: "Live".to_owned(),
                    duration: "04:00".to_owned(),
                    published: "YouTube".to_owned(),
                    description: "Streaming video on Aero Browser.".to_owned(),
                    verified: true,
                }
            }
        }
    }

    #[cfg(feature = "std")]
    pub fn get_video_thumbnail_details(
        v: &YouTubeVideo,
    ) -> (
        &'static str, // bg_color
        &'static str, // border_color
        &'static str, // badge_bg
        &'static str, // badge_color
        &'static str, // tag
        &'static str, // headline
        &'static str, // subtext
        &'static str, // avatar_bg
        &'static str, // avatar_text
    ) {
        if v.title.contains("Chupchap") || v.title.contains("চুপচাপ") || v.video_id == "yt_humble"
        {
            (
                "#18181b",
                "#3f3f46",
                "#09090b",
                "#f59e0b",
                "🔥 MOTIVATIONAL SPEECH",
                "CHUPCHAP SORE JAN",
                "Powerful Self-Respect & Growth • Motiversity",
                "#1c1917",
                "MB",
            )
        } else if v.title.contains("Mashrafe")
            || v.title.contains("মাশরাফি")
            || v.video_id == "yt_mashrafe"
        {
            (
                "#14532d",
                "#16a34a",
                "#052e16",
                "#86efac",
                "🏏 CRICKET EXCLUSIVE",
                "MASHRAFE BIN MORTAZA",
                "Amar Boyos Hoyeche Deshe Ashte Den",
                "#dc2626",
                "CN",
            )
        } else if v.title.contains("Asokti")
            || v.title.contains("আসক্তি")
            || v.video_id == "yt_noman2"
        {
            (
                "#064e3b",
                "#059669",
                "#022c22",
                "#34d399",
                "🕌 ISLAMIC GUIDANCE",
                "ASOKTI: NOFS NIYONTRON",
                "Nouman Ali Khan • Quranic Spiritual Focus",
                "#78350f",
                "AQ",
            )
        } else if v.title.contains("Vlad") || v.channel.contains("Niki") {
            (
                "#0284c7",
                "#38bdf8",
                "#0f172a",
                "#38bdf8",
                "🍦 KIDS FUN ADVENTURE",
                "🌟 ICE CREAM TRUCK QUEST!",
                "Vlad &amp; Niki • 4K Gelato Fun",
                "#0284c7",
                "VLAD",
            )
        } else if v.title.contains("Pagol Naki") || v.channel.contains("WAQAS") {
            (
                "#581c87",
                "#a855f7",
                "#0f172a",
                "#c084fc",
                "🎸 OFFICIAL MUSIC VIDEO",
                "🎵 PAGOL NAKI • STUDIO MASTER",
                "WAQAS Bengali Diaries Vol 1",
                "#a855f7",
                "WAQAS",
            )
        } else if v.title.contains("Vul Naki Prem") || v.channel.contains("G Series") {
            (
                "#7f1d1d",
                "#ef4444",
                "#0f172a",
                "#f87171",
                "🎬 BANGLA NATOK 2026",
                "🎭 VUL NAKI PREM • ROMANCE",
                "Arosh Khan &amp; Tania Bristy",
                "#b91c1c",
                "G",
            )
        } else if v.title.contains("NovaOS") || v.channel.contains("NovaOS") {
            (
                "#0f172a",
                "#3b82f6",
                "#1e3a8a",
                "#60a5fa",
                "⚡ RUST KERNEL DEV",
                "🦀 BUILDING NOVAOS 2.0",
                "Monolithic OS in Pure Rust",
                "#ff5500",
                "NOVA",
            )
        } else if v.title.contains("Parliament") || v.video_id == "yt_parliament" {
            (
                "#4c0519",
                "#e11d48",
                "#0f172a",
                "#fda4af",
                "📺 NATIONAL PARLIAMENT",
                "MUGDHO PURO SANGSAD",
                "ATN News Prime Time Report",
                "#dc2626",
                "ATN",
            )
        } else if v.title.contains("Barita") || v.video_id == "yt_barsha" {
            (
                "#713f12",
                "#eab308",
                "#1c1917",
                "#fde047",
                "📰 SPECIAL INVESTIGATION",
                "BARITA AJI CHERE DITE HOBE",
                "Entertainment News Investigation",
                "#dc2626",
                "ATN",
            )
        } else {
            (
                "#064e3b",
                "#059669",
                "#0f172a",
                "#34d399",
                "🕌 BAYYINAH ISLAMIC WISDOM",
                "📖 SPIRITUAL LECTURE • 1080p",
                "Dr. Nouman Ali Khan Official",
                "#cc0000",
                "NAK",
            )
        }
    }
    #[cfg(feature = "std")]
    pub fn parse_youtube_comments_json(body: &str) -> (String, Vec<YouTubeComment>) {
        let count_str = extract_json_text_after(body, "\"countText\"")
            .or_else(|| extract_json_field(body, "\"countText\": \""))
            .or_else(|| extract_json_field(body, "\"countText\":\""))
            .or_else(|| extract_json_text_after(body, "\"commentCount\""))
            .or_else(|| extract_json_field(body, "\"commentCount\": \""))
            .or_else(|| extract_json_field(body, "\"commentCount\":\""))
            .unwrap_or_default();

        let mut comments = Vec::new();
        let mut pos = 0usize;
        while comments.len() < 15 {
            let next_cep = body[pos..]
                .find("\"commentEntityPayload\"")
                .map(|i| (i, true));
            let next_cr = body[pos..].find("\"commentRenderer\"").map(|i| (i, false));
            let (rel, is_entity) = match (next_cep, next_cr) {
                (Some((a, _)), Some((b, _))) if a <= b => (a, true),
                (Some(_), Some((b, _))) => (b, false),
                (Some((a, _)), None) => (a, true),
                (None, Some((b, _))) => (b, false),
                (None, None) => break,
            };
            let start = pos + rel;
            pos = start + 18;
            let win = safe_slice_window(body, start, 4500);

            if is_entity {
                let author = extract_json_field(win, "\"displayName\": \"")
                    .or_else(|| extract_json_field(win, "\"displayName\":\""))
                    .unwrap_or_else(|| "@Viewer".to_owned());
                let text = extract_json_text_after(win, "\"properties\"")
                    .or_else(|| extract_json_field(win, "\"content\": \""))
                    .or_else(|| extract_json_field(win, "\"content\":\""))
                    .unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                let published = extract_json_field(win, "\"publishedTime\": \"")
                    .or_else(|| extract_json_field(win, "\"publishedTime\":\""))
                    .unwrap_or_else(|| "Recent".to_owned());
                let likes = extract_json_field(win, "\"likeCountNotliked\": \"")
                    .or_else(|| extract_json_field(win, "\"likeCountNotliked\":\""))
                    .unwrap_or_else(|| "0".to_owned());
                let replies = extract_json_field(win, "\"replyCount\": \"")
                    .or_else(|| extract_json_field(win, "\"replyCount\":\""))
                    .unwrap_or_default();
                comments.push(YouTubeComment {
                    author: Self::unescape_yt_json_text(&author),
                    published: Self::unescape_yt_json_text(&published),
                    text: Self::unescape_yt_json_text(&text),
                    likes,
                    replies,
                });
            } else {
                let author = extract_json_text_after(win, "\"authorText\"")
                    .unwrap_or_else(|| "@Viewer".to_owned());
                let text = extract_json_text_after(win, "\"contentText\"").unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                let published = extract_json_text_after(win, "\"publishedTimeText\"")
                    .unwrap_or_else(|| "Recent".to_owned());
                let likes = extract_json_simple_after(win, "\"voteCount\"")
                    .unwrap_or_else(|| "0".to_owned());
                let replies = extract_json_simple_after(win, "\"replyCount\"")
                    .or_else(|| {
                        let idx = win.find("\"replyCount\"")?;
                        let after = win[idx + 12..].trim_start_matches([':', ' ', '"']);
                        let digits: String =
                            after.chars().take_while(|c| c.is_ascii_digit()).collect();
                        (!digits.is_empty()).then_some(digits)
                    })
                    .unwrap_or_default();
                comments.push(YouTubeComment {
                    author: Self::unescape_yt_json_text(&author),
                    published: Self::unescape_yt_json_text(&published),
                    text: Self::unescape_yt_json_text(&text),
                    likes,
                    replies,
                });
            }
        }
        (count_str, comments)
    }

    #[cfg(feature = "std")]
    pub fn fetch_youtube_comments(vid: &str) -> (String, Vec<YouTubeComment>) {
        if vid.len() != 11 {
            return (String::new(), Vec::new());
        }
        if let Some(cached) = yt_comments_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(vid).cloned())
        {
            return cached;
        }

        let mut tokens: Vec<String> = Vec::new();
        let web_ua = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36";

        // 1. Primary: InnerTube /youtubei/v1/next (avoids watch?v= HTTP 429 rate-limits)
        let init_payload = format!(
            "{{\"context\":{{\"client\":{{\"clientName\":\"WEB\",\"clientVersion\":\"2.20250312.01.00\",\"hl\":\"en\",\"gl\":\"US\"}}}},\"videoId\":\"{}\"}}",
            vid
        );
        if let Ok(resp) = Self::http2_client()
            .post("https://www.youtube.com/youtubei/v1/next?prettyPrint=false")
            .timeout(std::time::Duration::from_secs(5))
            .header("Content-Type", "application/json")
            .header("User-Agent", web_ua)
            .body(init_payload)
            .send()
        {
            if let Ok(json_txt) = resp.text() {
                for marker in ["\"comment-item-section\"", "\"comments-section\""] {
                    if let Some(idx) = json_txt.find(marker) {
                        let mut win_start = idx.saturating_sub(1500);
                        while win_start < json_txt.len() && !json_txt.is_char_boundary(win_start) {
                            win_start += 1;
                        }
                        let mut win_end = (idx + 500).min(json_txt.len());
                        while win_end > win_start && !json_txt.is_char_boundary(win_end) {
                            win_end -= 1;
                        }
                        let win = &json_txt[win_start..win_end];
                        let mut pos = 0usize;
                        while let Some(rel) = win[pos..].find("\"token\":\"") {
                            let s = pos + rel + 9;
                            if let Some(end) = win[s..].find('"') {
                                let tok = win[s..s + end].to_owned();
                                if tok.len() >= 20 && !tokens.contains(&tok) {
                                    tokens.push(tok);
                                }
                                pos = s + end + 1;
                            } else {
                                break;
                            }
                        }
                    }
                }
            }
        }

        // 2. Fallback: watch?v= HTML if InnerTube next didn't return a continuation token
        if tokens.is_empty() {
            let watch_url = format!("https://www.youtube.com/watch?v={}", vid);
            if let Some((code, _, html)) = Self::http_request_raw("GET", &watch_url, None, &[]) {
                if (200..400).contains(&code) {
                    let mut cursor = 0usize;
                    while tokens.len() < 4 {
                        let Some(rel) = html[cursor..].find("\"token\":\"Eg0SC") else {
                            break;
                        };
                        let s = cursor + rel + 9;
                        let Some(end) = html[s..].find('"') else {
                            break;
                        };
                        let tok = html[s..s + end].to_owned();
                        if !tokens.contains(&tok) {
                            tokens.push(tok);
                        }
                        cursor = s + end + 1;
                    }
                }
            }
        }

        for tok in tokens {
            let payload = format!(
                "{{\"context\":{{\"client\":{{\"clientName\":\"WEB\",\"clientVersion\":\"2.20250312.01.00\",\"hl\":\"en\",\"gl\":\"US\"}}}},\"continuation\":\"{}\"}}",
                tok
            );
            if let Ok(resp) = Self::http2_client()
                .post("https://www.youtube.com/youtubei/v1/next?prettyPrint=false")
                .timeout(std::time::Duration::from_secs(5))
                .header("Content-Type", "application/json")
                .header("User-Agent", web_ua)
                .body(payload)
                .send()
            {
                if let Ok(body_str) = resp.text() {
                    let parsed = Self::parse_youtube_comments_json(&body_str);
                    if !parsed.1.is_empty() {
                        if let Ok(mut map) = yt_comments_cache().lock() {
                            map.insert(vid.to_owned(), parsed.clone());
                        }
                        return parsed;
                    }
                }
            }
        }
        (String::new(), Vec::new())
    }

    #[cfg(feature = "std")]
    pub fn parse_related_watch_videos(html: &str, current_vid: &str) -> Vec<YouTubeVideo> {
        let mut out = Vec::new();
        let mut pos = 0usize;
        while out.len() < 5 {
            let Some(rel) = html[pos..].find("\"lockupViewModel\":{") else {
                break;
            };
            let start = pos + rel;
            let next_start = html[start + 19..]
                .find("\"lockupViewModel\":{")
                .map(|n| start + 19 + n)
                .unwrap_or(html.len());
            let mut end = next_start.min(start + 12000);
            while end > start && !html.is_char_boundary(end) {
                end -= 1;
            }
            let win = &html[start..end];
            let vid = extract_json_field(win, "\"animationActivationTargetId\":\"")
                .or_else(|| extract_json_field(win, "\"contentId\":\""))
                .or_else(|| extract_json_field(win, "\"videoId\":\""));
            if let Some(vid) = vid {
                if vid.len() == 11
                    && vid != current_vid
                    && !out.iter().any(|v: &YouTubeVideo| v.video_id == vid)
                {
                    let meta_slice = win
                        .find("\"lockupMetadataViewModel\"")
                        .map(|m| &win[m..])
                        .unwrap_or(win);
                    if let Some(title) = extract_json_text_after(meta_slice, "\"title\"") {
                        let duration =
                            extract_json_field(win, "\"thumbnailBadgeViewModel\":{\"text\":\"")
                                .or_else(|| extract_json_simple_after(win, "\"lengthText\""))
                                .unwrap_or_else(|| "Live".to_owned());
                        let channel = extract_json_text_after(meta_slice, "\"metadataParts\"")
                            .or_else(|| extract_json_text_after(meta_slice, "\"shortBylineText\""))
                            .unwrap_or_else(|| "YouTube".to_owned());
                        let views = if win.contains("views") {
                            "Trending"
                        } else {
                            "Up Next"
                        }
                        .to_owned();
                        out.push(YouTubeVideo {
                            video_id: vid,
                            title: Self::unescape_yt_json_text(&title),
                            channel: Self::unescape_yt_json_text(&channel),
                            views,
                            duration,
                            published: "YouTube".to_owned(),
                            description: String::new(),
                            verified: true,
                        });
                    }
                }
            }
            pos = start + 19;
        }
        out
    }

    #[cfg(feature = "std")]
    pub fn get_related_videos_for(video_id: &str) -> Vec<YouTubeVideo> {
        if let Some(cached) = yt_related_cache()
            .lock()
            .ok()
            .and_then(|m| m.get(video_id).cloned())
        {
            return cached;
        }
        if video_id.len() == 11 {
            let watch_url = format!("https://www.youtube.com/watch?v={}", video_id);
            if let Some((code, _, body)) = Self::http_request_raw("GET", &watch_url, None, &[]) {
                if (200..400).contains(&code) {
                    let parsed = Self::parse_related_watch_videos(&body, video_id);
                    if !parsed.is_empty() {
                        if let Ok(mut map) = yt_related_cache().lock() {
                            map.insert(video_id.to_owned(), parsed.clone());
                        }
                        return parsed;
                    }
                }
            }
            let main_vid = Self::get_video_by_id(video_id);
            if let Some(mut live) = Self::fetch_youtube_search_live(&main_vid.title) {
                live.retain(|v| v.video_id != video_id && !v.title.contains(" — Video "));
                live.truncate(5);
                if !live.is_empty() {
                    if let Ok(mut map) = yt_related_cache().lock() {
                        map.insert(video_id.to_owned(), live.clone());
                    }
                    return live;
                }
            }
        }
        vec![
            Self::get_video_by_id("rel_hajj"),
            Self::get_video_by_id("rel_sirah"),
            Self::get_video_by_id("rel_marriage"),
            Self::get_video_by_id("rel_destroy"),
            Self::get_video_by_id("rel_humble"),
        ]
    }

    #[cfg(feature = "std")]
    pub fn parse_youtube_videos_from_html(html: &str) -> Vec<YouTubeVideo> {
        let mut results = Vec::new();
        let mut cursor = 0usize;
        while results.len() < 12 {
            let next_vr = html[cursor..]
                .find("\"videoRenderer\":{")
                .or_else(|| html[cursor..].find("\"videoRenderer\": {"));
            let next_lk = html[cursor..]
                .find("\"lockupViewModel\":{")
                .or_else(|| html[cursor..].find("\"lockupViewModel\": {"));
            let (rel, skip_len, is_lockup) = match (next_vr, next_lk) {
                (Some(a), Some(b)) if a <= b => (a, 17, false),
                (Some(_), Some(b)) => (b, 19, true),
                (Some(a), None) => (a, 17, false),
                (None, Some(b)) => (b, 19, true),
                (None, None) => break,
            };
            let abs_idx = cursor + rel;
            cursor = abs_idx + skip_len;

            let mut end_idx = (cursor + 6500).min(html.len());
            while end_idx > cursor && !html.is_char_boundary(end_idx) {
                end_idx -= 1;
            }
            let chunk = &html[cursor..end_idx];

            let video_id = if is_lockup {
                extract_json_field(chunk, "\"animationActivationTargetId\":\"")
                    .or_else(|| extract_json_field(chunk, "\"contentId\":\""))
                    .or_else(|| extract_json_field(chunk, "\"videoId\":\""))
            } else {
                extract_json_field(chunk, "\"videoId\":\"")
                    .or_else(|| extract_json_field(chunk, "\"videoId\": \""))
            };
            let Some(video_id) = video_id else {
                continue;
            };
            if video_id.len() != 11
                || results
                    .iter()
                    .any(|v: &YouTubeVideo| v.video_id == video_id)
            {
                continue;
            }

            let meta_slice = if is_lockup {
                chunk
                    .find("\"lockupMetadataViewModel\"")
                    .map(|m| &chunk[m..])
                    .unwrap_or(chunk)
            } else {
                chunk
            };
            let Some(raw_title) = extract_json_text_after(meta_slice, "\"title\"") else {
                continue;
            };
            let title = Self::unescape_yt_json_text(&raw_title);

            let channel = if is_lockup {
                extract_json_text_after(meta_slice, "\"metadataParts\"")
                    .or_else(|| extract_json_text_after(meta_slice, "\"shortBylineText\""))
            } else {
                extract_json_text_after(chunk, "\"ownerText\"")
                    .or_else(|| extract_json_text_after(chunk, "\"shortBylineText\""))
                    .or_else(|| extract_json_text_after(chunk, "\"longBylineText\""))
            }
            .map(|s| Self::unescape_yt_json_text(&s))
            .unwrap_or_else(|| "YouTube".to_owned());

            let views = extract_json_simple_after(chunk, "\"viewCountText\"")
                .map(|s| Self::unescape_yt_json_text(&s))
                .unwrap_or_else(|| "Trending".to_owned());

            let duration = extract_json_field(chunk, "\"thumbnailBadgeViewModel\":{\"text\":\"")
                .or_else(|| extract_json_simple_after(chunk, "\"lengthText\""))
                .unwrap_or_else(|| "Video".to_owned());

            let published = extract_json_simple_after(chunk, "\"publishedTimeText\"")
                .unwrap_or_else(|| "Recent".to_owned());

            let description = extract_json_text_after(chunk, "\"detailedMetadataSnippets\"")
                .or_else(|| extract_json_text_after(chunk, "\"snippetText\""))
                .map(|s| Self::unescape_yt_json_text(&s))
                .unwrap_or_default();

            let v = YouTubeVideo {
                video_id: video_id.clone(),
                title,
                channel,
                views,
                duration,
                published,
                description,
                verified: true,
            };
            if let Ok(mut map) = yt_video_cache().lock() {
                map.insert(video_id, v.clone());
            }
            results.push(v);
        }
        results
    }

    #[cfg(feature = "std")]
    pub fn parse_duration_to_sec(dur: &str) -> u32 {
        let parts: Vec<&str> = dur.split(':').collect();
        if parts.len() == 2 {
            let m: u32 = parts[0].trim().parse().unwrap_or(5);
            let s: u32 = parts[1].trim().parse().unwrap_or(0);
            m * 60 + s
        } else if parts.len() == 3 {
            let h: u32 = parts[0].trim().parse().unwrap_or(1);
            let m: u32 = parts[1].trim().parse().unwrap_or(0);
            let s: u32 = parts[2].trim().parse().unwrap_or(0);
            h * 3600 + m * 60 + s
        } else {
            300
        }
    }

    #[cfg(feature = "std")]
    pub fn get_player_stage_details(
        v: &YouTubeVideo,
    ) -> (
        &'static str, // stage_bg
        &'static str, // stage_border
        &'static str, // hud_tag
        &'static str, // watermark
        &'static str, // backdrop
        String,       // headline
        String,       // sub
        &'static str, // chyron_badge
        String,       // chyron_text
        &'static str, // avatar_bg
        &'static str, // avatar_text
    ) {
        if v.video_id == "yt_parliament" || v.title.contains("Parliament") {
            (
                "#020617",
                "#881337",
                "1080p60 HD • JATIYA SANGSAD BHABAN",
                "ATN NEWS 24 HD",
                "🏛️ NATIONAL PARLIAMENT OF BANGLADESH",
                "MUGDHO PURO SANGSAD • PARLIAMENTARY DEBATE".to_owned(),
                "Historic National Assembly Session • Prime Minister & All Benches Present"
                    .to_owned(),
                "⚡ ATN NEWS SPECIAL REPORT",
                "Special national reform bill passed unanimously across all parliamentary benches"
                    .to_owned(),
                "#dc2626",
                "ATN",
            )
        } else if v.video_id == "yt_mashrafe"
            || v.title.contains("মাশরাফি")
            || v.title.contains("Mashrafe")
        {
            (
                "#052e16",
                "#15803d",
                "1080p60 HD • ATN SPORTS SPECIAL",
                "CELEBRITY NEWS BD",
                "🏏 BANGLADESH CRICKET HEADQUARTERS",
                "MASHRAFE BIN MORTAZA • PRESS INTERVIEW".to_owned(),
                "\"Amar Boyos Hoyeche Amake Deshe Ashte Den\" • Live Press Conference".to_owned(),
                "🔴 CRICKET EXCLUSIVE",
                "Former captain Mashrafe shares heartfelt emotional message on national duty."
                    .to_owned(),
                "#dc2626",
                "CN",
            )
        } else if v.video_id == "yt_humble"
            || v.title.contains("চুপচাপ")
            || v.title.contains("Chupchap")
        {
            (
                "#09090b",
                "#d97706",
                "1080p60 HI-FI • MOTIVERSITY BANGLA",
                "MOTIVERSITY",
                "🔥 SILENT RESOLVE & INNER STRENGTH",
                "CHUPCHAP SORE JAN • POWERFUL SPEECH".to_owned(),
                "Learn to quietly let go of negative surroundings and focus on growth".to_owned(),
                "⚡ LIFE LESSONS",
                "\"Never argue with ignorance. Step aside quietly and let your results speak.\""
                    .to_owned(),
                "#1c1917",
                "MB",
            )
        } else if v.video_id == "bY1cozLiK14" || v.title.contains("Vlad") {
            (
                "#082f49",
                "#0284c7",
                "4K UHD 60FPS • NIKI TV OFFICIAL",
                "VLAD & NIKI",
                "🍦 MEGA ICE CREAM TRUCK EXPEDITION",
                "VLAD AND NIKI 4K GELATO QUEST".to_owned(),
                "Exploring colorful flavors with brother Niki and family".to_owned(),
                "🌟 KIDS ADVENTURE",
                "\"Look at this giant gelato cone! We found all five rainbow flavors!\"".to_owned(),
                "#0284c7",
                "VLAD",
            )
        } else if v.video_id == "pagi23" || v.title.contains("Pagol Naki") {
            (
                "#3b0764",
                "#9333ea",
                "1080p HI-FI • ACOUSTIC SESSIONS",
                "WAQAS OFFICIAL",
                "🎸 STUDIO UNPLUGGED LIVE",
                "PAGOL NAKI (ORIGINAL) • ACOUSTIC".to_owned(),
                "Bengali Diaries Volume 1 • Studio Sound Engineering Master".to_owned(),
                "🎵 STUDIO MASTER",
                "\"Tumi ki pagol naki... amar moner kotha shune jao ekbar...\"".to_owned(),
                "#a855f7",
                "WAQAS",
            )
        } else if v.video_id == "XsNGS_bxzwg" || v.title.contains("NovaOS") {
            (
                "#0f172a",
                "#2563eb",
                "1080p60 HD • NOVAOS SYSTEMS LAB",
                "RUST KERNEL ARCHITECTURE",
                "⚡ BUILDING NOVAOS 2.0 FROM SCRATCH",
                "WRITING AN OPERATING SYSTEM IN PURE RUST".to_owned(),
                "Zero C, zero inline ASM crates, monolithic microkernel & nova_uring".to_owned(),
                "🦀 SYSTEMS ENGINEERING",
                "\"Every single line of NovaOS, window manager and Aero browser is pure Rust.\""
                    .to_owned(),
                "#ff5500",
                "NOVA",
            )
        } else if v.video_id == "rel_marriage" || v.title.contains("Biyer Purbe") {
            (
                "#022c22",
                "#059669",
                "1080p60 HD • BAYYINAH BANGLA",
                "BANGLA WAZ",
                "📖 ISLAMIC PRE-MARITAL COUNSELING",
                "BIYER PURBE KICHU PROYOJONIO PORAMOSHO".to_owned(),
                "Dr. Nouman Ali Khan • Advice for Muslim Youth".to_owned(),
                "💍 MATRIMONIAL GUIDANCE",
                "\"Marriage requires immense patience, emotional maturity and mutual respect.\""
                    .to_owned(),
                "#059669",
                "NAK",
            )
        } else {
            (
                "#022c22",
                "#059669",
                "1080p60 HD • BAYYINAH AUDITORIUM",
                "AL QURAN & HIDAYAT",
                "🕌 BAYYINAH LECTURE SERIES",
                v.title.clone(),
                "Dr. Nouman Ali Khan • Advice for Muslim Youth: Purpose & Identity".to_owned(),
                "📖 SPIRITUAL WISDOM",
                "\"Our true strength is building moral clarity, patience and spiritual resilience.\"".to_owned(),
                "#cc0000",
                "NAK",
            )
        }
    }

    /// Builds combined dropdown items `(is_history, text)` for YouTube search bar.
    #[cfg(feature = "std")]
    pub fn youtube_dropdown_items(query_input: &str, history: &[String]) -> Vec<(bool, String)> {
        let q = query_input.trim().to_lowercase();
        let mut items: Vec<(bool, String)> = Vec::new();
        for h in history {
            if q.is_empty() || h.to_lowercase().contains(&q) {
                items.push((true, h.clone()));
            }
            if items.len() >= 4 {
                break;
            }
        }
        for s in Self::dynamic_youtube_suggestions(query_input) {
            if items.len() >= 6 {
                break;
            }
            if !items
                .iter()
                .any(|(_, existing)| existing.eq_ignore_ascii_case(&s))
            {
                items.push((false, s));
            }
        }
        items
    }

    #[cfg(feature = "std")]
    fn youtube_search_input_attrs(
        query_input: &str,
        fallback_text: &str,
        is_focused: bool,
        cursor_visible: bool,
    ) -> (&'static str, String) {
        if is_focused {
            let cursor = if cursor_visible { "|" } else { " " };
            let text = if query_input.is_empty() {
                format!(
                    "<span style=\"color:#065fd4; font-weight:bold;\">{}</span><span style=\"color:#888888;\">Search</span>",
                    cursor
                )
            } else {
                format!(
                    "{}<span style=\"color:#065fd4; font-weight:bold;\">{}</span>",
                    query_input, cursor
                )
            };
            ("1.5px solid #065fd4", text)
        } else if query_input.is_empty() {
            if fallback_text == "Search" {
                (
                    "1px solid #cccccc",
                    "<span style=\"color:#888888;\">Search</span>".to_owned(),
                )
            } else {
                ("1px solid #cccccc", fallback_text.to_owned())
            }
        } else {
            ("1px solid #cccccc", query_input.to_owned())
        }
    }

    #[cfg(feature = "std")]
    fn youtube_topbar_css() -> &'static str {
        ".topbar { background-color: #ffffff; border-bottom: 1px solid #e5e5e5; padding: 8px 24px; display: flex; align-items: center; justify-content: space-between; width: 100%; box-sizing: border-box; }\n\
         .top-left { display: flex; align-items: center; gap: 14px; }\n\
         .hamburger { display: inline-flex; align-items: center; color: #0f0f0f; cursor: pointer; }\n\
         .logo { display: inline-flex; align-items: center; gap: 6px; font-size: 19px; font-weight: bold; color: #0f0f0f; cursor: pointer; text-decoration: none; }\n\
         .logo-badge { font-size: 10px; color: #606060; margin-left: 1px; }\n\
         .search-container { display: flex; align-items: center; width: 540px; }\n\
         .search-pill { background-color: #ffffff; border-right: none; border-radius: 20px 0 0 20px; padding: 8px 16px; flex: 1; color: #0f0f0f; font-size: 14px; }\n\
         .search-btn { background-color: #f8f8f8; border: 1px solid #cccccc; border-radius: 0 20px 20px 0; width: 58px; height: 36px; display: inline-flex; align-items: center; justify-content: center; cursor: pointer; }\n\
         .mic-btn { background-color: #f2f2f2; border: 1px solid #e5e5e5; border-radius: 50%; width: 38px; height: 38px; display: inline-flex; align-items: center; justify-content: center; margin-left: 10px; cursor: pointer; }\n\
         .signin-btn { display: inline-flex; align-items: center; gap: 6px; border: 1px solid #d0d7de; color: #065fd4; background-color: #ffffff; border-radius: 18px; padding: 7px 14px; font-size: 13px; font-weight: bold; cursor: pointer; }"
    }

    #[cfg(feature = "std")]
    fn youtube_topbar_html(search_border: &str, display_input: &str) -> String {
        format!(
            "<div class=\"topbar\">\n\
             <div class=\"top-left\">\n\
             <div class=\"hamburger\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"#0f0f0f\"><rect x=\"3\" y=\"6\" width=\"18\" height=\"2\"/><rect x=\"3\" y=\"11\" width=\"18\" height=\"2\"/><rect x=\"3\" y=\"16\" width=\"18\" height=\"2\"/></svg></div>\n\
             <a href=\"https://www.youtube.com?feed=true\" class=\"logo\"><svg viewBox=\"0 0 28 20\" width=\"26\" height=\"18\"><rect x=\"0\" y=\"0\" width=\"28\" height=\"20\" rx=\"5\" fill=\"#ff0000\"/><polygon points=\"11,5 20,10 11,15\" fill=\"#ffffff\"/></svg><span>YouTube</span><span class=\"logo-badge\">BD</span></a>\n\
             </div>\n\
             <div class=\"search-container\">\n\
             <div class=\"search-pill\" style=\"border:{}; border-right:none;\">{}</div>\n\
             <div class=\"search-btn\"><svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><circle cx=\"11\" cy=\"11\" r=\"7\"/><line x1=\"16.5\" y1=\"16.5\" x2=\"21\" y2=\"21\"/></svg></div>\n\
             <div class=\"mic-btn\"><svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"#0f0f0f\"><rect x=\"9\" y=\"3\" width=\"6\" height=\"11\" rx=\"3\"/><path d=\"M5 11a7 7 0 0 0 14 0h-2a5 5 0 0 1-10 0H5zm6 7v3h2v-3h-2z\"/></svg></div>\n\
             </div>\n\
             <div class=\"signin-btn\"><svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"#065fd4\"><circle cx=\"12\" cy=\"8\" r=\"4\"/><path d=\"M4 20c0-4 4-6 8-6s8 2 8 6\"/></svg><span>Sign in</span></div>\n\
             </div>",
            search_border, display_input
        )
    }

    #[cfg(feature = "std")]
    fn youtube_sidebar_css() -> &'static str {
        ".layout-row { display: flex; align-items: flex-start; width: 100%; }\n\
         .sidebar { width: 200px; flex-shrink: 0; background-color: #ffffff; border-right: 1px solid #e5e5e5; padding-top: 12px; }\n\
         .side-item { display: flex; align-items: center; gap: 12px; padding: 10px 16px; font-size: 13px; color: #0f0f0f; border-radius: 10px; margin: 2px 10px; cursor: pointer; text-decoration: none; }\n\
         .side-active { background-color: #f2f2f2; font-weight: bold; }\n\
         .side-divider { border-top: 1px solid #e5e5e5; margin: 10px 14px; }\n\
         .signin-prompt { padding: 12px 18px; font-size: 12px; color: #606060; line-height: 1.4; }"
    }

    #[cfg(feature = "std")]
    fn youtube_sidebar_html(active: &str, show_signin_prompt: bool) -> String {
        let item = |href: &str, id: &str, label: &str, svg: &str| -> String {
            let cls = if active == id {
                "side-item side-active"
            } else {
                "side-item"
            };
            format!(
                "<a href=\"{}\" class=\"{}\">{}<span>{}</span></a>\n",
                href, cls, svg, label
            )
        };
        let prompt = if show_signin_prompt {
            "<div class=\"side-divider\"></div>\n<div class=\"signin-prompt\">Sign in to like videos,<br>comment, and subscribe.<br><span style=\"color:#065fd4; font-weight:bold;\">Sign in</span></div>\n"
        } else {
            ""
        };
        format!(
            "<div class=\"sidebar\">\n{}{}{}<div class=\"side-divider\"></div>\n{}{}{}<div class=\"side-divider\"></div>\n{}{}{}{}",
            item("https://www.youtube.com?feed=true", "home", "Home", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"#0f0f0f\"><path d=\"M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z\"/></svg>"),
            item("https://www.youtube.com/results?search_query=shorts", "shorts", "Shorts", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"#0f0f0f\"><polygon points=\"13,2 4,14 11,14 10,22 20,10 13,10\"/></svg>"),
            item("https://www.youtube.com/results?search_query=subscriptions", "subs", "Subscriptions", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><rect x=\"3\" y=\"7\" width=\"18\" height=\"13\" rx=\"2\"/><polygon points=\"10,11 16,14 10,17\" fill=\"#0f0f0f\" stroke=\"none\"/></svg>"),
            item("https://www.youtube.com?clean=true", "you", "You", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"#0f0f0f\"><circle cx=\"12\" cy=\"8\" r=\"4\"/><path d=\"M4 20c0-4 4-6 8-6s8 2 8 6\"/></svg>"),
            item("https://www.youtube.com?clean=true&sugg=true", "history", "History", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><circle cx=\"12\" cy=\"12\" r=\"9\"/><polyline points=\"12,7 12,12 16,14\"/></svg>"),
            prompt,
            item("https://www.youtube.com/results?search_query=music", "music", "Music", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"#0f0f0f\"><path d=\"M12 3v10.55A4 4 0 1 0 14 17V7h4V3h-6z\"/></svg>"),
            item("https://www.youtube.com/results?search_query=gaming", "gaming", "Gaming", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><rect x=\"3\" y=\"8\" width=\"18\" height=\"10\" rx=\"4\"/><line x1=\"8\" y1=\"11\" x2=\"8\" y2=\"15\"/><line x1=\"6\" y1=\"13\" x2=\"10\" y2=\"13\"/></svg>"),
            item("https://www.youtube.com/results?search_query=news", "news", "News", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\"/><line x1=\"8\" y1=\"9\" x2=\"16\" y2=\"9\"/><line x1=\"8\" y1=\"13\" x2=\"16\" y2=\"13\"/></svg>"),
            item("https://www.youtube.com/results?search_query=podcasts", "podcasts", "Podcasts", "<svg viewBox=\"0 0 24 24\" width=\"18\" height=\"18\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><circle cx=\"12\" cy=\"11\" r=\"3\"/><path d=\"M6 17a7 7 0 0 1 12 0\"/></svg>"),
        ) + "</div>"
    }

    /// Builds the clean initial landing page matching Image 1 & 2 in White Mode (Light Theme).
    #[cfg(feature = "std")]
    pub fn build_youtube_clean_home_html(
        query_input: &str,
        suggestions_open: bool,
        is_focused: bool,
        cursor_visible: bool,
    ) -> String {
        Self::build_youtube_clean_home_html_with_history(
            query_input,
            suggestions_open,
            is_focused,
            cursor_visible,
            &[],
        )
    }

    /// Builds the clean YouTube landing page with interactive search history, remove (×), and clear-all.
    #[cfg(feature = "std")]
    pub fn build_youtube_clean_home_html_with_history(
        query_input: &str,
        suggestions_open: bool,
        is_focused: bool,
        cursor_visible: bool,
        history: &[String],
    ) -> String {
        let (search_border, display_input) =
            Self::youtube_search_input_attrs(query_input, "Search", is_focused, cursor_visible);

        let sugg_display = if suggestions_open || is_focused {
            "block"
        } else {
            "none"
        };
        let items = Self::youtube_dropdown_items(query_input, history);
        let mut sugg_rows_html = String::new();
        for (is_hist, text) in &items {
            if *is_hist {
                sugg_rows_html.push_str(&format!(
                    "<div class=\"sugg-item\"><span class=\"sugg-text\">{}</span><span class=\"sugg-remove\">×</span></div>\n",
                    text
                ));
            } else {
                sugg_rows_html.push_str(&format!(
                    "<div class=\"sugg-item\"><span class=\"sugg-text\">{}</span></div>\n",
                    text
                ));
            }
        }
        let base_q = if query_input.is_empty() {
            items.first().map(|(_, t)| t.as_str()).unwrap_or("trending")
        } else {
            query_input
        };

        let topbar = Self::youtube_topbar_html(search_border, &display_input);
        let sidebar = Self::youtube_sidebar_html("you", true);

        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<title>YouTube</title>\n<style>\n\
             body {{ background-color: #ffffff; color: #0f0f0f; font-family: sans-serif; margin: 0; padding: 0; }}\n\
             {}\n{}\n\
             .sugg-dropdown {{ position: absolute; top: 52px; left: 260px; width: 460px; background-color: #ffffff; border: 1px solid #e5e5e5; border-radius: 12px; box-shadow: 0 4px 12px rgba(0,0,0,0.12); display: {}; padding: 8px 0; z-index: 100; }}\n\
             .sugg-item {{ padding: 8px 18px; font-size: 13px; color: #0f0f0f; cursor: pointer; display: flex; justify-content: space-between; }}\n\
             .sugg-footer {{ border-top: 1px solid #f2f2f2; padding: 6px 18px; font-size: 11px; color: #909090; text-align: right; }}\n\
             .content-area {{ flex: 1; min-width: 0; padding: 36px 24px; box-sizing: border-box; }}\n\
             .welcome-card {{ background-color: #f9f9f9; border: 1px solid #e5e5e5; border-radius: 16px; padding: 42px 28px; text-align: center; max-width: 580px; margin: 16px auto 26px auto; }}\n\
             .welcome-title {{ font-size: 22px; font-weight: bold; color: #0f0f0f; margin-bottom: 10px; }}\n\
             .welcome-sub {{ font-size: 14px; color: #606060; line-height: 1.5; }}\n\
             .quick-pills {{ text-align: center; margin-top: 16px; }}\n\
             .pill {{ display: inline-block; background-color: #f2f2f2; border: 1px solid #e5e5e5; color: #0f0f0f; padding: 8px 18px; border-radius: 18px; font-size: 13px; margin: 6px; cursor: pointer; text-decoration: none; }}\n\
             .pill-active {{ background-color: #0f0f0f; color: #ffffff; font-weight: bold; }}\n\
             </style>\n</head>\n<body>\n{}\n\
             <div class=\"sugg-dropdown\">\n{}\n<div class=\"sugg-footer\"><span style=\"color:#065fd4;\">Clear search history</span> • Dynamic predictions</div>\n</div>\n\
             <div class=\"layout-row\">\n{}\n\
             <div class=\"content-area\">\n\
             <div class=\"welcome-card\">\n\
             <div class=\"welcome-title\">Try searching to get started</div>\n\
             <div class=\"welcome-sub\">Search videos or open the Trending Feed to watch live streams.</div>\n\
             </div>\n\
             <div class=\"quick-pills\">\n\
             <a href=\"https://www.youtube.com/results?search_query={}\" class=\"pill pill-active\">{}</a>\n\
             <a href=\"https://www.youtube.com?feed=true\" class=\"pill\">Explore Trending Feed</a>\n\
             <a href=\"https://www.youtube.com/results?search_query=music\" class=\"pill\">Popular Music</a>\n\
             <a href=\"https://www.youtube.com/results?search_query=gaming\" class=\"pill\">Gaming Live</a>\n\
             <a href=\"https://www.youtube.com/results?search_query=coding\" class=\"pill\">Tech &amp; Coding</a>\n\
             </div>\n</div>\n</div>\n</body>\n</html>",
            Self::youtube_topbar_css(),
            Self::youtube_sidebar_css(),
            sugg_display,
            topbar,
            sugg_rows_html,
            sidebar,
            base_q.replace(' ', "+"),
            base_q
        )
    }

    /// Builds the authentic search results page matching Chrome/Brave/Firefox light mode with Flexbox topbar and SVG sidebar.
    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_search_results_html(
        query: &str,
        videos: &[YouTubeVideo],
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
    ) -> String {
        let (search_border, display_input) =
            Self::youtube_search_input_attrs(query_input, query, is_focused, cursor_visible);

        let mut cards = String::new();
        for (idx, v) in videos.iter().enumerate() {
            let thumb_html = if idx < 8 {
                if let Some(data_uri) = Self::fetch_youtube_thumbnail_data_uri(&v.video_id) {
                    format!(
                        "<div class=\"thumb-widescreen\" style=\"padding:0; border:1px solid #e5e5e5; overflow:hidden; position:relative;\"><img src=\"{}\" width=\"320\" height=\"180\" /></div>",
                        data_uri
                    )
                } else {
                    let (bg_color, border_color, badge_bg, badge_color, tag, _, _, _, _) =
                        Self::get_video_thumbnail_details(v);
                    format!(
                        "<div class=\"thumb-widescreen\" style=\"background-color:{}; border:1px solid {};\">\n\
                         <div class=\"thumb-top\"><span class=\"thumb-tag\" style=\"background-color:{}; color:{};\">{}</span><span class=\"dur-badge\">{}</span></div>\n\
                         <div class=\"thumb-headline\">{}</div>\n\
                         <div class=\"thumb-subtext\">{}</div>\n\
                         </div>",
                        bg_color, border_color, badge_bg, badge_color, tag, v.duration, v.title, v.channel
                    )
                }
            } else {
                let (bg_color, border_color, badge_bg, badge_color, tag, _, _, _, _) =
                    Self::get_video_thumbnail_details(v);
                format!(
                    "<div class=\"thumb-widescreen\" style=\"background-color:{}; border:1px solid {};\">\n\
                     <div class=\"thumb-top\"><span class=\"thumb-tag\" style=\"background-color:{}; color:{};\">{}</span><span class=\"dur-badge\">{}</span></div>\n\
                     <div class=\"thumb-headline\">{}</div>\n\
                     <div class=\"thumb-subtext\">{}</div>\n\
                     </div>",
                    bg_color, border_color, badge_bg, badge_color, tag, v.duration, v.title, v.channel
                )
            };

            let avatar_text: String = v.channel.chars().take(2).collect::<String>().to_uppercase();
            cards.push_str(&format!(
                "<a href=\"https://www.youtube.com/watch?v={}\" style=\"text-decoration:none;\"><div class=\"result-card\">\n\
                 {}\n\
                 <div class=\"result-info\">\n\
                 <div class=\"res-title\">{}</div>\n\
                 <div class=\"res-meta\">{} • {} • {}</div>\n\
                 <div class=\"res-channel\"><span class=\"ch-avatar\" style=\"background-color:#cc0000; color:#ffffff;\">{}</span> {} <svg viewBox=\"0 0 24 24\" width=\"12\" height=\"12\" fill=\"#606060\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><path d=\"M9 12.5l2 2 4.5-4.5\" stroke=\"#ffffff\" stroke-width=\"2\" fill=\"none\"/></svg></div>\n\
                 <div class=\"res-desc\">{}</div>\n\
                 </div>\n</div></a>",
                v.video_id, thumb_html, v.title, v.views, v.published, v.duration, avatar_text, v.channel, v.description
            ));
        }

        let topbar = Self::youtube_topbar_html(search_border, &display_input);
        let sidebar = Self::youtube_sidebar_html("search", false);

        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<title>{} - YouTube</title>\n<style>\n\
             body {{ background-color: #ffffff; color: #0f0f0f; font-family: sans-serif; margin: 0; padding: 0; }}\n\
             {}\n{}\n\
             .content-area {{ flex: 1; min-width: 0; padding: 18px 24px; box-sizing: border-box; }}\n\
             .result-card {{ display: flex; align-items: flex-start; gap: 18px; margin-bottom: 20px; cursor: pointer; }}\n\
             .thumb-widescreen {{ width: 320px; height: 180px; border-radius: 12px; flex-shrink: 0; padding: 10px 12px; box-sizing: border-box; }}\n\
             .thumb-top {{ display: block; width: 100%; }}\n\
             .thumb-tag {{ font-size: 10px; font-weight: bold; padding: 4px 8px; border-radius: 6px; display: inline-block; }}\n\
             .dur-badge {{ background-color: rgba(0, 0, 0, 0.85); color: #ffffff; border-radius: 4px; padding: 3px 6px; font-size: 11px; font-weight: bold; float: right; display: inline-block; }}\n\
             .thumb-headline {{ color: #ffffff; font-size: 15px; font-weight: bold; text-align: center; line-height: 1.4; margin-top: 32px; }}\n\
             .thumb-subtext {{ color: #cbd5e1; font-size: 11px; text-align: center; margin-top: 8px; }}\n\
             .result-info {{ flex: 1; min-width: 0; }}\n\
             .res-title {{ font-size: 16px; font-weight: bold; color: #0f0f0f; line-height: 1.35; margin-bottom: 6px; }}\n\
             .res-meta {{ font-size: 12px; color: #606060; margin-bottom: 6px; }}\n\
             .res-channel {{ font-size: 12px; color: #606060; margin-bottom: 8px; display: flex; align-items: center; gap: 6px; }}\n\
             .ch-avatar {{ border-radius: 50%; padding: 3px 7px; font-weight: bold; font-size: 10px; }}\n\
             .res-desc {{ font-size: 12px; color: #606060; line-height: 1.45; }}\n\
             </style>\n</head>\n<body>\n{}\n\
             <div class=\"layout-row\">\n{}\n\
             <div class=\"content-area\">\n{}\n</div>\n</div>\n</body>\n</html>",
            query,
            Self::youtube_topbar_css(),
            Self::youtube_sidebar_css(),
            topbar,
            sidebar,
            cards
        )
    }

    /// Builds the Cinema Player watch page with crisp SVG icons, expandable description,
    /// active quality/mute readouts, and reserved right-column Vortex clearance.
    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_watch_html(
        video: &YouTubeVideo,
        related: &[YouTubeVideo],
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
    ) -> String {
        Self::build_youtube_watch_html_full(
            video,
            related,
            is_playing,
            is_subscribed,
            likes,
            elapsed_sec,
            anim_frame,
            query_input,
            is_focused,
            cursor_visible,
            "720p",
            false,
            false,
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_watch_html_full(
        video: &YouTubeVideo,
        related: &[YouTubeVideo],
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        quality_label: &str,
        is_muted: bool,
        desc_expanded: bool,
    ) -> String {
        Self::build_youtube_watch_html_with_vol(
            video,
            related,
            is_playing,
            is_subscribed,
            likes,
            elapsed_sec,
            anim_frame,
            query_input,
            is_focused,
            cursor_visible,
            quality_label,
            is_muted,
            85,
            desc_expanded,
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_watch_html_with_vol(
        video: &YouTubeVideo,
        related: &[YouTubeVideo],
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        quality_label: &str,
        is_muted: bool,
        volume_pct: u8,
        desc_expanded: bool,
    ) -> String {
        let (
            stage_bg,
            stage_border,
            hud_tag,
            watermark,
            backdrop,
            _headline,
            _sub,
            _chyron_badge,
            _chyron_text,
            avatar_bg,
            _avatar_text,
        ) = Self::get_player_stage_details(video);

        let total_sec = Self::parse_duration_to_sec(&video.duration).max(1);
        let cur_sec = elapsed_sec.min(total_sec);
        let time_str = format!("{:02}:{:02}", cur_sec / 60, cur_sec % 60);
        let pct = ((cur_sec as f32 / total_sec as f32) * 100.0).clamp(0.5, 100.0);
        let timeline_width = format!("{:.1}%", pct);

        let spectrum_str = if is_playing {
            format!("SPECTRUM: {} HD • LIVE VP9 WebM + Opus", quality_label)
        } else {
            "SPECTRUM: PAUSED • Click player or press Space to resume".to_owned()
        };
        let _ = anim_frame;

        let play_btn = if is_playing {
            "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"#ffffff\"><rect x=\"6\" y=\"5\" width=\"4\" height=\"14\"/><rect x=\"14\" y=\"5\" width=\"4\" height=\"14\"/></svg><span>Pause</span>"
        } else {
            "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"#ffffff\"><polygon points=\"7,5 19,12 7,19\"/></svg><span>Play</span>"
        };
        let eff_vol = if is_muted { 0 } else { volume_pct.min(100) };
        let vol_icon = if is_muted || eff_vol == 0 {
            "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"#ffffff\"><path d=\"M3 9v6h4l5 5V4L7 9H3zm13.5 3l3-3-1.4-1.4-3 3-3-3L10.7 9l3 3-3 3 1.4 1.4 3-3 3 3 1.4-1.4-3-3z\"/></svg>"
        } else {
            "<svg viewBox=\"0 0 24 24\" width=\"16\" height=\"16\" fill=\"#ffffff\"><path d=\"M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02z\"/></svg>"
        };
        let vol_label = if is_muted {
            "Muted".to_owned()
        } else {
            format!("{}%", eff_vol)
        };
        let vol_btn = format!(
            "{}<span class=\"vol-step\">-</span><div class=\"vol-track\"><div class=\"vol-fill\" style=\"width:{}%;\"></div></div><span class=\"vol-step\">+</span><span>{}</span>",
            vol_icon, eff_vol, vol_label
        );
        let sub_btn = if is_subscribed {
            "Subscribed"
        } else {
            "Subscribe"
        };
        let sub_bg = if is_subscribed { "#f2f2f2" } else { "#0f0f0f" };
        let sub_text_color = if is_subscribed { "#0f0f0f" } else { "#ffffff" };

        let (search_border, display_input) =
            Self::youtube_search_input_attrs(query_input, "Search", is_focused, cursor_visible);

        let mut rel_cards = String::new();
        for r in related {
            let thumb_html = if let Some(uri) = Self::fetch_youtube_thumbnail_data_uri(&r.video_id)
            {
                format!(
                    "<div class=\"rel-thumb\" style=\"padding:0; border:1px solid #e5e5e5; overflow:hidden;\"><img src=\"{}\" width=\"152\" height=\"86\" /></div>",
                    uri
                )
            } else {
                let (rbg, rborder, _, _, rtag, _, _, _, _) = Self::get_video_thumbnail_details(r);
                format!(
                    "<div class=\"rel-thumb\" style=\"background-color:{}; border:1px solid {};\">
                        <div class=\"dur-badge\">{}</div>
                        <div style=\"color:#ffffff; font-size:9px; font-weight:bold; padding:4px 6px;\">{}</div>
                        <div style=\"color:#e2e8f0; font-size:11px; font-weight:bold; text-align:center; padding-top:10px;\">HD</div>
                    </div>",
                    rbg, rborder, r.duration, rtag
                )
            };
            rel_cards.push_str(&format!(
                "<a href=\"https://www.youtube.com/watch?v={}\" style=\"text-decoration:none;\"><div class=\"rel-item\">
                    {}
                    <div class=\"rel-info\">
                        <div class=\"rel-title\">{}</div>
                        <div class=\"rel-channel\">{} <svg viewBox=\"0 0 24 24\" width=\"11\" height=\"11\" fill=\"#606060\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><path d=\"M9 12.5l2 2 4.5-4.5\" stroke=\"#ffffff\" stroke-width=\"2\" fill=\"none\"/></svg></div>
                        <div class=\"rel-meta\">{} • {}</div>
                    </div>
                </div></a>",
                r.video_id, thumb_html, r.title, r.channel, r.views, r.published
            ));
        }

        let video_stage_html = if let Some(thumb_uri) =
            Self::fetch_youtube_thumbnail_data_uri(&video.video_id)
        {
            format!(
                "<div class=\"video-broadcast-frame\" style=\"background-color:#000000; padding:0; display:flex; align-items:center; justify-content:center; overflow:hidden;\">
                    <img src=\"{}\" style=\"max-width:100%; max-height:410px; object-fit:contain;\" />
                    <div style=\"display:none;\">{}</div>
                </div>",
                thumb_uri, spectrum_str
            )
        } else {
            format!(
                "<div class=\"video-broadcast-frame\" style=\"background-color:{}; border:1px solid {};\">
                    <div class=\"broadcast-top-bar\">
                        <span class=\"live-pill\">STREAM</span>
                        <span class=\"hud-stream-tag\">{}</span>
                        <span class=\"network-watermark\">{}</span>
                    </div>
                    <div class=\"broadcast-main-scene\">
                        <div class=\"scene-backdrop\">{}</div>
                        <div class=\"scene-headline\">{}</div>
                        <div class=\"scene-sub\">{}</div>
                    </div>
                    <div class=\"broadcast-spectrum-bar\">{}</div>
                </div>",
                stage_bg, stage_border, hud_tag, watermark, backdrop, video.title, video.channel, spectrum_str
            )
        };
        let dyn_avatar_text: String = video
            .channel
            .chars()
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let formatted_desc = if desc_expanded {
            format!(
                "{}<br/><span class=\"desc-toggle\">Show less</span>",
                video.description.replace('\n', "<br/>")
            )
        } else {
            let short: String = video.description.chars().take(190).collect();
            let trimmed = short.replace('\n', " ");
            if video.description.chars().count() > 190 {
                format!("{}... <span class=\"desc-toggle\">...more</span>", trimmed)
            } else {
                format!("{} <span class=\"desc-toggle\">Show more</span>", trimmed)
            }
        };

        let topbar = Self::youtube_topbar_html(search_border, &display_input);
        let (comment_count, comments) = Self::fetch_youtube_comments(&video.video_id);
        let comments_header = if !comment_count.is_empty() {
            format!("{} Comments", comment_count)
        } else if !comments.is_empty() {
            format!("{} Comments", comments.len())
        } else {
            "Comments".to_owned()
        };
        let mut comments_html = String::new();
        if comments.is_empty() {
            comments_html.push_str("<div class=\"comment-card\"><div class=\"comment-body\"><div class=\"comment-time\" style=\"margin-left:0;\">Comments are loading or unavailable for this stream.</div></div></div>");
        } else {
            for c in comments.iter().take(12) {
                let initials: String = c
                    .author
                    .trim_start_matches('@')
                    .chars()
                    .take(2)
                    .collect::<String>()
                    .to_uppercase();
                let replies_html = if c.replies.is_empty() || c.replies == "0" {
                    String::new()
                } else {
                    format!("<div class=\"comment-replies\">{} replies</div>", c.replies)
                };
                comments_html.push_str(&format!(
                    "<div class=\"comment-card\">\n\
                     <div class=\"comment-avatar\">{}</div>\n\
                     <div class=\"comment-body\">\n\
                     <div class=\"comment-author\">{} <span class=\"comment-time\">{}</span></div>\n\
                     <div class=\"comment-text\">{}</div>\n\
                     <div class=\"comment-actions\"><span>Like: {}</span><span>Reply</span></div>\n\
                     {}\n\
                     </div>\n</div>",
                    initials, c.author, c.published, c.text, c.likes, replies_html
                ));
            }
        }

        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>{} - YouTube</title>
<style>
body {{
    background-color: #ffffff;
    color: #0f0f0f;
    font-family: sans-serif;
    margin: 0;
    padding: 0;
}}
{}
.watch-container {{ padding: 14px 24px; display: flex; align-items: flex-start; gap: 22px; width: 100%; box-sizing: border-box; }}
.player-column {{ flex: 1; min-width: 0; }}
.cinema-player {{
    background-color: #000000;
    border-radius: 12px;
    border: 1px solid #1e293b;
    display: block;
    width: 100%;
    overflow: hidden;
}}
.video-broadcast-frame {{
    height: 488px;
    border-radius: 12px 12px 0 0;
    position: relative;
    padding: 0;
    box-sizing: border-box;
    display: block;
}}
.broadcast-top-bar {{ display: block; margin-bottom: 24px; padding: 14px 18px 0 18px; }}
.live-pill {{ background-color: #dc2626; color: #ffffff; border-radius: 4px; padding: 2px 7px; font-size: 11px; font-weight: bold; margin-right: 10px; }}
.hud-stream-tag {{ color: #f8fafc; font-size: 12px; font-weight: bold; }}
.network-watermark {{ float: right; color: #94a3b8; font-size: 11px; font-weight: bold; }}
.broadcast-main-scene {{ text-align: center; padding: 40px 24px 0 24px; display: block; }}
.scene-backdrop {{ font-size: 22px; color: #38bdf8; font-weight: bold; margin-bottom: 8px; }}
.scene-headline {{ font-size: 20px; color: #ffffff; font-weight: bold; line-height: 1.35; margin-bottom: 6px; }}
.scene-sub {{ font-size: 13px; color: #cbd5e1; }}
.broadcast-spectrum-bar {{
    position: absolute;
    bottom: 10px;
    left: 18px;
    right: 18px;
    font-size: 11px;
    color: #38bdf8;
}}
.timeline-bar {{
    background-color: #333333;
    height: 5px;
    width: 100%;
    position: relative;
    display: block;
}}
.timeline-fill {{
    background-color: #ff0000;
    height: 5px;
    display: block;
}}
.player-controls {{
    background-color: #0f0f0f;
    padding: 8px 14px;
    font-size: 12px;
    color: #f1f1f1;
    border-radius: 0 0 12px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
}}
.ctrl-group {{ display: flex; align-items: center; gap: 10px; }}
.ctrl-item {{ display: inline-flex; align-items: center; gap: 5px; cursor: pointer; color: #f1f1f1; }}
.ctrl-badge {{ background-color: #27272a; border: 1px solid #3f3f46; border-radius: 6px; padding: 3px 8px; font-weight: bold; font-size: 11px; }}
.vol-step {{ background-color: #27272a; border: 1px solid #52525b; border-radius: 4px; padding: 1px 6px; font-weight: bold; font-size: 11px; color: #ffffff; }}
.vol-track {{ display: block; width: 52px; height: 6px; max-height: 6px; background-color: #52525b; border-radius: 3px; position: relative; overflow: hidden; align-self: center; }}
.vol-fill {{ display: block; height: 6px; max-height: 6px; background-color: #ffffff; border-radius: 3px; }}
.vid-heading {{ font-size: 19px; font-weight: bold; color: #0f0f0f; margin-top: 14px; line-height: 1.35; }}
.channel-row {{ margin-top: 12px; padding-bottom: 12px; border-bottom: 1px solid #e5e5e5; display: flex; align-items: center; justify-content: space-between; gap: 12px; }}
.ch-left {{ display: flex; align-items: center; gap: 10px; }}
.ch-avatar-big {{
    border-radius: 50%;
    width: 40px;
    height: 40px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-weight: bold;
    font-size: 13px;
    flex-shrink: 0;
}}
.ch-details {{ display: flex; flex-direction: column; }}
.ch-name {{ font-size: 15px; font-weight: bold; color: #0f0f0f; display: inline-flex; align-items: center; gap: 4px; }}
.ch-subs {{ font-size: 12px; color: #606060; }}
.sub-pill {{
    display: inline-flex;
    align-items: center;
    justify-content: center;
    background-color: {};
    color: {};
    font-weight: bold;
    padding: 8px 16px;
    border-radius: 18px;
    font-size: 13px;
    margin-left: 8px;
    border: 1px solid #d4d4d8;
    cursor: pointer;
}}
.action-pills {{ display: flex; align-items: center; gap: 8px; }}
.action-pill {{
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background-color: #f2f2f2;
    border: 1px solid #e5e5e5;
    border-radius: 18px;
    padding: 7px 14px;
    font-size: 12px;
    font-weight: bold;
    color: #0f0f0f;
    cursor: pointer;
}}
.desc-box {{
    background-color: #f2f2f2;
    border: 1px solid #e5e5e5;
    border-radius: 12px;
    padding: 14px 16px;
    margin-top: 14px;
    font-size: 13px;
    color: #0f0f0f;
    line-height: 1.5;
    cursor: pointer;
}}
.desc-meta {{ font-weight: bold; color: #0f0f0f; margin-bottom: 6px; font-size: 13px; }}
.desc-toggle {{ color: #0f0f0f; font-weight: bold; }}
.comments-section {{ margin-top: 22px; }}
.comments-hdr {{ font-size: 18px; font-weight: bold; color: #0f0f0f; margin-bottom: 14px; display: flex; align-items: center; gap: 22px; }}
.comment-add-row {{ display: flex; align-items: center; gap: 12px; margin-bottom: 20px; }}
.comment-add-box {{ flex: 1; border-bottom: 1px solid #d4d4d8; padding: 6px 2px; font-size: 13px; color: #606060; }}
.comment-card {{ display: flex; align-items: flex-start; gap: 12px; margin-bottom: 16px; }}
.comment-avatar {{ width: 36px; height: 36px; border-radius: 50%; background-color: #334155; color: #ffffff; font-size: 12px; font-weight: bold; display: inline-flex; align-items: center; justify-content: center; flex-shrink: 0; }}
.comment-body {{ flex: 1; min-width: 0; }}
.comment-author {{ font-size: 12px; font-weight: bold; color: #0f0f0f; margin-bottom: 4px; }}
.comment-time {{ font-size: 11px; color: #606060; font-weight: normal; margin-left: 6px; }}
.comment-text {{ font-size: 13px; color: #0f0f0f; line-height: 1.45; margin-bottom: 6px; }}
.comment-actions {{ font-size: 11px; color: #606060; display: flex; align-items: center; gap: 14px; }}
.comment-replies {{ font-size: 12px; font-weight: bold; color: #065fd4; margin-top: 5px; }}
.related-column {{
    width: 340px;
    flex-shrink: 0;
    padding-top: 34px;
}}
.rel-header {{ font-size: 15px; font-weight: bold; color: #0f0f0f; margin-bottom: 12px; }}
.rel-item {{ display: flex; align-items: flex-start; gap: 10px; margin-bottom: 12px; cursor: pointer; }}
.rel-thumb {{ width: 152px; height: 86px; border-radius: 8px; flex-shrink: 0; position: relative; }}
.dur-badge {{ background-color: rgba(0, 0, 0, 0.85); color: #ffffff; border-radius: 4px; padding: 2px 4px; font-size: 10px; font-weight: bold; float: right; margin: 4px; }}
.rel-info {{ flex: 1; min-width: 0; }}
.rel-title {{ font-size: 13px; font-weight: bold; color: #0f0f0f; line-height: 1.3; margin-bottom: 4px; }}
.rel-channel {{ font-size: 11px; color: #606060; margin-bottom: 2px; display: flex; align-items: center; gap: 4px; }}
.rel-meta {{ font-size: 11px; color: #606060; }}
</style>
</head>
<body>
{}

<div class=\"watch-container\">
    <div class=\"player-column\">
        <div class=\"cinema-player\">
            {}
            <div class=\"timeline-bar\">
                <div class=\"timeline-fill\" style=\"width:{};\"></div>
            </div>
            <div class=\"player-controls\">
                <div class=\"ctrl-group\">
                    <div class=\"ctrl-item\">{}</div>
                    <div class=\"ctrl-item\"><svg viewBox=\"0 0 24 24\" width=\"15\" height=\"15\" fill=\"#ffffff\"><rect x=\"5\" y=\"5\" width=\"2\" height=\"14\"/><polygon points=\"19,5 9,12 19,19\"/></svg></div>
                    <div class=\"ctrl-item\"><svg viewBox=\"0 0 24 24\" width=\"15\" height=\"15\" fill=\"#ffffff\"><polygon points=\"5,5 15,12 5,19\"/><rect x=\"17\" y=\"5\" width=\"2\" height=\"14\"/></svg></div>
                    <div class=\"ctrl-item\">{}</div>
                    <div class=\"ctrl-item\">{} / {}</div>
                </div>
                <div class=\"ctrl-group\">
                    <div class=\"ctrl-item ctrl-badge\">CC</div>
                    <div class=\"ctrl-item ctrl-badge\"><svg viewBox=\"0 0 24 24\" width=\"13\" height=\"13\" fill=\"#ffffff\"><circle cx=\"12\" cy=\"12\" r=\"3\"/><path d=\"M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1-2 3.4-.2-.1a1.6 1.6 0 0 0-1.9.3l-.1.1-.8 2h-4l-.8-2a1.6 1.6 0 0 0-2-.4l-.2.1-2-3.4.1-.1a1.6 1.6 0 0 0 .3-1.8l-1.9-1.1V9.9l1.9-1.1a1.6 1.6 0 0 0-.3-1.8l-.1-.1 2-3.4.2.1a1.6 1.6 0 0 0 1.9-.3l.1-.1.8-2h4l.8 2a1.6 1.6 0 0 0 2 .4l.2-.1 2 3.4-.1.1a1.6 1.6 0 0 0-.3 1.8l1.9 1.1v4.2l-1.9 1z\" fill=\"none\" stroke=\"#ffffff\" stroke-width=\"1.8\"/></svg><span>{} HD</span></div>
                    <div class=\"ctrl-item ctrl-badge\"><svg viewBox=\"0 0 24 24\" width=\"13\" height=\"13\" fill=\"none\" stroke=\"#ffffff\" stroke-width=\"2\"><path d=\"M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5\"/></svg><span>Fullscreen</span></div>
                </div>
            </div>
        </div>

        <div class=\"vid-heading\">{}</div>

        <div class=\"channel-row\">
            <div class=\"ch-left\">
                <div class=\"ch-avatar-big\" style=\"background-color:{}; color:#ffffff;\">{}</div>
                <div class=\"ch-details\">
                    <div class=\"ch-name\"><span>{}</span><svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"#606060\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><path d=\"M9 12.5l2 2 4.5-4.5\" stroke=\"#ffffff\" stroke-width=\"2\" fill=\"none\"/></svg></div>
                    <div class=\"ch-subs\">Official Channel</div>
                </div>
                <div class=\"sub-pill\">{}</div>
            </div>
            <div class=\"action-pills\">
                <div class=\"action-pill\"><svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><path d=\"M7 22H4a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2h3m7-2V5a3 3 0 0 0-3-3l-4 9v11h11.28a2 2 0 0 0 2-1.7l1.38-9a2 2 0 0 0-2-2.3H14z\"/></svg><span>{}</span></div>
                <div class=\"action-pill\"><svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><path d=\"M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8\"/><polyline points=\"16 6 12 2 8 6\"/><line x1=\"12\" y1=\"2\" x2=\"12\" y2=\"15\"/></svg><span>Share</span></div>
                <div class=\"action-pill\"><svg viewBox=\"0 0 24 24\" width=\"14\" height=\"14\" fill=\"none\" stroke=\"#0f0f0f\" stroke-width=\"2\"><path d=\"M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4\"/><polyline points=\"7 10 12 15 17 10\"/><line x1=\"12\" y1=\"15\" x2=\"12\" y2=\"3\"/></svg><span>Download</span></div>
            </div>
        </div>

        <div class=\"desc-box\">
            <div class=\"desc-meta\">{} • {}</div>
            <div>{}</div>
        </div>

        <div class=\"comments-section\">
            <div class=\"comments-hdr\"><span>{}</span><span style=\"font-size:13px; color:#606060; font-weight:normal;\">Sort by</span></div>
            <div class=\"comment-add-row\">
                <div class=\"comment-avatar\" style=\"background-color:#065fd4;\">ME</div>
                <div class=\"comment-add-box\">Add a comment...</div>
            </div>
            {}
        </div>
    </div>

    <div class=\"related-column\">
        <div class=\"rel-header\">Up Next</div>
        {}
    </div>
</div>
</body>
</html>",
            video.title,
            Self::youtube_topbar_css(),
            sub_bg,
            sub_text_color,
            topbar,
            video_stage_html,
            timeline_width,
            play_btn,
            vol_btn,
            time_str,
            video.duration,
            quality_label,
            video.title,
            avatar_bg,
            dyn_avatar_text,
            video.channel,
            sub_btn,
            likes,
            video.views,
            video.published,
            formatted_desc,
            comments_header,
            comments_html,
            rel_cards
        )
    }

    #[cfg(feature = "std")]
    fn render_youtube_feed_card(v: &YouTubeVideo, fetch_thumb: bool) -> String {
        let thumb_html = if fetch_thumb {
            if let Some(uri) = Self::fetch_youtube_thumbnail_data_uri(&v.video_id) {
                format!(
                    "<div class=\"card-thumb\" style=\"padding:0; border:1px solid #e5e5e5; overflow:hidden; position:relative;\"><img src=\"{}\" style=\"width:100%; height:180px; object-fit:cover;\" /></div>",
                    uri
                )
            } else {
                let (bg_color, border_color, badge_bg, badge_color, tag, _, _, _, _) =
                    Self::get_video_thumbnail_details(v);
                format!(
                    "<div class=\"card-thumb\" style=\"background-color:{}; border:1px solid {};\">\n\
                     <div class=\"thumb-top\"><span class=\"thumb-tag\" style=\"background-color:{}; color:{};\">{}</span><span class=\"dur-badge\">{}</span></div>\n\
                     <div class=\"thumb-headline\">{}</div>\n\
                     <div class=\"thumb-subtext\">{}</div>\n\
                     </div>",
                    bg_color, border_color, badge_bg, badge_color, tag, v.duration, v.title, v.channel
                )
            }
        } else {
            let (bg_color, border_color, badge_bg, badge_color, tag, _, _, _, _) =
                Self::get_video_thumbnail_details(v);
            format!(
                "<div class=\"card-thumb\" style=\"background-color:{}; border:1px solid {};\">\n\
                 <div class=\"thumb-top\"><span class=\"thumb-tag\" style=\"background-color:{}; color:{};\">{}</span><span class=\"dur-badge\">{}</span></div>\n\
                 <div class=\"thumb-headline\">{}</div>\n\
                 <div class=\"thumb-subtext\">{}</div>\n\
                 </div>",
                bg_color, border_color, badge_bg, badge_color, tag, v.duration, v.title, v.channel
            )
        };
        let avatar_text: String = v.channel.chars().take(2).collect::<String>().to_uppercase();
        format!(
            "<a href=\"https://www.youtube.com/watch?v={}\" class=\"grid-card\" style=\"text-decoration:none; color:inherit;\">\n\
             {}\n\
             <div class=\"card-body\">\n\
             <div class=\"card-avatar\" style=\"background-color:#cc0000; color:#ffffff;\">{}</div>\n\
             <div class=\"card-text\">\n\
             <div class=\"card-title\">{}</div>\n\
             <div class=\"card-channel\">{} <svg viewBox=\"0 0 24 24\" width=\"11\" height=\"11\" fill=\"#606060\"><circle cx=\"12\" cy=\"12\" r=\"10\"/><path d=\"M9 12.5l2 2 4.5-4.5\" stroke=\"#ffffff\" stroke-width=\"2\" fill=\"none\"/></svg></div>\n\
             <div class=\"card-meta\">{} • {} • {}</div>\n\
             </div>\n</div>\n</a>",
            v.video_id, thumb_html, avatar_text, v.title, v.channel, v.views, v.published, v.duration
        )
    }

    /// Builds the dynamic Home Feed matching Chrome/Brave/Firefox light mode with Flexbox topbar and SVG sidebar.
    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_feed_html(
        category: &str,
        videos: &[YouTubeVideo],
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
    ) -> String {
        let (search_border, display_input) =
            Self::youtube_search_input_attrs(query_input, "Search", is_focused, cursor_visible);

        let row1_videos = if videos.len() >= 3 {
            &videos[0..3]
        } else {
            videos
        };
        let row2_videos = if videos.len() >= 6 {
            &videos[3..6]
        } else if videos.len() > 3 {
            &videos[3..]
        } else {
            &[]
        };
        let shorts_source = if videos.len() > 6 {
            &videos[6..videos.len().min(10)]
        } else {
            &videos[..videos.len().min(4)]
        };

        let mut row1_html = String::new();
        for (i, v) in row1_videos.iter().enumerate() {
            row1_html.push_str(&Self::render_youtube_feed_card(v, i < 6));
        }
        let mut row2_html = String::new();
        for (i, v) in row2_videos.iter().enumerate() {
            row2_html.push_str(&Self::render_youtube_feed_card(v, i < 3));
        }

        let mut shorts_html = String::new();
        for (i, v) in shorts_source.iter().enumerate() {
            let short_thumb = if i < 4 {
                if let Some(uri) = Self::fetch_youtube_thumbnail_data_uri(&v.video_id) {
                    format!(
                        "<img src=\"{}\" style=\"width:100%; height:150px; object-fit:cover; border-radius:8px; margin-bottom:8px;\" />",
                        uri
                    )
                } else {
                    String::new()
                }
            } else {
                String::new()
            };
            shorts_html.push_str(&format!(
                "<a href=\"https://www.youtube.com/watch?v={}\" class=\"short-card\" style=\"background-color:#18181b; border:1px solid #27272a; text-decoration:none;\">\n\
                 {}\n\
                 <div class=\"short-badge\">SHORT</div>\n\
                 <div class=\"short-title\">{}</div>\n\
                 <div class=\"short-views\">{}</div>\n\
                 </a>",
                v.video_id, short_thumb, v.title, v.views
            ));
        }

        let active_cat = if category.trim().is_empty() {
            "All"
        } else {
            category.trim()
        };
        let cats = [
            "All", "Music", "Gaming", "News", "Podcasts", "Live", "Tech", "Coding", "Sports",
        ];
        let mut chips_html = String::new();
        for c in cats {
            let cls = if active_cat.eq_ignore_ascii_case(c) {
                "chip chip-active"
            } else {
                "chip"
            };
            let href = if c == "All" {
                "https://www.youtube.com?feed=true".to_owned()
            } else {
                format!(
                    "https://www.youtube.com?feed=true&category={}",
                    c.replace(' ', "+")
                )
            };
            chips_html.push_str(&format!(
                "<a href=\"{}\" class=\"{}\">{}</a>\n",
                href, cls, c
            ));
        }

        let topbar = Self::youtube_topbar_html(search_border, &display_input);
        let sidebar = Self::youtube_sidebar_html("home", false);

        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<title>YouTube</title>\n<style>\n\
             body {{ background-color: #ffffff; color: #0f0f0f; font-family: sans-serif; margin: 0; padding: 0; }}\n\
             {}\n{}\n\
             .content-area {{ flex: 1; min-width: 0; padding: 16px 20px; box-sizing: border-box; }}\n\
             .chips-bar {{ margin-bottom: 18px; display: flex; flex-wrap: wrap; gap: 8px; width: 100%; }}\n\
             .chip {{ display: inline-block; background-color: #f2f2f2; border: 1px solid #e5e5e5; color: #0f0f0f; padding: 7px 14px; border-radius: 16px; font-size: 13px; cursor: pointer; text-decoration: none; }}\n\
             .chip-active {{ background-color: #0f0f0f; color: #ffffff; font-weight: bold; }}\n\
             .grid-row {{ display: flex; flex-wrap: wrap; gap: 16px; width: 100%; margin-bottom: 18px; }}\n\
             .grid-card {{ width: 31%; min-width: 240px; margin-bottom: 12px; cursor: pointer; display: block; }}\n\
             .card-thumb {{ border-radius: 12px; height: 180px; padding: 10px 12px; box-sizing: border-box; display: block; }}\n\
             .thumb-top {{ display: block; width: 100%; }}\n\
             .thumb-tag {{ font-size: 10px; font-weight: bold; padding: 4px 8px; border-radius: 6px; display: inline-block; }}\n\
             .dur-badge {{ background-color: rgba(0, 0, 0, 0.85); color: #ffffff; border-radius: 4px; padding: 3px 6px; font-size: 11px; font-weight: bold; float: right; display: inline-block; }}\n\
             .thumb-headline {{ color: #ffffff; font-size: 15px; font-weight: bold; text-align: center; line-height: 1.4; margin-top: 32px; }}\n\
             .thumb-subtext {{ color: #cbd5e1; font-size: 11px; text-align: center; margin-top: 8px; }}\n\
             .card-body {{ margin-top: 10px; display: flex; align-items: flex-start; gap: 10px; }}\n\
             .card-avatar {{ border-radius: 50%; width: 36px; height: 36px; display: inline-flex; align-items: center; justify-content: center; font-size: 11px; font-weight: bold; flex-shrink: 0; }}\n\
             .card-text {{ flex: 1; min-width: 0; }}\n\
             .card-title {{ font-size: 14px; font-weight: bold; color: #0f0f0f; line-height: 1.3; margin-bottom: 4px; }}\n\
             .card-channel {{ font-size: 12px; color: #606060; margin-bottom: 2px; display: flex; align-items: center; gap: 4px; }}\n\
             .card-meta {{ font-size: 11px; color: #606060; }}\n\
             .shorts-section {{ margin-top: 8px; margin-bottom: 24px; display: block; width: 100%; border-top: 1px solid #e5e5e5; padding-top: 16px; }}\n\
             .shorts-header {{ font-size: 17px; font-weight: bold; color: #0f0f0f; margin-bottom: 12px; display: flex; align-items: center; gap: 8px; }}\n\
             .shorts-grid {{ display: flex; gap: 12px; width: 100%; }}\n\
             .short-card {{ flex: 1; min-width: 140px; max-width: 240px; height: 245px; border-radius: 12px; padding: 10px; box-sizing: border-box; position: relative; cursor: pointer; display: block; }}\n\
             .short-badge {{ background-color: rgba(255,0,0,0.9); color: #ffffff; border-radius: 4px; padding: 2px 6px; font-size: 10px; font-weight: bold; display: inline-block; }}\n\
             .short-title {{ color: #ffffff; font-size: 12px; font-weight: bold; margin-top: 6px; line-height: 1.3; }}\n\
             .short-views {{ color: #cbd5e1; font-size: 10px; position: absolute; bottom: 10px; left: 10px; }}\n\
             </style>\n</head>\n<body>\n{}\n\
             <div class=\"layout-row\">\n{}\n\
             <div class=\"content-area\">\n\
             <div class=\"chips-bar\">\n{}\n</div>\n\
             <div class=\"grid-row\">\n{}\n</div>\n\
             <div class=\"shorts-section\">\n\
             <div class=\"shorts-header\"><svg viewBox=\"0 0 24 24\" width=\"20\" height=\"20\" fill=\"#ff0000\"><polygon points=\"13,2 4,14 11,14 10,22 20,10 13,10\"/></svg><span>Shorts</span></div>\n\
             <div class=\"shorts-grid\">\n{}\n</div>\n</div>\n\
             <div class=\"grid-row\">\n{}\n</div>\n\
             </div>\n</div>\n</body>\n</html>",
            Self::youtube_topbar_css(),
            Self::youtube_sidebar_css(),
            topbar,
            sidebar,
            chips_html,
            row1_html,
            shorts_html,
            row2_html
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_page_html(
        url_str: &str,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
    ) -> (String, String) {
        Self::build_youtube_page_html_with_history(
            url_str,
            query_input,
            is_focused,
            cursor_visible,
            is_playing,
            is_subscribed,
            likes,
            elapsed_sec,
            anim_frame,
            &[],
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_page_html_with_history(
        url_str: &str,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        history: &[String],
    ) -> (String, String) {
        Self::build_youtube_page_html_with_watch_opts(
            url_str,
            query_input,
            is_focused,
            cursor_visible,
            is_playing,
            is_subscribed,
            likes,
            elapsed_sec,
            anim_frame,
            history,
            "720p",
            false,
            false,
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_page_html_with_watch_opts(
        url_str: &str,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        history: &[String],
        quality_label: &str,
        is_muted: bool,
        desc_expanded: bool,
    ) -> (String, String) {
        Self::build_youtube_page_html_with_player_opts(
            url_str,
            query_input,
            is_focused,
            cursor_visible,
            is_playing,
            is_subscribed,
            likes,
            elapsed_sec,
            anim_frame,
            history,
            quality_label,
            is_muted,
            85,
            desc_expanded,
        )
    }

    #[cfg(feature = "std")]
    #[allow(clippy::too_many_arguments)]
    pub fn build_youtube_page_html_with_player_opts(
        url_str: &str,
        query_input: &str,
        is_focused: bool,
        cursor_visible: bool,
        is_playing: bool,
        is_subscribed: bool,
        likes: u32,
        elapsed_sec: u32,
        anim_frame: usize,
        history: &[String],
        quality_label: &str,
        is_muted: bool,
        volume_pct: u8,
        desc_expanded: bool,
    ) -> (String, String) {
        let trimmed = url_str.trim();

        // 1. Watch page: /watch?v=...
        if trimmed.contains("/watch") || trimmed.contains("watch?v=") {
            let vid = if let Some(v_part) = trimmed.split("v=").nth(1) {
                v_part.split('&').next().unwrap_or("yt_parliament")
            } else {
                "yt_parliament"
            };
            let video = Self::get_video_by_id(vid);
            let related = Self::get_related_videos_for(vid);
            let html = Self::build_youtube_watch_html_with_vol(
                &video,
                &related,
                is_playing,
                is_subscribed,
                likes,
                elapsed_sec,
                anim_frame,
                query_input,
                is_focused,
                cursor_visible,
                quality_label,
                is_muted,
                volume_pct,
                desc_expanded,
            );
            return (format!("{} - YouTube", video.title), html);
        }

        // 2. Search results page: search_query=... or ?q=...
        if trimmed.contains("search_query=") || trimmed.contains("?q=") {
            let q = if let Some(q_part) = trimmed.split("search_query=").nth(1) {
                q_part.split('&').next().unwrap_or("trending")
            } else if let Some(q_part) = trimmed.split("?q=").nth(1) {
                q_part.split('&').next().unwrap_or("trending")
            } else {
                "trending"
            };
            let decoded_q = q.replace('+', " ");
            let videos = Self::get_default_search_results(&decoded_q);
            let html = Self::build_youtube_search_results_html(
                &decoded_q,
                &videos,
                if query_input.is_empty() {
                    &decoded_q
                } else {
                    query_input
                },
                is_focused,
                cursor_visible,
            );
            return (format!("{} - YouTube", decoded_q), html);
        }

        // 3. Explicit clean/history view (?clean=true)
        if trimmed.contains("clean=true") || trimmed.contains("sugg=true") {
            let q_input = if !query_input.is_empty() {
                query_input
            } else if trimmed.contains("q=") {
                trimmed
                    .split("q=")
                    .nth(1)
                    .unwrap_or("")
                    .split('&')
                    .next()
                    .unwrap_or("")
            } else {
                ""
            };
            let sugg_open = trimmed.contains("sugg=true") || is_focused;
            let html = Self::build_youtube_clean_home_html_with_history(
                q_input,
                sugg_open,
                is_focused,
                cursor_visible,
                history,
            );
            return ("YouTube".to_owned(), html);
        }

        // 4. Dynamic YouTube Home Feed (default root youtube.com, ?feed=true, or ?category=...)
        let category = if let Some(cat_part) = trimmed.split("category=").nth(1) {
            cat_part
                .split('&')
                .next()
                .unwrap_or("All")
                .replace('+', " ")
        } else {
            "All".to_owned()
        };
        let videos = Self::fetch_youtube_feed_live(&category);
        let html = Self::build_youtube_feed_html(
            &category,
            &videos,
            query_input,
            is_focused,
            cursor_visible,
        );
        ("YouTube".to_owned(), html)
    }

    #[cfg(feature = "std")]
    fn extract_title_from_html(html: &str) -> Option<String> {
        let lower = html.to_lowercase();
        let start_tag = "<title>";
        let end_tag = "</title>";
        if let Some(start_idx) = lower.find(start_tag) {
            if let Some(end_idx) = lower[start_idx..].find(end_tag) {
                let raw_title = &html[start_idx + start_tag.len()..start_idx + end_idx];
                return Some(raw_title.trim().to_owned());
            }
        }
        None
    }

    #[cfg(feature = "std")]
    fn load_page_with_session(
        url_str: &str,
        stats: &ShieldStats,
        cookie_jar: Option<aero_engine::js::SharedCookieJar>,
        cookies_path: Option<std::path::PathBuf>,
    ) -> (String, String, Option<SharedJsSession>) {
        let trimmed = url_str.trim();
        let is_official_yt = (trimmed.contains("m.youtube.com")
            || trimmed.contains("youtube.com/shorts/")
            || trimmed.contains("official=1"))
            && trimmed.contains("youtube");
        let is_live_web = is_official_yt
            || (!trimmed.is_empty()
                && trimmed != "about:newtab"
                && trimmed != "about:blank"
                && !trimmed.starts_with("about:")
                && !trimmed.starts_with("brave://")
                && !trimmed.contains("google.com/search?q=")
                && !trimmed.contains("search.brave.com/search?q=")
                && !trimmed.contains("duckduckgo.com/?q=")
                && !trimmed.contains("bing.com/search?q=")
                && !trimmed.contains("youtube.com")
                && !trimmed.contains("youtube"));

        if is_live_web {
            match Self::fetch_live_web_session(trimmed, cookie_jar, cookies_path) {
                Ok((live_title, live_html, _logs, sess)) => (live_title, live_html, sess),
                Err(err_msg) => {
                    let title = if is_official_yt {
                        "YouTube Playback Error - Aero".to_owned()
                    } else if let Some(url) = Url::parse(trimmed) {
                        format!("{} - Aero Browser", url.host)
                    } else {
                        "Unable to Connect - Aero".to_owned()
                    };
                    (title, InternalPages::error_page(trimmed, &err_msg), None)
                }
            }
        } else {
            let (t, h) = Self::load_page(url_str, stats);
            (t, h, None)
        }
    }

    fn load_page(url_str: &str, stats: &ShieldStats) -> (String, String) {
        let trimmed = url_str.trim();

        if trimmed == "about:newtab" || trimmed.is_empty() || trimmed == "about:blank" {
            ("New Tab".to_owned(), InternalPages::new_tab(stats))
        } else if trimmed.starts_with("about:settings") || trimmed.starts_with("brave://settings") {
            let cat = if let Some(idx) = trimmed.find("category=") {
                &trimmed[idx + 9..]
            } else {
                "get-started"
            };
            (
                "Settings - Aero".to_owned(),
                InternalPages::settings_page(cat, stats),
            )
        } else if trimmed == "about:bookmarks" {
            (
                "Bookmarks - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Bookmarks Manager",
                    "Organize bookmarks and folders dynamically",
                    "<p>Loading live bookmarks...</p>",
                ),
            )
        } else if trimmed == "about:history" {
            (
                "History - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Browsing History",
                    "Live session history",
                    "<p>Loading live history...</p>",
                ),
            )
        } else if trimmed == "about:downloads" {
            (
                "Downloads - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Downloads",
                    "Active and completed downloads",
                    "<p>Loading downloads...</p>",
                ),
            )
        } else if trimmed == "about:passwords" {
            (
                "Passwords & Autofill - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Passwords and Autofill",
                    "Saved credentials & autofill profiles",
                    "<p>Loading vault...</p>",
                ),
            )
        } else if trimmed == "about:extensions" {
            (
                "Extensions - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Extensions",
                    "Installed browser extensions and scripts",
                    "<p>Loading extensions...</p>",
                ),
            )
        } else if trimmed == "about:wallet" {
            (
                "Aero Wallet".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Web3 Wallet",
                    "Local non-custodial multi-chain status",
                    "<p>Loading wallet...</p>",
                ),
            )
        } else if trimmed.starts_with("about:ai") {
            (
                "Leo AI - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Leo AI Assistant",
                    "Private AI answer & web summary",
                    "<p>Ask a question in the Omnibox or click a quick prompt.</p>",
                ),
            )
        } else if trimmed == "about:clear-data" {
            (
                "Delete Browsing Data - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Delete Browsing Data",
                    "Clear history, downloads, and cached data",
                    "<p>Loading...</p>",
                ),
            )
        } else if trimmed == "about:print" {
            (
                "Print Preview - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Print Preview",
                    "Printable snapshot & HTML export",
                    "<p>Preparing preview...</p>",
                ),
            )
        } else if trimmed == "about:apps" {
            (
                "Web Apps - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Installed Web Apps",
                    "Launch installed progressive web apps",
                    "<p>Loading apps...</p>",
                ),
            )
        } else if trimmed == "about:performance" {
            (
                "Performance - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Browser Performance",
                    "Real-time tab memory and playback diagnostics",
                    "<p>Loading metrics...</p>",
                ),
            )
        } else if trimmed == "about:task-manager" {
            (
                "Task Manager - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Task Manager",
                    "Live open tabs and background media tasks",
                    "<p>Loading tasks...</p>",
                ),
            )
        } else if trimmed == "about:sync" {
            (
                "Aero Sync".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Sync",
                    "Live local sync status across tabs & bookmarks",
                    "<p>Loading sync status...</p>",
                ),
            )
        } else if trimmed == "about:help" {
            (
                "Help & Shortcuts - Aero".to_owned(),
                Self::build_aero_shell_page(
                    "Aero Browser Help",
                    "Keyboard shortcuts and runtime guide",
                    "<p>Loading help...</p>",
                ),
            )
        } else if trimmed == "about:shields" {
            (
                "Aero Shields".to_owned(),
                InternalPages::shields_page(stats),
            )
        } else if trimmed == "about:version" {
            (
                "About Aero".to_owned(),
                InternalPages::settings_page("about", stats),
            )
        } else if trimmed.contains("google.com/search?q=")
            || trimmed.contains("search.brave.com/search?q=")
            || trimmed.contains("duckduckgo.com/?q=")
            || trimmed.contains("bing.com/search?q=")
            || trimmed.starts_with("about:search?q=")
        {
            #[cfg(feature = "std")]
            {
                let engine_name = if trimmed.contains("google.com") {
                    "Google"
                } else if trimmed.contains("brave.com") {
                    "Brave Search"
                } else if trimmed.contains("duckduckgo.com") {
                    "DuckDuckGo"
                } else if trimmed.contains("bing.com") {
                    "Bing"
                } else {
                    "Aero Search"
                };
                let q = trimmed
                    .split("q=")
                    .nth(1)
                    .unwrap_or("")
                    .split('&')
                    .next()
                    .unwrap_or("")
                    .replace('+', " ");
                (
                    format!("{} - {} Search", q, engine_name),
                    Self::build_web_search_results_html(engine_name, &q),
                )
            }
            #[cfg(not(feature = "std"))]
            {
                ("Search".to_owned(), InternalPages::new_tab(stats))
            }
        } else if (trimmed.contains("m.youtube.com")
            || trimmed.contains("youtube.com/shorts/")
            || trimmed.contains("official=1"))
            && trimmed.contains("youtube")
        {
            // Official unmodified YouTube Web Player / mobile site path
            #[cfg(feature = "std")]
            {
                match Self::fetch_live_web_with_cookies(trimmed, None) {
                    Ok((live_title, live_html, _logs)) => (live_title, live_html),
                    Err(err_msg) => (
                        "YouTube Playback Error - Aero".to_owned(),
                        InternalPages::error_page(trimmed, &err_msg),
                    ),
                }
            }
            #[cfg(not(feature = "std"))]
            {
                ("YouTube".to_owned(), InternalPages::youtube_portal())
            }
        } else if trimmed.contains("youtube.com") || trimmed.contains("youtube") {
            #[cfg(feature = "std")]
            {
                Self::build_youtube_page_html(trimmed, "", false, false, true, false, 4300, 134, 0)
            }
            #[cfg(not(feature = "std"))]
            {
                ("YouTube".to_owned(), InternalPages::youtube_portal())
            }
        } else {
            // Live network fetch via HTTP/HTTPS for all domains (GitHub, Wikipedia, Google, etc.)
            #[cfg(feature = "std")]
            {
                match Self::fetch_live_web_with_cookies(trimmed, None) {
                    Ok((live_title, live_html, _logs)) => (live_title, live_html),
                    Err(err_msg) => {
                        let title = if let Some(url) = Url::parse(trimmed) {
                            format!("{} - Aero Browser", url.host)
                        } else {
                            "Unable to Connect - Aero".to_owned()
                        };
                        (title, InternalPages::error_page(trimmed, &err_msg))
                    }
                }
            }

            // Fallback for no_std builds
            #[cfg(not(feature = "std"))]
            {
                let title = if let Some(url) = Url::parse(trimmed) {
                    format!("{} - Aero Browser", url.host)
                } else {
                    "Unable to Connect - Aero".to_owned()
                };
                (
                    title,
                    InternalPages::error_page(
                        trimmed,
                        "Could not establish a connection to this server.",
                    ),
                )
            }
        }
    }
}

pub type HttpTextResponse = (u16, Vec<(String, String)>, String);
pub type ResolvedYtStream = (String, Option<String>, Vec<String>, String);
#[cfg(feature = "std")]
type YtStreamCacheMap = std::collections::HashMap<String, (std::time::Instant, ResolvedYtStream)>;
#[cfg(feature = "std")]
type YtCommentsCacheMap = std::collections::HashMap<String, (String, Vec<YouTubeComment>)>;

/// Manages multiple tabs in an Aero browser session.
#[derive(Debug, Clone)]
pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active_index: usize,
    next_id: usize,
}

impl TabManager {
    pub fn new(stats: &ShieldStats) -> Self {
        let initial_tab = Tab::new(1, "about:newtab", stats);
        TabManager {
            tabs: vec![initial_tab],
            active_index: 0,
            next_id: 2,
        }
    }

    pub fn active_tab(&self) -> &Tab {
        &self.tabs[self.active_index]
    }

    pub fn active_tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active_index]
    }

    pub fn add_tab(&mut self, url: &str, stats: &ShieldStats) -> usize {
        let new_tab = Tab::new(self.next_id, url, stats);
        self.next_id += 1;
        self.tabs.push(new_tab);
        self.active_index = self.tabs.len() - 1;
        self.active_index
    }

    pub fn new_tab(&mut self, url: &str, stats: &ShieldStats) -> usize {
        self.add_tab(url, stats)
    }

    pub fn navigate_active(&mut self, url: &str, stats: &ShieldStats) {
        self.active_tab_mut().navigate(url, stats);
    }

    pub fn close_tab(&mut self, index: usize) {
        if self.tabs.len() <= 1 {
            // Keep at least one tab open
            return;
        }
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active_index >= self.tabs.len() {
                self.active_index = self.tabs.len() - 1;
            }
        }
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_index = index;
        }
    }
}

#[cfg(feature = "std")]
fn yt_suggest_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<String>>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Vec<String>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn yt_video_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, YouTubeVideo>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, YouTubeVideo>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn yt_thumb_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn yt_related_cache(
) -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<YouTubeVideo>>> {
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Vec<YouTubeVideo>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn yt_feed_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, Vec<YouTubeVideo>>>
{
    static CACHE: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, Vec<YouTubeVideo>>>,
    > = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn yt_comments_cache() -> &'static std::sync::Mutex<YtCommentsCacheMap> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<YtCommentsCacheMap>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(feature = "std")]
fn extract_json_field(slice: &str, prefix: &str) -> Option<String> {
    let start = slice.find(prefix)? + prefix.len();
    let rest = &slice[start..];
    let end = rest.find('"')?;
    Some(rest[..end].replace("\\\"", "\""))
}

#[cfg(feature = "std")]
fn safe_slice_window(slice: &str, start: usize, max_bytes: usize) -> &str {
    let mut end = slice.len().min(start + max_bytes);
    while end > start && !slice.is_char_boundary(end) {
        end -= 1;
    }
    &slice[start..end]
}

#[cfg(feature = "std")]
fn extract_json_text_after(slice: &str, key: &str) -> Option<String> {
    let pos = slice.find(key)?;
    let sub = safe_slice_window(slice, pos, 600);
    let patterns = [
        "\"text\": \"",
        "\"text\":\"",
        "\"content\": \"",
        "\"content\":\"",
        "\"simpleText\": \"",
        "\"simpleText\":\"",
    ];
    let mut best: Option<(usize, &str)> = None;
    for pat in patterns {
        if let Some(i) = sub.find(pat) {
            if best.is_none_or(|(bi, _)| i < bi) {
                best = Some((i, pat));
            }
        }
    }
    best.and_then(|(i, pat)| extract_json_field(&sub[i..], pat))
}

#[cfg(feature = "std")]
fn extract_json_simple_after(slice: &str, key: &str) -> Option<String> {
    let pos = slice.find(key)?;
    let sub = safe_slice_window(slice, pos, 600);
    extract_json_field(sub, "\"simpleText\": \"")
        .or_else(|| extract_json_field(sub, "\"simpleText\":\""))
}

impl Tab {
    /// Shared clean dark-mode shell HTML for dynamic `about:*` browser feature pages.
    pub fn build_aero_shell_page(title: &str, subtitle: &str, body_html: &str) -> String {
        format!(
            "<!DOCTYPE html><html><head><title>{}</title><style>\
             body {{ background-color: #0f172a; color: #f8fafc; font-family: sans-serif; margin: 0; padding: 28px 36px; }}\
             .hdr {{ border-bottom: 1px solid #334155; padding-bottom: 14px; margin-bottom: 20px; display: flex; justify-content: space-between; align-items: center; }}\
             .hdr-title {{ font-size: 22px; font-weight: bold; color: #ffffff; }}\
             .hdr-sub {{ font-size: 13px; color: #94a3b8; margin-top: 4px; }}\
             .card {{ background-color: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 14px 18px; margin-bottom: 12px; display: flex; justify-content: space-between; align-items: center; }}\
             .card-title {{ font-size: 14px; font-weight: bold; color: #f8fafc; }}\
             .card-meta {{ font-size: 12px; color: #94a3b8; margin-top: 3px; }}\
             .btn {{ display: inline-block; background-color: #3b82f6; color: #ffffff; border-radius: 8px; padding: 7px 14px; font-size: 12px; font-weight: bold; text-decoration: none; cursor: pointer; margin-left: 8px; }}\
             .btn-danger {{ background-color: #dc2626; }}\
             .btn-muted {{ background-color: #334155; }}\
             a {{ color: #38bdf8; text-decoration: none; }}\
             </style></head><body>\
             <div class=\"hdr\"><div><div class=\"hdr-title\">{}</div><div class=\"hdr-sub\">{}</div></div></div>\
             {}</body></html>",
            title, title, subtitle, body_html
        )
    }

    /// Builds a Chrome/Brave-style Web Search Results Page (SERP) with clickable links.
    #[cfg(feature = "std")]
    pub fn build_web_search_results_html(engine_name: &str, query: &str) -> String {
        let q = query.trim();
        let ql = q.to_lowercase();

        // Resolve top direct official website match (handles partial typos like "youtub", "githu")
        let mut results: Vec<(&str, String, String)> = Vec::new();
        let known_sites: &[(&[&str], &str, &str, &str)] = &[
            (
                &["youtub", "yt"],
                "YouTube",
                "https://www.youtube.com",
                "Watch, stream, and share videos on YouTube with Aero Shields ad-blocking.",
            ),
            (
                &["github", "githu"],
                "GitHub",
                "https://github.com",
                "Build and ship software on GitHub — repositories, code search, and actions.",
            ),
            (
                &["google", "googl"],
                "Google",
                "https://www.google.com",
                "Search the world's information, webpages, images, and videos.",
            ),
            (
                &["wikip", "wiki"],
                "Wikipedia",
                "https://en.wikipedia.org",
                "The free encyclopedia that anyone can edit.",
            ),
            (
                &["reddit", "reddi"],
                "Reddit",
                "https://www.reddit.com",
                "Dive into anything — communities, discussions, and news.",
            ),
            (
                &["duckduck", "ddg"],
                "DuckDuckGo",
                "https://duckduckgo.com",
                "Privacy-first web search without tracking.",
            ),
            (
                &["novaos", "nova"],
                "NovaOS",
                "https://novaos.org",
                "Pure-Rust operating system powered by Aero Browser.",
            ),
        ];
        for (keys, title, url, desc) in known_sites {
            if keys.iter().any(|k| ql.contains(k)) {
                results.push((*title, (*url).to_owned(), (*desc).to_owned()));
            }
        }
        if results.is_empty() && !ql.is_empty() && !ql.contains(' ') {
            let guess_url = format!("https://www.{}.com", ql);
            results.push((
                "Official Website",
                guess_url.clone(),
                format!("Open {} homepage directly in Aero Browser.", guess_url),
            ));
        }

        // Live DuckDuckGo Instant Answer API lookup (1.5s timeout)
        let api_url = format!(
            "https://api.duckduckgo.com/?q={}&format=json&no_html=1",
            q.replace(' ', "+")
        );
        if let Ok(resp) = Self::http2_client()
            .get(&api_url)
            .timeout(std::time::Duration::from_secs(2))
            .send()
        {
            if let Ok(body_str) = resp.text() {
                if let Some(aero_engine::js::JsValue::Object(obj)) =
                    aero_engine::js::vm::parse_json_str(&body_str)
                {
                    let b = obj.borrow();
                    if let (
                        Some(aero_engine::js::JsValue::String(abs_url)),
                        Some(aero_engine::js::JsValue::String(abs_txt)),
                    ) = (b.props.get("AbstractURL"), b.props.get("AbstractText"))
                    {
                        if !abs_url.is_empty() && !abs_txt.is_empty() {
                            results.push((
                                "Encyclopedia / Summary",
                                abs_url.clone(),
                                abs_txt.clone(),
                            ));
                        }
                    }
                }
            }
        }

        // Additional helpful web links for the query
        results.push((
            "Wikipedia Search",
            format!(
                "https://en.wikipedia.org/wiki/Special:Search?search={}",
                q.replace(' ', "+")
            ),
            format!("Search Wikipedia articles for \"{}\".", q),
        ));
        results.push((
            "YouTube Video Search",
            format!(
                "https://www.youtube.com/results?search_query={}",
                q.replace(' ', "+")
            ),
            format!("Watch videos related to \"{}\" on YouTube.", q),
        ));

        let mut cards_html = String::new();
        for (title, url, desc) in &results {
            cards_html.push_str(&format!(
                "<div class=\"serp-card\">\
                    <div class=\"serp-url\">{}</div>\
                    <div class=\"serp-title\"><a href=\"{}\">{} — {}</a></div>\
                    <div class=\"serp-desc\">{}</div>\
                </div>\n",
                url, url, title, q, desc
            ));
        }

        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>{} - {}</title>
<style>
body {{ background-color: #0f172a; color: #f1f5f9; font-family: sans-serif; margin: 0; padding: 0; }}
.serp-header {{ background-color: #131722; border-bottom: 1px solid #334155; padding: 14px 32px; }}
.serp-brand {{ font-size: 18px; font-weight: bold; color: #ffffff; display: inline-block; margin-right: 18px; }}
.serp-query {{ display: inline-block; background-color: #1e293b; border: 1px solid #ff5500; border-radius: 18px; padding: 6px 18px; color: #f8fafc; font-size: 14px; width: 420px; }}
.serp-body {{ max-width: 760px; padding: 20px 32px; }}
.serp-card {{ background-color: #1e293b; border: 1px solid #334155; border-radius: 10px; padding: 14px 18px; margin-bottom: 14px; }}
.serp-url {{ font-size: 12px; color: #4ade80; margin-bottom: 4px; }}
.serp-title {{ font-size: 17px; font-weight: bold; margin-bottom: 6px; }}
.serp-title a {{ color: #38bdf8; text-decoration: none; }}
.serp-desc {{ font-size: 13px; color: #cbd5e1; line-height: 1.45; }}
</style>
</head>
<body>
<div class=\"serp-header\">
    <span class=\"serp-brand\">{}</span>
    <span class=\"serp-query\">{}</span>
</div>
<div class=\"serp-body\">
    {}
</div>
</body>
</html>",
            q, engine_name, engine_name, q, cards_html
        )
    }
}
