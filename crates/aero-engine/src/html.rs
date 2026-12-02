//! # Aero HTML5 Parser & Tree Builder
//!
//! A fast, zero-dependency, `no_std + alloc` pure-Rust HTML5 tokenizer and DOM tree builder.
//! Handles arbitrary real-world HTML, implicit tag closing (`<p>`, `<li>`, `<td>`, `<tr>`, etc.),
//! void elements, raw-text elements (`<script>`, `<style>`, `<textarea>`, `<title>`),
//! CDATA sections, SVG/MathML foreign tags, and HTML5 character entities.

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec::Vec,
};

use crate::dom::{is_void_tag, ElementData, Node, NodeType};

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

/// Collapses runs of HTML ASCII whitespace into single spaces.
fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_ws = false;
    for c in input.chars() {
        if c.is_ascii_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(c);
            prev_ws = false;
        }
    }
    out
}

/// Returns true if opening `new_tag` implicitly closes an open `open_tag` in HTML5.
fn should_implicitly_close(open_tag: &str, new_tag: &str) -> bool {
    match open_tag {
        "p" => matches!(
            new_tag,
            "address"
                | "article"
                | "aside"
                | "blockquote"
                | "details"
                | "dialog"
                | "dd"
                | "div"
                | "dl"
                | "dt"
                | "fieldset"
                | "figcaption"
                | "figure"
                | "footer"
                | "form"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "header"
                | "hgroup"
                | "hr"
                | "li"
                | "main"
                | "menu"
                | "nav"
                | "ol"
                | "p"
                | "pre"
                | "section"
                | "table"
                | "ul"
        ),
        "li" => new_tag == "li",
        "dt" | "dd" => matches!(new_tag, "dt" | "dd"),
        "option" => matches!(new_tag, "option" | "optgroup"),
        "optgroup" => new_tag == "optgroup",
        "td" | "th" => matches!(new_tag, "td" | "th" | "tr" | "tbody" | "tfoot" | "thead"),
        "tr" => matches!(new_tag, "tr" | "tbody" | "tfoot" | "thead"),
        "thead" | "tbody" | "tfoot" => matches!(new_tag, "tbody" | "tfoot" | "thead"),
        "head" => new_tag == "body",
        _ => false,
    }
}

/// Returns true if `tag` preserves raw whitespace (no collapsing).
fn preserves_whitespace(tag: Option<&str>) -> bool {
    matches!(
        tag,
        Some("pre") | Some("code") | Some("textarea") | Some("xmp")
    )
}

fn is_inline_tag_name(tag: &str) -> bool {
    matches!(
        tag,
        "a" | "span"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "u"
            | "s"
            | "small"
            | "mark"
            | "abbr"
            | "cite"
            | "code"
            | "kbd"
            | "sub"
            | "sup"
            | "label"
            | "button"
            | "img"
            | "svg"
            | "input"
            | "select"
            | "time"
            | "data"
            | "q"
    )
}

/// Tokenizer and DOM tree builder parser state.
pub struct HtmlParser {
    chars: Vec<char>,
    pos: usize,
}

impl HtmlParser {
    /// Constructs a parser instance from raw HTML text.
    pub fn new(html: &str) -> Self {
        HtmlParser {
            chars: html.chars().collect(),
            pos: 0,
        }
    }

    /// Parses the HTML string into a root Document DOM node.
    pub fn parse(html: &str) -> Node {
        let mut parser = HtmlParser::new(html);
        let nodes = parser.parse_nodes(None);
        Node::new_document(nodes)
    }

    /// Parses an HTML fragment (e.g. for `innerHTML` assignment).
    pub fn parse_fragment(html: &str) -> Vec<Node> {
        let mut parser = HtmlParser::new(html);
        parser.parse_nodes(None)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.pos + offset).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.chars.get(self.pos).copied();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn starts_with(&self, s: &str) -> bool {
        let mut idx = self.pos;
        for sc in s.chars() {
            match self.chars.get(idx) {
                Some(&c) if c == sc => idx += 1,
                _ => return false,
            }
        }
        true
    }

    fn starts_with_ignore_ascii_case(&self, s: &str) -> bool {
        let mut idx = self.pos;
        for sc in s.chars() {
            match self.chars.get(idx) {
                Some(&c) if c.eq_ignore_ascii_case(&sc) => idx += 1,
                _ => return false,
            }
        }
        true
    }

