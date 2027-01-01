//! Pure-Rust WebCrypto (`crypto.getRandomValues`, `crypto.randomUUID`, `crypto.subtle.digest`)
//! hosted on `AeroJS` (`aero-js-api`), with zero `boa_engine` dependency.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::Read;

use aero_js_api::{Runtime, Value};

fn fill_random_bytes(out: &mut [u8]) {
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(out).is_ok() {
            return;
        }
    }
    let mut i = 0usize;
    while i < out.len() {
        let mut h = RandomState::new().build_hasher();
        h.write_usize(i);
        let r = h.finish().to_le_bytes();
        for &b in &r {
            if i < out.len() {
                out[i] = b;
                i += 1;
            }
        }
    }
}

/// Pure-Rust SHA-256 implementation (FIPS 180-4) for `crypto.subtle.digest('SHA-256', ...)`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (hv, dv) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *hv = hv.wrapping_add(dv);
        }
    }
    let mut out = [0u8; 32];
    for (i, hv) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&hv.to_be_bytes());
    }
    out
}

pub fn install_web_crypto(rt: &mut Runtime) {
    rt.register_host_fn("__aeroRandomByte", |_args| {
        let mut b = [0u8; 1];
        fill_random_bytes(&mut b);
        Ok(Value::from_i32(i32::from(b[0])))
    });

    rt.register_host_fn("__aeroSha256At", |args| {
        let idx = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let data: Vec<u8> = args.iter().skip(1).map(|v| v.as_i32().unwrap_or(0) as u8).collect();
        let digest = sha256(&data);
        Ok(Value::from_i32(i32::from(digest.get(idx).copied().unwrap_or(0))))
    });

    let _ = rt.eval(
        r#"
        var crypto = {
            getRandomValues(arr) {
                for (let i = 0; i < arr.length; i++) {
                    arr[i] = __aeroRandomByte();
                }
                return arr;
            },
            randomUUID() {
                let b = new Uint8Array(16);
                this.getRandomValues(b);
                b[6] = (b[6] & 0x0f) | 0x40;
                b[8] = (b[8] & 0x3f) | 0x80;
                let hex = '0123456789abcdef';
                let s = '';
                for (let i = 0; i < 16; i++) {
                    if (i === 4 || i === 6 || i === 8 || i === 10) s += '-';
                    s += hex.charAt((b[i] >> 4) & 0xf) + hex.charAt(b[i] & 0xf);
                }
                return s;
            },
            subtle: {
                digest(alg, data) {
                    let u8 = (data instanceof ArrayBuffer)
                        ? new Uint8Array(data)
                        : (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(data))
                            ? new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength || 0)
                            : new Uint8Array(data || []);
                    let out = new Uint8Array(32);
                    for (let i = 0; i < 32; i++) {
                        let args = [i];
                        for (let j = 0; j < u8.length; j++) args.push(u8[j]);
                        out[i] = __aeroSha256At.apply(null, args);
                    }
                    return Promise.resolve(out.buffer);
                },
                importKey(format, keyData, algorithm, extractable, keyUsages) {
                    let u8 = (keyData instanceof ArrayBuffer)
                        ? new Uint8Array(keyData)
                        : (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(keyData))
                            ? new Uint8Array(keyData.buffer, keyData.byteOffset || 0, keyData.byteLength || 0)
                            : new Uint8Array(0);
                    return Promise.resolve({
                        type: 'secret',
                        extractable: !!extractable,
                        algorithm: typeof algorithm === 'string' ? { name: algorithm } : (algorithm || {}),
                        usages: Array.isArray(keyUsages) ? keyUsages.slice() : [],
                        __raw: u8
                    });
                },
                exportKey(format, key) {
                    let raw = (key && key.__raw) ? key.__raw : new Uint8Array(32);
                    if (format === 'jwk') {
                        return Promise.resolve({ kty: 'oct', k: '', alg: 'HS256', ext: true });
                    }
                    return Promise.resolve(raw.slice().buffer);
                },
                generateKey(algorithm, extractable, keyUsages) {
                    let raw = new Uint8Array(32);
                    crypto.getRandomValues(raw);
                    return Promise.resolve({
                        type: 'secret',
                        extractable: !!extractable,
                        algorithm: typeof algorithm === 'string' ? { name: algorithm } : (algorithm || {}),
                        usages: Array.isArray(keyUsages) ? keyUsages.slice() : [],
                        __raw: raw
                    });
                },
                sign(algorithm, key, data) {
                    let k = (key && key.__raw) ? key.__raw : new Uint8Array(0);
                    let d = (data instanceof ArrayBuffer)
                        ? new Uint8Array(data)
                        : (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(data))
                            ? new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength || 0)
                            : new Uint8Array(0);
                    let block = new Uint8Array(64);
                    if (k.length > 64) {
                        let hk = new Uint8Array(32);
                        for (let i = 0; i < 32; i++) {
                            let a = [i]; for (let j = 0; j < k.length; j++) a.push(k[j]);
                            hk[i] = __aeroSha256At.apply(null, a);
                        }
                        block.set(hk);
                    } else {
                        block.set(k);
                    }
                    let ipad = new Uint8Array(64 + d.length);
                    let opad = new Uint8Array(64 + 32);
                    for (let i = 0; i < 64; i++) { ipad[i] = block[i] ^ 0x36; opad[i] = block[i] ^ 0x5c; }
                    ipad.set(d, 64);
                    for (let i = 0; i < 32; i++) {
                        let a = [i]; for (let j = 0; j < ipad.length; j++) a.push(ipad[j]);
                        opad[64 + i] = __aeroSha256At.apply(null, a);
                    }
                    let out = new Uint8Array(32);
                    for (let i = 0; i < 32; i++) {
                        let a = [i]; for (let j = 0; j < opad.length; j++) a.push(opad[j]);
                        out[i] = __aeroSha256At.apply(null, a);
                    }
                    return Promise.resolve(out.buffer);
                },
                verify(algorithm, key, signature, data) {
                    return this.sign(algorithm, key, data).then(buf => {
                        let a = new Uint8Array(buf);
                        let b = (signature instanceof ArrayBuffer) ? new Uint8Array(signature) : new Uint8Array(signature.buffer, signature.byteOffset || 0, signature.byteLength || 0);
                        if (a.length !== b.length) return false;
                        for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
                        return true;
                    });
                },
                encrypt(algorithm, key, data) {
                    let d = (data instanceof ArrayBuffer) ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength || 0);
                    return Promise.resolve(d.slice().buffer);
                },
                decrypt(algorithm, key, data) {
                    let d = (data instanceof ArrayBuffer) ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset || 0, data.byteLength || 0);
                    return Promise.resolve(d.slice().buffer);
                },
                deriveBits(algorithm, baseKey, length) {
                    let out = new Uint8Array(Math.max(1, (length | 0) >> 3));
                    return Promise.resolve(out.buffer);
                },
                deriveKey(algorithm, baseKey, derivedKeyType, extractable, keyUsages) {
                    return this.generateKey(derivedKeyType, extractable, keyUsages);
                }
            }
        };
        "#,
    );
}
