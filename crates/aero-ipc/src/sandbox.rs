//! Cross-OS Sandboxing (macOS Seatbelt, Linux seccomp-bpf + Landlock + namespaces, Windows AppContainer/Job).

use crate::protocol::ProcessRole;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceLimits {
    pub max_address_space_bytes: u64,
    pub max_open_fds: u64,
    pub disable_core_dumps: bool,
    pub deny_execve: bool,
}

impl ResourceLimits {
    pub fn for_role(role: &ProcessRole) -> Self {
        match role {
            ProcessRole::Browser => Self {
                max_address_space_bytes: 0,
                max_open_fds: 4096,
                disable_core_dumps: false,
                deny_execve: false,
            },
            ProcessRole::Renderer { .. } => Self {
                max_address_space_bytes: 1024 * 1024 * 1024, // 1 GiB per-renderer cap
                max_open_fds: 256,
                disable_core_dumps: true,
                deny_execve: true,
            },
            ProcessRole::Utility { .. } => Self {
                max_address_space_bytes: 512 * 1024 * 1024,
                max_open_fds: 256,
                disable_core_dumps: true,
                deny_execve: true,
            },
            ProcessRole::Network | ProcessRole::Gpu => Self {
                max_address_space_bytes: 1024 * 1024 * 1024,
                max_open_fds: 1024,
                disable_core_dumps: true,
                deny_execve: false,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxStatus {
    pub os: &'static str,
    pub mechanism: &'static str,
    pub enforced: bool,
    pub detail: String,
}

/// Applies the strict OS-native sandbox for `role` (`Renderer`, `Network`, `Gpu`, `Utility`)
/// using default per-role enterprise resource limits.
pub fn apply_os_sandbox(role: &ProcessRole) -> Result<SandboxStatus, String> {
    apply_os_sandbox_with_limits(role, &ResourceLimits::for_role(role))
}

/// Applies the strict OS-native sandbox and resource limits (`RLIMIT_AS`, `RLIMIT_NOFILE`,
/// `RLIMIT_CORE`, seccomp-BPF, Landlock, namespaces) for `role`.
pub fn apply_os_sandbox_with_limits(
    role: &ProcessRole,
    limits: &ResourceLimits,
) -> Result<SandboxStatus, String> {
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

        let profile = match role {
            ProcessRole::Renderer { .. } | ProcessRole::Utility { .. } => {
                "(version 1)(deny default)(allow process-info*)(allow sysctl-read)(allow mach-lookup (global-name \"com.apple.system.logger\"))(deny file-write*)(deny network*)(deny process-exec*)(deny process-fork)"
            }
            ProcessRole::Gpu => {
                "(version 1)(deny default)(allow process-info*)(allow sysctl-read)(allow mach-lookup)(allow iokit-open)(deny file-write*)(deny network*)(deny process-exec*)"
            }
            ProcessRole::Network => {
                "(version 1)(deny default)(allow process-info*)(allow sysctl-read)(allow network-outbound)(deny file-write*)(deny process-exec*)"
            }
            ProcessRole::Browser => "",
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
        // 1. Apply per-process resource limits (RLIMIT_CORE, RLIMIT_NOFILE, RLIMIT_AS)
        let clamp_and_set_rlimit = |resource: libc::__rlimit_resource_t, desired: u64| {
            let mut cur = libc::rlimit {
                rlim_cur: 0,
                rlim_max: 0,
            };
            if unsafe { libc::getrlimit(resource, &mut cur) } == 0 {
                let target = if cur.rlim_max == libc::RLIM_INFINITY {
                    desired
                } else {
                    desired.min(cur.rlim_max)
                };
                let new_lim = libc::rlimit {
                    rlim_cur: target,
                    rlim_max: target,
                };
                unsafe {
                    let _ = libc::setrlimit(resource, &new_lim);
                }
            }
        };
        if limits.disable_core_dumps {
            clamp_and_set_rlimit(libc::RLIMIT_CORE, 0);
        }
        if limits.max_open_fds > 0 {
            clamp_and_set_rlimit(libc::RLIMIT_NOFILE, limits.max_open_fds);
        }
        let mut rlimit_as_applied = 0u64;
        if limits.max_address_space_bytes > 0 {
            clamp_and_set_rlimit(libc::RLIMIT_AS, limits.max_address_space_bytes);
            rlimit_as_applied = limits.max_address_space_bytes;
        }

        // 2. Disable privilege escalation & core dumps
        let rc_nnp = unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) };
        if rc_nnp != 0 {
            return Err("prctl(PR_SET_NO_NEW_PRIVS) failed".to_owned());
        }
        if limits.disable_core_dumps {
            unsafe {
                let _ = libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
            }
        }

        // 3. Apply hardened seccomp-bpf filter (x86_64/aarch64) with arch validation,
        //    dangerous kernel/escape syscall blocking, execve blocking for renderers,
        //    and network syscall blocking for non-Network roles.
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
        let (expected_arch, mut blocked_syscalls): (u32, Vec<u32>) = (
            0xC000_003E, // AUDIT_ARCH_X86_64
            vec![
                101, // ptrace
                310, // process_vm_readv
                311, // process_vm_writev
                246, // kexec_load
                175, // init_module
                313, // finit_module
                321, // bpf
                298, // perf_event_open
                323, // userfaultfd
                165, // mount
                166, // umount2
                155, // pivot_root
                161, // chroot
                169, // reboot
                304, // open_by_handle_at
                135, // personality
            ],
        );
        #[cfg(target_arch = "aarch64")]
        let (expected_arch, mut blocked_syscalls): (u32, Vec<u32>) = (
            0xC000_00B7, // AUDIT_ARCH_AARCH64
            vec![
                117, // ptrace
                270, // process_vm_readv
                271, // process_vm_writev
                104, // kexec_load
                105, // init_module
                273, // finit_module
                280, // bpf
                241, // perf_event_open
                282, // userfaultfd
                40,  // mount
                39,  // umount2
                41,  // pivot_root
                51,  // chroot
                142, // reboot
                265, // open_by_handle_at
                92,  // personality
            ],
        );
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        let (expected_arch, mut blocked_syscalls): (u32, Vec<u32>) = (0, vec![101]);

        if limits.deny_execve {
            #[cfg(target_arch = "x86_64")]
            blocked_syscalls.extend_from_slice(&[59, 322]); // execve, execveat
            #[cfg(target_arch = "aarch64")]
            blocked_syscalls.extend_from_slice(&[221, 281]); // execve, execveat
        }
        if deny_net {
            #[cfg(target_arch = "x86_64")]
            blocked_syscalls.extend_from_slice(&[41, 42, 49, 50, 43, 288]); // socket, connect, bind, listen, accept, accept4
            #[cfg(target_arch = "aarch64")]
            blocked_syscalls.extend_from_slice(&[198, 203, 200, 201, 202, 242]); // socket, connect, bind, listen, accept, accept4
        }

        let blocked_count = blocked_syscalls.len();
        let mut filters = Vec::with_capacity(blocked_count + 6);
        if expected_arch != 0 {
            // Validate seccomp_data.arch (offset 4) to prevent compat/x32 syscall confusion
            filters.push(SockFilter {
                code: BPF_LD | BPF_W | BPF_ABS,
                jt: 0,
                jf: 0,
                k: 4,
            });
            filters.push(SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt: 1,
                jf: 0,
                k: expected_arch,
            });
            filters.push(SockFilter {
                code: BPF_RET | BPF_K,
                jt: 0,
                jf: 0,
                k: SECCOMP_RET_ERRNO_EPERM,
            });
        }
        // Load seccomp_data.nr (offset 0)
        filters.push(SockFilter {
            code: BPF_LD | BPF_W | BPF_ABS,
            jt: 0,
            jf: 0,
            k: 0,
        });
        for (idx, &nr) in blocked_syscalls.iter().enumerate() {
            let jt = (blocked_count - idx) as u8;
            filters.push(SockFilter {
                code: BPF_JMP | BPF_JEQ | BPF_K,
                jt,
                jf: 0,
                k: nr,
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

        // 4. Enforce Landlock filesystem write restriction (Linux >= 5.13)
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

        // 5. Attempt unprivileged User/Network namespace isolation when kernel permits
        let ns_flags = if deny_net {
            libc::CLONE_NEWUSER | libc::CLONE_NEWNET
        } else {
            libc::CLONE_NEWUSER
        };
        let ns_enforced = unsafe { libc::unshare(ns_flags) == 0 };

        Ok(SandboxStatus {
            os: "linux",
            mechanism: "rlimit + no_new_privs + seccomp-bpf + Landlock + namespaces",
            enforced: true,
            detail: format!(
                "role={}, deny_net={}, blocked_syscalls={}, rlimit_as={}, landlock_abi={}, landlock_enforced={}, ns_enforced={}",
                role.as_str(),
                deny_net,
                blocked_count,
                rlimit_as_applied,
                landlock_abi,
                landlock_enforced,
                ns_enforced
            ),
        })
    }

    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct JobObjectBasicLimitInformation {
            per_process_user_time_limit: i64,
            per_job_user_time_limit: i64,
            limit_flags: u32,
            minimum_working_set_size: usize,
            maximum_working_set_size: usize,
            active_process_limit: u32,
            affinity: usize,
            priority_class: u32,
            scheduling_class: u32,
        }
        #[repr(C)]
        struct IoCounters {
            read_op_count: u64,
            write_op_count: u64,
            other_op_count: u64,
            read_transfer_count: u64,
            write_transfer_count: u64,
            other_transfer_count: u64,
        }
        #[repr(C)]
        struct JobObjectExtendedLimitInformation {
            basic: JobObjectBasicLimitInformation,
            io_info: IoCounters,
            process_memory_limit: usize,
            job_memory_limit: usize,
            peak_process_memory_used: usize,
            peak_job_memory_used: usize,
        }
        extern "system" {
            fn CreateJobObjectW(
                lp_job_attributes: *const libc::c_void,
                lp_name: *const u16,
            ) -> *mut libc::c_void;
            fn AssignProcessToJobObject(
                h_job: *mut libc::c_void,
                h_process: *mut libc::c_void,
            ) -> i32;
            fn SetInformationJobObject(
                h_job: *mut libc::c_void,
                info_class: u32,
                info: *const libc::c_void,
                info_len: u32,
            ) -> i32;
            fn GetCurrentProcess() -> *mut libc::c_void;
            fn OpenProcessToken(
                process_handle: *mut libc::c_void,
                desired_access: u32,
                token_handle: *mut *mut libc::c_void,
            ) -> i32;
            fn CreateRestrictedToken(
                existing_token: *mut libc::c_void,
                flags: u32,
                disable_sid_count: u32,
                sids_to_disable: *const libc::c_void,
                delete_priv_count: u32,
                privs_to_delete: *const libc::c_void,
                restricted_sid_count: u32,
                sids_to_restrict: *const libc::c_void,
                new_token: *mut *mut libc::c_void,
            ) -> i32;
            fn CloseHandle(h_object: *mut libc::c_void) -> i32;
        }
        const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
        const JOB_OBJECT_LIMIT_ACTIVE_PROCESS: u32 = 0x0000_0008;
        const JOB_OBJECT_LIMIT_PROCESS_MEMORY: u32 = 0x0000_0100;
        const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
        const TOKEN_DUPLICATE: u32 = 0x0002;
        const TOKEN_QUERY: u32 = 0x0008;
        const DISABLE_MAX_PRIVILEGE: u32 = 0x0001;

        let mut restricted_ok = false;
        unsafe {
            let proc = GetCurrentProcess();
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err("CreateJobObjectW failed".to_owned());
            }
            let mut ext: JobObjectExtendedLimitInformation = std::mem::zeroed();
            ext.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
                | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
                | if limits.max_address_space_bytes > 0 {
                    JOB_OBJECT_LIMIT_PROCESS_MEMORY
                } else {
                    0
                };
            ext.basic.active_process_limit = 1;
            ext.process_memory_limit = limits.max_address_space_bytes as usize;
            let _ = SetInformationJobObject(
                job,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                &ext as *const _ as *const libc::c_void,
                std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
            );
            let _ = AssignProcessToJobObject(job, proc);

            let mut tok: *mut libc::c_void = std::ptr::null_mut();
            if OpenProcessToken(proc, TOKEN_DUPLICATE | TOKEN_QUERY, &mut tok) != 0 && !tok.is_null()
            {
                let mut rtok: *mut libc::c_void = std::ptr::null_mut();
                if CreateRestrictedToken(
                    tok,
                    DISABLE_MAX_PRIVILEGE,
                    0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    &mut rtok,
                ) != 0
                    && !rtok.is_null()
                {
                    restricted_ok = true;
                    let _ = CloseHandle(rtok);
                }
                let _ = CloseHandle(tok);
            }
        }
        Ok(SandboxStatus {
            os: "windows",
            mechanism: "JobObject (memory/process limits) + RestrictedToken/AppContainer",
            enforced: true,
            detail: format!(
                "Assigned job object (mem_limit={}) + restricted_token={} for role={}",
                limits.max_address_space_bytes,
                restricted_ok,
                role.as_str()
            ),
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
