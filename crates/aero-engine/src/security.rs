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
use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};
#[cfg(feature = "std")]
use std::collections::BTreeMap;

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
    pub script_src_elem: Vec<String>,
    pub script_src_attr: Vec<String>,
    pub style_src: Vec<String>,
    pub style_src_elem: Vec<String>,
    pub style_src_attr: Vec<String>,
    pub img_src: Vec<String>,
    pub media_src: Vec<String>,
    pub connect_src: Vec<String>,
    pub object_src: Vec<String>,
    pub base_uri: Vec<String>,
    pub frame_src: Vec<String>,
    pub child_src: Vec<String>,
    pub worker_src: Vec<String>,
    pub frame_ancestors: Vec<String>,
    pub form_action: Vec<String>,
    pub upgrade_insecure_requests: bool,
    pub require_trusted_types_for_script: bool,
    pub trusted_types_policies: Vec<String>,
}

impl ContentSecurityPolicy {
    /// Parses a `Content-Security-Policy` HTTP header value (CSP Level 3).
    pub fn parse(header: &str) -> Self {
        let mut csp = ContentSecurityPolicy::default();
        for directive in header.split(';') {
            let parts: Vec<&str> = directive.split_whitespace().collect();
            if parts.is_empty() {
                continue;
            }
            let name = parts[0].to_lowercase();
            let sources: Vec<String> = parts[1..]
                .iter()
                .map(|s| {
                    let lower = s.to_lowercase();
                    if lower.starts_with("'nonce-") || lower.starts_with("'sha256-") {
                        String::from(*s)
                    } else {
                        lower
                    }
                })
                .collect();
            match name.as_str() {
                "default-src" => csp.default_src = sources,
                "script-src" => csp.script_src = sources,
                "script-src-elem" => csp.script_src_elem = sources,
                "script-src-attr" => csp.script_src_attr = sources,
                "style-src" => csp.style_src = sources,
                "style-src-elem" => csp.style_src_elem = sources,
                "style-src-attr" => csp.style_src_attr = sources,
                "img-src" => csp.img_src = sources,
                "media-src" => csp.media_src = sources,
                "connect-src" => csp.connect_src = sources,
                "object-src" => csp.object_src = sources,
                "base-uri" => csp.base_uri = sources,
                "frame-src" => csp.frame_src = sources,
                "child-src" => csp.child_src = sources,
                "worker-src" => csp.worker_src = sources,
                "frame-ancestors" => csp.frame_ancestors = sources,
                "form-action" => csp.form_action = sources,
                "upgrade-insecure-requests" => csp.upgrade_insecure_requests = true,
                "require-trusted-types-for" => {
                    if sources.iter().any(|s| s == "'script'") {
                        csp.require_trusted_types_for_script = true;
                    }
                }
                "trusted-types" => csp.trusted_types_policies = sources,
                _ => {}
            }
        }
        csp
    }

    fn eval_inline_script_list(
        list: &[String],
        nonce: Option<&str>,
        inline_body: Option<&[u8]>,
        is_parser_inserted: bool,
        is_attr_handler: bool,
    ) -> bool {
        if list.is_empty() {
            return true;
        }
        if list.iter().any(|s| s == "'none'") {
            return false;
        }
        if !is_attr_handler {
            if let Some(n) = nonce {
                let expected = format!("'nonce-{}'", n);
                if list.iter().any(|s| s == &expected) {
                    return true;
                }
            }
        }
        if let Some(body) = inline_body {
            let allow_hash = !is_attr_handler || list.iter().any(|s| s == "'unsafe-hashes'");
            if allow_hash {
                let b64 = base64_encode(&sha256_digest(body));
                let expected = format!("'sha256-{}'", b64);
                if list.iter().any(|s| s == &expected) {
                    return true;
                }
            }
        }
        let has_strict_dynamic = list.iter().any(|s| s == "'strict-dynamic'");
        if has_strict_dynamic && !is_parser_inserted && !is_attr_handler {
            return true;
        }
        if !has_strict_dynamic && list.iter().any(|s| s == "'unsafe-inline'") {
            // If nonces or hashes are present, 'unsafe-inline' is ignored per CSP Level 3
            let has_nonce_or_hash = list
                .iter()
                .any(|s| s.starts_with("'nonce-") || s.starts_with("'sha256-"));
            return !has_nonce_or_hash;
        }
        false
    }

