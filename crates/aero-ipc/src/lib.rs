//! # Aero Multi-Process IPC, Site Isolation & OS Sandboxing (`aero-ipc`)
//!
//! `no_std + alloc` core (shared-memory ring + binary IPC protocol + site isolation + watchdog)
//! with `std` OS process supervision and cross-OS sandboxing (Seatbelt / seccomp-bpf+Landlock / AppContainer).

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod protocol;
pub mod ring;
#[cfg(feature = "std")]
pub mod sandbox;
pub mod site_isolation;
#[cfg(feature = "std")]
pub mod supervisor;

pub use protocol::{IpcMessage, ProcessRole};
#[cfg(all(feature = "std", unix))]
pub use ring::OsSharedMemoryRing;
pub use ring::SharedMemoryRing;
pub use site_isolation::{
    enforce_site_lock, site_key_for_url, tab_crashed_html, tab_oom_html, OopifAssignment,
    OopifRouter, RendererMemoryBudget, RendererWatchdog, SiteIsolationManager,
    SiteIsolationViolation,
};
