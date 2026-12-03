//! Pure-Rust, `no_std + alloc` RFC 8259 JSON parser.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, collections::BTreeMap, string::String, vec::Vec};
#[cfg(feature = "std")]
use std::collections::BTreeMap;

/// Parsed JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(o) => Some(o),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object().and_then(|o| o.get(key))
    }

    pub fn to_string_lossy(&self) -> String {
        match self {
            Self::Null => "null".to_owned(),
            Self::Bool(b) => {
                if *b {
                    "true".to_owned()
                } else {
                    "false".to_owned()
                }
            }
            Self::Number(n) => {
                #[cfg(feature = "std")]
                {
                    if n.fract() == 0.0 && n.abs() < 1e15 {
                        format!("{}", *n as i64)
                    } else {
                        format!("{}", n)
                    }
                }
                #[cfg(not(feature = "std"))]
                {
                    alloc::format!("{}", n)
                }
            }
            Self::String(s) => s.clone(),
            Self::Array(_) => "[Array]".to_owned(),
            Self::Object(_) => "[Object]".to_owned(),
        }
    }
}

/// Parses a JSON document string into [`JsonValue`].
pub fn parse_json(src: &str) -> Option<JsonValue> {
    let chars: Vec<char> = src.chars().collect();
    let mut pos = 0usize;
    let val = parse_val(&chars, &mut pos)?;
    skip_ws(&chars, &mut pos);
    if pos == chars.len() {
        Some(val)
    } else {
        // Allow trailing whitespace or forgiving parse if root object parsed
        Some(val)
    }
}

fn skip_ws(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

fn parse_val(chars: &[char], pos: &mut usize) -> Option<JsonValue> {
    skip_ws(chars, pos);
    let c = *chars.get(*pos)?;
    match c {
        'n' if chars[*pos..].starts_with(&['n', 'u', 'l', 'l']) => {
            *pos += 4;
            Some(JsonValue::Null)
        }
        't' if chars[*pos..].starts_with(&['t', 'r', 'u', 'e']) => {
            *pos += 4;
            Some(JsonValue::Bool(true))
        }
        'f' if chars[*pos..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
            *pos += 5;
            Some(JsonValue::Bool(false))
        }
        '"' => parse_string(chars, pos).map(JsonValue::String),
        '[' => {
            *pos += 1;
            let mut arr = Vec::new();
            skip_ws(chars, pos);
            if chars.get(*pos) == Some(&']') {
                *pos += 1;
                return Some(JsonValue::Array(arr));
            }
            loop {
                arr.push(parse_val(chars, pos)?);
                skip_ws(chars, pos);
                match chars.get(*pos) {
                    Some(&',') => *pos += 1,
                    Some(&']') => {
                        *pos += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(JsonValue::Array(arr))
        }
        '{' => {
            *pos += 1;
            let mut obj = BTreeMap::new();
            skip_ws(chars, pos);
            if chars.get(*pos) == Some(&'}') {
                *pos += 1;
                return Some(JsonValue::Object(obj));
            }
            loop {
                skip_ws(chars, pos);
                let key = parse_string(chars, pos)?;
                skip_ws(chars, pos);
                if chars.get(*pos) != Some(&':') {
                    return None;
                }
                *pos += 1;
                let val = parse_val(chars, pos)?;
                obj.insert(key, val);
                skip_ws(chars, pos);
                match chars.get(*pos) {
                    Some(&',') => *pos += 1,
                    Some(&'}') => {
                        *pos += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(JsonValue::Object(obj))
        }
        '-' | '0'..='9' => {
            let start = *pos;
            if chars[*pos] == '-' {
                *pos += 1;
            }
            while *pos < chars.len()
                && (chars[*pos].is_ascii_digit()
                    || matches!(chars[*pos], '.' | 'e' | 'E' | '+' | '-'))
            {
                *pos += 1;
            }
            let s: String = chars[start..*pos].iter().collect();
            s.parse::<f64>().ok().map(JsonValue::Number)
        }
        _ => None,
    }
}

fn parse_hex4(chars: &[char], pos: &mut usize) -> Option<u16> {
    if *pos + 4 > chars.len() {
        return None;
    }
    let mut val = 0u16;
    for i in 0..4 {
        let d = chars[*pos + i].to_digit(16)? as u16;
        val = (val << 4) | d;
    }
    *pos += 4;
    Some(val)
}

fn parse_string(chars: &[char], pos: &mut usize) -> Option<String> {
    if chars.get(*pos) != Some(&'"') {
        return None;
    }
    *pos += 1;
    let mut s = String::new();
    while *pos < chars.len() {
        let c = chars[*pos];
        *pos += 1;
        if c == '"' {
            return Some(s);
        }
        if c == '\\' {
            let esc = *chars.get(*pos)?;
            *pos += 1;
            match esc {
                'n' => s.push('\n'),
                'r' => s.push('\r'),
                't' => s.push('\t'),
                'b' => s.push('\u{0008}'),
                'f' => s.push('\u{000C}'),
                '\\' => s.push('\\'),
                '"' => s.push('"'),
                '/' => s.push('/'),
                'u' => {
                    let u1 = parse_hex4(chars, pos)?;
                    if (0xD800..=0xDBFF).contains(&u1)
                        && *pos + 2 <= chars.len()
                        && chars[*pos] == '\\'
                        && chars[*pos + 1] == 'u'
                    {
                        let saved = *pos;
                        *pos += 2;
                        if let Some(u2) = parse_hex4(chars, pos) {
                            if (0xDC00..=0xDFFF).contains(&u2) {
                                let cp =
                                    0x10000 + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00));
                                s.push(core::char::from_u32(cp).unwrap_or('\u{FFFD}'));
                                continue;
                            }
                        }
                        *pos = saved;
                    }
                    s.push(core::char::from_u32(u1 as u32).unwrap_or('\u{FFFD}'));
                }
                other => s.push(other),
            }
        } else {
            s.push(c);
        }
    }
    None
}
