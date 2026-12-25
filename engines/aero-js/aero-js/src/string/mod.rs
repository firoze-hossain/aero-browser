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
        if len <= 32
            && let (JsStringData::Latin1(a), JsStringData::Latin1(b)) = (&left.data, &right.data)
        {
            let mut out = Vec::with_capacity(len);
            out.extend_from_slice(a);
            out.extend_from_slice(b);
            return heap.alloc(
                GcKind::String,
                JsString {
                    data: JsStringData::Latin1(out),
                },
            );
        }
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

    /// Flatten a `Rope` in place into `Latin1` (if all leaves are `Latin1`) or `Utf16`.
    pub fn flatten(&mut self) {
        if !matches!(self.data, JsStringData::Rope { .. }) {
            return;
        }
        let total = self.len_utf16();
        let mut all_latin1 = true;
        let mut stack: Vec<&JsString> = Vec::with_capacity(16);
        stack.push(self);
        while let Some(cur) = stack.pop() {
            match &cur.data {
                JsStringData::Latin1(_) => {}
                JsStringData::Utf16(_) => {
                    all_latin1 = false;
                    break;
                }
                JsStringData::Rope { left, right, .. } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        if all_latin1 {
            let mut out = Vec::with_capacity(total);
            stack.clear();
            stack.push(self);
            while let Some(cur) = stack.pop() {
                match &cur.data {
                    JsStringData::Latin1(b) => out.extend_from_slice(b),
                    JsStringData::Rope { left, right, .. } => {
                        stack.push(right);
                        stack.push(left);
                    }
                    JsStringData::Utf16(_) => unreachable!(),
                }
            }
            self.data = JsStringData::Latin1(out);
        } else {
            let mut units = Vec::with_capacity(total);
            self.collect_utf16(&mut units);
            self.data = JsStringData::Utf16(units);
        }
    }

    #[inline]
    pub fn as_latin1(&self) -> Option<&[u8]> {
        match &self.data {
            JsStringData::Latin1(b) => Some(b),
            _ => None,
        }
    }

    #[inline]
    pub fn hash_utf16(&self) -> u64 {
        const K: u64 = 0x517cc1b727220a95;
        let mut h = 0u64;
        match &self.data {
            JsStringData::Latin1(b) => {
                let mut chunks = b.chunks_exact(4);
                for ch in &mut chunks {
                    let w = u32::from_le_bytes([ch[0], ch[1], ch[2], ch[3]]) as u64;
                    h = (h.rotate_left(5) ^ w).wrapping_mul(K);
                }
                for &c in chunks.remainder() {
                    h = (h.rotate_left(5) ^ (c as u64)).wrapping_mul(K);
                }
            }
            JsStringData::Utf16(u) => {
                for &c in u {
                    h = (h.rotate_left(5) ^ (c as u64)).wrapping_mul(K);
                }
            }
            JsStringData::Rope { .. } => {
                let mut stack: Vec<&JsString> = Vec::with_capacity(16);
                stack.push(self);
                while let Some(cur) = stack.pop() {
                    match &cur.data {
                        JsStringData::Latin1(b) => {
                            for &c in b {
                                h = (h.rotate_left(5) ^ (c as u64)).wrapping_mul(K);
                            }
                        }
                        JsStringData::Utf16(u) => {
                            for &c in u {
                                h = (h.rotate_left(5) ^ (c as u64)).wrapping_mul(K);
                            }
                        }
                        JsStringData::Rope { left, right, .. } => {
                            stack.push(right);
                            stack.push(left);
                        }
                    }
                }
            }
        }
        h ^ (h >> 32)
    }

    #[inline]
    pub fn eq_js_str(&self, other: &JsString) -> bool {
        if self.len_utf16() != other.len_utf16() {
            return false;
        }
        match (&self.data, &other.data) {
            (JsStringData::Latin1(a), JsStringData::Latin1(b)) => a == b,
            (JsStringData::Utf16(a), JsStringData::Utf16(b)) => a == b,
            (JsStringData::Latin1(a), JsStringData::Utf16(b)) => {
                a.iter().zip(b.iter()).all(|(&x, &y)| u16::from(x) == y)
            }
            (JsStringData::Utf16(a), JsStringData::Latin1(b)) => {
                a.iter().zip(b.iter()).all(|(&x, &y)| x == u16::from(y))
            }
            _ => {
                let n = self.len_utf16();
                (0..n).all(|i| self.utf16_at(i) == other.utf16_at(i))
            }
        }
    }

    pub fn index_of(&mut self, needle: &mut JsString, from: usize) -> Option<usize> {
        self.flatten();
        needle.flatten();
        let hay_len = self.len_utf16();
        let needle_len = needle.len_utf16();
        let start = from.min(hay_len);
        if needle_len == 0 {
            return Some(start);
        }
        if start + needle_len > hay_len {
            return None;
        }
        match (&self.data, &needle.data) {
            (JsStringData::Latin1(h), JsStringData::Latin1(n)) => {
                if n.len() == 1 {
                    let b = n[0];
                    h[start..].iter().position(|&x| x == b).map(|off| start + off)
                } else {
                    h[start..].windows(n.len()).position(|w| w == n.as_slice()).map(|off| start + off)
                }
            }
            (JsStringData::Utf16(h), JsStringData::Utf16(n)) => {
                if n.len() == 1 {
                    let u = n[0];
                    h[start..].iter().position(|&x| x == u).map(|off| start + off)
                } else {
                    h[start..].windows(n.len()).position(|w| w == n.as_slice()).map(|off| start + off)
                }
            }
            (JsStringData::Latin1(h), JsStringData::Utf16(n)) => {
                let first = n[0];
                if first > 0xFF {
                    return None;
                }
                let fb = first as u8;
                let limit = hay_len - n.len();
                let mut i = start;
                while i <= limit {
                    if let Some(off) = h[i..=limit].iter().position(|&x| x == fb) {
                        let pos = i + off;
                        if h[pos..pos + n.len()].iter().zip(n.iter()).all(|(&a, &b)| u16::from(a) == b) {
                            return Some(pos);
                        }
                        i = pos + 1;
                    } else {
                        break;
                    }
                }
                None
            }
            (JsStringData::Utf16(h), JsStringData::Latin1(n)) => {
                let first = u16::from(n[0]);
                let limit = hay_len - n.len();
                let mut i = start;
                while i <= limit {
                    if let Some(off) = h[i..=limit].iter().position(|&x| x == first) {
                        let pos = i + off;
                        if h[pos..pos + n.len()].iter().zip(n.iter()).all(|(&a, &b)| a == u16::from(b)) {
                            return Some(pos);
                        }
                        i = pos + 1;
                    } else {
                        break;
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn last_index_of(&mut self, needle: &mut JsString, max_pos: usize) -> Option<usize> {
        self.flatten();
        needle.flatten();
        let hay_len = self.len_utf16();
        let needle_len = needle.len_utf16();
        if needle_len == 0 {
            return Some(max_pos.min(hay_len));
        }
        if needle_len > hay_len {
            return None;
        }
        let search_end = max_pos.min(hay_len - needle_len);
        match (&self.data, &needle.data) {
            (JsStringData::Latin1(h), JsStringData::Latin1(n)) => {
                (0..=search_end).rev().find(|&i| &h[i..i + n.len()] == n.as_slice())
            }
            (JsStringData::Utf16(h), JsStringData::Utf16(n)) => {
                (0..=search_end).rev().find(|&i| &h[i..i + n.len()] == n.as_slice())
            }
            (JsStringData::Latin1(h), JsStringData::Utf16(n)) => {
                (0..=search_end).rev().find(|&i| h[i..i + n.len()].iter().zip(n.iter()).all(|(&a, &b)| u16::from(a) == b))
            }
            (JsStringData::Utf16(h), JsStringData::Latin1(n)) => {
                (0..=search_end).rev().find(|&i| h[i..i + n.len()].iter().zip(n.iter()).all(|(&a, &b)| a == u16::from(b)))
            }
            _ => None,
        }
    }

    pub fn slice_alloc(heap: &mut GcHeap, mut s: GcPtr<JsString>, start: usize, end: usize) -> GcPtr<JsString> {
        if start >= end {
            return JsString::from_str_alloc(heap, "");
        }
        s.flatten();
        match &s.data {
            JsStringData::Latin1(b) => {
                let sub = b[start..end].to_vec();
                heap.alloc(GcKind::String, JsString { data: JsStringData::Latin1(sub) })
            }
            JsStringData::Utf16(u) => {
                let sub = u[start..end].to_vec();
                heap.alloc(GcKind::String, JsString { data: JsStringData::Utf16(sub) })
            }
            JsStringData::Rope { .. } => unreachable!(),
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
