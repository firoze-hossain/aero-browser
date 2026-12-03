//! # Aero Networking, URL Parser & Protocol Engine
//!
//! Handles URL tokenization, scheme dispatch (`http`, `https`, `about`, `file`),
//! internal browser pages (`about:newtab`, `about:shields`, `about:version`), and HTTP request/response payloads.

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

use crate::shields::ShieldStats;

/// Returns the honest, OS-aware User-Agent string for Aero Browser.
pub fn default_user_agent() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Aero/0.1"
    }
    #[cfg(target_os = "windows")]
    {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Aero/0.1"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Aero/0.1"
    }
}

/// Returns the honest `navigator.platform` string for the host OS.
pub fn default_navigator_platform() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "MacIntel"
    }
    #[cfg(target_os = "windows")]
    {
        "Win32"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "Linux x86_64"
    }
}

/// Returns the honest UA Client Hints `platform` token.
pub fn default_ua_ch_platform() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "macOS"
    }
    #[cfg(target_os = "windows")]
    {
        "Windows"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "Linux"
    }
}

/// Returns the honest UA Client Hints `architecture` token.
pub fn default_ua_ch_arch() -> &'static str {
    #[cfg(target_arch = "aarch64")]
    {
        "arm"
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        "x86"
    }
}

/// Returns the honest UA Client Hints `platformVersion` token.
pub fn default_ua_ch_platform_version() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "15.0.0"
    }
    #[cfg(target_os = "windows")]
    {
        "10.0.0"
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        "6.0.0"
    }
}

/// Parsed Uniform Resource Locator (URL).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub raw: String,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    pub path: String,
    pub query: Option<String>,
}

impl Url {
    /// Parses a URL string into structured components.
    pub fn parse(input: &str) -> Option<Self> {
        let input_trimmed = input.trim();
        if input_trimmed.is_empty() {
            return None;
        }

        // Support internal about: schemes
        if let Some(path) = input_trimmed.strip_prefix("about:") {
            return Some(Url {
                raw: input_trimmed.to_owned(),
                scheme: "about".to_owned(),
                host: String::new(),
                port: 0,
                path: path.to_owned(),
                query: None,
            });
        }

        // Support local file:/// schemes
        if let Some(path) = input_trimmed.strip_prefix("file://") {
            return Some(Url {
                raw: input_trimmed.to_owned(),
                scheme: "file".to_owned(),
                host: "localhost".to_owned(),
                port: 0,
                path: path.to_owned(),
                query: None,
            });
        }

        // Support data: URIs (e.g. data:image/png;base64,...)
        if let Some(path) = input_trimmed.strip_prefix("data:") {
            return Some(Url {
                raw: input_trimmed.to_owned(),
                scheme: "data".to_owned(),
                host: String::new(),
                port: 0,
                path: path.to_owned(),
                query: None,
            });
        }

        // Support blob: URIs
        if let Some(path) = input_trimmed.strip_prefix("blob:") {
            return Some(Url {
                raw: input_trimmed.to_owned(),
                scheme: "blob".to_owned(),
                host: String::new(),
                port: 0,
                path: path.to_owned(),
                query: None,
            });
        }

        let (scheme, rest) = if let Some(idx) = input_trimmed.find("://") {
            let s = input_trimmed[..idx].to_lowercase();
            let r = &input_trimmed[idx + 3..];
            (s, r)
        } else {
            // Default to https://
            ("https".to_owned(), input_trimmed)
        };

        let without_fragment = if let Some(hash_idx) = rest.find('#') {
            &rest[..hash_idx]
        } else {
            rest
        };

        let (host_port, path_query) = if let Some(slash_idx) = without_fragment.find('/') {
            (
                &without_fragment[..slash_idx],
                &without_fragment[slash_idx..],
            )
        } else if let Some(q_idx) = without_fragment.find('?') {
            (&without_fragment[..q_idx], &without_fragment[q_idx..])
        } else {
            (without_fragment, "/")
        };

        let (host, port) = if let Some(colon_idx) = host_port.find(':') {
            let h = host_port[..colon_idx].to_lowercase();
            let p = host_port[colon_idx + 1..].parse::<u16>().unwrap_or(80);
            (h, p)
        } else {
            let default_port = if scheme == "https" { 443 } else { 80 };
            (host_port.to_lowercase(), default_port)
        };

        let (path, query) = if let Some(q_idx) = path_query.find('?') {
            let p = if q_idx == 0 {
                "/"
            } else {
                &path_query[..q_idx]
            };
            (p.to_owned(), Some(path_query[q_idx + 1..].to_owned()))
        } else {
            (path_query.to_owned(), None)
        };

        Some(Url {
            raw: input_trimmed.to_owned(),
            scheme,
            host,
            port,
            path,
            query,
        })
    }

    /// Resolves a relative or absolute reference against this base URL (RFC 3986).
    pub fn resolve(&self, reference: &str) -> Option<Url> {
        let r = reference.trim();
        if r.is_empty() {
            return Some(self.clone());
        }
        if r.contains("://") || r.starts_with("about:") || r.starts_with("data:") {
            return Url::parse(r);
        }
        if let Some(after_slashes) = r.strip_prefix("//") {
            return Url::parse(&format!("{}://{}", self.scheme, after_slashes));
        }
        if r.starts_with('/') {
            return Url::parse(&format!(
                "{}://{}:{}{}",
                self.scheme, self.host, self.port, r
            ));
        }
        let base_dir = match self.path.rfind('/') {
            Some(idx) => &self.path[..=idx],
            None => "/",
        };
        let joined = format!("{}{}", base_dir, r);
        let (path_only, suffix) = match joined.find(['?', '#']) {
            Some(pos) => (&joined[..pos], &joined[pos..]),
            None => (joined.as_str(), ""),
        };
        let normalized_path = normalize_url_path(path_only);
        Url::parse(&format!(
            "{}://{}:{}{}{}",
            self.scheme, self.host, self.port, normalized_path, suffix
        ))
    }

    /// Formatted display string suitable for Omnibox and URL resolution.
    pub fn display_string(&self) -> String {
        if self.scheme == "about" {
            format!("about:{}", self.path)
        } else if self.scheme == "file" {
            format!("file://{}", self.path)
        } else if self.scheme == "data" {
            format!("data:{}", self.path)
        } else {
            let port_part = if (self.scheme == "https" && self.port == 443)
                || (self.scheme == "http" && self.port == 80)
            {
                String::new()
            } else {
                format!(":{}", self.port)
            };
            match &self.query {
                Some(q) if !q.is_empty() => format!(
                    "{}://{}{}{}?{}",
                    self.scheme, self.host, port_part, self.path, q
                ),
                _ => format!("{}://{}{}{}", self.scheme, self.host, port_part, self.path),
            }
        }
    }
}

/// Normalizes RFC 3986 dot segments (`/.` and `/..`) in a URL path.
fn normalize_url_path(path: &str) -> String {
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut stack: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            s => stack.push(s),
        }
    }
    if stack.is_empty() {
        "/".to_owned()
    } else if trailing_slash {
        format!("/{}/", stack.join("/"))
    } else {
        format!("/{}", stack.join("/"))
    }
}

/// Generates built-in internal web pages for Aero Browser.
pub struct InternalPages;

impl InternalPages {
    /// Generates a clean, minimalist, modern New Tab page (Google Chrome / Brave style).
    pub fn new_tab(_stats: &ShieldStats) -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>New Tab</title>
<style>
body {
    background-color: #0f172a;
    color: #f8fafc;
    font-family: sans-serif;
    margin: 0;
    padding: 0;
    text-align: center;
}
.newtab-box {
    max-width: 640px;
    margin: 0 auto;
    padding-top: 130px;
}
.logo {
    font-size: 42px;
    font-weight: bold;
    color: #ffffff;
    margin-bottom: 28px;
    display: block;
}
.logo-accent {
    color: #38bdf8;
}
.search-bar {
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 26px;
    padding: 14px 24px;
    width: 580px;
    margin: 0 auto 36px auto;
    color: #94a3b8;
    font-size: 15px;
    display: block;
    text-align: left;
}
.search-icon {
    display: inline-block;
    color: #64748b;
    margin-right: 12px;
    font-weight: bold;
}
.search-prompt {
    display: inline-block;
    width: 460px;
    color: #94a3b8;
}
.shortcuts-row {
    margin-top: 10px;
    text-align: center;
}
.shortcut-card {
    display: inline-block;
    width: 86px;
    margin: 0 8px;
    text-align: center;
}
.shortcut-btn {
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 24px;
    width: 48px;
    height: 48px;
    margin: 0 auto 8px auto;
    padding-top: 14px;
    text-align: center;
    font-size: 15px;
    font-weight: bold;
}
.shortcut-text {
    font-size: 12px;
    color: #cbd5e1;
    display: block;
}
</style>
</head>
<body>
<div class=\"newtab-box\">
    <div class=\"logo\">AERO<span class=\"logo-accent\">.</span></div>

    <div class=\"search-bar\">
        <span class=\"search-icon\">[Q]</span>
        <span class=\"search-prompt\">Search Google or enter address</span>
    </div>

    <div class=\"shortcuts-row\">
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #ef4444; border-color: #ef4444;\">[>]</div>
            <span class=\"shortcut-text\">YouTube</span>
        </div>
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #f8fafc; border-color: #64748b;\">[*]</div>
            <span class=\"shortcut-text\">GitHub</span>
        </div>
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #3b82f6; border-color: #3b82f6;\">[G]</div>
            <span class=\"shortcut-text\">Google</span>
        </div>
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #38bdf8; border-color: #38bdf8;\">[W]</div>
            <span class=\"shortcut-text\">Wikipedia</span>
        </div>
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #f59e0b; border-color: #f59e0b;\">[D]</div>
            <span class=\"shortcut-text\">DuckDuckGo</span>
        </div>
        <div class=\"shortcut-card\">
            <div class=\"shortcut-btn\" style=\"color: #ff4500; border-color: #ff4500;\">[R]</div>
            <span class=\"shortcut-text\">Reddit</span>
        </div>
    </div>
</div>
</body>
</html>"
            .to_owned()
    }

    /// Generates YouTube web portal interface.
    pub fn youtube_portal() -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>YouTube</title>
