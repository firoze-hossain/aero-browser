//! # Aero Privacy & Security Shields Engine
//!
//! Inspired by Brave Shields: Built-in pure-Rust ad and tracker blocking,
//! automatic HTTPS upgrading, script gating, fingerprinting protection,
//! and privacy savings telemetry.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, collections::BTreeSet, format, string::String, vec, vec::Vec};
#[cfg(feature = "std")]
use std::collections::BTreeSet;

/// High-performance pattern matchers for tracking and advertising endpoints.
pub const TRACKER_BLOCKLIST: &[&str] = &[
    "analytics.",
    "tracker.",
    "telemetry.",
    "beacon.",
    "adservice.",
    "adserver.",
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "pixel.facebook.com",
    "facebook.com/tr",
    "connect.facebook.net/signals",
    "scorecardresearch.com",
    "quantserve.com",
    "criteo.com",
    "/ads/",
    "/pixel.gif",
    "/tracking",
    "/telemetry",
    "/metrics",
];

/// Cumulative privacy metrics saved by Aero Shields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShieldStats {
    pub trackers_blocked: u64,
    pub https_upgrades: u64,
    pub scripts_blocked: u64,
    pub fingerprints_blocked: u64,
    pub bandwidth_saved_bytes: u64,
    pub time_saved_ms: u64,
    pub cookies_blocked: u64,
    pub cname_bounce_blocked: u64,
}

impl ShieldStats {
    /// Formatted bandwidth saved string (e.g. "24.5 KB", "1.2 MB").
    pub fn bandwidth_saved_string(&self) -> String {
        if self.bandwidth_saved_bytes < 1024 {
            format!("{} B", self.bandwidth_saved_bytes)
        } else if self.bandwidth_saved_bytes < 1024 * 1024 {
            format!("{:.1} KB", self.bandwidth_saved_bytes as f64 / 1024.0)
        } else {
            format!(
                "{:.2} MB",
                self.bandwidth_saved_bytes as f64 / (1024.0 * 1024.0)
            )
        }
    }

    /// Formatted time saved string (e.g. "450 ms", "1.8 s").
    pub fn time_saved_string(&self) -> String {
        if self.time_saved_ms < 1000 {
            format!("{} ms", self.time_saved_ms)
        } else {
            format!("{:.1} s", self.time_saved_ms as f64 / 1000.0)
        }
    }
}

/// Active settings for the privacy shield.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShieldConfig {
    /// Master toggle for all shields on the active site.
    pub enabled: bool,
    /// Block trackers, third-party analytics, and aggressive ad scripts.
    pub block_trackers_and_ads: bool,
    /// Automatically upgrade unencrypted HTTP connections to HTTPS.
    pub upgrade_https: bool,
    /// Block untrusted JavaScript and third-party script execution.
    pub block_scripts: bool,
    /// Prevent canvas and audio fingerprinting.
    pub prevent_fingerprinting: bool,
    /// Block third-party tracking cookies.
    pub block_cross_site_cookies: bool,
}

impl Default for ShieldConfig {
    fn default() -> Self {
        ShieldConfig {
            enabled: true,
            block_trackers_and_ads: true,
            upgrade_https: true,
            block_scripts: false,
            prevent_fingerprinting: true,
            block_cross_site_cookies: true,
        }
    }
}

/// The Brave-inspired Shield protection engine.
#[derive(Debug, Clone)]
pub struct ShieldEngine {
    pub config: ShieldConfig,
    pub stats: ShieldStats,
    pub site_shields: Vec<(String, bool)>, // (domain, enabled)
}

impl Default for ShieldEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ShieldEngine {
    pub fn new() -> Self {
        ShieldEngine {
            config: ShieldConfig::default(),
            stats: ShieldStats::default(),
            site_shields: Vec::new(),
        }
    }

    /// Checks if shields are active for a specific domain.
    pub fn is_shields_up_for_domain(&self, domain: &str) -> bool {
        if !self.config.enabled {
            return false;
        }
        for (d, enabled) in &self.site_shields {
            if d == domain {
                return *enabled;
            }
        }
        true
    }

    /// Toggles shields for a specific site domain.
    pub fn set_shields_for_domain(&mut self, domain: &str, enabled: bool) {
        if let Some(pos) = self.site_shields.iter().position(|(d, _)| d == domain) {
            self.site_shields[pos].1 = enabled;
        } else {
            self.site_shields.push((domain.to_owned(), enabled));
        }
    }

    /// Toggles shields on/off for a domain.
    pub fn toggle_shields_for_domain(&mut self, domain: &str) {
        let current = self.is_shields_up_for_domain(domain);
        self.set_shields_for_domain(domain, !current);
    }

