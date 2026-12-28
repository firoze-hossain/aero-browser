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
    DomMutation {
        tab_id: u64,
        html_bytes: u32,
        node_count: u32,
    },
    StorageRead {
        req_id: u64,
        site_key: String,
        key: String,
    },
    StorageWrite {
        req_id: u64,
        site_key: String,
        key: String,
        value: String,
    },
    StorageResponse {
        req_id: u64,
        value: Option<String>,
        allowed: bool,
    },
    GpuSubmitFrame {
        tab_id: u64,
        width: u32,
        height: u32,
        shm_bytes: u32,
    },
    GpuSubmitFrameShm {
        tab_id: u64,
        width: u32,
        height: u32,
        shm_path: String,
        shm_bytes: u32,
    },
    GpuFrameAck {
        tab_id: u64,
        presented: bool,
    },
    ClipboardRead {
        req_id: u64,
        site_key: String,
    },
    ClipboardWrite {
        req_id: u64,
        site_key: String,
        text: String,
    },
    ClipboardResponse {
        req_id: u64,
        text: Option<String>,
        allowed: bool,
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
            Self::DomMutation {
                tab_id,
                html_bytes,
                node_count,
            } => {
                out.push(10);
                out.extend_from_slice(&tab_id.to_le_bytes());
                out.extend_from_slice(&html_bytes.to_le_bytes());
                out.extend_from_slice(&node_count.to_le_bytes());
            }
            Self::StorageRead {
                req_id,
                site_key,
                key,
            } => {
                out.push(11);
                out.extend_from_slice(&req_id.to_le_bytes());
                push_str(&mut out, site_key);
                push_str(&mut out, key);
            }
            Self::StorageWrite {
                req_id,
                site_key,
                key,
                value,
            } => {
                out.push(12);
                out.extend_from_slice(&req_id.to_le_bytes());
                push_str(&mut out, site_key);
                push_str(&mut out, key);
                push_str(&mut out, value);
            }
            Self::StorageResponse {
                req_id,
                value,
                allowed,
            } => {
                out.push(13);
                out.extend_from_slice(&req_id.to_le_bytes());
                out.push(u8::from(*allowed));
                match value {
                    Some(v) => {
                        out.push(1);
                        push_str(&mut out, v);
                    }
                    None => out.push(0),
                }
            }
            Self::GpuSubmitFrame {
                tab_id,
                width,
                height,
                shm_bytes,
            } => {
                out.push(14);
                out.extend_from_slice(&tab_id.to_le_bytes());
                out.extend_from_slice(&width.to_le_bytes());
                out.extend_from_slice(&height.to_le_bytes());
                out.extend_from_slice(&shm_bytes.to_le_bytes());
            }
            Self::GpuSubmitFrameShm {
                tab_id,
                width,
                height,
                shm_path,
                shm_bytes,
            } => {
                out.push(19);
                out.extend_from_slice(&tab_id.to_le_bytes());
                out.extend_from_slice(&width.to_le_bytes());
                out.extend_from_slice(&height.to_le_bytes());
                push_str(&mut out, shm_path);
                out.extend_from_slice(&shm_bytes.to_le_bytes());
            }
            Self::GpuFrameAck { tab_id, presented } => {
                out.push(15);
                out.extend_from_slice(&tab_id.to_le_bytes());
                out.push(u8::from(*presented));
            }
            Self::ClipboardRead { req_id, site_key } => {
                out.push(16);
                out.extend_from_slice(&req_id.to_le_bytes());
                push_str(&mut out, site_key);
            }
            Self::ClipboardWrite {
                req_id,
                site_key,
                text,
            } => {
                out.push(17);
                out.extend_from_slice(&req_id.to_le_bytes());
                push_str(&mut out, site_key);
                push_str(&mut out, text);
            }
            Self::ClipboardResponse {
                req_id,
                text,
                allowed,
            } => {
                out.push(18);
                out.extend_from_slice(&req_id.to_le_bytes());
                out.push(u8::from(*allowed));
                match text {
                    Some(t) => {
                        out.push(1);
                        push_str(&mut out, t);
                    }
                    None => out.push(0),
                }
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
            10 => Some(Self::DomMutation {
                tab_id: read_u64(bytes, &mut pos)?,
                html_bytes: read_u32(bytes, &mut pos)?,
                node_count: read_u32(bytes, &mut pos)?,
            }),
            11 => Some(Self::StorageRead {
                req_id: read_u64(bytes, &mut pos)?,
                site_key: read_str(bytes, &mut pos)?,
                key: read_str(bytes, &mut pos)?,
            }),
            12 => Some(Self::StorageWrite {
                req_id: read_u64(bytes, &mut pos)?,
                site_key: read_str(bytes, &mut pos)?,
                key: read_str(bytes, &mut pos)?,
                value: read_str(bytes, &mut pos)?,
            }),
            13 => {
                let req_id = read_u64(bytes, &mut pos)?;
                let allowed = *bytes.get(pos)? != 0;
                pos += 1;
                let has_val = *bytes.get(pos)? != 0;
                pos += 1;
                let value = if has_val {
                    Some(read_str(bytes, &mut pos)?)
                } else {
                    None
                };
                Some(Self::StorageResponse {
                    req_id,
                    value,
                    allowed,
                })
            }
            14 => Some(Self::GpuSubmitFrame {
                tab_id: read_u64(bytes, &mut pos)?,
                width: read_u32(bytes, &mut pos)?,
                height: read_u32(bytes, &mut pos)?,
                shm_bytes: read_u32(bytes, &mut pos)?,
            }),
            15 => {
                let tab_id = read_u64(bytes, &mut pos)?;
                let presented = *bytes.get(pos)? != 0;
                Some(Self::GpuFrameAck { tab_id, presented })
            }
            16 => Some(Self::ClipboardRead {
                req_id: read_u64(bytes, &mut pos)?,
                site_key: read_str(bytes, &mut pos)?,
            }),
            17 => Some(Self::ClipboardWrite {
                req_id: read_u64(bytes, &mut pos)?,
                site_key: read_str(bytes, &mut pos)?,
                text: read_str(bytes, &mut pos)?,
            }),
            18 => {
                let req_id = read_u64(bytes, &mut pos)?;
                let allowed = *bytes.get(pos)? != 0;
                pos += 1;
                let has_txt = *bytes.get(pos)? != 0;
                pos += 1;
                let text = if has_txt {
                    Some(read_str(bytes, &mut pos)?)
                } else {
                    None
                };
                Some(Self::ClipboardResponse {
                    req_id,
                    text,
                    allowed,
                })
            }
            19 => Some(Self::GpuSubmitFrameShm {
                tab_id: read_u64(bytes, &mut pos)?,
                width: read_u32(bytes, &mut pos)?,
                height: read_u32(bytes, &mut pos)?,
                shm_path: read_str(bytes, &mut pos)?,
                shm_bytes: read_u32(bytes, &mut pos)?,
            }),
            _ => None,
        }
    }
}
