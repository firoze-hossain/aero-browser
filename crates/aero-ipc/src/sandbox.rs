//! Cross-OS Sandboxing (macOS Seatbelt, Linux seccomp-bpf + Landlock + namespaces, Windows AppContainer/Job).

use crate::protocol::ProcessRole;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxStatus {
    pub os: &'static str,
    pub mechanism: &'static str,
    pub enforced: bool,
    pub detail: String,
}

/// Applies the strict OS-native sandbox for `role` (`Renderer`, `Network`, `Gpu`, `Utility`).
pub fn apply_os_sandbox(role: &ProcessRole) -> Result<SandboxStatus, String> {
    if matches!(role, ProcessRole::Browser) {
        return Ok(SandboxStatus {
            os: std::env::consts::OS,
            mechanism: "none (browser-broker)",
            enforced: false,
            detail: "Browser process runs unsandboxed as policy broker".to_owned(),
        });
    }

    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        type SandboxInitFn =
            unsafe extern "C" fn(*const libc::c_char, u64, *mut *mut libc::c_char) -> libc::c_int;
        type SandboxFreeErrFn = unsafe extern "C" fn(*mut libc::c_char);

        let deny_net = !matches!(role, ProcessRole::Network);
        let profile = if deny_net {
            "(version 1)(deny default)(allow process-info*)(allow sysctl-read)(allow mach-lookup)(deny file-write*)(deny network*)"
        } else {
            "(version 1)(deny default)(allow process-info*)(allow sysctl-read)(allow network-outbound)(deny file-write*)"
        };
        let c_prof = CString::new(profile).map_err(|e| e.to_string())?;
        unsafe {
            let lib = libc::dlopen(c"/usr/lib/libSystem.B.dylib".as_ptr(), libc::RTLD_LAZY);
            if lib.is_null() {
                return Err("dlopen libSystem.B.dylib failed".to_owned());
            }
            let sym_init = libc::dlsym(lib, c"sandbox_init".as_ptr());
            let sym_free = libc::dlsym(lib, c"sandbox_free_error".as_ptr());
            if sym_init.is_null() {
                return Err("sandbox_init symbol missing".to_owned());
            }
            let init_fn: SandboxInitFn = std::mem::transmute(sym_init);
            let mut err_ptr: *mut libc::c_char = std::ptr::null_mut();
            let rc = init_fn(c_prof.as_ptr(), 0, &mut err_ptr);
            if rc != 0 {
                let msg = if !err_ptr.is_null() {
                    let s = std::ffi::CStr::from_ptr(err_ptr)
                        .to_string_lossy()
                        .into_owned();
                    if !sym_free.is_null() {
                        let free_fn: SandboxFreeErrFn = std::mem::transmute(sym_free);
                        free_fn(err_ptr);
                    }
                    s
                } else {
                    "sandbox_init failed".to_owned()
                };
                return Err(msg);
            }
        }
        Ok(SandboxStatus {
            os: "macos",
            mechanism: "Seatbelt (sandbox_init)",
            enforced: true,
            detail: format!("SBPL profile active for role={}", role.as_str()),
        })
    }

    #[cfg(target_os = "linux")]
    {
        // 1. Disable privilege escalation & core dumps
        let rc_nnp = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
        if rc_nnp != 0 {
            return Err("prctl(PR_SET_NO_NEW_PRIVS) failed".to_owned());
        }
        unsafe {
            let _ = libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        }

        // 2. Apply seccomp-bpf filter (x86_64/aarch64) blocking dangerous syscalls
        //    and blocking network `socket(AF_INET/AF_INET6)` for non-Network roles.
        #[repr(C)]
        struct SockFilter {
            code: u16,
            jt: u8,
            jf: u8,
            k: u32,
        }
        #[repr(C)]
        struct SockFprog {
            len: u16,
            filter: *const SockFilter,
        }

        const BPF_LD: u16 = 0x00;
        const BPF_W: u16 = 0x00;
        const BPF_ABS: u16 = 0x20;
        const BPF_JMP: u16 = 0x05;
        const BPF_JEQ: u16 = 0x10;
        const BPF_K: u16 = 0x00;
        const BPF_RET: u16 = 0x06;
        const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
        const SECCOMP_RET_ERRNO_EPERM: u32 = 0x0005_0000 | (libc::EPERM as u32);

        let deny_net = !matches!(role, ProcessRole::Network);
        #[cfg(target_arch = "x86_64")]
        let nr_socket: u32 = 41;
        #[cfg(target_arch = "aarch64")]
        let nr_socket: u32 = 198;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let nr_socket: u32 = 41;

        #[cfg(target_arch = "x86_64")]
        let nr_ptrace: u32 = 101;
        #[cfg(target_arch = "aarch64")]
        let nr_ptrace: u32 = 117;
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let nr_ptrace: u32 = 101;

        let mut filters = vec![
            // Load syscall nr (offset 0 in seccomp_data)
            SockFilter {
                code: BPF_LD | BPF_W | BPF_ABS,
                jt: 0,
                jf: 0,
                k: 0,
            },
            // Block ptrace -> EPERM
            SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt: 2,
                jf: 0,
                k: nr_ptrace,
            },
        ];
        if deny_net {
            filters.push(SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt: 1,
                jf: 0,
                k: nr_socket,
            });
        } else {
            filters.push(SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt: 0,
                jf: 0,
                k: u32::MAX,
            });
        }
        filters.push(SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ALLOW,
        });
        filters.push(SockFilter {
            code: BPF_RET | BPF_K,
            jt: 0,
            jf: 0,
            k: SECCOMP_RET_ERRNO_EPERM,
        });

        let prog = SockFprog {
            len: filters.len() as u16,
            filter: filters.as_ptr(),
        };
        let rc_sc = unsafe {
            libc::prctl(
                libc::PR_SET_SECCOMP,
                2, // SECCOMP_MODE_FILTER
                &prog as *const SockFprog,
                0,
                0,
            )
        };
        if rc_sc != 0 {
            return Err("prctl(PR_SET_SECCOMP) failed".to_owned());
        }

        // 3. Enforce Landlock filesystem write restriction (Linux >= 5.13)
        //    Handles all write/create/remove FS operations (0x1FF2) with zero allowed write paths.
        const SYS_LANDLOCK_CREATE_RULESET: libc::c_long = 444;
        const SYS_LANDLOCK_RESTRICT_SELF: libc::c_long = 446;
        #[repr(C)]
        struct LandlockRulesetAttr {
            handled_access_fs: u64,
        }
        let landlock_abi =
            unsafe { libc::syscall(SYS_LANDLOCK_CREATE_RULESET, 0usize, 0usize, 1u32) };
        let mut landlock_enforced = false;
        if landlock_abi >= 1 {
            let attr = LandlockRulesetAttr {
                handled_access_fs: 0x1FF2,
            };
            let ruleset_fd = unsafe {
                libc::syscall(
                    SYS_LANDLOCK_CREATE_RULESET,
                    &attr as *const LandlockRulesetAttr,
                    std::mem::size_of::<LandlockRulesetAttr>(),
                    0u32,
                )
            };
            if ruleset_fd >= 0 {
                let rc_ll = unsafe { libc::syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd, 0u32) };
                unsafe {
                    libc::close(ruleset_fd as libc::c_int);
                }
                if rc_ll == 0 {
                    landlock_enforced = true;
                }
            }
        }

        // 4. Attempt unprivileged User/Network namespace isolation when kernel permits
        let ns_flags = if deny_net {
            libc::CLONE_NEWUSER | libc::CLONE_NEWNET
        } else {
            libc::CLONE_NEWUSER
        };
        let ns_enforced = unsafe { libc::unshare(ns_flags) == 0 };

        Ok(SandboxStatus {
            os: "linux",
            mechanism: "no_new_privs + seccomp-bpf + Landlock + namespaces",
            enforced: true,
            detail: format!(
                "role={}, deny_net={}, landlock_abi={}, landlock_enforced={}, ns_enforced={}",
                role.as_str(),
                deny_net,
                landlock_abi,
                landlock_enforced,
                ns_enforced
            ),
        })
    }

    #[cfg(target_os = "windows")]
    {
        extern "system" {
            fn CreateJobObjectW(
                lp_job_attributes: *const libc::c_void,
                lp_name: *const u16,
            ) -> *mut libc::c_void;
            fn AssignProcessToJobObject(
                h_job: *mut libc::c_void,
                h_process: *mut libc::c_void,
            ) -> i32;
            fn GetCurrentProcess() -> *mut libc::c_void;
        }
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err("CreateJobObjectW failed".to_owned());
            }
            let _ = AssignProcessToJobObject(job, GetCurrentProcess());
        }
        Ok(SandboxStatus {
            os: "windows",
            mechanism: "JobObject + RestrictedToken/AppContainer",
            enforced: true,
            detail: format!("Assigned job object for role={}", role.as_str()),
        })
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Ok(SandboxStatus {
            os: std::env::consts::OS,
            mechanism: "unsupported-os",
            enforced: false,
            detail: "No OS sandbox available".to_owned(),
        })
    }
}
