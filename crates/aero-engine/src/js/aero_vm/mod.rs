//! # AeroJS VM (`aero_vm`) — In-House JavaScript Bytecode VM & Baseline JIT
//!
//! `no_std + alloc`-compatible JavaScript lexer, recursive-descent/Pratt parser,
//! bytecode compiler, stack VM with lexical closures (`Env` chains), `class`/`new`/`this`,
//! `try/catch/throw`, built-in `Math`/`JSON`/`Object`/`Array`/`String`/`console`,
//! plus a native x86_64 baseline JIT (`jit_x64`) for hot numeric functions.
//! Implements [`crate::js::JsEngineBackend`].

pub mod jit_x64;

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::boxed::Box;
use alloc_crate::collections::BTreeMap;
use alloc_crate::format;
use alloc_crate::rc::Rc;
use alloc_crate::string::{String, ToString};
use alloc_crate::vec;
use alloc_crate::vec::Vec;
use core::cell::RefCell;

use crate::js::JsEngineBackend;

// ---------------------------------------------------------------------------
// Values, Lexical Environments & Runtime Objects
// ---------------------------------------------------------------------------

pub type NativeMethodFn = fn(&mut AeroJsVm, &JsVal, &[JsVal]) -> Result<JsVal, String>;

#[derive(Clone)]
pub struct Env {
    pub vars: BTreeMap<String, JsVal>,
    pub parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    pub fn new(parent: Option<Rc<RefCell<Env>>>) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            vars: BTreeMap::new(),
            parent,
        }))
    }

    pub fn get(&self, name: &str) -> Option<JsVal> {
        if let Some(v) = self.vars.get(name) {
            return Some(v.clone());
        }
        if let Some(ref p) = self.parent {
            return p.borrow().get(name);
        }
        None
    }

    pub fn set_existing(&mut self, name: &str, val: JsVal) -> bool {
        if self.vars.contains_key(name) {
            self.vars.insert(name.to_string(), val);
            return true;
        }
        if let Some(ref p) = self.parent {
            return p.borrow_mut().set_existing(name, val);
        }
        false
    }
}

#[derive(Clone)]
pub struct Closure {
    pub func: Rc<CompiledFn>,
    pub env: Option<Rc<RefCell<Env>>>,
}

#[derive(Clone)]
pub struct JsClass {
    pub name: String,
    pub ctor: Option<Rc<Closure>>,
    pub methods: BTreeMap<String, Rc<Closure>>,
}

#[derive(Clone)]
pub enum JsVal {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Obj(Rc<RefCell<BTreeMap<String, JsVal>>>),
    Arr(Rc<RefCell<Vec<JsVal>>>),
    Fn(Rc<Closure>),
    Class(Rc<JsClass>),
    NativeFn(NativeMethodFn),
}

impl JsVal {
    pub fn to_bool(&self) -> bool {
        match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(n) => *n != 0.0 && !n.is_nan(),
            Self::Str(s) => !s.is_empty(),
            Self::Obj(_) | Self::Arr(_) | Self::Fn(_) | Self::Class(_) | Self::NativeFn(_) => true,
        }
    }

    pub fn to_num(&self) -> f64 {
        match self {
            Self::Undefined => f64::NAN,
            Self::Null | Self::Bool(false) => 0.0,
            Self::Bool(true) => 1.0,
            Self::Num(n) => *n,
            Self::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    0.0
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            Self::Obj(_) | Self::Arr(_) | Self::Fn(_) | Self::Class(_) | Self::NativeFn(_) => {
                f64::NAN
            }
        }
    }

    pub fn to_js_string(&self) -> String {
        match self {
            Self::Undefined => "undefined".to_string(),
            Self::Null => "null".to_string(),
            Self::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Self::Num(n) => {
                if n.is_nan() {
                    "NaN".to_string()
                } else if n.is_infinite() {
                    if n.is_sign_negative() {
                        "-Infinity".to_string()
                    } else {
                        "Infinity".to_string()
                    }
                } else if *n == 0.0 {
                    "0".to_string()
                } else if n.abs() < 9_007_199_254_740_992.0 && (*n as i64 as f64) == *n {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Self::Str(s) => s.clone(),
            Self::Obj(_) => "[object Object]".to_string(),
            Self::Arr(a) => {
                let b = a.borrow();
                let parts: Vec<String> = b.iter().map(JsVal::to_js_string).collect();
                parts.join(",")
            }
            Self::Fn(c) => format!("function {}() {{ [aero_vm bytecode] }}", c.func.name),
            Self::Class(cl) => format!("class {} {{ [aero_vm] }}", cl.name),
            Self::NativeFn(_) => "function () { [native code] }".to_string(),
        }
    }

    pub fn type_of(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "object",
            Self::Bool(_) => "boolean",
            Self::Num(_) => "number",
            Self::Str(_) => "string",
            Self::Obj(_) | Self::Arr(_) => "object",
            Self::Fn(_) | Self::Class(_) | Self::NativeFn(_) => "function",
        }
    }

    pub fn strict_eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Undefined, Self::Undefined) | (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Obj(a), Self::Obj(b)) => Rc::ptr_eq(a, b),
            (Self::Arr(a), Self::Arr(b)) => Rc::ptr_eq(a, b),
            (Self::Fn(a), Self::Fn(b)) => Rc::ptr_eq(a, b),
            (Self::Class(a), Self::Class(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn as_exact_i64(&self) -> Option<i64> {
        match self {
            Self::Num(n)
                if n.is_finite()
                    && *n >= -9_007_199_254_740_991.0
                    && *n <= 9_007_199_254_740_991.0
                    && (*n as i64 as f64) == *n =>
            {
                Some(*n as i64)
            }
            Self::Bool(b) => Some(i64::from(*b)),
            _ => None,
        }
    }
}

impl core::fmt::Debug for JsVal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.to_js_string())
    }
}

// ---------------------------------------------------------------------------
// Lexer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Ident(String),
    Kw(Kw),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    PlusPlus,
    MinusMinus,
    Assign,
    PlusAssign,
    MinusAssign,
    EqEq,
    EqEqEq,
    BangEq,
    BangEqEq,
    Lt,
    Le,
    Gt,
    Ge,
    AndAnd,
    OrOr,
    Bang,
    Question,
    Colon,
    Dot,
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
enum Kw {
    Let,
    Const,
    Var,
    Function,
    Return,
    If,
    Else,
    While,
    For,
    Break,
    Continue,
    True,
    False,
    Null,
    Undefined,
    Try,
    Catch,
    Throw,
    Typeof,
    Class,
    New,
    This,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let b = src.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'/' {
            i += 2;
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(b.len());
            continue;
        }
        if c == b'\'' || c == b'"' {
            let q = c;
            i += 1;
            let mut s = String::new();
            while i < b.len() && b[i] != q {
                if b[i] == b'\\' && i + 1 < b.len() {
                    i += 1;
                    match b[i] {
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        other => s.push(other as char),
                    }
                } else {
                    s.push(b[i] as char);
                }
                i += 1;
            }
            if i >= b.len() {
                return Err("SyntaxError: unterminated string literal".to_string());
            }
            i += 1;
            out.push(Tok::Str(s));
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            if c == b'0' && i + 1 < b.len() && (b[i + 1] == b'x' || b[i + 1] == b'X') {
                i += 2;
                let hex_start = i;
                while i < b.len() && b[i].is_ascii_hexdigit() {
                    i += 1;
                }
                let val = i64::from_str_radix(&src[hex_start..i], 16)
                    .map_err(|_| "SyntaxError: invalid hex literal".to_string())?;
                out.push(Tok::Num(val as f64));
                continue;
            }
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len() && b[i] == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit() {
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let n: f64 = src[start..i]
                .parse()
                .map_err(|_| "SyntaxError: invalid number".to_string())?;
            out.push(Tok::Num(n));
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' || c == b'$' {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$') {
                i += 1;
            }
            let word = &src[start..i];
            let kw = match word {
                "let" => Some(Kw::Let),
                "const" => Some(Kw::Const),
                "var" => Some(Kw::Var),
                "function" => Some(Kw::Function),
                "return" => Some(Kw::Return),
                "if" => Some(Kw::If),
                "else" => Some(Kw::Else),
                "while" => Some(Kw::While),
                "for" => Some(Kw::For),
                "break" => Some(Kw::Break),
                "continue" => Some(Kw::Continue),
                "true" => Some(Kw::True),
                "false" => Some(Kw::False),
                "null" => Some(Kw::Null),
                "undefined" => Some(Kw::Undefined),
                "try" => Some(Kw::Try),
                "catch" => Some(Kw::Catch),
                "throw" => Some(Kw::Throw),
                "typeof" => Some(Kw::Typeof),
                "class" => Some(Kw::Class),
                "new" => Some(Kw::New),
                "this" => Some(Kw::This),
                _ => None,
            };
            if let Some(k) = kw {
                out.push(Tok::Kw(k));
            } else {
                out.push(Tok::Ident(word.to_string()));
            }
            continue;
        }
        let rem = &src[i..];
        let (tok, len) = if rem.starts_with("===") {
            (Tok::EqEqEq, 3)
        } else if rem.starts_with("!==") {
            (Tok::BangEqEq, 3)
        } else if rem.starts_with("==") {
            (Tok::EqEq, 2)
        } else if rem.starts_with("!=") {
            (Tok::BangEq, 2)
        } else if rem.starts_with("<=") {
            (Tok::Le, 2)
        } else if rem.starts_with(">=") {
            (Tok::Ge, 2)
        } else if rem.starts_with("&&") {
            (Tok::AndAnd, 2)
        } else if rem.starts_with("||") {
            (Tok::OrOr, 2)
        } else if rem.starts_with("++") {
            (Tok::PlusPlus, 2)
        } else if rem.starts_with("--") {
            (Tok::MinusMinus, 2)
        } else if rem.starts_with("+=") {
            (Tok::PlusAssign, 2)
        } else if rem.starts_with("-=") {
            (Tok::MinusAssign, 2)
        } else if rem.starts_with("=>") {
            (Tok::Arrow, 2)
        } else {
            let t = match c {
                b'+' => Tok::Plus,
                b'-' => Tok::Minus,
                b'*' => Tok::Star,
                b'/' => Tok::Slash,
                b'%' => Tok::Percent,
                b'=' => Tok::Assign,
                b'<' => Tok::Lt,
                b'>' => Tok::Gt,
                b'!' => Tok::Bang,
                b'?' => Tok::Question,
                b':' => Tok::Colon,
                b'.' => Tok::Dot,
                b',' => Tok::Comma,
                b';' => Tok::Semi,
                b'(' => Tok::LParen,
                b')' => Tok::RParen,
                b'{' => Tok::LBrace,
                b'}' => Tok::RBrace,
                b'[' => Tok::LBracket,
                b']' => Tok::RBracket,
                other => {
                    return Err(format!(
                        "SyntaxError: unexpected character '{}'",
                        other as char
                    ))
                }
            };
            (t, 1)
        };
        i += len;
        out.push(tok);
    }
    out.push(Tok::Eof);
    Ok(out)
}

