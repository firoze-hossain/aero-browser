//! Pure-Rust `no_std + alloc` RegExp compiler & backtracking matcher for `AeroJsVm`.

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::string::{String, ToString};
use alloc_crate::vec;
use alloc_crate::vec::Vec;

#[derive(Clone, Debug)]
pub struct RegExpMatch {
    pub start: usize,
    pub end: usize,
    pub captures: Vec<Option<String>>,
}

#[derive(Clone, Debug)]
pub struct AeroRegExp {
    pub pattern: String,
    pub flags: String,
    pub ignore_case: bool,
    pub global: bool,
    pub multiline: bool,
    ast: Node,
    group_count: usize,
}

#[derive(Clone, Debug)]
enum CharClassItem {
    Single(char),
    Range(char, char),
    Digit,
    NonDigit,
    Word,
    NonWord,
    Space,
    NonSpace,
}

#[derive(Clone, Debug)]
enum Node {
    Empty,
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    AnchorStart,
    AnchorEnd,
    Any,
    Lit(char),
    Class {
        negated: bool,
        items: Vec<CharClassItem>,
    },
    Repeat {
        inner: alloc_crate::boxed::Box<Node>,
        min: usize,
        max: Option<usize>,
        greedy: bool,
    },
    Group {
        index: Option<usize>,
        inner: alloc_crate::boxed::Box<Node>,
    },
}

impl AeroRegExp {
    pub fn compile(pattern: &str, flags: &str) -> Result<Self, String> {
        let ignore_case = flags.contains('i');
        let global = flags.contains('g');
        let multiline = flags.contains('m');
        let chars: Vec<char> = pattern.chars().collect();
        let mut p = RegexParser {
            chars: &chars,
            pos: 0,
            group_count: 0,
        };
        let ast = p.parse_alt()?;
        if p.pos != chars.len() {
            return Err("SyntaxError: Invalid regular expression".to_string());
        }
        Ok(Self {
            pattern: pattern.to_string(),
            flags: flags.to_string(),
            ignore_case,
            global,
            multiline,
            ast,
            group_count: p.group_count,
        })
    }

    pub fn exec_at(&self, input: &str, start_char_idx: usize) -> Option<RegExpMatch> {
        let chars: Vec<char> = input.chars().collect();
        let start_from = start_char_idx.min(chars.len());
        for s in start_from..=chars.len() {
            let mut caps = vec![None; self.group_count];
            if let Some(end) = self.match_node(&self.ast, &chars, s, &mut caps) {
                return Some(RegExpMatch {
                    start: s,
                    end,
                    captures: caps,
                });
            }
        }
        None
    }

    pub fn find_all(&self, input: &str) -> Vec<RegExpMatch> {
        let chars: Vec<char> = input.chars().collect();
        let mut out = Vec::new();
        let mut idx = 0usize;
        while idx <= chars.len() {
            if let Some(m) = self.exec_at(input, idx) {
                let next_idx = if m.end > m.start { m.end } else { m.end + 1 };
                out.push(m);
                idx = next_idx;
            } else {
                break;
            }
        }
        out
    }

