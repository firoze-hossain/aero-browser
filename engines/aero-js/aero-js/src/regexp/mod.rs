//! Real ECMAScript RegExp Engine backed by `regress` (ECMA-262 ES2025).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Debug, Clone)]
pub struct CompiledRegExp {
    pub pattern: String,
    pub flags: String,
    pub ignore_case: bool,
    pub global: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub unicode: bool,
    pub unicode_sets: bool,
    pub sticky: bool,
    pub has_indices: bool,
    pub num_groups: usize,
    pub group_names: Vec<Option<String>>,
    pub last_index: usize,
    regex: regress::Regex,
}

impl CompiledRegExp {
    pub fn compile(pattern: &str, flags: &str) -> Result<Self, String> {
        let mut ignore_case = false;
        let mut global = false;
        let mut multiline = false;
        let mut dot_all = false;
        let mut unicode = false;
        let mut unicode_sets = false;
        let mut sticky = false;
        let mut has_indices = false;
        let mut seen_mask: u8 = 0;

        for ch in flags.chars() {
            let bit = match ch {
                'i' => {
                    ignore_case = true;
                    1u8 << 0
                }
                'g' => {
                    global = true;
                    1u8 << 1
                }
                'm' => {
                    multiline = true;
                    1u8 << 2
                }
                's' => {
                    dot_all = true;
                    1u8 << 3
                }
                'u' => {
                    unicode = true;
                    1u8 << 4
                }
                'v' => {
                    unicode_sets = true;
                    1u8 << 5
                }
                'y' => {
                    sticky = true;
                    1u8 << 6
                }
                'd' => {
                    has_indices = true;
                    1u8 << 7
                }
                other => {
                    return Err(format!(
                        "SyntaxError: Invalid regular expression flag '{other}'"
                    ));
                }
            };
            if (seen_mask & bit) != 0 {
                return Err(format!(
                    "SyntaxError: Duplicate regular expression flag '{ch}'"
                ));
            }
            seen_mask |= bit;
        }
        if unicode && unicode_sets {
            return Err(String::from(
                "SyntaxError: Invalid regular expression flags 'u' and 'v'",
            ));
        }

        let rflags = regress::Flags {
            icase: ignore_case,
            multiline,
            dot_all,
            no_opt: false,
            unicode,
            unicode_sets,
        };
        let regex = regress::Regex::with_flags(pattern, rflags)
            .map_err(|e| format!("SyntaxError: Invalid regular expression: {e}"))?;

        let group_names = extract_group_names(pattern);
        let num_groups = group_names.len();

        Ok(Self {
            pattern: pattern.to_string(),
            flags: flags.to_string(),
            ignore_case,
            global,
            multiline,
            dot_all,
            unicode,
            unicode_sets,
            sticky,
            has_indices,
            num_groups,
            group_names,
            last_index: 0,
            regex,
        })
    }

    pub fn test(&mut self, input: &str) -> bool {
        self.exec(input).is_some()
    }

    pub fn exec(&mut self, input: &str) -> Option<(usize, usize, Vec<Option<String>>)> {
        let start = if self.global || self.sticky {
            self.last_index
        } else {
            0
        };
        if let Some((s, e, groups)) = self.exec_at(input, start) {
            if self.sticky && s != start {
                self.last_index = 0;
                return None;
            }
            if self.global || self.sticky {
                self.last_index = e;
            }
            Some((s, e, groups))
        } else {
            if self.global || self.sticky {
                self.last_index = 0;
            }
            None
        }
    }

    pub fn find_all_global(&self, input: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut byte_pos = 0usize;
        while byte_pos <= input.len() {
            let Some(m) = self.regex.find_from(input, byte_pos).next() else {
                break;
            };
            let s = m.start();
            let e = m.end();
            out.push((s, e));
            if e > s {
                byte_pos = e;
            } else if byte_pos < input.len() {
                let ch_len = input[byte_pos..].chars().next().map_or(1, char::len_utf8);
                byte_pos += ch_len;
            } else {
                break;
            }
        }
        out
    }

    pub fn exec_at(
        &self,
        input: &str,
        start_char_idx: usize,
    ) -> Option<(usize, usize, Vec<Option<String>>)> {
        let ascii = input.is_ascii();
        let byte_start = if ascii {
            if start_char_idx > input.len() {
                return None;
            }
            start_char_idx
        } else {
            char_idx_to_byte(input, start_char_idx)?
        };
        let m = self.regex.find_from(input, byte_start).next()?;
        if self.sticky && m.start() != byte_start {
            return None;
        }
        let (s_char, e_char) = if ascii {
            (m.start(), m.end())
        } else {
            let s = input[..m.start()].chars().count();
            let e = s + input[m.start()..m.end()].chars().count();
            (s, e)
        };
        let mut groups = Vec::with_capacity(m.captures.len());
        for cap in &m.captures {
            groups.push(cap.as_ref().map(|r| input[r.clone()].to_string()));
        }
        Some((s_char, e_char, groups))
    }