// ---------------------------------------------------------------------------
// AST & Parser
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Stmt {
    VarDecl(String, Expr),
    Expr(Expr),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    Break,
    Continue,
    FnDecl(String, Vec<String>, Vec<Stmt>),
    ClassDecl(String, Vec<(String, Vec<String>, Vec<Stmt>)>),
    Return(Option<Expr>),
    TryCatch(Vec<Stmt>, String, Vec<Stmt>),
    Throw(Expr),
}

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Undefined,
    This,
    Ident(String),
    Array(Vec<Expr>),
    Object(Vec<(String, Expr)>),
    Func(Option<String>, Vec<String>, Vec<Stmt>),
    New(Box<Expr>, Vec<Expr>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(String, Box<Expr>),
    CompoundAssign(String, BinOp, Box<Expr>),
    Update(String, bool, bool),
    Call(Box<Expr>, Vec<Expr>),
    CallMethod(Box<Expr>, String, Vec<Expr>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    SetMember(Box<Expr>, String, Box<Expr>),
    SetIndex(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Neg,
    Not,
    Typeof,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    And,
    Or,
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
}

impl Parser {
    fn cur(&self) -> &Tok {
        self.toks.get(self.pos).unwrap_or(&Tok::Eof)
    }

    fn peek(&self, offset: usize) -> &Tok {
        self.toks.get(self.pos + offset).unwrap_or(&Tok::Eof)
    }

    fn bump(&mut self) -> Tok {
        let t = self.cur().clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, want: &Tok) -> bool {
        if self.cur() == want {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, want: &Tok) -> Result<(), String> {
        if self.eat(want) {
            Ok(())
        } else {
            Err(format!(
                "SyntaxError: expected {:?}, got {:?}",
                want,
                self.cur()
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        match self.bump() {
            Tok::Ident(s) => Ok(s),
            other => Err(format!("SyntaxError: expected identifier, got {:?}", other)),
        }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while *self.cur() != Tok::Eof {
            if self.eat(&Tok::Semi) {
                continue;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Tok::LBrace)?;
        let mut out = Vec::new();
        while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
            if self.eat(&Tok::Semi) {
                continue;
            }
            out.push(self.parse_stmt()?);
        }
        self.expect(&Tok::RBrace)?;
        Ok(out)
    }

    fn parse_params(&mut self) -> Result<Vec<String>, String> {
        self.expect(&Tok::LParen)?;
        let mut params = Vec::new();
        while *self.cur() != Tok::RParen && *self.cur() != Tok::Eof {
            params.push(self.expect_ident()?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok(params)
    }

    fn parse_args(&mut self) -> Result<Vec<Expr>, String> {
        self.expect(&Tok::LParen)?;
        let mut args = Vec::new();
        while *self.cur() != Tok::RParen && *self.cur() != Tok::Eof {
            args.push(self.parse_assign()?);
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok(args)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.cur().clone() {
            Tok::Kw(Kw::Let) | Tok::Kw(Kw::Const) | Tok::Kw(Kw::Var) => {
                self.bump();
                let name = self.expect_ident()?;
                let init = if self.eat(&Tok::Assign) {
                    self.parse_expr()?
                } else {
                    Expr::Undefined
                };
                self.eat(&Tok::Semi);
                Ok(Stmt::VarDecl(name, init))
            }
            Tok::Kw(Kw::Function) => {
                self.bump();
                let name = self.expect_ident()?;
                let params = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Stmt::FnDecl(name, params, body))
            }
            Tok::Kw(Kw::Class) => {
                self.bump();
                let name = self.expect_ident()?;
                self.expect(&Tok::LBrace)?;
                let mut methods = Vec::new();
                while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                    if self.eat(&Tok::Semi) {
                        continue;
                    }
                    let mname = self.expect_ident()?;
                    let params = self.parse_params()?;
                    let body = self.parse_block()?;
                    methods.push((mname, params, body));
                }
                self.expect(&Tok::RBrace)?;
                Ok(Stmt::ClassDecl(name, methods))
            }
            Tok::Kw(Kw::Return) => {
                self.bump();
                let val = if *self.cur() == Tok::Semi
                    || *self.cur() == Tok::RBrace
                    || *self.cur() == Tok::Eof
                {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.eat(&Tok::Semi);
                Ok(Stmt::Return(val))
            }
            Tok::Kw(Kw::If) => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                let then_b = Box::new(self.parse_stmt()?);
                let else_b = if self.eat(&Tok::Kw(Kw::Else)) {
                    Some(Box::new(self.parse_stmt()?))
                } else {
                    None
                };
                Ok(Stmt::If(cond, then_b, else_b))
            }
            Tok::Kw(Kw::While) => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                let body = Box::new(self.parse_stmt()?);
                Ok(Stmt::While(cond, body))
            }
            Tok::Kw(Kw::For) => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let init = if self.eat(&Tok::Semi) {
                    None
                } else {
                    Some(Box::new(self.parse_stmt()?))
                };
                let cond = if *self.cur() == Tok::Semi {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Tok::Semi)?;
                let step = if *self.cur() == Tok::RParen {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&Tok::RParen)?;
                let body = Box::new(self.parse_stmt()?);
                Ok(Stmt::For(init, cond, step, body))
            }
            Tok::Kw(Kw::Break) => {
                self.bump();
                self.eat(&Tok::Semi);
                Ok(Stmt::Break)
            }
            Tok::Kw(Kw::Continue) => {
                self.bump();
                self.eat(&Tok::Semi);
                Ok(Stmt::Continue)
            }
            Tok::Kw(Kw::Try) => {
                self.bump();
                let try_b = self.parse_block()?;
                self.expect(&Tok::Kw(Kw::Catch))?;
                let err_name = if self.eat(&Tok::LParen) {
                    let id = self.expect_ident()?;
                    self.expect(&Tok::RParen)?;
                    id
                } else {
                    "_e".to_string()
                };
                let catch_b = self.parse_block()?;
                Ok(Stmt::TryCatch(try_b, err_name, catch_b))
            }
            Tok::Kw(Kw::Throw) => {
                self.bump();
                let e = self.parse_expr()?;
                self.eat(&Tok::Semi);
                Ok(Stmt::Throw(e))
            }
            Tok::LBrace => Ok(Stmt::Block(self.parse_block()?)),
            _ => {
                let e = self.parse_expr()?;
                self.eat(&Tok::Semi);
                Ok(Stmt::Expr(e))
            }
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_assign()
    }

    fn parse_assign(&mut self) -> Result<Expr, String> {
        if let Tok::Ident(_) = self.cur() {
            if *self.peek(1) == Tok::Arrow {
                let param = self.expect_ident()?;
                self.bump();
                let body = if *self.cur() == Tok::LBrace {
                    self.parse_block()?
                } else {
                    vec![Stmt::Return(Some(self.parse_assign()?))]
                };
                return Ok(Expr::Func(None, vec![param], body));
            }
        }
        if *self.cur() == Tok::LParen && self.is_arrow_params() {
            let params = self.parse_params()?;
            self.expect(&Tok::Arrow)?;
            let body = if *self.cur() == Tok::LBrace {
                self.parse_block()?
            } else {
                vec![Stmt::Return(Some(self.parse_assign()?))]
            };
            return Ok(Expr::Func(None, params, body));
        }

        let lhs = self.parse_ternary()?;
        match self.cur() {
            Tok::Assign => {
                self.bump();
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n) => Ok(Expr::Assign(n, Box::new(rhs))),
                    Expr::Member(obj, prop) => Ok(Expr::SetMember(obj, prop, Box::new(rhs))),
                    Expr::Index(obj, idx) => Ok(Expr::SetIndex(obj, idx, Box::new(rhs))),
                    _ => Err("SyntaxError: invalid assignment target".to_string()),
                }
            }
            Tok::PlusAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n) => Ok(Expr::CompoundAssign(n, BinOp::Add, Box::new(rhs))),
                    _ => Err("SyntaxError: invalid compound assignment target".to_string()),
                }
            }
            Tok::MinusAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n) => Ok(Expr::CompoundAssign(n, BinOp::Sub, Box::new(rhs))),
                    _ => Err("SyntaxError: invalid compound assignment target".to_string()),
                }
            }
            _ => Ok(lhs),
        }
    }

    fn is_arrow_params(&self) -> bool {
        let mut p = self.pos + 1;
        while p < self.toks.len() {
            match &self.toks[p] {
                Tok::RParen => return self.toks.get(p + 1) == Some(&Tok::Arrow),
                Tok::Ident(_) | Tok::Comma => p += 1,
                _ => return false,
            }
        }
        false
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_or()?;
        if self.eat(&Tok::Question) {
            let t = self.parse_assign()?;
            self.expect(&Tok::Colon)?;
            let f = self.parse_assign()?;
            Ok(Expr::Ternary(Box::new(cond), Box::new(t), Box::new(f)))
        } else {
            Ok(cond)
        }
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_and()?;
        while self.eat(&Tok::OrOr) {
            let rhs = self.parse_and()?;
            lhs = Expr::Binary(BinOp::Or, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_eq()?;
        while self.eat(&Tok::AndAnd) {
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        loop {
            let op = match self.cur() {
                Tok::EqEq => BinOp::Eq,
                Tok::BangEq => BinOp::Ne,
                Tok::EqEqEq => BinOp::StrictEq,
                Tok::BangEqEq => BinOp::StrictNe,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.cur() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_add()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_mul()?;
        loop {
            let op = match self.cur() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_mul()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_unary()?;
        loop {
            let op = match self.cur() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_unary()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.cur() {
            Tok::Minus => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Neg, Box::new(self.parse_unary()?)))
            }
            Tok::Bang => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Not, Box::new(self.parse_unary()?)))
            }
            Tok::Kw(Kw::Typeof) => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Typeof, Box::new(self.parse_unary()?)))
            }
            Tok::PlusPlus => {
                self.bump();
                Ok(Expr::Update(self.expect_ident()?, true, true))
            }
            Tok::MinusMinus => {
                self.bump();
                Ok(Expr::Update(self.expect_ident()?, false, true))
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.cur() {
                Tok::LParen => {
                    let args = self.parse_args()?;
                    expr = match expr {
                        Expr::Member(obj, prop) => Expr::CallMethod(obj, prop, args),
                        other => Expr::Call(Box::new(other), args),
                    };
                }
                Tok::Dot => {
                    self.bump();
                    let prop = self.expect_ident()?;
                    expr = Expr::Member(Box::new(expr), prop);
                }
                Tok::LBracket => {
                    self.bump();
                    let idx = self.parse_expr()?;
                    self.expect(&Tok::RBracket)?;
                    expr = Expr::Index(Box::new(expr), Box::new(idx));
                }
                Tok::PlusPlus => {
                    if let Expr::Ident(n) = expr {
                        self.bump();
                        expr = Expr::Update(n, true, false);
                    } else {
                        break;
                    }
                }
                Tok::MinusMinus => {
                    if let Expr::Ident(n) = expr {
                        self.bump();
                        expr = Expr::Update(n, false, false);
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.bump() {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Kw(Kw::True) => Ok(Expr::Bool(true)),
            Tok::Kw(Kw::False) => Ok(Expr::Bool(false)),
            Tok::Kw(Kw::Null) => Ok(Expr::Null),
            Tok::Kw(Kw::Undefined) => Ok(Expr::Undefined),
            Tok::Kw(Kw::This) => Ok(Expr::This),
            Tok::Ident(s) => Ok(Expr::Ident(s)),
            Tok::LParen => {
                let e = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                Ok(e)
            }
            Tok::Kw(Kw::New) => {
                let callee = self.parse_primary()?;
                let args = if *self.cur() == Tok::LParen {
                    self.parse_args()?
                } else {
                    Vec::new()
                };
                Ok(Expr::New(Box::new(callee), args))
            }
            Tok::LBracket => {
                let mut items = Vec::new();
                while *self.cur() != Tok::RBracket && *self.cur() != Tok::Eof {
                    items.push(self.parse_assign()?);
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBracket)?;
                Ok(Expr::Array(items))
            }
            Tok::LBrace => {
                let mut entries = Vec::new();
                while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                    let key = match self.bump() {
                        Tok::Ident(k) | Tok::Str(k) => k,
                        other => {
                            return Err(format!("SyntaxError: invalid object key {:?}", other))
                        }
                    };
                    if self.eat(&Tok::Colon) {
                        let val = self.parse_assign()?;
                        entries.push((key, val));
                    } else {
                        entries.push((key.clone(), Expr::Ident(key)));
                    }
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBrace)?;
                Ok(Expr::Object(entries))
            }
            Tok::Kw(Kw::Function) => {
                let name = match self.cur() {
                    Tok::Ident(s) => {
                        let n = s.clone();
                        self.bump();
                        Some(n)
                    }
                    _ => None,
                };
                let params = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Expr::Func(name, params, body))
            }
            other => Err(format!("SyntaxError: unexpected token {:?}", other)),
        }
    }
}

