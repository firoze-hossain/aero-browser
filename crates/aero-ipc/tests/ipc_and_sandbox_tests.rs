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
    let child_a = Command::new("sleep")
        .arg("10")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn child A");
    let child_b = Command::new("sleep")
        .arg("10")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn child B");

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
fn test_linux_sandbox_seccomp_denies_network_socket() {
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
            // Seccomp-BPF must deny AF_INET socket creation with EPERM
            let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
            if fd != -1 {
                libc::close(fd);
                libc::_exit(4);
            }
            let errno = *libc::__errno_location();
            if errno != libc::EPERM {
                libc::_exit(5);
            }
            libc::_exit(0);
        } else {
            let mut status: libc::c_int = 0;
            let waited = libc::waitpid(pid, &mut status, 0);
            assert_eq!(waited, pid);
            assert!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
                "sandboxed child did not enforce seccomp EPERM (status={status})"
            );
        }
    }
}
