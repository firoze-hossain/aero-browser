#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Some(msg) = aero_ipc::IpcMessage::decode(data) {
        let re = msg.encode();
        assert_eq!(aero_ipc::IpcMessage::decode(&re), Some(msg));
    }
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = aero_ipc::site_key_for_url(s);
        let _ = aero_ipc::enforce_site_lock("https://example.com", s);
    }
});
