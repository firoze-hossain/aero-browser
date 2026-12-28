//! OS Process Supervisor & Pipe IPC (`std` only).

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

use crate::protocol::{IpcMessage, ProcessRole};
use crate::site_isolation::{
    enforce_site_lock, tab_crashed_html, tab_oom_html, RendererMemoryBudget, RendererWatchdog,
    SiteIsolationManager, SiteIsolationViolation,
};

/// Writes a length-prefixed `IpcMessage` over any OS pipe/stream (`[len:u32 LE][payload]`).
pub fn write_ipc_frame<W: Write>(w: &mut W, msg: &IpcMessage) -> std::io::Result<()> {
    let bytes = msg.encode();
    w.write_all(&(bytes.len() as u32).to_le_bytes())?;
    w.write_all(&bytes)?;
    w.flush()
}

/// Reads a length-prefixed `IpcMessage` from any OS pipe/stream.
pub fn read_ipc_frame<R: Read>(r: &mut R) -> std::io::Result<Option<IpcMessage>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "IPC frame too large",
        ));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok(IpcMessage::decode(&payload))
}

/// Handle to a spawned child OS process (Renderer / Network / GPU / Utility).
pub struct ChildProcessHandle {
    pub renderer_id: u64,
    pub role: ProcessRole,
    pub child: Child,
}

impl ChildProcessHandle {
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Forcefully terminates the child process (`SIGKILL` / `TerminateProcess`) to simulate or recover from a crash.
    pub fn kill_process(&mut self) -> std::io::Result<()> {
        self.child.kill()
    }
}

/// Multi-process browser supervisor managing isolated child processes, watchdogs, and crash recovery.
pub struct ProcessSupervisor {
    pub isolation: SiteIsolationManager,
    pub watchdog: RendererWatchdog,
    pub memory_budget: RendererMemoryBudget,
    pub children: Vec<ChildProcessHandle>,
    pub broker_storage: std::collections::BTreeMap<(String, String), String>,
    pub broker_clipboard: Option<String>,
}

impl Default for ProcessSupervisor {
    fn default() -> Self {
        Self::new(5000)
    }
}

impl ProcessSupervisor {
    pub fn new(watchdog_timeout_ms: u64) -> Self {
        Self {
            isolation: SiteIsolationManager::new(),
            watchdog: RendererWatchdog::new(watchdog_timeout_ms),
            memory_budget: RendererMemoryBudget::default(),
            children: Vec::new(),
            broker_storage: std::collections::BTreeMap::new(),
            broker_clipboard: None,
        }
    }

    /// Spawns a real OS child process running `exe` with `--aero-subprocess-role <role>`.
    pub fn spawn_child(
        &mut self,
        exe: &std::path::Path,
        role: ProcessRole,
        renderer_id: u64,
    ) -> std::io::Result<u32> {
        let mut cmd = Command::new(exe);
        cmd.arg("--aero-subprocess-role")
            .arg(role.as_str())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let ProcessRole::Renderer { ref site_key } = role {
            cmd.arg("--aero-site-key").arg(site_key);
        }
        let child = cmd.spawn()?;
        let pid = child.id();
        self.children.push(ChildProcessHandle {
            renderer_id,
            role,
            child,
        });
        Ok(pid)
    }