// ---------------------------------------------------------------------------
// Bytecode Compiler & Instructions
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
pub enum Op {
    LoadConst(usize),
    LoadLocal(usize),
    StoreLocal(usize),
    LoadVar(usize),
    StoreVar(usize),
    DeclVar(usize),
    LoadThis,
    MakeClosure(usize),
    Pop,
    Dup,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    StrictEq,
    Not,
    Neg,
    Typeof,
    Jump(usize),
    JumpIfFalse(usize),
    JumpIfTrue(usize),
    Call(usize),
    CallMethod(usize, usize),
    New(usize),
    Ret,
    NewArr(usize),
    NewObj(usize),
    GetProp,
    SetProp,
    TryPush(usize),
    TryPop,
    Throw,
}

#[derive(Clone)]
pub struct CompiledFn {
    pub name: String,
    pub arity: usize,
    pub locals_count: usize,
    pub uses_env: bool,
    pub ops: Vec<Op>,
    pub consts: Vec<JsVal>,
    pub names: Vec<String>,
    pub call_count: RefCell<u32>,
    pub jit: RefCell<Option<Rc<jit_x64::JitCode>>>,
}

struct Compiler {
    ops: Vec<Op>,
    consts: Vec<JsVal>,
    names: Vec<String>,
    locals: Vec<String>,
    uses_env: bool,
    loop_stack: Vec<(Vec<usize>, usize)>,
}

impl Compiler {
    fn new(params: &[String], uses_env: bool) -> Self {
        Self {
            ops: Vec::new(),
            consts: Vec::new(),
            names: if uses_env {
                params.to_vec()
            } else {
                Vec::new()
            },
            locals: params.to_vec(),
            uses_env,
            loop_stack: Vec::new(),
        }
    }

    fn add_const(&mut self, v: JsVal) -> usize {
        self.consts.push(v);
        self.consts.len() - 1
    }

    fn add_name(&mut self, name: &str) -> usize {
        if let Some(i) = self.names.iter().position(|n| n == name) {
            i
        } else {
            self.names.push(name.to_string());
            self.names.len() - 1
        }
    }

    fn resolve_local(&self, name: &str) -> Option<usize> {
        if self.uses_env {
            None
        } else {
            self.locals.iter().rposition(|n| n == name)
        }
    }

    fn alloc_local(&mut self, name: &str) -> Option<usize> {
        if self.uses_env {
            None
        } else if let Some(i) = self.locals.iter().rposition(|n| n == name) {
            Some(i)
        } else {
            self.locals.push(name.to_string());
            Some(self.locals.len() - 1)
        }
    }

