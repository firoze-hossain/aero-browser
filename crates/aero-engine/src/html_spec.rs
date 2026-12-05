//! Spec-compliant WHATWG HTML5 Tokenizer & Tree Builder (`no_std + alloc`).
//!
//! Implements the HTML5 tokenization state machine (§13.2.5) and tree construction
//! insertion modes (§13.2.6), producing an [`ArenaDom`] directly with [`QuirksMode`].

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use crate::dom::{is_void_tag, ArenaDom, ElementData, Namespace, NodeId, NodeType, QuirksMode};

/// Initial tokenizer state for `HtmlTokenizer` (also used by `html5lib-tests/tokenizer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenizerState {
    Data,
    Rcdata,
    Rawtext,
    ScriptData,
    Plaintext,
    CdataSection,
}

/// Token emitted by the HTML5 tokenizer (§13.2.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HtmlToken {
    Doctype {
        name: Option<String>,
        public_id: Option<String>,
        system_id: Option<String>,
        force_quirks: bool,
    },
    StartTag {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    EndTag {
        name: String,
        self_closing: bool,
    },
    Comment(String),
    Character(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InternalState {
    Data,
    Rcdata,
    Rawtext,
    ScriptData,
    Plaintext,
    TagOpen,
    EndTagOpen,
    TagName,
    RcdataLessThanSign,
    RcdataEndTagOpen,
    RcdataEndTagName,
    RawtextLessThanSign,
    RawtextEndTagOpen,
    RawtextEndTagName,
    ScriptDataLessThanSign,
    ScriptDataEndTagOpen,
    ScriptDataEndTagName,
    ScriptDataEscapeStart,
    ScriptDataEscapeStartDash,
    ScriptDataEscaped,
    ScriptDataEscapedDash,
    ScriptDataEscapedDashDash,
    ScriptDataEscapedLessThanSign,
    ScriptDataEscapedEndTagOpen,
    ScriptDataEscapedEndTagName,
    ScriptDataDoubleEscapeStart,
    ScriptDataDoubleEscaped,
    ScriptDataDoubleEscapedDash,
    ScriptDataDoubleEscapedDashDash,
    ScriptDataDoubleEscapedLessThanSign,
    ScriptDataDoubleEscapeEnd,
    BeforeAttributeName,
    AttributeName,
    AfterAttributeName,
    BeforeAttributeValue,
    AttributeValueDoubleQuoted,
    AttributeValueSingleQuoted,
    AttributeValueUnquoted,
    AfterAttributeValueQuoted,
    SelfClosingStartTag,
    BogusComment,
    MarkupDeclarationOpen,
    CommentStart,
    CommentStartDash,
    Comment,
    CommentLessThanSign,
    CommentLessThanSignBang,
    CommentLessThanSignBangDash,
    CommentLessThanSignBangDashDash,
    CommentEndDash,
    CommentEnd,
    CommentEndBang,
    Doctype,
    BeforeDoctypeName,
    DoctypeName,
    AfterDoctypeName,
    AfterDoctypePublicKeyword,
    BeforeDoctypePublicIdentifier,
    DoctypePublicIdentifierDoubleQuoted,
    DoctypePublicIdentifierSingleQuoted,
    AfterDoctypePublicIdentifier,
    BetweenDoctypePublicAndSystemIdentifiers,
    AfterDoctypeSystemKeyword,
    BeforeDoctypeSystemIdentifier,
    DoctypeSystemIdentifierDoubleQuoted,
    DoctypeSystemIdentifierSingleQuoted,
    AfterDoctypeSystemIdentifier,
    BogusDoctype,
    CdataSection,
    CdataSectionBracket,
    CdataSectionEnd,
}

#[derive(Debug, Clone)]
enum PendingTag {
    Start {
        name: String,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    },
    End {
        name: String,
        self_closing: bool,
    },
}

/// WHATWG HTML5 state-machine tokenizer.
pub struct HtmlTokenizer {
    chars: Vec<char>,
    pos: usize,
    state: InternalState,
    return_state: InternalState,
    last_start_tag: String,
    temp_buf: String,
    cur_attr_name: String,
    cur_attr_val: String,
    cur_attr_dup: bool,
    pending_tag: Option<PendingTag>,
    cur_comment: String,
    #[allow(clippy::type_complexity)]
    cur_doctype: Option<(Option<String>, Option<String>, Option<String>, bool)>,
    char_buf: String,
    tokens: Vec<HtmlToken>,
    /// When `true`, tag state transitions (e.g. `<script>`, `<style>`) are NOT performed automatically
    /// unless caller/tree builder drives state — matches standalone `html5lib-tests` tokenizer mode.
    standalone: bool,
    allow_cdata: bool,
    eof: bool,
}

impl HtmlTokenizer {
    /// Tokenizes `input` with an initial state and optional `last_start_tag` (standalone tokenizer mode).
    pub fn tokenize_with_state(
        input: &str,
        initial: TokenizerState,
        last_start_tag: Option<&str>,
    ) -> Vec<HtmlToken> {
        let mut tok = Self::new_internal(input, initial, last_start_tag, true);
        tok.run_all();
        tok.tokens
    }

    /// Tokenizes a full HTML document (automatically switching into RCDATA/RAWTEXT/SCRIPT states).
    pub fn tokenize_document(input: &str) -> Vec<HtmlToken> {
        let mut tok = Self::new_internal(input, TokenizerState::Data, None, false);
        tok.run_all();
        tok.tokens
    }

    fn new_internal(
        input: &str,
        initial: TokenizerState,
        last_start_tag: Option<&str>,
        standalone: bool,
    ) -> Self {
        // Normalize CR/CRLF -> LF per WHATWG §13.2.2.5
        let mut chars = Vec::with_capacity(input.len());
        let mut raw = input.chars().peekable();
        while let Some(c) = raw.next() {
            if c == '\r' {
                if raw.peek() == Some(&'\n') {
                    raw.next();
                }
                chars.push('\n');
            } else {
                chars.push(c);
            }
        }
        let state = match initial {
            TokenizerState::Data => InternalState::Data,
            TokenizerState::Rcdata => InternalState::Rcdata,
            TokenizerState::Rawtext => InternalState::Rawtext,
            TokenizerState::ScriptData => InternalState::ScriptData,
            TokenizerState::Plaintext => InternalState::Plaintext,
            TokenizerState::CdataSection => InternalState::CdataSection,
        };
        Self {
            chars,
            pos: 0,
            state,
            return_state: InternalState::Data,
            last_start_tag: last_start_tag.unwrap_or("").to_ascii_lowercase(),
            temp_buf: String::new(),
            cur_attr_name: String::new(),
            cur_attr_val: String::new(),
            cur_attr_dup: false,
            pending_tag: None,
            cur_comment: String::new(),
            cur_doctype: None,
            char_buf: String::new(),
            tokens: Vec::new(),
            standalone,
            allow_cdata: !standalone,
            eof: false,
        }
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn peek_str_ci(&self, s: &str) -> bool {
        let mut idx = self.pos;
        for sc in s.chars() {
            match self.chars.get(idx) {
                Some(&c) if c.eq_ignore_ascii_case(&sc) => idx += 1,
                _ => return false,
            }
        }
        true
    }

    fn peek_str_exact(&self, s: &str) -> bool {
        let mut idx = self.pos;
        for sc in s.chars() {
            match self.chars.get(idx) {
                Some(&c) if c == sc => idx += 1,
                _ => return false,
            }
        }
        true
    }

    fn emit_char(&mut self, c: char) {
        self.char_buf.push(c);
    }

    fn emit_str(&mut self, s: &str) {
        self.char_buf.push_str(s);
    }

    fn flush_chars(&mut self) {
        if !self.char_buf.is_empty() {
            let s = core::mem::take(&mut self.char_buf);
            if let Some(HtmlToken::Character(prev)) = self.tokens.last_mut() {
                prev.push_str(&s);
            } else {
                self.tokens.push(HtmlToken::Character(s));
            }
        }
    }

    fn emit_comment(&mut self) {
        self.flush_chars();
        let c = core::mem::take(&mut self.cur_comment);
        self.tokens.push(HtmlToken::Comment(c));
    }

    fn emit_doctype(&mut self) {
        self.flush_chars();
        if let Some((name, pub_id, sys_id, fq)) = self.cur_doctype.take() {
            self.tokens.push(HtmlToken::Doctype {
                name,
                public_id: pub_id,
                system_id: sys_id,
                force_quirks: fq,
            });
        }
    }

    fn finish_attr(&mut self) {
        if let Some(PendingTag::Start { ref mut attrs, .. }) = self.pending_tag {
            if !self.cur_attr_dup && !self.cur_attr_name.is_empty() {
                let name = core::mem::take(&mut self.cur_attr_name);
                let val = core::mem::take(&mut self.cur_attr_val);
                if !attrs.iter().any(|(k, _)| k == &name) {
                    attrs.push((name, val));
                }
            }
        }
        self.cur_attr_name.clear();
        self.cur_attr_val.clear();
        self.cur_attr_dup = false;
    }

    fn start_new_attr(&mut self, first_ch: char) {
        self.finish_attr();
        self.cur_attr_name.clear();
        self.cur_attr_name.push(first_ch);
        self.cur_attr_val.clear();
        self.cur_attr_dup = false;
    }

    fn emit_current_tag(&mut self) {
        self.finish_attr();
        self.flush_chars();
        if let Some(tag) = self.pending_tag.take() {
            match tag {
                PendingTag::Start {
                    name,
                    attrs,
                    self_closing,
                } => {
                    self.last_start_tag = name.clone();
                    if !self.standalone && !self_closing {
                        match name.as_str() {
                            "title" | "textarea" => self.state = InternalState::Rcdata,
                            "style" | "xmp" | "iframe" | "noembed" | "noframes" => {
                                self.state = InternalState::Rawtext
                            }
                            "script" => self.state = InternalState::ScriptData,
                            "plaintext" => self.state = InternalState::Plaintext,
                            _ => {}
                        }
                    }
                    self.tokens.push(HtmlToken::StartTag {
                        name,
                        attrs,
                        self_closing,
                    });
                }
                PendingTag::End { name, self_closing } => {
                    self.tokens.push(HtmlToken::EndTag { name, self_closing });
                }
            }
        }
    }

    fn is_appropriate_end_tag(&self) -> bool {
        matches!(
            &self.pending_tag,
            Some(PendingTag::End { name, .. }) if !self.last_start_tag.is_empty() && name == &self.last_start_tag
        )
    }

    fn consume_char_ref(&mut self, in_attribute: bool) -> String {
        let Some(&next) = self.chars.get(self.pos) else {
            return "&".to_owned();
        };
        if next.is_ascii_whitespace() || next == '<' || next == '&' {
            return "&".to_owned();
        }
        if next == '#' {
            self.pos += 1;
            let hex_ch = match self.chars.get(self.pos) {
                Some(&c @ ('x' | 'X')) => {
                    self.pos += 1;
                    Some(c)
                }
                _ => None,
            };
            let is_hex = hex_ch.is_some();
            let mut val: u32 = 0;
            let mut digits = 0usize;
            while let Some(&c) = self.chars.get(self.pos) {
                let d = if is_hex {
                    c.to_digit(16)
                } else {
                    c.to_digit(10)
                };
                if let Some(d) = d {
                    digits += 1;
                    if val <= 0x10FFFF {
                        val = val
                            .saturating_mul(if is_hex { 16 } else { 10 })
                            .saturating_add(d);
                    }
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if digits == 0 {
                return match hex_ch {
                    Some('x') => "&#x".to_owned(),
                    Some(_) => "&#X".to_owned(),
                    None => "&#".to_owned(),
                };
            }
            if self.chars.get(self.pos) == Some(&';') {
                self.pos += 1;
            }
            let ch = decode_numeric_codepoint(val);
            return ch.to_string();
        }

        // Named character reference (match longest prefix up to 36 chars)
        let max_len = (self.chars.len() - self.pos).min(36);
        let mut best_match: Option<(usize, &str)> = None;
        let mut candidate = String::with_capacity(max_len);
        for i in 0..max_len {
            let c = self.chars[self.pos + i];
            if !(c.is_ascii_alphanumeric() || c == ';') {
                break;
            }
            candidate.push(c);
            if let Some(decoded) = crate::html_entities::lookup_named_entity_exact(&candidate) {
                best_match = Some((i + 1, decoded));
            }
            if c == ';' {
                break;
            }
        }
        if let Some((matched_len, decoded)) = best_match {
            let ended_with_semi = candidate.as_bytes().get(matched_len - 1) == Some(&b';');
            if !ended_with_semi && in_attribute {
                if let Some(&after) = self.chars.get(self.pos + matched_len) {
                    if after == '=' || after.is_ascii_alphanumeric() {
                        return "&".to_owned();
                    }
                }
            }
            self.pos += matched_len;
            return decoded.to_owned();
        }
        "&".to_owned()
    }

    pub(crate) fn set_allow_cdata(&mut self, allow: bool) {
        self.allow_cdata = allow;
    }

    pub(crate) fn set_state(&mut self, state: TokenizerState) {
        self.state = match state {
            TokenizerState::Data => InternalState::Data,
            TokenizerState::Rcdata => InternalState::Rcdata,
            TokenizerState::Rawtext => InternalState::Rawtext,
            TokenizerState::ScriptData => InternalState::ScriptData,
            TokenizerState::Plaintext => InternalState::Plaintext,
            TokenizerState::CdataSection => InternalState::CdataSection,
        };
    }

    pub(crate) fn next_token(&mut self) -> Option<HtmlToken> {
        while self.tokens.is_empty() && !self.eof {
            if !self.step_one() {
                self.eof = true;
                break;
            }
        }
        if self.tokens.is_empty() {
            None
        } else {
            Some(self.tokens.remove(0))
        }
    }

    fn run_all(&mut self) {
        while self.step_one() {}
    }

    fn step_one(&mut self) -> bool {
        match self.state {
            InternalState::Data => match self.next_char() {
                Some('&') => {
                    let s = self.consume_char_ref(false);
                    self.emit_str(&s);
                }
                Some('<') => self.state = InternalState::TagOpen,
                Some('\0') => self.emit_char('\0'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::Rcdata => match self.next_char() {
                Some('&') => {
                    let s = self.consume_char_ref(false);
                    self.emit_str(&s);
                }
                Some('<') => self.state = InternalState::RcdataLessThanSign,
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::RcdataLessThanSign => match self.next_char() {
                Some('/') => {
                    self.temp_buf.clear();
                    self.state = InternalState::RcdataEndTagOpen;
                }
                Some(c) => {
                    self.emit_char('<');
                    self.pos -= 1;
                    let _ = c;
                    self.state = InternalState::Rcdata;
                }
                None => {
                    self.emit_char('<');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::RcdataEndTagOpen => match self.next_char() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::End {
                        name: String::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::RcdataEndTagName;
                }
                Some(_) | None => {
                    self.emit_str("</");
                    if self.pos <= self.chars.len()
                        && self.chars.get(self.pos.saturating_sub(1)).is_some()
                        && !self.chars.is_empty()
                        && self.pos > 0
                    {
                        // If we consumed a char, reconsume it in Rcdata
                        if self.pos <= self.chars.len() {
                            // Only step back if we actually consumed
                        }
                    }
                    self.state = InternalState::Rcdata;
                }
            },
            InternalState::RcdataEndTagName => {
                let c_opt = self.next_char();
                match c_opt {
                    Some(c) if c.is_ascii_whitespace() && self.is_appropriate_end_tag() => {
                        self.state = InternalState::BeforeAttributeName;
                    }
                    Some('/') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::SelfClosingStartTag;
                    }
                    Some('>') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::Data;
                        self.emit_current_tag();
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        if let Some(PendingTag::End { ref mut name, .. }) = self.pending_tag {
                            name.push(c.to_ascii_lowercase());
                        }
                        self.temp_buf.push(c);
                    }
                    _ => {
                        self.pending_tag = None;
                        self.emit_str("</");
                        let tb = core::mem::take(&mut self.temp_buf);
                        self.emit_str(&tb);
                        if c_opt.is_some() {
                            self.pos -= 1;
                        }
                        self.state = InternalState::Rcdata;
                    }
                }
            }
            InternalState::Rawtext => match self.next_char() {
                Some('<') => self.state = InternalState::RawtextLessThanSign,
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::RawtextLessThanSign => match self.next_char() {
                Some('/') => {
                    self.temp_buf.clear();
                    self.state = InternalState::RawtextEndTagOpen;
                }
                Some(_) => {
                    self.emit_char('<');
                    self.pos -= 1;
                    self.state = InternalState::Rawtext;
                }
                None => {
                    self.emit_char('<');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::RawtextEndTagOpen => match self.next_char() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::End {
                        name: String::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::RawtextEndTagName;
                }
                Some(_) => {
                    self.emit_str("</");
                    self.pos -= 1;
                    self.state = InternalState::Rawtext;
                }
                None => {
                    self.emit_str("</");
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::RawtextEndTagName => {
                let c_opt = self.next_char();
                match c_opt {
                    Some(c) if c.is_ascii_whitespace() && self.is_appropriate_end_tag() => {
                        self.state = InternalState::BeforeAttributeName;
                    }
                    Some('/') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::SelfClosingStartTag;
                    }
                    Some('>') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::Data;
                        self.emit_current_tag();
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        if let Some(PendingTag::End { ref mut name, .. }) = self.pending_tag {
                            name.push(c.to_ascii_lowercase());
                        }
                        self.temp_buf.push(c);
                    }
                    _ => {
                        self.pending_tag = None;
                        self.emit_str("</");
                        let tb = core::mem::take(&mut self.temp_buf);
                        self.emit_str(&tb);
                        if c_opt.is_some() {
                            self.pos -= 1;
                        }
                        self.state = InternalState::Rawtext;
                    }
                }
            }
            InternalState::ScriptData => match self.next_char() {
                Some('<') => self.state = InternalState::ScriptDataLessThanSign,
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataLessThanSign => match self.next_char() {
                Some('/') => {
                    self.temp_buf.clear();
                    self.state = InternalState::ScriptDataEndTagOpen;
                }
                Some('!') => {
                    self.emit_str("<!");
                    self.state = InternalState::ScriptDataEscapeStart;
                }
                Some(_) => {
                    self.emit_char('<');
                    self.pos -= 1;
                    self.state = InternalState::ScriptData;
                }
                None => {
                    self.emit_char('<');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEndTagOpen => match self.next_char() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::End {
                        name: String::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataEndTagName;
                }
                Some(_) => {
                    self.emit_str("</");
                    self.pos -= 1;
                    self.state = InternalState::ScriptData;
                }
                None => {
                    self.emit_str("</");
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEndTagName => {
                let c_opt = self.next_char();
                match c_opt {
                    Some(c) if c.is_ascii_whitespace() && self.is_appropriate_end_tag() => {
                        self.state = InternalState::BeforeAttributeName;
                    }
                    Some('/') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::SelfClosingStartTag;
                    }
                    Some('>') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::Data;
                        self.emit_current_tag();
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        if let Some(PendingTag::End { ref mut name, .. }) = self.pending_tag {
                            name.push(c.to_ascii_lowercase());
                        }
                        self.temp_buf.push(c);
                    }
                    _ => {
                        self.pending_tag = None;
                        self.emit_str("</");
                        let tb = core::mem::take(&mut self.temp_buf);
                        self.emit_str(&tb);
                        if c_opt.is_some() {
                            self.pos -= 1;
                        }
                        self.state = InternalState::ScriptData;
                    }
                }
            }
            InternalState::ScriptDataEscapeStart => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataEscapeStartDash;
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::ScriptData;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapeStartDash => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataEscapedDashDash;
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::ScriptData;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscaped => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataEscapedDash;
                }
                Some('<') => self.state = InternalState::ScriptDataEscapedLessThanSign,
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapedDash => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataEscapedDashDash;
                }
                Some('<') => self.state = InternalState::ScriptDataEscapedLessThanSign,
                Some('\0') => {
                    self.emit_char('\u{FFFD}');
                    self.state = InternalState::ScriptDataEscaped;
                }
                Some(c) => {
                    self.emit_char(c);
                    self.state = InternalState::ScriptDataEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapedDashDash => match self.next_char() {
                Some('-') => self.emit_char('-'),
                Some('<') => self.state = InternalState::ScriptDataEscapedLessThanSign,
                Some('>') => {
                    self.emit_char('>');
                    self.state = InternalState::ScriptData;
                }
                Some('\0') => {
                    self.emit_char('\u{FFFD}');
                    self.state = InternalState::ScriptDataEscaped;
                }
                Some(c) => {
                    self.emit_char(c);
                    self.state = InternalState::ScriptDataEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapedLessThanSign => match self.next_char() {
                Some('/') => {
                    self.temp_buf.clear();
                    self.state = InternalState::ScriptDataEscapedEndTagOpen;
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.temp_buf.clear();
                    self.emit_char('<');
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataDoubleEscapeStart;
                }
                Some(_) => {
                    self.emit_char('<');
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataEscaped;
                }
                None => {
                    self.emit_char('<');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapedEndTagOpen => match self.next_char() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::End {
                        name: String::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataEscapedEndTagName;
                }
                Some(_) => {
                    self.emit_str("</");
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataEscaped;
                }
                None => {
                    self.emit_str("</");
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataEscapedEndTagName => {
                let c_opt = self.next_char();
                match c_opt {
                    Some(c) if c.is_ascii_whitespace() && self.is_appropriate_end_tag() => {
                        self.state = InternalState::BeforeAttributeName;
                    }
                    Some('/') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::SelfClosingStartTag;
                    }
                    Some('>') if self.is_appropriate_end_tag() => {
                        self.state = InternalState::Data;
                        self.emit_current_tag();
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        if let Some(PendingTag::End { ref mut name, .. }) = self.pending_tag {
                            name.push(c.to_ascii_lowercase());
                        }
                        self.temp_buf.push(c);
                    }
                    _ => {
                        self.pending_tag = None;
                        self.emit_str("</");
                        let tb = core::mem::take(&mut self.temp_buf);
                        self.emit_str(&tb);
                        if c_opt.is_some() {
                            self.pos -= 1;
                        }
                        self.state = InternalState::ScriptDataEscaped;
                    }
                }
            }
            InternalState::ScriptDataDoubleEscapeStart => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() || c == '/' || c == '>' => {
                    self.emit_char(c);
                    if self.temp_buf.eq_ignore_ascii_case("script") {
                        self.state = InternalState::ScriptDataDoubleEscaped;
                    } else {
                        self.state = InternalState::ScriptDataEscaped;
                    }
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.temp_buf.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataDoubleEscaped => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataDoubleEscapedDash;
                }
                Some('<') => {
                    self.emit_char('<');
                    self.state = InternalState::ScriptDataDoubleEscapedLessThanSign;
                }
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataDoubleEscapedDash => match self.next_char() {
                Some('-') => {
                    self.emit_char('-');
                    self.state = InternalState::ScriptDataDoubleEscapedDashDash;
                }
                Some('<') => {
                    self.emit_char('<');
                    self.state = InternalState::ScriptDataDoubleEscapedLessThanSign;
                }
                Some('\0') => {
                    self.emit_char('\u{FFFD}');
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                Some(c) => {
                    self.emit_char(c);
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataDoubleEscapedDashDash => match self.next_char() {
                Some('-') => self.emit_char('-'),
                Some('<') => {
                    self.emit_char('<');
                    self.state = InternalState::ScriptDataDoubleEscapedLessThanSign;
                }
                Some('>') => {
                    self.emit_char('>');
                    self.state = InternalState::ScriptData;
                }
                Some('\0') => {
                    self.emit_char('\u{FFFD}');
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                Some(c) => {
                    self.emit_char(c);
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataDoubleEscapedLessThanSign => match self.next_char() {
                Some('/') => {
                    self.temp_buf.clear();
                    self.emit_char('/');
                    self.state = InternalState::ScriptDataDoubleEscapeEnd;
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::ScriptDataDoubleEscapeEnd => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() || c == '/' || c == '>' => {
                    self.emit_char(c);
                    if self.temp_buf.eq_ignore_ascii_case("script") {
                        self.state = InternalState::ScriptDataEscaped;
                    } else {
                        self.state = InternalState::ScriptDataDoubleEscaped;
                    }
                }
                Some(c) if c.is_ascii_alphabetic() => {
                    self.temp_buf.push(c.to_ascii_lowercase());
                    self.emit_char(c);
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::ScriptDataDoubleEscaped;
                }
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::Plaintext => match self.next_char() {
                Some('\0') => self.emit_char('\u{FFFD}'),
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::TagOpen => match self.next_char() {
                Some('!') => self.state = InternalState::MarkupDeclarationOpen,
                Some('/') => self.state = InternalState::EndTagOpen,
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::Start {
                        name: String::new(),
                        attrs: Vec::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::TagName;
                }
                Some('?') => {
                    self.cur_comment = "?".to_owned();
                    self.state = InternalState::BogusComment;
                }
                Some(_) => {
                    self.emit_char('<');
                    self.pos -= 1;
                    self.state = InternalState::Data;
                }
                None => {
                    self.emit_char('<');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::EndTagOpen => match self.next_char() {
                Some(c) if c.is_ascii_alphabetic() => {
                    self.pending_tag = Some(PendingTag::End {
                        name: String::new(),
                        self_closing: false,
                    });
                    self.pos -= 1;
                    self.state = InternalState::TagName;
                }
                Some('>') => self.state = InternalState::Data,
                Some(_) => {
                    self.pos -= 1;
                    self.cur_comment.clear();
                    self.state = InternalState::BogusComment;
                }
                None => {
                    self.emit_str("</");
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::TagName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeAttributeName;
                }
                Some('/') => self.state = InternalState::SelfClosingStartTag,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some('\0') => match self.pending_tag {
                    Some(PendingTag::Start { ref mut name, .. })
                    | Some(PendingTag::End { ref mut name, .. }) => name.push('\u{FFFD}'),
                    None => {}
                },
                Some(c) => match self.pending_tag {
                    Some(PendingTag::Start { ref mut name, .. })
                    | Some(PendingTag::End { ref mut name, .. }) => {
                        name.push(c.to_ascii_lowercase());
                    }
                    None => {}
                },
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::BeforeAttributeName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('/') | Some('>') => {
                    self.pos -= 1;
                    self.state = InternalState::AfterAttributeName;
                }
                Some('=') => {
                    self.start_new_attr('=');
                    self.state = InternalState::AttributeName;
                }
                Some(_) => {
                    self.pos -= 1;
                    self.start_new_attr('\0');
                    self.cur_attr_name.clear();
                    self.state = InternalState::AttributeName;
                }
                None => {
                    self.pos = self.chars.len();
                    self.state = InternalState::AfterAttributeName;
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AttributeName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() || c == '/' || c == '>' => {
                    self.pos -= 1;
                    self.state = InternalState::AfterAttributeName;
                }
                Some('=') => self.state = InternalState::BeforeAttributeValue,
                Some('\0') => self.cur_attr_name.push('\u{FFFD}'),
                Some(c) => self.cur_attr_name.push(c.to_ascii_lowercase()),
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AfterAttributeName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('/') => self.state = InternalState::SelfClosingStartTag,
                Some('=') => self.state = InternalState::BeforeAttributeValue,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some(_) => {
                    self.pos -= 1;
                    self.start_new_attr('\0');
                    self.cur_attr_name.clear();
                    self.state = InternalState::AttributeName;
                }
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::BeforeAttributeValue => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('"') => self.state = InternalState::AttributeValueDoubleQuoted,
                Some('\'') => self.state = InternalState::AttributeValueSingleQuoted,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::AttributeValueUnquoted;
                }
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AttributeValueDoubleQuoted => match self.next_char() {
                Some('"') => self.state = InternalState::AfterAttributeValueQuoted,
                Some('&') => {
                    let s = self.consume_char_ref(true);
                    self.cur_attr_val.push_str(&s);
                }
                Some('\0') => self.cur_attr_val.push('\u{FFFD}'),
                Some(c) => self.cur_attr_val.push(c),
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AttributeValueSingleQuoted => match self.next_char() {
                Some('\'') => self.state = InternalState::AfterAttributeValueQuoted,
                Some('&') => {
                    let s = self.consume_char_ref(true);
                    self.cur_attr_val.push_str(&s);
                }
                Some('\0') => self.cur_attr_val.push('\u{FFFD}'),
                Some(c) => self.cur_attr_val.push(c),
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AttributeValueUnquoted => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeAttributeName;
                }
                Some('&') => {
                    let s = self.consume_char_ref(true);
                    self.cur_attr_val.push_str(&s);
                }
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some('\0') => self.cur_attr_val.push('\u{FFFD}'),
                Some(c) => self.cur_attr_val.push(c),
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::AfterAttributeValueQuoted => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeAttributeName;
                }
                Some('/') => self.state = InternalState::SelfClosingStartTag,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::BeforeAttributeName;
                }
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::SelfClosingStartTag => match self.next_char() {
                Some('>') => {
                    match self.pending_tag {
                        Some(PendingTag::Start {
                            ref mut self_closing,
                            ..
                        })
                        | Some(PendingTag::End {
                            ref mut self_closing,
                            ..
                        }) => *self_closing = true,
                        None => {}
                    }
                    self.state = InternalState::Data;
                    self.emit_current_tag();
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::BeforeAttributeName;
                }
                None => {
                    self.pending_tag = None;
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::BogusComment => match self.next_char() {
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_comment();
                }
                Some('\0') => self.cur_comment.push('\u{FFFD}'),
                Some(c) => self.cur_comment.push(c),
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::MarkupDeclarationOpen => {
                if self.peek_str_exact("--") {
                    self.pos += 2;
                    self.cur_comment.clear();
                    self.state = InternalState::CommentStart;
                } else if self.peek_str_ci("DOCTYPE") {
                    self.pos += 7;
                    self.state = InternalState::Doctype;
                } else if self.peek_str_exact("[CDATA[") {
                    self.pos += 7;
                    if self.allow_cdata {
                        self.state = InternalState::CdataSection;
                    } else {
                        self.cur_comment = "[CDATA[".to_owned();
                        self.state = InternalState::BogusComment;
                    }
                } else {
                    self.cur_comment.clear();
                    self.state = InternalState::BogusComment;
                }
            }
            InternalState::CommentStart => match self.next_char() {
                Some('-') => self.state = InternalState::CommentStartDash,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_comment();
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentStartDash => match self.next_char() {
                Some('-') => self.state = InternalState::CommentEnd,
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_comment();
                }
                Some(_) => {
                    self.cur_comment.push('-');
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::Comment => match self.next_char() {
                Some('<') => {
                    self.cur_comment.push('<');
                    self.state = InternalState::CommentLessThanSign;
                }
                Some('-') => self.state = InternalState::CommentEndDash,
                Some('\0') => self.cur_comment.push('\u{FFFD}'),
                Some(c) => self.cur_comment.push(c),
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentLessThanSign => match self.next_char() {
                Some('!') => {
                    self.cur_comment.push('!');
                    self.state = InternalState::CommentLessThanSignBang;
                }
                Some('<') => self.cur_comment.push('<'),
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentLessThanSignBang => match self.next_char() {
                Some('-') => self.state = InternalState::CommentLessThanSignBangDash,
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentLessThanSignBangDash => match self.next_char() {
                Some('-') => self.state = InternalState::CommentLessThanSignBangDashDash,
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::CommentEndDash;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentLessThanSignBangDashDash => {
                self.state = InternalState::CommentEnd;
            }
            InternalState::CommentEndDash => match self.next_char() {
                Some('-') => self.state = InternalState::CommentEnd,
                Some(_) => {
                    self.cur_comment.push('-');
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentEnd => match self.next_char() {
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_comment();
                }
                Some('!') => self.state = InternalState::CommentEndBang,
                Some('-') => self.cur_comment.push('-'),
                Some(_) => {
                    self.cur_comment.push_str("--");
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::CommentEndBang => match self.next_char() {
                Some('-') => {
                    self.cur_comment.push_str("--!");
                    self.state = InternalState::CommentEndDash;
                }
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_comment();
                }
                Some(_) => {
                    self.cur_comment.push_str("--!");
                    self.pos -= 1;
                    self.state = InternalState::Comment;
                }
                None => {
                    self.emit_comment();
                    return false;
                }
            },
            InternalState::Doctype => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeDoctypeName;
                }
                Some('>') => {
                    self.pos -= 1;
                    self.state = InternalState::BeforeDoctypeName;
                }
                Some(_) => {
                    self.pos -= 1;
                    self.state = InternalState::BeforeDoctypeName;
                }
                None => {
                    self.cur_doctype = Some((None, None, None, true));
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::BeforeDoctypeName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('>') => {
                    self.cur_doctype = Some((None, None, None, true));
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some('\0') => {
                    self.cur_doctype = Some((Some("\u{FFFD}".to_owned()), None, None, false));
                    self.state = InternalState::DoctypeName;
                }
                Some(c) => {
                    self.cur_doctype =
                        Some((Some(c.to_ascii_lowercase().to_string()), None, None, false));
                    self.state = InternalState::DoctypeName;
                }
                None => {
                    self.cur_doctype = Some((None, None, None, true));
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::DoctypeName => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::AfterDoctypeName;
                }
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some('\0') => {
                    if let Some((Some(ref mut n), _, _, _)) = self.cur_doctype {
                        n.push('\u{FFFD}');
                    }
                }
                Some(c) => {
                    if let Some((Some(ref mut n), _, _, _)) = self.cur_doctype {
                        n.push(c.to_ascii_lowercase());
                    }
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::AfterDoctypeName => {
                if self.peek_str_ci("PUBLIC") {
                    self.pos += 6;
                    self.state = InternalState::AfterDoctypePublicKeyword;
                } else if self.peek_str_ci("SYSTEM") {
                    self.pos += 6;
                    self.state = InternalState::AfterDoctypeSystemKeyword;
                } else {
                    match self.next_char() {
                        Some(c) if c.is_ascii_whitespace() => {}
                        Some('>') => {
                            self.state = InternalState::Data;
                            self.emit_doctype();
                        }
                        Some(_) => {
                            if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                                *fq = true;
                            }
                            self.state = InternalState::BogusDoctype;
                        }
                        None => {
                            if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                                *fq = true;
                            }
                            self.emit_doctype();
                            return false;
                        }
                    }
                }
            }
            InternalState::AfterDoctypePublicKeyword => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeDoctypePublicIdentifier;
                }
                Some('"') => {
                    if let Some((_, ref mut p, _, _)) = self.cur_doctype {
                        *p = Some(String::new());
                    }
                    self.state = InternalState::DoctypePublicIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, ref mut p, _, _)) = self.cur_doctype {
                        *p = Some(String::new());
                    }
                    self.state = InternalState::DoctypePublicIdentifierSingleQuoted;
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::BeforeDoctypePublicIdentifier => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('"') => {
                    if let Some((_, ref mut p, _, _)) = self.cur_doctype {
                        *p = Some(String::new());
                    }
                    self.state = InternalState::DoctypePublicIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, ref mut p, _, _)) = self.cur_doctype {
                        *p = Some(String::new());
                    }
                    self.state = InternalState::DoctypePublicIdentifierSingleQuoted;
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::DoctypePublicIdentifierDoubleQuoted => match self.next_char() {
                Some('"') => self.state = InternalState::AfterDoctypePublicIdentifier,
                Some('\0') => {
                    if let Some((_, Some(ref mut p), _, _)) = self.cur_doctype {
                        p.push('\u{FFFD}');
                    }
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(c) => {
                    if let Some((_, Some(ref mut p), _, _)) = self.cur_doctype {
                        p.push(c);
                    }
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::DoctypePublicIdentifierSingleQuoted => match self.next_char() {
                Some('\'') => self.state = InternalState::AfterDoctypePublicIdentifier,
                Some('\0') => {
                    if let Some((_, Some(ref mut p), _, _)) = self.cur_doctype {
                        p.push('\u{FFFD}');
                    }
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(c) => {
                    if let Some((_, Some(ref mut p), _, _)) = self.cur_doctype {
                        p.push(c);
                    }
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::AfterDoctypePublicIdentifier => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BetweenDoctypePublicAndSystemIdentifiers;
                }
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some('"') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierSingleQuoted;
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::BetweenDoctypePublicAndSystemIdentifiers => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some('"') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierSingleQuoted;
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::AfterDoctypeSystemKeyword => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {
                    self.state = InternalState::BeforeDoctypeSystemIdentifier;
                }
                Some('"') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierSingleQuoted;
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::BeforeDoctypeSystemIdentifier => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('"') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierDoubleQuoted;
                }
                Some('\'') => {
                    if let Some((_, _, ref mut s, _)) = self.cur_doctype {
                        *s = Some(String::new());
                    }
                    self.state = InternalState::DoctypeSystemIdentifierSingleQuoted;
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::BogusDoctype;
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::DoctypeSystemIdentifierDoubleQuoted => match self.next_char() {
                Some('"') => self.state = InternalState::AfterDoctypeSystemIdentifier,
                Some('\0') => {
                    if let Some((_, _, Some(ref mut s), _)) = self.cur_doctype {
                        s.push('\u{FFFD}');
                    }
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(c) => {
                    if let Some((_, _, Some(ref mut s), _)) = self.cur_doctype {
                        s.push(c);
                    }
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::DoctypeSystemIdentifierSingleQuoted => match self.next_char() {
                Some('\'') => self.state = InternalState::AfterDoctypeSystemIdentifier,
                Some('\0') => {
                    if let Some((_, _, Some(ref mut s), _)) = self.cur_doctype {
                        s.push('\u{FFFD}');
                    }
                }
                Some('>') => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(c) => {
                    if let Some((_, _, Some(ref mut s), _)) = self.cur_doctype {
                        s.push(c);
                    }
                }
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::AfterDoctypeSystemIdentifier => match self.next_char() {
                Some(c) if c.is_ascii_whitespace() => {}
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => self.state = InternalState::BogusDoctype,
                None => {
                    if let Some((_, _, _, ref mut fq)) = self.cur_doctype {
                        *fq = true;
                    }
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::BogusDoctype => match self.next_char() {
                Some('>') => {
                    self.state = InternalState::Data;
                    self.emit_doctype();
                }
                Some(_) => {}
                None => {
                    self.emit_doctype();
                    return false;
                }
            },
            InternalState::CdataSection => match self.next_char() {
                Some(']') => self.state = InternalState::CdataSectionBracket,
                Some(c) => self.emit_char(c),
                None => {
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::CdataSectionBracket => match self.next_char() {
                Some(']') => self.state = InternalState::CdataSectionEnd,
                Some(_) => {
                    self.emit_char(']');
                    self.pos -= 1;
                    self.state = InternalState::CdataSection;
                }
                None => {
                    self.emit_char(']');
                    self.flush_chars();
                    return false;
                }
            },
            InternalState::CdataSectionEnd => match self.next_char() {
                Some(']') => self.emit_char(']'),
                Some('>') => self.state = InternalState::Data,
                Some(_) => {
                    self.emit_str("]]");
                    self.pos -= 1;
                    self.state = InternalState::CdataSection;
                }
                None => {
                    self.emit_str("]]");
                    self.flush_chars();
                    return false;
                }
            },
        }
        let _ = self.return_state;
        true
    }
}

fn decode_numeric_codepoint(val: u32) -> char {
    const WIN1252_MAP: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}',
        '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    if val == 0 || val > 0x10FFFF || (0xD800..=0xDFFF).contains(&val) {
        return '\u{FFFD}';
    }
    if (0x80..=0x9F).contains(&val) {
        return WIN1252_MAP[(val - 0x80) as usize];
    }
    core::char::from_u32(val).unwrap_or('\u{FFFD}')
}

/// Serializes an [`ArenaDom`] in exact `html5lib` tree-construction `#document` format.
pub fn format_html5lib_tree(arena: &ArenaDom) -> String {
    let mut out = String::new();
    let emit_doctype = |out: &mut String| {
        if let Some((ref name, ref pub_id, ref sys_id)) = arena.doctype {
            out.push_str("| <!DOCTYPE ");
            out.push_str(name);
            if pub_id.is_some() || sys_id.is_some() {
                out.push_str(" \"");
                out.push_str(pub_id.as_deref().unwrap_or(""));
                out.push_str("\" \"");
                out.push_str(sys_id.as_deref().unwrap_or(""));
                out.push('"');
            }
            out.push_str(">\n");
        }
    };
    if let Some(doc) = arena.get(arena.doc_id) {
        let mut emitted = false;
        for (idx, &cid) in doc.children.iter().enumerate() {
            if !emitted && idx == arena.doctype_pos {
                emit_doctype(&mut out);
                emitted = true;
            }
            format_node(arena, cid, 0, &mut out);
        }
        if !emitted {
            emit_doctype(&mut out);
        }
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

fn format_node(arena: &ArenaDom, root_id: NodeId, start_depth: usize, out: &mut String) {
    let mut stack = vec![(root_id, start_depth)];
    while let Some((id, depth)) = stack.pop() {
        let Some(node) = arena.get(id) else {
            continue;
        };
        let indent = "  ".repeat(depth);
        match &node.node_type {
            NodeType::Document => {
                for &cid in node.children.iter().rev() {
                    stack.push((cid, depth));
                }
            }
            NodeType::Text(t) => {
                out.push_str("| ");
                out.push_str(&indent);
                out.push('"');
                out.push_str(t);
                out.push('"');
                out.push('\n');
            }
            NodeType::Comment(c) => {
                out.push_str("| ");
                out.push_str(&indent);
                out.push_str("<!-- ");
                out.push_str(c);
                out.push_str(" -->\n");
            }
            NodeType::Element(elem) => {
                out.push_str("| ");
                out.push_str(&indent);
                out.push('<');
                match node.namespace {
                    Namespace::Svg => {
                        out.push_str("svg ");
                    }
                    Namespace::MathMl => {
                        out.push_str("math ");
                    }
                    Namespace::Html => {}
                }
                out.push_str(&elem.tag_name);
                out.push_str(">\n");
                let mut attrs = elem.attributes.clone();
                attrs.sort_by(|a, b| a.0.cmp(&b.0));
                for (k, v) in attrs {
                    out.push_str("| ");
                    out.push_str(&"  ".repeat(depth + 1));
                    out.push_str(&k);
                    out.push_str("=\"");
                    out.push_str(&v);
                    out.push_str("\"\n");
                }
                if elem.tag_name == "template" && node.namespace == Namespace::Html {
                    out.push_str("| ");
                    out.push_str(&"  ".repeat(depth + 1));
                    out.push_str("content\n");
                    for &cid in node.children.iter().rev() {
                        stack.push((cid, depth + 2));
                    }
                } else {
                    for &cid in node.children.iter().rev() {
                        stack.push((cid, depth + 1));
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InsertionMode {
    Initial,
    BeforeHtml,
    BeforeHead,
    InHead,
    InHeadNoscript,
    Text,
    AfterHead,
    InBody,
    InTable,
    InCaption,
    InColumnGroup,
    InTableBody,
    InRow,
    InCell,
    InSelect,
    InTemplate,
    InFrameset,
    AfterFrameset,
    AfterAfterFrameset,
    AfterBody,
    AfterAfterBody,
}

fn is_formatting_tag(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "b"
            | "big"
            | "code"
            | "em"
            | "font"
            | "i"
            | "nobr"
            | "s"
            | "small"
            | "strike"
            | "strong"
            | "tt"
            | "u"
    )
}

fn is_special_tag(tag: &str) -> bool {
    matches!(
        tag,
        "address"
            | "applet"
            | "area"
            | "article"
            | "aside"
            | "base"
            | "basefont"
            | "bgsound"
            | "blockquote"
            | "body"
            | "br"
            | "button"
            | "caption"
            | "center"
            | "col"
            | "colgroup"
            | "dd"
            | "details"
            | "dir"
            | "div"
            | "dl"
            | "dt"
            | "embed"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "footer"
            | "form"
            | "frame"
            | "frameset"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "head"
            | "header"
            | "hgroup"
            | "hr"
            | "html"
            | "iframe"
            | "img"
            | "input"
            | "keygen"
            | "li"
            | "link"
            | "listing"
            | "main"
            | "marquee"
            | "menu"
            | "meta"
            | "nav"
            | "noembed"
            | "noframes"
            | "noscript"
            | "object"
            | "ol"
            | "p"
            | "param"
            | "plaintext"
            | "pre"
            | "script"
            | "search"
            | "section"
            | "select"
            | "source"
            | "style"
            | "summary"
            | "table"
            | "tbody"
            | "td"
            | "template"
            | "textarea"
            | "tfoot"
            | "th"
            | "thead"
            | "title"
            | "tr"
            | "track"
            | "ul"
            | "wbr"
            | "xmp"
    )
}

fn is_scope_boundary(tag: &str) -> bool {
    matches!(
        tag,
        "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "template"
    )
}

/// WHATWG HTML5 Tree Builder producing an [`ArenaDom`] directly.
pub struct HtmlTreeBuilder {
    pub arena: ArenaDom,
    open_elements: Vec<NodeId>,
    active_formatting: Vec<Option<NodeId>>,
    head_id: Option<NodeId>,
    form_id: Option<NodeId>,
    mode: InsertionMode,
    original_mode: InsertionMode,
    template_insertion_modes: Vec<InsertionMode>,
    frameset_ok: bool,
    foster_parenting: bool,
    saw_doctype: bool,
    scripting_enabled: bool,
    ignore_next_leading_newline: bool,
    pending_tok_state: Option<TokenizerState>,
    fragment_context: Option<(Namespace, String)>,
}

impl HtmlTreeBuilder {
    pub fn parse_document(html: &str) -> ArenaDom {
        Self::parse_document_with_scripting(html, true)
    }

    pub fn parse_document_with_scripting(html: &str, scripting_enabled: bool) -> ArenaDom {
        let mut tok = HtmlTokenizer::new_internal(html, TokenizerState::Data, None, true);
        let mut tb = Self::new();
        tb.scripting_enabled = scripting_enabled;
        while let Some(token) = tok.next_token() {
            tb.process_token(token);
            if let Some(st) = tb.pending_tok_state.take() {
                tok.set_state(st);
            }
            let in_foreign = tb
                .adjusted_current_node_info()
                .is_some_and(|(ns, _)| ns != Namespace::Html);
            tok.set_allow_cdata(in_foreign);
        }
        tb.finish_document();
        if !tb.saw_doctype {
            tb.arena.quirks_mode = QuirksMode::Quirks;
        }
        tb.arena
    }

    fn finish_document(&mut self) {
        for _ in 0..32 {
            if self.mode == InsertionMode::Text {
                self.open_elements.pop();
                self.mode = self.original_mode;
                continue;
            }
            if self
                .open_elements
                .iter()
                .any(|&id| self.node_tag(id) == Some("template"))
            {
                self.pop_until("template");
                self.clear_active_formatting_to_marker();
                self.template_insertion_modes.pop();
                self.reset_insertion_mode();
                continue;
            }
            match self.mode {
                InsertionMode::InHeadNoscript => {
                    self.pop_until("noscript");
                    self.mode = InsertionMode::InHead;
                }
                InsertionMode::Initial => {
                    self.arena.quirks_mode = QuirksMode::Quirks;
                    self.mode = InsertionMode::BeforeHtml;
                }
                InsertionMode::BeforeHtml => {
                    self.insert_element("html", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::BeforeHead;
                }
                InsertionMode::BeforeHead => {
                    self.head_id = Some(self.insert_element("head", Vec::new(), Namespace::Html));
                    self.mode = InsertionMode::InHead;
                }
                InsertionMode::InHead => {
                    self.pop_until("head");
                    self.mode = InsertionMode::AfterHead;
                }
                InsertionMode::AfterHead => {
                    self.insert_element("body", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::InBody;
                    break;
                }
                _ => break,
            }
        }
    }

    pub fn parse_fragment(
        html: &str,
        context_tag: Option<&str>,
        context_ns: Namespace,
    ) -> ArenaDom {
        Self::parse_fragment_with_scripting(html, context_tag, context_ns, true)
    }

    pub fn parse_fragment_with_scripting(
        html: &str,
        context_tag: Option<&str>,
        context_ns: Namespace,
        scripting_enabled: bool,
    ) -> ArenaDom {
        let ctx_lower = context_tag.map(|c| c.to_ascii_lowercase());
        let initial_tok_state = match (context_ns, ctx_lower.as_deref()) {
            (Namespace::Html, Some("title" | "textarea")) => TokenizerState::Rcdata,
            (Namespace::Html, Some("style" | "xmp" | "iframe" | "noembed" | "noframes")) => {
                TokenizerState::Rawtext
            }
            (Namespace::Html, Some("noscript")) if scripting_enabled => TokenizerState::Rawtext,
            (Namespace::Html, Some("script")) => TokenizerState::ScriptData,
            (Namespace::Html, Some("plaintext")) => TokenizerState::Plaintext,
            _ => TokenizerState::Data,
        };
        let mut tok =
            HtmlTokenizer::new_internal(html, initial_tok_state, ctx_lower.as_deref(), true);
        let mut tb = Self::new();
        tb.scripting_enabled = scripting_enabled;
        tb.saw_doctype = true;
        if let Some(ref ctx) = ctx_lower {
            let html_root = tb.arena.alloc(
                NodeType::Element(ElementData::new("html".to_owned(), Vec::new())),
                Namespace::Html,
            );
            tb.arena.append_child(tb.arena.doc_id, html_root);
            tb.open_elements.push(html_root);
            tb.fragment_context = Some((context_ns, ctx.clone()));
            if context_ns == Namespace::Html && ctx == "template" {
                tb.template_insertion_modes.push(InsertionMode::InTemplate);
            }
            tb.reset_insertion_mode();
        } else {
            tb.mode = InsertionMode::InBody;
        }
        tok.set_allow_cdata(
            tb.adjusted_current_node_info()
                .is_some_and(|(ns, _)| ns != Namespace::Html),
        );
        while let Some(token) = tok.next_token() {
            tb.process_token(token);
            if let Some(st) = tb.pending_tok_state.take() {
                tok.set_state(st);
            }
            tok.set_allow_cdata(
                tb.adjusted_current_node_info()
                    .is_some_and(|(ns, _)| ns != Namespace::Html),
            );
        }
        if tb.mode == InsertionMode::Text {
            tb.open_elements.pop();
            tb.mode = tb.original_mode;
        }
        if ctx_lower.is_some() {
            // Unwrap synthetic <html> root so children sit directly under doc_id
            if let Some(root_id) = tb.open_elements.first().copied() {
                let kids = tb
                    .arena
                    .get(root_id)
                    .map(|n| n.children.clone())
                    .unwrap_or_default();
                if let Some(doc) = tb.arena.get_mut(tb.arena.doc_id) {
                    doc.children.clear();
                }
                for cid in kids {
                    tb.arena.append_child(tb.arena.doc_id, cid);
                }
            }
        }
        tb.arena
    }

    fn new() -> Self {
        Self {
            arena: ArenaDom::new(),
            open_elements: Vec::new(),
            active_formatting: Vec::new(),
            head_id: None,
            form_id: None,
            mode: InsertionMode::Initial,
            original_mode: InsertionMode::Initial,
            template_insertion_modes: Vec::new(),
            frameset_ok: true,
            foster_parenting: false,
            saw_doctype: false,
            scripting_enabled: true,
            ignore_next_leading_newline: false,
            pending_tok_state: None,
            fragment_context: None,
        }
    }

    fn current_node(&self) -> Option<NodeId> {
        self.open_elements.last().copied()
    }

    fn adjusted_current_node_info(&self) -> Option<(Namespace, String)> {
        if self.open_elements.len() == 1 {
            if let Some((ns, ref tag)) = self.fragment_context {
                return Some((ns, tag.clone()));
            }
        }
        let top = self.current_node()?;
        let ns = self.node_ns(top);
        let tag = self.node_tag(top)?.to_owned();
        Some((ns, tag))
    }

    fn node_tag(&self, id: NodeId) -> Option<&str> {
        self.arena.get(id).and_then(|n| match &n.node_type {
            NodeType::Element(e) => Some(e.tag_name.as_str()),
            _ => None,
        })
    }

    fn node_ns(&self, id: NodeId) -> Namespace {
        self.arena
            .get(id)
            .map(|n| n.namespace)
            .unwrap_or(Namespace::Html)
    }

    fn is_foreign_scope_boundary(&self, id: NodeId, tag: &str) -> bool {
        let ns = self.node_ns(id);
        match ns {
            Namespace::Html => is_scope_boundary(tag),
            Namespace::MathMl => {
                matches!(tag, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml")
            }
            Namespace::Svg => {
                tag.eq_ignore_ascii_case("foreignobject") || matches!(tag, "desc" | "title")
            }
        }
    }

    fn has_in_scope(&self, target: &str) -> bool {
        for &id in self.open_elements.iter().rev() {
            if let Some(t) = self.node_tag(id) {
                if t == target && self.node_ns(id) == Namespace::Html {
                    return true;
                }
                if self.is_foreign_scope_boundary(id, t) {
                    return false;
                }
            }
        }
        false
    }

    fn has_in_button_scope(&self, target: &str) -> bool {
        for &id in self.open_elements.iter().rev() {
            if let Some(t) = self.node_tag(id) {
                if t == target && self.node_ns(id) == Namespace::Html {
                    return true;
                }
                if self.is_foreign_scope_boundary(id, t)
                    || (t == "button" && self.node_ns(id) == Namespace::Html)
                {
                    return false;
                }
            }
        }
        false
    }

    fn has_in_list_item_scope(&self, target: &str) -> bool {
        for &id in self.open_elements.iter().rev() {
            if let Some(t) = self.node_tag(id) {
                if t == target && self.node_ns(id) == Namespace::Html {
                    return true;
                }
                if (self.is_foreign_scope_boundary(id, t) || matches!(t, "ol" | "ul"))
                    && (self.node_ns(id) == Namespace::Html
                        || self.is_foreign_scope_boundary(id, t))
                {
                    return false;
                }
            }
        }
        false
    }

    fn has_in_table_scope(&self, target: &str) -> bool {
        for &id in self.open_elements.iter().rev() {
            if let Some(t) = self.node_tag(id) {
                if t == target && self.node_ns(id) == Namespace::Html {
                    return true;
                }
                if matches!(t, "html" | "table" | "template") && self.node_ns(id) == Namespace::Html
                {
                    return false;
                }
            }
        }
        false
    }

    fn close_p_element(&mut self) {
        self.generate_implied_end_tags(Some("p"));
        self.pop_until("p");
    }

    fn generate_implied_end_tags(&mut self, except: Option<&str>) {
        while let Some(top) = self.current_node() {
            if let Some(tag) = self.node_tag(top) {
                if Some(tag) != except
                    && matches!(
                        tag,
                        "dd" | "dt"
                            | "li"
                            | "optgroup"
                            | "option"
                            | "p"
                            | "rb"
                            | "rp"
                            | "rt"
                            | "rtc"
                    )
                {
                    self.open_elements.pop();
                    continue;
                }
            }
            break;
        }
    }

    fn pop_until(&mut self, target: &str) {
        while let Some(id) = self.open_elements.pop() {
            if self.node_tag(id) == Some(target) {
                break;
            }
        }
    }

    fn insert_element(&mut self, tag: &str, attrs: Vec<(String, String)>, ns: Namespace) -> NodeId {
        let mut attrs = attrs;
        let final_tag = if ns == Namespace::Svg {
            normalize_svg_attrs(&mut attrs);
            normalize_foreign_attrs(&mut attrs);
            normalize_svg_tag_name(tag)
        } else if ns == Namespace::MathMl {
            normalize_mathml_attrs(&mut attrs);
            normalize_foreign_attrs(&mut attrs);
            tag
        } else {
            tag
        };
        let id = self.arena.alloc(
            NodeType::Element(ElementData {
                tag_name: final_tag.to_owned(),
                attributes: attrs,
            }),
            ns,
        );
        let parent = self.current_node().unwrap_or(self.arena.doc_id);
        self.append_or_foster(parent, id);
        self.open_elements.push(id);
        id
    }

    fn append_or_foster(&mut self, parent: NodeId, child: NodeId) {
        if self.foster_parenting
            && self
                .node_tag(parent)
                .is_some_and(|t| matches!(t, "table" | "tbody" | "tfoot" | "thead" | "tr"))
        {
            let tmpl_pos = self
                .open_elements
                .iter()
                .rposition(|&id| self.node_tag(id) == Some("template"));
            let tbl_pos = self
                .open_elements
                .iter()
                .rposition(|&id| self.node_tag(id) == Some("table"));
            if let Some(tp) = tmpl_pos {
                if tbl_pos.is_none_or(|tbp| tp > tbp) {
                    let tmpl_id = self.open_elements[tp];
                    self.arena.append_child(tmpl_id, child);
                    return;
                }
            }
            if let Some(tbl_pos) = tbl_pos {
                let tbl_id = self.open_elements[tbl_pos];
                let tbl_parent = self
                    .arena
                    .get(tbl_id)
                    .and_then(|n| n.parent)
                    .unwrap_or(self.arena.doc_id);
                // Insert before `tbl_id` inside `tbl_parent`
                self.arena.append_child(tbl_parent, child);
                if let Some(pnode) = self.arena.get_mut(tbl_parent) {
                    pnode.children.retain(|&c| c != child);
                    if let Some(idx) = pnode.children.iter().position(|&c| c == tbl_id) {
                        pnode.children.insert(idx, child);
                    } else {
                        pnode.children.push(child);
                    }
                }
                return;
            }
        }
        self.arena.append_child(parent, child);
    }

    fn insert_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let parent = self.current_node().unwrap_or(self.arena.doc_id);
        if self.foster_parenting
            && self
                .node_tag(parent)
                .is_some_and(|t| matches!(t, "table" | "tbody" | "tfoot" | "thead" | "tr"))
        {
            if let Some(tbl_pos) = self
                .open_elements
                .iter()
                .rposition(|&id| self.node_tag(id) == Some("table"))
            {
                let tbl_id = self.open_elements[tbl_pos];
                let tbl_parent = self
                    .arena
                    .get(tbl_id)
                    .and_then(|n| n.parent)
                    .unwrap_or(self.arena.doc_id);
                if let Some(prev_cid) = self.arena.get(tbl_parent).and_then(|p| {
                    p.children
                        .iter()
                        .position(|&c| c == tbl_id)
                        .and_then(|i| i.checked_sub(1))
                        .and_then(|pi| p.children.get(pi).copied())
                }) {
                    if let Some(prev_node) = self.arena.get_mut(prev_cid) {
                        if let NodeType::Text(ref mut existing) = prev_node.node_type {
                            existing.push_str(s);
                            return;
                        }
                    }
                }
            }
        }
        // Merge adjacent text nodes
        if let Some(last_cid) = self
            .arena
            .get(parent)
            .and_then(|p| p.children.last().copied())
        {
            if let Some(last_node) = self.arena.get_mut(last_cid) {
                if let NodeType::Text(ref mut existing) = last_node.node_type {
                    existing.push_str(s);
                    return;
                }
            }
        }
        let tid = self
            .arena
            .alloc(NodeType::Text(s.to_owned()), Namespace::Html);
        self.append_or_foster(parent, tid);
    }

    fn insert_comment(&mut self, s: &str, to_doc: bool) {
        let parent = if to_doc {
            self.arena.doc_id
        } else {
            self.current_node().unwrap_or(self.arena.doc_id)
        };
        let cid = self
            .arena
            .alloc(NodeType::Comment(s.to_owned()), Namespace::Html);
        self.arena.append_child(parent, cid);
    }

    fn reconstruct_active_formatting(&mut self) {
        let Some(last) = self.active_formatting.last() else {
            return;
        };
        let Some(last_id) = *last else {
            return;
        };
        if self.open_elements.contains(&last_id) {
            return;
        }
        let mut idx = self.active_formatting.len() - 1;
        while idx > 0 {
            if let Some(prev) = self.active_formatting[idx - 1] {
                if !self.open_elements.contains(&prev) {
                    idx -= 1;
                    continue;
                }
            }
            break;
        }
        for i in idx..self.active_formatting.len() {
            if let Some(orig_id) = self.active_formatting[i] {
                if let Some(NodeType::Element(e)) =
                    self.arena.get(orig_id).map(|n| n.node_type.clone())
                {
                    let new_id = self.insert_element(&e.tag_name, e.attributes, Namespace::Html);
                    self.active_formatting[i] = Some(new_id);
                }
            }
        }
    }

    fn push_active_formatting(&mut self, id: NodeId) {
        let tag = self.node_tag(id).unwrap_or("").to_owned();
        let attrs = self
            .arena
            .get(id)
            .and_then(|n| match &n.node_type {
                NodeType::Element(e) => Some(e.attributes.clone()),
                _ => None,
            })
            .unwrap_or_default();
        // Noah's Ark clause: at most 3 identical formatting elements since last marker
        let mut same = 0usize;
        let mut first_same_idx = None;
        for i in (0..self.active_formatting.len()).rev() {
            let Some(fid) = self.active_formatting[i] else {
                break;
            };
            if let Some(NodeType::Element(e)) = self.arena.get(fid).map(|n| &n.node_type) {
                if e.tag_name == tag && e.attributes == attrs {
                    same += 1;
                    first_same_idx = Some(i);
                }
            }
        }
        if same >= 3 {
            if let Some(rm) = first_same_idx {
                self.active_formatting.remove(rm);
            }
        }
        self.active_formatting.push(Some(id));
    }

    fn clear_active_formatting_to_marker(&mut self) {
        while let Some(entry) = self.active_formatting.pop() {
            if entry.is_none() {
                break;
            }
        }
    }

    fn run_adoption_agency(&mut self, subject: &str) {
        if self.current_node().and_then(|id| self.node_tag(id)) == Some(subject)
            && !self.active_formatting.contains(&self.current_node())
        {
            self.open_elements.pop();
            return;
        }
        for _outer in 0..8 {
            let fmt_pos = self.active_formatting.iter().rposition(|opt| match opt {
                Some(id) => self.node_tag(*id) == Some(subject),
                None => false,
            });
            let Some(fmt_idx) = fmt_pos else {
                // Any other end tag
                self.any_other_end_tag(subject);
                return;
            };
            let fmt_id = self.active_formatting[fmt_idx].unwrap();
            let Some(open_fmt_idx) = self.open_elements.iter().rposition(|&id| id == fmt_id) else {
                self.active_formatting.remove(fmt_idx);
                return;
            };
            if !self.has_in_scope(subject) {
                return;
            }
            let furthest_block_idx = ((open_fmt_idx + 1)..self.open_elements.len()).find(|&idx| {
                let id = self.open_elements[idx];
                self.node_tag(id).is_some_and(is_special_tag)
            });
            let Some(fb_idx) = furthest_block_idx else {
                while self.open_elements.len() > open_fmt_idx {
                    self.open_elements.pop();
                }
                self.active_formatting.remove(fmt_idx);
                return;
            };
            let fb_id = self.open_elements[fb_idx];
            let common_ancestor = self.open_elements[open_fmt_idx - 1];
            let mut bookmark = fmt_idx;
            let mut node_idx = fb_idx;
            let mut last_node = fb_id;
            let mut inner_loop_counter = 0usize;
            loop {
                inner_loop_counter += 1;
                if node_idx == 0 {
                    break;
                }
                node_idx -= 1;
                let node_id = self.open_elements[node_idx];
                if node_id == fmt_id {
                    break;
                }
                let af_pos = self
                    .active_formatting
                    .iter()
                    .position(|&x| x == Some(node_id));
                if inner_loop_counter > 3 {
                    if let Some(af_i) = af_pos {
                        self.active_formatting.remove(af_i);
                        if af_i < bookmark {
                            bookmark -= 1;
                        }
                    }
                    self.open_elements.remove(node_idx);
                    continue;
                }
                let Some(af_i) = af_pos else {
                    self.open_elements.remove(node_idx);
                    continue;
                };
                if last_node == fb_id {
                    bookmark = af_i + 1;
                }
                if let Some(NodeType::Element(e)) =
                    self.arena.get(node_id).map(|n| n.node_type.clone())
                {
                    let clone_id = self.arena.alloc(NodeType::Element(e), Namespace::Html);
                    self.active_formatting[af_i] = Some(clone_id);
                    self.open_elements[node_idx] = clone_id;
                    self.arena.append_child(clone_id, last_node);
                    last_node = clone_id;
                }
            }
            self.append_or_foster(common_ancestor, last_node);
            if let Some(NodeType::Element(e)) = self.arena.get(fmt_id).map(|n| n.node_type.clone())
            {
                let new_fmt = self.arena.alloc(NodeType::Element(e), Namespace::Html);
                let fb_children = self
                    .arena
                    .get(fb_id)
                    .map(|n| n.children.clone())
                    .unwrap_or_default();
                for cid in fb_children {
                    self.arena.append_child(new_fmt, cid);
                }
                self.arena.append_child(fb_id, new_fmt);
                let cur_fmt_pos = self
                    .active_formatting
                    .iter()
                    .position(|&x| x == Some(fmt_id))
                    .unwrap_or(fmt_idx);
                let adj_bookmark = if bookmark > cur_fmt_pos {
                    bookmark - 1
                } else {
                    bookmark
                };
                if cur_fmt_pos < self.active_formatting.len() {
                    self.active_formatting.remove(cur_fmt_pos);
                }
                let ins = adj_bookmark.min(self.active_formatting.len());
                self.active_formatting.insert(ins, Some(new_fmt));
                if let Some(pos) = self.open_elements.iter().position(|&id| id == fmt_id) {
                    self.open_elements.remove(pos);
                }
                if let Some(fb_pos) = self.open_elements.iter().position(|&id| id == fb_id) {
                    self.open_elements.insert(fb_pos + 1, new_fmt);
                }
            }
        }
    }

    fn any_other_end_tag(&mut self, tag: &str) {
        for i in (0..self.open_elements.len()).rev() {
            let id = self.open_elements[i];
            if self.node_tag(id) == Some(tag) {
                self.generate_implied_end_tags(Some(tag));
                self.open_elements.truncate(i);
                break;
            }
            if self.node_tag(id).is_some_and(is_special_tag) {
                break;
            }
        }
    }

    fn process_token(&mut self, tok: HtmlToken) {
        let strip_leading_nl = self.ignore_next_leading_newline;
        self.ignore_next_leading_newline = false;
        let tok = if strip_leading_nl {
            match tok {
                HtmlToken::Character(s) => {
                    let rest = s.strip_prefix('\n').unwrap_or(&s).to_owned();
                    if rest.is_empty() {
                        return;
                    }
                    HtmlToken::Character(rest)
                }
                other => other,
            }
        } else {
            tok
        };
        // Foreign content handling (SVG / MathML) per HTML5 §13.2.6.5
        if let Some((ns, top_tag)) = self.adjusted_current_node_info() {
            if ns != Namespace::Html {
                let is_mathml_text_int = ns == Namespace::MathMl
                    && matches!(top_tag.as_str(), "mi" | "mo" | "mn" | "ms" | "mtext");
                let is_annotation_xml_html = ns == Namespace::MathMl
                    && top_tag == "annotation-xml"
                    && self.current_node().is_some_and(|id| {
                        self.arena.get(id).is_some_and(|n| match &n.node_type {
                            NodeType::Element(e) => e.attributes.iter().any(|(k, v)| {
                                k == "encoding"
                                    && (v.eq_ignore_ascii_case("text/html")
                                        || v.eq_ignore_ascii_case("application/xhtml+xml"))
                            }),
                            _ => false,
                        })
                    });
                let is_html_integration = (ns == Namespace::Svg
                    && (top_tag.eq_ignore_ascii_case("foreignobject")
                        || matches!(top_tag.as_str(), "desc" | "title")))
                    || is_annotation_xml_html;
                let allow_html_start = match &tok {
                    HtmlToken::StartTag { name, .. } => {
                        (is_mathml_text_int && !matches!(name.as_str(), "mglyph" | "malignmark"))
                            || is_html_integration
                            || (ns == Namespace::MathMl
                                && top_tag == "annotation-xml"
                                && name == "svg")
                    }
                    HtmlToken::Character(_) | HtmlToken::Comment(_) | HtmlToken::Doctype { .. } => {
                        is_mathml_text_int || is_html_integration
                    }
                    _ => false,
                };
                if !allow_html_start {
                    match &tok {
                        HtmlToken::Character(s) => {
                            if s.chars().any(|c| !c.is_ascii_whitespace() && c != '\0') {
                                self.frameset_ok = false;
                            }
                            let cleaned: String = s
                                .chars()
                                .map(|c| if c == '\0' { '\u{FFFD}' } else { c })
                                .collect();
                            self.insert_text(&cleaned);
                            return;
                        }
                        HtmlToken::Comment(c) => {
                            self.insert_comment(c, false);
                            return;
                        }
                        HtmlToken::Doctype { .. } => return,
                        HtmlToken::StartTag {
                            name,
                            attrs,
                            self_closing,
                        } => {
                            let is_font_breakout = name == "font"
                                && attrs
                                    .iter()
                                    .any(|(k, _)| matches!(k.as_str(), "color" | "face" | "size"));
                            let is_breakout = is_font_breakout
                                || matches!(
                                    name.as_str(),
                                    "b" | "big"
                                        | "blockquote"
                                        | "body"
                                        | "br"
                                        | "center"
                                        | "code"
                                        | "dd"
                                        | "div"
                                        | "dl"
                                        | "dt"
                                        | "em"
                                        | "embed"
                                        | "h1"
                                        | "h2"
                                        | "h3"
                                        | "h4"
                                        | "h5"
                                        | "h6"
                                        | "head"
                                        | "hr"
                                        | "i"
                                        | "img"
                                        | "li"
                                        | "listing"
                                        | "menu"
                                        | "meta"
                                        | "nobr"
                                        | "ol"
                                        | "p"
                                        | "pre"
                                        | "ruby"
                                        | "s"
                                        | "small"
                                        | "span"
                                        | "strong"
                                        | "strike"
                                        | "sub"
                                        | "sup"
                                        | "table"
                                        | "tt"
                                        | "u"
                                        | "ul"
                                        | "var"
                                );
                            if is_breakout && self.fragment_context.is_none() {
                                while let Some(top_id) = self.current_node() {
                                    let tns = self.node_ns(top_id);
                                    let ttag = self.node_tag(top_id).unwrap_or("");
                                    let int_pt = (tns == Namespace::Svg
                                        && (ttag.eq_ignore_ascii_case("foreignobject")
                                            || matches!(ttag, "desc" | "title")))
                                        || (tns == Namespace::MathMl
                                            && matches!(ttag, "mi" | "mo" | "mn" | "ms" | "mtext"));
                                    if tns == Namespace::Html || int_pt {
                                        break;
                                    }
                                    self.open_elements.pop();
                                }
                                self.process_token(tok);
                                return;
                            } else if is_breakout {
                                while self.open_elements.len() > 1 {
                                    let top_id = *self.open_elements.last().unwrap();
                                    if self.node_ns(top_id) == Namespace::Html {
                                        break;
                                    }
                                    self.open_elements.pop();
                                }
                                // In fragment context when open_elements has only html, break out to Html
                                if self.open_elements.len() == 1 {
                                    let mut attrs_c = attrs.clone();
                                    let _ = &mut attrs_c;
                                    self.handle_in_body_token(tok);
                                    return;
                                }
                            }
                            let id = self.insert_element(name, attrs.clone(), ns);
                            if *self_closing && self.current_node() == Some(id) {
                                self.open_elements.pop();
                            }
                            return;
                        }
                        HtmlToken::EndTag { name, .. } => {
                            if name == "br" || name == "p" {
                                while self.open_elements.len() > 1 {
                                    let top_id = *self.open_elements.last().unwrap();
                                    if self.node_ns(top_id) == Namespace::Html {
                                        break;
                                    }
                                    self.open_elements.pop();
                                }
                                if self.open_elements.len() == 1 && self.fragment_context.is_some()
                                {
                                    self.handle_in_body_token(tok);
                                } else {
                                    self.process_token(tok);
                                }
                                return;
                            }
                            let mut idx = self.open_elements.len();
                            while idx > 0 {
                                idx -= 1;
                                let id = self.open_elements[idx];
                                if idx == 0 && self.fragment_context.is_some() {
                                    return;
                                }
                                if self.node_ns(id) == Namespace::Html {
                                    break;
                                }
                                if self
                                    .node_tag(id)
                                    .is_some_and(|t| t.eq_ignore_ascii_case(name.as_str()))
                                {
                                    self.open_elements.truncate(idx);
                                    return;
                                }
                            }
                            // Hit an HTML-namespace node: fall through to normal insertion mode rules.
                        }
                    }
                }
            }
        }

        match self.mode {
            InsertionMode::Initial => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {}
                HtmlToken::Comment(c) => self.insert_comment(&c, true),
                HtmlToken::Doctype {
                    name,
                    public_id,
                    system_id,
                    force_quirks,
                } => {
                    self.saw_doctype = true;
                    let doc_pos = self
                        .arena
                        .get(self.arena.doc_id)
                        .map_or(0, |d| d.children.len());
                    self.arena.doctype = Some((
                        name.clone().unwrap_or_default(),
                        public_id.clone(),
                        system_id.clone(),
                    ));
                    self.arena.doctype_pos = doc_pos;
                    let pub_l = public_id.as_deref().map(|p| p.to_ascii_lowercase());
                    let sys_l = system_id.as_deref().map(|s| s.to_ascii_lowercase());
                    let is_quirks = force_quirks
                        || name.as_deref() != Some("html")
                        || pub_l.as_deref().is_some_and(|p| {
                            p == "html"
                                || p.starts_with("-//w3c//dtd html 3.2//")
                                || (p.contains("html 4.0") && !p.contains("strict"))
                        })
                        || sys_l.as_deref().is_some_and(|s| {
                            s.is_empty()
                                || s == "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"
                        });
                    if is_quirks {
                        self.arena.quirks_mode = QuirksMode::Quirks;
                    } else if public_id.as_deref().is_some_and(|p| {
                        p.to_ascii_lowercase().contains("transitional")
                            || p.to_ascii_lowercase().contains("frameset")
                    }) {
                        self.arena.quirks_mode = QuirksMode::LimitedQuirks;
                    }
                    self.mode = InsertionMode::BeforeHtml;
                }
                other => {
                    self.arena.quirks_mode = QuirksMode::Quirks;
                    self.mode = InsertionMode::BeforeHtml;
                    self.process_token(other);
                }
            },
            InsertionMode::BeforeHtml => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {}
                HtmlToken::Comment(c) => self.insert_comment(&c, true),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { name, attrs, .. } if name == "html" => {
                    self.insert_element("html", attrs, Namespace::Html);
                    self.mode = InsertionMode::BeforeHead;
                }
                HtmlToken::EndTag { ref name, .. }
                    if !matches!(name.as_str(), "head" | "body" | "html" | "br") => {}
                other => {
                    self.insert_element("html", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::BeforeHead;
                    self.process_token(other);
                }
            },
            InsertionMode::BeforeHead => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {}
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { name, attrs, .. } if name == "head" => {
                    self.head_id = Some(self.insert_element("head", attrs, Namespace::Html));
                    self.mode = InsertionMode::InHead;
                }
                HtmlToken::EndTag { ref name, .. }
                    if !matches!(name.as_str(), "head" | "body" | "html" | "br") => {}
                other => {
                    self.head_id = Some(self.insert_element("head", Vec::new(), Namespace::Html));
                    self.mode = InsertionMode::InHead;
                    self.process_token(other);
                }
            },
            InsertionMode::InHead => {
                if !self.try_process_in_head_token(&tok) {
                    if matches!(tok, HtmlToken::EndTag { ref name, .. } if name == "head") {
                        self.pop_until("head");
                        self.mode = InsertionMode::AfterHead;
                    } else if matches!(tok, HtmlToken::StartTag { ref name, .. } if name == "head")
                    {
                    } else {
                        self.pop_until("head");
                        self.mode = InsertionMode::AfterHead;
                        self.process_token(tok);
                    }
                }
            }
            InsertionMode::InHeadNoscript => match tok {
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::EndTag { ref name, .. } if name == "noscript" => {
                    self.pop_until("noscript");
                    self.mode = InsertionMode::InHead;
                }
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.insert_text(s);
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style"
                    ) =>
                {
                    let _ = self.try_process_in_head_token(&tok);
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(name.as_str(), "head" | "noscript") => {}
                HtmlToken::EndTag { ref name, .. } if name != "br" => {}
                other => {
                    self.pop_until("noscript");
                    self.mode = InsertionMode::InHead;
                    self.process_token(other);
                }
            },
            InsertionMode::Text => match tok {
                HtmlToken::Character(s) => self.insert_text(&s),
                HtmlToken::EndTag { .. } => {
                    self.open_elements.pop();
                    self.mode = self.original_mode;
                }
                other => {
                    self.open_elements.pop();
                    self.mode = self.original_mode;
                    self.process_token(other);
                }
            },
            InsertionMode::AfterHead => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.insert_text(s);
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "body" => {
                    self.insert_element("body", attrs, Namespace::Html);
                    self.frameset_ok = false;
                    self.mode = InsertionMode::InBody;
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "frameset" => {
                    self.insert_element("frameset", attrs, Namespace::Html);
                    self.mode = InsertionMode::InFrameset;
                }
                HtmlToken::StartTag { name, attrs, .. }
                    if matches!(
                        name.as_str(),
                        "base"
                            | "basefont"
                            | "bgsound"
                            | "link"
                            | "meta"
                            | "noframes"
                            | "script"
                            | "style"
                            | "template"
                            | "title"
                    ) =>
                {
                    if let Some(hid) = self.head_id {
                        self.open_elements.push(hid);
                    }
                    let saved_mode = self.mode;
                    self.mode = InsertionMode::InHead;
                    self.process_token(HtmlToken::StartTag {
                        name,
                        attrs,
                        self_closing: false,
                    });
                    if let Some(hid) = self.head_id {
                        self.open_elements.retain(|&id| id != hid);
                    }
                    if self.mode == InsertionMode::InHead {
                        self.mode = saved_mode;
                    } else if self.mode == InsertionMode::Text {
                        self.original_mode = saved_mode;
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if !matches!(name.as_str(), "template" | "body" | "html" | "br") => {}
                HtmlToken::EndTag { ref name, .. } if name == "template" => {
                    self.process_in_head_token(tok);
                }
                other => {
                    self.insert_element("body", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::InBody;
                    self.process_token(other);
                }
            },
            InsertionMode::InBody => match tok {
                HtmlToken::Character(s) => {
                    let clean: String = s.chars().filter(|&c| c != '\0').collect();
                    if !clean.is_empty() {
                        self.reconstruct_active_formatting();
                        self.insert_text(&clean);
                        if clean.chars().any(|c| !c.is_ascii_whitespace()) {
                            self.frameset_ok = false;
                        }
                    }
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                } => {
                    self.handle_in_body_start(&name, attrs, self_closing);
                }
                HtmlToken::EndTag { name, .. } => {
                    self.handle_in_body_end(&name);
                }
            },
            InsertionMode::InTable => match tok {
                HtmlToken::Character(ref s)
                    if s.chars().all(|c| c.is_ascii_whitespace() || c == '\0') =>
                {
                    let clean: String = s.chars().filter(|&c| c != '\0').collect();
                    if !clean.is_empty() {
                        self.insert_text(&clean);
                    }
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { name, attrs, .. } if name == "caption" => {
                    self.clear_stack_back_to_table();
                    self.active_formatting.push(None);
                    self.insert_element("caption", attrs, Namespace::Html);
                    self.mode = InsertionMode::InCaption;
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "colgroup" => {
                    self.clear_stack_back_to_table();
                    self.insert_element("colgroup", attrs, Namespace::Html);
                    self.mode = InsertionMode::InColumnGroup;
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "col" => {
                    self.clear_stack_back_to_table();
                    self.insert_element("colgroup", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::InColumnGroup;
                    self.process_token(HtmlToken::StartTag {
                        name,
                        attrs,
                        self_closing: false,
                    });
                }
                HtmlToken::StartTag { name, attrs, .. }
                    if matches!(name.as_str(), "tbody" | "thead" | "tfoot") =>
                {
                    self.clear_stack_back_to_table();
                    self.insert_element(&name, attrs, Namespace::Html);
                    self.mode = InsertionMode::InTableBody;
                }
                HtmlToken::StartTag { name, attrs, .. }
                    if matches!(name.as_str(), "td" | "th" | "tr") =>
                {
                    self.clear_stack_back_to_table();
                    self.insert_element("tbody", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::InTableBody;
                    self.process_token(HtmlToken::StartTag {
                        name,
                        attrs,
                        self_closing: false,
                    });
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "table" => {
                    if self.has_in_table_scope("table") {
                        self.pop_until("table");
                        self.reset_insertion_mode();
                        self.process_token(HtmlToken::StartTag {
                            name,
                            attrs,
                            self_closing: false,
                        });
                    }
                }
                HtmlToken::EndTag { name, .. } if name == "table" => {
                    if self.has_in_table_scope("table") {
                        self.pop_until("table");
                        self.reset_insertion_mode();
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(name.as_str(), "style" | "script" | "template") =>
                {
                    self.process_in_head_token(tok);
                }
                HtmlToken::EndTag { ref name, .. } if name == "template" => {
                    self.process_in_head_token(tok);
                }
                HtmlToken::StartTag {
                    ref name,
                    ref attrs,
                    ..
                } if name == "input"
                    && attrs
                        .iter()
                        .any(|(k, v)| k == "type" && v.eq_ignore_ascii_case("hidden")) =>
                {
                    self.insert_element("input", attrs.clone(), Namespace::Html);
                    self.open_elements.pop();
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "form" => {
                    let in_template = self
                        .open_elements
                        .iter()
                        .any(|&id| self.node_tag(id) == Some("template"));
                    if !in_template && self.form_id.is_none() {
                        let fid = self.insert_element("form", attrs, Namespace::Html);
                        self.form_id = Some(fid);
                        self.open_elements.pop();
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "body"
                            | "caption"
                            | "col"
                            | "colgroup"
                            | "html"
                            | "tbody"
                            | "td"
                            | "tfoot"
                            | "th"
                            | "thead"
                            | "tr"
                    ) => {}
                other => {
                    self.foster_parenting = true;
                    self.handle_in_body_token(other);
                    self.foster_parenting = false;
                }
            },
            InsertionMode::InCaption => match tok {
                HtmlToken::EndTag { name, .. } if name == "caption" => {
                    if self.has_in_table_scope("caption") {
                        self.generate_implied_end_tags(None);
                        self.pop_until("caption");
                        self.clear_active_formatting_to_marker();
                        self.mode = InsertionMode::InTable;
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption"
                            | "col"
                            | "colgroup"
                            | "tbody"
                            | "td"
                            | "tfoot"
                            | "th"
                            | "thead"
                            | "tr"
                    ) =>
                {
                    if self.has_in_table_scope("caption") {
                        self.generate_implied_end_tags(None);
                        self.pop_until("caption");
                        self.clear_active_formatting_to_marker();
                        self.mode = InsertionMode::InTable;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. } if name == "table" => {
                    if self.has_in_table_scope("caption") {
                        self.generate_implied_end_tags(None);
                        self.pop_until("caption");
                        self.clear_active_formatting_to_marker();
                        self.mode = InsertionMode::InTable;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "body"
                            | "col"
                            | "colgroup"
                            | "html"
                            | "tbody"
                            | "td"
                            | "tfoot"
                            | "th"
                            | "thead"
                            | "tr"
                    ) => {}
                other => self.handle_in_body_token(other),
            },
            InsertionMode::InColumnGroup => match tok {
                HtmlToken::Character(s) => {
                    let ws_end = s
                        .find(|c: char| !c.is_ascii_whitespace())
                        .unwrap_or(s.len());
                    if ws_end > 0 {
                        self.insert_text(&s[..ws_end]);
                    }
                    if ws_end < s.len()
                        && self.current_node().and_then(|id| self.node_tag(id)) == Some("colgroup")
                    {
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                        self.process_token(HtmlToken::Character(s[ws_end..].to_owned()));
                    }
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::Doctype { .. } => {}
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "col" => {
                    self.insert_element("col", attrs, Namespace::Html);
                    self.open_elements.pop();
                }
                HtmlToken::EndTag { name, .. } if name == "colgroup" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("colgroup") {
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                    }
                }
                HtmlToken::EndTag { name, .. } if name == "col" => {}
                HtmlToken::StartTag { ref name, .. } if name == "template" => {
                    self.process_in_head_token(tok);
                }
                HtmlToken::EndTag { ref name, .. } if name == "template" => {
                    self.process_in_head_token(tok);
                }
                other => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("colgroup") {
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                        self.process_token(other);
                    }
                }
            },
            InsertionMode::InTableBody => match tok {
                HtmlToken::StartTag { name, attrs, .. } if name == "tr" => {
                    self.clear_stack_back_to_tag_set(&[
                        "tbody", "tfoot", "thead", "template", "html",
                    ]);
                    self.insert_element("tr", attrs, Namespace::Html);
                    self.mode = InsertionMode::InRow;
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "td" || name == "th" => {
                    self.clear_stack_back_to_tag_set(&[
                        "tbody", "tfoot", "thead", "template", "html",
                    ]);
                    self.insert_element("tr", Vec::new(), Namespace::Html);
                    self.mode = InsertionMode::InRow;
                    self.process_token(HtmlToken::StartTag {
                        name,
                        attrs,
                        self_closing: false,
                    });
                }
                HtmlToken::EndTag { name, .. }
                    if matches!(name.as_str(), "tbody" | "tfoot" | "thead") =>
                {
                    if self.has_in_table_scope(&name) {
                        self.clear_stack_back_to_tag_set(&[
                            "tbody", "tfoot", "thead", "template", "html",
                        ]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead"
                    ) =>
                {
                    if self.has_in_table_scope("tbody")
                        || self.has_in_table_scope("thead")
                        || self.has_in_table_scope("tfoot")
                    {
                        self.clear_stack_back_to_tag_set(&[
                            "tbody", "tfoot", "thead", "template", "html",
                        ]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. } if name == "table" => {
                    if self.has_in_table_scope("tbody")
                        || self.has_in_table_scope("thead")
                        || self.has_in_table_scope("tfoot")
                    {
                        self.clear_stack_back_to_tag_set(&[
                            "tbody", "tfoot", "thead", "template", "html",
                        ]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTable;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr"
                    ) => {}
                other => self.process_as_in_table(other),
            },
            InsertionMode::InRow => match tok {
                HtmlToken::StartTag { name, attrs, .. } if name == "td" || name == "th" => {
                    self.clear_stack_back_to_tag_set(&["tr", "template", "html"]);
                    self.insert_element(&name, attrs, Namespace::Html);
                    self.active_formatting.push(None);
                    self.mode = InsertionMode::InCell;
                }
                HtmlToken::EndTag { name, .. } if name == "tr" => {
                    if self.has_in_table_scope("tr") {
                        self.clear_stack_back_to_tag_set(&["tr", "template", "html"]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTableBody;
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr"
                    ) =>
                {
                    if self.has_in_table_scope("tr") {
                        self.clear_stack_back_to_tag_set(&["tr", "template", "html"]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTableBody;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. } if name == "table" => {
                    if self.has_in_table_scope("tr") {
                        self.clear_stack_back_to_tag_set(&["tr", "template", "html"]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTableBody;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(name.as_str(), "tbody" | "tfoot" | "thead") =>
                {
                    if self.has_in_table_scope(name) && self.has_in_table_scope("tr") {
                        self.clear_stack_back_to_tag_set(&["tr", "template", "html"]);
                        self.open_elements.pop();
                        self.mode = InsertionMode::InTableBody;
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th"
                    ) => {}
                other => self.process_as_in_table(other),
            },
            InsertionMode::InCell => match tok {
                HtmlToken::EndTag { name, .. } if name == "td" || name == "th" => {
                    if self.has_in_table_scope(&name) {
                        self.generate_implied_end_tags(None);
                        self.pop_until(&name);
                        self.clear_active_formatting_to_marker();
                        self.mode = InsertionMode::InRow;
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption"
                            | "col"
                            | "colgroup"
                            | "tbody"
                            | "td"
                            | "tfoot"
                            | "th"
                            | "thead"
                            | "tr"
                    ) =>
                {
                    if self.close_table_cell() {
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(name.as_str(), "table" | "tbody" | "tfoot" | "thead" | "tr") =>
                {
                    if self.has_in_table_scope(name) && self.close_table_cell() {
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "body" | "caption" | "col" | "colgroup" | "html"
                    ) => {}
                other => self.handle_in_body_token(other),
            },
            InsertionMode::InSelect => match tok {
                HtmlToken::Character(s) => {
                    let clean: String = s.chars().filter(|&c| c != '\0').collect();
                    if !clean.is_empty() {
                        self.insert_text(&clean);
                    }
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::StartTag { name, attrs, .. } if name == "option" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("option") {
                        self.open_elements.pop();
                    }
                    self.insert_element("option", attrs, Namespace::Html);
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "optgroup" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("option") {
                        self.open_elements.pop();
                    }
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("optgroup") {
                        self.open_elements.pop();
                    }
                    self.insert_element("optgroup", attrs, Namespace::Html);
                }
                HtmlToken::EndTag { name, .. } if name == "optgroup" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("option")
                        && self.open_elements.len() >= 2
                        && self.node_tag(self.open_elements[self.open_elements.len() - 2])
                            == Some("optgroup")
                    {
                        self.open_elements.pop();
                    }
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("optgroup") {
                        self.open_elements.pop();
                    }
                }
                HtmlToken::EndTag { name, .. } if name == "option" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("option") {
                        self.open_elements.pop();
                    }
                }
                HtmlToken::EndTag { name, .. } if name == "select" => {
                    if self.has_in_select_scope("select") {
                        self.pop_until("select");
                        self.reset_insertion_mode();
                    }
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "hr" => {
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("option") {
                        self.open_elements.pop();
                    }
                    if self.current_node().and_then(|id| self.node_tag(id)) == Some("optgroup") {
                        self.open_elements.pop();
                    }
                    self.insert_element("hr", attrs, Namespace::Html);
                    self.open_elements.pop();
                }
                HtmlToken::StartTag { ref name, .. } if name == "select" => {
                    if self.has_in_select_scope("select") {
                        self.pop_until("select");
                        self.reset_insertion_mode();
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(name.as_str(), "input" | "keygen" | "textarea") =>
                {
                    if self.has_in_select_scope("select") {
                        self.pop_until("select");
                        self.reset_insertion_mode();
                        self.process_token(tok);
                    }
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(name.as_str(), "script" | "template") =>
                {
                    self.process_in_head_token(tok);
                }
                HtmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                } if name == "svg" => {
                    self.reconstruct_active_formatting();
                    let id = self.insert_element("svg", attrs, Namespace::Svg);
                    if self_closing && self.current_node() == Some(id) {
                        self.open_elements.pop();
                    }
                }
                HtmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                } if name == "math" => {
                    self.reconstruct_active_formatting();
                    let id = self.insert_element("math", attrs, Namespace::MathMl);
                    if self_closing && self.current_node() == Some(id) {
                        self.open_elements.pop();
                    }
                }
                HtmlToken::EndTag { ref name, .. } if name == "template" => {
                    self.process_in_head_token(tok);
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption" | "table" | "tbody" | "tfoot" | "thead" | "tr" | "td" | "th"
                    ) =>
                {
                    if self.has_in_table_scope("table") && self.has_in_select_scope("select") {
                        self.pop_until("select");
                        self.reset_insertion_mode();
                        self.process_token(tok);
                    }
                }
                HtmlToken::EndTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption" | "table" | "tbody" | "tfoot" | "thead" | "tr" | "td" | "th"
                    ) && self.has_in_table_scope(name)
                        && self.has_in_select_scope("select") =>
                {
                    self.pop_until("select");
                    self.reset_insertion_mode();
                    self.process_token(tok);
                }
                _ => {}
            },
            InsertionMode::AfterBody => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.insert_text(s);
                }
                HtmlToken::Comment(c) => {
                    if let Some(&html_id) = self.open_elements.first() {
                        let cid = self.arena.alloc(NodeType::Comment(c), Namespace::Html);
                        self.arena.append_child(html_id, cid);
                    }
                }
                HtmlToken::EndTag { name, .. } if name == "html" => {
                    self.mode = InsertionMode::AfterAfterBody;
                }
                other => {
                    self.mode = InsertionMode::InBody;
                    self.process_token(other);
                }
            },
            InsertionMode::AfterAfterBody => match tok {
                HtmlToken::Comment(c) => self.insert_comment(&c, true),
                HtmlToken::Doctype { .. } => self.handle_in_body_token(tok),
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                other => {
                    self.mode = InsertionMode::InBody;
                    self.process_token(other);
                }
            },
            InsertionMode::InTemplate => match tok {
                HtmlToken::Character(_) | HtmlToken::Comment(_) | HtmlToken::Doctype { .. } => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "base"
                            | "basefont"
                            | "bgsound"
                            | "link"
                            | "meta"
                            | "noframes"
                            | "script"
                            | "style"
                            | "template"
                            | "title"
                    ) =>
                {
                    let _ = self.try_process_in_head_token(&tok);
                }
                HtmlToken::EndTag { ref name, .. } if name == "template" => {
                    let _ = self.try_process_in_head_token(&tok);
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(
                        name.as_str(),
                        "caption" | "colgroup" | "tbody" | "tfoot" | "thead"
                    ) =>
                {
                    self.template_insertion_modes.pop();
                    self.template_insertion_modes.push(InsertionMode::InTable);
                    self.mode = InsertionMode::InTable;
                    self.process_token(tok);
                }
                HtmlToken::StartTag { ref name, .. } if name == "col" => {
                    self.template_insertion_modes.pop();
                    self.template_insertion_modes
                        .push(InsertionMode::InColumnGroup);
                    self.mode = InsertionMode::InColumnGroup;
                    self.process_token(tok);
                }
                HtmlToken::StartTag { ref name, .. } if name == "tr" => {
                    self.template_insertion_modes.pop();
                    self.template_insertion_modes
                        .push(InsertionMode::InTableBody);
                    self.mode = InsertionMode::InTableBody;
                    self.process_token(tok);
                }
                HtmlToken::StartTag { ref name, .. } if name == "td" || name == "th" => {
                    self.template_insertion_modes.pop();
                    self.template_insertion_modes.push(InsertionMode::InRow);
                    self.mode = InsertionMode::InRow;
                    self.process_token(tok);
                }
                HtmlToken::StartTag { .. } => {
                    self.template_insertion_modes.pop();
                    self.template_insertion_modes.push(InsertionMode::InBody);
                    self.mode = InsertionMode::InBody;
                    self.process_token(tok);
                }
                HtmlToken::EndTag { .. } => {}
            },
            InsertionMode::InFrameset => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.insert_text(s);
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "frameset" => {
                    self.insert_element("frameset", attrs, Namespace::Html);
                }
                HtmlToken::EndTag { ref name, .. } if name == "frameset" => {
                    if self.open_elements.len() > 1 {
                        self.open_elements.pop();
                        if self.current_node().and_then(|id| self.node_tag(id)) != Some("frameset")
                        {
                            self.mode = InsertionMode::AfterFrameset;
                        }
                    }
                }
                HtmlToken::StartTag { name, attrs, .. } if name == "frame" => {
                    self.insert_element("frame", attrs, Namespace::Html);
                    self.open_elements.pop();
                }
                HtmlToken::StartTag { ref name, .. } if name == "noframes" => {
                    let _ = self.try_process_in_head_token(&tok);
                }
                _ => {}
            },
            InsertionMode::AfterFrameset => match tok {
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.insert_text(s);
                }
                HtmlToken::Comment(c) => self.insert_comment(&c, false),
                HtmlToken::StartTag { ref name, .. } if name == "html" => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::EndTag { ref name, .. } if name == "html" => {
                    self.mode = InsertionMode::AfterAfterFrameset;
                }
                HtmlToken::StartTag { ref name, .. } if name == "noframes" => {
                    let _ = self.try_process_in_head_token(&tok);
                }
                _ => {}
            },
            InsertionMode::AfterAfterFrameset => match tok {
                HtmlToken::Comment(c) => self.insert_comment(&c, true),
                HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                    self.handle_in_body_token(tok);
                }
                HtmlToken::StartTag { ref name, .. }
                    if matches!(name.as_str(), "html" | "noframes") =>
                {
                    if name == "noframes" {
                        let _ = self.try_process_in_head_token(&tok);
                    } else {
                        self.handle_in_body_token(tok);
                    }
                }
                _ => {}
            },
        }
    }

    fn handle_in_body_token(&mut self, tok: HtmlToken) {
        match tok {
            HtmlToken::Character(s) => {
                let clean: String = s.chars().filter(|&c| c != '\0').collect();
                if !clean.is_empty() {
                    self.reconstruct_active_formatting();
                    self.insert_text(&clean);
                }
            }
            HtmlToken::Comment(c) => self.insert_comment(&c, false),
            HtmlToken::Doctype { .. } => {}
            HtmlToken::StartTag {
                name,
                attrs,
                self_closing,
            } => self.handle_in_body_start(&name, attrs, self_closing),
            HtmlToken::EndTag { name, .. } => self.handle_in_body_end(&name),
        }
    }

    fn handle_in_body_start(
        &mut self,
        name: &str,
        attrs: Vec<(String, String)>,
        self_closing: bool,
    ) {
        match name {
            "html" => {
                if !self
                    .open_elements
                    .iter()
                    .any(|&id| self.node_tag(id) == Some("template"))
                {
                    if let Some(&html_id) = self.open_elements.first() {
                        if let Some(n) = self.arena.get_mut(html_id) {
                            if let NodeType::Element(ref mut e) = n.node_type {
                                for (k, v) in attrs {
                                    if !e.has_attr(&k) {
                                        e.attributes.push((k, v));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "body" => {
                if !self
                    .open_elements
                    .iter()
                    .any(|&id| self.node_tag(id) == Some("template"))
                {
                    if let Some(&body_id) = self.open_elements.get(1) {
                        if self.node_tag(body_id) == Some("body") {
                            if let Some(n) = self.arena.get_mut(body_id) {
                                if let NodeType::Element(ref mut e) = n.node_type {
                                    for (k, v) in attrs {
                                        if !e.has_attr(&k) {
                                            e.attributes.push((k, v));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "head" | "caption" | "col" | "colgroup" | "frame" | "tbody" | "td" | "tfoot" | "th"
            | "thead" | "tr" => {}
            "frameset" => {
                if self.frameset_ok && self.open_elements.len() > 1 {
                    let second = self.open_elements[1];
                    if self.node_tag(second) == Some("body") {
                        if let Some(p) = self.arena.get(second).and_then(|n| n.parent) {
                            if let Some(pn) = self.arena.get_mut(p) {
                                pn.children.retain(|&c| c != second);
                            }
                        }
                        self.open_elements.truncate(1);
                        self.insert_element("frameset", attrs, Namespace::Html);
                        self.mode = InsertionMode::InFrameset;
                    }
                }
            }
            "button" => {
                if self.has_in_scope("button") {
                    self.generate_implied_end_tags(None);
                    self.pop_until("button");
                }
                self.reconstruct_active_formatting();
                self.insert_element("button", attrs, Namespace::Html);
                self.frameset_ok = false;
            }
            "plaintext" => {
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element("plaintext", attrs, Namespace::Html);
                self.pending_tok_state = Some(TokenizerState::Plaintext);
            }
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style"
            | "template" | "title" => {
                let _ = self.try_process_in_head_token(&HtmlToken::StartTag {
                    name: name.to_owned(),
                    attrs,
                    self_closing,
                });
            }
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog"
            | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header"
            | "hgroup" | "main" | "menu" | "nav" | "ol" | "p" | "search" | "section"
            | "summary" | "ul" => {
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element(name, attrs, Namespace::Html);
            }
            "optgroup" | "option" => {
                if self.current_node().and_then(|id| self.node_tag(id)) == Some("option") {
                    self.open_elements.pop();
                }
                self.reconstruct_active_formatting();
                self.insert_element(name, attrs, Namespace::Html);
            }
            "rb" | "rtc" => {
                if self.has_in_scope("ruby") {
                    self.generate_implied_end_tags(None);
                }
                self.insert_element(name, attrs, Namespace::Html);
            }
            "rp" | "rt" => {
                if self.has_in_scope("ruby") {
                    self.generate_implied_end_tags(Some("rtc"));
                }
                self.insert_element(name, attrs, Namespace::Html);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                if self
                    .current_node()
                    .and_then(|id| self.node_tag(id))
                    .is_some_and(|t| matches!(t, "h1" | "h2" | "h3" | "h4" | "h5" | "h6"))
                {
                    self.open_elements.pop();
                }
                self.insert_element(name, attrs, Namespace::Html);
            }
            "pre" | "listing" => {
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element(name, attrs, Namespace::Html);
                self.ignore_next_leading_newline = true;
                self.frameset_ok = false;
            }
            "form" => {
                if self.form_id.is_none() {
                    if self.has_in_button_scope("p") {
                        self.close_p_element();
                    }
                    let fid = self.insert_element("form", attrs, Namespace::Html);
                    self.form_id = Some(fid);
                }
            }
            "li" => {
                self.frameset_ok = false;
                for i in (0..self.open_elements.len()).rev() {
                    let id = self.open_elements[i];
                    let tag = self.node_tag(id).unwrap_or("");
                    if tag == "li" {
                        self.generate_implied_end_tags(Some("li"));
                        self.pop_until("li");
                        break;
                    }
                    if is_special_tag(tag) && !matches!(tag, "address" | "div" | "p") {
                        break;
                    }
                }
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element("li", attrs, Namespace::Html);
            }
            "dd" | "dt" => {
                self.frameset_ok = false;
                for i in (0..self.open_elements.len()).rev() {
                    let id = self.open_elements[i];
                    let tag = self.node_tag(id).unwrap_or("").to_owned();
                    if tag == "dd" || tag == "dt" {
                        self.generate_implied_end_tags(Some(&tag));
                        self.pop_until(&tag);
                        break;
                    }
                    if is_special_tag(&tag) && !matches!(tag.as_str(), "address" | "div" | "p") {
                        break;
                    }
                }
                if self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element(name, attrs, Namespace::Html);
            }
            "a" => {
                let existing = self
                    .active_formatting
                    .iter()
                    .rev()
                    .take_while(|opt| opt.is_some())
                    .flatten()
                    .find(|&&id| self.node_tag(id) == Some("a"))
                    .copied();
                if let Some(target_a) = existing {
                    self.run_adoption_agency("a");
                    self.active_formatting.retain(|opt| *opt != Some(target_a));
                    self.open_elements.retain(|&id| id != target_a);
                }
                self.reconstruct_active_formatting();
                let id = self.insert_element("a", attrs, Namespace::Html);
                self.push_active_formatting(id);
            }
            "nobr" => {
                self.reconstruct_active_formatting();
                if self.has_in_scope("nobr") {
                    self.run_adoption_agency("nobr");
                    self.reconstruct_active_formatting();
                }
                let id = self.insert_element("nobr", attrs, Namespace::Html);
                self.push_active_formatting(id);
            }
            "applet" | "marquee" | "object" => {
                self.reconstruct_active_formatting();
                self.insert_element(name, attrs, Namespace::Html);
                self.active_formatting.push(None);
                self.frameset_ok = false;
            }
            t if is_formatting_tag(t) => {
                self.reconstruct_active_formatting();
                let id = self.insert_element(t, attrs, Namespace::Html);
                self.push_active_formatting(id);
            }
            "table" => {
                if self.arena.quirks_mode != QuirksMode::Quirks && self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.insert_element("table", attrs, Namespace::Html);
                self.frameset_ok = false;
                self.mode = InsertionMode::InTable;
            }
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" | "input" | "param" | "source"
            | "track" | "hr" => {
                if name == "hr" && self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                self.reconstruct_active_formatting();
                let is_hidden_input = name == "input"
                    && attrs
                        .iter()
                        .any(|(k, v)| k == "type" && v.eq_ignore_ascii_case("hidden"));
                self.insert_element(name, attrs, Namespace::Html);
                self.open_elements.pop();
                if !matches!(name, "param" | "source" | "track") && !is_hidden_input {
                    self.frameset_ok = false;
                }
            }
            "textarea" | "iframe" | "noembed" | "xmp" => {
                if name == "xmp" && self.has_in_button_scope("p") {
                    self.close_p_element();
                }
                if name != "textarea" {
                    self.reconstruct_active_formatting();
                    self.frameset_ok = false;
                }
                self.insert_element(name, attrs, Namespace::Html);
                if name == "textarea" {
                    self.ignore_next_leading_newline = true;
                    self.frameset_ok = false;
                }
                self.original_mode = self.mode;
                self.mode = InsertionMode::Text;
                self.pending_tok_state = Some(if name == "textarea" {
                    TokenizerState::Rcdata
                } else {
                    TokenizerState::Rawtext
                });
            }
            "noscript" => {
                if self.scripting_enabled {
                    self.insert_element("noscript", attrs, Namespace::Html);
                    self.original_mode = self.mode;
                    self.mode = InsertionMode::Text;
                    self.pending_tok_state = Some(TokenizerState::Rawtext);
                } else {
                    self.reconstruct_active_formatting();
                    self.insert_element("noscript", attrs, Namespace::Html);
                }
            }
            "select" => {
                self.reconstruct_active_formatting();
                self.insert_element("select", attrs, Namespace::Html);
                self.mode = InsertionMode::InSelect;
            }
            "image" => {
                self.reconstruct_active_formatting();
                self.insert_element("img", attrs, Namespace::Html);
                self.open_elements.pop();
                self.frameset_ok = false;
            }
            "svg" => {
                self.reconstruct_active_formatting();
                let id = self.insert_element("svg", attrs, Namespace::Svg);
                if self_closing && self.current_node() == Some(id) {
                    self.open_elements.pop();
                }
            }
            "math" => {
                self.reconstruct_active_formatting();
                let id = self.insert_element("math", attrs, Namespace::MathMl);
                if self_closing && self.current_node() == Some(id) {
                    self.open_elements.pop();
                }
            }
            _ => {
                self.reconstruct_active_formatting();
                let id = self.insert_element(name, attrs, Namespace::Html);
                if is_void_tag(name) && self.current_node() == Some(id) {
                    self.open_elements.pop();
                }
            }
        }
    }

    fn handle_in_body_end(&mut self, name: &str) {
        match name {
            "body" => {
                if self.has_in_scope("body") {
                    self.mode = InsertionMode::AfterBody;
                }
            }
            "html" => {
                if self.has_in_scope("body") {
                    self.mode = InsertionMode::AfterBody;
                    self.process_token(HtmlToken::EndTag {
                        name: "html".to_owned(),
                        self_closing: false,
                    });
                }
            }
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details"
            | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer"
            | "header" | "hgroup" | "listing" | "main" | "menu" | "nav" | "ol" | "pre"
            | "search" | "section" | "summary" | "ul" => {
                if self.has_in_scope(name) {
                    self.generate_implied_end_tags(None);
                    self.pop_until(name);
                }
            }
            "form" => {
                if let Some(fid) = self.form_id.take() {
                    self.generate_implied_end_tags(None);
                    if let Some(pos) = self.open_elements.iter().position(|&id| id == fid) {
                        self.open_elements.remove(pos);
                    }
                }
            }
            "p" => {
                if !self.has_in_button_scope("p") {
                    self.insert_element("p", Vec::new(), Namespace::Html);
                }
                self.close_p_element();
            }
            "li" => {
                if self.has_in_list_item_scope("li") {
                    self.generate_implied_end_tags(Some("li"));
                    self.pop_until("li");
                }
            }
            "dd" | "dt" => {
                if self.has_in_scope(name) {
                    self.generate_implied_end_tags(Some(name));
                    self.pop_until(name);
                }
            }
            "applet" | "marquee" | "object" => {
                if self.has_in_scope(name) {
                    self.generate_implied_end_tags(None);
                    self.pop_until(name);
                    self.clear_active_formatting_to_marker();
                }
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let any_h = ["h1", "h2", "h3", "h4", "h5", "h6"]
                    .iter()
                    .any(|h| self.has_in_scope(h));
                if any_h {
                    self.generate_implied_end_tags(None);
                    while let Some(id) = self.open_elements.pop() {
                        if self
                            .node_tag(id)
                            .is_some_and(|t| matches!(t, "h1" | "h2" | "h3" | "h4" | "h5" | "h6"))
                        {
                            break;
                        }
                    }
                }
            }
            t if is_formatting_tag(t) => {
                self.run_adoption_agency(t);
            }
            "br" => {
                self.reconstruct_active_formatting();
                self.insert_element("br", Vec::new(), Namespace::Html);
                self.open_elements.pop();
            }
            "template" => {
                let _ = self.try_process_in_head_token(&HtmlToken::EndTag {
                    name: "template".to_owned(),
                    self_closing: false,
                });
            }
            _ => {
                self.any_other_end_tag(name);
            }
        }
    }

    fn try_process_in_head_token(&mut self, tok: &HtmlToken) -> bool {
        match tok {
            HtmlToken::Character(ref s) if s.chars().all(|c| c.is_ascii_whitespace()) => {
                self.insert_text(s);
                true
            }
            HtmlToken::Comment(c) => {
                self.insert_comment(c, false);
                true
            }
            HtmlToken::StartTag { name, attrs, .. }
                if matches!(
                    name.as_str(),
                    "base" | "basefont" | "bgsound" | "link" | "meta"
                ) =>
            {
                self.insert_element(name, attrs.clone(), Namespace::Html);
                self.open_elements.pop();
                true
            }
            HtmlToken::StartTag { name, attrs, .. }
                if matches!(name.as_str(), "title" | "noframes" | "style" | "script") =>
            {
                self.insert_element(name, attrs.clone(), Namespace::Html);
                self.original_mode = self.mode;
                self.mode = InsertionMode::Text;
                self.pending_tok_state = Some(match name.as_str() {
                    "title" => TokenizerState::Rcdata,
                    "script" => TokenizerState::ScriptData,
                    _ => TokenizerState::Rawtext,
                });
                true
            }
            HtmlToken::StartTag { name, attrs, .. } if name == "noscript" => {
                self.insert_element(name, attrs.clone(), Namespace::Html);
                if self.scripting_enabled {
                    self.original_mode = self.mode;
                    self.mode = InsertionMode::Text;
                    self.pending_tok_state = Some(TokenizerState::Rawtext);
                } else {
                    self.mode = InsertionMode::InHeadNoscript;
                }
                true
            }
            HtmlToken::StartTag { name, attrs, .. } if name == "template" => {
                self.insert_element("template", attrs.clone(), Namespace::Html);
                self.active_formatting.push(None);
                if self.mode != InsertionMode::InHead {
                    self.frameset_ok = false;
                }
                self.mode = InsertionMode::InTemplate;
                self.template_insertion_modes
                    .push(InsertionMode::InTemplate);
                true
            }
            HtmlToken::EndTag { name, .. } if name == "template" => {
                if self
                    .open_elements
                    .iter()
                    .any(|&id| self.node_tag(id) == Some("template"))
                {
                    self.generate_implied_end_tags(None);
                    self.pop_until("template");
                    self.clear_active_formatting_to_marker();
                    self.template_insertion_modes.pop();
                    self.reset_insertion_mode();
                }
                true
            }
            HtmlToken::EndTag { name, .. }
                if matches!(
                    name.as_str(),
                    "title" | "noframes" | "style" | "script" | "noscript"
                ) =>
            {
                if self
                    .open_elements
                    .iter()
                    .any(|&id| self.node_tag(id) == Some(name.as_str()))
                {
                    self.pop_until(name);
                }
                true
            }
            _ => false,
        }
    }

    fn process_in_head_token(&mut self, tok: HtmlToken) {
        let _ = self.try_process_in_head_token(&tok);
    }

    fn process_as_in_table(&mut self, tok: HtmlToken) {
        let is_template_end = matches!(&tok, HtmlToken::EndTag { name, .. } if name == "template");
        let saved = self.mode;
        self.mode = InsertionMode::InTable;
        self.process_token(tok);
        if self.mode == InsertionMode::InTable && !is_template_end {
            self.mode = saved;
        }
    }

    fn clear_stack_back_to_tag_set(&mut self, tags: &[&str]) {
        while let Some(top) = self.current_node() {
            if self.node_tag(top).is_some_and(|t| tags.contains(&t)) {
                break;
            }
            self.open_elements.pop();
        }
    }

    fn clear_stack_back_to_table(&mut self) {
        self.clear_stack_back_to_tag_set(&["table", "template", "html"]);
    }

    fn close_table_cell(&mut self) -> bool {
        self.generate_implied_end_tags(None);
        if self.has_in_table_scope("td") {
            self.pop_until("td");
            self.clear_active_formatting_to_marker();
            self.mode = InsertionMode::InRow;
            true
        } else if self.has_in_table_scope("th") {
            self.pop_until("th");
            self.clear_active_formatting_to_marker();
            self.mode = InsertionMode::InRow;
            true
        } else {
            false
        }
    }

    fn has_in_select_scope(&self, target: &str) -> bool {
        for &id in self.open_elements.iter().rev() {
            if let Some(t) = self.node_tag(id) {
                if t == target {
                    return true;
                }
                if !matches!(t, "optgroup" | "option") {
                    return false;
                }
            }
        }
        false
    }

    fn reset_insertion_mode(&mut self) {
        let len = self.open_elements.len();
        for (idx_rev, &id) in self.open_elements.iter().rev().enumerate() {
            let last = idx_rev + 1 == len;
            let tag_opt = if last {
                self.fragment_context
                    .as_ref()
                    .map(|(_, t)| t.as_str())
                    .or_else(|| self.node_tag(id))
            } else {
                self.node_tag(id)
            };
            if let Some(tag) = tag_opt {
                self.mode = match tag {
                    "select" => InsertionMode::InSelect,
                    "td" | "th" if !last => InsertionMode::InCell,
                    "tr" => InsertionMode::InRow,
                    "tbody" | "thead" | "tfoot" => InsertionMode::InTableBody,
                    "caption" => InsertionMode::InCaption,
                    "colgroup" => InsertionMode::InColumnGroup,
                    "table" => InsertionMode::InTable,
                    "template" => self
                        .template_insertion_modes
                        .last()
                        .copied()
                        .unwrap_or(InsertionMode::InTemplate),
                    "head" if !last => InsertionMode::InHead,
                    "body" => InsertionMode::InBody,
                    "frameset" => InsertionMode::InFrameset,
                    "html" => {
                        if self.head_id.is_none() {
                            InsertionMode::BeforeHead
                        } else {
                            InsertionMode::AfterHead
                        }
                    }
                    _ if last => InsertionMode::InBody,
                    _ => continue,
                };
                return;
            }
        }
        self.mode = InsertionMode::InBody;
    }
}

fn normalize_svg_tag_name(tag: &str) -> &str {
    match tag {
        "foreignobject" => "foreignObject",
        "lineargradient" => "linearGradient",
        "radialgradient" => "radialGradient",
        "clippath" => "clipPath",
        "textpath" => "textPath",
        "altglyph" => "altGlyph",
        "glyphref" => "glyphRef",
        "animatemotion" => "animateMotion",
        "animatetransform" => "animateTransform",
        "fecolormatrix" => "feColorMatrix",
        "fecomposite" => "feComposite",
        "fegaussianblur" => "feGaussianBlur",
        "femerge" => "feMerge",
        "femergenode" => "feMergeNode",
        "feoffset" => "feOffset",
        _ => tag,
    }
}

fn normalize_mathml_attrs(attrs: &mut [(String, String)]) {
    for (k, _) in attrs.iter_mut() {
        if k == "definitionurl" {
            *k = "definitionURL".to_owned();
        }
    }
}

fn normalize_foreign_attrs(attrs: &mut [(String, String)]) {
    const FOREIGN_ATTRS: &[(&str, &str)] = &[
        ("xlink:actuate", "xlink actuate"),
        ("xlink:arcrole", "xlink arcrole"),
        ("xlink:href", "xlink href"),
        ("xlink:role", "xlink role"),
        ("xlink:show", "xlink show"),
        ("xlink:title", "xlink title"),
        ("xlink:type", "xlink type"),
        ("xml:lang", "xml lang"),
        ("xml:space", "xml space"),
        ("xmlns:xlink", "xmlns xlink"),
    ];
    for (k, _) in attrs.iter_mut() {
        for &(raw, norm) in FOREIGN_ATTRS {
            if k == raw {
                *k = norm.to_owned();
                break;
            }
        }
    }
}

fn normalize_svg_attrs(attrs: &mut [(String, String)]) {
    const SVG_ATTR_CASE: &[(&str, &str)] = &[
        ("viewbox", "viewBox"),
        ("preserveaspectratio", "preserveAspectRatio"),
        ("gradientunits", "gradientUnits"),
        ("gradienttransform", "gradientTransform"),
        ("patternunits", "patternUnits"),
        ("clippathunits", "clipPathUnits"),
        ("stddeviation", "stdDeviation"),
        ("markerwidth", "markerWidth"),
        ("markerheight", "markerHeight"),
        ("refx", "refX"),
        ("refy", "refY"),
    ];
    for (k, _) in attrs.iter_mut() {
        for &(lower, camel) in SVG_ATTR_CASE {
            if k == lower {
                *k = camel.to_owned();
                break;
            }
        }
    }
}