    fn match_node(
        &self,
        node: &Node,
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<String>>,
    ) -> Option<usize> {
        match node {
            Node::Empty => Some(pos),
            Node::AnchorStart => {
                if pos == 0 || (self.multiline && pos > 0 && chars[pos - 1] == '\n') {
                    Some(pos)
                } else {
                    None
                }
            }
            Node::AnchorEnd => {
                if pos == chars.len() || (self.multiline && pos < chars.len() && chars[pos] == '\n')
                {
                    Some(pos)
                } else {
                    None
                }
            }
            Node::Any => {
                if pos < chars.len() && chars[pos] != '\n' && chars[pos] != '\r' {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::Lit(c) => {
                if pos < chars.len() && self.eq_char(chars[pos], *c) {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::Class { negated, items } => {
                if pos >= chars.len() {
                    return None;
                }
                let ch = chars[pos];
                let matched = items.iter().any(|it| self.match_class_item(it, ch));
                if matched != *negated {
                    Some(pos + 1)
                } else {
                    None
                }
            }
            Node::Seq(nodes) => self.match_seq(nodes, 0, chars, pos, caps),
            Node::Alt(alts) => {
                for a in alts {
                    let saved = caps.clone();
                    if let Some(end) = self.match_node(a, chars, pos, caps) {
                        return Some(end);
                    }
                    *caps = saved;
                }
                None
            }
            Node::Group { index, inner } => {
                let saved = caps.clone();
                if let Some(end) = self.match_node(inner, chars, pos, caps) {
                    if let Some(i) = index {
                        let s: String = chars[pos..end].iter().collect();
                        if *i < caps.len() {
                            caps[*i] = Some(s);
                        }
                    }
                    Some(end)
                } else {
                    *caps = saved;
                    None
                }
            }
            Node::Repeat {
                inner,
                min,
                max,
                greedy,
            } => self.match_repeat(inner, *min, *max, *greedy, &[], chars, pos, caps),
        }
    }

    fn match_seq(
        &self,
        nodes: &[Node],
        idx: usize,
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<String>>,
    ) -> Option<usize> {
        if idx >= nodes.len() {
            return Some(pos);
        }
        if let Node::Repeat {
            inner,
            min,
            max,
            greedy,
        } = &nodes[idx]
        {
            return self.match_repeat(
                inner,
                *min,
                *max,
                *greedy,
                &nodes[idx + 1..],
                chars,
                pos,
                caps,
            );
        }
        let saved = caps.clone();
        if let Some(next_pos) = self.match_node(&nodes[idx], chars, pos, caps) {
            if let Some(end) = self.match_seq(nodes, idx + 1, chars, next_pos, caps) {
                return Some(end);
            }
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
        rest: &[Node],
        chars: &[char],
        pos: usize,
        caps: &mut Vec<Option<String>>,
    ) -> Option<usize> {
        let mut positions = vec![(pos, caps.clone())];
        let mut cur_pos = pos;
        let mut cur_caps = caps.clone();
        let limit = max.unwrap_or(chars.len() + 1);
        for _ in 0..limit {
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

    fn eq_char(&self, a: char, b: char) -> bool {
        if a == b {
            true
        } else if self.ignore_case {
            a.eq_ignore_ascii_case(&b)
        } else {
            false
        }
    }

    fn match_class_item(&self, item: &CharClassItem, ch: char) -> bool {
        match item {
            CharClassItem::Single(c) => self.eq_char(ch, *c),
            CharClassItem::Range(a, b) => {
                if self.ignore_case {
                    let lc = ch.to_ascii_lowercase();
                    lc >= a.to_ascii_lowercase() && lc <= b.to_ascii_lowercase()
                } else {
                    ch >= *a && ch <= *b
                }
            }
            CharClassItem::Digit => ch.is_ascii_digit(),
            CharClassItem::NonDigit => !ch.is_ascii_digit(),
            CharClassItem::Word => ch.is_ascii_alphanumeric() || ch == '_',
            CharClassItem::NonWord => !(ch.is_ascii_alphanumeric() || ch == '_'),
            CharClassItem::Space => ch.is_whitespace(),
            CharClassItem::NonSpace => !ch.is_whitespace(),
        }
    }
}

struct RegexParser<'a> {
    chars: &'a [char],
    pos: usize,
    group_count: usize,
}

impl<'a> RegexParser<'a> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn parse_alt(&mut self) -> Result<Node, String> {
        let mut alts = vec![self.parse_seq()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            alts.push(self.parse_seq()?);
        }
        if alts.len() == 1 {
            Ok(alts.pop().unwrap())
        } else {
            Ok(Node::Alt(alts))
        }
    }

    fn parse_seq(&mut self) -> Result<Node, String> {
        let mut nodes = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            let atom = self.parse_atom()?;
            let quantified = self.parse_quantifier(atom)?;
            nodes.push(quantified);
        }
        if nodes.is_empty() {
            Ok(Node::Empty)
        } else if nodes.len() == 1 {
            Ok(nodes.pop().unwrap())
        } else {
            Ok(Node::Seq(nodes))
        }
    }

    fn parse_atom(&mut self) -> Result<Node, String> {
        let c = self
            .next()
            .ok_or_else(|| "SyntaxError: Unexpected end of regex".to_string())?;
        match c {
            '^' => Ok(Node::AnchorStart),
            '$' => Ok(Node::AnchorEnd),
            '.' => Ok(Node::Any),
            '[' => self.parse_class(),
            '(' => {
                let non_capturing = self.chars.get(self.pos..self.pos + 2) == Some(&['?', ':']);
                let idx = if non_capturing {
                    self.pos += 2;
                    None
                } else {
                    let i = self.group_count;
                    self.group_count += 1;
                    Some(i)
                };
                let inner = self.parse_alt()?;
                if self.next() != Some(')') {
                    return Err("SyntaxError: Unterminated group in regex".to_string());
                }
                Ok(Node::Group {
                    index: idx,
                    inner: alloc_crate::boxed::Box::new(inner),
                })
            }
            '\\' => {
                let esc = self
                    .next()
                    .ok_or_else(|| "SyntaxError: Trailing backslash in regex".to_string())?;
                match esc {
                    'd' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::Digit],
                    }),
                    'D' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::NonDigit],
                    }),
                    'w' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::Word],
                    }),
                    'W' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::NonWord],
                    }),
                    's' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::Space],
                    }),
                    'S' => Ok(Node::Class {
                        negated: false,
                        items: vec![CharClassItem::NonSpace],
                    }),
                    'n' => Ok(Node::Lit('\n')),
                    'r' => Ok(Node::Lit('\r')),
                    't' => Ok(Node::Lit('\t')),
                    other => Ok(Node::Lit(other)),
                }
            }
            other => Ok(Node::Lit(other)),
        }
    }

    fn parse_class(&mut self) -> Result<Node, String> {
        let negated = if self.peek() == Some('^') {
            self.pos += 1;
            true
        } else {
            false
        };
        let mut items = Vec::new();
        while let Some(c) = self.next() {
            if c == ']' {
                return Ok(Node::Class { negated, items });
            }
            let first = if c == '\\' {
                let esc = self
                    .next()
                    .ok_or_else(|| "SyntaxError: Trailing escape in class".to_string())?;
                match esc {
                    'd' => {
                        items.push(CharClassItem::Digit);
                        continue;
                    }
                    'D' => {
                        items.push(CharClassItem::NonDigit);
                        continue;
                    }
                    'w' => {
                        items.push(CharClassItem::Word);
                        continue;
                    }
                    'W' => {
                        items.push(CharClassItem::NonWord);
                        continue;
                    }
                    's' => {
                        items.push(CharClassItem::Space);
                        continue;
                    }
                    'S' => {
                        items.push(CharClassItem::NonSpace);
                        continue;
                    }
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    other => other,
                }
            } else {
                c
            };
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).is_some_and(|&nc| nc != ']')
            {
                self.pos += 1;
                let end = self.next().unwrap();
                items.push(CharClassItem::Range(first, end));
            } else {
                items.push(CharClassItem::Single(first));
            }
        }
        Err("SyntaxError: Unterminated character class".to_string())
    }

    fn parse_quantifier(&mut self, atom: Node) -> Result<Node, String> {
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('{') => {
                let save = self.pos;
                self.pos += 1;
                let mut n1 = String::new();
                while let Some(d) = self.peek().filter(|c| c.is_ascii_digit()) {
                    n1.push(d);
                    self.pos += 1;
                }
                if n1.is_empty() {
                    self.pos = save;
                    return Ok(atom);
                }
                let min_v = n1.parse::<usize>().unwrap_or(0);
                let max_v = if self.peek() == Some(',') {
                    self.pos += 1;
                    let mut n2 = String::new();
                    while let Some(d) = self.peek().filter(|c| c.is_ascii_digit()) {
                        n2.push(d);
                        self.pos += 1;
                    }
                    if n2.is_empty() {
                        None
                    } else {
                        Some(n2.parse::<usize>().unwrap_or(min_v))
                    }
                } else {
                    Some(min_v)
                };
                if self.peek() != Some('}') {
                    self.pos = save;
                    return Ok(atom);
                }
                self.pos += 1;
                (min_v, max_v)
            }
            _ => return Ok(atom),
        };
        let greedy = if self.peek() == Some('?') {
            self.pos += 1;
            false
        } else {
            true
        };
        Ok(Node::Repeat {
            inner: alloc_crate::boxed::Box::new(atom),
            min,
            max,
            greedy,
        })
    }
}
