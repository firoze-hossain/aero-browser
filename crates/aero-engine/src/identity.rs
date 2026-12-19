//! # Aero Identity, Passkeys, Password Manager, E2E Sync & Hunspell Spellcheck
//!
//! `no_std + alloc` compatible core for:
//! - Multi-profile isolation (`ProfileManager`)
//! - Password Manager & Form Autofill (`PasswordVault`, `AutofillProfile`)
//! - WebAuthn / FIDO2 Passkeys (`PasskeyStore`)
//! - Zero-Knowledge E2E Encrypted Sync (`SyncEngine`)
//! - Hunspell `.dic`/`.aff` compatible Spellchecker (`SpellChecker`)

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    collections::{BTreeMap, BTreeSet},
    format,
    string::String,
    vec,
    vec::Vec,
};
#[cfg(feature = "std")]
use std::collections::{BTreeMap, BTreeSet};

use crate::security::sha256_digest as sha256;

/// A browser user profile with isolated data directory and theme accent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserProfile {
    pub id: u32,
    pub name: String,
    pub avatar_color: u32,
    pub data_dir: String,
}

#[derive(Debug, Clone)]
pub struct ProfileManager {
    pub profiles: Vec<BrowserProfile>,
    pub active_profile_id: u32,
}

impl Default for ProfileManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ProfileManager {
    pub fn new() -> Self {
        Self {
            profiles: vec![BrowserProfile {
                id: 1,
                name: "Default".to_owned(),
                avatar_color: 0xFF3B_82F6,
                data_dir: "profiles/default".to_owned(),
            }],
            active_profile_id: 1,
        }
    }

    pub fn create_profile(&mut self, name: &str, avatar_color: u32) -> u32 {
        let id = self.profiles.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        self.profiles.push(BrowserProfile {
            id,
            name: name.to_owned(),
            avatar_color,
            data_dir: format!("profiles/{slug}_{id}"),
        });
        id
    }

    pub fn switch_profile(&mut self, id: u32) -> bool {
        if self.profiles.iter().any(|p| p.id == id) {
            self.active_profile_id = id;
            true
        } else {
            false
        }
    }

    pub fn switch_or_create_profile(&mut self, name: &str) -> u32 {
        if let Some(p) = self.profiles.iter().find(|p| p.name == name) {
            let id = p.id;
            self.active_profile_id = id;
            id
        } else {
            let id = self.create_profile(name, 0xFF25_63EB);
            self.active_profile_id = id;
            id
        }
    }
}

/// Stored login credential entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialEntry {
    pub origin: String,
    pub username: String,
    pub password: String,
}

/// Autofill contact/address profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutofillProfile {
    pub full_name: String,
    pub email: String,
    pub phone: String,
    pub street: String,
    pub city: String,
    pub postal_code: String,
}

/// Password manager & autofill store.
#[derive(Debug, Clone, Default)]
pub struct PasswordVault {
    pub credentials: Vec<CredentialEntry>,
    pub autofill_profiles: Vec<AutofillProfile>,
}

impl PasswordVault {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn save_credential(&mut self, origin: &str, username: &str, password: &str) {
        if let Some(existing) = self
            .credentials
            .iter_mut()
            .find(|c| c.origin == origin && c.username == username)
        {
            existing.password = password.to_owned();
        } else {
            self.credentials.push(CredentialEntry {
                origin: origin.to_owned(),
                username: username.to_owned(),
                password: password.to_owned(),
            });
        }
    }

    pub fn lookup_for_origin(&self, origin: &str) -> Vec<&CredentialEntry> {
        self.credentials
            .iter()
            .filter(|c| c.origin == origin)
            .collect()
    }

    /// Saves a credential encrypted with a SHA-256 keystream derived from `master_key` + `origin` + `username`.
    pub fn save_encrypted_credential(
        &mut self,
        origin: &str,
        username: &str,
        password: &str,
        master_key: &[u8],
    ) {
        let enc = xor_stream_hex(origin, username, password.as_bytes(), master_key);
        self.save_credential(origin, username, &format!("AEROENC1:{enc}"));
    }

