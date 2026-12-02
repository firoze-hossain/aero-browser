//! # Aero Enterprise Security & Isolation Engine
//!
//! Pure-Rust, `no_std + alloc` security enforcement implementing:
//! - Same-Origin Policy (`Origin` tuple comparison)
//! - Content Security Policy (`Content-Security-Policy` directive parser & evaluator)
//! - Mixed-Content Blocking (blocks active `http://` subresources on `https://` pages)
//! - CORS (`Access-Control-Allow-Origin`) validation
//! - Site Permission Policy (camera, microphone, geolocation, autoplay, storage)

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

use crate::net::Url;

/// Web Origin tuple `(scheme, host, port)` per RFC 6454.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    pub scheme: String,
    pub host: String,
    pub port: u16,
}

impl Origin {
    pub fn from_url(url: &Url) -> Self {
        Origin {
            scheme: url.scheme.to_lowercase(),
            host: url.host.to_lowercase(),
            port: url.port,
        }
    }

    pub fn is_same_origin(&self, other: &Origin) -> bool {
        self.scheme == other.scheme && self.host == other.host && self.port == other.port
    }

    pub fn is_secure(&self) -> bool {
        self.scheme == "https" || self.host == "localhost" || self.host == "127.0.0.1"
    }
}

/// Resource category for CSP and Mixed-Content checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Script,
    Style,
    Image,
    Media,
    Connect,
    Font,
    Frame,
}

/// Parsed Content-Security-Policy (CSP) directives.
#[derive(Debug, Clone, Default)]
pub struct ContentSecurityPolicy {
    pub default_src: Vec<String>,
    pub script_src: Vec<String>,
    pub style_src: Vec<String>,
    pub img_src: Vec<String>,
    pub media_src: Vec<String>,
    pub connect_src: Vec<String>,
    pub upgrade_insecure_requests: bool,
}

impl ContentSecurityPolicy {
    /// Parses a `Content-Security-Policy` HTTP header value.
    pub fn parse(header: &str) -> Self {
        let mut csp = ContentSecurityPolicy::default();
        for directive in header.split(';') {
            let parts: Vec<&str> = directive.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            let name = parts[0].to_lowercase();
            let sources: Vec<String> = parts[1..].iter().map(|s| s.to_lowercase()).collect();
            match name.as_str() {
                "default-src" => csp.default_src = sources,
                "script-src" => csp.script_src = sources,
                "style-src" => csp.style_src = sources,
                "img-src" => csp.img_src = sources,
                "media-src" => csp.media_src = sources,
                "connect-src" => csp.connect_src = sources,
                "upgrade-insecure-requests" => csp.upgrade_insecure_requests = true,
                _ => {}
            }
        }
        csp
    }

    /// Evaluates whether `target_url` is permitted under this CSP for `kind`.
    pub fn allows(&self, kind: ResourceKind, target_url: &Url, page_origin: &Origin) -> bool {
        let list = match kind {
            ResourceKind::Script if !self.script_src.is_empty() => &self.script_src,
            ResourceKind::Style if !self.style_src.is_empty() => &self.style_src,
            ResourceKind::Image if !self.img_src.is_empty() => &self.img_src,
            ResourceKind::Media if !self.media_src.is_empty() => &self.media_src,
            ResourceKind::Connect if !self.connect_src.is_empty() => &self.connect_src,
            _ => &self.default_src,
        };
        if list.is_empty() {
            return true;
        }
        for src in list {
            match src.as_str() {
                "'none'" => return false,
                "*" => return true,
                "'self'" => {
                    if Origin::from_url(target_url).is_same_origin(page_origin) {
                        return true;
                    }
                }
                "data:" => {
                    if target_url.scheme == "data" {
                        return true;
                    }
                }
                "https:" => {
                    if target_url.scheme == "https" {
                        return true;
                    }
                }
                pattern => {
                    let clean = pattern
                        .trim_start_matches("https://")
                        .trim_start_matches("http://");
                    if let Some(suffix) = clean.strip_prefix("*.") {
                        if target_url.host == suffix
                            || target_url.host.ends_with(&format!(".{}", suffix))
                        {
                            return true;
                        }
                    } else if target_url.host == clean {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// Checks Mixed-Content policy: blocks active `http://` subresources on `https://` pages.
pub fn allows_mixed_content(page_origin: &Origin, resource_url: &Url, kind: ResourceKind) -> bool {
    if page_origin.scheme != "https" {
        return true;
    }
    if matches!(
        resource_url.scheme.as_str(),
        "https" | "data" | "blob" | "about"
    ) {
        return true;
    }
    // Block active content (scripts, styles, frames, XHR/fetch) over insecure HTTP
    !matches!(
        kind,
        ResourceKind::Script | ResourceKind::Style | ResourceKind::Frame | ResourceKind::Connect
    )
}

/// Validates a CORS `Access-Control-Allow-Origin` header against `page_origin`.
pub fn check_cors(
    allow_origin_header: Option<&str>,
    page_origin: &Origin,
    target_origin: &Origin,
) -> bool {
    if page_origin.is_same_origin(target_origin) {
        return true;
    }
    match allow_origin_header {
        Some("*") => true,
        Some(val) => {
            if let Some(u) = Url::parse(val) {
                Origin::from_url(&u).is_same_origin(page_origin)
            } else {
                false
            }
        }
        None => false,
    }
}

/// Per-site browser capability permissions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionPolicy {
    pub allow_scripts: bool,
    pub allow_storage: bool,
    pub allow_autoplay: bool,
    pub allow_camera: bool,
    pub allow_microphone: bool,
    pub allow_geolocation: bool,
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        PermissionPolicy {
            allow_scripts: true,
            allow_storage: true,
            allow_autoplay: false,
            allow_camera: false,
            allow_microphone: false,
            allow_geolocation: false,
        }
    }
}
