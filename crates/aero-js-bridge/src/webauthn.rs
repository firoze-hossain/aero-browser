//! WebAuthn / FIDO2 Passkeys (`navigator.credentials.create`, `navigator.credentials.get`,
//! `PublicKeyCredential`) with real ECDSA P-256 (ES256 / COSE alg -7) keys,
//! CBOR `attestationObject`, ASN.1 DER signatures (`ring`), and disk persistence.

use std::cell::RefCell;
use std::rc::Rc;

use aero_js_api::Runtime;
use ring::rand::SystemRandom;
use ring::signature::{
    EcdsaKeyPair, KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_ASN1,
    ECDSA_P256_SHA256_ASN1_SIGNING,
};

use crate::crypto::sha256;
use crate::storage::StorageState;

#[derive(Clone)]
struct StoredPasskey {
    credential_id: Vec<u8>,
    rp_id: String,
    user_name: String,
    pkcs8_der: Vec<u8>,
    public_key_uncompressed: Vec<u8>,
    sign_count: u32,
}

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

/// Encodes a 65-byte uncompressed P-256 point (`0x04 || x(32) || y(32)`) as a COSE_Key CBOR map
/// `{1: 2 (EC2), 3: -7 (ES256), -1: 1 (P-256), -2: x, -3: y}`.
fn encode_cose_p256_key(uncompressed: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(77);
    if uncompressed.len() != 65 || uncompressed[0] != 0x04 {
        return out;
    }
    let x = &uncompressed[1..33];
    let y = &uncompressed[33..65];
    out.push(0xa5); // map(5)
    out.extend_from_slice(&[0x01, 0x02]); // 1: 2 (kty: EC2)
    out.extend_from_slice(&[0x03, 0x26]); // 3: -7 (alg: ES256)
    out.extend_from_slice(&[0x20, 0x01]); // -1: 1 (crv: P-256)
    out.extend_from_slice(&[0x21, 0x58, 0x20]); // -2: bytes(32)
    out.extend_from_slice(x);
    out.extend_from_slice(&[0x22, 0x58, 0x20]); // -3: bytes(32)
    out.extend_from_slice(y);
    out
}

/// Encodes a 65-byte uncompressed P-256 point as ASN.1 SubjectPublicKeyInfo (SPKI) DER.
fn encode_spki_p256(uncompressed: &[u8]) -> Vec<u8> {
    // SEQUENCE { SEQUENCE { OID ecPublicKey (1.2.840.10045.2.1), OID prime256v1 (1.2.840.10045.3.1.7) }, BIT STRING }
    const SPKI_HEADER: [u8; 26] = [
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
        0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
    ];
    let mut out = Vec::with_capacity(26 + uncompressed.len());
    out.extend_from_slice(&SPKI_HEADER);
    out.extend_from_slice(uncompressed);
    out
}

/// Encodes CBOR `attestationObject` (`{"fmt":"none","attStmt":{},"authData":<bytes>}`).
fn encode_cbor_attestation(auth_data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(auth_data.len() + 32);
    out.push(0xa3); // map(3)
    // "fmt": "none"
    out.extend_from_slice(&[0x63, b'f', b'm', b't', 0x64, b'n', b'o', b'n', b'e']);
    // "attStmt": {}
    out.extend_from_slice(&[0x67, b'a', b't', b't', b'S', b't', b'm', b't', 0xa0]);
    // "authData": bstr
    out.extend_from_slice(&[0x68, b'a', b'u', b't', b'h', b'D', b'a', b't', b'a']);
    if auth_data.len() < 24 {
        out.push(0x40 | (auth_data.len() as u8));
    } else if auth_data.len() <= 0xff {
        out.push(0x58);
        out.push(auth_data.len() as u8);
    } else {
        out.push(0x59);
        out.extend_from_slice(&(auth_data.len() as u16).to_be_bytes());
    }
    out.extend_from_slice(auth_data);
    out
}

/// Verifies an ASN.1 DER ECDSA P-256 signature against `spki_der` and `message`.
pub fn verify_es256_spki(spki_der: &[u8], message: &[u8], der_sig: &[u8]) -> bool {
    if spki_der.len() < 26 + 65 {
        return false;
    }
    let raw_pub = &spki_der[spki_der.len() - 65..];
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, raw_pub)
        .verify(message, der_sig)
        .is_ok()
}