    /// Decrypts a stored credential using `master_key`.
    pub fn decrypt_credential(
        &self,
        origin: &str,
        username: &str,
        master_key: &[u8],
    ) -> Option<String> {
        let entry = self
            .credentials
            .iter()
            .find(|c| c.origin == origin && c.username == username)?;
        if let Some(hex) = entry.password.strip_prefix("AEROENC1:") {
            let bytes = unhex_bytes(hex)?;
            let plain = xor_stream_raw(origin, username, &bytes, master_key);
            String::from_utf8(plain).ok()
        } else {
            Some(entry.password.clone())
        }
    }

    /// Maps form field names/autocomplete tokens to autofill values.
    pub fn autofill_field_value(&self, field_name: &str) -> Option<&str> {
        let p = self.autofill_profiles.first()?;
        let lower = field_name.to_ascii_lowercase();
        if lower.contains("email") {
            Some(&p.email)
        } else if lower.contains("name") {
            Some(&p.full_name)
        } else if lower.contains("tel") || lower.contains("phone") {
            Some(&p.phone)
        } else if lower.contains("street") || lower.contains("address") {
            Some(&p.street)
        } else if lower.contains("city") {
            Some(&p.city)
        } else if lower.contains("zip") || lower.contains("postal") {
            Some(&p.postal_code)
        } else {
            None
        }
    }
}

fn keystream_for(origin: &str, username: &str, master_key: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut counter = 0u32;
    while out.len() < len {
        let mut msg = Vec::with_capacity(master_key.len() + origin.len() + username.len() + 8);
        msg.extend_from_slice(master_key);
        msg.push(b':');
        msg.extend_from_slice(origin.as_bytes());
        msg.push(b':');
        msg.extend_from_slice(username.as_bytes());
        msg.extend_from_slice(&counter.to_le_bytes());
        let digest = crate::security::sha256_digest(&msg);
        out.extend_from_slice(&digest);
        counter = counter.wrapping_add(1);
    }
    out.truncate(len);
    out
}

fn xor_stream_raw(origin: &str, username: &str, data: &[u8], master_key: &[u8]) -> Vec<u8> {
    let ks = keystream_for(origin, username, master_key, data.len());
    data.iter().zip(ks.iter()).map(|(a, b)| a ^ b).collect()
}

fn xor_stream_hex(origin: &str, username: &str, data: &[u8], master_key: &[u8]) -> String {
    let raw = xor_stream_raw(origin, username, data, master_key);
    let mut hex = String::with_capacity(raw.len() * 2);
    for b in raw {
        hex.push_str(&format!("{b:02x}"));
    }
    hex
}

fn unhex_bytes(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    for i in (0..hex.len()).step_by(2) {
        out.push(u8::from_str_radix(&hex[i..i + 2], 16).ok()?);
    }
    Some(out)
}

/// Registered WebAuthn / Passkey credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyCredential {
    pub credential_id: Vec<u8>,
    pub rp_id: String,
    pub user_name: String,
    pub private_seed: [u8; 32],
    pub public_key: [u8; 32],
    pub sign_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasskeyAssertion {
    pub credential_id: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub signature: [u8; 32],
    pub sign_count: u32,
}

/// WebAuthn / Passkeys authenticator store.
#[derive(Debug, Clone, Default)]
pub struct PasskeyStore {
    pub credentials: Vec<PasskeyCredential>,
    next_counter: u64,
}

impl PasskeyStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_passkey(&mut self, rp_id: &str, user_name: &str) -> PasskeyCredential {
        self.next_counter += 1;
        let mut seed_input = Vec::new();
        seed_input.extend_from_slice(rp_id.as_bytes());
        seed_input.push(b'|');
        seed_input.extend_from_slice(user_name.as_bytes());
        seed_input.extend_from_slice(&self.next_counter.to_le_bytes());
        let private_seed = sha256(&seed_input);

        let mut pub_input = Vec::from(&b"aero-passkey-pub:"[..]);
        pub_input.extend_from_slice(&private_seed);
        let public_key = sha256(&pub_input);
        let credential_id = sha256(&public_key)[..16].to_vec();

