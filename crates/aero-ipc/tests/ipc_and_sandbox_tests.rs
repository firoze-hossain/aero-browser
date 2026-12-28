use aero_ipc::protocol::{IpcMessage, ProcessRole};
use aero_ipc::ring::SharedMemoryRing;
use aero_ipc::site_isolation::{
    site_key_for_url, tab_crashed_html, OopifRouter, RendererWatchdog, SiteIsolationManager,
};
use aero_ipc::supervisor::{ChildProcessHandle, ProcessSupervisor};
use std::process::{Command, Stdio};

#[test]
fn test_shared_memory_ring_and_protocol_roundtrip() {
    let mut ring = SharedMemoryRing::new(1024);
    let msgs = vec![
        IpcMessage::Ping(42),
        IpcMessage::Navigate {
            tab_id: 7,
            url: "https://example.com/path".to_owned(),
        },
        IpcMessage::NavigationReady {
            tab_id: 7,
            title: "Example Domain".to_owned(),
            html_len: 1256,
        },
        IpcMessage::RenderFrame {
            tab_id: 7,
            width: 1200,
            height: 780,
            frame_seq: 99,
        },
        IpcMessage::NetworkFetch {
            req_id: 3,
            url: "https://api.example.com/data.json".to_owned(),
        },
        IpcMessage::NetworkResponse {
            req_id: 3,
            status: 200,
            body: b"{\"ok\":true}".to_vec(),
        },
        IpcMessage::CrashReport {
            pid: 9999,
            reason: "SIGKILL".to_owned(),
        },
        IpcMessage::Shutdown,
    ];

    for m in &msgs {
        assert!(ring.try_push_frame(&m.encode()));
    }
    for expected in &msgs {
        let raw = ring.try_pop_frame().expect("frame present");
        let decoded = IpcMessage::decode(&raw).expect("valid decode");
        assert_eq!(&decoded, expected);
    }
    assert!(ring.try_pop_frame().is_none());
}

#[test]
fn test_site_isolation_oopif_watchdog_and_crash_page() {
    assert_eq!(
        site_key_for_url("https://sub.example.com/a"),
        "https://example.com"
    );
    assert_eq!(site_key_for_url("https://other.org/b"), "https://other.org");
    assert_eq!(site_key_for_url("about:newtab"), "about://internal");

    let mut iso = SiteIsolationManager::new();
    let (r1, s1) = iso.assign_tab(1, "https://app.example.com/home");
    let (r2, s2) = iso.assign_tab(2, "https://docs.example.com/guide");
    let (r3, s3) = iso.assign_tab(3, "https://evil.org/phish");
    assert_eq!(s1, s2);
    assert_eq!(r1, r2); // same-site tabs share site-locked renderer
    assert_ne!(s1, s3);
    assert_ne!(r1, r3); // cross-site tabs are strictly isolated

    let mut oopif = OopifRouter::new();
    let same = oopif.route_iframe(
        &mut iso,
        1,
        "https://app.example.com/home",
        "https://cdn.example.com/widget",
    );
    assert!(!same.is_out_of_process);
    assert_eq!(same.renderer_id, r1);

    let cross = oopif.route_iframe(
        &mut iso,
        1,
        "https://app.example.com/home",
        "https://payments.stripe.com/checkout",
    );
    assert!(cross.is_out_of_process);
    assert_ne!(cross.renderer_id, r1);

    let mut wd = RendererWatchdog::new(5000);
    wd.record_heartbeat(r1, 1000);
    wd.record_heartbeat(r3, 5500);
    assert_eq!(wd.hung_renderers(6500), vec![r1]);

    let affected = iso.mark_renderer_crashed(r3);
    assert_eq!(affected, vec![3]);
    let html = tab_crashed_html("Evil", "https://evil.org/phish", "Renderer SIGKILL");
    assert!(html.contains("Aw, Snap! This tab crashed"));
    assert!(html.contains("https://evil.org/phish"));
}

