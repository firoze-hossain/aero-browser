//! Real ECMAScript RegExp Compiler & Backtracking VM (M5).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Debug, Clone)]
pub enum CharClassItem {
    Single(char),
    Range(char, char),
    Digit,
    NonDigit,
    Word,
    NonWord,
    Space,
    NonSpace,
}

#[derive(Debug, Clone)]
pub enum Node {
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Literal(char),
    Any,
    AnchorStart,
    AnchorEnd,
    WordBoundary(bool),
    Class { negated: bool, items: Vec<CharClassItem> },
    Group { index: Option<usize>, inner: alloc::boxed::Box<Node> },
    Repeat { inner: alloc::boxed::Box<Node>, min: usize, max: Option<usize>, greedy: bool },
}

#[derive(Debug, Clone)]
pub struct CompiledRegExp {
    pub pattern: String,
    pub flags: String,
    pub ignore_case: bool,
    pub global: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub num_groups: usize,
    pub group_names: Vec<Option<String>>,
    pub last_index: usize,
    root: Node,
}

impl CompiledRegExp {
    pub fn compile(pattern: &str, flags: &str) -> Result<Self, String> {
        let mut ignore_case = false;
        let mut global = false;
        let mut multiline = false;
        let mut dot_all = false;
        for ch in flags.chars() {
            match ch {
                'i' => ignore_case = true,
                'g' => global = true,
                'm' => multiline = true,
                's' => dot_all = true,
                'u' | 'y' | 'd' => {}
                other => return Err(format!("SyntaxError: Invalid regular expression flag '{other}'")),
            }
        }
        let chars: Vec<char> = pattern.chars().collect();
        let mut p = ReParser {
            chars: &chars,
            pos: 0,
            group_count: 0,
            group_names: Vec::new(),
        };
        let root = p.parse_alt()?;
        if p.pos < chars.len() {
            return Err(String::from("SyntaxError: Unmatched ')' in regular expression"));
        }
        Ok(Self {
            pattern: pattern.to_string(),
            flags: flags.to_string(),
            ignore_case,
            global,
            multiline,
            dot_all,
            num_groups: p.group_count,
            group_names: p.group_names,
            last_index: 0,
            root,
        })
    }

    pub fn test(&mut self, input: &str) -> bool {
        let start = if self.global { self.last_index } else { 0 };
        let res = self.exec_at(input, start);
        if self.global {
            self.last_index = res.as_ref().map_or(0, |m| m.1);
        }
        res.is_some()
    }

    pub fn exec(&mut self, input: &str) -> Option<(usize, usize, Vec<Option<String>>)> {
        let start = if self.global { self.last_index } else { 0 };
        let res = self.exec_at(input, start);
        if self.global {
            self.last_index = res.as_ref().map_or(0, |m| m.1);
        }
        res
    }

    pub fn exec_at(
        &self,
        input: &str,
        start_char_idx: usize,
    ) -> Option<(usize, usize, Vec<Option<String>>)> {
        let chars: Vec<char> = input.chars().collect();
        if start_char_idx > chars.len() {
            return None;
        }
        for s in start_char_idx..=chars.len() {
            let mut caps = vec![None; self.num_groups];
            if let Some(end) = self.match_node(&self.root, &chars, s, &mut caps) {
                let mut groups = Vec::with_capacity(self.num_groups);
                for c in caps {
                    groups.push(c.map(|(a, b)| chars[a..b].iter().collect()));
                }
                return Some((s, end, groups));
            }
        }
        None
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
        let mut parts = Vec::new();
        let mut pos = 0usize;
        while pos <= chars.len() {
            if let Some((s, e, _)) = self.exec_at(input, pos) {
                if s == e && e == pos && pos == chars.len() {
                    break;
                }
                parts.push(chars[pos..s].iter().collect());
                pos = if e == s { e + 1 } else { e };
            } else {
                parts.push(chars[pos..].iter().collect());
                break;
            }
        }
        parts
    }

