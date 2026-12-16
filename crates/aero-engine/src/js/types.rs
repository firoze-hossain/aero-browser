//! Shared, `boa_engine`-free JavaScript runtime types and process-wide registries.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Binary-safe HTTP response returned by [`SharedHttpFn`].
#[derive(Debug, Clone)]
pub struct HttpFetchResponse {
    pub status: u16,
    pub final_url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpFetchResponse {
    pub fn bytes(
        final_url: impl Into<String>,
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Self {
        Self {
            status,
            final_url: final_url.into(),
            headers,
            body,
        }
    }

    pub fn text(
        final_url: impl Into<String>,
        status: u16,
        headers: Vec<(String, String)>,
        body: impl Into<String>,
    ) -> Self {
        Self::bytes(final_url, status, headers, body.into().into_bytes())
    }
}

pub type SharedHttpFn = Arc<
    dyn Fn(&str, &str, Option<&[u8]>, &[(String, String)]) -> Option<HttpFetchResponse>
        + Send
        + Sync,
>;

pub type SharedCookieJar = Arc<Mutex<crate::net::CookieJar>>;

fn ephemeral_storage_store() -> &'static Mutex<crate::shields::EphemeralStoragePartition> {
    static EPHEMERAL_STORAGE: OnceLock<Mutex<crate::shields::EphemeralStoragePartition>> =
        OnceLock::new();
    EPHEMERAL_STORAGE.get_or_init(|| Mutex::new(crate::shields::EphemeralStoragePartition::new()))
}

/// Clears third-party ephemeral storage associated with `top_site` (e.g. on private tab close).
pub fn clear_ephemeral_storage_for_site(top_site: &str) {
    if let Ok(mut eph) = ephemeral_storage_store().lock() {
        eph.clear_site(top_site);
    }
}

/// Clears all third-party ephemeral storage partitions across sessions.
pub fn clear_all_ephemeral_storage() {
    if let Ok(mut eph) = ephemeral_storage_store().lock() {
        eph.clear_session();
    }
}

// Shared MSE-to-Decoder Pipeline registry so `aero-ui` can blit decoded MSE video frames
// from active `SourceBuffer` instances directly into the browser viewport.
static MSE_PIPELINES: OnceLock<Mutex<HashMap<u64, crate::media::MseMediaPipeline>>> =
    OnceLock::new();
static MSE_NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Registers an MSE `SourceBuffer` pipeline and returns its unique handle id.
pub fn register_mse_pipeline(pipe: crate::media::MseMediaPipeline) -> u64 {
    let id = MSE_NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let map = MSE_PIPELINES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut guard) = map.lock() {
        guard.insert(id, pipe);
    }
    id
}

/// Returns the latest decoded `(width, height, argb_pixels)` video frame at `target_ms`
/// from any active MSE `SourceBuffer` pipeline.
pub fn latest_mse_video_frame(target_ms: u64) -> Option<(u32, u32, Vec<u32>)> {
    let map = MSE_PIPELINES.get()?;
    let guard = map.lock().ok()?;
    for pipe in guard.values() {
        if let Some(frame) = pipe.frame_at_ms(target_ms) {
            return Some((frame.width, frame.height, frame.argb.clone()));
        }
    }
    None
}

/// Returns the number of currently registered MSE `SourceBuffer` pipelines.
pub fn active_mse_pipeline_count() -> usize {
    MSE_PIPELINES
        .get()
        .and_then(|m| m.lock().ok().map(|g| g.len()))
        .unwrap_or(0)
}
