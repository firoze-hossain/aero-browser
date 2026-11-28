//! # AeroJS Lexer
//!
//! Pure-Rust, `no_std + alloc` ECMAScript tokenizer.

#![allow(unused)]

#[cfg(not(feature = "std"))]
extern crate alloc;
#[cfg(not(feature = "std"))]
use alloc::{
    borrow::ToOwned,
    string::{String, ToString},
    vec::Vec,
};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals
    Number(f64),
    String(String),
    Template(String),
    Ident(String),
    True,
    False,
    Null,
    Undefined,

    // Keywords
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
    In,
    Of,
    Break,
    Continue,
    Switch,
    Case,
    Default,
    Try,
    Catch,
    Finally,
    Throw,
    New,
    This,
    Class,
    Extends,
    Super,
    Typeof,
    Instanceof,
    Void,
    Delete,
    Async,
    Await,

    // Punctuation & Operators
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Dot,
    Spread,      // ...
    Colon,
    Question,
    OptChain,    // ?.
    Nullish,     // ??
    Arrow,       // =>
    Plus,
    Minus,
    Star,
    StarStar,    // **
    Slash,
    Percent,
    PlusPlus,
    MinusMinus,
    Eq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    EqEq,
    EqEqEq,
    NotEq,
    NotEqEq,
    Lt,
    Le,
    Gt,
    Ge,
    Bang,
    AndAnd,
    OrOr,
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
    Shl,
    Shr,

    Eof,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub line: usize,
}