    fn match_node(
        &self,
        node: &Node,
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<(usize, usize)>>,
    ) -> Option<usize> {
        match node {
            Node::Seq(items) => self.match_seq(items, 0, chars, pos, caps),
            Node::Alt(branches) => {
                for b in branches {
                    let saved = caps.clone();
                    if let Some(end) = self.match_node(b, chars, pos, caps) {
                        return Some(end);
                    }
                    *caps = saved;
                }
                None
            }
            Node::Literal(expected) => {
                let &actual = chars.get(pos)?;
                if self.char_eq(actual, *expected) {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::Any => {
                let &actual = chars.get(pos)?;
                if self.dot_all || (actual != '\n' && actual != '\r') {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::AnchorStart => {
                if pos == 0 || (self.multiline && pos > 0 && chars[pos - 1] == '\n') {
                    Some(pos)
                } else {
                    None
                }
            }
            Node::AnchorEnd => {
                if pos == chars.len() || (self.multiline && pos < chars.len() && chars[pos] == '\n') {
                    Some(pos)
                } else {
                    None
                }
            }
            Node::WordBoundary(neg) => {
                let left_w = pos > 0 && is_word_char(chars[pos - 1]);
                let right_w = pos < chars.len() && is_word_char(chars[pos]);
                let is_b = left_w != right_w;
                if is_b != *neg { Some(pos) } else { None }
            }
            Node::Class { negated, items } => {
                let &actual = chars.get(pos)?;
                let matched = items.iter().any(|it| self.match_class_item(it, actual));
                if matched != *negated {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::Group { index, inner } => {
                let end = self.match_node(inner, chars, pos, caps)?;
                if let Some(idx) = index
                    && *idx < caps.len() {
                        caps[*idx] = Some((pos, end));
                    }
                Some(end)
            }
            Node::Repeat {
                inner,
                min,
                max,
                greedy,
            } => self.match_repeat(inner, *min, *max, *greedy, chars, pos, caps, &[]),
        }
    }

    fn match_seq(
        &self,
        items: &[Node],
        idx: usize,
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<(usize, usize)>>,
    ) -> Option<usize> {
        if idx >= items.len() {
            return Some(pos);
        }
        if let Node::Repeat {
            inner,
            min,
            max,
            greedy,
        } = &items[idx]
        {
            return self.match_repeat(
                inner,
                *min,
                *max,
                *greedy,
                chars,
                pos,
                caps,
                &items[idx + 1..],
            );
        }
        let saved = caps.clone();
        if let Some(next_pos) = self.match_node(&items[idx], chars, pos, caps)
            && let Some(end) = self.match_seq(items, idx + 1, chars, next_pos, caps) {
                return Some(end);
            }
        *caps = saved;
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn match_repeat(
        &self,
        inner: &Node,
        min: usize,
        max: Option<usize>,
        greedy: bool,
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<(usize, usize)>>,
        rest: &[Node],
    ) -> Option<usize> {
        let mut positions = Vec::new();
        positions.push((pos, caps.clone()));
        let limit = max.unwrap_or(usize::MAX);
        let mut cur_pos = pos;
        let mut cur_caps = caps.clone();
        while positions.len() - 1 < limit {
            let mut next_caps = cur_caps.clone();
            if let Some(np) = self.match_node(inner, chars, cur_pos, &mut next_caps) {
                if np == cur_pos && positions.len() > min {
                    break;
                }
                cur_pos = np;
                cur_caps = next_caps.clone();
                positions.push((np, next_caps));
            } else {
                break;
            }
        }
        if positions.len() - 1 < min {
            return None;
        }
        if greedy {
            for (p, c) in positions.into_iter().skip(min).rev() {
                let mut try_caps = c;
                if let Some(end) = self.match_seq(rest, 0, chars, p, &mut try_caps) {
                    *caps = try_caps;
                    return Some(end);
                }
            }
        } else {
            for (p, c) in positions.into_iter().skip(min) {
                let mut try_caps = c;
                if let Some(end) = self.match_seq(rest, 0, chars, p, &mut try_caps) {
                    *caps = try_caps;
                    return Some(end);
                }
            }
        }
        None
    }

    fn char_eq(&self, a: char, b: char) -> bool {
        if a == b {
            return true;
        }
        if self.ignore_case {
            a.eq_ignore_ascii_case(&b)
        } else {
            false
        }
    }

    fn match_class_item(&self, item: &CharClassItem, ch: char) -> bool {
        match item {
            CharClassItem::Single(c) => self.char_eq(ch, *c),
            CharClassItem::Range(lo, hi) => {
                if self.ignore_case {
                    let lc = ch.to_ascii_lowercase();
                    lc >= lo.to_ascii_lowercase() && lc <= hi.to_ascii_lowercase()
                } else {
                    ch >= *lo && ch <= *hi
                }
            }
            CharClassItem::Digit => ch.is_ascii_digit(),
            CharClassItem::NonDigit => !ch.is_ascii_digit(),
            CharClassItem::Word => is_word_char(ch),
            CharClassItem::NonWord => !is_word_char(ch),
            CharClassItem::Space => ch.is_whitespace(),
            CharClassItem::NonSpace => !ch.is_whitespace(),
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

struct ReParser<'a> {
    chars: &'a [char],
    pos: usize,
    group_count: usize,
    group_names: Vec<Option<String>>,
}

impl<'a> ReParser<'a> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn parse_alt(&mut self) -> Result<Node, String> {
        let mut branches = vec![self.parse_seq()?];
        while self.peek() == Some('|') {
            self.bump();
            branches.push(self.parse_seq()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Node::Alt(branches))
        }
    }

    fn parse_seq(&mut self) -> Result<Node, String> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == ')' || c == '|' {
                break;
            }
            items.push(self.parse_quantified()?);
        }
        Ok(Node::Seq(items))
    }

    fn parse_quantified(&mut self) -> Result<Node, String> {
        let atom = self.parse_atom()?;
        let (min, max) = match self.peek() {
            Some('*') => {
                self.bump();
                (0, None)
            }
            Some('+') => {
                self.bump();
                (1, None)
            }
            Some('?') => {
                self.bump();
                (0, Some(1))
            }
            Some('{') => self.parse_brace_quant().unwrap_or((1, Some(1))),
            _ => return Ok(atom),
        };
        let greedy = if self.peek() == Some('?') {
            self.bump();
            false
        } else {
            true
        };
        Ok(Node::Repeat {
            inner: alloc::boxed::Box::new(atom),
            min,
            max,
            greedy,
        })
    }

    fn parse_brace_quant(&mut self) -> Option<(usize, Option<usize>)> {
        let saved = self.pos;
        self.bump(); // '{'
        let min = self.read_uint()?;
        let max = if self.peek() == Some(',') {
            self.bump();
            if self.peek() == Some('}') {
                None
            } else {
                Some(self.read_uint()?)
            }
        } else {
            Some(min)
        };
        if self.bump() == Some('}') {
            Some((min, max))
        } else {
            self.pos = saved;
            None
        }
    }

    fn read_uint(&mut self) -> Option<usize> {
        let start = self.pos;
        let mut val = 0usize;
        while let Some(c) = self.peek() {
            if let Some(d) = c.to_digit(10) {
                val = val.saturating_mul(10).saturating_add(d as usize);
                self.bump();
            } else {
                break;
            }
        }
        if self.pos > start { Some(val) } else { None }
    }

    fn parse_atom(&mut self) -> Result<Node, String> {
        let c = self.bump().ok_or_else(|| String::from("SyntaxError: unexpected end of regex"))?;
        match c {
            '.' => Ok(Node::Any),
            '^' => Ok(Node::AnchorStart),
            '$' => Ok(Node::AnchorEnd),
            '[' => self.parse_class(),
            '(' => {
                let index = if self.peek() == Some('?') {
                    self.bump();
                    if self.peek() == Some(':') {
                        self.bump();
                        None
                    } else if self.peek() == Some('<') {
                        self.bump();
                        let mut gname = String::new();
                        while let Some(ch) = self.bump() {
                            if ch == '>' {
                                break;
                            }
                            gname.push(ch);
                        }
                        let idx = self.group_count;
                        self.group_count += 1;
                        self.group_names.push(Some(gname));
                        Some(idx)
                    } else {
                        None
                    }
                } else {
                    let idx = self.group_count;
                    self.group_count += 1;
                    self.group_names.push(None);
                    Some(idx)
                };
                let inner = self.parse_alt()?;
                if self.bump() != Some(')') {
                    return Err(String::from("SyntaxError: unterminated group in regex"));
                }
                Ok(Node::Group {
                    index,
                    inner: alloc::boxed::Box::new(inner),
                })
            }
            '\\' => self.parse_escape_node(),
            other => Ok(Node::Literal(other)),
        }
    }

    fn parse_escape_node(&mut self) -> Result<Node, String> {
        let c = self.bump().ok_or_else(|| String::from("SyntaxError: trailing backslash in regex"))?;
        match c {
            'd' => Ok(Node::Class { negated: false, items: vec![CharClassItem::Digit] }),
            'D' => Ok(Node::Class { negated: true, items: vec![CharClassItem::Digit] }),
            'w' => Ok(Node::Class { negated: false, items: vec![CharClassItem::Word] }),
            'W' => Ok(Node::Class { negated: true, items: vec![CharClassItem::Word] }),
            's' => Ok(Node::Class { negated: false, items: vec![CharClassItem::Space] }),
            'S' => Ok(Node::Class { negated: true, items: vec![CharClassItem::Space] }),
            'b' => Ok(Node::WordBoundary(false)),
            'B' => Ok(Node::WordBoundary(true)),
            'n' => Ok(Node::Literal('\n')),
            'r' => Ok(Node::Literal('\r')),
            't' => Ok(Node::Literal('\t')),
            other => Ok(Node::Literal(other)),
        }
    }

    fn parse_class(&mut self) -> Result<Node, String> {
        let negated = if self.peek() == Some('^') {
            self.bump();
            true
        } else {
            false
        };
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == ']' {
                self.bump();
                return Ok(Node::Class { negated, items });
            }
            let first = self.parse_class_char()?;
            if self.peek() == Some('-') && self.chars.get(self.pos + 1) != Some(&']')
                && let CharClassItem::Single(lo) = first {
                    self.bump(); // '-'
                    if let CharClassItem::Single(hi) = self.parse_class_char()? {
                        items.push(CharClassItem::Range(lo, hi));
                        continue;
                    }
                }
            items.push(first);
        }
        Err(String::from("SyntaxError: unterminated character class in regex"))
    }

    fn parse_class_char(&mut self) -> Result<CharClassItem, String> {
        let c = self.bump().ok_or_else(|| String::from("SyntaxError: unexpected end of class"))?;
        if c == '\\' {
            let e = self.bump().ok_or_else(|| String::from("SyntaxError: trailing backslash"))?;
            return Ok(match e {
                'd' => CharClassItem::Digit,
                'D' => CharClassItem::NonDigit,
                'w' => CharClassItem::Word,
                'W' => CharClassItem::NonWord,
                's' => CharClassItem::Space,
                'S' => CharClassItem::NonSpace,
                'n' => CharClassItem::Single('\n'),
                'r' => CharClassItem::Single('\r'),
                't' => CharClassItem::Single('\t'),
                other => CharClassItem::Single(other),
            });
        }
        Ok(CharClassItem::Single(c))
    }
}
