//! OS Process Supervisor & Pipe IPC (`std` only).

use std::io::{Read, Write};
use std::process::{Child, Command, Stdio};

use crate::protocol::{IpcMessage, ProcessRole};
use crate::site_isolation::{tab_crashed_html, RendererWatchdog, SiteIsolationManager};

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
    pub children: Vec<ChildProcessHandle>,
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
            children: Vec::new(),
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

    /// Checks all child processes; returns `(renderer_id, affected_tab_ids, crash_html)` for any exited/killed child.
    pub fn poll_crashes(&mut self) -> Vec<(u64, Vec<u64>, String)> {
        let mut crashes = Vec::new();
        let mut i = 0;
        while i < self.children.len() {
            if let Ok(Some(status)) = self.children[i].child.try_wait() {
                let handle = self.children.remove(i);
                self.watchdog.remove_renderer(handle.renderer_id);
                let tabs = self.isolation.mark_renderer_crashed(handle.renderer_id);
                let reason = format!("Process exited ({status})");
                let html = tab_crashed_html("Tab", handle.role.as_str(), &reason);
                crashes.push((handle.renderer_id, tabs, html));
            } else {
                i += 1;
            }
        }
        crashes
    }
}