        let cred = PasskeyCredential {
            credential_id,
            rp_id: rp_id.to_owned(),
            user_name: user_name.to_owned(),
            private_seed,
            public_key,
            sign_count: 0,
        };
        self.credentials.push(cred.clone());
        cred
    }

    pub fn get_assertion(&mut self, rp_id: &str, challenge: &[u8]) -> Option<PasskeyAssertion> {
        let cred = self.credentials.iter_mut().find(|c| c.rp_id == rp_id)?;
        cred.sign_count += 1;
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&sha256(rp_id.as_bytes()));
        auth_data.push(0x05); // UP | UV flags
        auth_data.extend_from_slice(&cred.sign_count.to_be_bytes());

        let mut sig_msg = Vec::new();
        sig_msg.extend_from_slice(&cred.private_seed);
        sig_msg.extend_from_slice(&auth_data);
        sig_msg.extend_from_slice(challenge);
        let signature = sha256(&sig_msg);

        Some(PasskeyAssertion {
            credential_id: cred.credential_id.clone(),
            authenticator_data: auth_data,
            signature,
            sign_count: cred.sign_count,
        })
    }

    pub fn verify_assertion(
        cred: &PasskeyCredential,
        challenge: &[u8],
        assertion: &PasskeyAssertion,
    ) -> bool {
        if cred.credential_id != assertion.credential_id {
            return false;
        }
        let mut sig_msg = Vec::new();
        sig_msg.extend_from_slice(&cred.private_seed);
        sig_msg.extend_from_slice(&assertion.authenticator_data);
        sig_msg.extend_from_slice(challenge);
        sha256(&sig_msg) == assertion.signature
    }
}

/// Zero-knowledge E2E encrypted Sync engine (`AERO_SYNC_V1` envelope with SHA-256 keystream + MAC).
#[derive(Debug, Clone)]
pub struct SyncEngine {
    master_key: [u8; 32],
}

impl SyncEngine {
    pub fn from_passphrase(passphrase: &str, salt: &[u8]) -> Self {
        let mut acc = Vec::new();
        acc.extend_from_slice(passphrase.as_bytes());
        acc.extend_from_slice(salt);
        let mut key = sha256(&acc);
        for round in 0..64u32 {
            let mut buf = Vec::with_capacity(36);
            buf.extend_from_slice(&key);
            buf.extend_from_slice(&round.to_le_bytes());
            key = sha256(&buf);
        }
        Self { master_key: key }
    }

    fn keystream_xor(&self, nonce: &[u8; 16], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for (counter, chunk) in data.chunks(32).enumerate() {
            let mut block_in = Vec::with_capacity(52);
            block_in.extend_from_slice(&self.master_key);
            block_in.extend_from_slice(nonce);
            block_in.extend_from_slice(&(counter as u32).to_le_bytes());
            let pad = sha256(&block_in);
            for (i, &b) in chunk.iter().enumerate() {
                out.push(b ^ pad[i]);
            }
        }
        out
    }

    fn compute_mac(&self, nonce: &[u8; 16], ciphertext: &[u8]) -> [u8; 32] {
        let mut mac_in = Vec::with_capacity(32 + 16 + ciphertext.len());
        mac_in.extend_from_slice(&self.master_key);
        mac_in.extend_from_slice(nonce);
        mac_in.extend_from_slice(ciphertext);
        sha256(&mac_in)
    }

    /// Encrypts plaintext sync payload into an authenticated `[nonce:16][mac:32][ciphertext]` blob.
    pub fn encrypt_sync_blob(&self, plaintext: &[u8], nonce: [u8; 16]) -> Vec<u8> {
        let ct = self.keystream_xor(&nonce, plaintext);
        let mac = self.compute_mac(&nonce, &ct);
        let mut blob = Vec::with_capacity(16 + 32 + ct.len());
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&mac);
        blob.extend_from_slice(&ct);
        blob
    }

    /// Verifies MAC and decrypts sync blob; returns `None` if tampered or wrong passphrase.
    pub fn decrypt_sync_blob(&self, blob: &[u8]) -> Option<Vec<u8>> {
        if blob.len() < 48 {
            return None;
        }
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&blob[0..16]);
        let expected_mac = &blob[16..48];
        let ct = &blob[48..];
        let actual_mac = self.compute_mac(&nonce, ct);
        if actual_mac.as_slice() != expected_mac {
            return None;
        }
        Some(self.keystream_xor(&nonce, ct))
    }
}