    /// Sends an `IpcMessage` over the child's stdin pipe.
    pub fn send_to_child(&mut self, renderer_id: u64, msg: &IpcMessage) -> std::io::Result<()> {
        let handle = self
            .children
            .iter_mut()
            .find(|c| c.renderer_id == renderer_id)
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "child process not found")
            })?;
        let stdin = handle.child.stdin.as_mut().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "child stdin unavailable")
        })?;
        write_ipc_frame(stdin, msg)
    }

    /// Reads an `IpcMessage` from the child's stdout pipe.
    pub fn recv_from_child(&mut self, renderer_id: u64) -> std::io::Result<Option<IpcMessage>> {
        let handle = self
            .children
            .iter_mut()
            .find(|c| c.renderer_id == renderer_id)
            .ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "child process not found")
            })?;
        let stdout = handle.child.stdout.as_mut().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::BrokenPipe, "child stdout unavailable")
        })?;
        read_ipc_frame(stdout)
    }

    /// Sends `Ping(seq)` and verifies `Pong(seq)` over real OS pipes.
    pub fn ping_child(&mut self, renderer_id: u64, seq: u64) -> bool {
        if self
            .send_to_child(renderer_id, &IpcMessage::Ping(seq))
            .is_err()
        {
            return false;
        }
        matches!(
            self.recv_from_child(renderer_id),
            Ok(Some(IpcMessage::Pong(got))) if got == seq
        )
    }

    /// Ensures a site-locked Renderer child process is running for `(tab_id, url)`.
    pub fn ensure_renderer_for_site(
        &mut self,
        exe: &std::path::Path,
        tab_id: u64,
        url: &str,
    ) -> std::io::Result<(u64, u32)> {
        let (rid, site_key) = self.isolation.assign_tab(tab_id, url);
        if let Some(existing) = self.children.iter_mut().find(|c| c.renderer_id == rid) {
            if existing.is_alive() {
                return Ok((rid, existing.pid()));
            }
        }
        let pid = self.spawn_child(exe, ProcessRole::Renderer { site_key }, rid)?;
        Ok((rid, pid))
    }

    /// Ensures a service process (`Network`, `Gpu`, `Utility`) is running under `slot_id`.
    pub fn ensure_service_process(
        &mut self,
        exe: &std::path::Path,
        role: ProcessRole,
        slot_id: u64,
    ) -> std::io::Result<u32> {
        if let Some(existing) = self.children.iter_mut().find(|c| c.renderer_id == slot_id) {
            if existing.is_alive() {
                return Ok(existing.pid());
            }
        }
        self.spawn_child(exe, role, slot_id)
    }

    /// Verifies that `renderer_id` is permitted to access `target_url` under its SiteLock.
    /// If a compromised renderer violates its site lock, it is terminated immediately.
    pub fn verify_site_lock(
        &mut self,
        renderer_id: u64,
        target_url: &str,
    ) -> Result<(), SiteIsolationViolation> {
        let locked_site = self
            .children
            .iter()
            .find(|c| c.renderer_id == renderer_id)
            .and_then(|c| match &c.role {
                ProcessRole::Renderer { site_key } => Some(site_key.clone()),
                _ => None,
            })
            .or_else(|| self.isolation.site_for_renderer(renderer_id));
        if let Some(site_key) = locked_site {
            if let Err(violation) = enforce_site_lock(&site_key, target_url) {
                if let Some(idx) = self
                    .children
                    .iter()
                    .position(|c| c.renderer_id == renderer_id)
                {
                    let mut handle = self.children.remove(idx);
                    let _ = handle.kill_process();
                    let _ = handle.child.wait();
                }
                self.watchdog.remove_renderer(renderer_id);
                self.memory_budget.remove_renderer(renderer_id);
                self.isolation.mark_renderer_crashed(renderer_id);
                return Err(violation);
            }
        }
        Ok(())
    }

    /// Records observed memory usage for `renderer_id` and terminates it on OOM,
    /// returning affected tab IDs and an OOM recovery HTML page.
    pub fn enforce_memory_limit(
        &mut self,
        renderer_id: u64,
        used_bytes: u64,
    ) -> Option<(Vec<u64>, String)> {
        if !self.memory_budget.record_usage(renderer_id, used_bytes) {
            return None;
        }
        let limit_bytes = self
            .memory_budget
            .get_usage(renderer_id)
            .map(|(_, lim)| lim)
            .unwrap_or(self.memory_budget.default_limit_bytes);
        let mut site_label = "renderer".to_owned();
        if let Some(idx) = self
            .children
            .iter()
            .position(|c| c.renderer_id == renderer_id)
        {
            let mut handle = self.children.remove(idx);
            if let ProcessRole::Renderer { ref site_key } = handle.role {
                site_label = site_key.clone();
            }
            let _ = handle.kill_process();
            let _ = handle.child.wait();
        }
        self.watchdog.remove_renderer(renderer_id);
        self.memory_budget.remove_renderer(renderer_id);
        let tabs = self.isolation.mark_renderer_crashed(renderer_id);
        let html = tab_oom_html("Tab", &site_label, used_bytes, limit_bytes);
        Some((tabs, html))
    }

    /// Checks all child processes; returns `(renderer_id, affected_tab_ids, crash_html)` for any exited/killed child.
    pub fn poll_crashes(&mut self) -> Vec<(u64, Vec<u64>, String)> {
        let mut crashes = Vec::new();
        let mut i = 0;
        while i < self.children.len() {
            if let Ok(Some(status)) = self.children[i].child.try_wait() {
                let handle = self.children.remove(i);
                self.watchdog.remove_renderer(handle.renderer_id);
                self.memory_budget.remove_renderer(handle.renderer_id);
                let tabs = self.isolation.mark_renderer_crashed(handle.renderer_id);
                let oom_killed = status.code() == Some(137);
                #[cfg(unix)]
                let oom_killed = oom_killed
                    || std::os::unix::process::ExitStatusExt::signal(&status) == Some(9);
                let reason = if oom_killed {
                    format!("Process killed (SIGKILL / OOM: {status})")
                } else {
                    format!("Process exited ({status})")
                };
                let html = tab_crashed_html("Tab", handle.role.as_str(), &reason);
                crashes.push((handle.renderer_id, tabs, html));
            } else {
                i += 1;
            }
        }
        crashes
    }

    /// Brokers Storage, GPU, Network, and Clipboard IPC requests from sandboxed renderers,
    /// enforcing `SiteLock` and enterprise DLP policy before returning a response.
    pub fn handle_brokered_request(
        &mut self,
        renderer_id: u64,
        msg: &IpcMessage,
        clipboard_allowed: bool,
        dlp_blocked: bool,
    ) -> Option<IpcMessage> {
        match msg {
            IpcMessage::StorageRead {
                req_id,
                site_key,
                key,
            } => {
                let url = format!("https://{site_key}/");
                if self.verify_site_lock(renderer_id, &url).is_err() {
                    return Some(IpcMessage::StorageResponse {
                        req_id: *req_id,
                        value: None,
                        allowed: false,
                    });
                }
                let val = self
                    .broker_storage
                    .get(&(site_key.clone(), key.clone()))
                    .cloned();
                Some(IpcMessage::StorageResponse {
                    req_id: *req_id,
                    value: val,
                    allowed: true,
                })
            }
            IpcMessage::StorageWrite {
                req_id,
                site_key,
                key,
                value,
            } => {
                let url = format!("https://{site_key}/");
                if dlp_blocked || self.verify_site_lock(renderer_id, &url).is_err() {
                    return Some(IpcMessage::StorageResponse {
                        req_id: *req_id,
                        value: None,
                        allowed: false,
                    });
                }
                self.broker_storage
                    .insert((site_key.clone(), key.clone()), value.clone());
                Some(IpcMessage::StorageResponse {
                    req_id: *req_id,
                    value: Some(value.clone()),
                    allowed: true,
                })
            }
            IpcMessage::ClipboardRead { req_id, site_key } => {
                let url = format!("https://{site_key}/");
                if !clipboard_allowed
                    || dlp_blocked
                    || self.verify_site_lock(renderer_id, &url).is_err()
                {
                    return Some(IpcMessage::ClipboardResponse {
                        req_id: *req_id,
                        text: None,
                        allowed: false,
                    });
                }
                Some(IpcMessage::ClipboardResponse {
                    req_id: *req_id,
                    text: self.broker_clipboard.clone(),
                    allowed: true,
                })
            }
            IpcMessage::ClipboardWrite {
                req_id,
                site_key,
                text,
            } => {
                let url = format!("https://{site_key}/");
                if !clipboard_allowed
                    || dlp_blocked
                    || self.verify_site_lock(renderer_id, &url).is_err()
                {
                    return Some(IpcMessage::ClipboardResponse {
                        req_id: *req_id,
                        text: None,
                        allowed: false,
                    });
                }
                self.broker_clipboard = Some(text.clone());
                Some(IpcMessage::ClipboardResponse {
                    req_id: *req_id,
                    text: Some(text.clone()),
                    allowed: true,
                })
            }
            IpcMessage::GpuSubmitFrame { tab_id, .. }
            | IpcMessage::GpuSubmitFrameShm { tab_id, .. } => Some(IpcMessage::GpuFrameAck {
                tab_id: *tab_id,
                presented: true,
            }),
            _ => None,
        }
    }
}