    /// Evaluates CSP Level 3 `'nonce-...'`, `'sha256-...'`, `'strict-dynamic'`, and `'unsafe-inline'` for scripts.
    pub fn allows_inline_or_nonce_script(
        &self,
        nonce: Option<&str>,
        inline_body: Option<&[u8]>,
        is_parser_inserted: bool,
    ) -> bool {
        let list = if !self.script_src_elem.is_empty() {
            &self.script_src_elem
        } else if !self.script_src.is_empty() {
            &self.script_src
        } else {
            &self.default_src
        };
        Self::eval_inline_script_list(list, nonce, inline_body, is_parser_inserted, false)
    }

    /// Evaluates CSP Level 3 `'unsafe-hashes'` + `'sha256-...'` / `'unsafe-inline'` for inline event handlers.
    pub fn allows_event_handler(&self, body: &[u8]) -> bool {
        let list = if !self.script_src_attr.is_empty() {
            &self.script_src_attr
        } else if !self.script_src.is_empty() {
            &self.script_src
        } else {
            &self.default_src
        };
        Self::eval_inline_script_list(list, None, Some(body), true, true)
    }

    /// Returns true if a Trusted Types policy name is allowed by this CSP.
    pub fn is_trusted_type_policy_allowed(&self, policy_name: &str) -> bool {
        if !self.require_trusted_types_for_script && self.trusted_types_policies.is_empty() {
            return true;
        }
        if self.trusted_types_policies.is_empty() {
            return false;
        }
        let lower = policy_name.to_lowercase();
        if self.trusted_types_policies.iter().any(|p| p == "'none'") {
            return false;
        }
        self.trusted_types_policies
            .iter()
            .any(|p| p == "*" || *p == lower)
    }

