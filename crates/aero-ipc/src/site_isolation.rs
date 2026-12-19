//! Strict Site Isolation, Out-of-Process Iframes (OOPIF), Renderer Watchdog & Crash Recovery (`no_std + alloc`).

use alloc::borrow::ToOwned;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Extracts the strict site isolation key (`scheme://eTLD+1` or `about:internal`) for `url`.
pub fn site_key_for_url(url: &str) -> String {
    let trimmed = url.trim();
    if trimmed.starts_with("about:") {
        return "about://internal".to_owned();
    }
    let (scheme, rest) = match trimmed.split_once("://") {
        Some((s, r)) => (s.to_ascii_lowercase(), r),
        None => ("https".to_owned(), trimmed),
    };
    let authority = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    // Strip userinfo (`user:pass@host:port`) to prevent authority spoofing (`https://good.com:80@evil.com`).
    let host_port = match authority.rsplit_once('@') {
        Some((_, hp)) => hp,
        None => authority,
    };
    let host = if host_port.starts_with('[') {
        host_port
            .split(']')
            .next()
            .map(|s| format!("{s}]"))
            .unwrap_or_default()
            .to_ascii_lowercase()
    } else {
        host_port
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    if host.is_empty() {
        return format!("{scheme}://empty");
    }
    // IPv4/localhost stays exact; domain names group by registrable eTLD+1 (last 2 labels).
    let site = if host == "localhost"
        || host.starts_with('[')
        || host.bytes().all(|b| b.is_ascii_digit() || b == b'.')
    {
        host
    } else {
        let labels: Vec<&str> = host.split('.').collect();
        if labels.len() >= 2 {
            format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1])
        } else {
            host
        }
    };
    format!("{scheme}://{site}")
}

/// Site-isolation policy violation raised when a site-locked renderer attempts cross-site access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteIsolationViolation {
    pub locked_site: String,
    pub requested_url: String,
    pub requested_site: String,
    pub reason: String,
}

/// Enforces that `target_url` is permitted inside a renderer locked to `locked_site_key`.
pub fn enforce_site_lock(
    locked_site_key: &str,
    target_url: &str,
) -> Result<(), SiteIsolationViolation> {
    let trimmed = target_url.trim();
    if trimmed.is_empty() {
        return Err(SiteIsolationViolation {
            locked_site: locked_site_key.to_owned(),
            requested_url: target_url.to_owned(),
            requested_site: String::new(),
            reason: "empty target URL".to_owned(),
        });
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "about:blank" || lower == "about:crashed" {
        return Ok(());
    }
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("file:")
    {
        if locked_site_key == "about://internal" && lower.starts_with("data:") {
            return Ok(());
        }
        return Err(SiteIsolationViolation {
            locked_site: locked_site_key.to_owned(),
            requested_url: target_url.to_owned(),
            requested_site: lower.split(':').next().unwrap_or("").to_owned(),
            reason: "opaque/local scheme disallowed under strict site lock".to_owned(),
        });
    }
    let requested_site = site_key_for_url(trimmed);
    if requested_site != locked_site_key {
        return Err(SiteIsolationViolation {
            locked_site: locked_site_key.to_owned(),
            requested_url: target_url.to_owned(),
            requested_site,
            reason: "cross-site access blocked by SiteLock".to_owned(),
        });
    }
    Ok(())
}

/// Manages one isolated renderer slot per site key (`SiteLock`).
#[derive(Debug, Clone, Default)]
pub struct SiteIsolationManager {
    next_renderer_id: u64,
    site_to_renderer: BTreeMap<String, u64>,
    tab_to_renderer: BTreeMap<u64, (u64, String)>,
}

impl SiteIsolationManager {
    pub fn new() -> Self {
        Self {
            next_renderer_id: 1,
            site_to_renderer: BTreeMap::new(),
            tab_to_renderer: BTreeMap::new(),
        }
    }

    /// Assigns (or reuses) a site-locked renderer process ID for `(tab_id, url)`.
    /// Two cross-site tabs never share the same renderer ID.
    pub fn assign_tab(&mut self, tab_id: u64, url: &str) -> (u64, String) {
        let site = site_key_for_url(url);
        let rid = if let Some(&existing) = self.site_to_renderer.get(&site) {
            existing
        } else {
            let id = self.next_renderer_id;
            self.next_renderer_id += 1;
            self.site_to_renderer.insert(site.clone(), id);
            id
        };
        self.tab_to_renderer.insert(tab_id, (rid, site.clone()));
        (rid, site)
    }

    /// Marks a renderer as crashed and clears its binding so reload allocates a fresh process.
    pub fn mark_renderer_crashed(&mut self, renderer_id: u64) -> Vec<u64> {
        let mut affected_tabs = Vec::new();
        self.site_to_renderer.retain(|_, rid| *rid != renderer_id);
        for (&tid, (rid, _)) in &self.tab_to_renderer {
            if *rid == renderer_id {
                affected_tabs.push(tid);
            }
        }
        for tid in &affected_tabs {
            self.tab_to_renderer.remove(tid);
        }
        affected_tabs
    }

    pub fn renderer_for_tab(&self, tab_id: u64) -> Option<u64> {
        self.tab_to_renderer.get(&tab_id).map(|(rid, _)| *rid)
    }

    pub fn site_for_renderer(&self, renderer_id: u64) -> Option<String> {
        self.site_to_renderer
            .iter()
            .find(|(_, rid)| **rid == renderer_id)
            .map(|(site, _)| site.clone())
    }
}

/// Out-of-Process Iframe (OOPIF) assignment result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OopifAssignment {
    pub tab_id: u64,
    pub frame_site_key: String,
    pub renderer_id: u64,
    pub is_out_of_process: bool,
}