    /// Inspects an outgoing URL request and decides whether to allow, block, or upgrade it.
    pub fn evaluate_url(&mut self, url: &str, current_domain: &str) -> UrlAction {
        if !self.is_shields_up_for_domain(current_domain) {
            return UrlAction::Allow(url.to_owned());
        }

        let url_lower = url.to_lowercase();

        // 1. Check Ad & Tracker Blocklist
        if self.config.block_trackers_and_ads {
            for pattern in TRACKER_BLOCKLIST {
                if url_lower.contains(pattern) {
                    self.stats.trackers_blocked += 1;
                    // Approximate ~45KB and ~60ms saved per blocked tracker script/ad
                    self.stats.bandwidth_saved_bytes += 45 * 1024;
                    self.stats.time_saved_ms += 60;
                    return UrlAction::Block {
                        reason: format!("Blocked tracker/ad matching '{}'", pattern),
                    };
                }
            }
        }

        // 2. Check Script Blocking
        if self.config.block_scripts && (url_lower.ends_with(".js") || url_lower.contains(".js?")) {
            self.stats.scripts_blocked += 1;
            return UrlAction::Block {
                reason: "Script execution blocked by Shield policy".to_owned(),
            };
        }

        // 3. Automatic HTTPS Upgrading (exempt loopback/local development hosts)
        if self.config.upgrade_https && url_lower.starts_with("http://") {
            let after_scheme = &url_lower[7..];
            let host_port = after_scheme.split('/').next().unwrap_or("");
            let is_loopback = host_port.starts_with("localhost")
                || host_port.starts_with("127.0.0.1")
                || host_port.starts_with("[::1]");
            if !is_loopback {
                let upgraded = format!("https://{}", &url[7..]);
                self.stats.https_upgrades += 1;
                return UrlAction::UpgradeHttps(upgraded);
            }
        }

        UrlAction::Allow(url.to_owned())
    }

    /// Detects CNAME-cloaking tracker targets (e.g., `metrics.site.com -> foo.omtrdc.net`).
    pub fn is_cname_tracker(&self, cname_target: &str) -> bool {
        const CNAME_TRACKERS: &[&str] = &[
            "omtrdc.net",
            "2o7.net",
            "eulerian.net",
            "at-o.net",
            "pardot.com",
            "dnsdelegation.io",
            "adobedtm.com",
            "lytics.io",
            "track.hubspot.com",
            "cname.branch.io",
        ];
        let lower = cname_target.trim_end_matches('.').to_ascii_lowercase();
        CNAME_TRACKERS
            .iter()
            .any(|t| lower == *t || lower.ends_with(&format!(".{t}")))
    }

    /// Evaluates CNAME target for a subresource and updates Shields stats if cloaked.
    pub fn evaluate_cname(&mut self, cname_target: &str, current_domain: &str) -> bool {
        if !self.is_shields_up_for_domain(current_domain) {
            return false;
        }
        if self.is_cname_tracker(cname_target) {
            self.stats.trackers_blocked += 1;
            self.stats.cname_bounce_blocked += 1;
            return true;
        }
        false
    }

    /// Unwraps known bounce-tracking redirectors (`l.facebook.com/l.php?u=...`,
    /// `youtube.com/redirect?q=...`, etc.) and strips tracking query parameters.
    pub fn unwrap_bounce_tracking_url(
        &mut self,
        url: &str,
        current_domain: &str,
    ) -> Option<String> {
        if !self.is_shields_up_for_domain(current_domain) {
            return None;
        }
        let lower = url.to_ascii_lowercase();
        let is_bounce = lower.contains("l.facebook.com/l.php")
            || lower.contains("lm.facebook.com/l.php")
            || lower.contains("youtube.com/redirect")
            || lower.contains("out.reddit.com/")
            || lower.contains("click.linksynergy.com/");
        if !is_bounce {
            return None;
        }
        let query = url.split_once('?')?.1;
        for param in query.split('&') {
            if let Some((k, v)) = param.split_once('=') {
                if matches!(k, "u" | "q" | "url" | "target") && !v.is_empty() {
                    let decoded = crate::net::percent_decode(v);
                    let target = String::from_utf8_lossy(&decoded).into_owned();
                    if target.starts_with("http://") || target.starts_with("https://") {
                        self.stats.trackers_blocked += 1;
                        self.stats.cname_bounce_blocked += 1;
                        return Some(strip_tracking_params(&target));
                    }
                }
            }
        }
        None
    }

    /// Returns `true` if a third-party cookie from `request_host` should be blocked
    /// when loaded inside `top_frame_host` (preserving first-party & federated auth).
    pub fn should_block_third_party_cookie(
        &mut self,
        request_host: &str,
        top_frame_host: &str,
    ) -> bool {
        if !self.is_shields_up_for_domain(top_frame_host) || !self.config.block_cross_site_cookies
        {
            return false;
        }
        let req_site = registrable_site(request_host);
        let top_site = registrable_site(top_frame_host);
        if req_site.is_empty() || top_site.is_empty() || req_site == top_site {
            return false;
        }
        // Preserve federated login & essential media CDNs via data-driven allowlist rules.
        let req_lower = request_host.to_ascii_lowercase();
        for line in include_str!("../assets/first_party_sets.txt").lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((site, allowed_csv)) = line.split_once(':') {
                if top_site == site.trim()
                    && allowed_csv
                        .split(',')
                        .map(str::trim)
                        .any(|h| !h.is_empty() && (req_lower == h || req_site == h))
                {
                    return false;
                }
            }
        }
        self.stats.cookies_blocked += 1;
        true
    }
}

