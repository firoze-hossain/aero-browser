//! # Aero Enterprise (`aero-enterprise`)
//!
//! `no_std + alloc` core with `std` OS policy loading for:
//! - 200+ managed enterprise policies (Linux JSON, macOS `.mobileconfig`, Windows GPO/ADMX)
//! - Data Loss Prevention (DLP) & Audit Logging
//! - Enterprise SSO (SAML 2.0, OIDC JWT, SPNEGO/Kerberos/NTLM, Client Certs)
//! - Signed differential auto-updater with staged rollout & rollback

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

pub mod dlp;
pub mod policy;
pub mod sso;
pub mod updater;

pub use dlp::{AuditEvent, AuditLog, DlpDecision, DlpEnforcer};
pub use policy::{PolicyCatalog, PolicyEntry, PolicySource, PolicyValue};
pub use sso::{
    build_oidc_authorize_url, build_spnego_negotiate_token, parse_id_token_claims,
    parse_saml_response, select_client_cert_for_origin, ClientCertRule, OidcConfig, SamlAssertion,
};
pub use updater::{
    apply_differential_patch, staged_rollout_eligible, verify_update_signature, UpdateManifest,
    UpdateState,
};
