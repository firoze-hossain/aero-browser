//! Binary IPC protocol for Browser <-> Renderer / Network / GPU / Utility processes (`no_std + alloc`).

use alloc::string::String;
use alloc::vec::Vec;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProcessRole {
    Browser,
    Renderer { site_key: String },
    Network,
    Gpu,
    Utility { kind: String },
}

impl ProcessRole {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Browser => "browser",
            Self::Renderer { .. } => "renderer",
            Self::Network => "network",
            Self::Gpu => "gpu",
            Self::Utility { .. } => "utility",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcMessage {
    Ping(u64),
    Pong(u64),
    Navigate {
        tab_id: u64,
        url: String,
    },
    NavigationReady {
        tab_id: u64,
        title: String,
        html_len: u32,
    },
    RenderFrame {
        tab_id: u64,
        width: u32,
        height: u32,
        frame_seq: u64,
    },
    NetworkFetch {
        req_id: u64,
        url: String,
    },
    NetworkResponse {
        req_id: u64,
        status: u16,
        body: Vec<u8>,
    },
    CrashReport {
        pid: u32,
        reason: String,
    },
    Shutdown,
}

fn push_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

fn read_u32(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let slice = bytes.get(*pos..*pos + 4)?;
    *pos += 4;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], pos: &mut usize) -> Option<u64> {
    let slice = bytes.get(*pos..*pos + 8)?;
    *pos += 8;
    Some(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

fn read_str(bytes: &[u8], pos: &mut usize) -> Option<String> {
    let len = read_u32(bytes, pos)? as usize;
    let slice = bytes.get(*pos..*pos + len)?;
    *pos += len;
    core::str::from_utf8(slice).ok().map(String::from)
}

impl IpcMessage {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Self::Ping(seq) => {
                out.push(1);
                out.extend_from_slice(&seq.to_le_bytes());
            }
            Self::Pong(seq) => {
                out.push(2);
                out.extend_from_slice(&seq.to_le_bytes());
            }
            Self::Navigate { tab_id, url } => {
                out.push(3);
                out.extend_from_slice(&tab_id.to_le_bytes());
                push_str(&mut out, url);
            }
            Self::NavigationReady {
                tab_id,
                title,
                html_len,
            } => {
                out.push(4);
                out.extend_from_slice(&tab_id.to_le_bytes());
                push_str(&mut out, title);
                out.extend_from_slice(&html_len.to_le_bytes());
            }
            Self::RenderFrame {
                tab_id,
                width,
                height,
                frame_seq,
            } => {
                out.push(5);
                out.extend_from_slice(&tab_id.to_le_bytes());
                out.extend_from_slice(&width.to_le_bytes());
                out.extend_from_slice(&height.to_le_bytes());
                out.extend_from_slice(&frame_seq.to_le_bytes());
            }
            Self::NetworkFetch { req_id, url } => {
                out.push(6);
                out.extend_from_slice(&req_id.to_le_bytes());
                push_str(&mut out, url);
            }
            Self::NetworkResponse {
                req_id,
                status,
                body,
            } => {
                out.push(7);
                out.extend_from_slice(&req_id.to_le_bytes());
                out.extend_from_slice(&status.to_le_bytes());
                out.extend_from_slice(&(body.len() as u32).to_le_bytes());
                out.extend_from_slice(body);
            }
            Self::CrashReport { pid, reason } => {
                out.push(8);
                out.extend_from_slice(&pid.to_le_bytes());
                push_str(&mut out, reason);
            }
            Self::Shutdown => out.push(9),
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let tag = *bytes.first()?;
        let mut pos = 1usize;
        match tag {
            1 => Some(Self::Ping(read_u64(bytes, &mut pos)?)),
            2 => Some(Self::Pong(read_u64(bytes, &mut pos)?)),
            3 => Some(Self::Navigate {
                tab_id: read_u64(bytes, &mut pos)?,
                url: read_str(bytes, &mut pos)?,
            }),
            4 => Some(Self::NavigationReady {
                tab_id: read_u64(bytes, &mut pos)?,
                title: read_str(bytes, &mut pos)?,
                html_len: read_u32(bytes, &mut pos)?,
            }),
            5 => Some(Self::RenderFrame {
                tab_id: read_u64(bytes, &mut pos)?,
                width: read_u32(bytes, &mut pos)?,
                height: read_u32(bytes, &mut pos)?,
                frame_seq: read_u64(bytes, &mut pos)?,
            }),
            6 => Some(Self::NetworkFetch {
                req_id: read_u64(bytes, &mut pos)?,
                url: read_str(bytes, &mut pos)?,
            }),
            7 => {
                let req_id = read_u64(bytes, &mut pos)?;
                let st = bytes.get(pos..pos + 2)?;
                pos += 2;
                let status = u16::from_le_bytes([st[0], st[1]]);
                let blen = read_u32(bytes, &mut pos)? as usize;
                let body = bytes.get(pos..pos + blen)?.to_vec();
                Some(Self::NetworkResponse {
                    req_id,
                    status,
                    body,
                })
            }
            8 => Some(Self::CrashReport {
                pid: read_u32(bytes, &mut pos)?,
                reason: read_str(bytes, &mut pos)?,
            }),
            9 => Some(Self::Shutdown),
            _ => None,
        }
    }
}