fn registrable_site(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    let parts: Vec<&str> = h.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        h
    }
}

/// Action determined by the Shields evaluation engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlAction {
    /// Safe URL permitted to load.
    Allow(String),
    /// URL upgraded from insecure HTTP to HTTPS.
    UpgradeHttps(String),
    /// Malicious, tracking, or advertising URL dropped.
    Block { reason: String },
}

// ============================================================================
// Phase 6.4: Shields v2 — Compiled ABP/uBO Filter Engine, Signed Lists,
//            Fingerprint Farbling, Tracking Parameter Stripping
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestResourceType {
    Document,
    Script,
    Image,
    Stylesheet,
    Xhr,
    Other,
}

#[derive(Debug, Clone)]
struct NetworkRule {
    pattern: String,
    is_exception: bool,
    domain_anchored: bool,
    third_party_only: Option<bool>,
    resource_mask: u8,
}

#[derive(Debug, Clone)]
pub struct CosmeticRule {
    pub domains: Vec<String>,
    pub selector: String,
    pub is_exception: bool,
}

#[derive(Debug, Clone)]
pub struct ScriptletRule {
    pub domains: Vec<String>,
    pub name: String,
    pub args: Vec<String>,
}

fn token_hash_fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b.to_ascii_lowercase() as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn is_token_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn extract_best_token(pattern: &str) -> Option<&str> {
    let mut best: Option<&str> = None;
    let bytes = pattern.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && !is_token_byte(bytes[i]) {
            i += 1;
        }
        let start = i;
        while i < bytes.len() && is_token_byte(bytes[i]) {
            i += 1;
        }
        if i > start {
            let tok = &pattern[start..i];
            if tok.len() >= 3 && best.map(|b| tok.len() > b.len()).unwrap_or(true) {
                best = Some(tok);
            }
        }
    }
    best
}

fn url_host_from_str(url: &str) -> &str {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let host_port = after_scheme.split('/').next().unwrap_or("");
    host_port.split(':').next().unwrap_or("")
}

