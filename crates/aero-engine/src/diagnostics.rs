//! # Aero Diagnostics, Issues Telemetry & Page-Load Trace (`S0.1` / `S0.2`)
//!
//! Structured issue collection (JS exceptions, network/fetch failures, unsupported Web APIs,
//! CSP violations, CSS parse diagnostics, Shields blocks) and per-resource load timing traces
//! shared across `aero-engine`, `aero-ui` DevTools, and `aero-app`.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, format, string::String, vec::Vec};

/// Severity of a diagnostic issue surfaced in DevTools Issues and `aero.log`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueSeverity {
    Error,
    Warning,
    Info,
}

impl IssueSeverity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warning => "WARN",
            Self::Info => "INFO",
        }
    }
}

/// Source subsystem category for a [`BrowserIssue`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueCategory {
    JsException,
    NetworkError,
    UnsupportedApi,
    CssParse,
    SecurityCsp,
    ShieldsBlocked,
}

impl IssueCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::JsException => "JS",
            Self::NetworkError => "NET",
            Self::UnsupportedApi => "API",
            Self::CssParse => "CSS",
            Self::SecurityCsp => "CSP",
            Self::ShieldsBlocked => "SHIELDS",
        }
    }
}

/// Structured browser issue visible to the user in the DevTools Issues panel and `aero.log`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserIssue {
    pub severity: IssueSeverity,
    pub category: IssueCategory,
    pub url: String,
    pub line: u32,
    pub message: String,
}

impl BrowserIssue {
    pub fn new(
        severity: IssueSeverity,
        category: IssueCategory,
        url: impl Into<String>,
        line: u32,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            category,
            url: url.into(),
            line,
            message: message.into(),
        }
    }

    pub fn format_log_line(&self) -> String {
        if self.line > 0 {
            format!(
                "[{}][{}] {}:{} — {}",
                self.severity.as_str(),
                self.category.as_str(),
                self.url,
                self.line,
                self.message
            )
        } else {
            format!(
                "[{}][{}] {} — {}",
                self.severity.as_str(),
                self.category.as_str(),
                self.url,
                self.message
            )
        }
    }
}

/// Timing record for an individual subresource request (`S0.2`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceTimingEntry {
    pub url: String,
    pub kind: String,
    pub status: u16,
    pub start_ms: f64,
    pub duration_ms: f64,
    pub bytes: usize,
    pub from_cache: bool,
    pub error: Option<String>,
}

/// Timing record for an individual script/module execution (`--trace-url`).
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptTimingEntry {
    pub url: String,
    pub kind: String,
    pub bytes: usize,
    pub exec_ms: f64,
    pub ok: bool,
    pub error: Option<String>,
}

