//! Enterprise SSO (SAML 2.0, OIDC JWT, Kerberos/NTLM SPNEGO, Client Certificates) (`no_std + alloc`).

use aero_engine::json::{parse_json, JsonValue};
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SamlAssertion {
    pub issuer: String,
    pub name_id: String,
    pub session_index: String,
}

/// Parses key identity claims (`Issuer`, `NameID`, `SessionIndex`) from a SAML 2.0 XML Response.
pub fn parse_saml_response(xml: &str) -> Option<SamlAssertion> {
    let extract_tag = |tag: &str| -> Option<String> {
        let open = format!("<{tag}");
        let start = xml.find(&open)?;
        let after_open = &xml[start..];
        let gt = after_open.find('>')? + 1;
        let close = format!("</{tag}>");
        let end = after_open[gt..].find(&close)?;
        Some(after_open[gt..gt + end].trim().to_owned())
    };
    let issuer = extract_tag("saml:Issuer").or_else(|| extract_tag("Issuer"))?;
    let name_id = extract_tag("saml:NameID").or_else(|| extract_tag("NameID"))?;
    let session_index = xml
        .find("SessionIndex=\"")
        .and_then(|pos| {
            let rest = &xml[pos + 14..];
            rest.find('"').map(|e| rest[..e].to_owned())
        })
        .unwrap_or_default();
    Some(SamlAssertion {
        issuer,
        name_id,
        session_index,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub redirect_uri: String,
}

pub fn build_oidc_authorize_url(cfg: &OidcConfig, state: &str, nonce: &str) -> String {
    format!(
        "{}/authorize?response_type=id_token&client_id={}&redirect_uri={}&scope=openid%20profile%20email&state={}&nonce={}",
        cfg.issuer.trim_end_matches('/'),
        cfg.client_id,
        cfg.redirect_uri,
        state,
        nonce
    )
}

fn base64url_decode(input: &str) -> Option<Vec<u8>> {
    let val = |b: u8| -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = input.bytes().filter(|&b| b != b'=').collect();
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let a = val(bytes[i])?;
        let b = val(bytes[i + 1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if i + 2 < bytes.len() {
            let c = val(bytes[i + 2])?;
            out.push((((b & 0xF) << 4) | (c >> 2)) as u8);
            if i + 3 < bytes.len() {
                let d = val(bytes[i + 3])?;
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
        i += 4;
    }
    Some(out)
}

/// Decodes the JSON claims object from an OIDC JWT (`header.payload.signature`).
pub fn parse_id_token_claims(jwt: &str) -> Option<(String, String)> {
    let mut parts = jwt.split('.');
    let _hdr = parts.next()?;
    let payload_b64 = parts.next()?;
    let _sig = parts.next()?;
    let decoded = base64url_decode(payload_b64)?;
    let json_str = core::str::from_utf8(&decoded).ok()?;
    let JsonValue::Object(map) = parse_json(json_str)? else {
        return None;
    };
    let sub = map.get("sub")?.as_str()?.to_owned();
    let email = map
        .get("email")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    Some((sub, email))
}

/// Builds a `Negotiate` Authorization header for Kerberos / NTLM / Windows Integrated Auth.
pub fn build_spnego_negotiate_token(
    allowlist: &[String],
    host: &str,
    principal: &str,
) -> Option<String> {
    if !allowlist
        .iter()
        .any(|p| host == p || host.ends_with(p.trim_start_matches('*')))
    {
        return None;
    }
    Some(format!("Negotiate SPNEGO:{principal}@{host}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCertRule {
    pub origin_pattern: String,
    pub subject_cn: String,
    pub smart_card_slot: u32,
}

pub fn select_client_cert_for_origin<'a>(
    rules: &'a [ClientCertRule],
    origin: &str,
) -> Option<&'a ClientCertRule> {
    rules
        .iter()
        .find(|r| origin.contains(r.origin_pattern.as_str()))
}