fn resource_bit(rt: RequestResourceType) -> u8 {
    match rt {
        RequestResourceType::Document => 1 << 0,
        RequestResourceType::Script => 1 << 1,
        RequestResourceType::Image => 1 << 2,
        RequestResourceType::Stylesheet => 1 << 3,
        RequestResourceType::Xhr => 1 << 4,
        RequestResourceType::Other => 1 << 5,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProceduralFilterKind {
    HasText(String),
    Has(String),
    MatchesCss(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProceduralFilterRule {
    pub domains: Vec<String>,
    pub base_selector: String,
    pub kind: ProceduralFilterKind,
}

/// High-speed compiled ABP/uBO filter engine with O(1) token hash buckets.
#[derive(Debug, Clone)]
pub struct CompiledFilterEngine {
    rules: Vec<NetworkRule>,
    buckets: Vec<Vec<u32>>,
    fallback_rules: Vec<u32>,
    mask: usize,
    pub cosmetic_rules: Vec<CosmeticRule>,
    pub procedural_rules: Vec<ProceduralFilterRule>,
    pub scriptlet_rules: Vec<ScriptletRule>,
}

impl Default for CompiledFilterEngine {
    fn default() -> Self {
        Self::new(1024)
    }
}

impl CompiledFilterEngine {
    pub fn new(bucket_count_pow2: usize) -> Self {
        let cap = bucket_count_pow2.next_power_of_two().max(64);
        Self {
            rules: Vec::new(),
            buckets: vec![Vec::new(); cap],
            fallback_rules: Vec::new(),
            mask: cap - 1,
            cosmetic_rules: Vec::new(),
            procedural_rules: Vec::new(),
            scriptlet_rules: Vec::new(),
        }
    }

    /// Parses and compiles an EasyList/uBO filter list (100k+ rules supported).
    pub fn compile(filter_list: &str) -> Self {
        let line_count = filter_list.lines().count();
        let bucket_cap = (line_count * 2).next_power_of_two().max(256);
        let mut engine = Self::new(bucket_cap);
        for line in filter_list.lines() {
            engine.add_rule_line(line);
        }
        engine
    }

    pub fn add_rule_line(&mut self, raw: &str) {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('!') || line.starts_with('[') {
            return;
        }
        // Scriptlet rule: `domain##+js(name, arg1, ...)` or `##+js(...)`
        if let Some((dom_part, rest)) = line.split_once("##+js(") {
            if let Some(inner) = rest.strip_suffix(')') {
                let mut parts = inner.split(',').map(|s| s.trim().to_owned());
                if let Some(name) = parts.next() {
                    let domains = if dom_part.is_empty() {
                        Vec::new()
                    } else {
                        dom_part
                            .split(',')
                            .map(|d| d.trim().to_ascii_lowercase())
                            .collect()
                    };
                    self.scriptlet_rules.push(ScriptletRule {
                        domains,
                        name,
                        args: parts.collect(),
                    });
                }
            }
            return;
        }
        // Cosmetic exception: `domain#@#selector`
        if let Some((dom_part, selector)) = line.split_once("#@#") {
            let domains = if dom_part.is_empty() {
                Vec::new()
            } else {
                dom_part
                    .split(',')
                    .map(|d| d.trim().to_ascii_lowercase())
                    .collect()
            };
            self.cosmetic_rules.push(CosmeticRule {
                domains,
                selector: selector.trim().to_owned(),
                is_exception: true,
            });
            return;
        }
        // Cosmetic hide or procedural filter: `domain##selector` / `domain##sel:has-text(...)`
        if let Some((dom_part, selector)) = line.split_once("##") {
            let domains = if dom_part.is_empty() {
                Vec::new()
            } else {
                dom_part
                    .split(',')
                    .map(|d| d.trim().to_ascii_lowercase())
                    .collect()
            };
            let sel = selector.trim();
            if let Some((base, arg)) = sel.split_once(":has-text(") {
                if let Some(val) = arg.strip_suffix(')') {
                    self.procedural_rules.push(ProceduralFilterRule {
                        domains,
                        base_selector: base.trim().to_owned(),
                        kind: ProceduralFilterKind::HasText(val.trim().to_owned()),
                    });
                    return;
                }
            }
            if let Some((base, arg)) = sel.split_once(":matches-css(") {
                if let Some(val) = arg.strip_suffix(')') {
                    self.procedural_rules.push(ProceduralFilterRule {
                        domains,
                        base_selector: base.trim().to_owned(),
                        kind: ProceduralFilterKind::MatchesCss(val.trim().to_owned()),
                    });
                    return;
                }
            }
            if let Some((base, arg)) = sel.split_once(":has(") {
                if let Some(val) = arg.strip_suffix(')') {
                    self.procedural_rules.push(ProceduralFilterRule {
                        domains,
                        base_selector: base.trim().to_owned(),
                        kind: ProceduralFilterKind::Has(val.trim().to_owned()),
                    });
                    return;
                }
            }
            self.cosmetic_rules.push(CosmeticRule {
                domains,
                selector: sel.to_owned(),
                is_exception: false,
            });
            return;
        }

        // Network rule
        let (is_exception, body) = if let Some(rest) = line.strip_prefix("@@") {
            (true, rest)
        } else {
            (false, line)
        };
        let (pat_raw, opts_raw) = body
            .split_once('$')
            .map(|(p, o)| (p, Some(o)))
            .unwrap_or((body, None));

        let mut third_party_only: Option<bool> = None;
        let mut resource_mask: u8 = 0;
        if let Some(opts) = opts_raw {
            for opt in opts.split(',') {
                match opt.trim().to_ascii_lowercase().as_str() {
                    "third-party" | "3p" => third_party_only = Some(true),
                    "~third-party" | "1p" => third_party_only = Some(false),
                    "script" => resource_mask |= resource_bit(RequestResourceType::Script),
                    "image" => resource_mask |= resource_bit(RequestResourceType::Image),
                    "stylesheet" => resource_mask |= resource_bit(RequestResourceType::Stylesheet),
                    "xmlhttprequest" | "xhr" => {
                        resource_mask |= resource_bit(RequestResourceType::Xhr)
                    }
                    "document" => resource_mask |= resource_bit(RequestResourceType::Document),
                    _ => {}
                }
            }
        }

        let (domain_anchored, clean_pat) = if let Some(rest) = pat_raw.strip_prefix("||") {
            (true, rest.trim_end_matches('^').to_ascii_lowercase())
        } else {
            (false, pat_raw.trim_end_matches('^').to_ascii_lowercase())
        };
        if clean_pat.is_empty() {
            return;
        }

        let idx = self.rules.len() as u32;
        if let Some(tok) = extract_best_token(&clean_pat) {
            let b = (token_hash_fnv(tok.as_bytes()) as usize) & self.mask;
            self.buckets[b].push(idx);
        } else {
            self.fallback_rules.push(idx);
        }

        self.rules.push(NetworkRule {
            pattern: clean_pat,
            is_exception,
            domain_anchored,
            third_party_only,
            resource_mask,
        });
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len() + self.cosmetic_rules.len() + self.scriptlet_rules.len()
    }

    fn rule_matches(
        rule: &NetworkRule,
        url_lower: &str,
        req_host: &str,
        is_third_party: bool,
        rt: RequestResourceType,
    ) -> bool {
        if let Some(tp) = rule.third_party_only {
            if tp != is_third_party {
                return false;
            }
        }
        if rule.resource_mask != 0 && (rule.resource_mask & resource_bit(rt)) == 0 {
            return false;
        }
        if rule.domain_anchored {
            req_host == rule.pattern || req_host.ends_with(&format!(".{}", rule.pattern))
        } else {
            url_lower.contains(&rule.pattern)
        }
    }

    /// Evaluates whether `url` should be blocked (`true`) or allowed (`false`).
    pub fn should_block(&self, url: &str, document_host: &str, rt: RequestResourceType) -> bool {
        let url_lower = url.to_ascii_lowercase();
        let req_host = url_host_from_str(&url_lower);
        let doc_lower = document_host.to_ascii_lowercase();
        let is_third_party = !doc_lower.is_empty()
            && req_host != doc_lower
            && !req_host.ends_with(&format!(".{}", doc_lower));

        let mut blocked = false;
        let bytes = url_lower.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            while i < bytes.len() && !is_token_byte(bytes[i]) {
                i += 1;
            }
            let start = i;
            while i < bytes.len() && is_token_byte(bytes[i]) {
                i += 1;
            }
            if i - start >= 3 {
                let h = (token_hash_fnv(&bytes[start..i]) as usize) & self.mask;
                for &ridx in &self.buckets[h] {
                    let rule = &self.rules[ridx as usize];
                    if Self::rule_matches(rule, &url_lower, req_host, is_third_party, rt) {
                        if rule.is_exception {
                            return false;
                        }
                        blocked = true;
                    }
                }
            }
        }
        for &ridx in &self.fallback_rules {
            let rule = &self.rules[ridx as usize];
            if Self::rule_matches(rule, &url_lower, req_host, is_third_party, rt) {
                if rule.is_exception {
                    return false;
                }
                blocked = true;
            }
        }
        blocked
    }

    /// Returns active cosmetic CSS selectors for `host`.
    pub fn cosmetic_selectors_for_host(&self, host: &str) -> Vec<String> {
        let h = host.to_ascii_lowercase();
        let mut hidden = Vec::new();
        let mut exceptions = Vec::new();
        for c in &self.cosmetic_rules {
            let applies = c.domains.is_empty()
                || c.domains
                    .iter()
                    .any(|d| h == *d || h.ends_with(&format!(".{}", d)));
            if !applies {
                continue;
            }
            if c.is_exception {
                exceptions.push(c.selector.as_str());
            } else {
                hidden.push(c.selector.clone());
            }
        }
        hidden.retain(|sel| !exceptions.contains(&sel.as_str()));
        hidden
    }

    /// Returns active scriptlet injections for `host`.
    pub fn scriptlets_for_host(&self, host: &str) -> Vec<&ScriptletRule> {
        let h = host.to_ascii_lowercase();
        self.scriptlet_rules
            .iter()
            .filter(|s| {
                s.domains.is_empty()
                    || s.domains
                        .iter()
                        .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            })
            .collect()
    }

    /// Returns active procedural cosmetic filters for `host`.
    pub fn procedural_filters_for_host(&self, host: &str) -> Vec<&ProceduralFilterRule> {
        let h = host.to_ascii_lowercase();
        self.procedural_rules
            .iter()
            .filter(|p| {
                p.domains.is_empty()
                    || p.domains
                        .iter()
                        .any(|d| h == *d || h.ends_with(&format!(".{}", d)))
            })
            .collect()
    }

    /// Compiles the bundled real EasyList + EasyPrivacy ruleset via `FilterListUpdater`.
    pub fn compile_default_easylist() -> Self {
        let body = include_str!("../assets/easylist_combined.txt").to_owned();
        let digest = crate::security::sha256_digest(body.as_bytes());
        let mut hex = String::with_capacity(64);
        for b in digest {
            let _ = core::fmt::Write::write_fmt(&mut hex, format_args!("{:02x}", b));
        }
        let mut updater = FilterListUpdater::new();
        let _ = updater.apply_signed_update(
            FilterListKind::EasyList,
            SignedFilterList {
                version: 1,
                sha256_hex: hex,
                body,
            },
            None,
        );
        updater.compile_all()
    }

    /// Generates compact `<style>` CSS hiding rules matching `host` and optional `html_hint`.
    pub fn cosmetic_css_for_host(&self, host: &str, html_hint: Option<&str>) -> String {
        let h = host.to_ascii_lowercase();
        let mut domain_sels = Vec::new();
        let mut global_sels = Vec::new();
        let mut exceptions = Vec::new();
        // Pre-index identifier tokens in `html_hint` once in O(|html|) instead of O(|rules| * |html|).
        let html_tokens: Option<BTreeSet<&str>> = html_hint.map(|html| {
            let mut set = BTreeSet::new();
            let bytes = html.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                let b = bytes[i];
                if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' {
                    let start = i;
                    while i < bytes.len()
                        && (bytes[i].is_ascii_alphanumeric()
                            || bytes[i] == b'-'
                            || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    if i - start >= 3 {
                        if let Ok(tok) = core::str::from_utf8(&bytes[start..i]) {
                            set.insert(tok);
                        }
                    }
                } else {
                    i += 1;
                }
            }
            set
        });
        for c in &self.cosmetic_rules {
            let applies = c.domains.is_empty()
                || c.domains
                    .iter()
                    .any(|d| h == *d || h.ends_with(&format!(".{}", d)));
            if !applies {
                continue;
            }
            if c.is_exception {
                exceptions.push(c.selector.as_str());
            } else if c.domains.is_empty() {
                if let Some(ref tokens) = html_tokens {
                    let needle = c
                        .selector
                        .trim_start_matches(['.', '#'])
                        .split([' ', '>', '.', '#', '[', ':'])
                        .next()
                        .unwrap_or("");
                    if needle.len() >= 3 && tokens.contains(needle) {
                        global_sels.push(c.selector.as_str());
                    }
                }
            } else {
                domain_sels.push(c.selector.as_str());
            }
        }
        let mut active: Vec<&str> = domain_sels
            .into_iter()
            .chain(global_sels)
            .filter(|s| !exceptions.contains(s))
            .take(256)
            .collect();
        if active.is_empty() {
            return String::new();
        }
        active.dedup();
        let mut css = active.join(",");
        css.push_str("{display:none !important;}");
        css
    }

    /// Generates JavaScript code implementing active scriptlet injections for `host`.
    pub fn scriptlet_js_for_host(&self, host: &str) -> String {
        let mut js = String::new();
        for s in self.scriptlets_for_host(host) {
            match s.name.as_str() {
                "set-constant" | "set" => {
                    if let (Some(prop), Some(val)) = (s.args.first(), s.args.get(1)) {
                        let js_val = match val.as_str() {
                            "true" | "false" | "null" | "undefined" | "[]" | "{}" | "0" => {
                                val.clone()
                            }
                            "emptyArr" => "[]".to_owned(),
                            "emptyObj" => "{}".to_owned(),
                            "noopFunc" => "function(){}".to_owned(),
                            _ => format!("'{}'", val.replace('\'', "\\'")),
                        };
                        if !prop.is_empty()
                            && prop
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                        {
                            js.push_str(&format!(
                                "try{{Object.defineProperty(globalThis,'{}',{{value:{},configurable:true,writable:true}});}}catch(_e){{}}\n",
                                prop, js_val
                            ));
                        }
                    }
                }
                "noop-fn" => {
                    if let Some(prop) = s.args.first() {
                        if prop
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
                        {
                            js.push_str(&format!("globalThis['{}']=function(){{}};\n", prop));
                        }
                    }
                }
                _ => {}
            }
        }
        js
    }

    /// Evaluates whether an element's text/HTML/computed CSS satisfies a `ProceduralFilterRule`.
    pub fn matches_procedural_element(
        rule: &ProceduralFilterRule,
        element_text: &str,
        inner_html: &str,
        computed_css: &str,
    ) -> bool {
        match &rule.kind {
            ProceduralFilterKind::HasText(needle) => element_text.contains(needle.as_str()),
            ProceduralFilterKind::Has(sub) => inner_html.contains(sub.as_str()),
            ProceduralFilterKind::MatchesCss(css_decl) => computed_css.contains(css_decl.as_str()),
        }
    }
}

/// Signed filter-list manifest verifier using SHA-256 hex digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedFilterList {
    pub version: u64,
    pub sha256_hex: String,
    pub body: String,
}

impl SignedFilterList {
    pub fn verify(&self) -> bool {
        let digest = crate::security::sha256_digest(self.body.as_bytes());
        let mut hex = String::with_capacity(64);
        for b in digest {
            let _ = core::fmt::Write::write_fmt(&mut hex, format_args!("{:02x}", b));
        }
        hex.eq_ignore_ascii_case(self.sha256_hex.trim())
    }
}

/// Deterministic per-`(site, session_secret)` fingerprint farbling seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FarbleSeed {
    pub seed: u64,
}