pub fn tokenize(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut tokens = Vec::new();

    while pos < chars.len() {
        let c = chars[pos];
        if c.is_whitespace() {
            if c == '\n' {
                line += 1;
            }
            pos += 1;
            continue;
        }

        // Line comment
        if c == '/' && chars.get(pos + 1) == Some(&'/') {
            pos += 2;
            while pos < chars.len() && chars[pos] != '\n' {
                pos += 1;
            }
            continue;
        }

        // Block comment
        if c == '/' && chars.get(pos + 1) == Some(&'*') {
            pos += 2;
            while pos + 1 < chars.len() {
                if chars[pos] == '\n' {
                    line += 1;
                }
                if chars[pos] == '*' && chars[pos + 1] == '/' {
                    pos += 2;
                    break;
                }
                pos += 1;
            }
            continue;
        }

        // Strings
        if c == '"' || c == '\'' || c == '`' {
            let quote = c;
            pos += 1;
            let mut s = String::new();
            while pos < chars.len() {
                let ch = chars[pos];
                if ch == '\n' {
                    line += 1;
                }
                if ch == '\\' && pos + 1 < chars.len() {
                    pos += 1;
                    let esc = match chars[pos] {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '\\' => '\\',
                        '\'' => '\'',
                        '"' => '"',
                        '`' => '`',
                        other => other,
                    };
                    s.push(esc);
                    pos += 1;
                } else if ch == quote {
                    pos += 1;
                    break;
                } else {
                    s.push(ch);
                    pos += 1;
                }
            }
            let kind = if quote == '`' {
                TokenKind::Template(s)
            } else {
                TokenKind::String(s)
            };
            tokens.push(Token { kind, line });
            continue;
        }

        // Numbers
        if c.is_ascii_digit() || (c == '.' && chars.get(pos + 1).map_or(false, |d| d.is_ascii_digit())) {
            let start = pos;
            if c == '0' && matches!(chars.get(pos + 1), Some('x') | Some('X')) {
                pos += 2;
                while pos < chars.len() && chars[pos].is_ascii_hexdigit() {
                    pos += 1;
                }
                let hex: String = chars[start + 2..pos].iter().collect();
                let val = u64::from_str_radix(&hex, 16).unwrap_or(0) as f64;
                tokens.push(Token {
                    kind: TokenKind::Number(val),
                    line,
                });
                continue;
            }
            while pos < chars.len() && (chars[pos].is_ascii_digit() || chars[pos] == '.') {
                pos += 1;
            }
            if pos < chars.len() && (chars[pos] == 'e' || chars[pos] == 'E') {
                pos += 1;
                if pos < chars.len() && (chars[pos] == '+' || chars[pos] == '-') {
                    pos += 1;
                }
                while pos < chars.len() && chars[pos].is_ascii_digit() {
                    pos += 1;
                }
            }
            let num_str: String = chars[start..pos].iter().collect();
            let val = num_str.parse::<f64>().unwrap_or(f64::NAN);
            tokens.push(Token {
                kind: TokenKind::Number(val),
                line,
            });
            continue;
        }

        // Identifiers / Keywords
        if c.is_alphabetic() || c == '_' || c == '$' {
            let start = pos;
            while pos < chars.len()
                && (chars[pos].is_alphanumeric() || chars[pos] == '_' || chars[pos] == '$')
            {
                pos += 1;
            }
            let ident: String = chars[start..pos].iter().collect();
            let kind = match ident.as_str() {
                "let" => TokenKind::Let,
                "const" => TokenKind::Const,
                "var" => TokenKind::Var,
                "function" => TokenKind::Function,
                "return" => TokenKind::Return,
                "if" => TokenKind::If,
                "else" => TokenKind::Else,
                "while" => TokenKind::While,
                "do" => TokenKind::Do,
                "for" => TokenKind::For,
                "in" => TokenKind::In,
                "of" => TokenKind::Of,
                "break" => TokenKind::Break,
                "continue" => TokenKind::Continue,
                "switch" => TokenKind::Switch,
                "case" => TokenKind::Case,
                "default" => TokenKind::Default,
                "try" => TokenKind::Try,
                "catch" => TokenKind::Catch,
                "finally" => TokenKind::Finally,
                "throw" => TokenKind::Throw,
                "new" => TokenKind::New,
                "this" => TokenKind::This,
                "class" => TokenKind::Class,
                "extends" => TokenKind::Extends,
                "super" => TokenKind::Super,
                "typeof" => TokenKind::Typeof,
                "instanceof" => TokenKind::Instanceof,
                "void" => TokenKind::Void,
                "delete" => TokenKind::Delete,
                "async" => TokenKind::Async,
                "await" => TokenKind::Await,
                "true" => TokenKind::True,
                "false" => TokenKind::False,
                "null" => TokenKind::Null,
                "undefined" => TokenKind::Undefined,
                _ => TokenKind::Ident(ident),
            };
            tokens.push(Token { kind, line });
            continue;
        }

        // Multi-char operators
        let next1 = chars.get(pos + 1).copied();
        let next2 = chars.get(pos + 2).copied();
        let kind = match (c, next1, next2) {
            ('.', Some('.'), Some('.')) => {
                pos += 3;
                TokenKind::Spread
            }
            ('=', Some('='), Some('=')) => {
                pos += 3;
                TokenKind::EqEqEq
            }
            ('!', Some('='), Some('=')) => {
                pos += 3;
                TokenKind::NotEqEq
            }
            ('=', Some('>'), _) => {
                pos += 2;
                TokenKind::Arrow
            }
            ('=', Some('='), _) => {
                pos += 2;
                TokenKind::EqEq
            }
            ('!', Some('='), _) => {
                pos += 2;
                TokenKind::NotEq
            }
            ('<', Some('='), _) => {
                pos += 2;
                TokenKind::Le
            }
            ('>', Some('='), _) => {
                pos += 2;
                TokenKind::Ge
            }
            ('<', Some('<'), _) => {
                pos += 2;
                TokenKind::Shl
            }
            ('>', Some('>'), _) => {
                pos += 2;
                TokenKind::Shr
            }
            ('&', Some('&'), _) => {
                pos += 2;
                TokenKind::AndAnd
            }
            ('|', Some('|'), _) => {
                pos += 2;
                TokenKind::OrOr
            }
            ('?', Some('?'), _) => {
                pos += 2;
                TokenKind::Nullish
            }
            ('?', Some('.'), _) => {
                pos += 2;
                TokenKind::OptChain
            }
            ('+', Some('+'), _) => {
                pos += 2;
                TokenKind::PlusPlus
            }
            ('-', Some('-'), _) => {
                pos += 2;
                TokenKind::MinusMinus
            }
            ('+', Some('='), _) => {
                pos += 2;
                TokenKind::PlusEq
            }
            ('-', Some('='), _) => {
                pos += 2;
                TokenKind::MinusEq
            }
            ('*', Some('*'), _) => {
                pos += 2;
                TokenKind::StarStar
            }
            ('*', Some('='), _) => {
                pos += 2;
                TokenKind::StarEq
            }
            ('/', Some('='), _) => {
                pos += 2;
                TokenKind::SlashEq
            }
            ('(', _, _) => {
                pos += 1;
                TokenKind::LParen
            }
            (')', _, _) => {
                pos += 1;
                TokenKind::RParen
            }
            ('{', _, _) => {
                pos += 1;
                TokenKind::LBrace
            }
            ('}', _, _) => {
                pos += 1;
                TokenKind::RBrace
            }
            ('[', _, _) => {
                pos += 1;
                TokenKind::LBracket
            }
            (']', _, _) => {
                pos += 1;
                TokenKind::RBracket
            }
            (';', _, _) => {
                pos += 1;
                TokenKind::Semi
            }
            (',', _, _) => {
                pos += 1;
                TokenKind::Comma
            }
            ('.', _, _) => {
                pos += 1;
                TokenKind::Dot
            }
            (':', _, _) => {
                pos += 1;
                TokenKind::Colon
            }
            ('?', _, _) => {
                pos += 1;
                TokenKind::Question
            }
            ('+', _, _) => {
                pos += 1;
                TokenKind::Plus
            }
            ('-', _, _) => {
                pos += 1;
                TokenKind::Minus
            }
            ('*', _, _) => {
                pos += 1;
                TokenKind::Star
            }
            ('/', _, _) => {
                pos += 1;
                TokenKind::Slash
            }
            ('%', _, _) => {
                pos += 1;
                TokenKind::Percent
            }
            ('=', _, _) => {
                pos += 1;
                TokenKind::Eq
            }
            ('<', _, _) => {
                pos += 1;
                TokenKind::Lt
            }
            ('>', _, _) => {
                pos += 1;
                TokenKind::Gt
            }
            ('!', _, _) => {
                pos += 1;
                TokenKind::Bang
            }
            ('&', _, _) => {
                pos += 1;
                TokenKind::BitAnd
            }
            ('|', _, _) => {
                pos += 1;
                TokenKind::BitOr
            }
            ('^', _, _) => {
                pos += 1;
                TokenKind::BitXor
            }
            ('~', _, _) => {
                pos += 1;
                TokenKind::BitNot
            }
            _ => {
                pos += 1;
                continue;
            }
        };
        tokens.push(Token { kind, line });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        line,
    });
    tokens
}