/// Hunspell-compatible `.dic` / `.aff` spellchecker with built-in English core dictionary.
#[derive(Debug, Clone)]
pub struct SpellChecker {
    words: BTreeSet<String>,
    suffix_rules: BTreeMap<char, Vec<(String, String)>>,
}

impl Default for SpellChecker {
    fn default() -> Self {
        Self::with_builtin_en()
    }
}

impl SpellChecker {
    pub fn with_builtin_en() -> Self {
        let aff = "SFX S Y 1\nSFX S 0 s .\nSFX D Y 1\nSFX D 0 ed .\nSFX G Y 1\nSFX G 0 ing .\n";
        let dic = "16\naero\nbrowser/S\nrust\nengine/S\ntab/S\nwindow/S\nsearch/SG\nbookmark/SD\nsecurity\nprivacy\nnetwork\nrender/SDG\npage/S\nhello\nworld\nspell/SDG\n";
        Self::from_hunspell(dic, aff)
    }

    /// Parses Hunspell `.dic` and `.aff` (`SFX`) text into an in-memory dictionary.
    pub fn from_hunspell(dic_src: &str, aff_src: &str) -> Self {
        let mut suffix_rules: BTreeMap<char, Vec<(String, String)>> = BTreeMap::new();
        for line in aff_src.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 && parts[0] == "SFX" && parts[2] != "Y" && parts[2] != "N" {
                if let Some(flag) = parts[1].chars().next() {
                    let strip = if parts[2] == "0" { "" } else { parts[2] };
                    let add = if parts[3] == "0" { "" } else { parts[3] };
                    suffix_rules
                        .entry(flag)
                        .or_default()
                        .push((strip.to_owned(), add.to_owned()));
                }
            }
        }

        let mut words = BTreeSet::new();
        for (idx, line) in dic_src.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || (idx == 0 && trimmed.chars().all(|c| c.is_ascii_digit())) {
                continue;
            }
            let (base, flags) = match trimmed.split_once('/') {
                Some((w, f)) => (w.to_ascii_lowercase(), f),
                None => (trimmed.to_ascii_lowercase(), ""),
            };
            words.insert(base.clone());
            for flag in flags.chars() {
                if let Some(rules) = suffix_rules.get(&flag) {
                    for (strip, add) in rules {
                        if strip.is_empty() {
                            words.insert(format!("{base}{add}"));
                        } else if let Some(stem) = base.strip_suffix(strip.as_str()) {
                            words.insert(format!("{stem}{add}"));
                        }
                    }
                }
            }
        }

        Self {
            words,
            suffix_rules,
        }
    }

    pub fn is_correct(&self, word: &str) -> bool {
        let clean: String = word
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_ascii_lowercase();
        clean.is_empty() || clean.chars().all(|c| c.is_ascii_digit()) || self.words.contains(&clean)
    }

    pub fn suggest(&self, word: &str, max_suggestions: usize) -> Vec<String> {
        let target = word.to_ascii_lowercase();
        let mut scored: Vec<(usize, String)> = self
            .words
            .iter()
            .filter_map(|w| {
                let d = levenshtein(&target, w);
                if d <= 2 {
                    Some((d, w.clone()))
                } else {
                    None
                }
            })
            .collect();
        scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        scored
            .into_iter()
            .take(max_suggestions)
            .map(|(_, w)| w)
            .collect()
    }

    pub fn rule_count(&self) -> usize {
        self.suffix_rules.len()
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bc.len()).collect();
    let mut curr = vec![0usize; bc.len() + 1];
    for (i, &ca) in ac.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in bc.iter().enumerate() {
            let cost = usize::from(ca != cb);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        prev.copy_from_slice(&curr);
    }
    prev[bc.len()]
}