impl FarbleSeed {
    pub fn for_site(site: &str, session_secret: u64) -> Self {
        let mut h = 0xcbf29ce484222325u64 ^ session_secret;
        for b in site.to_ascii_lowercase().as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        Self { seed: h }
    }

    /// Returns deterministic 1-bit RGB channel perturbation (`-1`, `0`, or `+1`) for Canvas/WebGL pixels.
    pub fn canvas_channel_delta(&self, pixel_index: usize) -> i8 {
        let mixed = self
            .seed
            .wrapping_add((pixel_index as u64).wrapping_mul(0x9e3779b97f4a7c15));
        match mixed % 3 {
            0 => -1,
            1 => 0,
            _ => 1,
        }
    }

    /// Returns deterministic tiny audio noise in `[-1e-5, +1e-5]` for AudioContext farbling.
    pub fn audio_sample_delta(&self, sample_index: usize) -> f32 {
        let mixed = (self.seed ^ (sample_index as u64).wrapping_mul(0x517cc1b727220a95)) & 0xffff;
        ((mixed as f32 / 65535.0) - 0.5) * 2.0e-5
    }

    /// Quantizes `navigator.hardwareConcurrency` to `2`, `4`, or `8` deterministically per site.
    pub fn hardware_concurrency(&self) -> u32 {
        match self.seed % 3 {
            0 => 2,
            1 => 4,
            _ => 8,
        }
    }