<style>
body {
    background-color: #0f0f0f;
    color: #f1f1f1;
    font-family: sans-serif;
    margin: 0;
    padding: 0;
}
.yt-header {
    background-color: #212121;
    border-bottom: 1px solid #303030;
    padding: 10px 20px;
    display: block;
}
.yt-logo {
    display: inline-block;
    color: #ff0000;
    font-size: 20px;
    font-weight: bold;
    width: 140px;
}
.yt-search {
    display: inline-block;
    background-color: #121212;
    border: 1px solid #303030;
    border-radius: 18px;
    padding: 8px 16px;
    width: 460px;
    color: #aaaaaa;
    font-size: 13px;
    margin: 0 16px;
}
.yt-shields-badge {
    display: inline-block;
    background-color: #ff5500;
    color: #ffffff;
    border-radius: 12px;
    padding: 4px 10px;
    font-size: 11px;
    font-weight: bold;
}
.yt-chips {
    background-color: #0f0f0f;
    padding: 10px 20px;
    border-bottom: 1px solid #272727;
}
.chip {
    display: inline-block;
    background-color: #272727;
    color: #f1f1f1;
    border-radius: 8px;
    padding: 6px 12px;
    font-size: 12px;
    margin-right: 8px;
}
.chip-active {
    background-color: #f1f1f1;
    color: #0f0f0f;
    font-weight: bold;
}
.yt-grid {
    padding: 20px;
    max-width: 1280px;
    margin: 0 auto;
}
.video-card {
    display: inline-block;
    width: 380px;
    margin: 10px 12px;
    background-color: #1a1a1a;
    border: 1px solid #2d2d2d;
    border-radius: 10px;
    padding: 12px;
}
.thumb-box {
    background-color: #282828;
    border-radius: 8px;
    height: 140px;
    padding: 12px;
    margin-bottom: 10px;
    display: block;
}
.thumb-tag {
    background-color: #ff0000;
    color: #ffffff;
    border-radius: 4px;
    padding: 2px 6px;
    font-size: 10px;
    font-weight: bold;
    display: inline-block;
    margin-bottom: 8px;
}
.vid-title {
    font-size: 14px;
    font-weight: bold;
    color: #ffffff;
    margin-bottom: 6px;
    display: block;
}
.vid-channel {
    font-size: 12px;
    color: #aaaaaa;
    margin-bottom: 4px;
    display: block;
}
.vid-meta {
    font-size: 11px;
    color: #717171;
    display: block;
}
.shield-alert {
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 8px;
    padding: 12px 18px;
    margin: 16px 20px;
    color: #38bdf8;
    font-size: 12px;
}
</style>
</head>
<body>
<div class=\"yt-header\">
    <div class=\"yt-logo\">[>] YouTube</div>
    <div class=\"yt-search\">Search YouTube videos, channels, tutorials...</div>
    <div class=\"yt-shields-badge\">Aero Shields: AD-FREE</div>
</div>

<div class=\"yt-chips\">
    <div class=\"chip chip-active\">All</div>
    <div class=\"chip\">Rust Programming</div>
    <div class=\"chip\">NovaOS 2.0</div>
    <div class=\"chip\">Operating Systems</div>
    <div class=\"chip\">Kernel Dev</div>
    <div class=\"chip\">Pure Rust Engines</div>
    <div class=\"chip\">Computer Science</div>
</div>

<div class=\"shield-alert\">
    <b>Aero Brave Shields Active:</b> 6 Video Pre-Roll Ads & 14 Tracking Pixels Blocked. Video streaming runs at maximum speed with zero interruption.
</div>

<div class=\"yt-grid\">
    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">NOVAOS 2.0</div>
            <div style=\"font-size: 16px; color: #38bdf8; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 42:15 ]</div>
        </div>
        <div class=\"vid-title\">Building NovaOS 2.0: Writing an Operating System in Pure Rust from Scratch</div>
        <div class=\"vid-channel\">NovaOS Engineering [Verified]</div>
        <div class=\"vid-meta\">542K views • 3 days ago</div>
    </div>

    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">AERO ENGINE</div>
            <div style=\"font-size: 16px; color: #ff5500; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 28:05 ]</div>
        </div>
        <div class=\"vid-title\">Aero Browser: Zero Chromium, Zero WebKit Pure Rust Engine Architecture</div>
        <div class=\"vid-channel\">Rust Systems Lab</div>
        <div class=\"vid-meta\">210K views • 1 week ago</div>
    </div>

    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">DEEP DIVE</div>
            <div style=\"font-size: 16px; color: #22c55e; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 34:10 ]</div>
        </div>
        <div class=\"vid-title\">Inside NovaFS: High-Performance Copy-on-Write B-Tree Storage Subsystem</div>
        <div class=\"vid-channel\">Kernel Deep Dive</div>
        <div class=\"vid-meta\">98K views • 4 days ago</div>
    </div>

    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">SYSTEMS</div>
            <div style=\"font-size: 16px; color: #eab308; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 19:40 ]</div>
        </div>
        <div class=\"vid-title\">Why Modern Operating Systems Are Transitioning to Safe Rust in 2026</div>
        <div class=\"vid-channel\">Tech Architecture</div>
        <div class=\"vid-meta\">389K views • 2 weeks ago</div>
    </div>

    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">GRAPHICS</div>
            <div style=\"font-size: 16px; color: #a855f7; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 21:50 ]</div>
        </div>
        <div class=\"vid-title\">Modern Framebuffer Window Management: userland/wm-rs in NovaOS</div>
        <div class=\"vid-channel\">Systems Craft</div>
        <div class=\"vid-meta\">145K views • 5 days ago</div>
    </div>

    <div class=\"video-card\">
        <div class=\"thumb-box\">
            <div class=\"thumb-tag\">KERNEL</div>
            <div style=\"font-size: 16px; color: #ec4899; margin-top: 30px; font-weight: bold; text-align: center;\">[ VIDEO PREVIEW: 15:22 ]</div>
        </div>
        <div class=\"vid-title\">SMP Tickless Preemption and Asynchronous Rings: nova_uring Engine</div>
        <div class=\"vid-channel\">OS Dev Daily</div>
        <div class=\"vid-meta\">87K views • 1 month ago</div>
    </div>
</div>
</body>
</html>".to_owned()
    }

    /// Generates GitHub portal interface.
    pub fn github_portal() -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>firoze-hossain / novaos · GitHub</title>
<style>
body {
    background-color: #0d1117;
    color: #e6edf3;
    font-family: sans-serif;
    margin: 0;
    padding: 0;
}
.gh-nav {
    background-color: #161b22;
    border-bottom: 1px solid #30363d;
    padding: 12px 24px;
    display: block;
}
.gh-logo {
    display: inline-block;
    color: #f0f6fc;
    font-size: 18px;
    font-weight: bold;
    width: 120px;
}
.gh-search {
    display: inline-block;
    background-color: #0d1117;
    border: 1px solid #30363d;
    border-radius: 6px;
    padding: 6px 14px;
    width: 320px;
    color: #8b949e;
    font-size: 12px;
}
.gh-repo-header {
    background-color: #0d1117;
    border-bottom: 1px solid #21262d;
    padding: 20px 24px 10px 24px;
}
.repo-name {
    font-size: 20px;
    color: #58a6ff;
    font-weight: bold;
    margin-bottom: 12px;
    display: block;
}
.repo-tag {
    font-size: 11px;
    color: #8b949e;
    border: 1px solid #30363d;
    border-radius: 12px;
    padding: 2px 8px;
    display: inline-block;
    margin-left: 8px;
}
.btn-group {
    display: inline-block;
    margin-bottom: 14px;
}
.gh-btn {
    display: inline-block;
    background-color: #21262d;
    border: 1px solid #30363d;
    border-radius: 6px;
    padding: 4px 12px;
    font-size: 12px;
    color: #c9d1d9;
    margin-right: 8px;
}
.gh-tabs {
    border-bottom: 1px solid #30363d;
    padding-bottom: 0px;
}
.tab-item {
    display: inline-block;
    padding: 8px 16px;
    font-size: 13px;
    color: #8b949e;
    margin-right: 8px;
}
.tab-active {
    color: #f0f6fc;
    font-weight: bold;
    border-bottom: 2px solid #f78166;
}
.main-content {
    max-width: 1100px;
    margin: 20px auto;
    padding: 0 16px;
}
.file-table {
    background-color: #161b22;
    border: 1px solid #30363d;
    border-radius: 8px;
    margin-bottom: 20px;
    padding: 8px 16px;
}
.file-row {
    border-bottom: 1px solid #21262d;
    padding: 8px 0;
    font-size: 13px;
}
.file-name {
    display: inline-block;
    width: 240px;
    color: #58a6ff;
    font-weight: bold;
}
.file-msg {
    display: inline-block;
    width: 480px;
    color: #8b949e;
}
.file-time {
    display: inline-block;
    width: 120px;
    color: #6e7681;
    text-align: right;
}
.readme-box {
    background-color: #0d1117;
    border: 1px solid #30363d;
    border-radius: 8px;
    padding: 24px;
}
.readme-header {
    border-bottom: 1px solid #21262d;
    padding-bottom: 12px;
    margin-bottom: 16px;
    font-size: 16px;
    font-weight: bold;
    color: #f0f6fc;
}
</style>
</head>
<body>
<div class=\"gh-nav\">
    <div class=\"gh-logo\">[*] GitHub</div>
    <div class=\"gh-search\">Type / to search repositories, issues...</div>
</div>

<div class=\"gh-repo-header\">
    <div class=\"repo-name\">
        firoze-hossain / novaos
        <div class=\"repo-tag\">Public</div>
    </div>
    <div class=\"btn-group\">
        <div class=\"gh-btn\">★ Star 1,420</div>
        <div class=\"gh-btn\">⑂ Fork 184</div>
        <div class=\"gh-btn\">👁 Watch 92</div>
        <div class=\"gh-btn\" style=\"background-color: #238636; color: #fff; font-weight: bold;\">[<>] Code</div>
    </div>
    <div class=\"gh-tabs\">
        <div class=\"tab-item tab-active\">Code</div>
        <div class=\"tab-item\">Issues (0)</div>
        <div class=\"tab-item\">Pull requests (0)</div>
        <div class=\"tab-item\">Actions (Passing)</div>
        <div class=\"tab-item\">Security</div>
        <div class=\"tab-item\">Insights</div>
    </div>
</div>

<div class=\"main-content\">
    <div class=\"file-table\">
        <div class=\"file-row\" style=\"color: #8b949e; font-size: 12px; font-weight: bold;\">
            <div class=\"file-name\" style=\"color: #c9d1d9;\">Branch: main</div>
            <div class=\"file-msg\">commit 3f3eca2: fix(layout): support explicit inline-block width</div>
            <div class=\"file-time\">2 mins ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[DIR] crates/aero-engine</div>
            <div class=\"file-msg\">Pure Rust HTML5/CSS3 layout & software rasterizer</div>
            <div class=\"file-time\">1 hour ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[DIR] crates/aero-ui</div>
            <div class=\"file-msg\">Brave Shields, Chrome tabs, Omnibox & Firefox reader</div>
            <div class=\"file-time\">1 hour ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[DIR] crates/aero-app</div>
            <div class=\"file-msg\">Native X11 desktop and NovaOS ring-3 application</div>
            <div class=\"file-time\">2 hours ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[DIR] kernel/</div>
            <div class=\"file-msg\">Preemptive SMP tickless scheduler & PML4 paging</div>
            <div class=\"file-time\">1 day ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[DIR] userland/</div>
            <div class=\"file-msg\">NovaOS Window Manager, terminal, calculator, calendar</div>
            <div class=\"file-time\">1 day ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[FILE] Cargo.toml</div>
            <div class=\"file-msg\">Workspace configuration and profile optimization</div>
            <div class=\"file-time\">2 days ago</div>
        </div>
        <div class=\"file-row\">
            <div class=\"file-name\">[FILE] README.md</div>
            <div class=\"file-msg\">Project architecture overview and quick start guide</div>
            <div class=\"file-time\">2 hours ago</div>
        </div>
    </div>

    <div class=\"readme-box\">
        <div class=\"readme-header\">README.md · NovaOS 2.0 Enterprise & Aero Web Navigator</div>
        <h1 style=\"color: #58a6ff; font-size: 24px;\">NovaOS 2.0 (Long Mode Enterprise)</h1>
        <p style=\"color: #c9d1d9; line-height: 1.6;\">
            A next-generation hybrid operating system kernel written in 100% pure, memory-safe Rust with preemptive SMP, NovaFS copy-on-write filesystem, POSIX compatibility layer, and native graphical window manager.
        </p>
        <p style=\"color: #8b949e;\">
            Includes <b>Aero Browser</b>: a zero-Chromium, zero-WebKit browser engine built specifically for NovaOS and Linux with built-in Brave privacy shields.
        </p>
    </div>