#[test]
fn test_real_os_child_kill_crash_isolation() {
    let mut supervisor = ProcessSupervisor::new(5000);
    let (r1, _) = supervisor
        .isolation
        .assign_tab(1, "https://alpha.example.com");
    let (r2, _) = supervisor
        .isolation
        .assign_tab(2, "https://beta.example.org");
    assert_ne!(r1, r2);

    // Spawn two real isolated OS child processes
    let spawn_sleeper = || {
        #[cfg(windows)]
        {
            Command::new("cmd")
                .args(["/C", "ping -n 10 127.0.0.1 >nul"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
        }
        #[cfg(not(windows))]
        {
            Command::new("sleep")
                .arg("10")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
        }
    };
    let child_a = spawn_sleeper().expect("spawn child A");
    let child_b = spawn_sleeper().expect("spawn child B");

    supervisor.children.push(ChildProcessHandle {
        renderer_id: r1,
        role: ProcessRole::Renderer {
            site_key: "https://alpha.example.com".to_owned(),
        },
        child: child_a,
    });
    supervisor.children.push(ChildProcessHandle {
        renderer_id: r2,
        role: ProcessRole::Renderer {
            site_key: "https://beta.example.org".to_owned(),
        },
        child: child_b,
    });

    // Kill child A (simulates kill -9 / SIGKILL)
    supervisor.children[0].kill_process().expect("kill child A");
    let _ = supervisor.children[0].child.wait();

    // Child A is dead, Child B remains alive and unaffected!
    assert!(!supervisor.children[0].is_alive());
    assert!(supervisor.children[1].is_alive());

    // Cleanup Child B
    let _ = supervisor.children[1].kill_process();
    let _ = supervisor.children[1].child.wait();
}

#[cfg(target_os = "linux")]
#[test]
fn test_os_shared_memory_ring_across_processes() {
    use aero_ipc::OsSharedMemoryRing;
    let shm_name = format!("/aero_shm_test_{}", std::process::id());
    let ring = OsSharedMemoryRing::create(&shm_name, 4096).expect("create POSIX shm ring");
    let expected = IpcMessage::NavigationReady {
        tab_id: 12,
        title: "Cross-Process SHM".to_owned(),
        html_len: 4096,
    };

    unsafe {
        let pid = libc::fork();
        assert!(pid >= 0, "fork failed");
        if pid == 0 {
            let child_ring = match OsSharedMemoryRing::open(&shm_name) {
                Ok(r) => r,
                Err(_) => libc::_exit(2),
            };
            if !child_ring.try_push_frame(&expected.encode()) {
                libc::_exit(3);
            }
            libc::_exit(0);
        } else {
            let mut status: libc::c_int = 0;
            let waited = libc::waitpid(pid, &mut status, 0);
            assert_eq!(waited, pid);
            assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0);
            let raw = ring.try_pop_frame().expect("frame pushed by child process");
            let decoded = IpcMessage::decode(&raw).expect("valid IPC message");
            assert_eq!(decoded, expected);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_sandbox_seccomp_and_landlock_enforcement() {
    unsafe {
        let pid = libc::fork();
        assert!(pid >= 0, "fork failed");
        if pid == 0 {
            let role = ProcessRole::Renderer {
                site_key: "https://example.com".to_owned(),
            };
            let status = match aero_ipc::sandbox::apply_os_sandbox(&role) {
                Ok(s) => s,
                Err(_) => libc::_exit(2),
            };
            if !status.enforced {
                libc::_exit(3);
            }
            // 1. Seccomp-BPF must deny AF_INET socket creation with EPERM
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            if fd != -1 {
                libc::close(fd);
                libc::_exit(4);
            }
            if *libc::__errno_location() != libc::EPERM {
                libc::_exit(5);
            }
            // 2. Seccomp-BPF must deny ptrace with EPERM
            let pt = libc::ptrace(libc::PTRACE_TRACEME, 0, 0, 0);
            if pt != -1 || *libc::__errno_location() != libc::EPERM {
                libc::_exit(6);
            }
            // 3. When Landlock is enforced by the kernel, filesystem writes must be denied with EACCES
            if status.detail.contains("landlock_enforced=true") {
                let path = c"/tmp/aero_landlock_denied_write";
                let wfd = libc::open(path.as_ptr(), libc::O_WRONLY | libc::O_CREAT, 0o600);
                if wfd != -1 {
                    libc::close(wfd);
                    libc::_exit(7);
                }
                if *libc::__errno_location() != libc::EACCES {
                    libc::_exit(8);
                }
            }
            libc::_exit(0);
        } else {
            let mut status: libc::c_int = 0;
            let waited = libc::waitpid(pid, &mut status, 0);
            assert_eq!(waited, pid);
            assert!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
                "sandboxed child failed enforcement check (status={status})"
            );
        }
    }
}

#[test]
fn test_site_lock_enforcement_and_userinfo_spoof_prevention() {
    use aero_ipc::{enforce_site_lock, site_key_for_url};

    assert_eq!(
        site_key_for_url("https://good.com:80@evil.com/login"),
        "https://evil.com"
    );
    assert!(enforce_site_lock("https://example.com", "https://sub.example.com/app").is_ok());
    assert!(enforce_site_lock("https://example.com", "about:blank").is_ok());
    assert!(enforce_site_lock("https://example.com", "https://good.com:80@evil.com").is_err());
    assert!(enforce_site_lock("https://example.com", "https://other.org/api").is_err());
    assert!(enforce_site_lock("https://example.com", "javascript:alert(1)").is_err());
    assert!(enforce_site_lock("https://example.com", "file:///etc/passwd").is_err());
}

#[test]
fn test_renderer_memory_budget_and_oom_recovery() {
    use aero_ipc::{tab_oom_html, RendererMemoryBudget};

    let mut budget = RendererMemoryBudget::new(256 * 1024 * 1024);
    assert!(!budget.record_usage(1, 128 * 1024 * 1024));
    assert!(budget.record_usage(1, 300 * 1024 * 1024));
    let html = tab_oom_html("Heavy App", "https://heavy.example.com", 300 * 1024 * 1024, 256 * 1024 * 1024);
    assert!(html.contains("Out of Memory (OOM)"));
    assert!(html.contains("300 MiB"));
    assert!(html.contains("256 MiB"));
    budget.remove_renderer(1);
    assert!(budget.get_usage(1).is_none());
}

#[cfg(target_os = "linux")]
#[test]
fn test_linux_rlimit_and_execve_seccomp_hardening() {
    unsafe {
        let pid = libc::fork();
        assert!(pid >= 0, "fork failed");
        if pid == 0 {
            let role = ProcessRole::Renderer {
                site_key: "https://locked.example.com".to_owned(),
            };
            let limits = aero_ipc::sandbox::ResourceLimits {
                max_address_space_bytes: 512 * 1024 * 1024,
                max_open_fds: 128,
                disable_core_dumps: true,
                deny_execve: true,
            };
            let status = match aero_ipc::sandbox::apply_os_sandbox_with_limits(&role, &limits) {
                Ok(s) => s,
                Err(_) => libc::_exit(2),
            };
            if !status.enforced || !status.detail.contains("blocked_syscalls=") {
                libc::_exit(3);
            }
            let mut rlim_core = libc::rlimit {
                rlim_cur: 99,
                rlim_max: 99,
            };
            if libc::getrlimit(libc::RLIMIT_CORE, &mut rlim_core) != 0 || rlim_core.rlim_cur != 0 {
                libc::_exit(4);
            }
            let bin = c"/bin/true";
            let argv = [bin.as_ptr(), std::ptr::null()];
            let envp = [std::ptr::null()];
            let rc = libc::execve(bin.as_ptr(), argv.as_ptr(), envp.as_ptr());
            if rc != -1 || *libc::__errno_location() != libc::EPERM {
                libc::_exit(5);
            }
            libc::_exit(0);
        } else {
            let mut status: libc::c_int = 0;
            let waited = libc::waitpid(pid, &mut status, 0);
            assert_eq!(waited, pid);
            assert!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
                "rlimit + execve seccomp check failed (status={status})"
            );
        }
    }
}

#[test]
fn fuzz_ipc_decode_and_site_isolation() {
    use aero_ipc::{enforce_site_lock, site_key_for_url};

    let mut state: u64 = 0x5EED_CAFE_BABE_1234;
    let mut next_u64 = || -> u64 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    for i in 0..5000 {
        let len = (next_u64() % 256) as usize;
        let mut buf = Vec::with_capacity(len);
        for _ in 0..len {
            buf.push((next_u64() & 0xff) as u8);
        }
        if let Some(msg) = IpcMessage::decode(&buf) {
            let reencoded = msg.encode();
            assert_eq!(IpcMessage::decode(&reencoded), Some(msg));
        }

        let s = String::from_utf8_lossy(&buf);
        let url = match i % 5 {
            0 => format!("https://{s}/path"),
            1 => format!("https://good.com@{s}/x"),
            2 => format!("javascript:{s}"),
            3 => format!("http://127.0.0.1:8080/{s}"),
            _ => s.into_owned(),
        };
        let _ = site_key_for_url(&url);
        let _ = enforce_site_lock("https://example.com", &url);
    }
}

#[test]
fn test_day9_brokered_storage_clipboard_gpu_and_dlp() {
    use aero_ipc::supervisor::ProcessSupervisor;

    // 1. Clipboard IPC encode/decode roundtrip
    let cw = IpcMessage::ClipboardWrite {
        req_id: 7,
        site_key: "github.com".to_owned(),
        text: "copied-snippet".to_owned(),
    };
    assert_eq!(IpcMessage::decode(&cw.encode()), Some(cw.clone()));

    let mut sup = ProcessSupervisor::new(5000);
    let (r_gh, _) = sup.isolation.assign_tab(1, "https://github.com/firoze-hossain");
    let (r_yt, _) = sup.isolation.assign_tab(2, "https://youtube.com/watch?v=1");
    assert_ne!(r_gh, r_yt);

    // 2. Same-site storage write/read succeeds; cross-site storage access is denied by SiteLock
    let sw = IpcMessage::StorageWrite {
        req_id: 1,
        site_key: "github.com".to_owned(),
        key: "theme".to_owned(),
        value: "dark".to_owned(),
    };
    assert_eq!(
        sup.handle_brokered_request(r_gh, &sw, true, false),
        Some(IpcMessage::StorageResponse {
            req_id: 1,
            value: Some("dark".to_owned()),
            allowed: true,
        })
    );
    let sr_cross = IpcMessage::StorageRead {
        req_id: 2,
        site_key: "github.com".to_owned(),
        key: "theme".to_owned(),
    };
    assert_eq!(
        sup.handle_brokered_request(r_yt, &sr_cross, true, false),
        Some(IpcMessage::StorageResponse {
            req_id: 2,
            value: None,
            allowed: false,
        })
    );

    // 3. Clipboard DLP enforcement & SiteLock
    assert_eq!(
        sup.handle_brokered_request(r_gh, &cw, true, false),
        Some(IpcMessage::ClipboardResponse {
            req_id: 7,
            text: Some("copied-snippet".to_owned()),
            allowed: true,
        })
    );
    let cr_dlp = IpcMessage::ClipboardRead {
        req_id: 8,
        site_key: "github.com".to_owned(),
    };
    assert_eq!(
        sup.handle_brokered_request(r_gh, &cr_dlp, true, true),
        Some(IpcMessage::ClipboardResponse {
            req_id: 8,
            text: None,
            allowed: false,
        })
    );

    // 4. GPU frame submission ack
    let gpu = IpcMessage::GpuSubmitFrame {
        tab_id: 1,
        width: 1280,
        height: 720,
        shm_bytes: 1280 * 720 * 4,
    };
    assert_eq!(
        sup.handle_brokered_request(r_gh, &gpu, true, false),
        Some(IpcMessage::GpuFrameAck {
            tab_id: 1,
            presented: true,
        })
    );

    // 5. OOM isolation on renderer r_yt leaves r_gh unaffected
    sup.memory_budget.set_limit(r_yt, 1024);
    let oom = sup.enforce_memory_limit(r_yt, 2048);
    assert!(oom.is_some());
    assert_eq!(sup.isolation.renderer_for_tab(1), Some(r_gh));
    assert_eq!(sup.isolation.renderer_for_tab(2), None);
}

#[test]
fn step10_real_aero_subprocess_crash_isolation_and_ipc() {
    let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/release/aero");
    if !exe.exists() {
        return;
    }
    let mut c1 = std::process::Command::new(&exe)
        .args(["--aero-subprocess-role", "renderer", "--aero-site-key", "https://example.com"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn renderer 1");
    let mut c2 = std::process::Command::new(&exe)
        .args(["--aero-subprocess-role", "renderer", "--aero-site-key", "https://github.com"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn renderer 2");

    let mut in1 = c1.stdin.take().unwrap();
    let mut out1 = c1.stdout.take().unwrap();
    let mut in2 = c2.stdin.take().unwrap();
    let mut out2 = c2.stdout.take().unwrap();

    // Ping both renderers
    aero_ipc::supervisor::write_ipc_frame(&mut in1, &IpcMessage::Ping(1)).unwrap();
    assert_eq!(aero_ipc::supervisor::read_ipc_frame(&mut out1).unwrap(), Some(IpcMessage::Pong(1)));
    aero_ipc::supervisor::write_ipc_frame(&mut in2, &IpcMessage::Ping(2)).unwrap();
    assert_eq!(aero_ipc::supervisor::read_ipc_frame(&mut out2).unwrap(), Some(IpcMessage::Pong(2)));

    // Storage roundtrip in renderer 2
    aero_ipc::supervisor::write_ipc_frame(
        &mut in2,
        &IpcMessage::StorageWrite {
            req_id: 10,
            site_key: "https://github.com".into(),
            key: "k".into(),
            value: "v".into(),
        },
    ).unwrap();
    let _ = aero_ipc::supervisor::read_ipc_frame(&mut out2).unwrap();
    aero_ipc::supervisor::write_ipc_frame(
        &mut in2,
        &IpcMessage::StorageRead {
            req_id: 11,
            site_key: "https://github.com".into(),
            key: "k".into(),
        },
    ).unwrap();
    assert_eq!(
        aero_ipc::supervisor::read_ipc_frame(&mut out2).unwrap(),
        Some(IpcMessage::StorageResponse { req_id: 11, value: Some("v".into()), allowed: true })
    );

    // Crash renderer 1; renderer 2 must stay alive and responsive
    let _ = c1.kill();
    let _ = c1.wait();
    aero_ipc::supervisor::write_ipc_frame(&mut in2, &IpcMessage::Ping(3)).unwrap();
    assert_eq!(aero_ipc::supervisor::read_ipc_frame(&mut out2).unwrap(), Some(IpcMessage::Pong(3)));

    drop(in2);
    let _ = c2.kill();
    let _ = c2.wait();
}

#[test]
fn step11_real_shm_pixel_roundtrip_and_sad_tab_reload() {
    let exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/release/aero");
    if !exe.exists() {
        return;
    }

    let spawn_renderer = |_site: &str| {
        std::process::Command::new(&exe)
            .args(["--aero-subprocess-role", "renderer"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("spawn renderer")
    };

    let mut r1 = spawn_renderer("https://example.com");
    let mut in1 = r1.stdin.take().unwrap();
    let mut out1 = r1.stdout.take().unwrap();

    // Navigate and render a red-background document into mmap SHM
    aero_ipc::supervisor::write_ipc_frame(
        &mut in1,
        &IpcMessage::Navigate {
            tab_id: 1,
            url: "data:text/html,<body style=\"margin:0;background:#ff0000\"><h1>Red</h1></body>".into(),
        },
    )
    .unwrap();
    assert!(matches!(
        aero_ipc::supervisor::read_ipc_frame(&mut out1).unwrap(),
        Some(IpcMessage::NavigationReady { tab_id: 1, .. })
    ));

    aero_ipc::supervisor::write_ipc_frame(
        &mut in1,
        &IpcMessage::RenderFrame {
            tab_id: 1,
            width: 64,
            height: 64,
            frame_seq: 1,
        },
    )
    .unwrap();
    let (shm_path, shm_bytes) = match aero_ipc::supervisor::read_ipc_frame(&mut out1).unwrap() {
        Some(IpcMessage::GpuSubmitFrameShm {
            tab_id: 1,
            width: 64,
            height: 64,
            shm_path,
            shm_bytes,
        }) => (shm_path, shm_bytes),
        other => panic!("expected GpuSubmitFrameShm, got {other:?}"),
    };
    assert_eq!(shm_bytes, 64 * 64 * 4);
    let pixels = aero_ipc::supervisor::read_shm_pixels(&shm_path, 64 * 64).unwrap();
    assert_eq!(pixels[0] & 0x00ff_ffff, 0x00ff_0000, "expected red pixel from SHM, got {:#x}", pixels[0]);
    let _ = std::fs::remove_file(&shm_path);

    // kill -9 renderer 1 -> sad tab HTML -> reload in fresh renderer process
    let _ = r1.kill();
    let status = r1.wait().unwrap();
    assert!(!status.success());
    let sad_html = aero_ipc::tab_crashed_html("Example", "https://example.com/", "SIGKILL");
    assert!(sad_html.contains("Aw, Snap") || sad_html.contains("crashed") || sad_html.contains("Reload"));

    let mut r1_reload = spawn_renderer("https://example.com");
    let mut in_rel = r1_reload.stdin.take().unwrap();
    let mut out_rel = r1_reload.stdout.take().unwrap();
    aero_ipc::supervisor::write_ipc_frame(
        &mut in_rel,
        &IpcMessage::Navigate {
            tab_id: 1,
            url: "data:text/html,<body style=\"margin:0;background:#00ff00\"></body>".into(),
        },
    )
    .unwrap();
    let _ = aero_ipc::supervisor::read_ipc_frame(&mut out_rel).unwrap();
    aero_ipc::supervisor::write_ipc_frame(
        &mut in_rel,
        &IpcMessage::RenderFrame {
            tab_id: 1,
            width: 32,
            height: 32,
            frame_seq: 2,
        },
    )
    .unwrap();
    match aero_ipc::supervisor::read_ipc_frame(&mut out_rel).unwrap() {
        Some(IpcMessage::GpuSubmitFrameShm { shm_path: p2, .. }) => {
            let px2 = aero_ipc::supervisor::read_shm_pixels(&p2, 32 * 32).unwrap();
            assert_eq!(px2[0] & 0x00ff_ffff, 0x0000_ff00);
            let _ = std::fs::remove_file(&p2);
        }
        other => panic!("expected GpuSubmitFrameShm on reload, got {other:?}"),
    }
    let _ = r1_reload.kill();
    let _ = r1_reload.wait();
}
