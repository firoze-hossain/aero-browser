//! ES2025 Lexer with line:col spans, template literals, regex context, BigInt, and `#private`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: u32,
    pub col: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokKind {
    Num(f64),
    LegacyOctalNum(f64),
    BigInt(String),
    Str(String),
    LegacyStr(String),
    Template(Vec<String>, Vec<String>),
    RegExp(String, String),
    Ident(String),
    PrivateIdent(String),
    Kw(Kw),
    Plus,
    Minus,
    Star,
    StarStar,
    Slash,
    Percent,
    PlusPlus,
    MinusMinus,
    Assign,
    PlusAssign,
    MinusAssign,
    StarAssign,
    SlashAssign,
    ModAssign,
    ExpAssign,
    ShlAssign,
    ShrAssign,
    UShrAssign,
    BitAndAssign,
    BitOrAssign,
    BitXorAssign,
    AndAndAssign,
    OrOrAssign,
    NullishAssign,
    EqEq,
    EqEqEq,
    BangEq,
    BangEqEq,
    Lt,
    Le,
    Gt,
    Ge,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
    AndAnd,
    OrOr,
    Nullish,
    OptChain,
    Bang,
    Question,
    Colon,
    Dot,
    DotDotDot,
    Comma,
    Semi,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Arrow,
    Eof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kw {
    Let,
    Const,
    Var,
    Function,
    Return,
    If,
    Else,
    While,
    Do,
    For,
    Switch,
    Case,
    Default,
    Break,
    Continue,
    True,
    False,
    Null,
    Undefined,
    Try,
    Catch,
    Finally,
    Throw,
    Typeof,
    Void,
    Delete,
    Instanceof,
    In,
    Class,
    Extends,
    Super,
    New,
    This,
    Async,
    Await,
    Yield,
    Import,
    Export,
    With,
}

impl Kw {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Let => "let",
            Self::Const => "const",
            Self::Var => "var",
            Self::Function => "function",
            Self::Return => "return",
            Self::If => "if",
            Self::Else => "else",
            Self::While => "while",
            Self::Do => "do",
            Self::For => "for",
            Self::Switch => "switch",
            Self::Case => "case",
            Self::Default => "default",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::True => "true",
            Self::False => "false",
            Self::Null => "null",
            Self::Undefined => "undefined",
            Self::Try => "try",
            Self::Catch => "catch",
            Self::Finally => "finally",
            Self::Throw => "throw",
            Self::Typeof => "typeof",
            Self::Void => "void",
            Self::Delete => "delete",
            Self::Instanceof => "instanceof",
            Self::In => "in",
            Self::Class => "class",
            Self::Extends => "extends",
            Self::Super => "super",
            Self::New => "new",
            Self::This => "this",
            Self::Async => "async",
            Self::Await => "await",
            Self::Yield => "yield",
            Self::Import => "import",
            Self::Export => "export",
            Self::With => "with",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokKind,
    pub span: Span,
    pub offset: u32,
}

pub fn tokenize(src: &str) -> Result<Vec<Token>, String> {
    let b = src.as_bytes();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut line_start = 0usize;
    let mut out: Vec<Token> = Vec::new();
    let mut paren_is_ctrl: Vec<bool> = Vec::new();
    let mut last_rparen_was_ctrl = false;

    while i < b.len() {
        let c = b[i];
        if c == b'\n' {
            i += 1;
            line += 1;
            line_start = i;
            continue;
        }
        if c.is_ascii_whitespace() || c == 0x0B || c == 0x0C {
            i += 1;
            continue;
        }
        if !c.is_ascii()
            && let Some(ch) = src[i..].chars().next()
            && (ch.is_whitespace() || ch == '\u{FEFF}')
        {
            if ch == '\u{2028}' || ch == '\u{2029}' {
                line += 1;
                line_start = i + ch.len_utf8();
            }
            i += ch.len_utf8();
            continue;
        }
        // Single-line comment or Annex B `<!--`
        if (c == b'/' && i + 1 < b.len() && b[i + 1] == b'/')
            || (src[i..].starts_with("<!--"))
        {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Multi-line comment
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                if b[i] == b'\n' {
                    line += 1;
                    line_start = i + 1;
                }
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }

        let tok_offset = i as u32;
        let span = Span {
            line,
            col: (i - line_start + 1) as u32,
        };

        // Regex literal context
        if c == b'/'
            && (matches!(out.last().map(|t| &t.kind), Some(TokKind::RParen)) && last_rparen_was_ctrl
                || !matches!(
                    out.last().map(|t| &t.kind),
                    Some(
                        TokKind::Num(_)
                            | TokKind::LegacyOctalNum(_)
                            | TokKind::BigInt(_)
                            | TokKind::Str(_)
                            | TokKind::LegacyStr(_)
                            | TokKind::Template(_, _)
                            | TokKind::RegExp(_, _)
                            | TokKind::Ident(_)
                            | TokKind::PrivateIdent(_)
                            | TokKind::RParen
                            | TokKind::RBracket
                            | TokKind::PlusPlus
                            | TokKind::MinusMinus
                            | TokKind::Kw(
                                Kw::True | Kw::False | Kw::Null | Kw::Undefined | Kw::This
                            )
                    )
                ))
        {
            i += 1;
            let mut pat = String::new();
            let mut in_class = false;
            while i < b.len() {
                let rc = b[i];
                if rc == b'\n' || rc == b'\r' || (rc == 0xE2 && i + 2 < b.len() && b[i + 1] == 0x80 && (b[i + 2] == 0xA8 || b[i + 2] == 0xA9)) {
                    return Err(format!("SyntaxError ({}:{}): unterminated regex", span.line, span.col));
                }
                if rc == b'\\' {
                    if i + 1 >= b.len() {
                        return Err(format!("SyntaxError ({}:{}): unterminated regex", span.line, span.col));
                    }
                    let next = b[i + 1];
                    if next == b'\n' || next == b'\r' || (next == 0xE2 && i + 3 < b.len() && b[i + 2] == 0x80 && (b[i + 3] == 0xA8 || b[i + 3] == 0xA9)) {
                        return Err(format!("SyntaxError ({}:{}): unterminated regex", span.line, span.col));
                    }
                    pat.push('\\');
                    let ch = src[i + 1..].chars().next().unwrap();
                    pat.push(ch);
                    i += 1 + ch.len_utf8();
                    continue;
                }
                if rc == b'[' {
                    in_class = true;
                } else if rc == b']' {
                    in_class = false;
                } else if rc == b'/' && !in_class {
                    break;
                }
                let ch = src[i..].chars().next().unwrap();
                pat.push(ch);
                i += ch.len_utf8();
            }
            if i >= b.len() || b[i] != b'/' || pat.is_empty() {
                return Err(format!("SyntaxError ({}:{}): unterminated regex", span.line, span.col));
            }
            i += 1;
            let mut flags = String::new();
            while i < b.len() && b[i].is_ascii_alphabetic() {
                flags.push(b[i] as char);
                i += 1;
            }
            out.push(Token {
                kind: TokKind::RegExp(pat, flags),
                span,
                offset: tok_offset,
            });
            continue;
        }

        // Template literal
        if c == b'`' {
            i += 1;
            let mut parts = Vec::new();
            let mut exprs = Vec::new();
            let mut cur = String::new();
            while i < b.len() && b[i] != b'`' {
                if b[i] == b'\n' {
                    line += 1;
                    line_start = i + 1;
                }
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 1;
                    match b[i] {
                        b'n' => cur.push('\n'),
                        b'r' => cur.push('\r'),
                        b't' => cur.push('\t'),
                        other => cur.push(other as char),
                    }
                    i += 1;
                } else if b[i] == b'$' && i + 1 < b.len() && b[i + 1] == b'{' {
                    parts.push(core::mem::take(&mut cur));
                    i += 2;
                    let expr_start = i;
                    let mut depth = 1usize;
                    while i < b.len() && depth > 0 {
                        match b[i] {
                            b'{' => depth += 1,
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            b'\'' | b'"' => {
                                let q = b[i];
                                i += 1;
                                while i < b.len() && b[i] != q {
                                    if b[i] == b'\\' {
                                        i += 1;
                                    }
                                    i += 1;
                                }
                            }
                            b'`' => {
                                i += 1;
                                skip_template_literal(b, &mut i);
                                continue;
                            }
                            b'/' if i + 1 < b.len() && b[i + 1] == b'/' => {
                                i += 2;
                                while i < b.len() && b[i] != b'\n' {
                                    i += 1;
                                }
                            }
                            b'/' if i + 1 < b.len() && b[i + 1] == b'*' => {
                                i += 2;
                                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                                    i += 1;
                                }
                                i += 1;
                            }
                            b'/' => {
                                // Check if previous non-whitespace byte can precede a RegExp literal
                                let mut j = i;
                                while j > expr_start && b[j - 1].is_ascii_whitespace() {
                                    j -= 1;
                                }
                                let prev_is_kw = if j > expr_start {
                                    let seg = &b[expr_start..j];
                                    ["return", "throw", "case", "delete", "typeof", "void", "await", "yield", "in", "of", "instanceof", "else", "do"]
                                        .iter()
                                        .any(|kw| {
                                            let kb = kw.as_bytes();
                                            seg.ends_with(kb)
                                                && (seg.len() == kb.len()
                                                    || !(seg[seg.len() - kb.len() - 1].is_ascii_alphanumeric()
                                                        || seg[seg.len() - kb.len() - 1] == b'_'
                                                        || seg[seg.len() - kb.len() - 1] == b'$'))
                                        })
                                } else {
                                    false
                                };
                                let is_regex = j == expr_start
                                    || prev_is_kw
                                    || matches!(
                                        b[j - 1],
                                        b'(' | b'[' | b'{' | b',' | b';' | b':' | b'?' | b'!' | b'~'
                                            | b'=' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%'
                                            | b'&' | b'|' | b'^'
                                    );
                                if is_regex {
                                    i += 1;
                                    let mut in_class = false;
                                    while i < b.len() {
                                        if b[i] == b'\\' {
                                            i += 2;
                                            continue;
                                        }
                                        if b[i] == b'[' {
                                            in_class = true;
                                        } else if b[i] == b']' {
                                            in_class = false;
                                        } else if !in_class && b[i] == b'/' {
                                            break;
                                        } else if b[i] == b'\n' || b[i] == b'\r' {
                                            break;
                                        }
                                        i += 1;
                                    }
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    if depth != 0 {
                        return Err(format!(
                            "SyntaxError ({}:{}): unterminated template expression",
                            span.line, span.col
                        ));
                    }
                    exprs.push(src[expr_start..i].to_string());
                    i += 1;
                } else {
                    let ch = src[i..].chars().next().unwrap();
                    cur.push(ch);
                    i += ch.len_utf8();
                }
            }
            if i >= b.len() {
                return Err(format!(
                    "SyntaxError ({}:{}): unterminated template literal",
                    span.line, span.col
                ));
            }
            i += 1;
            parts.push(cur);
            out.push(Token {
                kind: TokKind::Template(parts, exprs),
                span,
                offset: tok_offset,
            });
            continue;
        }

        // String literal
        if c == b'\'' || c == b'"' {
            let q = c;
            i += 1;
            let mut s = String::new();
            let mut is_legacy_esc = false;
            while i < b.len() && b[i] != q {
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 1;
                    match b[i] {
                        b'n' => { s.push('\n'); i += 1; }
                        b'r' => { s.push('\r'); i += 1; }
                        b't' => { s.push('\t'); i += 1; }
                        b'b' => { s.push('\x08'); i += 1; }
                        b'f' => { s.push('\x0C'); i += 1; }
                        b'v' => { s.push('\x0B'); i += 1; }
                        b'0' => {
                            if i + 1 < b.len() && b[i + 1].is_ascii_digit() {
                                is_legacy_esc = true;
                                if b[i + 1] <= b'7' {
                                    let mut oct = 0u32;
                                    let mut cnt = 0;
                                    while i + 1 < b.len() && cnt < 3 && matches!(b[i + 1], b'0'..=b'7') {
                                        i += 1;
                                        oct = oct * 8 + (b[i] - b'0') as u32;
                                        cnt += 1;
                                    }
                                    s.push(char::from_u32(oct).unwrap_or('\0'));
                                    i += 1;
                                } else {
                                    s.push('\0');
                                    i += 1;
                                }
                            } else {
                                s.push('\0');
                                i += 1;
                            }
                        }
                        b'1'..=b'7' => {
                            is_legacy_esc = true;
                            let mut oct = (b[i] - b'0') as u32;
                            if i + 1 < b.len() && matches!(b[i + 1], b'0'..=b'7') {
                                i += 1;
                                oct = oct * 8 + (b[i] - b'0') as u32;
                                if oct <= 31 && i + 1 < b.len() && matches!(b[i + 1], b'0'..=b'7') {
                                    i += 1;
                                    oct = oct * 8 + (b[i] - b'0') as u32;
                                }
                            }
                            s.push(char::from_u32(oct).unwrap_or('\0'));
                            i += 1;
                        }
                        b'8' | b'9' => {
                            is_legacy_esc = true;
                            s.push(b[i] as char);
                            i += 1;
                        }
                        b'x' => {
                            if i + 2 < b.len()
                                && let Ok(hex) = core::str::from_utf8(&b[i + 1..i + 3])
                                && let Ok(v) = u8::from_str_radix(hex, 16)
                            {
                                s.push(v as char);
                                i += 3;
                            } else {
                                return Err(format!("SyntaxError ({}:{}): invalid hex escape", span.line, span.col));
                            }
                        }
                        b'u' => {
                            if i + 1 < b.len() && b[i + 1] == b'{' {
                                if let Some(end) = b[i + 2..].iter().position(|&ch| ch == b'}')
                                    && let Ok(hex) = core::str::from_utf8(&b[i + 2..i + 2 + end])
                                    && !hex.is_empty()
                                    && let Ok(cp) = u32::from_str_radix(hex, 16)
                                    && cp <= 0x10FFFF
                                {
                                    s.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                                    i += 3 + end;
                                } else {
                                    return Err(format!("SyntaxError ({}:{}): invalid unicode escape", span.line, span.col));
                                }
                            } else if i + 4 < b.len()
                                && let Ok(hex) = core::str::from_utf8(&b[i + 1..i + 5])
                                && let Ok(cp) = u32::from_str_radix(hex, 16)
                            {
                                if (0xD800..=0xDBFF).contains(&cp)
                                    && i + 10 < b.len()
                                    && b[i + 5] == b'\\'
                                    && b[i + 6] == b'u'
                                    && let Ok(hex2) = core::str::from_utf8(&b[i + 7..i + 11])
                                    && let Ok(cp2) = u32::from_str_radix(hex2, 16)
                                    && (0xDC00..=0xDFFF).contains(&cp2)
                                {
                                    let combined = 0x10000 + ((cp - 0xD800) << 10) + (cp2 - 0xDC00);
                                    s.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                                    i += 11;
                                } else {
                                    s.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                                    i += 5;
                                }
                            } else {
                                return Err(format!("SyntaxError ({}:{}): invalid unicode escape", span.line, span.col));
                            }
                        }
                        b'\r' => {
                            i += 1;
                            if i < b.len() && b[i] == b'\n' {
                                i += 1;
                            }
                            line += 1;
                            line_start = i;
                        }
                        b'\n' => {
                            i += 1;
                            line += 1;
                            line_start = i;
                        }
                        _ => {
                            let ch = src[i..].chars().next().unwrap();
                            if ch == '\u{2028}' || ch == '\u{2029}' {
                                i += ch.len_utf8();
                                line += 1;
                                line_start = i;
                            } else {
                                s.push(ch);
                                i += ch.len_utf8();
                            }
                        }
                    }
                } else {
                    if b[i] == b'\n' || b[i] == b'\r' {
                        return Err(format!(
                            "SyntaxError ({}:{}): unterminated string (near: {:?})",
                            span.line, span.col, &src[src.len().min(i.saturating_sub(20))..src.len().min(i + 20)]
                        ));
                    }
                    let ch = src[i..].chars().next().unwrap();
                    s.push(ch);
                    i += ch.len_utf8();
                }
            }
            if i >= b.len() {
                return Err(format!(
                    "SyntaxError ({}:{}): unterminated string (near: {:?})",
                    span.line, span.col, &src[..src.len().min(80)]
                ));
            }
            i += 1;
            out.push(Token {
                kind: if is_legacy_esc { TokKind::LegacyStr(s) } else { TokKind::Str(s) },
                span,
                offset: tok_offset,
            });
            continue;
        }

        // Numbers & BigInt (with `_` numeric separators, 0x, 0b, 0o, trailing dot `1.`)
        if c.is_ascii_digit() || (c == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
            let start = i;
            if c == b'0' && i + 1 < b.len() && matches!(b[i + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O') {
                let prefix = b[i + 1];
                let (radix, prefix_str) = match prefix {
                    b'x' | b'X' => (16u32, "0x"),
                    b'b' | b'B' => (2u32, "0b"),
                    _ => (8u32, "0o"),
                };
                i += 2;
                let mut clean = String::new();
                let mut prev_sep = true;
                while i < b.len() && (b[i].is_ascii_digit() || (radix == 16 && b[i].is_ascii_hexdigit()) || b[i] == b'_') {
                    if b[i] == b'_' {
                        if prev_sep {
                            return Err(format!("SyntaxError ({}:{}): invalid numeric separator", span.line, span.col));
                        }
                        prev_sep = true;
                    } else {
                        let ok = match radix {
                            2 => matches!(b[i], b'0' | b'1'),
                            8 => matches!(b[i], b'0'..=b'7'),
                            _ => true,
                        };
                        if !ok {
                            return Err(format!("SyntaxError ({}:{}): invalid digit in literal", span.line, span.col));
                        }
                        clean.push(b[i] as char);
                        prev_sep = false;
                    }
                    i += 1;
                }
                if prev_sep || clean.is_empty() {
                    return Err(format!("SyntaxError ({}:{}): invalid numeric literal", span.line, span.col));
                }
                if i < b.len() && b[i] == b'n' {
                    i += 1;
                    if i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' || b[i] == b'\\') {
                        return Err(format!("SyntaxError ({}:{}): identifier starts immediately after numeric literal", span.line, span.col));
                    }
                    out.push(Token {
                        kind: TokKind::BigInt(format!("{prefix_str}{clean}")),
                        span,
                        offset: tok_offset,
                    });
                    continue;
                }
                if i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_' || b[i] == b'$' || b[i] == b'\\') {
                    return Err(format!("SyntaxError ({}:{}): identifier starts immediately after numeric literal", span.line, span.col));
                }
                let val = match u64::from_str_radix(&clean, radix) {
                    Ok(v) => v as f64,
                    Err(_) => {
                        let r = radix as f64;
                        let mut acc = 0.0_f64;
                        for byte in clean.bytes() {
                            let d = match byte {
                                b'0'..=b'9' => (byte - b'0') as f64,
                                b'a'..=b'f' => (byte - b'a' + 10) as f64,
                                b'A'..=b'F' => (byte - b'A' + 10) as f64,
                                _ => {
                                    return Err(format!(
                                        "SyntaxError ({}:{}): invalid radix literal",
                                        span.line, span.col
                                    ));
                                }
                            };
                            acc = acc * r + d;
                        }
                        acc
                    }
                };
                out.push(Token {
                    kind: TokKind::Num(val),
                    span,
                    offset: tok_offset,
                });
                continue;
            }
            let mut clean = String::new();
            let mut has_dot_or_exp = false;
            let mut prev_sep = false;
            let mut had_sep = false;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                if b[i] == b'_' {
                    if prev_sep || clean.is_empty() || clean == "0" {
                        return Err(format!("SyntaxError ({}:{}): invalid numeric separator", span.line, span.col));
                    }
                    prev_sep = true;
                    had_sep = true;
                } else {
                    clean.push(b[i] as char);
                    prev_sep = false;
                }
                i += 1;
            }
            if prev_sep {
                return Err(format!("SyntaxError ({}:{}): trailing numeric separator", span.line, span.col));
            }
            if i < b.len() && b[i] == b'.' {
                has_dot_or_exp = true;
                if clean.is_empty() {
                    clean.push('0');
                }
                clean.push('.');
                i += 1;
                let mut frac_prev_sep = true;
                let mut frac_digits = 0usize;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    if b[i] == b'_' {
                        if frac_prev_sep {
                            return Err(format!("SyntaxError ({}:{}): invalid numeric separator", span.line, span.col));
                        }
                        frac_prev_sep = true;
                    } else {
                        clean.push(b[i] as char);
                        frac_prev_sep = false;
                        frac_digits += 1;
                    }
                    i += 1;
                }
                if frac_digits > 0 && frac_prev_sep {
                    return Err(format!("SyntaxError ({}:{}): trailing numeric separator", span.line, span.col));
                }
                if frac_digits == 0 {
                    clean.push('0');
                }
            }
            if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
                has_dot_or_exp = true;
                clean.push('e');
                i += 1;
                if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
                    clean.push(b[i] as char);
                    i += 1;
                }
                let mut exp_prev_sep = true;
                let mut exp_digits = 0usize;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'_') {
                    if b[i] == b'_' {
                        if exp_prev_sep {
                            return Err(format!("SyntaxError ({}:{}): invalid numeric separator", span.line, span.col));
                        }
                        exp_prev_sep = true;
                    } else {
                        clean.push(b[i] as char);
                        exp_prev_sep = false;
                        exp_digits += 1;
                    }
                    i += 1;
                }
                if exp_digits == 0 || exp_prev_sep {
                    return Err(format!("SyntaxError ({}:{}): invalid exponent", span.line, span.col));
                }
            }
            if i < b.len() && b[i] == b'n' {
                if has_dot_or_exp || (clean.len() > 1 && clean.starts_with('0')) {
                    return Err(format!("SyntaxError ({}:{}): invalid BigInt literal", span.line, span.col));
                }
                i += 1;
                if i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' || b[i] == b'\\') {
                    return Err(format!("SyntaxError ({}:{}): identifier starts immediately after numeric literal", span.line, span.col));
                }
                out.push(Token {
                    kind: TokKind::BigInt(clean),
                    span,
                    offset: tok_offset,
                });
                continue;
            }
            if i < b.len() && (b[i].is_ascii_alphabetic() || b[i] == b'_' || b[i] == b'$' || b[i] == b'\\') {
                return Err(format!("SyntaxError ({}:{}): identifier starts immediately after numeric literal", span.line, span.col));
            }
            let _ = start;
            if !has_dot_or_exp && clean.len() > 1 && clean.starts_with('0') {
                if had_sep {
                    return Err(format!("SyntaxError ({}:{}): numeric separator not allowed in legacy octal", span.line, span.col));
                }
                let is_oct = clean.bytes().all(|d| matches!(d, b'0'..=b'7'));
                let n = if is_oct {
                    u64::from_str_radix(&clean, 8).unwrap_or(0) as f64
                } else {
                    clean.parse::<f64>().unwrap_or(f64::NAN)
                };
                out.push(Token {
                    kind: TokKind::LegacyOctalNum(n),
                    span,
                    offset: tok_offset,
                });
                continue;
            }
            let n: f64 = clean
                .parse()
                .map_err(|_| format!("SyntaxError ({}:{}): invalid number", span.line, span.col))?;
            out.push(Token {
                kind: TokKind::Num(n),
                span,
                offset: tok_offset,
            });
            continue;
        }

        // Private identifier
        if c == b'#'
            && i + 1 < b.len()
            && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_' || b[i + 1] == b'$' || b[i + 1] >= 0x80 || b[i + 1] == b'\\')
        {
            i += 1;
            let mut pid = String::new();
            while i < b.len() {
                if b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$' {
                    pid.push(b[i] as char);
                    i += 1;
                } else if b[i] >= 0x80 {
                    let ch = src[i..].chars().next().unwrap();
                    pid.push(ch);
                    i += ch.len_utf8();
                } else if b[i] == b'\\' && i + 1 < b.len() && b[i + 1] == b'u' {
                    if i + 2 < b.len() && b[i + 2] == b'{' {
                        if let Some(end) = b[i + 3..].iter().position(|&ch| ch == b'}')
                            && let Ok(hex) = core::str::from_utf8(&b[i + 3..i + 3 + end])
                            && !hex.is_empty()
                            && let Ok(cp) = u32::from_str_radix(hex, 16)
                            && cp <= 0x10FFFF
                            && let Some(ch) = char::from_u32(cp)
                        {
                            pid.push(ch);
                            i += 4 + end;
                            continue;
                        }
                    } else if i + 5 < b.len()
                        && let Ok(hex) = core::str::from_utf8(&b[i + 2..i + 6])
                        && let Ok(cp) = u32::from_str_radix(hex, 16)
                        && let Some(ch) = char::from_u32(cp)
                    {
                        pid.push(ch);
                        i += 6;
                        continue;
                    }
                    return Err(format!("SyntaxError ({}:{}): invalid unicode escape in private name", span.line, span.col));
                } else {
                    break;
                }
            }
            if pid.is_empty() || pid.starts_with('\u{200C}') || pid.starts_with('\u{200D}') {
                return Err(format!("SyntaxError ({}:{}): invalid private identifier", span.line, span.col));
            }
            out.push(Token {
                kind: TokKind::PrivateIdent(pid),
                span,
                offset: tok_offset,
            });
            continue;
        }

        // Identifiers & Keywords (including UTF-8 non-ASCII identifier starts and \u escapes)
        if c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 || (c == b'\\' && i + 1 < b.len() && b[i + 1] == b'u') {
            let mut word = String::new();
            let mut had_escape = false;
            while i < b.len() {
                if b[i] == b'\\' && i + 1 < b.len() && b[i + 1] == b'u' {
                    had_escape = true;
                    if i + 2 < b.len() && b[i + 2] == b'{' {
                        if let Some(end) = b[i + 3..].iter().position(|&ch| ch == b'}')
                            && let Ok(hex) = core::str::from_utf8(&b[i + 3..i + 3 + end])
                            && !hex.is_empty()
                            && let Ok(cp) = u32::from_str_radix(hex, 16)
                            && cp <= 0x10FFFF
                            && let Some(ch) = char::from_u32(cp)
                        {
                            if word.is_empty() && (ch == '\u{200C}' || ch == '\u{200D}') {
                                return Err(format!("SyntaxError ({}:{}): invalid identifier start", span.line, span.col));
                            }
                            word.push(ch);
                            i += 4 + end;
                            continue;
                        }
                    } else if i + 5 < b.len()
                        && let Ok(hex) = core::str::from_utf8(&b[i + 2..i + 6])
                        && let Ok(cp) = u32::from_str_radix(hex, 16)
                        && let Some(ch) = char::from_u32(cp)
                    {
                        if word.is_empty() && (ch == '\u{200C}' || ch == '\u{200D}') {
                            return Err(format!("SyntaxError ({}:{}): invalid identifier start", span.line, span.col));
                        }
                        word.push(ch);
                        i += 6;
                        continue;
                    }
                    return Err(format!("SyntaxError ({}:{}): invalid unicode escape in identifier", span.line, span.col));
                }
                let ch = src[i..].chars().next().unwrap();
                let is_id_cont = ch.is_alphanumeric()
                    || ch == '_'
                    || ch == '$'
                    || ch == '\u{200C}'
                    || ch == '\u{200D}'
                    || matches!(
                        ch,
                        '\u{00B7}'
                            | '\u{0387}'
                            | '\u{1369}'..='\u{1371}'
                            | '\u{1885}'..='\u{1886}'
                            | '\u{19DA}'
                            | '\u{2118}'
                            | '\u{212E}'
                            | '\u{309B}'..='\u{309C}'
                            | '\u{0300}'..='\u{036F}'
                            | '\u{0483}'..='\u{0487}'
                            | '\u{0591}'..='\u{05BD}'
                            | '\u{064B}'..='\u{065F}'
                            | '\u{0670}'
                            | '\u{0901}'..='\u{0903}'
                            | '\u{093A}'..='\u{094F}'
                            | '\u{0981}'..='\u{0983}'
                            | '\u{09BC}'
                            | '\u{09BE}'..='\u{09C4}'
                            | '\u{09CD}'
                            | '\u{09D7}'
                            | '\u{09E2}'..='\u{09E3}'
                            | '\u{0E31}'
                            | '\u{0E34}'..='\u{0E3A}'
                            | '\u{0E47}'..='\u{0E4E}'
                            | '\u{0EB1}'
                            | '\u{0EB4}'..='\u{0EBC}'
                            | '\u{0EC8}'..='\u{0ECD}'
                            | '\u{102B}'..='\u{103E}'
                            | '\u{1056}'..='\u{1059}'
                            | '\u{105E}'..='\u{1060}'
                            | '\u{1062}'..='\u{1064}'
                            | '\u{1067}'..='\u{106D}'
                            | '\u{1071}'..='\u{1074}'
                            | '\u{1082}'..='\u{108D}'
                            | '\u{108F}'
                            | '\u{109A}'..='\u{109D}'
                            | '\u{17B4}'..='\u{17D3}'
                            | '\u{17DD}'
                            | '\u{FE00}'..='\u{FE0F}'
                            | '\u{FE20}'..='\u{FE2F}'
                    );
                if word.is_empty() || is_id_cont {
                    word.push(ch);
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
            let kw = if had_escape { None } else { match word.as_str() {
                "let" => Some(Kw::Let),
                "const" => Some(Kw::Const),
                "var" => Some(Kw::Var),
                "function" => Some(Kw::Function),
                "return" => Some(Kw::Return),
                "if" => Some(Kw::If),
                "else" => Some(Kw::Else),
                "while" => Some(Kw::While),
                "do" => Some(Kw::Do),
                "for" => Some(Kw::For),
                "switch" => Some(Kw::Switch),
                "case" => Some(Kw::Case),
                "default" => Some(Kw::Default),
                "break" => Some(Kw::Break),
                "continue" => Some(Kw::Continue),
                "true" => Some(Kw::True),
                "false" => Some(Kw::False),
                "null" => Some(Kw::Null),
                "try" => Some(Kw::Try),
                "catch" => Some(Kw::Catch),
                "finally" => Some(Kw::Finally),
                "throw" => Some(Kw::Throw),
                "typeof" => Some(Kw::Typeof),
                "void" => Some(Kw::Void),
                "delete" => Some(Kw::Delete),
                "instanceof" => Some(Kw::Instanceof),
                "in" => Some(Kw::In),
                "class" => Some(Kw::Class),
                "extends" => Some(Kw::Extends),
                "super" => Some(Kw::Super),
                "new" => Some(Kw::New),
                "this" => Some(Kw::This),
                "async" => Some(Kw::Async),
                "await" => Some(Kw::Await),
                "yield" => Some(Kw::Yield),
                "import" => Some(Kw::Import),
                "export" => Some(Kw::Export),
                "with" => Some(Kw::With),
                _ => None,
            }};
            out.push(Token {
                kind: match kw {
                    Some(k) => TokKind::Kw(k),
                    None => TokKind::Ident(word),
                },
                span,
                offset: tok_offset,
            });
            continue;
        }

        let rem = &src[i..];
        let (kind, len) = if rem.starts_with("===") {
            (TokKind::EqEqEq, 3)
        } else if rem.starts_with("!==") {
            (TokKind::BangEqEq, 3)
        } else if rem.starts_with(">>>=") {
            (TokKind::UShrAssign, 4)
        } else if rem.starts_with(">>>") {
            (TokKind::UShr, 3)
        } else if rem.starts_with("<<=") {
            (TokKind::ShlAssign, 3)
        } else if rem.starts_with(">>=") {
            (TokKind::ShrAssign, 3)
        } else if rem.starts_with("**=") {
            (TokKind::ExpAssign, 3)
        } else if rem.starts_with("...") {
            (TokKind::DotDotDot, 3)
        } else if rem.starts_with("==") {
            (TokKind::EqEq, 2)
        } else if rem.starts_with("!=") {
            (TokKind::BangEq, 2)
        } else if rem.starts_with("<=") {
            (TokKind::Le, 2)
        } else if rem.starts_with(">=") {
            (TokKind::Ge, 2)
        } else if rem.starts_with("<<") {
            (TokKind::Shl, 2)
        } else if rem.starts_with(">>") {
            (TokKind::Shr, 2)
        } else if rem.starts_with("**") {
            (TokKind::StarStar, 2)
        } else if rem.starts_with("&&=") {
            (TokKind::AndAndAssign, 3)
        } else if rem.starts_with("||=") {
            (TokKind::OrOrAssign, 3)
        } else if rem.starts_with("??=") {
            (TokKind::NullishAssign, 3)
        } else if rem.starts_with("??") {
            (TokKind::Nullish, 2)
        } else if rem.starts_with("?.") && !rem.as_bytes().get(2).is_some_and(|b| b.is_ascii_digit()) {
            (TokKind::OptChain, 2)
        } else if rem.starts_with("&&") {
            (TokKind::AndAnd, 2)
        } else if rem.starts_with("||") {
            (TokKind::OrOr, 2)
        } else if rem.starts_with("++") {
            (TokKind::PlusPlus, 2)
        } else if rem.starts_with("--") {
            (TokKind::MinusMinus, 2)
        } else if rem.starts_with("+=") {
            (TokKind::PlusAssign, 2)
        } else if rem.starts_with("-=") {
            (TokKind::MinusAssign, 2)
        } else if rem.starts_with("*=") {
            (TokKind::StarAssign, 2)
        } else if rem.starts_with("/=") {
            (TokKind::SlashAssign, 2)
        } else if rem.starts_with("%=") {
            (TokKind::ModAssign, 2)
        } else if rem.starts_with("&=") {
            (TokKind::BitAndAssign, 2)
        } else if rem.starts_with("|=") {
            (TokKind::BitOrAssign, 2)
        } else if rem.starts_with("^=") {
            (TokKind::BitXorAssign, 2)
        } else if rem.starts_with("=>") {
            (TokKind::Arrow, 2)
        } else {
            let k = match c {
                b'+' => TokKind::Plus,
                b'-' => TokKind::Minus,
                b'*' => TokKind::Star,
                b'/' => TokKind::Slash,
                b'%' => TokKind::Percent,
                b'=' => TokKind::Assign,
                b'<' => TokKind::Lt,
                b'>' => TokKind::Gt,
                b'&' => TokKind::BitAnd,
                b'|' => TokKind::BitOr,
                b'^' => TokKind::BitXor,
                b'~' => TokKind::BitNot,
                b'!' => TokKind::Bang,
                b'?' => TokKind::Question,
                b':' => TokKind::Colon,
                b'.' => TokKind::Dot,
                b',' => TokKind::Comma,
                b';' => TokKind::Semi,
                b'(' => TokKind::LParen,
                b')' => TokKind::RParen,
                b'{' => TokKind::LBrace,
                b'}' => TokKind::RBrace,
                b'[' => TokKind::LBracket,
                b']' => TokKind::RBracket,
                other => {
                    return Err(format!(
                        "SyntaxError ({}:{}): unexpected character '{}'",
                        span.line, span.col, other as char
                    ))
                }
            };
            (k, 1)
        };
        i += len;
        match &kind {
            TokKind::LParen => {
                let is_ctrl = matches!(
                    out.last().map(|t| &t.kind),
                    Some(TokKind::Kw(Kw::If | Kw::While | Kw::For | Kw::With))
                ) || (out.len() >= 2
                    && matches!(out[out.len() - 1].kind, TokKind::Kw(Kw::Await))
                    && matches!(out[out.len() - 2].kind, TokKind::Kw(Kw::For)));
                paren_is_ctrl.push(is_ctrl);
            }
            TokKind::RParen => {
                last_rparen_was_ctrl = paren_is_ctrl.pop().unwrap_or(false);
            }
            _ => {}
        }
        out.push(Token { kind, span, offset: tok_offset });
    }
    out.push(Token {
        kind: TokKind::Eof,
        span: Span {
            line,
            col: (i - line_start + 1) as u32,
        },
        offset: i as u32,
    });
    Ok(out)
}

