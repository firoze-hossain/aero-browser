//! # Aero HTML5 Parser & Tree Builder
//!
//! A fast, zero-dependency, `no_std + alloc` pure-Rust HTML5 tokenizer and DOM tree builder.
//! Handles arbitrary real-world HTML, implicit tag closing (`<p>`, `<li>`, `<td>`, `<tr>`, etc.),
//! void elements, raw-text elements (`<script>`, `<style>`, `<textarea>`, `<title>`),
//! CDATA sections, SVG/MathML foreign tags, and HTML5 character entities.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{borrow::ToOwned, string::String, vec::Vec};

use crate::dom::{ArenaDom, Namespace, QuirksMode};

/// Decodes raw HTML bytes using BOM, HTTP `Content-Type` charset, `<meta charset>` prescan,
/// UTF-8 validation, or WHATWG `windows-1252` fallback (`no_std + alloc`).
pub fn decode_html_bytes(bytes: &[u8], content_type_charset: Option<&str>) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false);
    }

    let declared = content_type_charset
        .map(|s| s.trim().to_ascii_lowercase())
        .or_else(|| prescan_meta_charset(&bytes[..bytes.len().min(2048)]));

    if let Some(ref enc) = declared {
        if enc == "utf-16le" || enc == "utf-16" {
            return decode_utf16(bytes, true);
        }
        if enc == "utf-16be" {
            return decode_utf16(bytes, false);
        }
        if matches!(
            enc.as_str(),
            "windows-1252" | "cp1252" | "iso-8859-1" | "latin1" | "iso_8859-1"
        ) {
            return decode_windows_1252(bytes);
        }
    }

    match core::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => decode_windows_1252(bytes),
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let u = if little_endian {
            u16::from_le_bytes([bytes[i], bytes[i + 1]])
        } else {
            u16::from_be_bytes([bytes[i], bytes[i + 1]])
        };
        units.push(u);
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

fn decode_windows_1252(bytes: &[u8]) -> String {
    const C1_MAP: [char; 32] = [
        '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}',
        '\u{017D}', '\u{FFFD}', '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 0x80 {
            out.push(b as char);
        } else if b <= 0x9F {
            out.push(C1_MAP[(b - 0x80) as usize]);
        } else {
            out.push(b as char);
        }
    }
    out
}

fn prescan_meta_charset(head: &[u8]) -> Option<String> {
    let lossy = String::from_utf8_lossy(head).to_ascii_lowercase();
    if let Some(idx) = lossy.find("charset=") {
        let rest = &lossy[idx + 8..];
        let trimmed = rest.trim_start_matches(['"', '\'', ' ']);
        let end = trimmed
            .find(|c: char| c == '"' || c == '\'' || c == ';' || c == '>' || c.is_whitespace())
            .unwrap_or(trimmed.len());
        let label = trimmed[..end].trim();
        if !label.is_empty() {
            return Some(label.to_owned());
        }
    }
    None
}

/// Decodes HTML5 named and numeric character entities into Unicode characters.
pub fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '&' {
            let mut entity = String::new();
            let mut found_semi = false;
            while let Some(&next_c) = chars.peek() {
                if next_c == ';' {
                    chars.next();
                    found_semi = true;
                    break;
                } else if (next_c.is_alphanumeric() || next_c == '#') && entity.len() < 16 {
                    entity.push(chars.next().unwrap());
                } else {
                    break;
                }
            }

            if let Some(decoded) = decode_named_or_numeric(&entity) {
                out.push(decoded);
            } else {
                out.push('&');
                out.push_str(&entity);
                if found_semi {
                    out.push(';');
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn decode_named_or_numeric(entity: &str) -> Option<char> {
    match entity {
        "amp" | "AMP" => Some('&'),
        "lt" | "LT" => Some('<'),
        "gt" | "GT" => Some('>'),
        "quot" | "QUOT" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        "ensp" | "emsp" | "thinsp" => Some(' '),
        "copy" | "COPY" => Some('©'),
        "reg" | "REG" => Some('®'),
        "trade" => Some('™'),
        "bull" => Some('•'),
        "middot" => Some('·'),
        "mdash" => Some('—'),
        "ndash" => Some('–'),
        "hellip" => Some('…'),
        "lsquo" => Some('‘'),
        "rsquo" => Some('’'),
        "ldquo" => Some('“'),
        "rdquo" => Some('”'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "lsaquo" => Some('‹'),
        "rsaquo" => Some('›'),
        "euro" => Some('€'),
        "pound" => Some('£'),
        "yen" => Some('¥'),
        "cent" => Some('¢'),
        "curren" => Some('¤'),
        "sect" => Some('§'),
        "para" => Some('¶'),
        "deg" => Some('°'),
        "plusmn" => Some('±'),
        "times" => Some('×'),
        "divide" => Some('÷'),
        "frac12" => Some('½'),
        "frac14" => Some('¼'),
        "frac34" => Some('¾'),
        "larr" => Some('←'),
        "uarr" => Some('↑'),
        "rarr" => Some('→'),
        "darr" => Some('↓'),
        "harr" => Some('↔'),
        "crarr" => Some('↵'),
        "lArr" => Some('⇐'),
        "rArr" => Some('⇒'),
        "hArr" => Some('⇔'),
        "ne" => Some('≠'),
        "le" => Some('≤'),
        "ge" => Some('≥'),
        "infin" => Some('∞'),
        "approx" => Some('≈'),
        "equiv" => Some('≡'),
        "check" => Some('✓'),
        "cross" => Some('✗'),
        "star" => Some('☆'),
        "starf" => Some('★'),
        "hearts" => Some('♥'),
        "spades" => Some('♠'),
        "clubs" => Some('♣'),
        "diams" => Some('♦'),
        s if s.starts_with("#x") || s.starts_with("#X") => u32::from_str_radix(&s[2..], 16)
            .ok()
            .map(|v| core::char::from_u32(v).unwrap_or('\u{FFFD}')),
        s if s.starts_with('#') => s[1..]
            .parse::<u32>()
            .ok()
            .map(|v| core::char::from_u32(v).unwrap_or('\u{FFFD}')),
        _ => None,
    }
}

/// Consolidated HTML5 DOM parser facade backed directly by [`crate::html_spec::HtmlTreeBuilder`].
pub struct HtmlParser;

impl HtmlParser {
    /// Parses the HTML string directly into the single-arena [`ArenaDom`].
    pub fn parse(html: &str) -> ArenaDom {
        crate::html_spec::HtmlTreeBuilder::parse_document(html)
    }

    /// Parses the HTML string and returns both the [`ArenaDom`] and its WHATWG `QuirksMode`.
    pub fn parse_with_quirks(html: &str) -> (ArenaDom, QuirksMode) {
        let arena = Self::parse_to_arena(html);
        let qm = arena.quirks_mode;
        (arena, qm)
    }

    /// Parses the HTML string directly into a single-arena `ArenaDom` (`NodeId(u32)`).
    pub fn parse_to_arena(html: &str) -> ArenaDom {
        crate::html_spec::HtmlTreeBuilder::parse_document(html)
    }

    /// Parses an HTML fragment (e.g. for `innerHTML` assignment).
    pub fn parse_fragment(html: &str) -> ArenaDom {
        crate::html_spec::HtmlTreeBuilder::parse_fragment(html, Some("body"), Namespace::Html)
    }
}