pub fn install_webauthn(rt: &mut Runtime, storage: Rc<RefCell<StorageState>>) {
    let store: Rc<RefCell<Vec<StoredPasskey>>> = Rc::new(RefCell::new(Vec::new()));

    // Restore persisted P-256 passkeys (cid_hex\trp_id\tuser_hex\tpkcs8_hex\tpub_hex\tcount)
    {
        let raw = storage.borrow().idb_read("__aero_webauthn_p256");
        let mut st = store.borrow_mut();
        for line in raw.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() != 6 {
                continue;
            }
            let pkcs8 = hex_to_bytes(parts[3]);
            let pub_k = hex_to_bytes(parts[4]);
            if pkcs8.is_empty() || pub_k.len() != 65 {
                continue;
            }
            st.push(StoredPasskey {
                credential_id: hex_to_bytes(parts[0]),
                rp_id: parts[1].to_owned(),
                user_name: String::from_utf8_lossy(&hex_to_bytes(parts[2])).into_owned(),
                pkcs8_der: pkcs8,
                public_key_uncompressed: pub_k,
                sign_count: parts[5].parse::<u32>().unwrap_or(0),
            });
        }
    }

    let persist = |st: &[StoredPasskey], stor: &StorageState| {
        let mut lines = Vec::with_capacity(st.len());
        for c in st {
            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}",
                bytes_to_hex(&c.credential_id),
                c.rp_id,
                bytes_to_hex(c.user_name.as_bytes()),
                bytes_to_hex(&c.pkcs8_der),
                bytes_to_hex(&c.public_key_uncompressed),
                c.sign_count
            ));
        }
        stor.idb_write("__aero_webauthn_p256", &lines.join("\n"));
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
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng)
            .map_err(|_| String::from("WebAuthn P-256 keygen failed"))?;
        let kp = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|_| String::from("WebAuthn P-256 parse failed"))?;
        let pub_bytes = kp.public_key().as_ref().to_vec();
        let cred_id = sha256(&pub_bytes)[..16].to_vec();

        let mut auth_data = Vec::with_capacity(160);
        auth_data.extend_from_slice(&sha256(rp_id.as_bytes()));
        auth_data.push(0x45); // UP (0x01) | UV (0x04) | AT (0x40)
        auth_data.extend_from_slice(&0u32.to_be_bytes());
        auth_data.extend_from_slice(&[0u8; 16]); // AAGUID
        auth_data.extend_from_slice(&(cred_id.len() as u16).to_be_bytes());
        auth_data.extend_from_slice(&cred_id);
        auth_data.extend_from_slice(&encode_cose_p256_key(&pub_bytes));
        let att_obj = encode_cbor_attestation(&auth_data);
        let spki = encode_spki_p256(&pub_bytes);

        let mut st = s_create.borrow_mut();
        st.push(StoredPasskey {
            credential_id: cred_id.clone(),
            rp_id: rp_id.clone(),
            user_name: user_name.clone(),
            pkcs8_der: pkcs8.as_ref().to_vec(),
            public_key_uncompressed: pub_bytes,
            sign_count: 0,
        });
        persist(&st, &stor_create.borrow());

        Ok(format!(
            "{{\"rawIdHex\":\"{}\",\"spkiHex\":\"{}\",\"authDataHex\":\"{}\",\"attObjHex\":\"{}\",\"rpId\":\"{}\",\"userName\":\"{}\"}}",
            bytes_to_hex(&cred_id),
            bytes_to_hex(&spki),
            bytes_to_hex(&auth_data),
            bytes_to_hex(&att_obj),
            json_escape(&rp_id),
            json_escape(&user_name),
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
        let client_data_hex = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let client_data_bytes = hex_to_bytes(&client_data_hex);
        let client_data_hash = sha256(&client_data_bytes);

        let mut st = s_get.borrow_mut();
        let Some(cred) = st.iter_mut().rev().find(|c| c.rp_id == rp_id) else {
            return Ok(String::from("null"));
        };
        cred.sign_count += 1;
        let mut auth_data = Vec::with_capacity(37);
        auth_data.extend_from_slice(&sha256(rp_id.as_bytes()));
        auth_data.push(0x05); // UP | UV
        auth_data.extend_from_slice(&cred.sign_count.to_be_bytes());

        let mut signed_msg = Vec::with_capacity(auth_data.len() + 32);
        signed_msg.extend_from_slice(&auth_data);
        signed_msg.extend_from_slice(&client_data_hash);

        let rng = SystemRandom::new();
        let kp = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_ASN1_SIGNING,
            &cred.pkcs8_der,
            &rng,
        )
        .map_err(|_| String::from("WebAuthn P-256 sign key error"))?;
        let sig = kp
            .sign(&rng, &signed_msg)
            .map_err(|_| String::from("WebAuthn P-256 sign failed"))?;

        let raw_id_hex = bytes_to_hex(&cred.credential_id);
        let spki_hex = bytes_to_hex(&encode_spki_p256(&cred.public_key_uncompressed));
        let sign_count = cred.sign_count;
        persist(&st, &stor_get.borrow());

        Ok(format!(
            "{{\"rawIdHex\":\"{}\",\"authDataHex\":\"{}\",\"signatureHex\":\"{}\",\"spkiHex\":\"{}\",\"signCount\":{}}}",
            raw_id_hex,
            bytes_to_hex(&auth_data),
            bytes_to_hex(sig.as_ref()),
            spki_hex,
            sign_count,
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
            constructor(clientDataJSON, attestationObject, authData, spkiBuf) {
                this.clientDataJSON = clientDataJSON;
                this.attestationObject = attestationObject;
                this.__authData = authData;
                this.__spki = spkiBuf;
            }
            getTransports() { return ['internal']; }
            getAuthenticatorData() { return this.__authData; }
            getPublicKey() { return this.__spki; }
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
                    let spkiBuf = __aeroHexToBuf(res.spkiHex);
                    let authData = __aeroHexToBuf(res.authDataHex);
                    let attObj = __aeroHexToBuf(res.attObjHex);
                    let origin = (typeof location === 'object' && location && location.origin && location.origin !== 'null') ? location.origin : ('https://' + rpId);
                    let clientData = new TextEncoder().encode(JSON.stringify({
                        type: 'webauthn.create',
                        challenge: __aeroToB64Url(pk.challenge || new Uint8Array(16)),
                        origin: origin,
                        crossOrigin: false
                    })).buffer;
                    return Promise.resolve(new PublicKeyCredential(rawId, new AuthenticatorAttestationResponse(clientData, attObj, authData, spkiBuf), 'platform'));
                },
                get(opts) {
                    if (!opts || !opts.publicKey) {
                        return Promise.reject(new DOMException('NotSupportedError: publicKey required', 'NotSupportedError'));
                    }
                    let pk = opts.publicKey;
                    let rpId = pk.rpId || (typeof location === 'object' && location && location.hostname) || 'localhost';
                    let origin = (typeof location === 'object' && location && location.origin && location.origin !== 'null') ? location.origin : ('https://' + rpId);
                    let clientDataBytes = new TextEncoder().encode(JSON.stringify({
                        type: 'webauthn.get',
                        challenge: __aeroToB64Url(pk.challenge || new Uint8Array(16)),
                        origin: origin,
                        crossOrigin: false
                    }));
                    let raw = __aeroWebAuthnGet(rpId, __aeroBufToHex(clientDataBytes));
                    if (!raw || raw === 'null') {
                        return Promise.reject(new DOMException('NotAllowedError: No matching passkey credential', 'NotAllowedError'));
                    }
                    let res = JSON.parse(raw);
                    let rawId = __aeroHexToBuf(res.rawIdHex);
                    let authData = __aeroHexToBuf(res.authDataHex);
                    let sig = __aeroHexToBuf(res.signatureHex);
                    return Promise.resolve(new PublicKeyCredential(rawId, new AuthenticatorAssertionResponse(clientDataBytes.buffer, authData, sig, null), 'platform'));
                }
            };
        }
        "#,
    )
    .expect("install_webauthn");
}