fn skip_template_literal(b: &[u8], i: &mut usize) {
    while *i < b.len() {
        if b[*i] == b'\\' {
            *i = (*i + 2).min(b.len());
            continue;
        }
        if b[*i] == b'`' {
            *i += 1;
            return;
        }
        if b[*i] == b'$' && *i + 1 < b.len() && b[*i + 1] == b'{' {
            *i += 2;
            skip_template_expr(b, i);
            continue;
        }
        *i += 1;
    }
}

fn skip_template_expr(b: &[u8], i: &mut usize) {
    let expr_start = *i;
    let mut depth = 1usize;
    while *i < b.len() && depth > 0 {
        match b[*i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                *i += 1;
                if depth == 0 {
                    return;
                }
                continue;
            }
            b'\'' | b'"' => {
                let q = b[*i];
                *i += 1;
                while *i < b.len() && b[*i] != q {
                    if b[*i] == b'\\' {
                        *i += 1;
                    }
                    *i += 1;
                }
            }
            b'`' => {
                *i += 1;
                skip_template_literal(b, i);
                continue;
            }
            b'/' if *i + 1 < b.len() && b[*i + 1] == b'/' => {
                *i += 2;
                while *i < b.len() && b[*i] != b'\n' {
                    *i += 1;
                }
            }
            b'/' if *i + 1 < b.len() && b[*i + 1] == b'*' => {
                *i += 2;
                while *i + 1 < b.len() && !(b[*i] == b'*' && b[*i + 1] == b'/') {
                    *i += 1;
                }
                *i += 1;
            }
            b'/' => {
                let mut j = *i;
                while j > expr_start && b[j - 1].is_ascii_whitespace() {
                    j -= 1;
                }
                let prev_is_kw = if j > expr_start {
                    let seg = &b[expr_start..j];
                    ["return", "throw", "case", "delete", "typeof", "void", "await", "yield", "in", "of", "instanceof", "else", "do"]
                        .iter()
                        .any(|kw| {
                            let kb = kw.as_bytes();
                            seg.ends_with(kb)
                                && (seg.len() == kb.len()
                                    || !(seg[seg.len() - kb.len() - 1].is_ascii_alphanumeric()
                                        || seg[seg.len() - kb.len() - 1] == b'_'
                                        || seg[seg.len() - kb.len() - 1] == b'$'))
                        })
                } else {
                    false
                };
                let is_regex = j == expr_start
                    || prev_is_kw
                    || matches!(
                        b[j - 1],
                        b'(' | b'[' | b'{' | b',' | b';' | b':' | b'?' | b'!' | b'~'
                            | b'=' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%'
                            | b'&' | b'|' | b'^'
                    );
                if is_regex {
                    *i += 1;
                    let mut in_class = false;
                    while *i < b.len() {
                        if b[*i] == b'\\' {
                            *i += 2;
                            continue;
                        }
                        if b[*i] == b'[' {
                            in_class = true;
                        } else if b[*i] == b']' {
                            in_class = false;
                        } else if !in_class && b[*i] == b'/' {
                            break;
                        } else if b[*i] == b'\n' || b[*i] == b'\r' {
                            break;
                        }
                        *i += 1;
                    }
                }
            }
            _ => {}
        }
        *i += 1;
    }
}