/// Writes `ARGB` pixel buffer into an already-opened shared-memory `File` (`mmap MAP_SHARED` on Unix).
pub fn write_shm_pixels_file(file: &std::fs::File, pixels: &[u32]) -> std::io::Result<usize> {
    let byte_len = pixels.len().saturating_mul(4);
    file.set_len(byte_len as u64)?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        if byte_len > 0 {
            unsafe {
                let ptr = libc::mmap(
                    std::ptr::null_mut(),
                    byte_len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                    file.as_raw_fd(),
                    0,
                );
                if ptr != libc::MAP_FAILED {
                    std::ptr::copy_nonoverlapping(
                        pixels.as_ptr() as *const u8,
                        ptr as *mut u8,
                        byte_len,
                    );
                    libc::munmap(ptr, byte_len);
                    return Ok(byte_len);
                }
            }
        }
    }
    let mut f = file;
    let raw = unsafe { std::slice::from_raw_parts(pixels.as_ptr() as *const u8, byte_len) };
    f.write_all(raw)?;
    Ok(byte_len)
}

/// Writes `ARGB` pixel buffer into an OS shared-memory file (`mmap MAP_SHARED` on Unix).
pub fn write_shm_pixels(shm_path: &str, pixels: &[u32]) -> std::io::Result<usize> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(shm_path)?;
    write_shm_pixels_file(&file, pixels)
}

/// Reads `pixel_count` `ARGB` pixels back from an OS shared-memory file (`mmap MAP_SHARED` on Unix).
pub fn read_shm_pixels(shm_path: &str, pixel_count: usize) -> std::io::Result<Vec<u32>> {
    let byte_len = pixel_count.saturating_mul(4);
    let mut out = vec![0u32; pixel_count];
    if byte_len == 0 {
        return Ok(out);
    }
    let file = std::fs::OpenOptions::new().read(true).open(shm_path)?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        unsafe {
            let ptr = libc::mmap(
                std::ptr::null_mut(),
                byte_len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            );
            if ptr != libc::MAP_FAILED {
                std::ptr::copy_nonoverlapping(
                    ptr as *const u8,
                    out.as_mut_ptr() as *mut u8,
                    byte_len,
                );
                libc::munmap(ptr, byte_len);
                return Ok(out);
            }
        }
    }
    let mut f = file;
    let raw = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, byte_len) };
    f.read_exact(raw)?;
    Ok(out)
}
