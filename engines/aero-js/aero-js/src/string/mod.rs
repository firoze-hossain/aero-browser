//! Strings: Latin-1 / UTF-16 flat strings, O(1) ropes, and interned `AtomTable`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use hashbrown::HashMap;

use crate::heap::{GcHeap, GcKind, GcPtr, Trace, Tracer};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AtomId(pub u32);

#[derive(Default)]
pub struct AtomTable {
    map: HashMap<String, AtomId>,
    list: Vec<String>,
}

impl AtomTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn intern(&mut self, s: &str) -> AtomId {
        if let Some(&id) = self.map.get(s) {
            return id;
        }
        let id = AtomId(self.list.len() as u32);
        let owned = s.to_string();
        self.list.push(owned.clone());
        self.map.insert(owned, id);
        id
    }

    pub fn get(&self, id: AtomId) -> &str {
        self.list.get(id.0 as usize).map_or("", String::as_str)
    }

    pub fn get_id(&self, s: &str) -> Option<AtomId> {
        self.map.get(s).copied()
    }
}

pub enum JsStringData {
    Latin1(Vec<u8>),
    Utf16(Vec<u16>),
    Rope {
        left: GcPtr<JsString>,
        right: GcPtr<JsString>,
        len: usize,
    },
}

pub struct JsString {
    pub data: JsStringData,
}

impl Trace for JsString {
    fn trace(&self, tracer: &mut Tracer) {
        if let JsStringData::Rope { left, right, .. } = &self.data {
            tracer.mark_ptr(*left);
            tracer.mark_ptr(*right);
        }
    }
}

impl JsString {
    pub fn from_str_alloc(heap: &mut GcHeap, s: &str) -> GcPtr<JsString> {
        if s.is_ascii() {
            heap.alloc(
                GcKind::String,
                JsString {
                    data: JsStringData::Latin1(s.as_bytes().to_vec()),
                },
            )
        } else {
            let units: Vec<u16> = s.encode_utf16().collect();
            heap.alloc(
                GcKind::String,
                JsString {
                    data: JsStringData::Utf16(units),
                },
            )
        }
    }

    pub fn concat_rope(
        heap: &mut GcHeap,
        left: GcPtr<JsString>,
        right: GcPtr<JsString>,
    ) -> GcPtr<JsString> {
        let len = left.len_utf16() + right.len_utf16();
        heap.alloc(
            GcKind::String,
            JsString {
                data: JsStringData::Rope { left, right, len },
            },
        )
    }

    pub fn len_utf16(&self) -> usize {
        match &self.data {
            JsStringData::Latin1(b) => b.len(),
            JsStringData::Utf16(u) => u.len(),
            JsStringData::Rope { len, .. } => *len,
        }
    }

    pub fn utf16_at(&self, idx: usize) -> Option<u16> {
        let mut cur = self;
        let mut i = idx;
        loop {
            match &cur.data {
                JsStringData::Latin1(b) => return b.get(i).copied().map(u16::from),
                JsStringData::Utf16(u) => return u.get(i).copied(),
                JsStringData::Rope { left, right, len } => {
                    if i >= *len {
                        return None;
                    }
                    let left_len = left.len_utf16();
                    if i < left_len {
                        cur = &**left;
                    } else {
                        i -= left_len;
                        cur = &**right;
                    }
                }
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len_utf16() == 0
    }

    pub fn to_utf16(&self) -> Vec<u16> {
        let mut units = Vec::with_capacity(self.len_utf16());
        self.collect_utf16(&mut units);
        units
    }

    pub fn to_rust_string(&self) -> String {
        match &self.data {
            JsStringData::Latin1(b) => b.iter().map(|&c| c as char).collect(),
            JsStringData::Utf16(u) => String::from_utf16_lossy(u),
            JsStringData::Rope { .. } => {
                let mut units = Vec::with_capacity(self.len_utf16());
                self.collect_utf16(&mut units);
                String::from_utf16_lossy(&units)
            }
        }
    }

    fn collect_utf16(&self, out: &mut Vec<u16>) {
        // Iterative stack to avoid deep recursion on long rope chains
        let mut stack: Vec<&JsString> = Vec::new();
        stack.push(self);
        while let Some(cur) = stack.pop() {
            match &cur.data {
                JsStringData::Latin1(b) => out.extend(b.iter().map(|&c| u16::from(c))),
                JsStringData::Utf16(u) => out.extend_from_slice(u),
                JsStringData::Rope { left, right, .. } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
    }
}