</div>
</body>
</html>".to_owned()
    }

    /// Generates Wikipedia encyclopedia portal.
    pub fn wikipedia_portal() -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>Operating system - Wikipedia</title>
<style>
body {
    background-color: #0b0f19;
    color: #e2e8f0;
    font-family: sans-serif;
    margin: 0;
    padding: 20px 32px;
}
.wiki-header {
    border-bottom: 1px solid #334155;
    padding-bottom: 12px;
    margin-bottom: 20px;
}
.wiki-title {
    font-size: 28px;
    color: #f8fafc;
    font-weight: bold;
}
.wiki-subtitle {
    font-size: 12px;
    color: #94a3b8;
}
.wiki-content {
    max-width: 960px;
    margin: 0 auto;
}
.infobox {
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 8px;
    padding: 16px;
    width: 280px;
    float: right;
    margin: 0 0 20px 24px;
}
.infobox-title {
    font-size: 16px;
    font-weight: bold;
    color: #38bdf8;
    text-align: center;
    border-bottom: 1px solid #334155;
    padding-bottom: 8px;
    margin-bottom: 10px;
}
.info-row {
    font-size: 12px;
    padding: 4px 0;
    border-bottom: 1px solid #273549;
}
.info-label {
    color: #94a3b8;
    font-weight: bold;
    display: inline-block;
    width: 110px;
}
.info-val {
    color: #f1f5f9;
    display: inline-block;
}
.section-h2 {
    font-size: 20px;
    color: #38bdf8;
    border-bottom: 1px solid #334155;
    padding-bottom: 6px;
    margin-top: 24px;
    margin-bottom: 12px;
}
p {
    font-size: 14px;
    line-height: 1.6;
    color: #cbd5e1;
    margin-bottom: 12px;
}
</style>
</head>
<body>
<div class=\"wiki-content\">
    <div class=\"wiki-header\">
        <div class=\"wiki-title\">Operating system</div>
        <div class=\"wiki-subtitle\">From Wikipedia, the free encyclopedia (Viewed via Aero Browser Reader)</div>
    </div>

    <div class=\"infobox\">
        <div class=\"infobox-title\">Operating System</div>
        <div class=\"info-row\"><div class=\"info-label\">Type:</div><div class=\"info-val\">System Software</div></div>
        <div class=\"info-row\"><div class=\"info-label\">Key Roles:</div><div class=\"info-val\">Hardware & Process Mgmt</div></div>
        <div class=\"info-row\"><div class=\"info-label\">Architectures:</div><div class=\"info-val\">x86_64, ARM, RISC-V</div></div>
        <div class=\"info-row\"><div class=\"info-label\">Modern Kernel:</div><div class=\"info-val\">NovaOS 2.0 (Pure Rust)</div></div>
        <div class=\"info-row\"><div class=\"info-label\">Default Browser:</div><div class=\"info-val\">Aero Browser</div></div>
    </div>

    <p>
        An <b>operating system</b> (<b>OS</b>) is system software that manages computer hardware, software resources, and provides common services for computer programs.
    </p>
    <p>
        Time-sharing operating systems schedule tasks for efficient use of the system and may also include accounting software for cost allocation of processor time, mass storage, printing, and other resources.
    </p>

    <div class=\"section-h2\">Kernel Architectures</div>
    <p>
        The kernel connects application software to the computer hardware. Traditional monolithic kernels execute all operating system services in supervisor space, while microkernels minimize privileged code.
    </p>
    <p>
        Modern innovations include hybrid memory-safe kernels like <b>NovaOS</b>, implemented entirely in safe Rust to eliminate buffer overflows, null-pointer dereferences, and concurrency hazards at compile time.
    </p>

    <div class=\"section-h2\">Memory Management & Multitasking</div>
    <p>
        Modern operating systems employ four-level paging (PML4) in x86_64 Long Mode, demand paging, and copy-on-write (CoW) virtual memory algorithms to isolate user processes from one another and from the kernel.
    </p>
</div>
</body>
</html>".to_owned()
    }

    /// Generates DuckDuckGo search portal.
    pub fn duckduckgo_portal(query: &str) -> String {
        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>DuckDuckGo — Privacy, simplified.</title>
<style>
body {{
    background-color: #171b22;
    color: #e5e9f0;
    font-family: sans-serif;
    margin: 0;
    padding: 16px 28px;
}}
.ddg-header {{
    border-bottom: 1px solid #2e3440;
    padding-bottom: 16px;
    margin-bottom: 20px;
}}
.ddg-logo {{
    color: #de5833;
    font-size: 22px;
    font-weight: bold;
    display: inline-block;
    margin-right: 20px;
}}
.ddg-search {{
    display: inline-block;
    background-color: #2e3440;
    border: 1.5px solid #4c566a;
    border-radius: 20px;
    padding: 8px 20px;
    width: 480px;
    color: #eceff4;
    font-size: 14px;
}}
.ddg-shield {{
    display: inline-block;
    background-color: #a3be8c;
    color: #2e3440;
    border-radius: 12px;
    padding: 4px 10px;
    font-size: 11px;
    font-weight: bold;
    margin-left: 20px;
}}
.results-box {{
    max-width: 780px;
}}
.result-item {{
    margin-bottom: 24px;
}}
.result-url {{
    font-size: 12px;
    color: #a3be8c;
    margin-bottom: 3px;
    display: block;
}}
.result-title {{
    font-size: 17px;
    color: #88c0d0;
    font-weight: bold;
    margin-bottom: 4px;
    display: block;
}}
.result-snippet {{
    font-size: 13px;
    color: #d8dee9;
    line-height: 1.5;
    display: block;
}}
</style>
</head>
<body>
<div class=\"ddg-header\">
    <div class=\"ddg-logo\">[D] DuckDuckGo</div>
    <div class=\"ddg-search\">{}</div>
    <div class=\"ddg-shield\">Zero Tracking • Encrypted</div>
</div>

<div class=\"results-box\">
    <div class=\"result-item\">
        <div class=\"result-url\">https://novaos.org</div>
        <div class=\"result-title\">NovaOS: The Next-Generation Pure Rust Operating System</div>
        <div class=\"result-snippet\">Official documentation and releases for NovaOS 2.0. Memory-safe Long Mode kernel with preemptive SMP, NovaFS copy-on-write filesystem, and built-in Aero Browser.</div>
    </div>

    <div class=\"result-item\">
        <div class=\"result-url\">https://github.com/firoze-hossain/aero-browser</div>
        <div class=\"result-title\">Aero Browser: Fast, Private, Pure-Rust Web Navigator</div>
        <div class=\"result-snippet\">Independent browser engine written in 100% safe Rust. Incorporates Brave privacy shields, Chrome multi-tab Omnibox, and Firefox reader mode without Chromium or WebKit dependencies.</div>
    </div>

    <div class=\"result-item\">
        <div class=\"result-url\">https://rust-lang.org</div>
        <div class=\"result-title\">Rust Programming Language - Performance & Reliability</div>
        <div class=\"result-snippet\">A language empowering everyone to build reliable and efficient software. Guaranteed memory-safety without garbage collection, enabling fearless systems engineering.</div>
    </div>
</div>
</body>
</html>",
            query
        )
    }

    /// Generates Hacker News portal.
    pub fn hackernews_portal() -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>Hacker News</title>
<style>
body {
    background-color: #f6f6ef;
    color: #222222;
    font-family: sans-serif;
    margin: 0;
    padding: 8px 12px;
}
.hn-header {
    background-color: #ff6600;
    padding: 4px 8px;
    font-size: 13px;
    font-weight: bold;
    color: #222222;
    margin-bottom: 12px;
}
.hn-title {
    display: inline-block;
    margin-right: 12px;
}
.hn-nav {
    display: inline-block;
    font-size: 12px;
    color: #222222;
}
.hn-item {
    margin-bottom: 10px;
    font-size: 13px;
}
.hn-rank {
    color: #828282;
    display: inline-block;
    width: 24px;
    text-align: right;
    margin-right: 6px;
}
.hn-link {
    color: #000000;
    font-weight: bold;
}
.hn-sub {
    font-size: 10px;
    color: #828282;
    margin-left: 34px;
    margin-top: 2px;
}
</style>
</head>
<body>
<div class=\"hn-header\">
    <div class=\"hn-title\"><b>Y Hacker News</b></div>
    <div class=\"hn-nav\">new | past | comments | ask | show | jobs | submit</div>
</div>

<div class=\"hn-item\">
    <div class=\"hn-rank\">1.</div>
    <span class=\"hn-link\">NovaOS 2.0: Writing an enterprise OS kernel in 100% pure Rust</span>
    <div class=\"hn-sub\">348 points by firoze 2 hours ago | 84 comments</div>
</div>

<div class=\"hn-item\">
    <div class=\"hn-rank\">2.</div>
    <span class=\"hn-link\">Aero: A zero-Chromium pure-Rust web engine with built-in privacy shields</span>
    <div class=\"hn-sub\">295 points by sysrust 3 hours ago | 112 comments</div>
</div>

<div class=\"hn-item\">
    <div class=\"hn-rank\">3.</div>
    <span class=\"hn-link\">Show HN: NovaFS - Copy-on-Write B-Tree enterprise filesystem</span>
    <div class=\"hn-sub\">192 points by kernellab 4 hours ago | 45 comments</div>
</div>

<div class=\"hn-item\">
    <div class=\"hn-rank\">4.</div>
    <span class=\"hn-link\">Why modern operating systems must eliminate C memory unsafety</span>
    <div class=\"hn-sub\">167 points by memory_safe 5 hours ago | 78 comments</div>
</div>

<div class=\"hn-item\">
    <div class=\"hn-rank\">5.</div>
    <span class=\"hn-link\">Building lightweight X11 desktop applications without GTK or Qt</span>
    <div class=\"hn-sub\">134 points by guicraft 6 hours ago | 29 comments</div>