    fn consume_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.next();
            } else {
                break;
            }
        }
    }

    /// Peek the upcoming start tag name without advancing `self.pos`.
    fn peek_start_tag_name(&self) -> Option<String> {
        if self.peek() != Some('<') {
            return None;
        }
        let mut idx = self.pos + 1;
        let mut name = String::new();
        while let Some(&c) = self.chars.get(idx) {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ':' {
                name.push(c.to_ascii_lowercase());
                idx += 1;
            } else {
                break;
            }
        }
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    /// Peek the upcoming end tag name without advancing `self.pos`.
    fn peek_end_tag_name(&self) -> Option<String> {
        if !self.starts_with("</") {
            return None;
        }
        let mut idx = self.pos + 2;
        let mut name = String::new();
        while let Some(&c) = self.chars.get(idx) {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ':' {
                name.push(c.to_ascii_lowercase());
                idx += 1;
            } else {
                break;
            }
        }
        if name.is_empty() {
            None
        } else {
            Some(name)
        }
    }

    fn parse_nodes(&mut self, parent_tag: Option<&str>) -> Vec<Node> {
        let mut nodes = Vec::new();
        let preserve_ws = preserves_whitespace(parent_tag);

        while self.pos < self.chars.len() {
            if self.starts_with("<!--") {
                if let Some(comment) = self.parse_comment() {
                    nodes.push(comment);
                }
            } else if self.starts_with("<![CDATA[") {
                let cdata = self.parse_cdata();
                if !cdata.is_empty() {
                    nodes.push(Node::new_text(&cdata));
                }
            } else if self.starts_with_ignore_ascii_case("<!DOCTYPE") || self.starts_with("<!") {
                self.consume_until_char('>');
                self.next(); // skip '>'
            } else if self.starts_with("</") {
                if let Some(close_name) = self.peek_end_tag_name() {
                    if let Some(pt) = parent_tag {
                        if close_name == pt {
                            // Matched our parent's closing tag: return so parent consumes it
                            break;
                        }
                        // Stray/mismatched closing tag inside an element; if it closes an ancestor
                        // like `</div>` while inside `<p>`, break out so ancestor can close.
                        if matches!(
                            close_name.as_str(),
                            "html"
                                | "body"
                                | "head"
                                | "div"
                                | "section"
                                | "article"
                                | "main"
                                | "header"
                                | "footer"
                                | "nav"
                                | "ul"
                                | "ol"
                                | "table"
                                | "tr"
                                | "tbody"
                                | "thead"
                                | "tfoot"
                                | "form"
                        ) {
                            break;
                        }
                    }
                    // Skip stray closing tag
                    self.pos += 2;
                    self.consume_until_char('>');
                    if self.peek() == Some('>') {
                        self.next();
                    }
                } else {
                    self.pos += 2;
                    self.consume_until_char('>');
                    if self.peek() == Some('>') {
                        self.next();
                    }
                }
            } else if self.peek() == Some('<') {
                // Check for implicit closing of `parent_tag` before opening a new tag
                if let (Some(pt), Some(next_tag)) = (parent_tag, self.peek_start_tag_name()) {
                    if should_implicitly_close(pt, &next_tag) {
                        break;
                    }
                }

                if let Some(element) = self.parse_element() {
                    nodes.push(element);
                } else {
                    // Stray '<' not forming a tag
                    self.next();
                    nodes.push(Node::new_text("<"));
                }
            } else {
                let raw_text = self.parse_text();
                let decoded = decode_entities(&raw_text);
                if preserve_ws {
                    if !decoded.is_empty() {
                        nodes.push(Node::new_text(&decoded));
                    }
                } else {
                    let collapsed = collapse_whitespace(&decoded);
                    if !collapsed.trim().is_empty() {
                        // Preserve single boundary spaces adjacent to inline siblings (e.g. `things <span>you</span>`)
                        let mut text_val = collapsed;
                        let is_inline_parent = parent_tag.is_some_and(is_inline_tag_name);
                        if nodes.is_empty() && !is_inline_parent {
                            text_val = text_val.trim_start().to_owned();
                        }
                        if !text_val.is_empty() {
                            nodes.push(Node::new_text(&text_val));
                        }
                    } else if collapsed == " " {
                        // Keep inter-element space inside inline contexts or after an inline element
                        let prev_is_inline = nodes
                            .last()
                            .is_some_and(|n| n.tag_name().is_some_and(is_inline_tag_name));
                        let is_inline_parent = parent_tag.is_some_and(is_inline_tag_name);
                        if (is_inline_parent && !nodes.is_empty()) || prev_is_inline {
                            nodes.push(Node::new_text(" "));
                        }
                    }
                }
            }
        }
        nodes
    }

    fn parse_comment(&mut self) -> Option<Node> {
        self.pos += 4; // Skip "<!--"
        let mut comment_text = String::new();
        while self.pos < self.chars.len() {
            if self.starts_with("-->") {
                self.pos += 3;
                return Some(Node::new_comment(comment_text.trim()));
            }
            if let Some(c) = self.next() {
                comment_text.push(c);
            }
        }
        Some(Node::new_comment(comment_text.trim()))
    }

    fn parse_cdata(&mut self) -> String {
        self.pos += 9; // Skip "<![CDATA["
        let mut data = String::new();
        while self.pos < self.chars.len() {
            if self.starts_with("]]>") {
                self.pos += 3;
                break;
            }
            if let Some(c) = self.next() {
                data.push(c);
            }
        }
        data
    }

    fn parse_text(&mut self) -> String {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == '<' {
                break;
            }
            text.push(c);
            self.next();
        }
        text
    }

    fn parse_element(&mut self) -> Option<Node> {
        let saved_pos = self.pos;
        self.next(); // Skip '<'
        let tag_name = self.parse_tag_name();
        if tag_name.is_empty() {
            self.pos = saved_pos;
            return None;
        }

        let tag_lower = tag_name.to_lowercase();
        let attributes = self.parse_attributes();

        let mut is_self_closing = false;
        self.consume_whitespace();
        if self.peek() == Some('/') {
            self.next();
            is_self_closing = true;
        }
        if self.peek() == Some('>') {
            self.next();
        }

        let is_void = is_void_tag(&tag_lower);

        let mut children = Vec::new();
        if !is_self_closing && !is_void {
            if matches!(
                tag_lower.as_str(),
                "script" | "style" | "textarea" | "title" | "xmp"
            ) {
                let raw_content = self.consume_raw_until_closing_tag(&tag_lower);
                let final_content = if tag_lower == "textarea" || tag_lower == "title" {
                    decode_entities(&raw_content)
                } else {
                    raw_content
                };
                if !final_content.is_empty() {
                    children.push(Node::new_text(&final_content));
                }
            } else {
                children = self.parse_nodes(Some(&tag_lower));
                self.consume_closing_tag(&tag_lower);
            }
        }

        Some(Node {
            node_type: NodeType::Element(ElementData::new(tag_lower, attributes)),
            children,
        })
    }

    fn parse_tag_name(&mut self) -> String {
        let mut name = String::new();
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ':' {
                name.push(c);
                self.next();
            } else {
                break;
            }
        }
        name
    }

    fn parse_attributes(&mut self) -> Vec<(String, String)> {
        let mut attributes = Vec::new();

        loop {
            self.consume_whitespace();
            if self.peek() == Some('>') || self.peek() == Some('/') || self.peek().is_none() {
                break;
            }

            let attr_name = self.parse_tag_name();
            if attr_name.is_empty() {
                self.next();
                continue;
            }

            self.consume_whitespace();
            let attr_val = if self.peek() == Some('=') {
                self.next(); // Skip '='
                self.consume_whitespace();
                self.parse_attribute_value()
            } else {
                // Boolean attribute (e.g. `disabled`, `checked`)
                attr_name.clone()
            };

            attributes.push((attr_name.to_lowercase(), decode_entities(&attr_val)));
        }

        attributes
    }

    fn parse_attribute_value(&mut self) -> String {
        let quote = self.peek();
        if quote == Some('"') || quote == Some('\'') {
            let quote_char = quote.unwrap();
            self.next(); // Skip open quote
            let mut val = String::new();
            while let Some(c) = self.peek() {
                if c == quote_char {
                    self.next(); // Skip close quote
                    break;
                }
                val.push(c);
                self.next();
            }
            val
        } else {
            // Unquoted attribute value
            let mut val = String::new();
            while let Some(c) = self.peek() {
                if c.is_whitespace() || c == '>' || c == '/' {
                    break;
                }
                val.push(c);
                self.next();
            }
            val
        }
    }

    fn consume_until_char(&mut self, target: char) {
        while let Some(c) = self.peek() {
            if c == target {
                break;
            }
            self.next();
        }
    }

    fn consume_closing_tag(&mut self, expected_tag: &str) {
        self.consume_whitespace();
        if self.starts_with("</") {
            if let Some(close_name) = self.peek_end_tag_name() {
                if close_name == expected_tag {
                    self.pos += 2;
                    let _ = self.parse_tag_name();
                    self.consume_until_char('>');
                    if self.peek() == Some('>') {
                        self.next();
                    }
                }
            }
        }
    }

    fn consume_raw_until_closing_tag(&mut self, tag: &str) -> String {
        let close_needle = format!("</{}", tag.to_lowercase());
        let mut content = String::new();

        while self.pos < self.chars.len() {
            if self.starts_with_ignore_ascii_case(&close_needle) {
                let after = self.peek_at(close_needle.len());
                if matches!(
                    after,
                    Some('>') | Some(' ') | Some('\t') | Some('\n') | Some('\r') | None
                ) {
                    self.pos += close_needle.len();
                    self.consume_until_char('>');
                    if self.peek() == Some('>') {
                        self.next();
                    }
                    break;
                }
            }
            if let Some(c) = self.next() {
                content.push(c);
            }
        }
        content
    }
}