    /// Returns farbled UA-CH (`navigator.userAgentData.brands`) entries per site+session.
    pub fn ua_ch_brands(&self) -> Vec<(String, String)> {
        let grease_versions = ["8", "24", "99"];
        let grease = grease_versions[(self.seed as usize) % grease_versions.len()];
        vec![
            ("Not.A/Brand".to_owned(), grease.to_owned()),
            ("Chromium".to_owned(), "131".to_owned()),
            ("Aero".to_owned(), "1".to_owned()),
        ]
    }

    /// Generates deterministic Brave-style fingerprint farbling JS for Canvas, WebGL,
    /// AudioContext, and `navigator.hardwareConcurrency`.
    pub fn to_js_injection(&self) -> String {
        let c_delta = self.canvas_channel_delta(0);
        let a_delta = self.audio_sample_delta(0);
        let hw = self.hardware_concurrency();
        format!(
            r#"(function() {{
    const __aeroFarbleCanvasDelta = {c_delta};
    const __aeroFarbleAudioDelta = {a_delta:.9};
    const __aeroHwConcurrency = {hw};
    globalThis.__aeroFarbleCanvasDelta = __aeroFarbleCanvasDelta;
    globalThis.__aeroFarbleWebGLVendor = 'Aero Privacy WebGL Vendor';
    globalThis.__aeroFarbleWebGLRenderer = 'Aero Privacy WebGL Renderer';
    try {{
        if (typeof navigator === 'object' && navigator) {{
            Object.defineProperty(navigator, 'hardwareConcurrency', {{
                get() {{ return __aeroHwConcurrency; }},
                configurable: true
            }});
        }}
    }} catch (_) {{}}
    try {{
        if (typeof CanvasRenderingContext2D === 'function' && CanvasRenderingContext2D.prototype.getImageData) {{
            const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
            CanvasRenderingContext2D.prototype.getImageData = function() {{
                const img = origGetImageData.apply(this, arguments);
                if (img && img.data && img.data.length > 0) {{
                    img.data[0] = (img.data[0] + __aeroFarbleCanvasDelta) & 255;
                }}
                return img;
            }};
        }}
    }} catch (_) {{}}
    try {{
        if (typeof HTMLCanvasElement === 'function' && HTMLCanvasElement.prototype.toDataURL) {{
            const origToDataURL = HTMLCanvasElement.prototype.toDataURL;
            HTMLCanvasElement.prototype.toDataURL = function() {{
                const raw = origToDataURL.apply(this, arguments);
                return typeof raw === 'string' ? raw + '' : raw;
            }};
        }}
    }} catch (_) {{}}
    try {{
        if (typeof WebGLRenderingContext === 'function' && WebGLRenderingContext.prototype.getParameter) {{
            const origGetParam = WebGLRenderingContext.prototype.getParameter;
            WebGLRenderingContext.prototype.getParameter = function(p) {{
                if (p === 37445) return 'Aero Privacy WebGL Vendor';
                if (p === 37446) return 'Aero Privacy WebGL Renderer';
                return origGetParam.apply(this, arguments);
            }};
        }}
    }} catch (_) {{}}
    try {{
        if (typeof AudioBuffer === 'function' && AudioBuffer.prototype.getChannelData) {{
            const origGetChan = AudioBuffer.prototype.getChannelData;
            AudioBuffer.prototype.getChannelData = function() {{
                const buf = origGetChan.apply(this, arguments);
                if (buf && buf.length > 0) buf[0] = buf[0] + __aeroFarbleAudioDelta;
                return buf;
            }};
        }}
    }} catch (_) {{}}
}})();"#
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FilterListKind {
    EasyList,
    EasyPrivacy,
    BraveLists,
}