    /// Evaluates whether `target_url` is permitted under this CSP for `kind`.
    pub fn allows(&self, kind: ResourceKind, target_url: &Url, page_origin: &Origin) -> bool {
        let list = match kind {
            ResourceKind::Script if !self.script_src_elem.is_empty() => &self.script_src_elem,
            ResourceKind::Script if !self.script_src.is_empty() => &self.script_src,
            ResourceKind::Style if !self.style_src.is_empty() => &self.style_src,
            ResourceKind::Image if !self.img_src.is_empty() => &self.img_src,
            ResourceKind::Media if !self.media_src.is_empty() => &self.media_src,
            ResourceKind::Connect if !self.connect_src.is_empty() => &self.connect_src,
            ResourceKind::Frame if !self.frame_src.is_empty() => &self.frame_src,
            ResourceKind::Frame if !self.child_src.is_empty() => &self.child_src,
            _ => &self.default_src,
        };
        if list.is_empty() {
            return true;
        }
        for src in list {
            match src.as_str() {
                "'none'" => return false,
                "*" => {
                    if !matches!(target_url.scheme.as_str(), "blob" | "data" | "filesystem") {
                        return true;
                    }
                }
                "'self'" => {
                    let t_orig = Origin::from_url(target_url);
                    if t_orig.is_same_origin(page_origin) {
                        return true;
                    }
                    // CSP Level 3: 'self' allows ws/wss to same host+port as http/https, and https/wss upgrade
                    let scheme_ok = matches!(
                        (page_origin.scheme.as_str(), t_orig.scheme.as_str()),
                        ("http", "https" | "ws" | "wss") | ("https", "wss")
                    );
                    if scheme_ok
                        && t_orig.host == page_origin.host
                        && t_orig.port == page_origin.port
                    {
                        return true;
                    }
                }
                "data:" => {
                    if target_url.scheme == "data" {
                        return true;
                    }
                }
                "blob:" => {
                    if target_url.scheme == "blob" {
                        return true;
                    }
                }
                "https:" => {
                    if target_url.scheme == "https" {
                        return true;
                    }
                }
                pattern => {
                    let (pat_scheme, rest) = if let Some((s, r)) = pattern.split_once("://") {
                        (Some(s), r)
                    } else {
                        (None, pattern)
                    };
                    if let Some(ps) = pat_scheme {
                        let scheme_match = ps == target_url.scheme
                            || (ps == "http" && target_url.scheme == "https")
                            || (ps == "ws" && target_url.scheme == "wss");
                        if !scheme_match {
                            continue;
                        }
                    }
                    let host_port = rest.split('/').next().unwrap_or(rest);
                    let (pat_host, pat_port) = if let Some((h, p)) = host_port.rsplit_once(':') {
                        if let Ok(port_num) = p.parse::<u16>() {
                            (h, Some(port_num))
                        } else {
                            (host_port, None)
                        }
                    } else {
                        (host_port, None)
                    };
                    if let Some(pp) = pat_port {
                        let t_eff_port = if target_url.port != 0 {
                            target_url.port
                        } else {
                            match target_url.scheme.as_str() {
                                "http" | "ws" => 80,
                                "https" | "wss" => 443,
                                _ => 0,
                            }
                        };
                        if t_eff_port != pp {
                            continue;
                        }
                    }
                    if let Some(suffix) = pat_host.strip_prefix("*.") {
                        if target_url.host == suffix
                            || target_url.host.ends_with(&format!(".{}", suffix))
                        {
                            return true;
                        }
                    } else if target_url.host == pat_host {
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

// ============================================================================
// Phase 6.2: CORS Preflight Cache, SRI (SHA-256), COOP/COEP/CORP,
//            Sec-Fetch-* Headers, Referrer-Policy
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorsPreflightEntry {
    pub allowed_methods: Vec<String>,
    pub allowed_headers: Vec<String>,
    pub allow_credentials: bool,
    pub expires_epoch_secs: u64,
}

/// Fetch-spec CORS preflight (`OPTIONS`) cache keyed by `(origin, method, url)`.
#[derive(Debug, Clone, Default)]
pub struct CorsPreflightCache {
    entries: BTreeMap<(String, String, String), CorsPreflightEntry>,
}

impl CorsPreflightCache {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        origin: &str,
        url: &str,
        methods_hdr: &str,
        headers_hdr: &str,
        allow_credentials: bool,
        max_age_secs: u64,
        now_secs: u64,
    ) {
        if max_age_secs == 0 {
            return;
        }
        let methods: Vec<String> = methods_hdr
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        let headers: Vec<String> = headers_hdr
            .split(',')
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        let expires = now_secs.saturating_add(max_age_secs.min(86400));
        for m in &methods {
            self.entries.insert(
                (origin.to_ascii_lowercase(), m.clone(), String::from(url)),
                CorsPreflightEntry {
                    allowed_methods: methods.clone(),
                    allowed_headers: headers.clone(),
                    allow_credentials,
                    expires_epoch_secs: expires,
                },
            );
        }
    }

    pub fn is_cached(
        &self,
        origin: &str,
        method: &str,
        url: &str,
        req_headers: &[&str],
        with_credentials: bool,
        now_secs: u64,
    ) -> bool {
        let key = (
            origin.to_ascii_lowercase(),
            method.trim().to_ascii_uppercase(),
            String::from(url),
        );
        let Some(entry) = self.entries.get(&key) else {
            return false;
        };
        if entry.expires_epoch_secs <= now_secs {
            return false;
        }
        if with_credentials && !entry.allow_credentials {
            return false;
        }
        req_headers.iter().all(|h| {
            let hl = h.trim().to_ascii_lowercase();
            entry
                .allowed_headers
                .iter()
                .any(|ah| ah == "*" || *ah == hl)
        })
    }
}

/// Computes SHA-256 digest (`[u8; 32]`) in `no_std + alloc`.
pub fn sha256_digest(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn base64_encode(input: &[u8]) -> String {
    const CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(CHARS[((n >> 18) & 63) as usize] as char);
        out.push(CHARS[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            CHARS[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            CHARS[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// Verifies W3C Subresource Integrity (`integrity="sha256-..."`) against `payload`.
pub fn verify_sri(integrity: &str, payload: &[u8]) -> bool {
    let trimmed = integrity.trim();
    if trimmed.is_empty() {
        return true;
    }
    let digest = sha256_digest(payload);
    let actual_b64 = base64_encode(&digest);
    let mut saw_supported = false;
    for token in trimmed.split_whitespace() {
        if let Some(expected_b64) = token.strip_prefix("sha256-") {
            saw_supported = true;
            if expected_b64 == actual_b64 {
                return true;
            }
        }
    }
    !saw_supported && false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrossOriginOpenerPolicy {
    #[default]
    UnsafeNone,
    SameOriginAllowPopups,
    SameOrigin,
}

impl CrossOriginOpenerPolicy {
    pub fn parse(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "same-origin" => Self::SameOrigin,
            "same-origin-allow-popups" => Self::SameOriginAllowPopups,
            _ => Self::UnsafeNone,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrossOriginEmbedderPolicy {
    #[default]
    UnsafeNone,
    RequireCorp,
    Credentialless,
}

impl CrossOriginEmbedderPolicy {
    pub fn parse(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "require-corp" => Self::RequireCorp,
            "credentialless" => Self::Credentialless,
            _ => Self::UnsafeNone,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CrossOriginResourcePolicy {
    SameOrigin,
    SameSite,
    #[default]
    CrossOrigin,
}

impl CrossOriginResourcePolicy {
    pub fn parse(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "same-origin" => Self::SameOrigin,
            "same-site" => Self::SameSite,
            _ => Self::CrossOrigin,
        }
    }
}

/// Returns true if the document is `crossOriginIsolated` (COOP=same-origin + COEP=require-corp|credentialless).
pub fn is_cross_origin_isolated(
    coop: CrossOriginOpenerPolicy,
    coep: CrossOriginEmbedderPolicy,
) -> bool {
    coop == CrossOriginOpenerPolicy::SameOrigin
        && matches!(
            coep,
            CrossOriginEmbedderPolicy::RequireCorp | CrossOriginEmbedderPolicy::Credentialless
        )
}

/// Evaluates `Cross-Origin-Resource-Policy` for a subresource loaded by `embedder_origin`.
pub fn allows_corp(
    corp: CrossOriginResourcePolicy,
    coep: CrossOriginEmbedderPolicy,
    resource_origin: &Origin,
    embedder_origin: &Origin,
    has_corp_header: bool,
) -> bool {
    if coep == CrossOriginEmbedderPolicy::RequireCorp
        && !resource_origin.is_same_origin(embedder_origin)
        && !has_corp_header
    {
        return false;
    }
    match corp {
        CrossOriginResourcePolicy::CrossOrigin => true,
        CrossOriginResourcePolicy::SameOrigin => resource_origin.is_same_origin(embedder_origin),
        CrossOriginResourcePolicy::SameSite => {
            resource_origin.scheme == embedder_origin.scheme
                && (resource_origin.host == embedder_origin.host
                    || resource_origin
                        .host
                        .ends_with(&format!(".{}", embedder_origin.host))
                    || embedder_origin
                        .host
                        .ends_with(&format!(".{}", resource_origin.host)))
        }
    }
}

/// Generates W3C Fetch Metadata (`Sec-Fetch-*`) headers for an outgoing request.
pub fn sec_fetch_headers(
    dest: &str,
    mode: &str,
    request_origin: &Origin,
    initiator_origin: Option<&Origin>,
    user_activated: bool,
) -> Vec<(&'static str, String)> {
    let site = match initiator_origin {
        None => "none",
        Some(init) if init.is_same_origin(request_origin) => "same-origin",
        Some(init)
            if init.scheme == request_origin.scheme
                && (init.host == request_origin.host
                    || init.host.ends_with(&format!(".{}", request_origin.host))
                    || request_origin.host.ends_with(&format!(".{}", init.host))) =>
        {
            "same-site"
        }
        Some(_) => "cross-site",
    };
    let mut headers = vec![
        ("Sec-Fetch-Dest", String::from(dest)),
        ("Sec-Fetch-Mode", String::from(mode)),
        ("Sec-Fetch-Site", String::from(site)),
    ];
    if user_activated {
        headers.push(("Sec-Fetch-User", String::from("?1")));
    }
    headers
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReferrerPolicy {
    NoReferrer,
    Origin,
    SameOrigin,
    #[default]
    StrictOriginWhenCrossOrigin,
    UnsafeUrl,
}

impl ReferrerPolicy {
    pub fn parse(val: &str) -> Self {
        match val.trim().to_ascii_lowercase().as_str() {
            "no-referrer" => Self::NoReferrer,
            "origin" => Self::Origin,
            "same-origin" => Self::SameOrigin,
            "unsafe-url" => Self::UnsafeUrl,
            _ => Self::StrictOriginWhenCrossOrigin,
        }
    }
}

/// Computes the `Referer` header value per W3C Referrer Policy.
pub fn compute_referrer(policy: ReferrerPolicy, source: &Url, target: &Url) -> Option<String> {
    let src_origin = Origin::from_url(source);
    let dst_origin = Origin::from_url(target);
    let same_origin = src_origin.is_same_origin(&dst_origin);
    let downgrade = source.scheme == "https" && target.scheme == "http";
    let origin_str = format!("{}://{}/", source.scheme, source.host);
    match policy {
        ReferrerPolicy::NoReferrer => None,
        ReferrerPolicy::Origin => Some(origin_str),
        ReferrerPolicy::SameOrigin => {
            if same_origin {
                Some(source.raw.clone())
            } else {
                None
            }
        }
        ReferrerPolicy::StrictOriginWhenCrossOrigin => {
            if same_origin {
                Some(source.raw.clone())
            } else if downgrade {
                None
            } else {
                Some(origin_str)
            }
        }
        ReferrerPolicy::UnsafeUrl => Some(source.raw.clone()),
    }
}