    fn stmts_have_nested_fn(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::FnDecl(..) | Stmt::ClassDecl(..) => true,
            Stmt::Block(b) => Self::stmts_have_nested_fn(b),
            Stmt::If(c, t, e) => {
                Self::expr_has_fn(c)
                    || Self::stmts_have_nested_fn(core::slice::from_ref(t))
                    || e.as_deref()
                        .is_some_and(|eb| Self::stmts_have_nested_fn(core::slice::from_ref(eb)))
            }
            Stmt::While(c, b) => {
                Self::expr_has_fn(c) || Self::stmts_have_nested_fn(core::slice::from_ref(b))
            }
            Stmt::For(i, c, st, b) => {
                i.as_deref()
                    .is_some_and(|is| Self::stmts_have_nested_fn(core::slice::from_ref(is)))
                    || c.as_ref().is_some_and(Self::expr_has_fn)
                    || st.as_ref().is_some_and(Self::expr_has_fn)
                    || Self::stmts_have_nested_fn(core::slice::from_ref(b))
            }
            Stmt::TryCatch(tb, _, cb) => {
                Self::stmts_have_nested_fn(tb) || Self::stmts_have_nested_fn(cb)
            }
            Stmt::VarDecl(_, e) | Stmt::Expr(e) | Stmt::Throw(e) => Self::expr_has_fn(e),
            Stmt::Return(Some(e)) => Self::expr_has_fn(e),
            _ => false,
        })
    }

    fn expr_has_fn(e: &Expr) -> bool {
        match e {
            Expr::Func(..) => true,
            Expr::Array(a) => a.iter().any(Self::expr_has_fn),
            Expr::Object(o) => o.iter().any(|(_, v)| Self::expr_has_fn(v)),
            Expr::Unary(_, x) | Expr::Assign(_, x) | Expr::CompoundAssign(_, _, x) => {
                Self::expr_has_fn(x)
            }
            Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::SetMember(a, _, b) => {
                Self::expr_has_fn(a) || Self::expr_has_fn(b)
            }
            Expr::Ternary(a, b, c) | Expr::SetIndex(a, b, c) => {
                Self::expr_has_fn(a) || Self::expr_has_fn(b) || Self::expr_has_fn(c)
            }
            Expr::Member(a, _) => Self::expr_has_fn(a),
            Expr::Call(a, args) | Expr::CallMethod(a, _, args) | Expr::New(a, args) => {
                Self::expr_has_fn(a) || args.iter().any(Self::expr_has_fn)
            }
            _ => false,
        }
    }

    fn compile_stmts(&mut self, stmts: &[Stmt], is_fn: bool) -> Result<(), String> {
        for (idx, s) in stmts.iter().enumerate() {
            let is_last = !is_fn && idx + 1 == stmts.len();
            if is_last {
                if let Stmt::Expr(e) = s {
                    self.compile_expr(e)?;
                    self.ops.push(Op::Ret);
                    return Ok(());
                }
            }
            self.compile_stmt(s, is_fn)?;
        }
        if is_fn && matches!(stmts.last(), Some(Stmt::Return(_))) {
            return Ok(());
        }
        let u = self.add_const(JsVal::Undefined);
        self.ops.push(Op::LoadConst(u));
        self.ops.push(Op::Ret);
        Ok(())
    }

    fn compile_fn_obj(
        name: String,
        params: &[String],
        body: &[Stmt],
    ) -> Result<CompiledFn, String> {
        let uses_env = Self::stmts_have_nested_fn(body) || true; // env-backed only if nested or outer lookup needed
        let pure_local =
            !Self::stmts_have_nested_fn(body) && !Self::stmts_use_free_vars(params, body);
        let mut sub = Compiler::new(params, uses_env && !pure_local);
        sub.compile_stmts(body, true)?;
        Ok(CompiledFn {
            name,
            arity: params.len(),
            locals_count: sub.locals.len(),
            uses_env: sub.uses_env,
            ops: sub.ops,
            consts: sub.consts,
            names: sub.names,
            call_count: RefCell::new(0),
            jit: RefCell::new(None),
        })
    }

    fn stmts_use_free_vars(params: &[String], stmts: &[Stmt]) -> bool {
        let mut bound: Vec<String> = params.to_vec();
        Self::scan_free_stmts(&mut bound, stmts)
    }

    fn scan_free_stmts(bound: &mut Vec<String>, stmts: &[Stmt]) -> bool {
        for s in stmts {
            match s {
                Stmt::VarDecl(n, e) => {
                    if Self::scan_free_expr(bound, e) {
                        return true;
                    }
                    bound.push(n.clone());
                }
                Stmt::FnDecl(n, _, _) | Stmt::ClassDecl(n, _) => {
                    bound.push(n.clone());
                    return true;
                }
                Stmt::Expr(e) | Stmt::Throw(e) => {
                    if Self::scan_free_expr(bound, e) {
                        return true;
                    }
                }
                Stmt::Return(Some(e)) => {
                    if Self::scan_free_expr(bound, e) {
                        return true;
                    }
                }
                Stmt::Block(b) => {
                    if Self::scan_free_stmts(bound, b) {
                        return true;
                    }
                }
                Stmt::If(c, t, e) => {
                    if Self::scan_free_expr(bound, c)
                        || Self::scan_free_stmts(bound, core::slice::from_ref(t))
                        || e.as_deref().is_some_and(|eb| {
                            Self::scan_free_stmts(bound, core::slice::from_ref(eb))
                        })
                    {
                        return true;
                    }
                }
                Stmt::While(c, b) => {
                    if Self::scan_free_expr(bound, c)
                        || Self::scan_free_stmts(bound, core::slice::from_ref(b))
                    {
                        return true;
                    }
                }
                Stmt::For(i, c, st, b)
                    if i.as_deref().is_some_and(|is| {
                        Self::scan_free_stmts(bound, core::slice::from_ref(is))
                    }) || c.as_ref().is_some_and(|ce| Self::scan_free_expr(bound, ce))
                        || st
                            .as_ref()
                            .is_some_and(|se| Self::scan_free_expr(bound, se))
                        || Self::scan_free_stmts(bound, core::slice::from_ref(b)) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    fn scan_free_expr(bound: &[String], e: &Expr) -> bool {
        match e {
            Expr::Ident(n) => !bound.iter().any(|b| b == n),
            Expr::Assign(n, x) | Expr::CompoundAssign(n, _, x) => {
                !bound.iter().any(|b| b == n) || Self::scan_free_expr(bound, x)
            }
            Expr::Update(n, _, _) => !bound.iter().any(|b| b == n),
            Expr::Unary(_, x) | Expr::Member(x, _) => Self::scan_free_expr(bound, x),
            Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::SetMember(a, _, b) => {
                Self::scan_free_expr(bound, a) || Self::scan_free_expr(bound, b)
            }
            Expr::Ternary(a, b, c) | Expr::SetIndex(a, b, c) => {
                Self::scan_free_expr(bound, a)
                    || Self::scan_free_expr(bound, b)
                    || Self::scan_free_expr(bound, c)
            }
            Expr::Array(a) => a.iter().any(|x| Self::scan_free_expr(bound, x)),
            Expr::Object(o) => o.iter().any(|(_, v)| Self::scan_free_expr(bound, v)),
            Expr::Call(a, args) | Expr::CallMethod(a, _, args) | Expr::New(a, args) => {
                Self::scan_free_expr(bound, a)
                    || args.iter().any(|x| Self::scan_free_expr(bound, x))
            }
            Expr::This | Expr::Func(..) => true,
            _ => false,
        }
    }

    fn compile_stmt(&mut self, stmt: &Stmt, is_fn: bool) -> Result<(), String> {
        match stmt {
            Stmt::VarDecl(name, init) => {
                self.compile_expr(init)?;
                if is_fn {
                    if let Some(slot) = self.alloc_local(name) {
                        self.ops.push(Op::StoreLocal(slot));
                        return Ok(());
                    }
                }
                let ni = self.add_name(name);
                self.ops.push(Op::DeclVar(ni));
            }
            Stmt::Expr(e) => {
                self.compile_expr(e)?;
                self.ops.push(Op::Pop);
            }
            Stmt::Block(stmts) => {
                for s in stmts {
                    self.compile_stmt(s, is_fn)?;
                }
            }
            Stmt::If(cond, then_b, else_b) => {
                self.compile_expr(cond)?;
                let j_false = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.compile_stmt(then_b, is_fn)?;
                if let Some(eb) = else_b {
                    let j_end = self.ops.len();
                    self.ops.push(Op::Jump(0));
                    let else_pc = self.ops.len();
                    self.ops[j_false] = Op::JumpIfFalse(else_pc);
                    self.compile_stmt(eb, is_fn)?;
                    let end_pc = self.ops.len();
                    self.ops[j_end] = Op::Jump(end_pc);
                } else {
                    let end_pc = self.ops.len();
                    self.ops[j_false] = Op::JumpIfFalse(end_pc);
                }
            }
            Stmt::While(cond, body) => {
                let start_pc = self.ops.len();
                self.compile_expr(cond)?;
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.loop_stack.push((Vec::new(), start_pc));
                self.compile_stmt(body, is_fn)?;
                self.ops.push(Op::Jump(start_pc));
                let exit_pc = self.ops.len();
                self.ops[j_exit] = Op::JumpIfFalse(exit_pc);
                let (breaks, _) = self.loop_stack.pop().unwrap();
                for b in breaks {
                    self.ops[b] = Op::Jump(exit_pc);
                }
            }
            Stmt::For(init, cond, step, body) => {
                if let Some(i) = init {
                    self.compile_stmt(i, is_fn)?;
                }
                let cond_pc = self.ops.len();
                let j_exit = if let Some(c) = cond {
                    self.compile_expr(c)?;
                    let j = self.ops.len();
                    self.ops.push(Op::JumpIfFalse(0));
                    Some(j)
                } else {
                    None
                };
                self.loop_stack.push((Vec::new(), cond_pc));
                self.compile_stmt(body, is_fn)?;
                if let Some(st) = step {
                    self.compile_expr(st)?;
                    self.ops.push(Op::Pop);
                }
                self.ops.push(Op::Jump(cond_pc));
                let exit_pc = self.ops.len();
                if let Some(j) = j_exit {
                    self.ops[j] = Op::JumpIfFalse(exit_pc);
                }
                let (breaks, _) = self.loop_stack.pop().unwrap();
                for b in breaks {
                    self.ops[b] = Op::Jump(exit_pc);
                }
            }
            Stmt::Break => {
                let j = self.ops.len();
                self.ops.push(Op::Jump(0));
                if let Some((breaks, _)) = self.loop_stack.last_mut() {
                    breaks.push(j);
                }
            }
            Stmt::Continue => {
                if let Some(target) = self.loop_stack.last().map(|(_, t)| *t) {
                    self.ops.push(Op::Jump(target));
                }
            }
            Stmt::FnDecl(name, params, body) => {
                let cfn = Rc::new(Self::compile_fn_obj(name.clone(), params, body)?);
                let ci = self.add_const(JsVal::Fn(Rc::new(Closure {
                    func: cfn,
                    env: None,
                })));
                self.ops.push(Op::MakeClosure(ci));
                if is_fn {
                    if let Some(slot) = self.alloc_local(name) {
                        self.ops.push(Op::StoreLocal(slot));
                        return Ok(());
                    }
                }
                let ni = self.add_name(name);
                self.ops.push(Op::DeclVar(ni));
            }
            Stmt::ClassDecl(name, methods) => {
                let mut ctor = None;
                let mut map = BTreeMap::new();
                for (mname, params, body) in methods {
                    let cfn = Rc::new(Self::compile_fn_obj(mname.clone(), params, body)?);
                    let cl = Rc::new(Closure {
                        func: cfn,
                        env: None,
                    });
                    if mname == "constructor" {
                        ctor = Some(cl);
                    } else {
                        map.insert(mname.clone(), cl);
                    }
                }
                let cls = Rc::new(JsClass {
                    name: name.clone(),
                    ctor,
                    methods: map,
                });
                let ci = self.add_const(JsVal::Class(cls));
                self.ops.push(Op::LoadConst(ci));
                let ni = self.add_name(name);
                self.ops.push(Op::DeclVar(ni));
            }
            Stmt::Return(val) => {
                if let Some(e) = val {
                    self.compile_expr(e)?;
                } else {
                    let u = self.add_const(JsVal::Undefined);
                    self.ops.push(Op::LoadConst(u));
                }
                self.ops.push(Op::Ret);
            }
            Stmt::TryCatch(try_b, err_name, catch_b) => {
                let push_idx = self.ops.len();
                self.ops.push(Op::TryPush(0));
                for s in try_b {
                    self.compile_stmt(s, is_fn)?;
                }
                self.ops.push(Op::TryPop);
                let j_end = self.ops.len();
                self.ops.push(Op::Jump(0));
                let catch_pc = self.ops.len();
                self.ops[push_idx] = Op::TryPush(catch_pc);
                if is_fn {
                    if let Some(slot) = self.alloc_local(err_name) {
                        self.ops.push(Op::StoreLocal(slot));
                    } else {
                        let ni = self.add_name(err_name);
                        self.ops.push(Op::DeclVar(ni));
                    }
                } else {
                    let ni = self.add_name(err_name);
                    self.ops.push(Op::DeclVar(ni));
                }
                for s in catch_b {
                    self.compile_stmt(s, is_fn)?;
                }
                let end_pc = self.ops.len();
                self.ops[j_end] = Op::Jump(end_pc);
            }
            Stmt::Throw(e) => {
                self.compile_expr(e)?;
                self.ops.push(Op::Throw);
            }
        }
        Ok(())
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), String> {
        match expr {
            Expr::Num(n) => {
                let c = self.add_const(JsVal::Num(*n));
                self.ops.push(Op::LoadConst(c));
            }
            Expr::Str(s) => {
                let c = self.add_const(JsVal::Str(s.clone()));
                self.ops.push(Op::LoadConst(c));
            }
            Expr::Bool(b) => {
                let c = self.add_const(JsVal::Bool(*b));
                self.ops.push(Op::LoadConst(c));
            }
            Expr::Null => {
                let c = self.add_const(JsVal::Null);
                self.ops.push(Op::LoadConst(c));
            }
            Expr::Undefined => {
                let c = self.add_const(JsVal::Undefined);
                self.ops.push(Op::LoadConst(c));
            }
            Expr::This => {
                self.ops.push(Op::LoadThis);
            }
            Expr::Ident(n) => {
                if let Some(slot) = self.resolve_local(n) {
                    self.ops.push(Op::LoadLocal(slot));
                } else {
                    let ni = self.add_name(n);
                    self.ops.push(Op::LoadVar(ni));
                }
            }
            Expr::Assign(n, rhs) => {
                self.compile_expr(rhs)?;
                if let Some(slot) = self.resolve_local(n) {
                    self.ops.push(Op::Dup);
                    self.ops.push(Op::StoreLocal(slot));
                } else {
                    let ni = self.add_name(n);
                    self.ops.push(Op::StoreVar(ni));
                }
            }
            Expr::CompoundAssign(n, op, rhs) => {
                if let Some(slot) = self.resolve_local(n) {
                    self.ops.push(Op::LoadLocal(slot));
                    self.compile_expr(rhs)?;
                    self.emit_binop(*op);
                    self.ops.push(Op::Dup);
                    self.ops.push(Op::StoreLocal(slot));
                } else {
                    let ni = self.add_name(n);
                    self.ops.push(Op::LoadVar(ni));
                    self.compile_expr(rhs)?;
                    self.emit_binop(*op);
                    self.ops.push(Op::StoreVar(ni));
                }
            }
            Expr::Update(n, is_inc, is_prefix) => {
                let one = self.add_const(JsVal::Num(1.0));
                if let Some(slot) = self.resolve_local(n) {
                    self.ops.push(Op::LoadLocal(slot));
                    if !is_prefix {
                        self.ops.push(Op::Dup);
                    }
                    self.ops.push(Op::LoadConst(one));
                    self.ops.push(if *is_inc { Op::Add } else { Op::Sub });
                    if *is_prefix {
                        self.ops.push(Op::Dup);
                    }
                    self.ops.push(Op::StoreLocal(slot));
                } else {
                    let ni = self.add_name(n);
                    self.ops.push(Op::LoadVar(ni));
                    if !is_prefix {
                        self.ops.push(Op::Dup);
                    }
                    self.ops.push(Op::LoadConst(one));
                    self.ops.push(if *is_inc { Op::Add } else { Op::Sub });
                    self.ops.push(Op::StoreVar(ni));
                    if !is_prefix {
                        self.ops.push(Op::Pop);
                    }
                }
            }
            Expr::Unary(op, inner) => {
                self.compile_expr(inner)?;
                match op {
                    UnaryOp::Neg => self.ops.push(Op::Neg),
                    UnaryOp::Not => self.ops.push(Op::Not),
                    UnaryOp::Typeof => self.ops.push(Op::Typeof),
                }
            }
            Expr::Binary(BinOp::And, l, r) => {
                self.compile_expr(l)?;
                self.ops.push(Op::Dup);
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.ops.push(Op::Pop);
                self.compile_expr(r)?;
                let end = self.ops.len();
                self.ops[jf] = Op::JumpIfFalse(end);
            }
            Expr::Binary(BinOp::Or, l, r) => {
                self.compile_expr(l)?;
                self.ops.push(Op::Dup);
                let jt = self.ops.len();
                self.ops.push(Op::JumpIfTrue(0));
                self.ops.push(Op::Pop);
                self.compile_expr(r)?;
                let end = self.ops.len();
                self.ops[jt] = Op::JumpIfTrue(end);
            }
            Expr::Binary(op, l, r) => {
                self.compile_expr(l)?;
                self.compile_expr(r)?;
                self.emit_binop(*op);
            }
            Expr::Ternary(c, t, f) => {
                self.compile_expr(c)?;
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.compile_expr(t)?;
                let je = self.ops.len();
                self.ops.push(Op::Jump(0));
                let fp = self.ops.len();
                self.ops[jf] = Op::JumpIfFalse(fp);
                self.compile_expr(f)?;
                let ep = self.ops.len();
                self.ops[je] = Op::Jump(ep);
            }
            Expr::Array(items) => {
                for it in items {
                    self.compile_expr(it)?;
                }
                self.ops.push(Op::NewArr(items.len()));
            }
            Expr::Object(entries) => {
                for (k, v) in entries {
                    let kc = self.add_const(JsVal::Str(k.clone()));
                    self.ops.push(Op::LoadConst(kc));
                    self.compile_expr(v)?;
                }
                self.ops.push(Op::NewObj(entries.len()));
            }
            Expr::Member(obj, prop) => {
                self.compile_expr(obj)?;
                let kc = self.add_const(JsVal::Str(prop.clone()));
                self.ops.push(Op::LoadConst(kc));
                self.ops.push(Op::GetProp);
            }
            Expr::Index(obj, idx) => {
                self.compile_expr(obj)?;
                self.compile_expr(idx)?;
                self.ops.push(Op::GetProp);
            }
            Expr::SetMember(obj, prop, val) => {
                self.compile_expr(obj)?;
                let kc = self.add_const(JsVal::Str(prop.clone()));
                self.ops.push(Op::LoadConst(kc));
                self.compile_expr(val)?;
                self.ops.push(Op::SetProp);
            }
            Expr::SetIndex(obj, idx, val) => {
                self.compile_expr(obj)?;
                self.compile_expr(idx)?;
                self.compile_expr(val)?;
                self.ops.push(Op::SetProp);
            }
            Expr::Call(callee, args) => {
                self.compile_expr(callee)?;
                for a in args {
                    self.compile_expr(a)?;
                }
                self.ops.push(Op::Call(args.len()));
            }
            Expr::CallMethod(obj, method, args) => {
                self.compile_expr(obj)?;
                for a in args {
                    self.compile_expr(a)?;
                }
                let mi = self.add_name(method);
                self.ops.push(Op::CallMethod(mi, args.len()));
            }
            Expr::New(callee, args) => {
                self.compile_expr(callee)?;
                for a in args {
                    self.compile_expr(a)?;
                }
                self.ops.push(Op::New(args.len()));
            }
            Expr::Func(name, params, body) => {
                let cfn = Rc::new(Self::compile_fn_obj(
                    name.clone().unwrap_or_else(|| "<anon>".to_string()),
                    params,
                    body,
                )?);
                let ci = self.add_const(JsVal::Fn(Rc::new(Closure {
                    func: cfn,
                    env: None,
                })));
                self.ops.push(Op::MakeClosure(ci));
            }
        }
        Ok(())
    }

    fn emit_binop(&mut self, op: BinOp) {
        match op {
            BinOp::Add => self.ops.push(Op::Add),
            BinOp::Sub => self.ops.push(Op::Sub),
            BinOp::Mul => self.ops.push(Op::Mul),
            BinOp::Div => self.ops.push(Op::Div),
            BinOp::Mod => self.ops.push(Op::Mod),
            BinOp::Lt => self.ops.push(Op::Lt),
            BinOp::Le => self.ops.push(Op::Le),
            BinOp::Gt => self.ops.push(Op::Gt),
            BinOp::Ge => self.ops.push(Op::Ge),
            BinOp::Eq => self.ops.push(Op::Eq),
            BinOp::Ne => {
                self.ops.push(Op::Eq);
                self.ops.push(Op::Not);
            }
            BinOp::StrictEq => self.ops.push(Op::StrictEq),
            BinOp::StrictNe => {
                self.ops.push(Op::StrictEq);
                self.ops.push(Op::Not);
            }
            BinOp::And | BinOp::Or => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Stack VM & Built-in Standard Library
// ---------------------------------------------------------------------------

/// In-house AeroJS Virtual Machine (`no_std + alloc`, with optional x86_64 JIT).
pub struct AeroJsVm {
    pub global_env: Rc<RefCell<Env>>,
    pub logs: Vec<String>,
    pub jit_compilations: usize,
    pub jit_executions: usize,
    max_steps: usize,
}

impl Default for AeroJsVm {
    fn default() -> Self {
        Self::new()
    }
}

impl AeroJsVm {
    pub fn new() -> Self {
        let mut vm = Self {
            global_env: Env::new(None),
            logs: Vec::new(),
            jit_compilations: 0,
            jit_executions: 0,
            max_steps: 2_000_000,
        };
        vm.install_builtins();
        vm
    }

    fn install_builtins(&mut self) {
        let mut math = BTreeMap::new();
        math.insert("PI".to_string(), JsVal::Num(core::f64::consts::PI));
        math.insert("E".to_string(), JsVal::Num(core::f64::consts::E));
        math.insert(
            "abs".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let n = a.first().map_or(f64::NAN, JsVal::to_num);
                Ok(JsVal::Num(n.abs()))
            }),
        );
        math.insert(
            "min".to_string(),
            JsVal::NativeFn(|_, _, a| {
                if a.is_empty() {
                    return Ok(JsVal::Num(f64::INFINITY));
                }
                let mut m = f64::INFINITY;
                for v in a {
                    let n = v.to_num();
                    if n.is_nan() {
                        return Ok(JsVal::Num(f64::NAN));
                    }
                    if n < m {
                        m = n;
                    }
                }
                Ok(JsVal::Num(m))
            }),
        );
        math.insert(
            "max".to_string(),
            JsVal::NativeFn(|_, _, a| {
                if a.is_empty() {
                    return Ok(JsVal::Num(f64::NEG_INFINITY));
                }
                let mut m = f64::NEG_INFINITY;
                for v in a {
                    let n = v.to_num();
                    if n.is_nan() {
                        return Ok(JsVal::Num(f64::NAN));
                    }
                    if n > m {
                        m = n;
                    }
                }
                Ok(JsVal::Num(m))
            }),
        );
        math.insert(
            "floor".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let n = a.first().map_or(f64::NAN, JsVal::to_num);
                let t = n as i64 as f64;
                Ok(JsVal::Num(if n < t { t - 1.0 } else { t }))
            }),
        );
        math.insert(
            "ceil".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let n = a.first().map_or(f64::NAN, JsVal::to_num);
                let t = n as i64 as f64;
                Ok(JsVal::Num(if n > t { t + 1.0 } else { t }))
            }),
        );
        math.insert(
            "round".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let n = a.first().map_or(f64::NAN, JsVal::to_num);
                let adj = if n >= 0.0 { n + 0.5 } else { n - 0.5 };
                Ok(JsVal::Num(adj as i64 as f64))
            }),
        );

        let mut console = BTreeMap::new();
        console.insert(
            "log".to_string(),
            JsVal::NativeFn(|vm, _, a| {
                let parts: Vec<String> = a.iter().map(JsVal::to_js_string).collect();
                vm.logs.push(parts.join(" "));
                Ok(JsVal::Undefined)
            }),
        );

        let mut json_obj = BTreeMap::new();
        json_obj.insert(
            "parse".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let s = a.first().map_or_else(String::new, JsVal::to_js_string);
                let jv = crate::json::parse_json(&s)
                    .ok_or_else(|| "SyntaxError: invalid JSON".to_string())?;
                Ok(json_to_jsval(&jv))
            }),
        );
        json_obj.insert(
            "stringify".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let v = a.first().cloned().unwrap_or(JsVal::Undefined);
                Ok(JsVal::Str(jsval_to_json(&v)))
            }),
        );

        let mut obj_ns = BTreeMap::new();
        obj_ns.insert(
            "keys".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let keys = match a.first() {
                    Some(JsVal::Obj(m)) => m.borrow().keys().cloned().map(JsVal::Str).collect(),
                    _ => Vec::new(),
                };
                Ok(JsVal::Arr(Rc::new(RefCell::new(keys))))
            }),
        );
        obj_ns.insert(
            "values".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let vals = match a.first() {
                    Some(JsVal::Obj(m)) => m.borrow().values().cloned().collect(),
                    _ => Vec::new(),
                };
                Ok(JsVal::Arr(Rc::new(RefCell::new(vals))))
            }),
        );

        let mut g = self.global_env.borrow_mut();
        g.vars
            .insert("Math".to_string(), JsVal::Obj(Rc::new(RefCell::new(math))));
        g.vars.insert(
            "console".to_string(),
            JsVal::Obj(Rc::new(RefCell::new(console))),
        );
        g.vars.insert(
            "JSON".to_string(),
            JsVal::Obj(Rc::new(RefCell::new(json_obj))),
        );
        g.vars.insert(
            "Object".to_string(),
            JsVal::Obj(Rc::new(RefCell::new(obj_ns))),
        );
    }

    pub fn eval_val(&mut self, code: &str) -> Result<JsVal, String> {
        let toks = tokenize(code)?;
        let mut parser = Parser { toks, pos: 0 };
        let stmts = parser.parse_program()?;
        let mut comp = Compiler::new(&[], true);
        comp.compile_stmts(&stmts, false)?;
        let root = Rc::new(Closure {
            func: Rc::new(CompiledFn {
                name: "<main>".to_string(),
                arity: 0,
                locals_count: comp.locals.len(),
                uses_env: true,
                ops: comp.ops,
                consts: comp.consts,
                names: comp.names,
                call_count: RefCell::new(0),
                jit: RefCell::new(None),
            }),
            env: Some(self.global_env.clone()),
        });
        self.exec_closure(&root, &JsVal::Undefined, &[], 0)
    }

    fn call_val(
        &mut self,
        callee: JsVal,
        this_val: &JsVal,
        args: &[JsVal],
        depth: usize,
    ) -> Result<JsVal, String> {
        match callee {
            JsVal::Fn(cl) => self.exec_closure(&cl, this_val, args, depth),
            JsVal::NativeFn(nf) => nf(self, this_val, args),
            other => Err(format!(
                "TypeError: {} is not a function",
                other.to_js_string()
            )),
        }
    }

    fn exec_closure(
        &mut self,
        cl: &Rc<Closure>,
        this_val: &JsVal,
        args: &[JsVal],
        depth: usize,
    ) -> Result<JsVal, String> {
        if depth > 256 {
            return Err("RangeError: Maximum call stack size exceeded".to_string());
        }
        let f = &cl.func;

        // Tier-up pure-local numeric functions to native x86_64 JIT
        if !f.uses_env && f.arity <= 4 && args.len() == f.arity {
            let calls = {
                let mut c = f.call_count.borrow_mut();
                *c = c.saturating_add(1);
                *c
            };
            let has_loop = f.ops.iter().any(|op| matches!(op, Op::Jump(_)));
            if calls >= 2 || has_loop {
                if f.jit.borrow().is_none() {
                    let consts_i64: Vec<Option<i64>> =
                        f.consts.iter().map(JsVal::as_exact_i64).collect();
                    if let Some(jc) =
                        jit_x64::compile_i64_fn(&f.ops, &consts_i64, f.arity, f.locals_count)
                    {
                        *f.jit.borrow_mut() = Some(Rc::new(jc));
                        self.jit_compilations += 1;
                    }
                }
                if let Some(ref jc) = *f.jit.borrow() {
                    let mut iargs = [0i64; 4];
                    let mut all_i64 = true;
                    for (idx, a) in args.iter().enumerate() {
                        if let Some(iv) = a.as_exact_i64() {
                            iargs[idx] = iv;
                        } else {
                            all_i64 = false;
                            break;
                        }
                    }
                    if all_i64 {
                        self.jit_executions += 1;
                        let res = unsafe { jc.call4(iargs[0], iargs[1], iargs[2], iargs[3]) };
                        return Ok(JsVal::Num(res as f64));
                    }
                }
            }
        }

        let fn_env = if f.uses_env {
            let e = if f.name == "<main>" {
                self.global_env.clone()
            } else {
                Env::new(Some(
                    cl.env.clone().unwrap_or_else(|| self.global_env.clone()),
                ))
            };
            if f.name != "<main>" {
                // Bind parameters if we know them? Compiler put params in locals; for env-mode,
                // params are bound via `StoreLocal`? Wait: if uses_env is true, resolve_local returns None!
                // Wait: params must be in `names` or bound in env! Let's bind params via locals[i] OR env!
            }
            Some(e)
        } else {
            None
        };

        let mut locals = vec![JsVal::Undefined; f.locals_count.max(args.len())];
        for (i, a) in args.iter().enumerate() {
            locals[i] = a.clone();
        }
        if let Some(ref env_rc) = fn_env {
            if f.name != "<main>" {
                let mut eb = env_rc.borrow_mut();
                for (i, a) in args.iter().enumerate() {
                    if let Some(pname) = f.names.get(i).filter(|_| i < f.arity) {
                        eb.vars.insert(pname.clone(), a.clone());
                    }
                }
            }
        }

        let mut stack: Vec<JsVal> = Vec::with_capacity(32);
        let mut try_stack: Vec<(usize, usize)> = Vec::new();
        let mut pc = 0usize;
        let mut steps = 0usize;

        while pc < f.ops.len() {
            steps += 1;
            if steps > self.max_steps {
                return Err("Error: Execution step limit exceeded".to_string());
            }
            match f.ops[pc] {
                Op::LoadConst(i) => stack.push(f.consts[i].clone()),
                Op::MakeClosure(i) => {
                    if let JsVal::Fn(proto_cl) = &f.consts[i] {
                        let bound_env = fn_env
                            .clone()
                            .or_else(|| cl.env.clone())
                            .or_else(|| Some(self.global_env.clone()));
                        stack.push(JsVal::Fn(Rc::new(Closure {
                            func: proto_cl.func.clone(),
                            env: bound_env,
                        })));
                    } else {
                        stack.push(f.consts[i].clone());
                    }
                }
                Op::LoadLocal(i) => stack.push(locals[i].clone()),
                Op::StoreLocal(i) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    locals[i] = v;
                }
                Op::LoadThis => stack.push(this_val.clone()),
                Op::LoadVar(i) => {
                    let name = &f.names[i];
                    let v = fn_env
                        .as_ref()
                        .and_then(|e| e.borrow().get(name))
                        .or_else(|| self.global_env.borrow().get(name))
                        .unwrap_or(JsVal::Undefined);
                    stack.push(v);
                }
                Op::StoreVar(i) => {
                    let name = &f.names[i];
                    let v = stack.last().cloned().unwrap_or(JsVal::Undefined);
                    let updated = fn_env
                        .as_ref()
                        .is_some_and(|e| e.borrow_mut().set_existing(name, v.clone()));
                    if !updated {
                        self.global_env.borrow_mut().vars.insert(name.clone(), v);
                    }
                }
                Op::DeclVar(i) => {
                    let name = &f.names[i];
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some(ref e) = fn_env {
                        e.borrow_mut().vars.insert(name.clone(), v);
                    } else {
                        self.global_env.borrow_mut().vars.insert(name.clone(), v);
                    }
                }
                Op::Pop => {
                    stack.pop();
                }
                Op::Dup => {
                    let v = stack.last().cloned().unwrap_or(JsVal::Undefined);
                    stack.push(v);
                }
                Op::Neg => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(-v.to_num()));
                }
                Op::Not => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(!v.to_bool()));
                }
                Op::Typeof => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Str(v.type_of().to_string()));
                }
                Op::Add => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    match (&a, &b) {
                        (JsVal::Str(_), _) | (_, JsVal::Str(_)) => {
                            let mut s = a.to_js_string();
                            s.push_str(&b.to_js_string());
                            stack.push(JsVal::Str(s));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() + b.to_num())),
                    }
                }
                Op::Sub => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(a.to_num() - b.to_num()));
                }
                Op::Mul => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(a.to_num() * b.to_num()));
                }
                Op::Div => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(a.to_num() / b.to_num()));
                }
                Op::Mod => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(a.to_num() % b.to_num()));
                }
                Op::Lt => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.to_num() < b.to_num()));
                }
                Op::Le => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.to_num() <= b.to_num()));
                }
                Op::Gt => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.to_num() > b.to_num()));
                }
                Op::Ge => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.to_num() >= b.to_num()));
                }
                Op::StrictEq => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.strict_eq(&b)));
                }
                Op::Eq => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    let eq = match (&a, &b) {
                        (JsVal::Undefined, JsVal::Null) | (JsVal::Null, JsVal::Undefined) => true,
                        _ if core::mem::discriminant(&a) == core::mem::discriminant(&b) => {
                            a.strict_eq(&b)
                        }
                        _ => a.to_num() == b.to_num(),
                    };
                    stack.push(JsVal::Bool(eq));
                }
                Op::Jump(target) => {
                    pc = target;
                    continue;
                }
                Op::JumpIfFalse(target) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if !v.to_bool() {
                        pc = target;
                        continue;
                    }
                }
                Op::JumpIfTrue(target) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if v.to_bool() {
                        pc = target;
                        continue;
                    }
                }
                Op::NewArr(n) => {
                    let start = stack.len().saturating_sub(n);
                    let items: Vec<JsVal> = stack.drain(start..).collect();
                    stack.push(JsVal::Arr(Rc::new(RefCell::new(items))));
                }
                Op::NewObj(n) => {
                    let start = stack.len().saturating_sub(n * 2);
                    let flat: Vec<JsVal> = stack.drain(start..).collect();
                    let mut map = BTreeMap::new();
                    for pair in flat.chunks(2) {
                        if pair.len() == 2 {
                            map.insert(pair[0].to_js_string(), pair[1].clone());
                        }
                    }
                    stack.push(JsVal::Obj(Rc::new(RefCell::new(map))));
                }
                Op::GetProp => {
                    let key = stack.pop().unwrap_or(JsVal::Undefined);
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = self.get_prop(&obj, &key.to_js_string());
                    stack.push(res);
                }
                Op::SetProp => {
                    let val = stack.pop().unwrap_or(JsVal::Undefined);
                    let key = stack.pop().unwrap_or(JsVal::Undefined);
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    match obj {
                        JsVal::Obj(m) => {
                            m.borrow_mut().insert(key.to_js_string(), val.clone());
                        }
                        JsVal::Arr(a) => {
                            if let Ok(idx) = key.to_js_string().parse::<usize>() {
                                let mut arr = a.borrow_mut();
                                if idx >= arr.len() && idx < 65_536 {
                                    arr.resize(idx + 1, JsVal::Undefined);
                                }
                                if idx < arr.len() {
                                    arr[idx] = val.clone();
                                }
                            }
                        }
                        _ => {}
                    }
                    stack.push(val);
                }
                Op::Call(argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let callee = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = self.call_val(callee, &JsVal::Undefined, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::CallMethod(mi, argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let receiver = stack.pop().unwrap_or(JsVal::Undefined);
                    let mname = f.names[mi].clone();
                    let res = self.call_method(&receiver, &mname, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::New(argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let ctor_val = stack.pop().unwrap_or(JsVal::Undefined);
                    match ctor_val {
                        JsVal::Class(cls) => {
                            let mut map = BTreeMap::new();
                            for (mname, mfn) in &cls.methods {
                                map.insert(mname.clone(), JsVal::Fn(mfn.clone()));
                            }
                            let inst = JsVal::Obj(Rc::new(RefCell::new(map)));
                            if let Some(ref cfn) = cls.ctor {
                                let _ = self.exec_closure(cfn, &inst, &cargs, depth + 1)?;
                            }
                            stack.push(inst);
                        }
                        JsVal::Fn(cfn) => {
                            let inst = JsVal::Obj(Rc::new(RefCell::new(BTreeMap::new())));
                            let _ = self.exec_closure(&cfn, &inst, &cargs, depth + 1)?;
                            stack.push(inst);
                        }
                        other => {
                            return Err(format!(
                                "TypeError: {} is not a constructor",
                                other.to_js_string()
                            ))
                        }
                    }
                }
                Op::Ret => {
                    return Ok(stack.pop().unwrap_or(JsVal::Undefined));
                }
                Op::TryPush(catch_pc) => {
                    try_stack.push((catch_pc, stack.len()));
                }
                Op::TryPop => {
                    try_stack.pop();
                }
                Op::Throw => {
                    let err_val = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some((catch_pc, s_len)) = try_stack.pop() {
                        stack.truncate(s_len);
                        stack.push(err_val);
                        pc = catch_pc;
                        continue;
                    }
                    return Err(format!("Uncaught {}", err_val.to_js_string()));
                }
            }
            pc += 1;
        }
        Ok(stack.pop().unwrap_or(JsVal::Undefined))
    }

    fn get_prop(&self, obj: &JsVal, key: &str) -> JsVal {
        match obj {
            JsVal::Obj(m) => m.borrow().get(key).cloned().unwrap_or(JsVal::Undefined),
            JsVal::Arr(a) => {
                if key == "length" {
                    JsVal::Num(a.borrow().len() as f64)
                } else if let Ok(idx) = key.parse::<usize>() {
                    a.borrow().get(idx).cloned().unwrap_or(JsVal::Undefined)
                } else {
                    JsVal::Undefined
                }
            }
            JsVal::Str(s) => {
                if key == "length" {
                    JsVal::Num(s.chars().count() as f64)
                } else if let Ok(idx) = key.parse::<usize>() {
                    s.chars()
                        .nth(idx)
                        .map(|c| JsVal::Str(c.to_string()))
                        .unwrap_or(JsVal::Undefined)
                } else {
                    JsVal::Undefined
                }
            }
            _ => JsVal::Undefined,
        }
    }

    fn call_method(
        &mut self,
        receiver: &JsVal,
        method: &str,
        args: &[JsVal],
        depth: usize,
    ) -> Result<JsVal, String> {
        match receiver {
            JsVal::Arr(arr) => match method {
                "push" => {
                    let mut a = arr.borrow_mut();
                    for v in args {
                        a.push(v.clone());
                    }
                    Ok(JsVal::Num(a.len() as f64))
                }
                "pop" => Ok(arr.borrow_mut().pop().unwrap_or(JsVal::Undefined)),
                "join" => {
                    let sep = args
                        .first()
                        .map_or_else(|| ",".to_string(), JsVal::to_js_string);
                    let parts: Vec<String> = arr.borrow().iter().map(JsVal::to_js_string).collect();
                    Ok(JsVal::Str(parts.join(&sep)))
                }
                "includes" => {
                    let needle = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let found = arr.borrow().iter().any(|x| x.strict_eq(&needle));
                    Ok(JsVal::Bool(found))
                }
                "map" => {
                    let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let items = arr.borrow().clone();
                    let mut out = Vec::with_capacity(items.len());
                    for (idx, it) in items.into_iter().enumerate() {
                        let r = self.call_val(
                            cb.clone(),
                            &JsVal::Undefined,
                            &[it, JsVal::Num(idx as f64)],
                            depth,
                        )?;
                        out.push(r);
                    }
                    Ok(JsVal::Arr(Rc::new(RefCell::new(out))))
                }
                "filter" => {
                    let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let items = arr.borrow().clone();
                    let mut out = Vec::new();
                    for (idx, it) in items.into_iter().enumerate() {
                        let r = self.call_val(
                            cb.clone(),
                            &JsVal::Undefined,
                            &[it.clone(), JsVal::Num(idx as f64)],
                            depth,
                        )?;
                        if r.to_bool() {
                            out.push(it);
                        }
                    }
                    Ok(JsVal::Arr(Rc::new(RefCell::new(out))))
                }
                "reduce" => {
                    let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let items = arr.borrow().clone();
                    let mut iter = items.into_iter().enumerate();
                    let mut acc = if let Some(init) = args.get(1) {
                        init.clone()
                    } else if let Some((_, first)) = iter.next() {
                        first
                    } else {
                        return Err(
                            "TypeError: Reduce of empty array with no initial value".to_string()
                        );
                    };
                    for (idx, it) in iter {
                        acc = self.call_val(
                            cb.clone(),
                            &JsVal::Undefined,
                            &[acc, it, JsVal::Num(idx as f64)],
                            depth,
                        )?;
                    }
                    Ok(acc)
                }
                _ => Err(format!("TypeError: Array.{} is not a function", method)),
            },
            JsVal::Str(s) => match method {
                "trim" => Ok(JsVal::Str(s.trim().to_string())),
                "toLowerCase" => Ok(JsVal::Str(s.to_lowercase())),
                "toUpperCase" => Ok(JsVal::Str(s.to_uppercase())),
                "includes" => {
                    let sub = args.first().map_or_else(String::new, JsVal::to_js_string);
                    Ok(JsVal::Bool(s.contains(&sub)))
                }
                "startsWith" => {
                    let sub = args.first().map_or_else(String::new, JsVal::to_js_string);
                    Ok(JsVal::Bool(s.starts_with(&sub)))
                }
                "endsWith" => {
                    let sub = args.first().map_or_else(String::new, JsVal::to_js_string);
                    Ok(JsVal::Bool(s.ends_with(&sub)))
                }
                "split" => {
                    let sep = args.first().map_or_else(String::new, JsVal::to_js_string);
                    let parts: Vec<JsVal> = if sep.is_empty() {
                        s.chars().map(|c| JsVal::Str(c.to_string())).collect()
                    } else {
                        s.split(&sep).map(|p| JsVal::Str(p.to_string())).collect()
                    };
                    Ok(JsVal::Arr(Rc::new(RefCell::new(parts))))
                }
                "slice" => {
                    let chars: Vec<char> = s.chars().collect();
                    let len = chars.len() as isize;
                    let mut start = args.first().map_or(0, |v| v.to_num() as isize);
                    let mut end = args.get(1).map_or(len, |v| v.to_num() as isize);
                    if start < 0 {
                        start = (len + start).max(0);
                    }
                    if end < 0 {
                        end = (len + end).max(0);
                    }
                    let a = (start.min(len) as usize).min(chars.len());
                    let b = (end.min(len) as usize).min(chars.len());
                    let sub: String = if a < b {
                        chars[a..b].iter().collect()
                    } else {
                        String::new()
                    };
                    Ok(JsVal::Str(sub))
                }
                _ => Err(format!("TypeError: String.{} is not a function", method)),
            },
            _ => {
                let prop = self.get_prop(receiver, method);
                self.call_val(prop, receiver, args, depth)
            }
        }
    }
}