/// Routes cross-site `<iframe>` elements to separate renderer processes.
#[derive(Debug, Clone, Default)]
pub struct OopifRouter {
    assignments: Vec<OopifAssignment>,
}

impl OopifRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route_iframe(
        &mut self,
        isolation: &mut SiteIsolationManager,
        tab_id: u64,
        top_url: &str,
        iframe_url: &str,
    ) -> OopifAssignment {
        let top_site = site_key_for_url(top_url);
        let frame_site = site_key_for_url(iframe_url);
        let is_oopif = top_site != frame_site;
        let renderer_id = if is_oopif {
            let next_key = frame_site.clone();
            if let Some(&rid) = isolation.site_to_renderer.get(&next_key) {
                rid
            } else {
                let rid = isolation.next_renderer_id;
                isolation.next_renderer_id += 1;
                isolation.site_to_renderer.insert(next_key, rid);
                rid
            }
        } else {
            isolation.assign_tab(tab_id, top_url).0
        };
        let assign = OopifAssignment {
            tab_id,
            frame_site_key: frame_site,
            renderer_id,
            is_out_of_process: is_oopif,
        };
        self.assignments.push(assign.clone());
        assign
    }

    pub fn assignments_for_tab(&self, tab_id: u64) -> Vec<&OopifAssignment> {
        self.assignments
            .iter()
            .filter(|a| a.tab_id == tab_id)
            .collect()
    }
}

/// Renderer hang watchdog tracking heartbeat timestamps per renderer ID.
#[derive(Debug, Clone)]
pub struct RendererWatchdog {
    pub timeout_ms: u64,
    heartbeats: BTreeMap<u64, u64>,
}

impl Default for RendererWatchdog {
    fn default() -> Self {
        Self::new(5000)
    }
}

impl RendererWatchdog {
    pub fn new(timeout_ms: u64) -> Self {
        Self {
            timeout_ms,
            heartbeats: BTreeMap::new(),
        }
    }

    pub fn record_heartbeat(&mut self, renderer_id: u64, now_ms: u64) {
        self.heartbeats.insert(renderer_id, now_ms);
    }

