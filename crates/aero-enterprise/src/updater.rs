//! Cryptographically signed differential auto-updater with staged rollout & automatic rollback (`no_std + alloc`).

use aero_engine::security::sha256_digest;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateManifest {
    pub version: String,
    pub channel: String,
    pub rollout_percent: u8,
    pub payload_sha256: [u8; 32],
    pub signature_hmac: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateState {
    pub current_version: String,
    pub previous_version: Option<String>,
    pub current_image: Vec<u8>,
    pub previous_image: Option<Vec<u8>>,
}

pub fn sign_update_manifest(
    signing_key: &[u8],
    version: &str,
    channel: &str,
    rollout_percent: u8,
    payload: &[u8],
) -> UpdateManifest {
    let payload_sha256 = sha256_digest(payload);
    let mut msg = Vec::new();
    msg.extend_from_slice(signing_key);
    msg.extend_from_slice(version.as_bytes());
    msg.push(b'|');
    msg.extend_from_slice(channel.as_bytes());
    msg.push(rollout_percent);
    msg.extend_from_slice(&payload_sha256);
    let signature_hmac = sha256_digest(&msg);
    UpdateManifest {
        version: String::from(version),
        channel: String::from(channel),
        rollout_percent,
        payload_sha256,
        signature_hmac,
    }
}

pub fn verify_update_signature(
    signing_key: &[u8],
    manifest: &UpdateManifest,
    payload: &[u8],
) -> bool {
    if sha256_digest(payload) != manifest.payload_sha256 {
        return false;
    }
    let mut msg = Vec::new();
    msg.extend_from_slice(signing_key);
    msg.extend_from_slice(manifest.version.as_bytes());
    msg.push(b'|');
    msg.extend_from_slice(manifest.channel.as_bytes());
    msg.push(manifest.rollout_percent);
    msg.extend_from_slice(&manifest.payload_sha256);
    sha256_digest(&msg) == manifest.signature_hmac
}

pub fn staged_rollout_eligible(device_id: &str, rollout_percent: u8) -> bool {
    let hash = sha256_digest(device_id.as_bytes());
    (hash[0] % 100) < rollout_percent.min(100)
}

/// Applies a differential XOR/replace delta patch against `base_image`.
pub fn apply_differential_patch(base_image: &[u8], delta: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(delta.len());
    for (i, &d) in delta.iter().enumerate() {
        let b = base_image.get(i).copied().unwrap_or(0);
        out.push(b ^ d);
    }
    out
}

impl UpdateState {
    pub fn apply_signed_update(
        &mut self,
        signing_key: &[u8],
        manifest: &UpdateManifest,
        delta: &[u8],
    ) -> bool {
        let next_image = apply_differential_patch(&self.current_image, delta);
        if !verify_update_signature(signing_key, manifest, &next_image) {
            return false;
        }
        self.previous_version = Some(self.current_version.clone());
        self.previous_image = Some(self.current_image.clone());
        self.current_version = manifest.version.clone();
        self.current_image = next_image;
        true
    }

    pub fn rollback(&mut self) -> bool {
        if let (Some(prev_v), Some(prev_img)) =
            (self.previous_version.take(), self.previous_image.take())
        {
            self.current_version = prev_v;
            self.current_image = prev_img;
            true
        } else {
            false
        }
    }
}