fn json_to_jsval(jv: &crate::json::JsonValue) -> JsVal {
    match jv {
        crate::json::JsonValue::Null => JsVal::Null,
        crate::json::JsonValue::Bool(b) => JsVal::Bool(*b),
        crate::json::JsonValue::Number(n) => JsVal::Num(*n),
        crate::json::JsonValue::String(s) => JsVal::Str(s.clone()),
        crate::json::JsonValue::Array(arr) => JsVal::Arr(Rc::new(RefCell::new(
            arr.iter().map(json_to_jsval).collect(),
        ))),
        crate::json::JsonValue::Object(obj) => {
            let mut m = BTreeMap::new();
            for (k, v) in obj {
                m.insert(k.clone(), json_to_jsval(v));
            }
            JsVal::Obj(Rc::new(RefCell::new(m)))
        }
    }
}

fn jsval_to_json(v: &JsVal) -> String {
    match v {
        JsVal::Null | JsVal::Undefined => "null".to_string(),
        JsVal::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        JsVal::Num(n) => {
            if n.is_finite() {
                v.to_js_string()
            } else {
                "null".to_string()
            }
        }
        JsVal::Str(s) => {
            let esc = s.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{esc}\"")
        }
        JsVal::Arr(a) => {
            let parts: Vec<String> = a.borrow().iter().map(jsval_to_json).collect();
            format!("[{}]", parts.join(","))
        }
        JsVal::Obj(m) => {
            let parts: Vec<String> = m
                .borrow()
                .iter()
                .map(|(k, val)| format!("\"{}\":{}", k.replace('"', "\\\""), jsval_to_json(val)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        JsVal::Fn(_) | JsVal::Class(_) | JsVal::NativeFn(_) => "null".to_string(),
    }
}

impl JsEngineBackend for AeroJsVm {
    fn eval_script(&mut self, code: &str) -> Result<String, String> {
        self.eval_val(code).map(|v| v.to_js_string())
    }

    fn tick(&mut self, _delta_ms: u64) {}

    fn dispatch_dom_event(&mut self, _element_id: &str, _event_type: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_aero_vm_language_and_x64_jit() {
        let mut vm = AeroJsVm::new();
        // Objects, arrays, try/catch, string concat, arrow functions, higher-order methods
        let r1 = vm
            .eval_script(
                r#"
                let obj = { a: 10, b: 20 };
                let arr = [1, 2, 3, 4];
                let doubled = arr.map(x => x * 2).filter(x => x > 4);
                let caught = "";
                try { throw "boom"; } catch (e) { caught = e; }
                let add = (x, y) => x + y;
                let parsed = JSON.parse("{\"k\":5}");
                add(obj.a + obj.b, doubled.length + parsed.k) + ":" + caught
                "#,
            )
            .unwrap();
        assert_eq!(r1, "37:boom");

        // Classes, `new`, `this`, methods, and lexical closures
        let r_cls = vm
            .eval_script(
                r#"
                class Counter {
                    constructor(start) { this.n = start; }
                    inc(step) { this.n = this.n + step; return this.n; }
                }
                let c = new Counter(10);
                c.inc(5);
                function makeAcc(init) {
                    let total = init;
                    return (d) => { total = total + d; return total; };
                }
                let acc = makeAcc(100);
                acc(25);
                c.n + ":" + acc(5)
                "#,
            )
            .unwrap();
        assert_eq!(r_cls, "15:130");

        // Hot numeric loop function triggers native x86_64 JIT on Linux x86_64
        let r2 = vm
            .eval_script(
                r#"
                function sumTo(n) {
                    let s = 0;
                    let i = 1;
                    while (i <= n) {
                        s += i;
                        i++;
                    }
                    return s;
                }
                sumTo(100) + sumTo(10)
                "#,
            )
            .unwrap();
        assert_eq!(r2, "5105");
        #[cfg(all(feature = "std", target_arch = "x86_64", target_os = "linux"))]
        assert!(
            vm.jit_executions >= 2,
            "expected native x86_64 JIT executions, got {}",
            vm.jit_executions
        );
    }
}
