//! WebAuthn / FIDO2 Passkeys (`navigator.credentials.create`, `navigator.credentials.get`,
//! `PublicKeyCredential`) backed by `aero_engine::identity::PasskeyStore` + disk persistence.

use std::cell::RefCell;
use std::rc::Rc;

use aero_engine::identity::PasskeyStore;
use aero_js_api::Runtime;

use crate::storage::StorageState;

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
    let clean = hex.trim();
    let mut out = Vec::with_capacity(clean.len() / 2);
    let b = clean.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if let Ok(s) = core::str::from_utf8(&b[i..i + 2])
            && let Ok(v) = u8::from_str_radix(s, 16)
        {
            out.push(v);
        }
        i += 2;
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn install_webauthn(rt: &mut Runtime, storage: Rc<RefCell<StorageState>>) {
    let store = Rc::new(RefCell::new(PasskeyStore::new()));

    // Restore persisted passkeys if present (tab-separated lines: cid|rp_id|user_hex|seed|pub|count)
    {
        let raw = storage.borrow().idb_read("__aero_webauthn_passkeys");
        let mut st = store.borrow_mut();
        for line in raw.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 6 {
                continue;
            }
            let cid = hex_to_bytes(parts[0]);
            let rp_id = parts[1].to_owned();
            let user_name = String::from_utf8_lossy(&hex_to_bytes(parts[2])).into_owned();
            let seed_vec = hex_to_bytes(parts[3]);
            let pub_vec = hex_to_bytes(parts[4]);
            let sign_count = parts[5].parse::<u32>().unwrap_or(0);
            if seed_vec.len() == 32 && pub_vec.len() == 32 {
                let mut private_seed = [0u8; 32];
                let mut public_key = [0u8; 32];
                private_seed.copy_from_slice(&seed_vec);
                public_key.copy_from_slice(&pub_vec);
                st.credentials.push(aero_engine::identity::PasskeyCredential {
                    credential_id: cid,
                    rp_id,
                    user_name,
                    private_seed,
                    public_key,
                    sign_count,
                });
            }
        }
    }

    let persist = |st: &PasskeyStore, stor: &StorageState| {
        let mut lines = Vec::with_capacity(st.credentials.len());
        for c in &st.credentials {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                bytes_to_hex(&c.credential_id),
                c.rp_id,
                bytes_to_hex(c.user_name.as_bytes()),
                bytes_to_hex(&c.private_seed),
                bytes_to_hex(&c.public_key),
                c.sign_count
            ));
        }
        stor.idb_write("__aero_webauthn_passkeys", &lines.join("\n"));
    };

    let s_create = store.clone();
    let stor_create = storage.clone();
    rt.register_host_str_fn("__aeroWebAuthnCreate", move |args| {
        let rp_id = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "localhost".to_owned());
        let user_name = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "user".to_owned());
        let mut st = s_create.borrow_mut();
        let cred = st.create_passkey(&rp_id, &user_name);
        persist(&st, &stor_create.borrow());
        Ok(format!(
            "{{\"rawIdHex\":\"{}\",\"publicKeyHex\":\"{}\",\"rpId\":\"{}\",\"userName\":\"{}\"}}",
            bytes_to_hex(&cred.credential_id),
            bytes_to_hex(&cred.public_key),
            json_escape(&cred.rp_id),
            json_escape(&cred.user_name),
        ))
    });

    let s_get = store.clone();
    let stor_get = storage.clone();
    rt.register_host_str_fn("__aeroWebAuthnGet", move |args| {
        let rp_id = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_else(|| "localhost".to_owned());
        let challenge_hex = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let challenge = hex_to_bytes(&challenge_hex);
        let mut st = s_get.borrow_mut();
        let Some(assertion) = st.get_assertion(&rp_id, &challenge) else {
            return Ok(String::from("null"));
        };
        persist(&st, &stor_get.borrow());
        Ok(format!(
            "{{\"rawIdHex\":\"{}\",\"authDataHex\":\"{}\",\"signatureHex\":\"{}\",\"signCount\":{}}}",
            bytes_to_hex(&assertion.credential_id),
            bytes_to_hex(&assertion.authenticator_data),
            bytes_to_hex(&assertion.signature),
            assertion.sign_count,
        ))
    });

    rt.eval(
        r#"
        function __aeroHexToBuf(hex) {
            let clean = ('' + (hex || '')).trim();
            let u = new Uint8Array(clean.length >> 1);
            for (let i = 0; i < u.length; i++) {
                u[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16) || 0;
            }
            return u.buffer;
        }
        function __aeroBufToHex(buf) {
            let u = (buf instanceof Uint8Array) ? buf
                : (buf instanceof ArrayBuffer) ? new Uint8Array(buf)
                : (ArrayBuffer.isView(buf)) ? new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength)
                : new Uint8Array(0);
            let h = [];
            for (let i = 0; i < u.length; i++) h.push((u[i] < 16 ? '0' : '') + u[i].toString(16));
            return h.join('');
        }
        function __aeroToB64Url(buf) {
            let u = new Uint8Array(buf);
            let bin = '';
            for (let i = 0; i < u.length; i++) bin += String.fromCharCode(u[i]);
            return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
        }

        class AuthenticatorAttestationResponse {
            constructor(clientDataJSON, attestationObject, publicKeyBuf) {
                this.clientDataJSON = clientDataJSON;
                this.attestationObject = attestationObject;
                this.__publicKey = publicKeyBuf;
            }
            getTransports() { return ['internal']; }
            getAuthenticatorData() { return this.attestationObject; }
            getPublicKey() { return this.__publicKey; }
            getPublicKeyAlgorithm() { return -7; }
        }
        class AuthenticatorAssertionResponse {
            constructor(clientDataJSON, authenticatorData, signature, userHandle) {
                this.clientDataJSON = clientDataJSON;
                this.authenticatorData = authenticatorData;
                this.signature = signature;
                this.userHandle = userHandle;
            }
        }
        class PublicKeyCredential {
            constructor(rawIdBuf, response, attachment) {
                this.rawId = rawIdBuf;
                this.id = __aeroToB64Url(rawIdBuf);
                this.type = 'public-key';
                this.authenticatorAttachment = attachment || 'platform';
                this.response = response;
            }
            getClientExtensionResults() { return {}; }
            static isUserVerifyingPlatformAuthenticatorAvailable() { return Promise.resolve(true); }
            static isConditionalMediationAvailable() { return Promise.resolve(true); }
        }
        if (typeof navigator === 'object' && navigator) {
            navigator.credentials = {
                create(opts) {
                    if (!opts || !opts.publicKey) {
                        return Promise.reject(new DOMException('NotSupportedError: publicKey required', 'NotSupportedError'));
                    }
                    let pk = opts.publicKey;
                    let rpId = (pk.rp && pk.rp.id) || (typeof location === 'object' && location && location.hostname) || 'localhost';
                    let userName = (pk.user && (pk.user.name || pk.user.displayName)) || 'user';
                    let res = JSON.parse(__aeroWebAuthnCreate(rpId, userName));
                    let rawId = __aeroHexToBuf(res.rawIdHex);
                    let pubBuf = __aeroHexToBuf(res.publicKeyHex);
                    let origin = (typeof location === 'object' && location && location.origin && location.origin !== 'null') ? location.origin : ('https://' + rpId);
                    let clientData = new TextEncoder().encode(JSON.stringify({
                        type: 'webauthn.create',
                        challenge: __aeroToB64Url(pk.challenge || new Uint8Array(16)),
                        origin: origin,
                        crossOrigin: false
                    })).buffer;
                    let attObj = pubBuf;
                    return Promise.resolve(new PublicKeyCredential(rawId, new AuthenticatorAttestationResponse(clientData, attObj, pubBuf), 'platform'));
                },
                get(opts) {
                    if (!opts || !opts.publicKey) {
                        return Promise.reject(new DOMException('NotSupportedError: publicKey required', 'NotSupportedError'));
                    }
                    let pk = opts.publicKey;
                    let rpId = pk.rpId || (typeof location === 'object' && location && location.hostname) || 'localhost';
                    let chHex = __aeroBufToHex(pk.challenge || new Uint8Array(16));
                    let raw = __aeroWebAuthnGet(rpId, chHex);
                    if (!raw || raw === 'null') {
                        return Promise.reject(new DOMException('NotAllowedError: No matching passkey credential', 'NotAllowedError'));
                    }
                    let res = JSON.parse(raw);
                    let rawId = __aeroHexToBuf(res.rawIdHex);
                    let authData = __aeroHexToBuf(res.authDataHex);
                    let sig = __aeroHexToBuf(res.signatureHex);
                    let origin = (typeof location === 'object' && location && location.origin && location.origin !== 'null') ? location.origin : ('https://' + rpId);
                    let clientData = new TextEncoder().encode(JSON.stringify({
                        type: 'webauthn.get',
                        challenge: __aeroToB64Url(pk.challenge || new Uint8Array(16)),
                        origin: origin,
                        crossOrigin: false
                    })).buffer;
                    return Promise.resolve(new PublicKeyCredential(rawId, new AuthenticatorAssertionResponse(clientData, authData, sig, null), 'platform'));
                }
            };
        }
        "#,
    )
    .expect("install_webauthn");
}
