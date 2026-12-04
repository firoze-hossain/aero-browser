//! Data Loss Prevention (DLP) enforcement & Enterprise Audit Logging (`no_std + alloc`).

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use crate::policy::PolicyCatalog;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DlpDecision {
    Allow,
    Block { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    pub seq: u64,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub allowed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct AuditLog {
    pub events: Vec<AuditEvent>,
    next_seq: u64,
}

impl AuditLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, actor: &str, action: &str, target: &str, allowed: bool, detail: &str) {
        self.next_seq += 1;
        self.events.push(AuditEvent {
            seq: self.next_seq,
            actor: actor.to_owned(),
            action: action.to_owned(),
            target: target.to_owned(),
            allowed,
            detail: detail.to_owned(),
        });
    }

    pub fn export_jsonl(&self) -> String {
        let mut out = String::new();
        for ev in &self.events {
            out.push_str(&format!(
                "{{\"seq\":{},\"actor\":\"{}\",\"action\":\"{}\",\"target\":\"{}\",\"allowed\":{},\"detail\":\"{}\"}}\n",
                ev.seq,
                ev.actor.replace('"', "\\\""),
                ev.action.replace('"', "\\\""),
                ev.target.replace('"', "\\\""),
                ev.allowed,
                ev.detail.replace('"', "\\\"")
            ));
        }
        out
    }
}

/// Evaluates enterprise DLP restrictions against `PolicyCatalog` and logs audit events.
#[derive(Debug, Clone, Default)]
pub struct DlpEnforcer;

impl DlpEnforcer {
    fn origin_restricted(policies: &PolicyCatalog, list_key: &str, url: &str) -> bool {
        policies
            .get(list_key)
            .and_then(|v| v.as_list())
            .is_some_and(|list| list.iter().any(|pat| url.contains(pat.as_str())))
    }

    pub fn check_clipboard_copy(
        policies: &PolicyCatalog,
        audit: &mut AuditLog,
        url: &str,
    ) -> DlpDecision {
        let global_ok = policies.get_bool("ClipboardCopyAllowed", true);
        let site_blocked = Self::origin_restricted(policies, "DlpRestrictedClipboardOrigins", url);
        if !global_ok || site_blocked {
            let reason = "Clipboard copy blocked by enterprise DLP policy".to_owned();
            audit.record("user", "clipboard_copy", url, false, &reason);
            DlpDecision::Block { reason }
        } else {
            audit.record("user", "clipboard_copy", url, true, "allowed");
            DlpDecision::Allow
        }
    }

    pub fn check_print(policies: &PolicyCatalog, audit: &mut AuditLog, url: &str) -> DlpDecision {
        let global_ok = policies.get_bool("PrintingEnabled", true);
        let site_blocked = Self::origin_restricted(policies, "DlpRestrictedPrintOrigins", url);
        if !global_ok || site_blocked {
            let reason = "Printing blocked by enterprise DLP policy".to_owned();
            audit.record("user", "print", url, false, &reason);
            DlpDecision::Block { reason }
        } else {
            audit.record("user", "print", url, true, "allowed");
            DlpDecision::Allow
        }
    }

    pub fn check_upload(
        policies: &PolicyCatalog,
        audit: &mut AuditLog,
        url: &str,
        size_bytes: usize,
    ) -> DlpDecision {
        let global_ok = policies.get_bool("FileUploadAllowed", true);
        let site_blocked = Self::origin_restricted(policies, "DlpRestrictedUploadOrigins", url);
        let max_bytes = policies
            .get("MaxUploadSizeMb")
            .and_then(|v| v.as_int())
            .unwrap_or(256) as usize
            * 1024
            * 1024;
        if !global_ok || site_blocked || size_bytes > max_bytes {
            let reason = "File upload blocked by enterprise DLP policy".to_owned();
            audit.record("user", "file_upload", url, false, &reason);
            DlpDecision::Block { reason }
        } else {
            audit.record("user", "file_upload", url, true, "allowed");
            DlpDecision::Allow
        }
    }

    pub fn check_screenshot(
        policies: &PolicyCatalog,
        audit: &mut AuditLog,
        url: &str,
    ) -> DlpDecision {
        let global_ok = policies.get_bool("ScreenshotAllowed", true);
        let site_blocked = Self::origin_restricted(policies, "DlpRestrictedScreenshotOrigins", url);
        if !global_ok || site_blocked {
            let reason = "Screenshot blocked by enterprise DLP policy".to_owned();
            audit.record("user", "screenshot", url, false, &reason);
            DlpDecision::Block { reason }
        } else {
            audit.record("user", "screenshot", url, true, "allowed");
            DlpDecision::Allow
        }
    }
}