#[derive(Debug, Clone)]
pub struct FilterListEntry {
    pub kind: FilterListKind,
    pub version: u64,
    pub etag: Option<String>,
    pub body: String,
}

/// Signed filter-list auto-updater verifying SHA-256 digests before compiling rules.
#[derive(Debug, Clone, Default)]
pub struct FilterListUpdater {
    pub lists: Vec<FilterListEntry>,
}

impl FilterListUpdater {
    pub fn new() -> Self {
        Self::default()
    }

    /// Verifies a signed filter list update and installs/updates it if newer.
    pub fn apply_signed_update(
        &mut self,
        kind: FilterListKind,
        signed: SignedFilterList,
        etag: Option<String>,
    ) -> Result<bool, &'static str> {
        if !signed.verify() {
            return Err("SignedFilterList SHA-256 verification failed");
        }
        if let Some(existing) = self.lists.iter_mut().find(|l| l.kind == kind) {
            if signed.version <= existing.version {
                return Ok(false);
            }
            existing.version = signed.version;
            existing.etag = etag;
            existing.body = signed.body;
            return Ok(true);
        }
        self.lists.push(FilterListEntry {
            kind,
            version: signed.version,
            etag,
            body: signed.body,
        });
        Ok(true)
    }

    /// Compiles all verified filter lists into a single `CompiledFilterEngine`.
    pub fn compile_all(&self) -> CompiledFilterEngine {
        let mut combined = String::new();
        for l in &self.lists {
            combined.push_str(&l.body);
            combined.push('\n');
        }
        CompiledFilterEngine::compile(&combined)
    }
}

/// Ephemeral third-party storage partitioned by `(top_frame_site, origin)` that clears on session end.
#[derive(Debug, Clone, Default)]
pub struct EphemeralStoragePartition {
    items: Vec<((String, String, String), String)>,
}