    pub fn hung_renderers(&self, now_ms: u64) -> Vec<u64> {
        self.heartbeats
            .iter()
            .filter(|(_, &last)| now_ms.saturating_sub(last) > self.timeout_ms)
            .map(|(&rid, _)| rid)
            .collect()
    }

    pub fn remove_renderer(&mut self, renderer_id: u64) {
        self.heartbeats.remove(&renderer_id);
    }
}

/// Generates a graceful "Tab Crashed" recovery HTML page with a working Reload link.
pub fn tab_crashed_html(title: &str, url: &str, reason: &str) -> String {
    let safe_title = title.replace('<', "&lt;").replace('>', "&gt;");
    let safe_url = url.replace('<', "&lt;").replace('>', "&gt;");
    let safe_reason = reason.replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Tab Crashed - Aero</title>\
         <style>body{{margin:0;font-family:sans-serif;background:#0f172a;color:#e2e8f0;padding:48px}}\
         .card{{max-width:560px;margin:0 auto;background:#1e293b;border:1px solid #334155;border-radius:12px;padding:28px}}\
         .btn{{display:inline-block;margin-top:16px;padding:10px 18px;background:#2563eb;color:#fff;text-decoration:none;border-radius:8px;font-weight:bold}}\
         </style></head><body><div class=\"card\">\
         <h1>Aw, Snap! This tab crashed</h1>\
         <p>The isolated renderer process for <strong>{}</strong> ({}) stopped unexpectedly.</p>\
         <p style=\"color:#94a3b8;font-size:13px\">Reason: {} — Other tabs and browser UI remain unaffected.</p>\
         <a class=\"btn\" href=\"{}\">Reload Tab</a>\
         </div></body></html>",
        safe_title, safe_url, safe_reason, safe_url
    )
}

/// Per-renderer memory budget tracker for OOM detection and automatic recovery.
#[derive(Debug, Clone)]
pub struct RendererMemoryBudget {
    pub default_limit_bytes: u64,
    usage: BTreeMap<u64, (u64, u64)>, // renderer_id -> (used_bytes, limit_bytes)
}

impl Default for RendererMemoryBudget {
    fn default() -> Self {
        Self::new(512 * 1024 * 1024)
    }
}

impl RendererMemoryBudget {
    pub fn new(default_limit_bytes: u64) -> Self {
        Self {
            default_limit_bytes,
            usage: BTreeMap::new(),
        }
    }

    pub fn set_limit(&mut self, renderer_id: u64, limit_bytes: u64) {
        let entry = self
            .usage
            .entry(renderer_id)
            .or_insert((0, self.default_limit_bytes));
        entry.1 = limit_bytes;
    }

    /// Updates observed memory usage for `renderer_id`; returns `true` if OOM limit exceeded.
    pub fn record_usage(&mut self, renderer_id: u64, used_bytes: u64) -> bool {
        let entry = self
            .usage
            .entry(renderer_id)
            .or_insert((0, self.default_limit_bytes));
        entry.0 = used_bytes;
        entry.1 > 0 && used_bytes > entry.1
    }

    pub fn get_usage(&self, renderer_id: u64) -> Option<(u64, u64)> {
        self.usage.get(&renderer_id).copied()
    }

    pub fn remove_renderer(&mut self, renderer_id: u64) {
        self.usage.remove(&renderer_id);
    }
}

/// Generates a graceful "Tab Ran Out of Memory (OOM)" recovery HTML page with a Reload link.
pub fn tab_oom_html(title: &str, url: &str, used_bytes: u64, limit_bytes: u64) -> String {
    let used_mb = used_bytes / (1024 * 1024);
    let limit_mb = limit_bytes / (1024 * 1024);
    let reason = format!(
        "Renderer Out of Memory (OOM): used {} MiB / limit {} MiB",
        used_mb, limit_mb
    );
    tab_crashed_html(title, url, &reason)
}