/// Structured page-load milestone & subresource trace (`--trace-url` / DevTools).
#[derive(Debug, Clone, Default)]
pub struct NavigationTrace {
    pub url: String,
    pub html_fetch_ms: f64,
    pub html_first_paint_ms: f64,
    pub css_fetch_ms: f64,
    pub js_init_ms: f64,
    pub dom_interactive_ms: f64,
    pub load_ms: f64,
    pub total_ready_ms: f64,
    pub resources: Vec<ResourceTimingEntry>,
    pub script_timings: Vec<ScriptTimingEntry>,
    pub boot_checklist: Vec<(String, bool, String)>,
    pub issues: Vec<BrowserIssue>,
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl NavigationTrace {
    /// Serializes this navigation trace to compact JSON (`no_std + alloc` safe).
    pub fn to_json(&self) -> String {
        let mut res_json = String::from("[");
        for (idx, r) in self.resources.iter().enumerate() {
            if idx > 0 {
                res_json.push(',');
            }
            let err_val = match &r.error {
                Some(e) => escape_json_str(e),
                None => "null".to_owned(),
            };
            res_json.push_str(&format!(
                "{{\"url\":{},\"kind\":{},\"status\":{},\"start_ms\":{:.2},\"duration_ms\":{:.2},\"bytes\":{},\"from_cache\":{},\"error\":{}}}",
                escape_json_str(&r.url),
                escape_json_str(&r.kind),
                r.status,
                r.start_ms,
                r.duration_ms,
                r.bytes,
                r.from_cache,
                err_val
            ));
        }
        res_json.push(']');
        let mut boot_json = String::from("[");
        for (idx, (step, ok, detail)) in self.boot_checklist.iter().enumerate() {
            if idx > 0 {
                boot_json.push(',');
            }
            boot_json.push_str(&format!(
                "{{\"step\":{},\"ok\":{},\"detail\":{}}}",
                escape_json_str(step),
                ok,
                escape_json_str(detail)
            ));
        }
        boot_json.push(']');
        let mut issues_json = String::from("[");
        for (idx, iss) in self.issues.iter().enumerate() {
            if idx > 0 {
                issues_json.push(',');
            }
            issues_json.push_str(&format!(
                "{{\"severity\":{},\"category\":{},\"url\":{},\"line\":{},\"message\":{}}}",
                escape_json_str(iss.severity.as_str()),
                escape_json_str(iss.category.as_str()),
                escape_json_str(&iss.url),
                iss.line,
                escape_json_str(&iss.message)
            ));
        }
        issues_json.push(']');
        let mut scripts_json = String::from("[");
        for (idx, st) in self.script_timings.iter().enumerate() {
            if idx > 0 {
                scripts_json.push(',');
            }
            let err_val = match &st.error {
                Some(e) => escape_json_str(e),
                None => "null".to_owned(),
            };
            scripts_json.push_str(&format!(
                "{{\"url\":{},\"kind\":{},\"bytes\":{},\"exec_ms\":{:.2},\"ok\":{},\"error\":{}}}",
                escape_json_str(&st.url),
                escape_json_str(&st.kind),
                st.bytes,
                st.exec_ms,
                st.ok,
                err_val
            ));
        }
        scripts_json.push(']');
        format!(
            "{{\"url\":{},\"html_fetch_ms\":{:.2},\"html_first_paint_ms\":{:.2},\"css_fetch_ms\":{:.2},\"js_init_ms\":{:.2},\"dom_interactive_ms\":{:.2},\"load_ms\":{:.2},\"total_ready_ms\":{:.2},\"resources\":{},\"script_timings\":{},\"boot_checklist\":{},\"issues\":{}}}",
            escape_json_str(&self.url),
            self.html_fetch_ms,
            self.html_first_paint_ms,
            self.css_fetch_ms,
            self.js_init_ms,
            self.dom_interactive_ms,
            self.load_ms,
            self.total_ready_ms,
            res_json,
            scripts_json,
            boot_json,
            issues_json
        )
    }

    /// Serializes this navigation trace as a HAR 1.2 JSON document.
    pub fn to_har_json(&self) -> String {
        let mut entries = String::from("[");
        for (idx, r) in self.resources.iter().enumerate() {
            if idx > 0 {
                entries.push(',');
            }
            let mime = match r.kind.as_str() {
                "document" => "text/html",
                "css" => "text/css",
                "js" | "module" => "application/javascript",
                "image" => "image/*",
                _ => "application/octet-stream",
            };
            entries.push_str(&format!(
                "{{\"pageref\":\"page_1\",\"time\":{:.2},\"request\":{{\"method\":\"GET\",\"url\":{},\"httpVersion\":\"HTTP/2.0\",\"headers\":[],\"queryString\":[],\"cookies\":[],\"headersSize\":-1,\"bodySize\":-1}},\"response\":{{\"status\":{},\"statusText\":\"\",\"httpVersion\":\"HTTP/2.0\",\"headers\":[],\"cookies\":[],\"content\":{{\"size\":{},\"mimeType\":{}}},\"redirectURL\":\"\",\"headersSize\":-1,\"bodySize\":{}}},\"cache\":{{}},\"timings\":{{\"send\":0,\"wait\":{:.2},\"receive\":0}}}}",
                r.duration_ms,
                escape_json_str(&r.url),
                r.status,
                r.bytes,
                escape_json_str(mime),
                r.bytes,
                r.duration_ms
            ));
        }
        entries.push(']');
        format!(
            "{{\"log\":{{\"version\":\"1.2\",\"creator\":{{\"name\":\"Aero\",\"version\":\"1.0\"}},\"pages\":[{{\"id\":\"page_1\",\"title\":{},\"pageTimings\":{{\"onContentLoad\":{:.2},\"onLoad\":{:.2}}}}}],\"entries\":{}}}}}",
            escape_json_str(&self.url),
            self.dom_interactive_ms,
            self.load_ms,
            entries
        )
    }
}

/// Resolves the persistent `aero.log` path (`$AERO_LOG_PATH` or `$HOME/.aero_browser/aero.log`).
#[cfg(feature = "std")]
pub fn default_aero_log_path() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("AERO_LOG_PATH") {
        let trimmed = p.trim();
        if !trimmed.is_empty() {
            return std::path::PathBuf::from(trimmed);
        }
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_else(|_| ".".to_owned());
    std::path::PathBuf::from(home)
        .join(".aero_browser")
        .join("aero.log")
}

/// Appends diagnostic issues to `aero.log` (best-effort, non-fatal if disk is read-only).
#[cfg(feature = "std")]
pub fn append_issues_to_log(path: &std::path::Path, issues: &[BrowserIssue]) {
    if issues.is_empty() {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        for issue in issues {
            let _ = writeln!(f, "{}", issue.format_log_line());
        }
    }
}

/// Appends structured navigation trace and boot-checklist milestones to `aero.log`.
#[cfg(feature = "std")]
pub fn append_trace_to_log(path: &std::path::Path, trace: &NavigationTrace) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            f,
            "[TRACE] url={} html={:.1}ms css={:.1}ms js={:.1}ms total={:.1}ms resources={}",
            trace.url,
            trace.html_fetch_ms,
            trace.css_fetch_ms,
            trace.js_init_ms,
            trace.total_ready_ms,
            trace.resources.len()
        );
        for (step, ok, detail) in &trace.boot_checklist {
            let _ = writeln!(
                f,
                "[BOOT] {}={} ({})",
                step,
                if *ok { "OK" } else { "PENDING" },
                detail
            );
        }
    }
}
