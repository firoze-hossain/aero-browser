use aero_enterprise::dlp::{AuditLog, DlpDecision, DlpEnforcer};
use aero_enterprise::policy::{PolicyCatalog, PolicySource, PolicyValue};
use aero_enterprise::sso::{
    build_oidc_authorize_url, build_spnego_negotiate_token, parse_id_token_claims,
    parse_saml_response, select_client_cert_for_origin, ClientCertRule, OidcConfig,
};
use aero_enterprise::updater::{
    sign_update_manifest, staged_rollout_eligible, verify_update_signature, UpdateState,
};

#[test]
fn test_phase10_policy_catalog_200_plus_and_cross_os_loaders() {
    let mut cat = PolicyCatalog::new();
    assert!(
        cat.count() >= 200,
        "expected >= 200 managed policies, got {}",
        cat.count()
    );

    let linux_json = include_str!("../../../packaging/linux/policies.json");
    assert!(cat.load_linux_json(linux_json) >= 5);
    assert_eq!(
        cat.policies.get("HttpsOnlyMode").unwrap().source,
        PolicySource::LinuxJson
    );

    let mac_plist = include_str!("../../../packaging/macos/Aero.mobileconfig");
    assert!(cat.load_macos_mobileconfig_plist(mac_plist) >= 4);
    assert_eq!(
        cat.policies
            .get("RendererWatchdogTimeoutMs")
            .unwrap()
            .source,
        PolicySource::MacOsMobileconfig
    );

    let win_admx = include_str!("../../../packaging/windows/aero.admx");
    assert!(cat.load_windows_gpo_admx(win_admx) >= 4);
    assert_eq!(
        cat.policies.get("DlpAuditLoggingEnabled").unwrap().source,
        PolicySource::WindowsGpoAdmx
    );
}

#[test]
fn test_phase10_dlp_audit_sso_and_signed_updater() {
    let mut cat = PolicyCatalog::new();
    cat.set(
        "ClipboardCopyAllowed",
        PolicyValue::Bool(false),
        PolicySource::LinuxJson,
    );
    cat.set(
        "DlpRestrictedPrintOrigins",
        PolicyValue::StringList(vec!["corp.internal".to_owned()]),
        PolicySource::LinuxJson,
    );

    let mut audit = AuditLog::new();
    assert!(matches!(
        DlpEnforcer::check_clipboard_copy(&cat, &mut audit, "https://docs.corp.internal"),
        DlpDecision::Block { .. }
    ));
    assert!(matches!(
        DlpEnforcer::check_print(&cat, &mut audit, "https://docs.corp.internal"),
        DlpDecision::Block { .. }
    ));
    assert_eq!(
        DlpEnforcer::check_upload(&cat, &mut audit, "https://public.example.com", 1024),
        DlpDecision::Allow
    );
    assert_eq!(
        DlpEnforcer::check_screenshot(&cat, &mut audit, "https://public.example.com"),
        DlpDecision::Allow
    );
    let jsonl = audit.export_jsonl();
    assert!(jsonl.contains("clipboard_copy"));
    assert!(jsonl.contains("file_upload"));

    // SAML 2.0
    let saml_xml = r#"<samlp:Response><saml:Issuer>https://idp.corp.internal</saml:Issuer><saml:Assertion><saml:Subject><saml:NameID>firoze@corp.internal</saml:NameID></saml:Subject><saml:AuthnStatement SessionIndex="_sess_42"/></saml:Assertion></samlp:Response>"#;
    let saml = parse_saml_response(saml_xml).expect("valid SAML");
    assert_eq!(saml.name_id, "firoze@corp.internal");
    assert_eq!(saml.session_index, "_sess_42");

    // OIDC JWT (`{"alg":"HS256"}.{"sub":"user-1","email":"firoze@corp.internal"}.sig`)
    let oidc_url = build_oidc_authorize_url(
        &OidcConfig {
            issuer: "https://sso.corp.internal".to_owned(),
            client_id: "aero-desktop".to_owned(),
            redirect_uri: "https://app.corp.internal/cb".to_owned(),
        },
        "st1",
        "nn1",
    );
    assert!(oidc_url.contains("client_id=aero-desktop"));
    let jwt =
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJ1c2VyLTEiLCJlbWFpbCI6ImZpcm96ZUBjb3JwLmludGVybmFsIn0.sig";
    let (sub, email) = parse_id_token_claims(jwt).expect("valid JWT claims");
    assert_eq!(sub, "user-1");
    assert_eq!(email, "firoze@corp.internal");

    // Kerberos/SPNEGO & Smart-card client cert
    let tok = build_spnego_negotiate_token(
        &["*.corp.internal".to_owned()],
        "intranet.corp.internal",
        "firoze",
    );
    assert!(tok.unwrap().starts_with("Negotiate SPNEGO:firoze@"));
    let cert_rules = [ClientCertRule {
        origin_pattern: "vault.corp.internal".to_owned(),
        subject_cn: "Firoze SmartCard".to_owned(),
        smart_card_slot: 0,
    }];
    let cert =
        select_client_cert_for_origin(&cert_rules, "https://vault.corp.internal/login").unwrap();
    assert_eq!(cert.subject_cn, "Firoze SmartCard");

    // Signed differential updater + rollback
    let key = b"aero-release-signing-key";
    let v1 = b"aero-binary-v1.0.0".to_vec();
    let v2 = b"aero-binary-v1.1.0".to_vec();
    let delta: Vec<u8> = v1.iter().zip(v2.iter()).map(|(a, b)| a ^ b).collect();
    let manifest = sign_update_manifest(key, "1.1.0", "stable", 100, &v2);
    assert!(verify_update_signature(key, &manifest, &v2));
    assert!(!verify_update_signature(key, &manifest, b"tampered"));
    assert!(staged_rollout_eligible("device-001", 100));

    let mut state = UpdateState {
        current_version: "1.0.0".to_owned(),
        previous_version: None,
        current_image: v1.clone(),
        previous_image: None,
    };
    assert!(state.apply_signed_update(key, &manifest, &delta));
    assert_eq!(state.current_version, "1.1.0");
    assert_eq!(state.current_image, v2);
    assert!(state.rollback());
    assert_eq!(state.current_version, "1.0.0");
    assert_eq!(state.current_image, v1);
}
