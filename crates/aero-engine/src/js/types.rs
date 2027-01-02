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

/// Unregisters an MSE `SourceBuffer` pipeline by handle id.
pub fn unregister_mse_pipeline(id: u64) {
    if let Some(map) = MSE_PIPELINES.get() {
        if let Ok(mut guard) = map.lock() {
            guard.remove(&id);
        }
    }
}

/// Appends a media segment to a registered `MseMediaPipeline`, returning
/// `(decoded_video_frames, decoded_audio_chunks, latest_width, latest_height)`.
pub fn append_mse_pipeline(id: u64, bytes: &[u8]) -> (usize, usize, u32, u32) {
    let Some(map) = MSE_PIPELINES.get() else {
        return (0, 0, 0, 0);
    };
    let Ok(mut guard) = map.lock() else {
        return (0, 0, 0, 0);
    };
    let Some(pipe) = guard.get_mut(&id) else {
        return (0, 0, 0, 0);
    };
    let (v, a) = pipe.append_segment(bytes);
    let (w, h) = pipe
        .buffered_video_frames
        .last()
        .map(|(_, f)| (f.width, f.height))
        .unwrap_or((0, 0));
    (v, a, w, h)
}

/// Removes buffered frames in `[start_ms, end_ms)` from a registered `MseMediaPipeline`.
pub fn remove_mse_range(id: u64, start_ms: u64, end_ms: u64) {
    if let Some(map) = MSE_PIPELINES.get() {
        if let Ok(mut guard) = map.lock() {
            if let Some(pipe) = guard.get_mut(&id) {
                pipe.remove_range_ms(start_ms, end_ms);
            }
        }
    }
}

/// Updates the mime type of a registered `MseMediaPipeline` (`SourceBuffer.changeType`).
pub fn change_mse_type(id: u64, mime: &str) {
    if let Some(map) = MSE_PIPELINES.get() {
        if let Ok(mut guard) = map.lock() {
            if let Some(pipe) = guard.get_mut(&id) {
                pipe.change_type(mime);
            }
        }
    }
}

/// Returns the `(min_pts_sec, max_pts_sec)` buffered range of a registered `MseMediaPipeline`.
pub fn buffered_mse_range(id: u64) -> Option<(f64, f64)> {
    let map = MSE_PIPELINES.get()?;
    let guard = map.lock().ok()?;
    let pipe = guard.get(&id)?;
    let mut min_ms: Option<u64> = None;
    let mut max_ms: Option<u64> = None;
    for &(pts, _) in &pipe.buffered_video_frames {
        min_ms = Some(min_ms.map_or(pts, |m| m.min(pts)));
        max_ms = Some(max_ms.map_or(pts, |m| m.max(pts)));
    }
    for &(pts, _) in &pipe.buffered_audio_pcm_s16le {
        min_ms = Some(min_ms.map_or(pts, |m| m.min(pts)));
        max_ms = Some(max_ms.map_or(pts, |m| m.max(pts)));
    }
    let s = min_ms? as f64 / 1000.0;
    let e = (max_ms? as f64 / 1000.0).max(s + 0.04);
    Some((s, e))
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