    pub fn exec_at_with_indices(
        &self,
        input: &str,
        start_char_idx: usize,
    ) -> Option<(usize, usize, Vec<Option<(usize, usize, String)>>)> {
        let byte_start = char_idx_to_byte(input, start_char_idx)?;
        let m = self.regex.find_from(input, byte_start).next()?;
        if self.sticky && m.start() != byte_start {
            return None;
        }
        let s_char = input[..m.start()].chars().count();
        let e_char = s_char + input[m.start()..m.end()].chars().count();
        let mut groups = Vec::with_capacity(m.captures.len());
        for cap in &m.captures {
            groups.push(cap.as_ref().map(|r| {
                let gs = input[..r.start].chars().count();
                let ge = gs + input[r.start..r.end].chars().count();
                (gs, ge, input[r.clone()].to_string())
            }));
        }
        Some((s_char, e_char, groups))
    }

    pub fn replace(&mut self, input: &str, repl: &str) -> String {
        let chars: Vec<char> = input.chars().collect();
        let mut out = String::new();
        let mut pos = 0usize;
        while pos <= chars.len() {
            if let Some((s, e, _)) = self.exec_at(input, pos) {
                for &ch in &chars[pos..s] {
                    out.push(ch);
                }
                out.push_str(repl);
                if !self.global {
                    for &ch in &chars[e..] {
                        out.push(ch);
                    }
                    return out;
                }
                pos = if e == s { e + 1 } else { e };
                if e == s && pos <= chars.len() && s < chars.len() {
                    out.push(chars[s]);
                }
            } else {
                for &ch in &chars[pos..] {
                    out.push(ch);
                }
                break;
            }
        }
        out
    }

    pub fn split(&mut self, input: &str) -> Vec<String> {
        let chars: Vec<char> = input.chars().collect();
        if chars.is_empty() {
            return if self.exec_at(input, 0).is_some() {
                Vec::new()
            } else {
                alloc::vec![String::new()]
            };
        }
        let mut out = Vec::new();
        let mut pos = 0usize;
        let mut last_end = 0usize;
        while pos <= chars.len() {
            if let Some((s, e, _)) = self.exec_at(input, pos) {
                if e == s && e == last_end {
                    if pos >= chars.len() {
                        break;
                    }
                    pos += 1;
                    continue;
                }
                out.push(chars[last_end..s].iter().collect());
                last_end = e;
                pos = if e == s { e + 1 } else { e };
            } else {
                break;
            }
        }
        out.push(chars[last_end..].iter().collect());
        out
    }
}

fn char_idx_to_byte(s: &str, char_idx: usize) -> Option<usize> {
    if char_idx == 0 {
        return Some(0);
    }
    let mut count = 0usize;
    for (byte_idx, _) in s.char_indices() {
        if count == char_idx {
            return Some(byte_idx);
        }
        count += 1;
    }
    if count == char_idx {
        Some(s.len())
    } else {
        None
    }
}

fn extract_group_names(pattern: &str) -> Vec<Option<String>> {
    let mut names = Vec::new();
    let bytes = pattern.as_bytes();
    let mut i = 0;
    let mut in_class = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 2;
            continue;
        }
        if b == b'[' && !in_class {
            in_class = true;
            i += 1;
            continue;
        }
        if b == b']' && in_class {
            in_class = false;
            i += 1;
            continue;
        }
        if !in_class && b == b'(' {
            if bytes.get(i + 1) == Some(&b'?') {
                if bytes.get(i + 2) == Some(&b'<')
                    && !matches!(bytes.get(i + 3), Some(b'=') | Some(b'!'))
                {
                    if let Some(rel_end) = bytes[i + 3..].iter().position(|&c| c == b'>') {
                        let name = core::str::from_utf8(&bytes[i + 3..i + 3 + rel_end])
                            .unwrap_or("")
                            .to_string();
                        names.push(Some(name));
                        i += 4 + rel_end;
                        continue;
                    }
                }
                // Non-capturing / lookaround group
                i += 2;
                continue;
            }
            names.push(None);
        }
        i += 1;
    }
    names
}