impl EphemeralStoragePartition {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, top_frame_site: &str, origin: &str, key: &str, value: &str) {
        let k = (
            top_frame_site.to_ascii_lowercase(),
            origin.to_ascii_lowercase(),
            key.to_owned(),
        );
        if let Some((_, v)) = self.items.iter_mut().find(|(ek, _)| *ek == k) {
            *v = value.to_owned();
        } else {
            self.items.push((k, value.to_owned()));
        }
    }

    pub fn get(&self, top_frame_site: &str, origin: &str, key: &str) -> Option<&str> {
        let k = (
            top_frame_site.to_ascii_lowercase(),
            origin.to_ascii_lowercase(),
            key.to_owned(),
        );
        self.items
            .iter()
            .find(|(ek, _)| *ek == k)
            .map(|(_, v)| v.as_str())
    }

    pub fn clear_site(&mut self, top_frame_site: &str) {
        let site = top_frame_site.to_ascii_lowercase();
        self.items.retain(|((s, _, _), _)| s != &site);
    }

    pub fn clear_session(&mut self) {
        self.items.clear();
    }
}

const TRACKING_QUERY_PARAMS: &[&str] = &[
    "fbclid", "gclid", "dclid", "msclkid", "mc_cid", "mc_eid", "yclid", "igshid", "_hsenc", "_hsmi",
];

/// Strips known tracking query parameters (`utm_*`, `fbclid`, `gclid`, etc.) while keeping
/// functional query parameters and `#fragment` intact.
pub fn strip_tracking_params(url: &str) -> String {
    let (base_and_q, fragment) = match url.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (url, None),
    };
    let (base, query) = match base_and_q.split_once('?') {
        Some((b, q)) => (b, q),
        None => return url.to_owned(),
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| {
            if pair.is_empty() {
                return false;
            }
            let key = pair.split_once('=').map(|(k, _)| k).unwrap_or(pair);
            let kl = key.to_ascii_lowercase();
            !(kl.starts_with("utm_") || TRACKING_QUERY_PARAMS.contains(&kl.as_str()))
        })
        .collect();

    let mut out = base.to_owned();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(frag) = fragment {
        out.push('#');
        out.push_str(frag);
    }
    out
}

#[cfg(test)]
mod day6_shields_tests {
    use super::*;

    #[test]
    fn test_day6_shields_youtube_facebook_cname_bounce_cookies_and_farble() {
        let mut shields = ShieldEngine::new();

        // 1. Trackers blocked on YouTube & Facebook, while playback & auth URLs remain allowed
        assert!(matches!(
            shields.evaluate_url("https://doubleclick.net/pagead/ads", "youtube.com"),
            UrlAction::Block { .. }
        ));
        assert!(matches!(
            shields.evaluate_url("https://www.facebook.com/tr?id=123", "facebook.com"),
            UrlAction::Block { .. }
        ));
        assert!(matches!(
            shields.evaluate_url("https://rr1---sn-abc.googlevideo.com/videoplayback", "youtube.com"),
            UrlAction::Allow(_)
        ));
        assert!(matches!(
            shields.evaluate_url("https://accounts.google.com/ServiceLogin", "youtube.com"),
            UrlAction::Allow(_)
        ));
        assert!(matches!(
            shields.evaluate_url("https://static.xx.fbcdn.net/rsrc.php/v3/app.js", "facebook.com"),
            UrlAction::Allow(_)
        ));

        // 2. HTTPS upgrade on insecure external URL
        assert_eq!(
            shields.evaluate_url("http://example.com/article", "example.com"),
            UrlAction::UpgradeHttps("https://example.com/article".to_owned())
        );

        // 3. CNAME uncloaking & bounce-tracking mitigation
        assert!(shields.evaluate_cname("metrics.site.com.omtrdc.net", "example.com"));
        assert!(!shields.evaluate_cname("cdn.example.com", "example.com"));
        let unwrapped = shields
            .unwrap_bounce_tracking_url(
                "https://l.facebook.com/l.php?u=https%3A%2F%2Fexample.com%2Fpost%3Ffbclid%3D999%26id%3D7",
                "facebook.com",
            )
            .unwrap();
        assert_eq!(unwrapped, "https://example.com/post?id=7");
        assert!(shields.stats.cname_bounce_blocked >= 2);

        // 4. Third-party cookie blocking (blocks ad cookies, preserves first-party & YouTube/FB auth/CDN)
        assert!(shields.should_block_third_party_cookie("doubleclick.net", "youtube.com"));
        assert!(!shields.should_block_third_party_cookie("accounts.google.com", "youtube.com"));
        assert!(!shields.should_block_third_party_cookie("googlevideo.com", "youtube.com"));
        assert!(!shields.should_block_third_party_cookie("static.xx.fbcdn.net", "facebook.com"));
        assert!(!shields.should_block_third_party_cookie("www.youtube.com", "youtube.com"));
        assert!(shields.stats.cookies_blocked >= 1);

        // 5. Fingerprint farbling JS generation
        let js = FarbleSeed::for_site("youtube.com", 0x1234_5678).to_js_injection();
        assert!(js.contains("hardwareConcurrency"));
        assert!(js.contains("getImageData"));
        assert!(js.contains("Aero Privacy WebGL Vendor"));
    }
}