</div>
</body>
</html>".to_owned()
    }

    /// Generates connection error page.
    pub fn error_page(url: &str, error: &str) -> String {
        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>Unable to Connect - Aero</title>
<style>
body {{ background-color: #0b0f19; color: #f1f5f9; padding: 40px 20px; font-family: sans-serif; text-align: center; }}
.card {{ background-color: #1e293b; border: 1px solid #334155; border-radius: 12px; padding: 28px; max-width: 600px; margin: 0 auto; }}
h1 {{ color: #ef4444; font-size: 24px; margin-bottom: 12px; }}
p {{ color: #94a3b8; font-size: 14px; line-height: 1.5; }}
.url-tag {{ background-color: #0f172a; padding: 4px 10px; border-radius: 4px; color: #38bdf8; font-family: monospace; }}
.btn {{ background-color: #3b82f6; color: #fff; padding: 9px 22px; border-radius: 6px; display: inline-block; margin-top: 16px; font-weight: bold; text-decoration: none; }}
</style>
</head>
<body>
<div class=\"card\">
    <h1>Unable to Connect to Server</h1>
    <p>Aero Browser could not establish a connection to <span class=\"url-tag\">{}</span>.</p>
    <p>{}</p>
    <p>The server may be temporarily unavailable, or your computer's internet connection may be offline.</p>
    <a href=\"{}\" class=\"btn\">Try Again</a>
</div>
</body>
</html>",
            url, error, url
        )
    }

    /// Generates the authentic Brave/Chrome/Firefox styled browser Settings page.
    pub fn settings_page(category: &str, stats: &ShieldStats) -> String {
        let cat = if category.is_empty() {
            "get-started"
        } else {
            category
        };

        let content_html = match cat {
            "appearance" => {
                "<div class=\"content-title\">Appearance</div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Aero Theme & Colors</div>
                    <div class=\"card-sub\">Select browser theme appearance. Automatically adapts to NovaOS system window theme.</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot-active\">●</span> Aero Dark Nova (Default)</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot\">○</span> Light Clean Mode</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot\">○</span> Match NovaOS System Theme</div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Toolbars & Navigation</div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Always show Bookmarks bar</span><span class=\"item-arrow\">[ON]</span></div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Show Home button</span><span class=\"item-arrow\">[ON]</span></div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Show Leo AI and Wallet shortcuts in Chrome</span><span class=\"item-arrow\">[ON]</span></div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Typography & Zoom</div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Font size</span><span class=\"item-arrow\">Medium (14px) ▾</span></div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Page zoom default</span><span class=\"item-arrow\">100% ▾</span></div>
                </div>".to_owned()
            }
            "shields" => {
                format!(
                    "<div class=\"content-title\">Shields & Privacy Protection</div>
                    <div class=\"settings-card\">
                        <div class=\"card-head\">Aero Brave Shields Engine</div>
                        <div class=\"card-sub\">Blocks trackers, intrusive video ads, and third-party tracking cookies across all web tabs.</div>
                        <div class=\"menu-item-row\"><span class=\"item-label\">Trackers & ads blocking</span><span class=\"item-arrow\">Aggressive (Shields Up) ▾</span></div>
                        <div class=\"menu-item-row\"><span class=\"item-label\">Upgrade connections to HTTPS</span><span class=\"item-arrow\">[ON]</span></div>
                        <div class=\"menu-item-row\"><span class=\"item-label\">Block third-party tracking cookies</span><span class=\"item-arrow\">[ON]</span></div>
                        <div class=\"menu-item-row\"><span class=\"item-label\">Block fingerprinting scripts</span><span class=\"item-arrow\">Strict ▾</span></div>
                    </div>
                    <div class=\"settings-card\">
                        <div class=\"card-head\">Live Telemetry Statistics</div>
                        <p style=\"font-size: 13px; color: #94a3b8;\">Trackers Blocked: <b style=\"color: #ff5500;\">{}</b> | HTTPS Upgrades: <b style=\"color: #22c55e;\">{}</b> | Data Saved: <b style=\"color: #38bdf8;\">{}</b></p>
                    </div>",
                    stats.trackers_blocked,
                    stats.https_upgrades,
                    stats.bandwidth_saved_string(),
                )
            }
            "about" | "about-aero" => {
                "<div class=\"content-title\">About Aero Browser</div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Aero Browser 1.4.0 (Official Build)</div>
                    <div class=\"card-sub\">Fast, Private, Pure-Rust Multi-Engine Web Navigator engineered for NovaOS and Linux.</div>
                    <div class=\"btn-secondary\">Check for updates</div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Multi-Paradigm Engine Architecture</div>
                    <div class=\"card-sub\">Combines the greatest architectural strengths of the top 3 modern web engines into 100% safe pure Rust:</div>
                    <p style=\"font-size: 13px; color: #cbd5e1;\"><b>• Blink Engine:</b> Fast recursive DOM parser and dynamic node hierarchy.</p>
                    <p style=\"font-size: 13px; color: #cbd5e1;\"><b>• WebKit Engine:</b> Elegant CSS style cascade, specificity calculation, and typography.</p>
                    <p style=\"font-size: 13px; color: #cbd5e1;\"><b>• Gecko Engine:</b> Robust box model flow layout, floating stacking, and border-box containment.</p>
                    <p style=\"font-size: 13px; color: #cbd5e1;\"><b>• Brave Shields:</b> Built-in native ad and tracker blocking sub-engine.</p>
                    <p style=\"font-size: 13px; color: #38bdf8;\"><b>• Zero C Dependencies:</b> Zero Chromium, zero WebKit, zero Gecko C++ dependencies.</p>
                </div>".to_owned()
            }
            _ => {
                // "get-started" (Image 4 exact layout)
                "<div class=\"content-title\">Get started</div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">Sync your settings across devices</div>
                    <div class=\"card-sub\">Aero Sync allows you to safely and privately sync your bookmarks, passwords, and history between your computers and mobile devices.</div>
                    <div class=\"btn-primary\">Start using sync</div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"profile-row\">
                        <div class=\"avatar-badge\">[U]</div>
                        <div class=\"profile-title\">Profile 1</div>
                    </div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Customise your profile name and icon</span><span class=\"item-arrow\">&gt;</span></div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Import bookmarks and settings</span><span class=\"item-arrow\">&gt;</span></div>
                </div>
                <div class=\"settings-card\">
                    <div style=\"float: right; margin-top: 4px;\"><div class=\"btn-secondary\">Make default</div></div>
                    <div class=\"card-head\">Make Aero default browser</div>
                    <div class=\"card-sub\">Aero is currently set as your default web browser on NovaOS.</div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"card-head\">On startup</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot-active\">●</span> Open the New Tab page</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot\">○</span> Continue where you left off</div>
                    <div class=\"radio-choice\"><span class=\"radio-dot\">○</span> Open a specific page or set of pages</div>
                </div>
                <div class=\"settings-card\">
                    <div class=\"menu-item-row\"><span class=\"item-label\">New tab page shows</span><span class=\"item-arrow\">Dashboard ▾</span></div>
                    <div class=\"menu-item-row\"><span class=\"item-label\">Customise dashboard settings and add widgets</span><span class=\"item-arrow\">&gt;</span></div>
                </div>".to_owned()
            }
        };

        let nav_active = |target: &str| {
            if cat == target || (cat == "get-started" && target == "get-started") {
                "nav-link nav-link-active"
            } else {
                "nav-link"
            }
        };

        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>Settings</title>
<style>
body {{
    background-color: #171923;
    color: #e2e8f0;
    font-family: sans-serif;
    margin: 0;
    padding: 0;
}}
.settings-header {{
    background-color: #1a1e29;
    border-bottom: 1px solid #2d3345;
    padding: 14px 32px;
    display: block;
}}
.header-title {{
    display: inline-block;
    font-size: 20px;
    font-weight: bold;
    color: #ffffff;
    width: 220px;
    vertical-align: middle;
}}
.header-search {{
    display: inline-block;
    background-color: #12141c;
    border: 1px solid #2d3345;
    border-radius: 20px;
    padding: 8px 18px;
    width: 380px;
    color: #94a3b8;
    font-size: 13px;
    vertical-align: middle;
}}
.settings-layout {{
    max-width: 1020px;
    margin: 0 auto;
    padding: 20px 24px;
    box-sizing: border-box;
}}
.settings-nav {{
    display: inline-block;
    width: 21%;
    vertical-align: top;
    box-sizing: border-box;
}}
.nav-link {{
    display: block;
    padding: 8px 12px;
    margin-bottom: 4px;
    border-radius: 6px;
    font-size: 13px;
    color: #94a3b8;
}}
.nav-link-active {{
    background-color: #2b3245;
    color: #38bdf8;
    font-weight: bold;
}}
.settings-content {{
    display: inline-block;
    width: 76%;
    margin-left: 2%;
    vertical-align: top;
    box-sizing: border-box;
}}
.content-title {{
    font-size: 22px;
    font-weight: bold;
    color: #ffffff;
    margin-bottom: 18px;
    display: block;
}}
.settings-card {{
    background-color: #1e2433;
    border: 1px solid #2d3345;
    border-radius: 10px;
    padding: 20px;
    margin-bottom: 16px;
    display: block;
}}
.card-head {{
    font-size: 15px;
    font-weight: bold;
    color: #ffffff;
    margin-bottom: 6px;
    display: block;
}}
.card-sub {{
    font-size: 12px;
    color: #94a3b8;
    margin-bottom: 14px;
    display: block;
    line-height: 18px;
}}
.btn-primary {{
    display: inline-block;
    background-color: #ff5500;
    color: #ffffff;
    font-size: 12px;
    font-weight: bold;
    padding: 8px 18px;
    border-radius: 6px;
}}
.btn-secondary {{
    display: inline-block;
    background-color: #2b3245;
    border: 1px solid #38bdf8;
    color: #38bdf8;
    font-size: 12px;
    font-weight: bold;
    padding: 6px 14px;
    border-radius: 6px;
}}
.profile-row {{
    margin-bottom: 14px;
    display: block;
}}
.avatar-badge {{
    display: inline-block;
    width: 32px;
    height: 32px;
    border-radius: 16px;
    background-color: #3b82f6;
    color: #ffffff;
    text-align: center;
    padding-top: 6px;
    font-weight: bold;
    vertical-align: middle;
    margin-right: 12px;
}}
.profile-title {{
    display: inline-block;
    font-size: 14px;
    font-weight: bold;
    color: #ffffff;
    vertical-align: middle;
}}
.menu-item-row {{
    padding: 12px 0;
    border-top: 1px solid #262c3d;
    display: block;
}}
.item-label {{
    display: inline-block;
    width: 88%;
    font-size: 13px;
    color: #cbd5e1;
}}
.item-arrow {{
    display: inline-block;
    width: 8%;
    font-size: 13px;
    color: #64748b;
    font-weight: bold;
    text-align: right;
}}
.radio-choice {{
    padding: 8px 0;
    display: block;
    font-size: 13px;
    color: #cbd5e1;
}}
.radio-dot-active {{
    color: #38bdf8;
    font-weight: bold;
    margin-right: 10px;
}}
.radio-dot {{
    color: #64748b;
    margin-right: 10px;
}}
</style>
</head>
<body>
<div class=\"settings-header\">
    <div class=\"header-title\">Settings</div>
    <div class=\"header-search\">[Q] Search settings</div>
</div>

<div class=\"settings-layout\">
    <div class=\"settings-nav\">
        <div class=\"{}\">Get started</div>
        <div class=\"{}\">Appearance</div>
        <div class=\"{}\">Content</div>
        <div class=\"{}\">Shields</div>
        <div class=\"{}\">Privacy and security</div>
        <div class=\"{}\">Web3</div>
        <div class=\"{}\">Leo</div>
        <div class=\"{}\">Sync</div>
        <div class=\"{}\">Search engine</div>
        <div class=\"{}\">Extensions</div>
        <div class=\"{}\">Autofill and passwords</div>
        <div class=\"{}\">Languages</div>
        <div class=\"{}\">Downloads</div>
        <div class=\"{}\">Accessibility</div>
        <div class=\"{}\">System</div>
        <div class=\"{}\">Reset settings</div>
        <div class=\"{}\">About Aero</div>
    </div>
    <div class=\"settings-content\">
        {}
    </div>
</div>
</body>
</html>",
            nav_active("get-started"),
            nav_active("appearance"),
            nav_active("content"),
            nav_active("shields"),
            nav_active("privacy"),
            nav_active("web3"),
            nav_active("leo"),
            nav_active("sync"),
            nav_active("search-engine"),
            nav_active("extensions"),
            nav_active("autofill"),
            nav_active("languages"),
            nav_active("downloads"),
            nav_active("accessibility"),
            nav_active("system"),
            nav_active("reset"),
            nav_active("about"),
            content_html
        )
    }

    /// Generates the Brave-inspired Shields Control Panel page.
    pub fn shields_page(stats: &ShieldStats) -> String {
        format!(
            "<!DOCTYPE html>
<html>
<head>
<title>Aero Shields</title>
<style>
body {{
    background-color: #0f172a;
    color: #f1f5f9;
    font-family: sans-serif;
    padding: 32px;
}}
.container {{
    max-width: 640px;
    margin: 0 auto;
}}
h1 {{
    color: #ff5500;
    margin-bottom: 8px;
}}
.card {{
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 8px;
    padding: 20px;
    margin-top: 16px;
}}
.status-badge {{
    background-color: #22c55e;
    color: #ffffff;
    padding: 4px 10px;
    border-radius: 4px;
    font-size: 12px;
    display: inline-block;
    margin-bottom: 12px;
}}
</style>
</head>
<body>
<div class=\"container\">
    <h1>Aero Privacy Shields</h1>
    <div class=\"status-badge\">SHIELDS ARE UP</div>
    <p>Aero blocks trackers, advertisements, and malicious scripts automatically without external extensions.</p>

    <div class=\"card\">
        <h3>Protection Statistics</h3>
        <p>Trackers Blocked: <b>{}</b></p>
        <p>HTTPS Upgrades: <b>{}</b></p>
        <p>Scripts Blocked: <b>{}</b></p>
        <p>Bandwidth Saved: <b>{}</b></p>
        <p>Time Saved: <b>{}</b></p>
    </div>
</div>
</body>
</html>",
            stats.trackers_blocked,
            stats.https_upgrades,
            stats.scripts_blocked,
            stats.bandwidth_saved_string(),
            stats.time_saved_string()
        )
    }

    /// Generates the Aero version and architecture spec page.
    pub fn version_page() -> String {
        "<!DOCTYPE html>
<html>
<head>
<title>About Aero</title>
<style>
body {
    background-color: #0f172a;
    color: #f1f5f9;
    font-family: sans-serif;
    padding: 32px;
}
.container {
    max-width: 640px;
    margin: 0 auto;
}
h1 {
    color: #38bdf8;
}
.card {
    background-color: #1e293b;
    border: 1px solid #334155;
    border-radius: 8px;
    padding: 20px;
    margin-top: 16px;
}
</style>
</head>
<body>
<div class=\"container\">
    <h1>Aero Browser v1.0.0</h1>
    <p>Default Modern Pure-Rust Web Browser for NovaOS</p>
    <div class=\"card\">
        <p><b>Engine:</b> AeroEngine 1.0 (Pure Rust DOM, CSS3, & Layout)</p>
        <p><b>Privacy Architecture:</b> Built-in Aero Shields (Brave-inspired)</p>
        <p><b>UI Framework:</b> Multi-Tab Hybrid (Chrome + Firefox Reader)</p>
        <p><b>Host Platform:</b> NovaOS Enterprise (x86 & x86_64 Long Mode)</p>
        <p><b>Memory Safety:</b> 100% Safe Pure Rust (Zero Chromium / Zero WebKit)</p>
    </div>
</div>
</body>
</html>"
            .to_owned()
    }
}

/// HTTP Cookie entry with Brave Shields third-party isolation metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SameSite {
    Strict,
    #[default]
    Lax,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    pub host_only: bool,
    pub expires_epoch_secs: Option<u64>,
    /// CHIPS (`Partitioned`) top-level site key (`None` = unpartitioned).
    pub partition_key: Option<String>,
}

/// Pure-Rust Cookie Jar with RFC 6265 domain/path isolation, `HttpOnly`, `SameSite`,
/// expiration, `__Secure-`/`__Host-` prefix checks, and third-party blocking support.
#[derive(Debug, Clone, Default)]
pub struct CookieJar {
    pub cookies: Vec<Cookie>,
}

impl CookieJar {
    pub fn new() -> Self {
        CookieJar {
            cookies: Vec::new(),
        }
    }

    /// Clears all cookies (used for logout / session reset).
    pub fn clear(&mut self) {
        self.cookies.clear();
    }

    /// Removes all cookies whose `expires_epoch_secs` is at or before `now_epoch_secs`.
    pub fn prune_expired(&mut self, now_epoch_secs: u64) {
        self.cookies.retain(|c| {
            c.expires_epoch_secs
                .map(|exp| exp > now_epoch_secs)
                .unwrap_or(true)
        });
    }

    #[cfg(feature = "std")]
    pub fn current_epoch_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    #[cfg(not(feature = "std"))]
    pub fn current_epoch_secs() -> u64 {
        0
    }

    /// Parses and stores a `Set-Cookie` header for `request_host` (legacy helper).
    pub fn set_from_header(
        &mut self,
        header: &str,
        request_host: &str,
        is_third_party: bool,
        block_third_party: bool,
    ) {
        if let Some(synth_url) = Url::parse(&format!("https://{}/", request_host)) {
            self.set_from_header_for_url(
                header,
                &synth_url,
                Self::current_epoch_secs(),
                is_third_party,
                block_third_party,
            );
        }
    }

    /// Parses and stores a `Set-Cookie` header with full URL context, security prefix checks,
    /// `SameSite`, `Max-Age` expiration/deletion, and domain-scope validation.
    pub fn set_from_header_for_url(
        &mut self,
        header: &str,
        request_url: &Url,
        now_epoch_secs: u64,
        is_third_party: bool,
        block_third_party: bool,
    ) {
        if is_third_party && block_third_party {
            return;
        }
        let mut parts = header.split(';');
        let kv = match parts.next() {
            Some(p) => p.trim(),
            None => return,
        };
        let (name, value) = match kv.split_once('=') {
            Some((k, v)) => (k.trim().to_owned(), v.trim().to_owned()),
            None => return,
        };
        if name.is_empty() {
            return;
        }

        let req_host = request_url.host.to_lowercase();
        let is_https = request_url.scheme.eq_ignore_ascii_case("https");
        let mut domain = req_host.clone();
        let mut host_only = true;
        let mut has_domain_attr = false;
        let default_path = match request_url.path.rfind('/') {
            Some(0) | None => "/".to_owned(),
            Some(idx) => request_url.path[..idx].to_owned(),
        };
        let mut path = default_path;
        let mut secure = false;
        let mut http_only = false;
        let mut same_site = SameSite::Lax;
        let mut expires_epoch_secs: Option<u64> = None;
        let mut delete_now = false;
        let mut partitioned = false;

        for attr in parts {
            let a = attr.trim();
            if a.eq_ignore_ascii_case("secure") {
                secure = true;
            } else if a.eq_ignore_ascii_case("httponly") {
                http_only = true;
            } else if a.eq_ignore_ascii_case("partitioned") {
                partitioned = true;
            } else if let Some((ak, av)) = a.split_once('=') {
                let ak_t = ak.trim();
                let av_t = av.trim();
                if ak_t.eq_ignore_ascii_case("domain") {
                    let dom = av_t.trim_start_matches('.').to_lowercase();
                    if !dom.is_empty() {
                        domain = dom;
                        host_only = false;
                        has_domain_attr = true;
                    }
                } else if ak_t.eq_ignore_ascii_case("path") {
                    if av_t.starts_with('/') {
                        path = av_t.to_owned();
                    }
                } else if ak_t.eq_ignore_ascii_case("max-age") {
                    if let Ok(secs) = av_t.parse::<i64>() {
                        if secs <= 0 {
                            delete_now = true;
                            expires_epoch_secs = Some(0);
                        } else {
                            expires_epoch_secs = Some(now_epoch_secs.saturating_add(secs as u64));
                        }
                    }
                } else if ak_t.eq_ignore_ascii_case("samesite") {
                    if av_t.eq_ignore_ascii_case("strict") {
                        same_site = SameSite::Strict;
                    } else if av_t.eq_ignore_ascii_case("none") {
                        same_site = SameSite::None;
                    } else {
                        same_site = SameSite::Lax;
                    }
                }
            }
        }

        // Domain scope check: request host must match or be a subdomain of `domain`,
        // and disallow single-label TLD cookies (e.g. Domain=com).
        if !host_only {
            if !domain.contains('.') {
                return;
            }
            let scope_ok = req_host == domain || req_host.ends_with(&format!(".{}", domain));
            if !scope_ok {
                return;
            }
        }

        // Security prefix checks (RFC 6265bis)
        if name.starts_with("__Secure-") && (!secure || !is_https) {
            return;
        }
        if name.starts_with("__Host-") && (!secure || !is_https || has_domain_attr || path != "/") {
            return;
        }
        // SameSite=None requires Secure
        if same_site == SameSite::None && !secure {
            return;
        }
        // CHIPS Partitioned cookies require Secure
        if partitioned && !secure {
            return;
        }
        let partition_key = if partitioned {
            Some(req_host.clone())
        } else {
            None
        };

        if delete_now {
            self.cookies.retain(|c| {
                !(c.name == name
                    && c.domain == domain
                    && c.path == path
                    && c.partition_key == partition_key)
            });
            return;
        }

        if let Some(existing) = self.cookies.iter_mut().find(|c| {
            c.name == name
                && c.domain == domain
                && c.path == path
                && c.partition_key == partition_key
        }) {
            existing.value = value;
            existing.secure = secure;
            existing.http_only = http_only;
            existing.same_site = same_site;
            existing.host_only = host_only;
            existing.expires_epoch_secs = expires_epoch_secs;
            existing.partition_key = partition_key;
        } else {
            self.cookies.push(Cookie {
                name,
                value,
                domain,
                path,
                secure,
                http_only,
                same_site,
                host_only,
                expires_epoch_secs,
                partition_key,
            });
        }
    }

    /// Parses and stores a CHIPS-aware `Set-Cookie` header scoped to `top_frame_site`.
    pub fn set_from_header_partitioned(
        &mut self,
        request_url: &Url,
        set_cookie_header: &str,
        now_epoch_secs: u64,
        top_frame_site: Option<&str>,
    ) {
        let before = self.cookies.len();
        self.set_from_header_for_url(
            set_cookie_header,
            request_url,
            now_epoch_secs,
            top_frame_site.is_some(),
            false,
        );
        if let Some(site) = top_frame_site {
            let lower_site = site.to_lowercase();
            // Update newly pushed or matching partitioned cookie's partition_key to `top_frame_site`
            if self.cookies.len() > before {
                if let Some(last) = self.cookies.last_mut() {
                    if last.partition_key.is_some() {
                        last.partition_key = Some(lower_site);
                    }
                }
            } else {
                let name = set_cookie_header
                    .split(';')
                    .next()
                    .and_then(|kv| kv.split_once('='))
                    .map(|(k, _)| k.trim())
                    .unwrap_or("");
                for c in self.cookies.iter_mut().rev() {
                    if c.name == name && c.partition_key.is_some() {
                        c.partition_key = Some(lower_site);
                        break;
                    }
                }
            }
        }
    }

    /// Builds the `Cookie:` header value for an HTTP request to `url` (includes `HttpOnly`).
    pub fn header_for_url(&self, url: &Url) -> Option<String> {
        self.header_for_request(url, Self::current_epoch_secs(), true, true)
    }

    /// Builds the `document.cookie` string for `url` (strictly excludes `HttpOnly` cookies).
    pub fn document_cookie_for_url(&self, url: &Url) -> String {
        self.header_for_request(url, Self::current_epoch_secs(), true, false)
            .unwrap_or_default()
    }

    /// Builds the `Cookie:` header value enforcing `Secure`, `HttpOnly`, `SameSite`,
    /// expiration, `host_only`, and RFC 6265 path matching.
    pub fn header_for_request(
        &self,
        url: &Url,
        now_epoch_secs: u64,
        is_same_site: bool,
        include_http_only: bool,
    ) -> Option<String> {
        self.header_for_partitioned_request(
            url,
            now_epoch_secs,
            is_same_site,
            include_http_only,
            None,
        )
    }

    /// Builds the `Cookie:` header value enforcing CHIPS `Partitioned` isolation against `top_frame_site`.
    pub fn header_for_partitioned_request(
        &self,
        url: &Url,
        now_epoch_secs: u64,
        is_same_site: bool,
        include_http_only: bool,
        top_frame_site: Option<&str>,
    ) -> Option<String> {
        let host = url.host.to_lowercase();
        let is_https = url.scheme.eq_ignore_ascii_case("https");
        let mut pairs = Vec::new();
        for c in &self.cookies {
            if let Some(ref pk) = c.partition_key {
                let matches_partition = top_frame_site
                    .map(|s| s.eq_ignore_ascii_case(pk))
                    .unwrap_or(false);
                if !matches_partition {
                    continue;
                }
            }
            if let Some(exp) = c.expires_epoch_secs {
                if exp <= now_epoch_secs {
                    continue;
                }
            }
            if c.secure && !is_https {
                continue;
            }
            if c.http_only && !include_http_only {
                continue;
            }
            match c.same_site {
                SameSite::Strict | SameSite::Lax if !is_same_site => continue,
                _ => {}
            }
            let domain_ok = if c.host_only {
                host == c.domain
            } else {
                host == c.domain || host.ends_with(&format!(".{}", c.domain))
            };
            let path_ok = if c.path == "/" || url.path == c.path {
                true
            } else if url.path.starts_with(&c.path) {
                c.path.ends_with('/') || url.path[c.path.len()..].starts_with('/')
            } else {
                false
            };
            if domain_ok && path_ok {
                pairs.push(format!("{}={}", c.name, c.value));
            }
        }
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// Serializes cookies to a base64-escaped TSV string (`no_std + alloc`).
    pub fn serialize_tsv(&self) -> String {
        let mut out = String::new();
        for c in &self.cookies {
            let ss = match c.same_site {
                SameSite::Strict => 'S',
                SameSite::Lax => 'L',
                SameSite::None => 'N',
            };
            let exp = c
                .expires_epoch_secs
                .map(|e| e.to_string())
                .unwrap_or_default();
            let line = format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                encode_base64(c.name.as_bytes()),
                encode_base64(c.value.as_bytes()),
                encode_base64(c.domain.as_bytes()),
                encode_base64(c.path.as_bytes()),
                if c.secure { '1' } else { '0' },
                if c.http_only { '1' } else { '0' },
                ss,
                if c.host_only { '1' } else { '0' },
                exp
            );
            out.push_str(&line);
        }
        out
    }

    /// Loads cookies from a serialized TSV string (`no_std + alloc`).
    pub fn load_tsv(&mut self, data: &str) {
        self.cookies.clear();
        for line in data.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 6 {
                continue;
            }
            let dec = |s: &str| {
                decode_base64(s)
                    .and_then(|b| String::from_utf8(b).ok())
                    .unwrap_or_default()
            };
            let name = dec(cols[0]);
            if name.is_empty() {
                continue;
            }
            let same_site = match cols.get(6).copied() {
                Some("S") => SameSite::Strict,
                Some("N") => SameSite::None,
                _ => SameSite::Lax,
            };
            let host_only = cols.get(7).copied().map(|v| v == "1").unwrap_or(false);
            let expires_epoch_secs = cols.get(8).and_then(|s| {
                if s.is_empty() {
                    None
                } else {
                    s.parse::<u64>().ok()
                }
            });
            let partition_key = if cols.len() >= 10 && !cols[9].is_empty() {
                Some(dec(cols[9]))
            } else {
                None
            };
            self.cookies.push(Cookie {
                name,
                value: dec(cols[1]),
                domain: dec(cols[2]),
                path: dec(cols[3]),
                secure: cols[4] == "1",
                http_only: cols[5] == "1",
                same_site,
                host_only,
                expires_epoch_secs,
                partition_key,
            });
        }
    }

    #[cfg(feature = "std")]
    pub fn save_to_file(&self, path: &std::path::Path) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tsv = self.serialize_tsv();
        let wal_path = path.with_extension("wal");
        if let Ok(mut wal) = WalLog::open_or_recover_file(&wal_path) {
            wal.put("cookies_tsv", tsv.as_bytes());
            let _ = wal.flush_to_file(&wal_path);
        }
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, tsv.as_bytes()).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    #[cfg(feature = "std")]
    pub fn load_from_file(path: &std::path::Path) -> Self {
        let mut jar = Self::new();
        let wal_path = path.with_extension("wal");
        if let Ok(wal) = WalLog::open_or_recover_file(&wal_path) {
            if let Some(bytes) = wal.get("cookies_tsv") {
                if let Ok(txt) = core::str::from_utf8(bytes) {
                    jar.load_tsv(txt);
                    return jar;
                }
            }
        }
        if let Ok(txt) = std::fs::read_to_string(path) {
            jar.load_tsv(&txt);
        }
        jar
    }
}

/// Cached HTTP/resource payload.
#[derive(Debug, Clone)]
pub struct CachedResource {
    pub url: String,
    pub content_type: String,
    pub body: Vec<u8>,
    pub etag: Option<String>,
}

/// In-memory resource cache for stylesheets, scripts, and media segments.
#[derive(Debug, Clone, Default)]
pub struct ResourceCache {
    pub entries: Vec<CachedResource>,
}

impl ResourceCache {
    pub fn new() -> Self {
        ResourceCache {
            entries: Vec::new(),
        }
    }

    pub fn get(&self, url: &str) -> Option<&CachedResource> {
        self.entries.iter().find(|e| e.url == url)
    }

    pub fn insert(&mut self, resource: CachedResource) {
        if let Some(existing) = self.entries.iter_mut().find(|e| e.url == resource.url) {
            *existing = resource;
        } else {
            if self.entries.len() >= 128 {
                self.entries.remove(0);
            }
            self.entries.push(resource);
        }
    }
}

/// Platform-independent HTTP response structure.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// Pluggable network transport trait (implemented by NovaOS syscalls or `std` HTTP/TLS).
pub trait ResourceFetcher {
    fn fetch(&mut self, url: &str) -> Result<HttpResponse, String>;
}

/// Decodes a standard or URL-safe Base64 string into raw bytes (`no_std + alloc`).
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity((input.len() * 3) / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() || b == b'=' {
            continue;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

/// Encodes raw bytes into a standard Base64 string (`no_std + alloc`).
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Decodes a percent-encoded URL string (`%20`, `+`, etc.).
pub fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parsed `data:[<mediatype>][;base64],<data>` URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataUri {
    pub mime_type: String,
    pub data: Vec<u8>,
}

impl DataUri {
    pub fn parse(uri: &str) -> Option<Self> {
        let rest = uri.trim().strip_prefix("data:")?;
        let (meta, payload) = rest.split_once(',')?;
        let is_base64 = meta.split(';').any(|p| p.eq_ignore_ascii_case("base64"));
        let mime_type = meta
            .split(';')
            .next()
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("base64"))
            .unwrap_or("text/plain")
            .to_lowercase();
        let data = if is_base64 {
            decode_base64(payload)?
        } else {
            percent_decode(payload)
        };
        Some(DataUri { mime_type, data })
    }
}

/// In-memory `blob:` URL store.
#[derive(Debug, Clone, Default)]
pub struct BlobStore {
    pub blobs: Vec<(String, String, Vec<u8>)>, // (url, mime, data)
    pub next_id: u64,
}

impl BlobStore {
    pub fn new() -> Self {
        BlobStore {
            blobs: Vec::new(),
            next_id: 1,
        }
    }

    pub fn create(&mut self, mime: &str, data: Vec<u8>) -> String {
        let url = format!("blob:aero://local/{}", self.next_id);
        self.next_id += 1;
        self.blobs.push((url.clone(), mime.to_owned(), data));
        url
    }

    pub fn get(&self, url: &str) -> Option<(&str, &[u8])> {
        self.blobs
            .iter()
            .find(|(u, _, _)| u == url)
            .map(|(_, m, d)| (m.as_str(), d.as_slice()))
    }
}

// ============================================================================
// Phase 6.1: HSTS Preload + Dynamic Store, DoH Wire Format + Happy Eyeballs v2,
//            Proxy / SOCKS5 / PAC Evaluation
// ============================================================================

/// Static HSTS preload list (high-value domains always upgraded to HTTPS).
pub const HSTS_PRELOAD_DOMAINS: &[&str] = &[
    "google.com",
    "youtube.com",
    "github.com",
    "githubusercontent.com",
    "cloudflare.com",
    "mozilla.org",
    "wikipedia.org",
    "brave.com",
    "duckduckgo.com",
    "proton.me",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HstsEntry {
    pub expires_epoch_secs: u64,
    pub include_subdomains: bool,
}

/// HTTP Strict Transport Security (RFC 6797) preload + dynamic policy store.
#[derive(Debug, Clone, Default)]
pub struct HstsStore {
    entries: BTreeMap<String, HstsEntry>,
}

impl HstsStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses and records a `Strict-Transport-Security` response header.
    pub fn record_header(&mut self, host: &str, header_value: &str, now_epoch_secs: u64) {
        let host_lower = host.trim().to_ascii_lowercase();
        if host_lower.is_empty() {
            return;
        }
        let mut max_age: Option<u64> = None;
        let mut include_subdomains = false;
        for part in header_value.split(';') {
            let trimmed = part.trim();
            if trimmed.eq_ignore_ascii_case("includesubdomains") {
                include_subdomains = true;
            } else if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim().eq_ignore_ascii_case("max-age") {
                    let clean = v.trim().trim_matches('"');
                    if let Ok(secs) = clean.parse::<u64>() {
                        max_age = Some(secs);
                    }
                }
            }
        }
        if let Some(secs) = max_age {
            if secs == 0 {
                self.entries.remove(&host_lower);
            } else {
                self.entries.insert(
                    host_lower,
                    HstsEntry {
                        expires_epoch_secs: now_epoch_secs.saturating_add(secs),
                        include_subdomains,
                    },
                );
            }
        }
    }

    /// Returns true if `host` is covered by HSTS preload or a non-expired dynamic entry.
    pub fn is_hsts_host(&self, host: &str, now_epoch_secs: u64) -> bool {
        let host_lower = host.trim().to_ascii_lowercase();
        if host_lower.is_empty() {
            return false;
        }
        for preload in HSTS_PRELOAD_DOMAINS {
            if host_lower == *preload || host_lower.ends_with(&format!(".{}", preload)) {
                return true;
            }
        }
        if let Some(entry) = self.entries.get(&host_lower) {
            if entry.expires_epoch_secs > now_epoch_secs {
                return true;
            }
        }
        // Check parent domains for includeSubDomains
        let mut rem = host_lower.as_str();
        while let Some(dot) = rem.find('.') {
            rem = &rem[dot + 1..];
            if let Some(entry) = self.entries.get(rem) {
                if entry.include_subdomains && entry.expires_epoch_secs > now_epoch_secs {
                    return true;
                }
            }
        }
        false
    }

    /// Upgrades `http://` URLs to `https://` when covered by HSTS.
    pub fn upgrade_url(&self, url: &str, now_epoch_secs: u64) -> String {
        if let Some(rest) = url.strip_prefix("http://") {
            let host_port = rest.split('/').next().unwrap_or("");
            let host = host_port.split(':').next().unwrap_or("");
            if self.is_hsts_host(host, now_epoch_secs) {
                return format!("https://{}", rest);
            }
        }
        url.to_owned()
    }
}

/// DNS Record Type for DoH wire-format queries (RFC 1035 / RFC 8484).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnsRecordType {
    A = 1,
    Aaaa = 28,
}

/// Builds a standard DNS wire-format query packet (RFC 1035) suitable for DoH (`application/dns-message`).
pub fn build_dns_query_packet(domain: &str, qtype: DnsRecordType, query_id: u16) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&query_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // Standard query, Recursion Desired (RD=1)
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT = 1
    pkt.extend_from_slice(&0u16.to_be_bytes()); // ANCOUNT = 0
    pkt.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT = 0
    pkt.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT = 0

    for label in domain.trim_end_matches('.').split('.') {
        let bytes = label.as_bytes();
        let len = bytes.len().min(63);
        pkt.push(len as u8);
        pkt.extend_from_slice(&bytes[..len]);
    }
    pkt.push(0); // root label
    pkt.extend_from_slice(&(qtype as u16).to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QCLASS = IN (1)
    pkt
}

/// Happy Eyeballs v2 (RFC 8305) address ordering: interleaves IPv6 and IPv4 addresses
/// starting with IPv6 (with `first_address_family_count` preference).
pub fn happy_eyeballs_order(v6: &[String], v4: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(v6.len() + v4.len());
    let max_len = v6.len().max(v4.len());
    for i in 0..max_len {
        if let Some(addr) = v6.get(i) {
            out.push(addr.clone());
        }
        if let Some(addr) = v4.get(i) {
            out.push(addr.clone());
        }
    }
    out
}

/// Proxy configuration supporting Direct, HTTP CONNECT, SOCKS5, and PAC-style host rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyMode {
    Direct,
    Http {
        host: String,
        port: u16,
    },
    Socks5 {
        host: String,
        port: u16,
    },
    PacRules {
        rules: Vec<(String, String)>,
        fallback: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub bypass_hosts: Vec<String>,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::Direct,
            bypass_hosts: Vec::new(),
        }
    }
}

impl ProxyConfig {
    /// Resolves the proxy route string (`"DIRECT"`, `"PROXY host:port"`, `"SOCKS5 host:port"`) for `host`.
    pub fn resolve_for_host(&self, host: &str) -> String {
        let h = host.trim().to_ascii_lowercase();
        if self
            .bypass_hosts
            .iter()
            .any(|b| h == *b || h.ends_with(&format!(".{}", b)))
        {
            return "DIRECT".to_owned();
        }
        match &self.mode {
            ProxyMode::Direct => "DIRECT".to_owned(),
            ProxyMode::Http { host, port } => format!("PROXY {}:{}", host, port),
            ProxyMode::Socks5 { host, port } => format!("SOCKS5 {}:{}", host, port),
            ProxyMode::PacRules { rules, fallback } => {
                for (pattern, target) in rules {
                    if h == *pattern || h.ends_with(pattern.trim_start_matches('*')) {
                        return target.clone();
                    }
                }
                fallback.clone()
            }
        }
    }
}

// ============================================================================
// Phase 6.3: Partitioned RFC 9111 HTTP Cache & Crash-Safe WAL Storage
// ============================================================================

/// Parsed `Cache-Control` directives per RFC 9111.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CacheDirectives {
    pub max_age: Option<u64>,
    pub no_store: bool,
    pub no_cache: bool,
    pub must_revalidate: bool,
    pub immutable: bool,
    pub private: bool,
}

impl CacheDirectives {
    pub fn parse(header: &str) -> Self {
        let mut d = Self::default();
        for part in header.split(',') {
            let p = part.trim();
            if p.eq_ignore_ascii_case("no-store") {
                d.no_store = true;
            } else if p.eq_ignore_ascii_case("no-cache") {
                d.no_cache = true;
            } else if p.eq_ignore_ascii_case("must-revalidate") {
                d.must_revalidate = true;
            } else if p.eq_ignore_ascii_case("immutable") {
                d.immutable = true;
            } else if p.eq_ignore_ascii_case("private") {
                d.private = true;
            } else if let Some((k, v)) = p.split_once('=') {
                if k.trim().eq_ignore_ascii_case("max-age") {
                    if let Ok(secs) = v.trim().trim_matches('"').parse::<u64>() {
                        d.max_age = Some(secs);
                    }
                }
            }
        }
        d
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub etag: Option<String>,
    pub directives: CacheDirectives,
    pub stored_at_secs: u64,
}

impl CachedResponse {
    pub fn is_fresh(&self, now_secs: u64) -> bool {
        if self.directives.no_cache || self.directives.no_store {
            return false;
        }
        if self.directives.immutable {
            return true;
        }
        match self.directives.max_age {
            Some(max_age) => now_secs.saturating_sub(self.stored_at_secs) < max_age,
            None => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheLookup {
    Hit(CachedResponse),
    Revalidate {
        etag: Option<String>,
        stale: CachedResponse,
    },
    Miss,
}

/// RFC 9111 HTTP cache partitioned by `(top_frame_site, url)` to prevent cross-site cache timing leaks.
#[derive(Debug, Clone)]
pub struct PartitionedHttpCache {
    max_entries: usize,
    entries: BTreeMap<(String, String), CachedResponse>,
}

impl Default for PartitionedHttpCache {
    fn default() -> Self {
        Self::new(512)
    }
}

impl PartitionedHttpCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries: max_entries.max(1),
            entries: BTreeMap::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn store(
        &mut self,
        top_frame_site: &str,
        url: &str,
        status: u16,
        body: Vec<u8>,
        cache_control: &str,
        etag: Option<String>,
        now_secs: u64,
    ) {
        let directives = CacheDirectives::parse(cache_control);
        if directives.no_store {
            return;
        }
        if self.entries.len() >= self.max_entries {
            if let Some(first_key) = self.entries.keys().next().cloned() {
                self.entries.remove(&first_key);
            }
        }
        self.entries.insert(
            (top_frame_site.to_ascii_lowercase(), url.to_owned()),
            CachedResponse {
                status,
                body,
                etag,
                directives,
                stored_at_secs: now_secs,
            },
        );
    }

    pub fn lookup(&self, top_frame_site: &str, url: &str, now_secs: u64) -> CacheLookup {
        let key = (top_frame_site.to_ascii_lowercase(), url.to_owned());
        match self.entries.get(&key) {
            None => CacheLookup::Miss,
            Some(resp) => {
                if resp.is_fresh(now_secs) {
                    CacheLookup::Hit(resp.clone())
                } else {
                    CacheLookup::Revalidate {
                        etag: resp.etag.clone(),
                        stale: resp.clone(),
                    }
                }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// FNV-1a 64-bit checksum for WAL integrity verification.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Crash-safe Write-Ahead Log (WAL) with per-record FNV-1a checksums and atomic recovery.
#[derive(Debug, Clone, Default)]
pub struct WalLog {
    kv: BTreeMap<String, Vec<u8>>,
    raw_log: Vec<u8>,
}

impl WalLog {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a `PUT` record `[op=1][klen:u32][vlen:u32][key][val][fnv1a:u64]` to the WAL.
    pub fn put(&mut self, key: &str, value: &[u8]) {
        self.append_record(1, key.as_bytes(), value);
        self.kv.insert(key.to_owned(), value.to_vec());
    }

    /// Appends a `DELETE` record `[op=2][klen:u32][0:u32][key][fnv1a:u64]` to the WAL.
    pub fn delete(&mut self, key: &str) {
        self.append_record(2, key.as_bytes(), &[]);
        self.kv.remove(key);
    }

    fn append_record(&mut self, op: u8, key: &[u8], val: &[u8]) {
        let start = self.raw_log.len();
        self.raw_log.push(op);
        self.raw_log
            .extend_from_slice(&(key.len() as u32).to_le_bytes());
        self.raw_log
            .extend_from_slice(&(val.len() as u32).to_le_bytes());
        self.raw_log.extend_from_slice(key);
        self.raw_log.extend_from_slice(val);
        let csum = fnv1a_64(&self.raw_log[start..]);
        self.raw_log.extend_from_slice(&csum.to_le_bytes());
    }

    pub fn get(&self, key: &str) -> Option<&[u8]> {
        self.kv.get(key).map(|v| v.as_slice())
    }

    pub fn raw_bytes(&self) -> &[u8] {
        &self.raw_log
    }

    /// Recovers state from a potentially torn/corrupted WAL buffer, stopping cleanly at
    /// the first truncated or checksum-mismatched record.
    pub fn recover_from_bytes(bytes: &[u8]) -> Self {
        let mut wal = Self::new();
        let mut pos = 0usize;
        while pos + 9 <= bytes.len() {
            let op = bytes[pos];
            let klen = u32::from_le_bytes([
                bytes[pos + 1],
                bytes[pos + 2],
                bytes[pos + 3],
                bytes[pos + 4],
            ]) as usize;
            let vlen = u32::from_le_bytes([
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
                bytes[pos + 8],
            ]) as usize;
            let payload_end = match pos
                .checked_add(9)
                .and_then(|p| p.checked_add(klen))
                .and_then(|p| p.checked_add(vlen))
            {
                Some(e) => e,
                None => break,
            };
            let record_end = match payload_end.checked_add(8) {
                Some(e) if e <= bytes.len() => e,
                _ => break,
            };
            let expected_csum = u64::from_le_bytes([
                bytes[payload_end],
                bytes[payload_end + 1],
                bytes[payload_end + 2],
                bytes[payload_end + 3],
                bytes[payload_end + 4],
                bytes[payload_end + 5],
                bytes[payload_end + 6],
                bytes[payload_end + 7],
            ]);
            if fnv1a_64(&bytes[pos..payload_end]) != expected_csum {
                break;
            }
            let key_bytes = &bytes[pos + 9..pos + 9 + klen];
            let val_bytes = &bytes[pos + 9 + klen..payload_end];
            if let Ok(key) = core::str::from_utf8(key_bytes) {
                if op == 1 {
                    wal.kv.insert(key.to_owned(), val_bytes.to_vec());
                } else if op == 2 {
                    wal.kv.remove(key);
                }
            }
            wal.raw_log.extend_from_slice(&bytes[pos..record_end]);
            pos = record_end;
        }
        wal
    }

    pub fn keys(&self) -> Vec<String> {
        self.kv.keys().cloned().collect()
    }

    /// Compacts the WAL in-memory to contain only live keys.
    pub fn compact(&mut self) {
        let live = self.kv.clone();
        self.raw_log.clear();
        for (k, v) in &live {
            self.append_record(1, k.as_bytes(), v);
        }
    }

    #[cfg(feature = "std")]
    pub fn open_or_recover_file(path: &std::path::Path) -> std::io::Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Ok(Self::recover_from_bytes(&bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::new()),
            Err(e) => Err(e),
        }
    }

    #[cfg(feature = "std")]
    pub fn flush_to_file(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("wal.tmp");
        std::fs::write(&tmp, &self.raw_log)?;
        std::fs::rename(&tmp, path)
    }
}

/// Parses an RFC 1035 DNS wire response packet into `(ipv6_addrs, ipv4_addrs)`.
pub fn parse_dns_response_ips(pkt: &[u8]) -> (Vec<String>, Vec<String>) {
    let mut v6 = Vec::new();
    let mut v4 = Vec::new();
    if pkt.len() < 12 {
        return (v6, v4);
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let mut pos = 12usize;

    fn skip_name(pkt: &[u8], mut p: usize) -> Option<usize> {
        let mut steps = 0usize;
        while p < pkt.len() && steps < 128 {
            let len = pkt[p];
            if len == 0 {
                return Some(p + 1);
            }
            if (len & 0xC0) == 0xC0 {
                return (p + 2 <= pkt.len()).then_some(p + 2);
            }
            p = p.checked_add(1 + len as usize)?;
            steps += 1;
        }
        None
    }

    for _ in 0..qdcount {
        pos = match skip_name(pkt, pos) {
            Some(next) if next + 4 <= pkt.len() => next + 4,
            _ => return (v6, v4),
        };
    }

    for _ in 0..ancount {
        pos = match skip_name(pkt, pos) {
            Some(next) if next + 10 <= pkt.len() => next,
            _ => break,
        };
        let rtype = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let rdlen = u16::from_be_bytes([pkt[pos + 8], pkt[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > pkt.len() {
            break;
        }
        let rdata = &pkt[pos..pos + rdlen];
        if rtype == 1 && rdlen == 4 {
            v4.push(format!(
                "{}.{}.{}.{}",
                rdata[0], rdata[1], rdata[2], rdata[3]
            ));
        } else if rtype == 28 && rdlen == 16 {
            let mut segs = Vec::with_capacity(8);
            for i in 0..8 {
                let word = u16::from_be_bytes([rdata[i * 2], rdata[i * 2 + 1]]);
                segs.push(format!("{:x}", word));
            }
            v6.push(segs.join(":"));
        }
        pos += rdlen;
    }

    (v6, v4)
}

/// Signed Certificate Timestamp (RFC 6962) entry for Certificate Transparency verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SctEntry {
    pub log_id: [u8; 32],
    pub timestamp_ms: u64,
    pub signature_present: bool,
}

/// Certificate Transparency policy requiring >= `min_scts` distinct trusted CT logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtPolicy {
    pub min_distinct_logs: usize,
}

impl Default for CtPolicy {
    fn default() -> Self {
        Self {
            min_distinct_logs: 2,
        }
    }
}

impl CtPolicy {
    pub fn verify_scts(&self, scts: &[SctEntry], now_ms: u64) -> bool {
        let mut distinct_logs: Vec<[u8; 32]> = Vec::new();
        for sct in scts {
            if !sct.signature_present || sct.timestamp_ms > now_ms.saturating_add(300_000) {
                continue;
            }
            if !distinct_logs.contains(&sct.log_id) {
                distinct_logs.push(sct.log_id);
            }
        }
        distinct_logs.len() >= self.min_distinct_logs
    }
}

impl ProxyConfig {
    /// Reads system proxy configuration from `HTTPS_PROXY`/`HTTP_PROXY`/`ALL_PROXY`/`NO_PROXY`.
    #[cfg(feature = "std")]
    pub fn from_env() -> Self {
        let raw = std::env::var("HTTPS_PROXY")
            .or_else(|_| std::env::var("https_proxy"))
            .or_else(|_| std::env::var("HTTP_PROXY"))
            .or_else(|_| std::env::var("http_proxy"))
            .or_else(|_| std::env::var("ALL_PROXY"))
            .unwrap_or_default();
        let bypass_hosts = std::env::var("NO_PROXY")
            .or_else(|_| std::env::var("no_proxy"))
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();

        let trimmed = raw.trim();
        let mode = if let Some(rest) = trimmed.strip_prefix("socks5://") {
            let (h, p) = rest.split_once(':').unwrap_or((rest, "1080"));
            ProxyMode::Socks5 {
                host: h.to_owned(),
                port: p.trim_end_matches('/').parse().unwrap_or(1080),
            }
        } else if let Some(rest) = trimmed
            .strip_prefix("http://")
            .or_else(|| trimmed.strip_prefix("https://"))
        {
            let (h, p) = rest.split_once(':').unwrap_or((rest, "8080"));
            ProxyMode::Http {
                host: h.to_owned(),
                port: p.trim_end_matches('/').parse().unwrap_or(8080),
            }
        } else {
            ProxyMode::Direct
        };

        Self { mode, bypass_hosts }
    }
}

impl PartitionedHttpCache {
    /// Serializes cache entries into a binary blob for disk persistence.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(self.entries.len() as u32).to_le_bytes());
        for ((site, url), resp) in &self.entries {
            let sb = site.as_bytes();
            let ub = url.as_bytes();
            let eb = resp.etag.as_deref().unwrap_or("").as_bytes();
            out.extend_from_slice(&(sb.len() as u32).to_le_bytes());
            out.extend_from_slice(sb);
            out.extend_from_slice(&(ub.len() as u32).to_le_bytes());
            out.extend_from_slice(ub);
            out.extend_from_slice(&resp.status.to_le_bytes());
            out.extend_from_slice(&resp.stored_at_secs.to_le_bytes());
            out.extend_from_slice(&resp.directives.max_age.unwrap_or(0).to_le_bytes());
            let flags = (resp.directives.max_age.is_some() as u8)
                | ((resp.directives.no_cache as u8) << 1)
                | ((resp.directives.immutable as u8) << 2)
                | ((resp.directives.must_revalidate as u8) << 3);
            out.push(flags);
            out.extend_from_slice(&(eb.len() as u32).to_le_bytes());
            out.extend_from_slice(eb);
            out.extend_from_slice(&(resp.body.len() as u32).to_le_bytes());
            out.extend_from_slice(&resp.body);
        }
        out
    }

    pub fn from_bytes(bytes: &[u8], max_entries: usize) -> Self {
        let mut cache = Self::new(max_entries);
        if bytes.len() < 4 {
            return cache;
        }
        let count = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let mut pos = 4usize;
        let read_u32 = |b: &[u8], p: &mut usize| -> Option<u32> {
            if *p + 4 > b.len() {
                return None;
            }
            let v = u32::from_le_bytes([b[*p], b[*p + 1], b[*p + 2], b[*p + 3]]);
            *p += 4;
            Some(v)
        };
        for _ in 0..count {
            let slen = match read_u32(bytes, &mut pos) {
                Some(n) => n as usize,
                None => break,
            };
            if pos + slen > bytes.len() {
                break;
            }
            let site = match core::str::from_utf8(&bytes[pos..pos + slen]) {
                Ok(s) => s.to_owned(),
                Err(_) => break,
            };
            pos += slen;

            let ulen = match read_u32(bytes, &mut pos) {
                Some(n) => n as usize,
                None => break,
            };
            if pos + ulen + 19 > bytes.len() {
                break;
            }
            let url = match core::str::from_utf8(&bytes[pos..pos + ulen]) {
                Ok(s) => s.to_owned(),
                Err(_) => break,
            };
            pos += ulen;

            let status = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            let stored_at_secs = u64::from_le_bytes(bytes[pos + 2..pos + 10].try_into().unwrap());
            let max_age_val = u64::from_le_bytes(bytes[pos + 10..pos + 18].try_into().unwrap());
            let flags = bytes[pos + 18];
            pos += 19;

            let elen = match read_u32(bytes, &mut pos) {
                Some(n) => n as usize,
                None => break,
            };
            if pos + elen > bytes.len() {
                break;
            }
            let etag = if elen == 0 {
                None
            } else {
                core::str::from_utf8(&bytes[pos..pos + elen])
                    .ok()
                    .map(|s| s.to_owned())
            };
            pos += elen;

            let blen = match read_u32(bytes, &mut pos) {
                Some(n) => n as usize,
                None => break,
            };
            if pos + blen > bytes.len() {
                break;
            }
            let body = bytes[pos..pos + blen].to_vec();
            pos += blen;

            cache.entries.insert(
                (site, url),
                CachedResponse {
                    status,
                    body,
                    etag,
                    directives: CacheDirectives {
                        max_age: if (flags & 1) != 0 {
                            Some(max_age_val)
                        } else {
                            None
                        },
                        no_store: false,
                        no_cache: (flags & 2) != 0,
                        immutable: (flags & 4) != 0,
                        must_revalidate: (flags & 8) != 0,
                        private: false,
                    },
                    stored_at_secs,
                },
            );
        }
        cache
    }

    #[cfg(feature = "std")]
    pub fn save_to_file(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("cache.tmp");
        std::fs::write(&tmp, self.to_bytes())?;
        std::fs::rename(&tmp, path)
    }

    #[cfg(feature = "std")]
    pub fn load_from_file(path: &std::path::Path, max_entries: usize) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => Self::from_bytes(&bytes, max_entries),
            Err(_) => Self::new(max_entries),
        }
    }
}
