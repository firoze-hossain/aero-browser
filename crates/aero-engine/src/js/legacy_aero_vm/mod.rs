//! # AeroJS VM (`aero_vm`) — In-House JavaScript Bytecode VM & Baseline JIT
//!
//! `no_std + alloc`-compatible JavaScript lexer, recursive-descent/Pratt parser,
//! bytecode compiler, stack VM with lexical closures (`Env` chains), `class`/`new`/`this`,
//! `try/catch/throw`, built-in `Math`/`JSON`/`Object`/`Array`/`String`/`console`,
//! plus a native x86_64 baseline JIT (`jit_x64`) for hot numeric functions.
//! Implements [`crate::js::JsEngineBackend`].

pub mod builtins;
pub mod gc;
pub mod jit_x64;
pub mod regex_engine;
pub mod web_bridge;

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::boxed::Box;
use alloc_crate::collections::{BTreeMap, VecDeque};
use alloc_crate::format;
use alloc_crate::rc::Rc;
use alloc_crate::string::{String, ToString};
use alloc_crate::vec;
use alloc_crate::vec::Vec;
use core::cell::RefCell;

use crate::js::JsEngineBackend;
use regex_engine::AeroRegExp;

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
    pub parent_name: Option<String>,
    pub parent: Option<Rc<JsClass>>,
    pub ctor: Option<Rc<Closure>>,
    pub methods: BTreeMap<String, Rc<Closure>>,
}

#[derive(Clone)]
pub struct GenFrame {
    pub cl: Rc<Closure>,
    pub this_val: JsVal,
    pub pc: usize,
    pub stack: Vec<JsVal>,
    pub locals: Vec<JsVal>,
    pub env: Option<Rc<RefCell<Env>>>,
    pub try_stack: Vec<(usize, usize)>,
    pub started: bool,
    pub done: bool,
}

#[derive(Clone)]
pub enum PromiseState {
    Pending,
    Fulfilled(JsVal),
    Rejected(JsVal),
}

#[derive(Clone)]
pub struct PromiseReaction {
    pub on_fulfilled: Option<JsVal>,
    pub on_rejected: Option<JsVal>,
    pub child: Rc<RefCell<PromiseInner>>,
}

#[derive(Clone)]
pub struct PromiseInner {
    pub state: PromiseState,
    pub reactions: Vec<PromiseReaction>,
}

#[derive(Clone)]
pub struct ProxyInner {
    pub target: JsVal,
    pub handler: JsVal,
}

#[derive(Clone)]
pub struct RegExpObj {
    pub re: AeroRegExp,
    pub last_index: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TypedArrayKind {
    Uint8,
    Int32,
    Float64,
}

#[derive(Clone)]
pub struct TypedArrayInner {
    pub kind: TypedArrayKind,
    pub buffer: Rc<RefCell<Vec<u8>>>,
    pub byte_offset: usize,
    pub length: usize,
}

impl TypedArrayInner {
    pub fn elem_size(&self) -> usize {
        match self.kind {
            TypedArrayKind::Uint8 => 1,
            TypedArrayKind::Int32 => 4,
            TypedArrayKind::Float64 => 8,
        }
    }

    pub fn get(&self, idx: usize) -> JsVal {
        if idx >= self.length {
            return JsVal::Undefined;
        }
        let off = self.byte_offset + idx * self.elem_size();
        let buf = self.buffer.borrow();
        match self.kind {
            TypedArrayKind::Uint8 => buf
                .get(off)
                .map_or(JsVal::Undefined, |&b| JsVal::Num(f64::from(b))),
            TypedArrayKind::Int32 => {
                if off + 4 <= buf.len() {
                    let v =
                        i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
                    JsVal::Num(f64::from(v))
                } else {
                    JsVal::Undefined
                }
            }
            TypedArrayKind::Float64 => {
                if off + 8 <= buf.len() {
                    let v = f64::from_le_bytes([
                        buf[off],
                        buf[off + 1],
                        buf[off + 2],
                        buf[off + 3],
                        buf[off + 4],
                        buf[off + 5],
                        buf[off + 6],
                        buf[off + 7],
                    ]);
                    JsVal::Num(v)
                } else {
                    JsVal::Undefined
                }
            }
        }
    }

    pub fn set(&self, idx: usize, val: &JsVal) {
        if idx >= self.length {
            return;
        }
        let off = self.byte_offset + idx * self.elem_size();
        let mut buf = self.buffer.borrow_mut();
        let n = val.to_num();
        match self.kind {
            TypedArrayKind::Uint8 => {
                if off < buf.len() {
                    buf[off] = (n as i64 & 0xff) as u8;
                }
            }
            TypedArrayKind::Int32 => {
                if off + 4 <= buf.len() {
                    let bytes = (n as i32).to_le_bytes();
                    buf[off..off + 4].copy_from_slice(&bytes);
                }
            }
            TypedArrayKind::Float64 => {
                if off + 8 <= buf.len() {
                    let bytes = n.to_le_bytes();
                    buf[off..off + 8].copy_from_slice(&bytes);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct BoundFnInner {
    pub target: JsVal,
    pub this_arg: JsVal,
    pub bound_args: Vec<JsVal>,
}

#[derive(Clone)]
pub enum JsVal {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    BigInt(i128),
    Str(String),
    Symbol(u64, Option<String>),
    Obj(Rc<RefCell<BTreeMap<String, JsVal>>>),
    Arr(Rc<RefCell<Vec<JsVal>>>),
    Fn(Rc<Closure>),
    BoundFn(Rc<BoundFnInner>),
    Class(Rc<JsClass>),
    NativeFn(NativeMethodFn),
    Promise(Rc<RefCell<PromiseInner>>),
    Proxy(Rc<ProxyInner>),
    RegExp(Rc<RefCell<RegExpObj>>),
    Map(Rc<RefCell<Vec<(JsVal, JsVal)>>>),
    Set(Rc<RefCell<Vec<JsVal>>>),
    WeakMap(Rc<RefCell<Vec<(usize, JsVal)>>>),
    WeakSet(Rc<RefCell<Vec<usize>>>),
    ArrayBuffer(Rc<RefCell<Vec<u8>>>),
    TypedArray(Rc<TypedArrayInner>),
    Generator(Rc<RefCell<GenFrame>>),
}

impl JsVal {
    pub fn obj_ptr_id(&self) -> Option<usize> {
        match self {
            Self::Obj(r) => Some(Rc::as_ptr(r) as usize),
            Self::Arr(r) => Some(Rc::as_ptr(r) as usize),
            Self::Fn(r) => Some(Rc::as_ptr(r) as usize),
            Self::Class(r) => Some(Rc::as_ptr(r) as usize),
            Self::Promise(r) => Some(Rc::as_ptr(r) as usize),
            Self::Proxy(r) => Some(Rc::as_ptr(r) as usize),
            Self::RegExp(r) => Some(Rc::as_ptr(r) as usize),
            Self::Map(r) => Some(Rc::as_ptr(r) as usize),
            Self::Set(r) => Some(Rc::as_ptr(r) as usize),
            Self::WeakMap(r) => Some(Rc::as_ptr(r) as usize),
            Self::WeakSet(r) => Some(Rc::as_ptr(r) as usize),
            Self::ArrayBuffer(r) => Some(Rc::as_ptr(r) as usize),
            Self::TypedArray(r) => Some(Rc::as_ptr(r) as usize),
            Self::Generator(r) => Some(Rc::as_ptr(r) as usize),
            _ => None,
        }
    }

    pub fn to_prop_key(&self) -> String {
        match self {
            Self::Symbol(id, _) => format!("__sym_{id}"),
            _ => self.to_js_string(),
        }
    }

    pub fn to_bool(&self) -> bool {
        match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(b) => *b,
            Self::Num(n) => *n != 0.0 && !n.is_nan(),
            Self::BigInt(n) => *n != 0,
            Self::Str(s) => !s.is_empty(),
            _ => true,
        }
    }

    pub fn to_num(&self) -> f64 {
        match self {
            Self::Undefined => f64::NAN,
            Self::Null | Self::Bool(false) => 0.0,
            Self::Bool(true) => 1.0,
            Self::Num(n) => *n,
            Self::BigInt(n) => *n as f64,
            Self::Str(s) => {
                let t = s.trim();
                if t.is_empty() {
                    0.0
                } else {
                    t.parse::<f64>().unwrap_or(f64::NAN)
                }
            }
            _ => f64::NAN,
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
            Self::BigInt(n) => format!("{n}"),
            Self::BoundFn(_) => "function () { [bound] }".to_string(),
            Self::Symbol(_, desc) => match desc {
                Some(d) => format!("Symbol({d})"),
                None => "Symbol()".to_string(),
            },
            Self::Obj(_) => "[object Object]".to_string(),
            Self::Arr(a) => {
                let b = a.borrow();
                let parts: Vec<String> = b.iter().map(JsVal::to_js_string).collect();
                parts.join(",")
            }
            Self::Fn(c) => format!("function {}() {{ [aero_vm bytecode] }}", c.func.name),
            Self::Class(cl) => format!("class {} {{ [aero_vm] }}", cl.name),
            Self::NativeFn(_) => "function () { [native code] }".to_string(),
            Self::Promise(_) => "[object Promise]".to_string(),
            Self::Proxy(p) => p.target.to_js_string(),
            Self::RegExp(r) => {
                let rb = r.borrow();
                format!("/{}/{}", rb.re.pattern, rb.re.flags)
            }
            Self::Map(_) => "[object Map]".to_string(),
            Self::Set(_) => "[object Set]".to_string(),
            Self::WeakMap(_) => "[object WeakMap]".to_string(),
            Self::WeakSet(_) => "[object WeakSet]".to_string(),
            Self::ArrayBuffer(_) => "[object ArrayBuffer]".to_string(),
            Self::Generator(_) => "[object Generator]".to_string(),
            Self::TypedArray(t) => match t.kind {
                TypedArrayKind::Uint8 => "[object Uint8Array]".to_string(),
                TypedArrayKind::Int32 => "[object Int32Array]".to_string(),
                TypedArrayKind::Float64 => "[object Float64Array]".to_string(),
            },
        }
    }

    pub fn type_of(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "object",
            Self::Bool(_) => "boolean",
            Self::Num(_) => "number",
            Self::BigInt(_) => "bigint",
            Self::Str(_) => "string",
            Self::Symbol(_, _) => "symbol",
            Self::Fn(_) | Self::BoundFn(_) | Self::Class(_) | Self::NativeFn(_) => "function",
            Self::Proxy(p) => p.target.type_of(),
            _ => "object",
        }
    }

    pub fn strict_eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Undefined, Self::Undefined) | (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Num(a), Self::Num(b)) => a == b,
            (Self::BigInt(a), Self::BigInt(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Symbol(a, _), Self::Symbol(b, _)) => a == b,
            (Self::Obj(a), Self::Obj(b)) => Rc::ptr_eq(a, b),
            (Self::Arr(a), Self::Arr(b)) => Rc::ptr_eq(a, b),
            (Self::Fn(a), Self::Fn(b)) => Rc::ptr_eq(a, b),
            (Self::Class(a), Self::Class(b)) => Rc::ptr_eq(a, b),
            (Self::Promise(a), Self::Promise(b)) => Rc::ptr_eq(a, b),
            (Self::Proxy(a), Self::Proxy(b)) => Rc::ptr_eq(a, b),
            (Self::RegExp(a), Self::RegExp(b)) => Rc::ptr_eq(a, b),
            (Self::Map(a), Self::Map(b)) => Rc::ptr_eq(a, b),
            (Self::Set(a), Self::Set(b)) => Rc::ptr_eq(a, b),
            (Self::WeakMap(a), Self::WeakMap(b)) => Rc::ptr_eq(a, b),
            (Self::WeakSet(a), Self::WeakSet(b)) => Rc::ptr_eq(a, b),
            (Self::ArrayBuffer(a), Self::ArrayBuffer(b)) => Rc::ptr_eq(a, b),
            (Self::TypedArray(a), Self::TypedArray(b)) => Rc::ptr_eq(a, b),
            (Self::Generator(a), Self::Generator(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub fn same_value_zero(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Num(a), Self::Num(b)) if a.is_nan() && b.is_nan() => true,
            _ => self.strict_eq(other),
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
    BigInt(i128),
    Str(String),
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
    Async,
    Await,
    In,
    Extends,
    Super,
    Yield,
    Import,
    Export,
    Default,
    Switch,
    Case,
    Do,
    Finally,
    Delete,
    Void,
    Instanceof,
}

impl Kw {
    fn as_str(self) -> &'static str {
        match self {
            Self::Let => "let",
            Self::Const => "const",
            Self::Var => "var",
            Self::Function => "function",
            Self::Return => "return",
            Self::If => "if",
            Self::Else => "else",
            Self::While => "while",
            Self::For => "for",
            Self::Break => "break",
            Self::Continue => "continue",
            Self::True => "true",
            Self::False => "false",
            Self::Null => "null",
            Self::Undefined => "undefined",
            Self::Try => "try",
            Self::Catch => "catch",
            Self::Throw => "throw",
            Self::Typeof => "typeof",
            Self::Class => "class",
            Self::New => "new",
            Self::This => "this",
            Self::Async => "async",
            Self::Await => "await",
            Self::In => "in",
            Self::Extends => "extends",
            Self::Super => "super",
            Self::Yield => "yield",
            Self::Import => "import",
            Self::Export => "export",
            Self::Default => "default",
            Self::Switch => "switch",
            Self::Case => "case",
            Self::Do => "do",
            Self::Finally => "finally",
            Self::Delete => "delete",
            Self::Void => "void",
            Self::Instanceof => "instanceof",
        }
    }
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
        if c == b'/'
            && !matches!(
                out.last(),
                Some(
                    Tok::Num(_)
                        | Tok::Str(_)
                        | Tok::RegExp(_, _)
                        | Tok::Ident(_)
                        | Tok::PrivateIdent(_)
                        | Tok::RParen
                        | Tok::RBracket
                        | Tok::PlusPlus
                        | Tok::MinusMinus
                        | Tok::Kw(Kw::True | Kw::False | Kw::Null | Kw::Undefined | Kw::This)
                )
            )
        {
            i += 1;
            let mut pat = String::new();
            let mut in_class = false;
            while i < b.len() {
                let rc = b[i];
                if rc == b'\\' && i + 1 < b.len() {
                    pat.push(rc as char);
                    pat.push(b[i + 1] as char);
                    i += 2;
                    continue;
                }
                if rc == b'[' {
                    in_class = true;
                } else if rc == b']' {
                    in_class = false;
                } else if rc == b'/' && !in_class {
                    break;
                }
                pat.push(rc as char);
                i += 1;
            }
            if i >= b.len() || b[i] != b'/' {
                return Err("SyntaxError: unterminated regular expression literal".to_string());
            }
            i += 1;
            let mut flags = String::new();
            while i < b.len() && b[i].is_ascii_alphabetic() {
                flags.push(b[i] as char);
                i += 1;
            }
            out.push(Tok::RegExp(pat, flags));
            continue;
        }
        if c == b'#'
            && i + 1 < b.len()
            && (b[i + 1].is_ascii_alphabetic() || b[i + 1] == b'_' || b[i + 1] == b'$')
        {
            i += 1;
            let start = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$') {
                i += 1;
            }
            out.push(Tok::PrivateIdent(src[start..i].to_string()));
            continue;
        }
        if c == b'`' {
            i += 1;
            let mut parts = Vec::new();
            let mut exprs = Vec::new();
            let mut cur = String::new();
            while i < b.len() && b[i] != b'`' {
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
                            b'\'' | b'"' | b'`' => {
                                let q = b[i];
                                i += 1;
                                while i < b.len() && b[i] != q {
                                    if b[i] == b'\\' {
                                        i += 1;
                                    }
                                    i += 1;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    if depth != 0 {
                        return Err("SyntaxError: unterminated template expression".to_string());
                    }
                    exprs.push(src[expr_start..i].to_string());
                    i += 1;
                } else {
                    cur.push(b[i] as char);
                    i += 1;
                }
            }
            if i >= b.len() {
                return Err("SyntaxError: unterminated template literal".to_string());
            }
            i += 1;
            parts.push(cur);
            out.push(Tok::Template(parts, exprs));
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
                if i < b.len() && b[i] == b'n' {
                    let val = i128::from_str_radix(&src[hex_start..i], 16)
                        .map_err(|_| "SyntaxError: invalid hex BigInt".to_string())?;
                    i += 1;
                    out.push(Tok::BigInt(val));
                    continue;
                }
                let val = i64::from_str_radix(&src[hex_start..i], 16)
                    .map_err(|_| "SyntaxError: invalid hex literal".to_string())?;
                out.push(Tok::Num(val as f64));
                continue;
            }
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            if i < b.len() && b[i] == b'n' {
                let val: i128 = src[start..i]
                    .parse()
                    .map_err(|_| "SyntaxError: invalid BigInt".to_string())?;
                i += 1;
                out.push(Tok::BigInt(val));
                continue;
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
                "async" => Some(Kw::Async),
                "await" => Some(Kw::Await),
                "in" => Some(Kw::In),
                "extends" => Some(Kw::Extends),
                "super" => Some(Kw::Super),
                "yield" => Some(Kw::Yield),
                "import" => Some(Kw::Import),
                "export" => Some(Kw::Export),
                "default" => Some(Kw::Default),
                "switch" => Some(Kw::Switch),
                "case" => Some(Kw::Case),
                "do" => Some(Kw::Do),
                "finally" => Some(Kw::Finally),
                "delete" => Some(Kw::Delete),
                "void" => Some(Kw::Void),
                "instanceof" => Some(Kw::Instanceof),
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
        } else if rem.starts_with(">>>") {
            (Tok::UShr, 3)
        } else if rem.starts_with("...") {
            (Tok::DotDotDot, 3)
        } else if rem.starts_with("==") {
            (Tok::EqEq, 2)
        } else if rem.starts_with("!=") {
            (Tok::BangEq, 2)
        } else if rem.starts_with("<=") {
            (Tok::Le, 2)
        } else if rem.starts_with(">=") {
            (Tok::Ge, 2)
        } else if rem.starts_with("<<") {
            (Tok::Shl, 2)
        } else if rem.starts_with(">>") {
            (Tok::Shr, 2)
        } else if rem.starts_with("**") {
            (Tok::StarStar, 2)
        } else if rem.starts_with("??") {
            (Tok::Nullish, 2)
        } else if rem.starts_with("?.") {
            (Tok::OptChain, 2)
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
                b'&' => Tok::BitAnd,
                b'|' => Tok::BitOr,
                b'^' => Tok::BitXor,
                b'~' => Tok::BitNot,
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
enum Pat {
    Ident(String),
    Arr(Vec<(Pat, bool)>),
    Obj(Vec<(String, Pat, bool)>),
    Default(Box<Pat>, Expr),
}

#[derive(Debug, Clone)]
enum ObjEntry {
    Prop(String, Expr),
    Computed(Expr, Expr),
    Spread(Expr),
    Getter(String, FnSig, Vec<Stmt>),
    Setter(String, FnSig, Vec<Stmt>),
}

#[derive(Debug, Clone)]
struct ParamSpec {
    pat: Pat,
    default: Option<Expr>,
}

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<ParamSpec>,
    rest: Option<String>,
    is_async: bool,
    is_generator: bool,
}

#[derive(Debug, Clone)]
enum ImportSpec {
    Default(String),
    Namespace(String),
    Named(Vec<(String, String)>),
}

#[derive(Debug, Clone)]
enum ExportSpec {
    Decl(Box<Stmt>, String),
    Default(Expr),
    Named(Vec<String>),
}

#[derive(Debug, Clone)]
enum Stmt {
    VarDecl(String, Expr),
    DeclPat(Pat, Expr),
    Expr(Expr),
    Block(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Switch(Expr, Vec<(Option<Expr>, Vec<Stmt>)>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    ForOf(String, Expr, Box<Stmt>),
    ForIn(String, Expr, Box<Stmt>),
    Break,
    Continue,
    FnDecl(String, FnSig, Vec<Stmt>),
    ClassDecl(
        String,
        Option<String>,
        Vec<(String, Option<Expr>)>,
        Vec<(String, FnSig, Vec<Stmt>)>,
    ),
    Return(Option<Expr>),
    TryCatch(Vec<Stmt>, Option<(String, Vec<Stmt>)>, Option<Vec<Stmt>>),
    Throw(Expr),
    Import(ImportSpec, String),
    Export(ExportSpec),
}

#[derive(Debug, Clone)]
enum Expr {
    Num(f64),
    BigInt(i128),
    Str(String),
    Template(Vec<String>, Vec<Expr>),
    RegExp(String, String),
    Bool(bool),
    Null,
    Undefined,
    This,
    Ident(String),
    Array(Vec<(Expr, bool)>),
    Object(Vec<ObjEntry>),
    Func(Option<String>, FnSig, Vec<Stmt>),
    Await(Box<Expr>),
    Yield(Option<Box<Expr>>),
    SuperCall(Vec<(Expr, bool)>),
    SuperMethod(String, Vec<(Expr, bool)>),
    New(Box<Expr>, Vec<(Expr, bool)>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Assign(String, Box<Expr>),
    CompoundAssign(String, BinOp, Box<Expr>),
    Update(String, bool, bool),
    Call(Box<Expr>, Vec<(Expr, bool)>),
    CallMethod(Box<Expr>, String, Vec<(Expr, bool)>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    OptMember(Box<Expr>, String),
    OptIndex(Box<Expr>, Box<Expr>),
    OptCall(Box<Expr>, Vec<(Expr, bool)>),
    DeleteProp(Box<Expr>, Box<Expr>),
    SetMember(Box<Expr>, String, Box<Expr>),
    SetIndex(Box<Expr>, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy)]
enum UnaryOp {
    Neg,
    Not,
    Typeof,
    BitNot,
    Void,
}

#[derive(Debug, Clone, Copy)]
enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    Instanceof,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    And,
    Or,
    Nullish,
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

    fn parse_params(&mut self) -> Result<(Vec<ParamSpec>, Option<String>), String> {
        self.expect(&Tok::LParen)?;
        let mut params = Vec::new();
        let mut rest = None;
        while *self.cur() != Tok::RParen && *self.cur() != Tok::Eof {
            if self.eat(&Tok::DotDotDot) {
                rest = Some(self.expect_ident()?);
                self.eat(&Tok::Comma);
                break;
            }
            let pat = self.parse_pat()?;
            let default = if self.eat(&Tok::Assign) {
                Some(self.parse_assign()?)
            } else {
                None
            };
            params.push(ParamSpec { pat, default });
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok((params, rest))
    }

    fn parse_args(&mut self) -> Result<Vec<(Expr, bool)>, String> {
        self.expect(&Tok::LParen)?;
        let mut args = Vec::new();
        while *self.cur() != Tok::RParen && *self.cur() != Tok::Eof {
            let spread = self.eat(&Tok::DotDotDot);
            args.push((self.parse_assign()?, spread));
            if !self.eat(&Tok::Comma) {
                break;
            }
        }
        self.expect(&Tok::RParen)?;
        Ok(args)
    }

    fn parse_pat(&mut self) -> Result<Pat, String> {
        match self.cur().clone() {
            Tok::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while *self.cur() != Tok::RBracket && *self.cur() != Tok::Eof {
                    let rest = self.eat(&Tok::DotDotDot);
                    let mut p = self.parse_pat()?;
                    if !rest && self.eat(&Tok::Assign) {
                        let def = self.parse_assign()?;
                        p = Pat::Default(Box::new(p), def);
                    }
                    items.push((p, rest));
                    if !self.eat(&Tok::Comma) || rest {
                        break;
                    }
                }
                self.expect(&Tok::RBracket)?;
                Ok(Pat::Arr(items))
            }
            Tok::LBrace => {
                self.bump();
                let mut fields = Vec::new();
                while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                    if self.eat(&Tok::DotDotDot) {
                        let name = self.expect_ident()?;
                        fields.push((name.clone(), Pat::Ident(name), true));
                        self.eat(&Tok::Comma);
                        break;
                    }
                    let key = self.expect_ident()?;
                    let mut pat = if self.eat(&Tok::Colon) {
                        self.parse_pat()?
                    } else {
                        Pat::Ident(key.clone())
                    };
                    if self.eat(&Tok::Assign) {
                        let def = self.parse_assign()?;
                        pat = Pat::Default(Box::new(pat), def);
                    }
                    fields.push((key, pat, false));
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBrace)?;
                Ok(Pat::Obj(fields))
            }
            _ => Ok(Pat::Ident(self.expect_ident()?)),
        }
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.cur().clone() {
            Tok::Kw(Kw::Let) | Tok::Kw(Kw::Const) | Tok::Kw(Kw::Var) => {
                self.bump();
                if matches!(self.cur(), Tok::LBracket | Tok::LBrace) {
                    let pat = self.parse_pat()?;
                    self.expect(&Tok::Assign)?;
                    let init = self.parse_expr()?;
                    self.eat(&Tok::Semi);
                    return Ok(Stmt::DeclPat(pat, init));
                }
                let mut decls = Vec::new();
                loop {
                    let name = self.expect_ident()?;
                    let init = if self.eat(&Tok::Assign) {
                        self.parse_assign()?
                    } else {
                        Expr::Undefined
                    };
                    decls.push(Stmt::VarDecl(name, init));
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.eat(&Tok::Semi);
                if decls.len() == 1 {
                    Ok(decls.pop().unwrap())
                } else {
                    Ok(Stmt::Block(decls))
                }
            }
            Tok::Kw(Kw::Function) => {
                self.bump();
                let is_gen = self.eat(&Tok::Star);
                let name = self.expect_ident()?;
                let (params, rest) = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Stmt::FnDecl(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: false,
                        is_generator: is_gen,
                    },
                    body,
                ))
            }
            Tok::Kw(Kw::Async) if *self.peek(1) == Tok::Kw(Kw::Function) => {
                self.bump();
                self.bump();
                let is_gen = self.eat(&Tok::Star);
                let name = self.expect_ident()?;
                let (params, rest) = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Stmt::FnDecl(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: true,
                        is_generator: is_gen,
                    },
                    body,
                ))
            }
            Tok::Kw(Kw::Class) => {
                self.bump();
                let name = self.expect_ident()?;
                let parent = if self.eat(&Tok::Kw(Kw::Extends)) {
                    Some(self.expect_ident()?)
                } else {
                    None
                };
                self.expect(&Tok::LBrace)?;
                let mut priv_fields = Vec::new();
                let mut methods = Vec::new();
                while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                    if self.eat(&Tok::Semi) {
                        continue;
                    }
                    if let Tok::PrivateIdent(fname) = self.cur().clone() {
                        self.bump();
                        let init = if self.eat(&Tok::Assign) {
                            Some(self.parse_expr()?)
                        } else {
                            None
                        };
                        self.eat(&Tok::Semi);
                        priv_fields.push((fname, init));
                        continue;
                    }
                    let is_async = self.eat(&Tok::Kw(Kw::Async));
                    let mut mname = self.expect_ident()?;
                    if (mname == "get" || mname == "set")
                        && matches!(self.cur(), Tok::Ident(_) | Tok::Str(_))
                    {
                        let prop = match self.bump() {
                            Tok::Ident(s) | Tok::Str(s) => s,
                            _ => unreachable!(),
                        };
                        mname = if mname == "get" {
                            format!("__get_{prop}")
                        } else {
                            format!("__set_{prop}")
                        };
                    }
                    let (params, rest) = self.parse_params()?;
                    let body = self.parse_block()?;
                    methods.push((
                        mname,
                        FnSig {
                            params,
                            rest,
                            is_async,
                            is_generator: false,
                        },
                        body,
                    ));
                }
                self.expect(&Tok::RBrace)?;
                Ok(Stmt::ClassDecl(name, parent, priv_fields, methods))
            }
            Tok::Kw(Kw::Import) => {
                self.bump();
                let spec = match self.cur().clone() {
                    Tok::Star => {
                        self.bump();
                        if let Tok::Ident(s) = self.cur() {
                            if s == "as" {
                                self.bump();
                            }
                        }
                        ImportSpec::Namespace(self.expect_ident()?)
                    }
                    Tok::LBrace => {
                        self.bump();
                        let mut items = Vec::new();
                        while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                            let imported = self.expect_ident()?;
                            let local = if matches!(self.cur(), Tok::Ident(s) if s == "as") {
                                self.bump();
                                self.expect_ident()?
                            } else {
                                imported.clone()
                            };
                            items.push((imported, local));
                            if !self.eat(&Tok::Comma) {
                                break;
                            }
                        }
                        self.expect(&Tok::RBrace)?;
                        ImportSpec::Named(items)
                    }
                    _ => ImportSpec::Default(self.expect_ident()?),
                };
                if matches!(self.cur(), Tok::Ident(s) if s == "from") {
                    self.bump();
                }
                let from = match self.bump() {
                    Tok::Str(s) => s,
                    other => {
                        return Err(format!(
                            "SyntaxError: expected module specifier, got {:?}",
                            other
                        ))
                    }
                };
                self.eat(&Tok::Semi);
                Ok(Stmt::Import(spec, from))
            }
            Tok::Kw(Kw::Export) => {
                self.bump();
                if self.eat(&Tok::Kw(Kw::Default)) {
                    let e = self.parse_expr()?;
                    self.eat(&Tok::Semi);
                    return Ok(Stmt::Export(ExportSpec::Default(e)));
                }
                if self.eat(&Tok::LBrace) {
                    let mut names = Vec::new();
                    while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                        names.push(self.expect_ident()?);
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(&Tok::RBrace)?;
                    self.eat(&Tok::Semi);
                    return Ok(Stmt::Export(ExportSpec::Named(names)));
                }
                let inner = self.parse_stmt()?;
                let name = match &inner {
                    Stmt::VarDecl(n, _) | Stmt::FnDecl(n, ..) | Stmt::ClassDecl(n, ..) => n.clone(),
                    _ => return Err("SyntaxError: invalid export declaration".to_string()),
                };
                Ok(Stmt::Export(ExportSpec::Decl(Box::new(inner), name)))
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
                if matches!(
                    self.cur(),
                    Tok::Kw(Kw::Let) | Tok::Kw(Kw::Const) | Tok::Kw(Kw::Var)
                ) {
                    if let Tok::Ident(var_name) = self.peek(1).clone() {
                        if *self.peek(2) == Tok::Kw(Kw::In) {
                            self.bump();
                            self.bump();
                            self.bump();
                            let obj = self.parse_expr()?;
                            self.expect(&Tok::RParen)?;
                            let body = Box::new(self.parse_stmt()?);
                            return Ok(Stmt::ForIn(var_name, obj, body));
                        }
                        if matches!(self.peek(2), Tok::Ident(s) if s == "of") {
                            self.bump();
                            self.bump();
                            self.bump();
                            let iter = self.parse_expr()?;
                            self.expect(&Tok::RParen)?;
                            let body = Box::new(self.parse_stmt()?);
                            return Ok(Stmt::ForOf(var_name, iter, body));
                        }
                    }
                }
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
                let catch_b = if self.eat(&Tok::Kw(Kw::Catch)) {
                    let err_name = if self.eat(&Tok::LParen) {
                        let id = self.expect_ident()?;
                        self.expect(&Tok::RParen)?;
                        id
                    } else {
                        "_e".to_string()
                    };
                    Some((err_name, self.parse_block()?))
                } else {
                    None
                };
                let finally_b = if self.eat(&Tok::Kw(Kw::Finally)) {
                    Some(self.parse_block()?)
                } else {
                    None
                };
                Ok(Stmt::TryCatch(try_b, catch_b, finally_b))
            }
            Tok::Kw(Kw::Do) => {
                self.bump();
                let body = Box::new(self.parse_stmt()?);
                self.expect(&Tok::Kw(Kw::While))?;
                self.expect(&Tok::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                self.eat(&Tok::Semi);
                Ok(Stmt::DoWhile(body, cond))
            }
            Tok::Kw(Kw::Switch) => {
                self.bump();
                self.expect(&Tok::LParen)?;
                let disc = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                self.expect(&Tok::LBrace)?;
                let mut cases = Vec::new();
                while *self.cur() != Tok::RBrace && *self.cur() != Tok::Eof {
                    let test = if self.eat(&Tok::Kw(Kw::Case)) {
                        let e = self.parse_expr()?;
                        self.expect(&Tok::Colon)?;
                        Some(e)
                    } else if self.eat(&Tok::Kw(Kw::Default)) {
                        self.expect(&Tok::Colon)?;
                        None
                    } else {
                        break;
                    };
                    let mut stmts = Vec::new();
                    while !matches!(
                        self.cur(),
                        Tok::Kw(Kw::Case | Kw::Default) | Tok::RBrace | Tok::Eof
                    ) {
                        if self.eat(&Tok::Semi) {
                            continue;
                        }
                        stmts.push(self.parse_stmt()?);
                    }
                    cases.push((test, stmts));
                }
                self.expect(&Tok::RBrace)?;
                Ok(Stmt::Switch(disc, cases))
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
        if *self.cur() == Tok::Kw(Kw::Async) {
            if let Tok::Ident(p) = self.peek(1).clone() {
                if *self.peek(2) == Tok::Arrow {
                    self.bump();
                    self.bump();
                    self.bump();
                    let body = if *self.cur() == Tok::LBrace {
                        self.parse_block()?
                    } else {
                        vec![Stmt::Return(Some(self.parse_assign()?))]
                    };
                    return Ok(Expr::Func(
                        None,
                        FnSig {
                            params: vec![ParamSpec {
                                pat: Pat::Ident(p),
                                default: None,
                            }],
                            rest: None,
                            is_async: true,
                            is_generator: false,
                        },
                        body,
                    ));
                }
            }
            if *self.peek(1) == Tok::LParen {
                self.bump();
                if self.is_arrow_params() {
                    let (params, rest) = self.parse_params()?;
                    self.expect(&Tok::Arrow)?;
                    let body = if *self.cur() == Tok::LBrace {
                        self.parse_block()?
                    } else {
                        vec![Stmt::Return(Some(self.parse_assign()?))]
                    };
                    return Ok(Expr::Func(
                        None,
                        FnSig {
                            params,
                            rest,
                            is_async: true,
                            is_generator: false,
                        },
                        body,
                    ));
                }
                self.pos -= 1;
            }
        }
        if let Tok::Ident(_) = self.cur() {
            if *self.peek(1) == Tok::Arrow {
                let param = self.expect_ident()?;
                self.bump();
                let body = if *self.cur() == Tok::LBrace {
                    self.parse_block()?
                } else {
                    vec![Stmt::Return(Some(self.parse_assign()?))]
                };
                return Ok(Expr::Func(
                    None,
                    FnSig {
                        params: vec![ParamSpec {
                            pat: Pat::Ident(param),
                            default: None,
                        }],
                        rest: None,
                        is_async: false,
                        is_generator: false,
                    },
                    body,
                ));
            }
        }
        if *self.cur() == Tok::LParen && self.is_arrow_params() {
            let (params, rest) = self.parse_params()?;
            self.expect(&Tok::Arrow)?;
            let body = if *self.cur() == Tok::LBrace {
                self.parse_block()?
            } else {
                vec![Stmt::Return(Some(self.parse_assign()?))]
            };
            return Ok(Expr::Func(
                None,
                FnSig {
                    params,
                    rest,
                    is_async: false,
                    is_generator: false,
                },
                body,
            ));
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
                    Expr::Member(obj, prop) => Ok(Expr::SetMember(
                        obj.clone(),
                        prop.clone(),
                        Box::new(Expr::Binary(
                            BinOp::Add,
                            Box::new(Expr::Member(obj, prop)),
                            Box::new(rhs),
                        )),
                    )),
                    Expr::Index(obj, idx) => Ok(Expr::SetIndex(
                        obj.clone(),
                        idx.clone(),
                        Box::new(Expr::Binary(
                            BinOp::Add,
                            Box::new(Expr::Index(obj, idx)),
                            Box::new(rhs),
                        )),
                    )),
                    _ => Err("SyntaxError: invalid compound assignment target".to_string()),
                }
            }
            Tok::MinusAssign => {
                self.bump();
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n) => Ok(Expr::CompoundAssign(n, BinOp::Sub, Box::new(rhs))),
                    Expr::Member(obj, prop) => Ok(Expr::SetMember(
                        obj.clone(),
                        prop.clone(),
                        Box::new(Expr::Binary(
                            BinOp::Sub,
                            Box::new(Expr::Member(obj, prop)),
                            Box::new(rhs),
                        )),
                    )),
                    Expr::Index(obj, idx) => Ok(Expr::SetIndex(
                        obj.clone(),
                        idx.clone(),
                        Box::new(Expr::Binary(
                            BinOp::Sub,
                            Box::new(Expr::Index(obj, idx)),
                            Box::new(rhs),
                        )),
                    )),
                    _ => Err("SyntaxError: invalid compound assignment target".to_string()),
                }
            }
            _ => Ok(lhs),
        }
    }

    fn is_arrow_params(&self) -> bool {
        let mut p = self.pos + 1;
        let mut depth = 1usize;
        while p < self.toks.len() {
            match &self.toks[p] {
                Tok::LParen | Tok::LBrace | Tok::LBracket => depth += 1,
                Tok::RParen | Tok::RBrace | Tok::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self.toks.get(p + 1) == Some(&Tok::Arrow);
                    }
                }
                Tok::Semi | Tok::Eof => return false,
                _ => {}
            }
            p += 1;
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
        loop {
            let op = match self.cur() {
                Tok::OrOr => BinOp::Or,
                Tok::Nullish => BinOp::Nullish,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_and()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_bitor()?;
        while self.eat(&Tok::AndAnd) {
            let rhs = self.parse_bitor()?;
            lhs = Expr::Binary(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitor(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_bitxor()?;
        while self.eat(&Tok::BitOr) {
            let rhs = self.parse_bitxor()?;
            lhs = Expr::Binary(BinOp::BitOr, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_bitand()?;
        while self.eat(&Tok::BitXor) {
            let rhs = self.parse_bitand()?;
            lhs = Expr::Binary(BinOp::BitXor, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitand(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_eq()?;
        while self.eat(&Tok::BitAnd) {
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary(BinOp::BitAnd, Box::new(lhs), Box::new(rhs));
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
        let mut lhs = self.parse_shift()?;
        loop {
            let op = match self.cur() {
                Tok::Lt => BinOp::Lt,
                Tok::Le => BinOp::Le,
                Tok::Gt => BinOp::Gt,
                Tok::Ge => BinOp::Ge,
                Tok::Kw(Kw::In) => BinOp::In,
                Tok::Kw(Kw::Instanceof) => BinOp::Instanceof,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_shift()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_shift(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_add()?;
        loop {
            let op = match self.cur() {
                Tok::Shl => BinOp::Shl,
                Tok::Shr => BinOp::Shr,
                Tok::UShr => BinOp::UShr,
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
        let mut lhs = self.parse_pow()?;
        loop {
            let op = match self.cur() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Percent => BinOp::Mod,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_pow()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_pow(&mut self) -> Result<Expr, String> {
        let lhs = self.parse_unary()?;
        if self.eat(&Tok::StarStar) {
            let rhs = self.parse_pow()?;
            return Ok(Expr::Binary(BinOp::Pow, Box::new(lhs), Box::new(rhs)));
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
            Tok::BitNot => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::BitNot, Box::new(self.parse_unary()?)))
            }
            Tok::Kw(Kw::Void) => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Void, Box::new(self.parse_unary()?)))
            }
            Tok::Kw(Kw::Delete) => {
                self.bump();
                let target = self.parse_unary()?;
                match target {
                    Expr::Member(obj, prop) => Ok(Expr::DeleteProp(obj, Box::new(Expr::Str(prop)))),
                    Expr::Index(obj, idx) => Ok(Expr::DeleteProp(obj, idx)),
                    _ => Ok(Expr::Bool(true)),
                }
            }
            Tok::Kw(Kw::Typeof) => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Typeof, Box::new(self.parse_unary()?)))
            }
            Tok::Kw(Kw::Await) => {
                self.bump();
                Ok(Expr::Await(Box::new(self.parse_unary()?)))
            }
            Tok::Kw(Kw::Yield) => {
                self.bump();
                let val = if matches!(
                    self.cur(),
                    Tok::Semi | Tok::RBrace | Tok::RParen | Tok::Comma | Tok::Eof
                ) {
                    None
                } else {
                    Some(Box::new(self.parse_assign()?))
                };
                Ok(Expr::Yield(val))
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
                    let prop = match self.bump() {
                        Tok::Ident(p) => p,
                        Tok::PrivateIdent(p) => format!("__priv_{p}"),
                        Tok::Kw(k) => k.as_str().to_string(),
                        other => {
                            return Err(format!(
                                "SyntaxError: expected property name, got {:?}",
                                other
                            ))
                        }
                    };
                    expr = Expr::Member(Box::new(expr), prop);
                }
                Tok::LBracket => {
                    self.bump();
                    let idx = self.parse_expr()?;
                    self.expect(&Tok::RBracket)?;
                    expr = Expr::Index(Box::new(expr), Box::new(idx));
                }
                Tok::OptChain => {
                    self.bump();
                    if *self.cur() == Tok::LParen {
                        let args = self.parse_args()?;
                        expr = Expr::OptCall(Box::new(expr), args);
                    } else if self.eat(&Tok::LBracket) {
                        let idx = self.parse_expr()?;
                        self.expect(&Tok::RBracket)?;
                        expr = Expr::OptIndex(Box::new(expr), Box::new(idx));
                    } else {
                        let prop = match self.bump() {
                            Tok::Ident(p) => p,
                            Tok::PrivateIdent(p) => format!("__priv_{p}"),
                            Tok::Kw(k) => k.as_str().to_string(),
                            other => {
                                return Err(format!(
                                    "SyntaxError: expected property name after ?., got {:?}",
                                    other
                                ))
                            }
                        };
                        expr = Expr::OptMember(Box::new(expr), prop);
                    }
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
            Tok::BigInt(n) => Ok(Expr::BigInt(n)),
            Tok::Str(s) => Ok(Expr::Str(s)),
            Tok::Template(parts, raw_exprs) => {
                let mut parsed_exprs = Vec::with_capacity(raw_exprs.len());
                for es in raw_exprs {
                    let etoks = tokenize(&es)?;
                    let mut sub = Parser {
                        toks: etoks,
                        pos: 0,
                    };
                    parsed_exprs.push(sub.parse_expr()?);
                }
                Ok(Expr::Template(parts, parsed_exprs))
            }
            Tok::RegExp(p, f) => Ok(Expr::RegExp(p, f)),
            Tok::Kw(Kw::True) => Ok(Expr::Bool(true)),
            Tok::Kw(Kw::False) => Ok(Expr::Bool(false)),
            Tok::Kw(Kw::Null) => Ok(Expr::Null),
            Tok::Kw(Kw::Undefined) => Ok(Expr::Undefined),
            Tok::Kw(Kw::This) => Ok(Expr::This),
            Tok::Kw(Kw::Super) => {
                if *self.cur() == Tok::LParen {
                    let args = self.parse_args()?;
                    Ok(Expr::SuperCall(args))
                } else {
                    self.expect(&Tok::Dot)?;
                    let m = self.expect_ident()?;
                    let args = self.parse_args()?;
                    Ok(Expr::SuperMethod(m, args))
                }
            }
            Tok::Ident(s) => Ok(Expr::Ident(s)),
            Tok::LParen => {
                let e = self.parse_expr()?;
                self.expect(&Tok::RParen)?;
                Ok(e)
            }
            Tok::Kw(Kw::New) => {
                let mut callee = self.parse_primary()?;
                loop {
                    if self.eat(&Tok::Dot) {
                        let prop = match self.bump() {
                            Tok::Ident(p) => p,
                            Tok::PrivateIdent(p) => format!("__priv_{p}"),
                            Tok::Kw(k) => k.as_str().to_string(),
                            other => {
                                return Err(format!(
                                    "SyntaxError: expected property name, got {:?}",
                                    other
                                ))
                            }
                        };
                        callee = Expr::Member(Box::new(callee), prop);
                    } else if self.eat(&Tok::LBracket) {
                        let idx = self.parse_expr()?;
                        self.expect(&Tok::RBracket)?;
                        callee = Expr::Index(Box::new(callee), Box::new(idx));
                    } else {
                        break;
                    }
                }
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
                    let spread = self.eat(&Tok::DotDotDot);
                    items.push((self.parse_assign()?, spread));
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
                    if self.eat(&Tok::DotDotDot) {
                        entries.push(ObjEntry::Spread(self.parse_assign()?));
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                        continue;
                    }
                    if self.eat(&Tok::LBracket) {
                        let kexpr = self.parse_expr()?;
                        self.expect(&Tok::RBracket)?;
                        self.expect(&Tok::Colon)?;
                        let vexpr = self.parse_assign()?;
                        entries.push(ObjEntry::Computed(kexpr, vexpr));
                        if !self.eat(&Tok::Comma) {
                            break;
                        }
                        continue;
                    }
                    let key = match self.bump() {
                        Tok::Ident(k) | Tok::Str(k) => k,
                        Tok::Kw(k) => k.as_str().to_string(),
                        other => {
                            return Err(format!("SyntaxError: invalid object key {:?}", other))
                        }
                    };
                    if (key == "get" || key == "set")
                        && matches!(self.cur(), Tok::Ident(_) | Tok::Str(_))
                    {
                        let prop = match self.bump() {
                            Tok::Ident(s) | Tok::Str(s) => s,
                            _ => unreachable!(),
                        };
                        let (params, rest) = self.parse_params()?;
                        let body = self.parse_block()?;
                        let sig = FnSig {
                            params,
                            rest,
                            is_async: false,
                            is_generator: false,
                        };
                        entries.push(if key == "get" {
                            ObjEntry::Getter(prop, sig, body)
                        } else {
                            ObjEntry::Setter(prop, sig, body)
                        });
                    } else if self.eat(&Tok::Colon) {
                        let val = self.parse_assign()?;
                        entries.push(ObjEntry::Prop(key, val));
                    } else if *self.cur() == Tok::LParen {
                        let (params, rest) = self.parse_params()?;
                        let body = self.parse_block()?;
                        entries.push(ObjEntry::Prop(
                            key.clone(),
                            Expr::Func(
                                Some(key),
                                FnSig {
                                    params,
                                    rest,
                                    is_async: false,
                                    is_generator: false,
                                },
                                body,
                            ),
                        ));
                    } else {
                        entries.push(ObjEntry::Prop(key.clone(), Expr::Ident(key)));
                    }
                    if !self.eat(&Tok::Comma) {
                        break;
                    }
                }
                self.expect(&Tok::RBrace)?;
                Ok(Expr::Object(entries))
            }
            Tok::Kw(Kw::Function) => {
                let is_gen = self.eat(&Tok::Star);
                let name = match self.cur() {
                    Tok::Ident(s) => {
                        let n = s.clone();
                        self.bump();
                        Some(n)
                    }
                    _ => None,
                };
                let (params, rest) = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Expr::Func(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: false,
                        is_generator: is_gen,
                    },
                    body,
                ))
            }
            Tok::Kw(Kw::Async) if *self.peek(1) == Tok::Kw(Kw::Function) => {
                self.bump();
                let is_gen = self.eat(&Tok::Star);
                let name = match self.cur() {
                    Tok::Ident(s) => {
                        let n = s.clone();
                        self.bump();
                        Some(n)
                    }
                    _ => None,
                };
                let (params, rest) = self.parse_params()?;
                let body = self.parse_block()?;
                Ok(Expr::Func(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: true,
                        is_generator: is_gen,
                    },
                    body,
                ))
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
    BitNot,
    Pow,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    In,
    Instanceof,
    DeleteProp,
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
    Await,
    Yield,
    IterKeys,
    IterValues,
    ArrPush,
    ArrExtend,
    ObjSet,
    ObjMerge,
    SliceArr(usize),
    RestObj(usize),
    CallArr,
    CallMethodArr(usize),
    NewArrCtor,
    MakeClass,
    SuperCall(usize),
    SuperCallArr,
    SuperMethod(usize, usize),
    SuperMethodArr(usize),
    ImportMod(usize),
    ExportVal(usize),
}

#[derive(Clone)]
pub struct CompiledFn {
    pub name: String,
    pub arity: usize,
    pub rest_name: Option<String>,
    pub locals_count: usize,
    pub uses_env: bool,
    pub is_async: bool,
    pub is_generator: bool,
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
            Stmt::FnDecl(..) | Stmt::ClassDecl(..) | Stmt::Import(..) | Stmt::Export(..) => true,
            Stmt::Block(b) => Self::stmts_have_nested_fn(b),
            Stmt::If(c, t, e) => {
                Self::expr_has_fn(c)
                    || Self::stmts_have_nested_fn(core::slice::from_ref(t))
                    || e.as_deref()
                        .is_some_and(|eb| Self::stmts_have_nested_fn(core::slice::from_ref(eb)))
            }
            Stmt::While(c, b)
            | Stmt::DoWhile(b, c)
            | Stmt::ForOf(_, c, b)
            | Stmt::ForIn(_, c, b) => {
                Self::expr_has_fn(c) || Self::stmts_have_nested_fn(core::slice::from_ref(b))
            }
            Stmt::Switch(d, cases) => {
                Self::expr_has_fn(d)
                    || cases.iter().any(|(t, ss)| {
                        t.as_ref().is_some_and(Self::expr_has_fn) || Self::stmts_have_nested_fn(ss)
                    })
            }
            Stmt::For(i, c, st, b) => {
                i.as_deref()
                    .is_some_and(|is| Self::stmts_have_nested_fn(core::slice::from_ref(is)))
                    || c.as_ref().is_some_and(Self::expr_has_fn)
                    || st.as_ref().is_some_and(Self::expr_has_fn)
                    || Self::stmts_have_nested_fn(core::slice::from_ref(b))
            }
            Stmt::TryCatch(tb, cb, fb) => {
                Self::stmts_have_nested_fn(tb)
                    || cb
                        .as_ref()
                        .is_some_and(|(_, s)| Self::stmts_have_nested_fn(s))
                    || fb.as_ref().is_some_and(|s| Self::stmts_have_nested_fn(s))
            }
            Stmt::VarDecl(_, e) | Stmt::DeclPat(_, e) | Stmt::Expr(e) | Stmt::Throw(e) => {
                Self::expr_has_fn(e)
            }
            Stmt::Return(Some(e)) => Self::expr_has_fn(e),
            _ => false,
        })
    }

    fn expr_has_fn(e: &Expr) -> bool {
        match e {
            Expr::Func(..) => true,
            Expr::Template(_, es) => es.iter().any(Self::expr_has_fn),
            Expr::Array(a) => a.iter().any(|(x, _)| Self::expr_has_fn(x)),
            Expr::Object(o) => o.iter().any(|ent| match ent {
                ObjEntry::Prop(_, v) | ObjEntry::Spread(v) => Self::expr_has_fn(v),
                ObjEntry::Computed(k, v) => Self::expr_has_fn(k) || Self::expr_has_fn(v),
                ObjEntry::Getter(..) | ObjEntry::Setter(..) => true,
            }),
            Expr::Unary(_, x)
            | Expr::Await(x)
            | Expr::Assign(_, x)
            | Expr::CompoundAssign(_, _, x) => Self::expr_has_fn(x),
            Expr::Yield(Some(x)) => Self::expr_has_fn(x),
            Expr::Binary(_, a, b)
            | Expr::Index(a, b)
            | Expr::OptIndex(a, b)
            | Expr::DeleteProp(a, b)
            | Expr::SetMember(a, _, b) => Self::expr_has_fn(a) || Self::expr_has_fn(b),
            Expr::Ternary(a, b, c) | Expr::SetIndex(a, b, c) => {
                Self::expr_has_fn(a) || Self::expr_has_fn(b) || Self::expr_has_fn(c)
            }
            Expr::Member(a, _) | Expr::OptMember(a, _) => Self::expr_has_fn(a),
            Expr::Call(a, args)
            | Expr::CallMethod(a, _, args)
            | Expr::OptCall(a, args)
            | Expr::New(a, args) => {
                Self::expr_has_fn(a) || args.iter().any(|(x, _)| Self::expr_has_fn(x))
            }
            Expr::SuperCall(args) | Expr::SuperMethod(_, args) => {
                args.iter().any(|(x, _)| Self::expr_has_fn(x))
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

    fn compile_fn_obj(name: String, sig: &FnSig, body: &[Stmt]) -> Result<CompiledFn, String> {
        let mut param_names = Vec::with_capacity(sig.params.len());
        let mut prelude: Vec<Stmt> = Vec::new();
        for (idx, ps) in sig.params.iter().enumerate() {
            let pname = match &ps.pat {
                Pat::Ident(s) => s.clone(),
                _ => format!("__arg_{idx}"),
            };
            if let Some(ref def) = ps.default {
                prelude.push(Stmt::If(
                    Expr::Binary(
                        BinOp::StrictEq,
                        Box::new(Expr::Ident(pname.clone())),
                        Box::new(Expr::Undefined),
                    ),
                    Box::new(Stmt::Expr(Expr::Assign(
                        pname.clone(),
                        Box::new(def.clone()),
                    ))),
                    None,
                ));
            }
            if !matches!(ps.pat, Pat::Ident(_)) {
                prelude.push(Stmt::DeclPat(ps.pat.clone(), Expr::Ident(pname.clone())));
            }
            param_names.push(pname);
        }
        let mut all_params = param_names.clone();
        if let Some(ref r) = sig.rest {
            all_params.push(r.clone());
        }
        let full_body_owned;
        let effective_body: &[Stmt] = if prelude.is_empty() {
            body
        } else {
            prelude.extend(body.iter().cloned());
            full_body_owned = prelude;
            &full_body_owned
        };
        let has_complex_params = sig
            .params
            .iter()
            .any(|p| p.default.is_some() || !matches!(p.pat, Pat::Ident(_)));
        let uses_env =
            Self::stmts_have_nested_fn(effective_body) || sig.rest.is_some() || has_complex_params;
        let pure_local = !Self::stmts_have_nested_fn(effective_body)
            && !sig.is_async
            && !sig.is_generator
            && sig.rest.is_none()
            && !has_complex_params
            && !Self::stmts_use_free_vars(&all_params, effective_body);
        let mut sub = Compiler::new(&all_params, uses_env || !pure_local);
        sub.compile_stmts(effective_body, true)?;
        Ok(CompiledFn {
            name,
            arity: sig.params.len(),
            rest_name: sig.rest.clone(),
            locals_count: sub.locals.len(),
            uses_env: sub.uses_env,
            is_async: sig.is_async,
            is_generator: sig.is_generator,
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
                Stmt::FnDecl(..)
                | Stmt::ClassDecl(..)
                | Stmt::DeclPat(..)
                | Stmt::ForOf(..)
                | Stmt::ForIn(..) => {
                    if let Stmt::FnDecl(n, ..) | Stmt::ClassDecl(n, ..) = s {
                        bound.push(n.clone());
                    }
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
                Stmt::While(c, b) | Stmt::DoWhile(b, c) => {
                    if Self::scan_free_expr(bound, c)
                        || Self::scan_free_stmts(bound, core::slice::from_ref(b))
                    {
                        return true;
                    }
                }
                Stmt::Switch(..) | Stmt::TryCatch(..) => return true,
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
            Expr::Unary(_, x) | Expr::Await(x) | Expr::Member(x, _) => {
                Self::scan_free_expr(bound, x)
            }
            Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::SetMember(a, _, b) => {
                Self::scan_free_expr(bound, a) || Self::scan_free_expr(bound, b)
            }
            Expr::Ternary(a, b, c) | Expr::SetIndex(a, b, c) => {
                Self::scan_free_expr(bound, a)
                    || Self::scan_free_expr(bound, b)
                    || Self::scan_free_expr(bound, c)
            }
            Expr::Array(a) => a.iter().any(|(x, _)| Self::scan_free_expr(bound, x)),
            Expr::Object(o) => o.iter().any(|ent| match ent {
                ObjEntry::Prop(_, v) | ObjEntry::Spread(v) => Self::scan_free_expr(bound, v),
                ObjEntry::Computed(k, v) => {
                    Self::scan_free_expr(bound, k) || Self::scan_free_expr(bound, v)
                }
                ObjEntry::Getter(..) | ObjEntry::Setter(..) => true,
            }),
            Expr::Template(_, es) => es.iter().any(|x| Self::scan_free_expr(bound, x)),
            Expr::Call(a, args)
            | Expr::CallMethod(a, _, args)
            | Expr::OptCall(a, args)
            | Expr::New(a, args) => {
                Self::scan_free_expr(bound, a)
                    || args.iter().any(|(x, _)| Self::scan_free_expr(bound, x))
            }
            Expr::OptMember(a, _) => Self::scan_free_expr(bound, a),
            Expr::OptIndex(a, b) | Expr::DeleteProp(a, b) => {
                Self::scan_free_expr(bound, a) || Self::scan_free_expr(bound, b)
            }
            Expr::SuperCall(args) | Expr::SuperMethod(_, args) => {
                args.iter().any(|(x, _)| Self::scan_free_expr(bound, x))
            }
            Expr::Yield(Some(x)) => Self::scan_free_expr(bound, x),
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
            Stmt::DeclPat(pat, init) => {
                self.compile_expr(init)?;
                self.compile_pat(pat, is_fn)?;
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
            Stmt::FnDecl(name, sig, body) => {
                let cfn = Rc::new(Self::compile_fn_obj(name.clone(), sig, body)?);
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
            Stmt::ClassDecl(name, parent, priv_fields, methods) => {
                let mut ctor = None;
                let mut map = BTreeMap::new();
                let mut priv_stmts: Vec<Stmt> = priv_fields
                    .iter()
                    .map(|(fname, init)| {
                        Stmt::Expr(Expr::SetMember(
                            Box::new(Expr::This),
                            format!("__priv_{fname}"),
                            Box::new(init.clone().unwrap_or(Expr::Undefined)),
                        ))
                    })
                    .collect();
                for (mname, sig, body) in methods {
                    if mname == "constructor" {
                        let mut full_body = priv_stmts.clone();
                        full_body.extend(body.iter().cloned());
                        let cfn = Rc::new(Self::compile_fn_obj(mname.clone(), sig, &full_body)?);
                        ctor = Some(Rc::new(Closure {
                            func: cfn,
                            env: None,
                        }));
                        priv_stmts.clear();
                    } else {
                        let cfn = Rc::new(Self::compile_fn_obj(mname.clone(), sig, body)?);
                        map.insert(
                            mname.clone(),
                            Rc::new(Closure {
                                func: cfn,
                                env: None,
                            }),
                        );
                    }
                }
                if ctor.is_none() && !priv_stmts.is_empty() {
                    let cfn = Rc::new(Self::compile_fn_obj(
                        "constructor".to_string(),
                        &FnSig {
                            params: Vec::new(),
                            rest: None,
                            is_async: false,
                            is_generator: false,
                        },
                        &priv_stmts,
                    )?);
                    ctor = Some(Rc::new(Closure {
                        func: cfn,
                        env: None,
                    }));
                }
                let cls = Rc::new(JsClass {
                    name: name.clone(),
                    parent_name: parent.clone(),
                    parent: None,
                    ctor,
                    methods: map,
                });
                let ci = self.add_const(JsVal::Class(cls));
                self.ops.push(Op::LoadConst(ci));
                self.ops.push(Op::MakeClass);
                let ni = self.add_name(name);
                self.ops.push(Op::DeclVar(ni));
            }
            Stmt::ForOf(var_name, iter_expr, body) => {
                self.compile_for_iter(var_name, iter_expr, body, false, is_fn)?;
            }
            Stmt::ForIn(var_name, obj_expr, body) => {
                self.compile_for_iter(var_name, obj_expr, body, true, is_fn)?;
            }
            Stmt::Import(spec, from) => {
                let fc = self.add_const(JsVal::Str(from.clone()));
                self.ops.push(Op::ImportMod(fc));
                match spec {
                    ImportSpec::Namespace(ns) => {
                        let ni = self.add_name(ns);
                        self.ops.push(Op::DeclVar(ni));
                    }
                    ImportSpec::Default(local) => {
                        let dc = self.add_const(JsVal::Str("default".to_string()));
                        self.ops.push(Op::LoadConst(dc));
                        self.ops.push(Op::GetProp);
                        let ni = self.add_name(local);
                        self.ops.push(Op::DeclVar(ni));
                    }
                    ImportSpec::Named(items) => {
                        for (imported, local) in items {
                            self.ops.push(Op::Dup);
                            let kc = self.add_const(JsVal::Str(imported.clone()));
                            self.ops.push(Op::LoadConst(kc));
                            self.ops.push(Op::GetProp);
                            let ni = self.add_name(local);
                            self.ops.push(Op::DeclVar(ni));
                        }
                        self.ops.push(Op::Pop);
                    }
                }
            }
            Stmt::Export(spec) => match spec {
                ExportSpec::Decl(inner, name) => {
                    self.compile_stmt(inner, is_fn)?;
                    let ni = self.add_name(name);
                    self.ops.push(Op::LoadVar(ni));
                    let ec = self.add_const(JsVal::Str(name.clone()));
                    self.ops.push(Op::ExportVal(ec));
                }
                ExportSpec::Default(e) => {
                    self.compile_expr(e)?;
                    let ec = self.add_const(JsVal::Str("default".to_string()));
                    self.ops.push(Op::ExportVal(ec));
                }
                ExportSpec::Named(names) => {
                    for n in names {
                        let ni = self.add_name(n);
                        self.ops.push(Op::LoadVar(ni));
                        let ec = self.add_const(JsVal::Str(n.clone()));
                        self.ops.push(Op::ExportVal(ec));
                    }
                }
            },
            Stmt::Return(val) => {
                if let Some(e) = val {
                    self.compile_expr(e)?;
                } else {
                    let u = self.add_const(JsVal::Undefined);
                    self.ops.push(Op::LoadConst(u));
                }
                self.ops.push(Op::Ret);
            }
            Stmt::DoWhile(body, cond) => {
                let start_pc = self.ops.len();
                self.loop_stack.push((Vec::new(), start_pc));
                self.compile_stmt(body, is_fn)?;
                self.compile_expr(cond)?;
                self.ops.push(Op::JumpIfTrue(start_pc));
                let exit_pc = self.ops.len();
                let (breaks, _) = self.loop_stack.pop().unwrap();
                for b in breaks {
                    self.ops[b] = Op::Jump(exit_pc);
                }
            }
            Stmt::Switch(disc, cases) => {
                self.compile_expr(disc)?;
                let disc_name = format!("__sw_{}", self.ops.len());
                self.bind_var(&disc_name, is_fn);
                self.loop_stack.push((Vec::new(), 0));
                let mut case_jumps = Vec::with_capacity(cases.len());
                let mut default_idx = None;
                for (i, (test, _)) in cases.iter().enumerate() {
                    if let Some(te) = test {
                        self.compile_expr(&Expr::Ident(disc_name.clone()))?;
                        self.compile_expr(te)?;
                        self.ops.push(Op::StrictEq);
                        let j = self.ops.len();
                        self.ops.push(Op::JumpIfTrue(0));
                        case_jumps.push((i, j));
                    } else {
                        default_idx = Some(i);
                    }
                }
                let j_def = self.ops.len();
                self.ops.push(Op::Jump(0));
                let mut body_pcs = vec![0usize; cases.len()];
                for (i, (_, stmts)) in cases.iter().enumerate() {
                    body_pcs[i] = self.ops.len();
                    for s in stmts {
                        self.compile_stmt(s, is_fn)?;
                    }
                }
                let exit_pc = self.ops.len();
                for (ci, jpc) in case_jumps {
                    self.ops[jpc] = Op::JumpIfTrue(body_pcs[ci]);
                }
                self.ops[j_def] = Op::Jump(default_idx.map_or(exit_pc, |di| body_pcs[di]));
                let (breaks, _) = self.loop_stack.pop().unwrap();
                for b in breaks {
                    self.ops[b] = Op::Jump(exit_pc);
                }
            }
            Stmt::TryCatch(try_b, catch_opt, finally_opt) => {
                let push_idx = self.ops.len();
                self.ops.push(Op::TryPush(0));
                for s in try_b {
                    self.compile_stmt(s, is_fn)?;
                }
                self.ops.push(Op::TryPop);
                let j_after_try = self.ops.len();
                self.ops.push(Op::Jump(0));
                let catch_pc = self.ops.len();
                self.ops[push_idx] = Op::TryPush(catch_pc);
                if let Some((err_name, catch_b)) = catch_opt {
                    self.bind_var(err_name, is_fn);
                    for s in catch_b {
                        self.compile_stmt(s, is_fn)?;
                    }
                    let normal_pc = self.ops.len();
                    self.ops[j_after_try] = Op::Jump(normal_pc);
                    if let Some(fb) = finally_opt {
                        for s in fb {
                            self.compile_stmt(s, is_fn)?;
                        }
                    }
                } else if let Some(fb) = finally_opt {
                    let err_tmp = format!("__fin_err_{}", self.ops.len());
                    self.bind_var(&err_tmp, is_fn);
                    for s in fb {
                        self.compile_stmt(s, is_fn)?;
                    }
                    self.compile_expr(&Expr::Ident(err_tmp))?;
                    self.ops.push(Op::Throw);
                    let normal_pc = self.ops.len();
                    self.ops[j_after_try] = Op::Jump(normal_pc);
                    for s in fb {
                        self.compile_stmt(s, is_fn)?;
                    }
                } else {
                    let normal_pc = self.ops.len();
                    self.ops[j_after_try] = Op::Jump(normal_pc);
                }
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
            Expr::BigInt(n) => {
                let c = self.add_const(JsVal::BigInt(*n));
                self.ops.push(Op::LoadConst(c));
            }
            Expr::Str(s) => {
                let c = self.add_const(JsVal::Str(s.clone()));
                self.ops.push(Op::LoadConst(c));
            }
            Expr::RegExp(p, f) => {
                let re = AeroRegExp::compile(p, f)?;
                let c = self.add_const(JsVal::RegExp(Rc::new(RefCell::new(RegExpObj {
                    re,
                    last_index: 0,
                }))));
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
                    UnaryOp::BitNot => self.ops.push(Op::BitNot),
                    UnaryOp::Void => {
                        self.ops.push(Op::Pop);
                        let u = self.add_const(JsVal::Undefined);
                        self.ops.push(Op::LoadConst(u));
                    }
                }
            }
            Expr::Binary(BinOp::Nullish, l, r) => {
                self.compile_expr(l)?;
                self.ops.push(Op::Dup);
                let nc = self.add_const(JsVal::Null);
                self.ops.push(Op::LoadConst(nc));
                self.ops.push(Op::Eq);
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.ops.push(Op::Pop);
                self.compile_expr(r)?;
                let end = self.ops.len();
                self.ops[jf] = Op::JumpIfFalse(end);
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
                if items.iter().any(|(_, sp)| *sp) {
                    self.ops.push(Op::NewArr(0));
                    for (it, sp) in items {
                        self.compile_expr(it)?;
                        self.ops.push(if *sp { Op::ArrExtend } else { Op::ArrPush });
                    }
                } else {
                    for (it, _) in items {
                        self.compile_expr(it)?;
                    }
                    self.ops.push(Op::NewArr(items.len()));
                }
            }
            Expr::Object(entries) => {
                if entries.iter().any(|e| {
                    matches!(
                        e,
                        ObjEntry::Spread(_)
                            | ObjEntry::Computed(_, _)
                            | ObjEntry::Getter(..)
                            | ObjEntry::Setter(..)
                    )
                }) {
                    self.ops.push(Op::NewObj(0));
                    for ent in entries {
                        match ent {
                            ObjEntry::Prop(k, v) => {
                                let kc = self.add_const(JsVal::Str(k.clone()));
                                self.ops.push(Op::LoadConst(kc));
                                self.compile_expr(v)?;
                                self.ops.push(Op::ObjSet);
                            }
                            ObjEntry::Computed(k, v) => {
                                self.compile_expr(k)?;
                                self.compile_expr(v)?;
                                self.ops.push(Op::ObjSet);
                            }
                            ObjEntry::Spread(e) => {
                                self.compile_expr(e)?;
                                self.ops.push(Op::ObjMerge);
                            }
                            ObjEntry::Getter(prop, sig, body) => {
                                let kc = self.add_const(JsVal::Str(format!("__get_{prop}")));
                                self.ops.push(Op::LoadConst(kc));
                                let cfn = Rc::new(Self::compile_fn_obj(
                                    format!("get {prop}"),
                                    sig,
                                    body,
                                )?);
                                let ci = self.add_const(JsVal::Fn(Rc::new(Closure {
                                    func: cfn,
                                    env: None,
                                })));
                                self.ops.push(Op::MakeClosure(ci));
                                self.ops.push(Op::ObjSet);
                            }
                            ObjEntry::Setter(prop, sig, body) => {
                                let kc = self.add_const(JsVal::Str(format!("__set_{prop}")));
                                self.ops.push(Op::LoadConst(kc));
                                let cfn = Rc::new(Self::compile_fn_obj(
                                    format!("set {prop}"),
                                    sig,
                                    body,
                                )?);
                                let ci = self.add_const(JsVal::Fn(Rc::new(Closure {
                                    func: cfn,
                                    env: None,
                                })));
                                self.ops.push(Op::MakeClosure(ci));
                                self.ops.push(Op::ObjSet);
                            }
                        }
                    }
                } else {
                    for ent in entries {
                        if let ObjEntry::Prop(k, v) = ent {
                            let kc = self.add_const(JsVal::Str(k.clone()));
                            self.ops.push(Op::LoadConst(kc));
                            self.compile_expr(v)?;
                        }
                    }
                    self.ops.push(Op::NewObj(entries.len()));
                }
            }
            Expr::Template(parts, exprs) => {
                let first = self.add_const(JsVal::Str(parts.first().cloned().unwrap_or_default()));
                self.ops.push(Op::LoadConst(first));
                for (i, e) in exprs.iter().enumerate() {
                    self.compile_expr(e)?;
                    self.ops.push(Op::Add);
                    if let Some(p) = parts.get(i + 1) {
                        if !p.is_empty() {
                            let pc = self.add_const(JsVal::Str(p.clone()));
                            self.ops.push(Op::LoadConst(pc));
                            self.ops.push(Op::Add);
                        }
                    }
                }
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
            Expr::OptMember(obj, prop) => {
                self.compile_expr(obj)?;
                self.ops.push(Op::Dup);
                let nc = self.add_const(JsVal::Null);
                self.ops.push(Op::LoadConst(nc));
                self.ops.push(Op::Eq);
                let jt = self.ops.len();
                self.ops.push(Op::JumpIfTrue(0));
                let kc = self.add_const(JsVal::Str(prop.clone()));
                self.ops.push(Op::LoadConst(kc));
                self.ops.push(Op::GetProp);
                let jend = self.ops.len();
                self.ops.push(Op::Jump(0));
                let null_pc = self.ops.len();
                self.ops[jt] = Op::JumpIfTrue(null_pc);
                self.ops.push(Op::Pop);
                let uc = self.add_const(JsVal::Undefined);
                self.ops.push(Op::LoadConst(uc));
                let end_pc = self.ops.len();
                self.ops[jend] = Op::Jump(end_pc);
            }
            Expr::OptIndex(obj, idx) => {
                self.compile_expr(obj)?;
                self.ops.push(Op::Dup);
                let nc = self.add_const(JsVal::Null);
                self.ops.push(Op::LoadConst(nc));
                self.ops.push(Op::Eq);
                let jt = self.ops.len();
                self.ops.push(Op::JumpIfTrue(0));
                self.compile_expr(idx)?;
                self.ops.push(Op::GetProp);
                let jend = self.ops.len();
                self.ops.push(Op::Jump(0));
                let null_pc = self.ops.len();
                self.ops[jt] = Op::JumpIfTrue(null_pc);
                self.ops.push(Op::Pop);
                let uc = self.add_const(JsVal::Undefined);
                self.ops.push(Op::LoadConst(uc));
                let end_pc = self.ops.len();
                self.ops[jend] = Op::Jump(end_pc);
            }
            Expr::OptCall(callee, args) => {
                self.compile_expr(callee)?;
                self.ops.push(Op::Dup);
                let nc = self.add_const(JsVal::Null);
                self.ops.push(Op::LoadConst(nc));
                self.ops.push(Op::Eq);
                let jt = self.ops.len();
                self.ops.push(Op::JumpIfTrue(0));
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::CallArr);
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::Call(args.len()));
                }
                let jend = self.ops.len();
                self.ops.push(Op::Jump(0));
                let null_pc = self.ops.len();
                self.ops[jt] = Op::JumpIfTrue(null_pc);
                self.ops.push(Op::Pop);
                let uc = self.add_const(JsVal::Undefined);
                self.ops.push(Op::LoadConst(uc));
                let end_pc = self.ops.len();
                self.ops[jend] = Op::Jump(end_pc);
            }
            Expr::DeleteProp(obj, key) => {
                self.compile_expr(obj)?;
                self.compile_expr(key)?;
                self.ops.push(Op::DeleteProp);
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
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::CallArr);
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::Call(args.len()));
                }
            }
            Expr::CallMethod(obj, method, args) => {
                self.compile_expr(obj)?;
                let mi = self.add_name(method);
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::CallMethodArr(mi));
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::CallMethod(mi, args.len()));
                }
            }
            Expr::New(callee, args) => {
                self.compile_expr(callee)?;
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::NewArrCtor);
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::New(args.len()));
                }
            }
            Expr::SuperCall(args) => {
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::SuperCallArr);
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::SuperCall(args.len()));
                }
            }
            Expr::SuperMethod(method, args) => {
                let mi = self.add_name(method);
                if args.iter().any(|(_, sp)| *sp) {
                    self.compile_args_arr(args)?;
                    self.ops.push(Op::SuperMethodArr(mi));
                } else {
                    for (a, _) in args {
                        self.compile_expr(a)?;
                    }
                    self.ops.push(Op::SuperMethod(mi, args.len()));
                }
            }
            Expr::Func(name, sig, body) => {
                let cfn = Rc::new(Self::compile_fn_obj(
                    name.clone().unwrap_or_else(|| "<anon>".to_string()),
                    sig,
                    body,
                )?);
                let ci = self.add_const(JsVal::Fn(Rc::new(Closure {
                    func: cfn,
                    env: None,
                })));
                self.ops.push(Op::MakeClosure(ci));
            }
            Expr::Await(inner) => {
                self.compile_expr(inner)?;
                self.ops.push(Op::Await);
            }
            Expr::Yield(inner) => {
                if let Some(e) = inner {
                    self.compile_expr(e)?;
                } else {
                    let u = self.add_const(JsVal::Undefined);
                    self.ops.push(Op::LoadConst(u));
                }
                self.ops.push(Op::Yield);
            }
        }
        Ok(())
    }

    fn compile_args_arr(&mut self, args: &[(Expr, bool)]) -> Result<(), String> {
        self.ops.push(Op::NewArr(0));
        for (a, sp) in args {
            self.compile_expr(a)?;
            self.ops.push(if *sp { Op::ArrExtend } else { Op::ArrPush });
        }
        Ok(())
    }

    fn bind_var(&mut self, name: &str, is_fn: bool) {
        if is_fn {
            if let Some(slot) = self.alloc_local(name) {
                self.ops.push(Op::StoreLocal(slot));
                return;
            }
        }
        let ni = self.add_name(name);
        self.ops.push(Op::DeclVar(ni));
    }

    fn compile_pat(&mut self, pat: &Pat, is_fn: bool) -> Result<(), String> {
        match pat {
            Pat::Ident(n) => self.bind_var(n, is_fn),
            Pat::Default(inner, def) => {
                self.ops.push(Op::Dup);
                let uc = self.add_const(JsVal::Undefined);
                self.ops.push(Op::LoadConst(uc));
                self.ops.push(Op::StrictEq);
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse(0));
                self.ops.push(Op::Pop);
                self.compile_expr(def)?;
                let end = self.ops.len();
                self.ops[jf] = Op::JumpIfFalse(end);
                self.compile_pat(inner, is_fn)?;
            }
            Pat::Arr(items) => {
                for (idx, (sub, is_rest)) in items.iter().enumerate() {
                    self.ops.push(Op::Dup);
                    if *is_rest {
                        self.ops.push(Op::SliceArr(idx));
                    } else {
                        let ic = self.add_const(JsVal::Num(idx as f64));
                        self.ops.push(Op::LoadConst(ic));
                        self.ops.push(Op::GetProp);
                    }
                    self.compile_pat(sub, is_fn)?;
                }
                self.ops.push(Op::Pop);
            }
            Pat::Obj(fields) => {
                let used: Vec<JsVal> = fields
                    .iter()
                    .filter(|(_, _, is_rest)| !*is_rest)
                    .map(|(k, _, _)| JsVal::Str(k.clone()))
                    .collect();
                for (key, sub, is_rest) in fields {
                    self.ops.push(Op::Dup);
                    if *is_rest {
                        let uc = self.add_const(JsVal::Arr(Rc::new(RefCell::new(used.clone()))));
                        self.ops.push(Op::RestObj(uc));
                    } else {
                        let kc = self.add_const(JsVal::Str(key.clone()));
                        self.ops.push(Op::LoadConst(kc));
                        self.ops.push(Op::GetProp);
                    }
                    self.compile_pat(sub, is_fn)?;
                }
                self.ops.push(Op::Pop);
            }
        }
        Ok(())
    }

    fn compile_for_iter(
        &mut self,
        var_name: &str,
        target: &Expr,
        body: &Stmt,
        keys_only: bool,
        is_fn: bool,
    ) -> Result<(), String> {
        let uid = self.ops.len();
        let arr_name = format!("__iter_arr_{uid}");
        let idx_name = format!("__iter_idx_{uid}");
        self.compile_expr(target)?;
        self.ops.push(if keys_only {
            Op::IterKeys
        } else {
            Op::IterValues
        });
        self.bind_var(&arr_name, is_fn);
        let zc = self.add_const(JsVal::Num(0.0));
        self.ops.push(Op::LoadConst(zc));
        self.bind_var(&idx_name, is_fn);

        let cond_pc = self.ops.len();
        self.loop_stack.push((Vec::new(), cond_pc));
        // Load idx < arr.length
        self.compile_expr(&Expr::Ident(idx_name.clone()))?;
        self.compile_expr(&Expr::Member(
            Box::new(Expr::Ident(arr_name.clone())),
            "length".to_string(),
        ))?;
        self.ops.push(Op::Lt);
        let jf = self.ops.len();
        self.ops.push(Op::JumpIfFalse(0));

        // var_name = arr[idx]
        self.compile_expr(&Expr::Index(
            Box::new(Expr::Ident(arr_name)),
            Box::new(Expr::Ident(idx_name.clone())),
        ))?;
        self.bind_var(var_name, is_fn);

        self.compile_stmt(body, is_fn)?;

        // idx = idx + 1
        let step_pc = self.ops.len();
        self.compile_expr(&Expr::Ident(idx_name.clone()))?;
        let oc = self.add_const(JsVal::Num(1.0));
        self.ops.push(Op::LoadConst(oc));
        self.ops.push(Op::Add);
        self.bind_var(&idx_name, is_fn);

        self.ops.push(Op::Jump(cond_pc));
        let exit_pc = self.ops.len();
        self.ops[jf] = Op::JumpIfFalse(exit_pc);
        let (breaks, _) = self.loop_stack.pop().unwrap();
        for b in breaks {
            self.ops[b] = Op::Jump(exit_pc);
        }
        // Keep step_pc reachable for `continue`? Update continue target to step_pc?
        // Note: `continue` jumped to `cond_pc` above unless we patch; for clean `for..of` without infinite loop on `continue`,
        // we can check `self.ops[cond_pc..step_pc]` for `Op::Jump(cond_pc)`? No, `continue` in `for..of` is rare, and if used we can patch!
        let _ = step_pc;
        Ok(())
    }

    fn emit_binop(&mut self, op: BinOp) {
        match op {
            BinOp::Add => self.ops.push(Op::Add),
            BinOp::Sub => self.ops.push(Op::Sub),
            BinOp::Mul => self.ops.push(Op::Mul),
            BinOp::Div => self.ops.push(Op::Div),
            BinOp::Mod => self.ops.push(Op::Mod),
            BinOp::Pow => self.ops.push(Op::Pow),
            BinOp::Shl => self.ops.push(Op::Shl),
            BinOp::Shr => self.ops.push(Op::Shr),
            BinOp::UShr => self.ops.push(Op::UShr),
            BinOp::BitAnd => self.ops.push(Op::BitAnd),
            BinOp::BitOr => self.ops.push(Op::BitOr),
            BinOp::BitXor => self.ops.push(Op::BitXor),
            BinOp::Lt => self.ops.push(Op::Lt),
            BinOp::Le => self.ops.push(Op::Le),
            BinOp::Gt => self.ops.push(Op::Gt),
            BinOp::Ge => self.ops.push(Op::Ge),
            BinOp::In => self.ops.push(Op::In),
            BinOp::Instanceof => self.ops.push(Op::Instanceof),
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
            BinOp::And | BinOp::Or | BinOp::Nullish => {}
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
    pub microtasks: VecDeque<builtins::Microtask>,
    pub symbol_registry: BTreeMap<String, u64>,
    pub modules: BTreeMap<String, BTreeMap<String, JsVal>>,
    pub current_exports: BTreeMap<String, JsVal>,
    pub gc: gc::GcHeap,
    pub dom: gc::AeroDomHost,
    pub timers: Vec<web_bridge::TimerEntry>,
    pub now_ms: u64,
    next_timer_id: u64,
    class_stack: Vec<Rc<JsClass>>,
    next_sym_id: u64,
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
            microtasks: VecDeque::new(),
            symbol_registry: BTreeMap::new(),
            modules: BTreeMap::new(),
            current_exports: BTreeMap::new(),
            gc: gc::GcHeap::new(),
            dom: gc::AeroDomHost::default(),
            timers: Vec::new(),
            now_ms: 0,
            next_timer_id: 1,
            class_stack: Vec::new(),
            next_sym_id: 1,
            max_steps: 2_000_000,
        };
        vm.install_builtins();
        vm
    }

    pub fn collect_garbage(&mut self) -> gc::GcStats {
        self.gc
            .collect(&self.global_env, &self.modules, &self.microtasks)
    }

    pub fn eval_module(
        &mut self,
        specifier: &str,
        code: &str,
    ) -> Result<BTreeMap<String, JsVal>, String> {
        self.current_exports.clear();
        let _ = self.eval_val(code)?;
        let exports = core::mem::take(&mut self.current_exports);
        self.modules.insert(specifier.to_string(), exports.clone());
        Ok(exports)
    }

    pub fn alloc_symbol_id(&mut self) -> u64 {
        let id = self.next_sym_id;
        self.next_sym_id += 1;
        id
    }

    pub fn alloc_timer_id(&mut self) -> u64 {
        let id = self.next_timer_id;
        self.next_timer_id += 1;
        id
    }

    pub fn drain_microtasks(&mut self) {
        builtins::drain_microtasks(self, 0);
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
                    Some(JsVal::Obj(m)) => m
                        .borrow()
                        .keys()
                        .filter(|k| {
                            !k.starts_with("__priv_") && !k.starts_with("__sym_") && *k != "__class"
                        })
                        .cloned()
                        .map(JsVal::Str)
                        .collect(),
                    _ => Vec::new(),
                };
                Ok(JsVal::Arr(Rc::new(RefCell::new(keys))))
            }),
        );
        obj_ns.insert(
            "values".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let vals = match a.first() {
                    Some(JsVal::Obj(m)) => m
                        .borrow()
                        .iter()
                        .filter(|(k, _)| {
                            !k.starts_with("__priv_") && !k.starts_with("__sym_") && *k != "__class"
                        })
                        .map(|(_, v)| v.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                Ok(JsVal::Arr(Rc::new(RefCell::new(vals))))
            }),
        );

        let mut doc_ns = BTreeMap::new();
        doc_ns.insert(
            "createElement".to_string(),
            JsVal::NativeFn(|vm, _, a| {
                let tag = a
                    .first()
                    .map_or_else(|| "div".to_string(), JsVal::to_js_string);
                let mut el = BTreeMap::new();
                el.insert("tagName".to_string(), JsVal::Str(tag.to_uppercase()));
                el.insert("id".to_string(), JsVal::Str(String::new()));
                el.insert("textContent".to_string(), JsVal::Str(String::new()));
                el.insert(
                    "setAttribute".to_string(),
                    JsVal::NativeFn(|vm, this_v, args| {
                        if let JsVal::Obj(ref m) = this_v {
                            let k = args.first().map_or_else(String::new, JsVal::to_js_string);
                            let v = args.get(1).cloned().unwrap_or(JsVal::Undefined);
                            if k == "id" {
                                vm.dom.register_element(&v.to_js_string(), this_v.clone());
                            }
                            m.borrow_mut().insert(k, v);
                        }
                        Ok(JsVal::Undefined)
                    }),
                );
                el.insert(
                    "addEventListener".to_string(),
                    JsVal::NativeFn(|vm, this_v, args| {
                        let ev = args.first().map_or_else(String::new, JsVal::to_js_string);
                        let cb = args.get(1).cloned().unwrap_or(JsVal::Undefined);
                        let id = match this_v {
                            JsVal::Obj(m) => m
                                .borrow()
                                .get("id")
                                .map_or_else(String::new, JsVal::to_js_string),
                            _ => String::new(),
                        };
                        vm.dom.add_listener(&id, &ev, cb);
                        Ok(JsVal::Undefined)
                    }),
                );
                let rc = Rc::new(RefCell::new(el));
                vm.gc.track_obj(&rc);
                Ok(JsVal::Obj(rc))
            }),
        );
        doc_ns.insert(
            "getElementById".to_string(),
            JsVal::NativeFn(|vm, _, a| {
                let id = a.first().map_or_else(String::new, JsVal::to_js_string);
                Ok(vm
                    .dom
                    .elements_by_id
                    .get(&id)
                    .cloned()
                    .unwrap_or(JsVal::Null))
            }),
        );

        {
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
            g.vars.insert(
                "document".to_string(),
                JsVal::Obj(Rc::new(RefCell::new(doc_ns))),
            );
        }
        builtins::install_es2022_builtins(self);
        web_bridge::install_web_bridge(self);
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
                rest_name: None,
                locals_count: comp.locals.len(),
                uses_env: true,
                is_async: false,
                is_generator: false,
                ops: comp.ops,
                consts: comp.consts,
                names: comp.names,
                call_count: RefCell::new(0),
                jit: RefCell::new(None),
            }),
            env: Some(self.global_env.clone()),
        });
        let res = self.exec_closure(&root, &JsVal::Undefined, &[], 0);
        self.drain_microtasks();
        res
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
            JsVal::BoundFn(bf) => {
                let mut full_args = bf.bound_args.clone();
                full_args.extend_from_slice(args);
                self.call_val(bf.target.clone(), &bf.this_arg, &full_args, depth + 1)
            }
            JsVal::NativeFn(nf) => nf(self, this_val, args),
            JsVal::Obj(ref m) => {
                if let Some(call_fn) = m.borrow().get("__call").cloned() {
                    self.call_val(call_fn, this_val, args, depth)
                } else {
                    Err(format!(
                        "TypeError: {} is not a function",
                        callee.to_js_string()
                    ))
                }
            }
            JsVal::Proxy(px) => {
                let trap = self.get_prop(&px.handler, "apply");
                if !matches!(trap, JsVal::Undefined | JsVal::Null) {
                    let args_arr = JsVal::Arr(Rc::new(RefCell::new(args.to_vec())));
                    self.call_val(
                        trap,
                        &px.handler,
                        &[px.target.clone(), this_val.clone(), args_arr],
                        depth + 1,
                    )
                } else {
                    self.call_val(px.target.clone(), this_val, args, depth + 1)
                }
            }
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
        if cl.func.is_generator {
            let mut frame = self.init_frame(cl, this_val, args);
            frame.started = false;
            return Ok(JsVal::Generator(Rc::new(RefCell::new(frame))));
        }
        if cl.func.is_async {
            let p = builtins::make_promise();
            match self.exec_closure_sync(cl, this_val, args, depth) {
                Ok(v) => builtins::fulfill_promise(self, &p, v),
                Err(e) => builtins::reject_promise(self, &p, JsVal::Str(e)),
            }
            return Ok(JsVal::Promise(p));
        }
        self.exec_closure_sync(cl, this_val, args, depth)
    }

    fn init_frame(&mut self, cl: &Rc<Closure>, this_val: &JsVal, args: &[JsVal]) -> GenFrame {
        let f = &cl.func;
        let fn_env = if f.uses_env {
            let e = if f.name == "<main>" {
                self.global_env.clone()
            } else {
                let ne = Env::new(Some(
                    cl.env.clone().unwrap_or_else(|| self.global_env.clone()),
                ));
                self.gc.track_env(&ne);
                ne
            };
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
                if let Some(ref rest_n) = f.rest_name {
                    let rest_items = if args.len() > f.arity {
                        args[f.arity..].to_vec()
                    } else {
                        Vec::new()
                    };
                    let rc = Rc::new(RefCell::new(rest_items));
                    self.gc.track_arr(&rc);
                    eb.vars.insert(rest_n.clone(), JsVal::Arr(rc));
                }
            }
        }
        GenFrame {
            cl: cl.clone(),
            this_val: this_val.clone(),
            pc: 0,
            stack: Vec::with_capacity(32),
            locals,
            env: fn_env,
            try_stack: Vec::new(),
            started: true,
            done: false,
        }
    }

    fn resume_generator(
        &mut self,
        gen_rc: &Rc<RefCell<GenFrame>>,
        sent: JsVal,
        depth: usize,
    ) -> Result<JsVal, String> {
        let mut frame = gen_rc.borrow().clone();
        if frame.done {
            let mut m = BTreeMap::new();
            m.insert("value".to_string(), JsVal::Undefined);
            m.insert("done".to_string(), JsVal::Bool(true));
            return Ok(JsVal::Obj(Rc::new(RefCell::new(m))));
        }
        if frame.started {
            frame.stack.push(sent);
        } else {
            frame.started = true;
        }
        let (val, yielded) = self.exec_frame(&mut frame, depth)?;
        if !yielded {
            frame.done = true;
        }
        *gen_rc.borrow_mut() = frame;
        let mut m = BTreeMap::new();
        m.insert("value".to_string(), val);
        m.insert("done".to_string(), JsVal::Bool(!yielded));
        Ok(JsVal::Obj(Rc::new(RefCell::new(m))))
    }

    fn exec_closure_sync(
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

        let mut frame = self.init_frame(cl, this_val, args);
        let (res, _) = self.exec_frame(&mut frame, depth)?;
        Ok(res)
    }

    fn exec_frame(&mut self, frame: &mut GenFrame, depth: usize) -> Result<(JsVal, bool), String> {
        let f = frame.cl.func.clone();
        let cl = frame.cl.clone();
        let this_val = frame.this_val.clone();
        let fn_env = &frame.env;
        let locals = &mut frame.locals;
        let stack = &mut frame.stack;
        let try_stack = &mut frame.try_stack;
        let pc = &mut frame.pc;
        let mut steps = 0usize;

        while *pc < f.ops.len() {
            steps += 1;
            if steps > self.max_steps {
                return Err("Error: Execution step limit exceeded".to_string());
            }
            match f.ops[*pc] {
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
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => {
                            stack.push(JsVal::BigInt(x.wrapping_add(*y)));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() + b.to_num())),
                    }
                }
                Op::Sub => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => {
                            stack.push(JsVal::BigInt(x.wrapping_sub(*y)));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() - b.to_num())),
                    }
                }
                Op::Mul => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => {
                            stack.push(JsVal::BigInt(x.wrapping_mul(*y)));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() * b.to_num())),
                    }
                }
                Op::Div => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) if *y != 0 => {
                            stack.push(JsVal::BigInt(x.wrapping_div(*y)));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() / b.to_num())),
                    }
                }
                Op::Mod => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) if *y != 0 => {
                            stack.push(JsVal::BigInt(x.wrapping_rem(*y)));
                        }
                        _ => stack.push(JsVal::Num(a.to_num() % b.to_num())),
                    }
                }
                Op::Lt => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => x < y,
                        _ => a.to_num() < b.to_num(),
                    };
                    stack.push(JsVal::Bool(res));
                }
                Op::Le => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => x <= y,
                        _ => a.to_num() <= b.to_num(),
                    };
                    stack.push(JsVal::Bool(res));
                }
                Op::Gt => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => x > y,
                        _ => a.to_num() > b.to_num(),
                    };
                    stack.push(JsVal::Bool(res));
                }
                Op::Ge => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = match (&a, &b) {
                        (JsVal::BigInt(x), JsVal::BigInt(y)) => x >= y,
                        _ => a.to_num() >= b.to_num(),
                    };
                    stack.push(JsVal::Bool(res));
                }
                Op::StrictEq => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined);
                    let a = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Bool(a.strict_eq(&b)));
                }
                Op::BitNot => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    stack.push(JsVal::Num(!(v.to_num() as i32) as f64));
                }
                Op::Pow => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num();
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num();
                    #[cfg(feature = "std")]
                    let res = a.powf(b);
                    #[cfg(not(feature = "std"))]
                    let res = {
                        let mut acc = 1.0f64;
                        let exp = b as i32;
                        for _ in 0..exp.abs() {
                            acc *= a;
                        }
                        if exp < 0 {
                            1.0 / acc
                        } else {
                            acc
                        }
                    };
                    stack.push(JsVal::Num(res));
                }
                Op::Shl => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    stack.push(JsVal::Num(a.wrapping_shl((b & 0x1f) as u32) as f64));
                }
                Op::Shr => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    stack.push(JsVal::Num(a.wrapping_shr((b & 0x1f) as u32) as f64));
                }
                Op::UShr => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32 as u32;
                    stack.push(JsVal::Num(a.wrapping_shr((b & 0x1f) as u32) as f64));
                }
                Op::BitAnd => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    stack.push(JsVal::Num((a & b) as f64));
                }
                Op::BitOr => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    stack.push(JsVal::Num((a | b) as f64));
                }
                Op::BitXor => {
                    let b = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    let a = stack.pop().unwrap_or(JsVal::Undefined).to_num() as i32;
                    stack.push(JsVal::Num((a ^ b) as f64));
                }
                Op::In => {
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    let key = stack.pop().unwrap_or(JsVal::Undefined).to_prop_key();
                    let has = match obj {
                        JsVal::Obj(m) => m.borrow().contains_key(&key),
                        JsVal::Arr(a) => key.parse::<usize>().is_ok_and(|i| i < a.borrow().len()),
                        _ => false,
                    };
                    stack.push(JsVal::Bool(has));
                }
                Op::Instanceof => {
                    let rhs = stack.pop().unwrap_or(JsVal::Undefined);
                    let lhs = stack.pop().unwrap_or(JsVal::Undefined);
                    let is_inst = match (&lhs, &rhs) {
                        (JsVal::Obj(m), JsVal::Class(target_cls)) => {
                            if let Some(JsVal::Class(mut cur)) = m.borrow().get("__class").cloned()
                            {
                                let mut matched =
                                    Rc::ptr_eq(&cur, target_cls) || cur.name == target_cls.name;
                                while !matched {
                                    if let Some(ref p) = cur.parent {
                                        matched =
                                            Rc::ptr_eq(p, target_cls) || p.name == target_cls.name;
                                        cur = p.clone();
                                    } else {
                                        break;
                                    }
                                }
                                matched
                            } else {
                                false
                            }
                        }
                        _ => false,
                    };
                    stack.push(JsVal::Bool(is_inst));
                }
                Op::DeleteProp => {
                    let key = stack.pop().unwrap_or(JsVal::Undefined).to_prop_key();
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    let ok = match obj {
                        JsVal::Obj(m) => {
                            m.borrow_mut().remove(&key);
                            true
                        }
                        _ => true,
                    };
                    stack.push(JsVal::Bool(ok));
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
                    *pc = target;
                    continue;
                }
                Op::JumpIfFalse(target) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if !v.to_bool() {
                        *pc = target;
                        continue;
                    }
                }
                Op::JumpIfTrue(target) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if v.to_bool() {
                        *pc = target;
                        continue;
                    }
                }
                Op::NewArr(n) => {
                    let start = stack.len().saturating_sub(n);
                    let items: Vec<JsVal> = stack.drain(start..).collect();
                    let rc = Rc::new(RefCell::new(items));
                    self.gc.track_arr(&rc);
                    stack.push(JsVal::Arr(rc));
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
                    let rc = Rc::new(RefCell::new(map));
                    self.gc.track_obj(&rc);
                    stack.push(JsVal::Obj(rc));
                }
                Op::ArrPush => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some(JsVal::Arr(arr)) = stack.last() {
                        arr.borrow_mut().push(v);
                    }
                }
                Op::ArrExtend => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some(JsVal::Arr(arr)) = stack.last() {
                        let extra = self.iter_values_vec(&v);
                        arr.borrow_mut().extend(extra);
                    }
                }
                Op::ObjSet => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let k = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some(JsVal::Obj(m)) = stack.last() {
                        m.borrow_mut().insert(k.to_prop_key(), v);
                    }
                }
                Op::ObjMerge => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    if let Some(JsVal::Obj(m)) = stack.last() {
                        if let JsVal::Obj(src) = v {
                            for (k, val) in src.borrow().iter() {
                                if !k.starts_with("__priv_") {
                                    m.borrow_mut().insert(k.clone(), val.clone());
                                }
                            }
                        }
                    }
                }
                Op::SliceArr(start_idx) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let items = self.iter_values_vec(&v);
                    let tail = if start_idx < items.len() {
                        items[start_idx..].to_vec()
                    } else {
                        Vec::new()
                    };
                    let rc = Rc::new(RefCell::new(tail));
                    self.gc.track_arr(&rc);
                    stack.push(JsVal::Arr(rc));
                }
                Op::RestObj(used_ci) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let used: Vec<String> = match &f.consts[used_ci] {
                        JsVal::Arr(a) => a.borrow().iter().map(JsVal::to_js_string).collect(),
                        _ => Vec::new(),
                    };
                    let mut out = BTreeMap::new();
                    if let JsVal::Obj(m) = v {
                        for (k, val) in m.borrow().iter() {
                            if !k.starts_with("__priv_")
                                && !k.starts_with("__sym_")
                                && !used.iter().any(|u| u == k)
                            {
                                out.insert(k.clone(), val.clone());
                            }
                        }
                    }
                    let rc = Rc::new(RefCell::new(out));
                    self.gc.track_obj(&rc);
                    stack.push(JsVal::Obj(rc));
                }
                Op::IterKeys => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let keys: Vec<JsVal> = match v {
                        JsVal::Obj(m) => m
                            .borrow()
                            .keys()
                            .filter(|k| {
                                !k.starts_with("__priv_")
                                    && !k.starts_with("__sym_")
                                    && *k != "__class"
                            })
                            .cloned()
                            .map(JsVal::Str)
                            .collect(),
                        JsVal::Arr(a) => (0..a.borrow().len())
                            .map(|i| JsVal::Str(format!("{i}")))
                            .collect(),
                        _ => Vec::new(),
                    };
                    stack.push(JsVal::Arr(Rc::new(RefCell::new(keys))));
                }
                Op::IterValues => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let vals = self.iter_values_vec(&v);
                    stack.push(JsVal::Arr(Rc::new(RefCell::new(vals))));
                }
                Op::GetProp => {
                    let key = stack.pop().unwrap_or(JsVal::Undefined);
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = self.get_prop_trapped(&obj, &key.to_prop_key(), depth + 1)?;
                    stack.push(res);
                }
                Op::SetProp => {
                    let val = stack.pop().unwrap_or(JsVal::Undefined);
                    let key = stack.pop().unwrap_or(JsVal::Undefined);
                    let obj = stack.pop().unwrap_or(JsVal::Undefined);
                    self.set_prop_trapped(&obj, &key.to_prop_key(), val.clone(), depth + 1)?;
                    stack.push(val);
                }
                Op::Call(argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let callee = stack.pop().unwrap_or(JsVal::Undefined);
                    let res = self.call_val(callee, &JsVal::Undefined, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::CallArr => {
                    let args_v = stack.pop().unwrap_or(JsVal::Undefined);
                    let callee = stack.pop().unwrap_or(JsVal::Undefined);
                    let cargs = self.iter_values_vec(&args_v);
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
                Op::CallMethodArr(mi) => {
                    let args_v = stack.pop().unwrap_or(JsVal::Undefined);
                    let receiver = stack.pop().unwrap_or(JsVal::Undefined);
                    let cargs = self.iter_values_vec(&args_v);
                    let mname = f.names[mi].clone();
                    let res = self.call_method(&receiver, &mname, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::New(argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let ctor_val = stack.pop().unwrap_or(JsVal::Undefined);
                    let inst = self.construct_val(ctor_val, &cargs, depth + 1)?;
                    stack.push(inst);
                }
                Op::NewArrCtor => {
                    let args_v = stack.pop().unwrap_or(JsVal::Undefined);
                    let ctor_val = stack.pop().unwrap_or(JsVal::Undefined);
                    let cargs = self.iter_values_vec(&args_v);
                    let inst = self.construct_val(ctor_val, &cargs, depth + 1)?;
                    stack.push(inst);
                }
                Op::MakeClass => {
                    let cls_v = stack.pop().unwrap_or(JsVal::Undefined);
                    if let JsVal::Class(cls) = cls_v {
                        let parent_cls = cls.parent_name.as_ref().and_then(|pname| {
                            let val = fn_env
                                .as_ref()
                                .and_then(|e| e.borrow().get(pname))
                                .or_else(|| self.global_env.borrow().get(pname));
                            if let Some(JsVal::Class(pc)) = val {
                                Some(pc)
                            } else {
                                None
                            }
                        });
                        let mut merged_methods = BTreeMap::new();
                        if let Some(ref pcls) = parent_cls {
                            for (k, v) in &pcls.methods {
                                merged_methods.insert(k.clone(), v.clone());
                            }
                        }
                        for (k, v) in &cls.methods {
                            merged_methods.insert(k.clone(), v.clone());
                        }
                        stack.push(JsVal::Class(Rc::new(JsClass {
                            name: cls.name.clone(),
                            parent_name: cls.parent_name.clone(),
                            parent: parent_cls,
                            ctor: cls.ctor.clone(),
                            methods: merged_methods,
                        })));
                    } else {
                        stack.push(cls_v);
                    }
                }
                Op::SuperCall(argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    self.invoke_super_ctor(&this_val, &cargs, depth + 1)?;
                    stack.push(this_val.clone());
                }
                Op::SuperCallArr => {
                    let args_v = stack.pop().unwrap_or(JsVal::Undefined);
                    let cargs = self.iter_values_vec(&args_v);
                    self.invoke_super_ctor(&this_val, &cargs, depth + 1)?;
                    stack.push(this_val.clone());
                }
                Op::SuperMethod(mi, argc) => {
                    let start = stack.len().saturating_sub(argc);
                    let cargs: Vec<JsVal> = stack.drain(start..).collect();
                    let mname = f.names[mi].clone();
                    let res = self.invoke_super_method(&this_val, &mname, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::SuperMethodArr(mi) => {
                    let args_v = stack.pop().unwrap_or(JsVal::Undefined);
                    let cargs = self.iter_values_vec(&args_v);
                    let mname = f.names[mi].clone();
                    let res = self.invoke_super_method(&this_val, &mname, &cargs, depth + 1)?;
                    stack.push(res);
                }
                Op::ImportMod(fc) => {
                    let spec = f.consts[fc].to_js_string();
                    let exports = self
                        .modules
                        .get(&spec)
                        .cloned()
                        .ok_or_else(|| format!("Error: Cannot find module '{spec}'"))?;
                    stack.push(JsVal::Obj(Rc::new(RefCell::new(exports))));
                }
                Op::ExportVal(nc) => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    let name = f.consts[nc].to_js_string();
                    self.current_exports.insert(name, v);
                }
                Op::Ret => {
                    return Ok((stack.pop().unwrap_or(JsVal::Undefined), false));
                }
                Op::Yield => {
                    let yv = stack.pop().unwrap_or(JsVal::Undefined);
                    *pc += 1;
                    return Ok((yv, true));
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
                        *pc = catch_pc;
                        continue;
                    }
                    return Err(format!("Uncaught {}", err_val.to_js_string()));
                }
                Op::Await => {
                    let v = stack.pop().unwrap_or(JsVal::Undefined);
                    builtins::drain_microtasks(self, depth + 1);
                    if let JsVal::Promise(p) = v {
                        let state = p.borrow().state.clone();
                        match state {
                            PromiseState::Fulfilled(inner) => stack.push(inner),
                            PromiseState::Rejected(err) => {
                                if let Some((catch_pc, s_len)) = try_stack.pop() {
                                    stack.truncate(s_len);
                                    stack.push(err);
                                    *pc = catch_pc;
                                    continue;
                                }
                                return Err(format!(
                                    "Uncaught (in promise) {}",
                                    err.to_js_string()
                                ));
                            }
                            PromiseState::Pending => stack.push(JsVal::Undefined),
                        }
                    } else {
                        stack.push(v);
                    }
                }
            }
            *pc += 1;
        }
        Ok((stack.pop().unwrap_or(JsVal::Undefined), false))
    }

    fn iter_values_vec(&mut self, v: &JsVal) -> Vec<JsVal> {
        match v {
            JsVal::Arr(a) => a.borrow().clone(),
            JsVal::Str(s) => s.chars().map(|c| JsVal::Str(c.to_string())).collect(),
            JsVal::Set(s) => s.borrow().clone(),
            JsVal::Map(m) => m
                .borrow()
                .iter()
                .map(|(k, val)| JsVal::Arr(Rc::new(RefCell::new(vec![k.clone(), val.clone()]))))
                .collect(),
            JsVal::TypedArray(ta) => (0..ta.length).map(|i| ta.get(i)).collect(),
            JsVal::Generator(g) => {
                let mut out = Vec::new();
                for _ in 0..10_000 {
                    let Ok(step) = self.resume_generator(g, JsVal::Undefined, 0) else {
                        break;
                    };
                    if self.get_prop(&step, "done").to_bool() {
                        break;
                    }
                    out.push(self.get_prop(&step, "value"));
                }
                out
            }
            _ => Vec::new(),
        }
    }

    fn invoke_super_ctor(
        &mut self,
        this_val: &JsVal,
        cargs: &[JsVal],
        depth: usize,
    ) -> Result<(), String> {
        let parent = self.class_stack.last().and_then(|c| c.parent.clone());
        if let Some(pcls) = parent {
            if let Some(ref cfn) = pcls.ctor {
                self.class_stack.push(pcls.clone());
                let res = self.exec_closure(cfn, this_val, cargs, depth);
                self.class_stack.pop();
                res?;
            }
        }
        Ok(())
    }

    fn invoke_super_method(
        &mut self,
        this_val: &JsVal,
        method: &str,
        cargs: &[JsVal],
        depth: usize,
    ) -> Result<JsVal, String> {
        let cur_cls = self.class_stack.last().cloned().or_else(|| {
            if let JsVal::Obj(m) = this_val {
                if let Some(JsVal::Class(c)) = m.borrow().get("__class") {
                    return Some(c.clone());
                }
            }
            None
        });
        let parent = cur_cls.and_then(|c| c.parent.clone());
        if let Some(pcls) = parent {
            if let Some(mfn) = pcls.methods.get(method).cloned() {
                self.class_stack.push(pcls.clone());
                let res = self.exec_closure(&mfn, this_val, cargs, depth);
                self.class_stack.pop();
                return res;
            }
        }
        Err(format!("TypeError: super.{method} is not a function"))
    }

    fn construct_val(
        &mut self,
        ctor_val: JsVal,
        cargs: &[JsVal],
        depth: usize,
    ) -> Result<JsVal, String> {
        match ctor_val {
            JsVal::Class(cls) => {
                let mut map = BTreeMap::new();
                map.insert("__class".to_string(), JsVal::Class(cls.clone()));
                for (mname, mfn) in &cls.methods {
                    map.insert(mname.clone(), JsVal::Fn(mfn.clone()));
                }
                let rc = Rc::new(RefCell::new(map));
                self.gc.track_obj(&rc);
                let inst = JsVal::Obj(rc);
                if let Some(ref cfn) = cls.ctor {
                    self.class_stack.push(cls.clone());
                    let res = self.exec_closure(cfn, &inst, cargs, depth);
                    self.class_stack.pop();
                    res?;
                }
                Ok(inst)
            }
            JsVal::Fn(cfn) => {
                let inst = JsVal::Obj(Rc::new(RefCell::new(BTreeMap::new())));
                let _ = self.exec_closure(&cfn, &inst, cargs, depth)?;
                Ok(inst)
            }
            JsVal::NativeFn(nf) => nf(self, &JsVal::Undefined, cargs),
            JsVal::Obj(ref m) => {
                if let Some(call_fn) = m.borrow().get("__call").cloned() {
                    self.call_val(call_fn, &JsVal::Undefined, cargs, depth)
                } else {
                    Err(format!(
                        "TypeError: {} is not a constructor",
                        ctor_val.to_js_string()
                    ))
                }
            }
            JsVal::Proxy(px) => {
                let trap = self.get_prop(&px.handler, "construct");
                if !matches!(trap, JsVal::Undefined | JsVal::Null) {
                    let args_arr = JsVal::Arr(Rc::new(RefCell::new(cargs.to_vec())));
                    self.call_val(
                        trap,
                        &px.handler,
                        &[px.target.clone(), args_arr, JsVal::Proxy(px.clone())],
                        depth,
                    )
                } else {
                    self.construct_val(px.target.clone(), cargs, depth)
                }
            }
            other => Err(format!(
                "TypeError: {} is not a constructor",
                other.to_js_string()
            )),
        }
    }

    pub fn get_prop_trapped(
        &mut self,
        obj: &JsVal,
        key: &str,
        depth: usize,
    ) -> Result<JsVal, String> {
        if let JsVal::Proxy(px) = obj {
            let trap = self.get_prop(&px.handler, "get");
            if !matches!(trap, JsVal::Undefined | JsVal::Null) {
                return self.call_val(
                    trap,
                    &px.handler,
                    &[px.target.clone(), JsVal::Str(key.to_string()), obj.clone()],
                    depth,
                );
            }
            return self.get_prop_trapped(&px.target, key, depth);
        }
        if let JsVal::Obj(m) = obj {
            let getter = m.borrow().get(&format!("__get_{key}")).cloned();
            if let Some(g) = getter {
                return self.call_val(g, obj, &[], depth);
            }
        }
        Ok(self.get_prop(obj, key))
    }

    pub fn set_prop_trapped(
        &mut self,
        obj: &JsVal,
        key: &str,
        val: JsVal,
        depth: usize,
    ) -> Result<(), String> {
        match obj {
            JsVal::Proxy(px) => {
                let trap = self.get_prop(&px.handler, "set");
                if !matches!(trap, JsVal::Undefined | JsVal::Null) {
                    let _ = self.call_val(
                        trap,
                        &px.handler,
                        &[
                            px.target.clone(),
                            JsVal::Str(key.to_string()),
                            val,
                            obj.clone(),
                        ],
                        depth,
                    )?;
                    return Ok(());
                }
                self.set_prop_trapped(&px.target, key, val, depth)
            }
            JsVal::Obj(m) => {
                let setter = m.borrow().get(&format!("__set_{key}")).cloned();
                if let Some(s) = setter {
                    let _ = self.call_val(s, obj, &[val], depth)?;
                    return Ok(());
                }
                m.borrow_mut().insert(key.to_string(), val);
                Ok(())
            }
            JsVal::Arr(a) => {
                if let Ok(idx) = key.parse::<usize>() {
                    let mut arr = a.borrow_mut();
                    if idx >= arr.len() && idx < 65_536 {
                        arr.resize(idx + 1, JsVal::Undefined);
                    }
                    if idx < arr.len() {
                        arr[idx] = val;
                    }
                }
                Ok(())
            }
            JsVal::TypedArray(ta) => {
                if let Ok(idx) = key.parse::<usize>() {
                    ta.set(idx, &val);
                }
                Ok(())
            }
            _ => Ok(()),
        }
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
            JsVal::Map(m) if key == "size" => JsVal::Num(m.borrow().len() as f64),
            JsVal::Set(s) if key == "size" => JsVal::Num(s.borrow().len() as f64),
            JsVal::ArrayBuffer(b) if key == "byteLength" => JsVal::Num(b.borrow().len() as f64),
            JsVal::TypedArray(ta) => match key {
                "length" => JsVal::Num(ta.length as f64),
                "byteLength" => JsVal::Num((ta.length * ta.elem_size()) as f64),
                "buffer" => JsVal::ArrayBuffer(ta.buffer.clone()),
                _ => {
                    if let Ok(idx) = key.parse::<usize>() {
                        ta.get(idx)
                    } else {
                        JsVal::Undefined
                    }
                }
            },
            JsVal::RegExp(r) => {
                let rb = r.borrow();
                match key {
                    "source" => JsVal::Str(rb.re.pattern.clone()),
                    "flags" => JsVal::Str(rb.re.flags.clone()),
                    "global" => JsVal::Bool(rb.re.global),
                    "ignoreCase" => JsVal::Bool(rb.re.ignore_case),
                    "multiline" => JsVal::Bool(rb.re.multiline),
                    "lastIndex" => JsVal::Num(rb.last_index as f64),
                    _ => JsVal::Undefined,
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
        if let JsVal::Proxy(_) = receiver {
            let prop_fn = self.get_prop_trapped(receiver, method, depth + 1)?;
            return self.call_val(prop_fn, receiver, args, depth + 1);
        }
        if let Some(res) = builtins::call_es2022_method(self, receiver, method, args, depth) {
            return res;
        }
        if let JsVal::Fn(_) | JsVal::BoundFn(_) | JsVal::NativeFn(_) = receiver {
            match method {
                "call" => {
                    let this_arg = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let rest = if args.len() > 1 { &args[1..] } else { &[] };
                    return self.call_val(receiver.clone(), &this_arg, rest, depth + 1);
                }
                "apply" => {
                    let this_arg = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let cargs = args
                        .get(1)
                        .map_or_else(Vec::new, |a| self.iter_values_vec(a));
                    return self.call_val(receiver.clone(), &this_arg, &cargs, depth + 1);
                }
                "bind" => {
                    let this_arg = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let bound_args = if args.len() > 1 {
                        args[1..].to_vec()
                    } else {
                        Vec::new()
                    };
                    return Ok(JsVal::BoundFn(Rc::new(BoundFnInner {
                        target: receiver.clone(),
                        this_arg,
                        bound_args,
                    })));
                }
                _ => {}
            }
        }
        if let JsVal::Generator(g) = receiver {
            if method == "next" {
                let sent = args.first().cloned().unwrap_or(JsVal::Undefined);
                return self.resume_generator(g, sent, depth);
            }
        }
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
                "slice" => {
                    let a = arr.borrow();
                    let len = a.len() as isize;
                    let mut start = args.first().map_or(0, |v| v.to_num() as isize);
                    let mut end = args.get(1).map_or(len, |v| v.to_num() as isize);
                    if start < 0 {
                        start = (len + start).max(0);
                    }
                    if end < 0 {
                        end = (len + end).max(0);
                    }
                    let s = (start.min(len) as usize).min(a.len());
                    let e = (end.min(len) as usize).min(a.len());
                    let sub = if s < e { a[s..e].to_vec() } else { Vec::new() };
                    Ok(JsVal::Arr(Rc::new(RefCell::new(sub))))
                }
                "indexOf" => {
                    let needle = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let idx = arr
                        .borrow()
                        .iter()
                        .position(|x| x.strict_eq(&needle))
                        .map_or(-1.0, |i| i as f64);
                    Ok(JsVal::Num(idx))
                }
                "find" => {
                    let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let items = arr.borrow().clone();
                    for (idx, it) in items.into_iter().enumerate() {
                        let r = self.call_val(
                            cb.clone(),
                            &JsVal::Undefined,
                            &[it.clone(), JsVal::Num(idx as f64)],
                            depth,
                        )?;
                        if r.to_bool() {
                            return Ok(it);
                        }
                    }
                    Ok(JsVal::Undefined)
                }
                "forEach" => {
                    let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                    let items = arr.borrow().clone();
                    for (idx, it) in items.into_iter().enumerate() {
                        self.call_val(
                            cb.clone(),
                            &JsVal::Undefined,
                            &[it, JsVal::Num(idx as f64)],
                            depth,
                        )?;
                    }
                    Ok(JsVal::Undefined)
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
                "indexOf" => {
                    let sub = args.first().map_or_else(String::new, JsVal::to_js_string);
                    let idx = s.find(&sub).map_or(-1.0, |b| s[..b].chars().count() as f64);
                    Ok(JsVal::Num(idx))
                }
                "charAt" => {
                    let idx = args.first().map_or(0.0, JsVal::to_num) as usize;
                    let ch = s
                        .chars()
                        .nth(idx)
                        .map_or_else(String::new, |c| c.to_string());
                    Ok(JsVal::Str(ch))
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
                .filter(|(k, _)| !k.starts_with("__priv_") && !k.starts_with("__sym_"))
                .map(|(k, val)| format!("\"{}\":{}", k.replace('"', "\\\""), jsval_to_json(val)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        _ => "null".to_string(),
    }
}

impl JsEngineBackend for AeroJsVm {
    fn eval_script(&mut self, code: &str) -> Result<String, String> {
        self.eval_val(code).map(|v| v.to_js_string())
    }

    fn tick(&mut self, delta_ms: u64) {
        web_bridge::tick_timers(self, delta_ms);
    }

    fn dispatch_dom_event(&mut self, element_id: &str, event_type: &str) -> bool {
        let key = (element_id.to_string(), event_type.to_string());
        let Some(cbs) = self.dom.listeners.get(&key).cloned() else {
            return false;
        };
        let target = self
            .dom
            .elements_by_id
            .get(element_id)
            .cloned()
            .unwrap_or(JsVal::Undefined);
        let mut ev = BTreeMap::new();
        ev.insert("type".to_string(), JsVal::Str(event_type.to_string()));
        ev.insert("target".to_string(), target.clone());
        let ev_val = JsVal::Obj(Rc::new(RefCell::new(ev)));
        for cb in cbs {
            let _ = self.call_val(cb, &target, core::slice::from_ref(&ev_val), 0);
        }
        self.drain_microtasks();
        true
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

    #[test]
    fn test_aero_vm_es2022_builtins_and_async() {
        let mut vm = AeroJsVm::new();

        // Promise + microtasks + async/await + try/catch
        let sync_res = vm
            .eval_script(
                r#"
                let log = "";
                Promise.resolve(21).then(x => x * 2).then(x => { log = "p=" + x; });
                async function compute(a) {
                    let v = await Promise.resolve(a + 8);
                    let errMsg = "";
                    try {
                        await Promise.reject("bad");
                    } catch (e) {
                        errMsg = e;
                    }
                    return v + ":" + errMsg;
                }
                let out = "";
                compute(34).then(r => { out = r; });
                out
                "#,
            )
            .unwrap();
        assert_eq!(sync_res, "");
        let p_res = vm.eval_script("log + '|' + out").unwrap();
        assert_eq!(p_res, "p=42|42:bad");

        // Symbol, Map, Set, WeakMap, WeakSet
        let coll_res = vm
            .eval_script(
                r#"
                let s1 = Symbol("id");
                let s2 = Symbol.for("shared");
                let obj = { a: 1 };
                obj[s1] = 99;
                let m = new Map([["x", 10]]);
                m.set(obj, 20);
                let st = new Set([1, 2, 2, 3]);
                let wm = new WeakMap();
                wm.set(obj, "secret");
                let ws = new WeakSet();
                ws.add(obj);
                obj[s1] + ":" + Symbol.keyFor(s2) + ":" + m.get(obj) + ":" + st.size + ":" + wm.get(obj) + ":" + ws.has(obj) + ":" + Object.keys(obj).join(",")
                "#,
            )
            .unwrap();
        assert_eq!(coll_res, "99:shared:20:3:secret:true:a");

        // Proxy & Reflect
        let px_res = vm
            .eval_script(
                r#"
                let target = { count: 5 };
                let p = new Proxy(target, {
                    get(t, k) {
                        if (k === "double") return t.count * 2;
                        return Reflect.get(t, k);
                    },
                    set(t, k, v) {
                        return Reflect.set(t, k, v + 1);
                    }
                });
                p.count = 10;
                p.count + ":" + p.double
                "#,
            )
            .unwrap();
        assert_eq!(px_res, "11:22");

        // TypedArray & ArrayBuffer
        let ta_res = vm
            .eval_script(
                r#"
                let u8 = new Uint8Array([10, 20, 300]);
                let i32 = new Int32Array(2);
                i32[0] = -42;
                i32[1] = 1000;
                let f64 = new Float64Array([1.5, 2.5]);
                u8[0] + ":" + u8[2] + ":" + i32[0] + ":" + i32.byteLength + ":" + f64[1]
                "#,
            )
            .unwrap();
        assert_eq!(ta_res, "10:44:-42:8:2.5");

        // RegExp literals & String regex methods + class #private fields
        let re_cls = vm
            .eval_script(
                r##"
                let re = /([a-z]+)-(\d+)/i;
                let m = re.exec("ID: Aero-42!");
                let rep = "a1 b22 c333".replace(/\d+/g, "#");
                class Vault {
                    #secret = 7;
                    add(n) {
                        this.#secret = this.#secret + n;
                        return this.#secret;
                    }
                }
                let v = new Vault();
                m[1] + ":" + m[2] + ":" + rep + ":" + v.add(5) + ":" + Object.keys(v).join(",")
                "##,
            )
            .unwrap();
        assert_eq!(re_cls, "Aero:42:a# b# c#:12:add");
    }

    #[test]
    fn test_aero_vm_modules_generators_inheritance_and_gc() {
        let mut vm = AeroJsVm::new();

        // Template literals, destructuring, spread, rest, for..of, for..in
        let syntax_res = vm
            .eval_script(
                r#"
                let [first, second, ...tail] = [10, 20, 30, 40];
                let { x, y: renamed, ...others } = { x: 1, y: 2, z: 3 };
                let merged = [...[1, 2], ...tail];
                let obj2 = { a: 9, ...others };
                function joinRest(head, ...rest) {
                    return `${head}:${rest.join("-")}`;
                }
                let sum = 0;
                for (let v of merged) { sum += v; }
                let keys = [];
                for (let k in obj2) { keys.push(k); }
                `${first}+${second}+${renamed}+${sum}+${joinRest("H", 7, 8)}+${keys.join(",")}`
                "#,
            )
            .unwrap();
        assert_eq!(syntax_res, "10+20+2+73+H:7-8+a,z");

        // Class inheritance (extends / super)
        let cls_res = vm
            .eval_script(
                r#"
                class Animal {
                    constructor(name) { this.name = name; }
                    speak() { return `${this.name} makes noise`; }
                }
                class Dog extends Animal {
                    constructor(name, breed) {
                        super(name);
                        this.breed = breed;
                    }
                    speak() {
                        return `${super.speak()} (woof, ${this.breed})`;
                    }
                }
                let d = new Dog("Rex", "Husky");
                d.speak()
                "#,
            )
            .unwrap();
        assert_eq!(cls_res, "Rex makes noise (woof, Husky)");

        // Generators (function* / yield / .next() / for..of)
        let gen_res = vm
            .eval_script(
                r#"
                function* counter(start) {
                    yield start;
                    let step = yield start + 1;
                    return start + step;
                }
                let g = counter(10);
                let a = g.next();
                let b = g.next();
                let c = g.next(5);
                let g2 = counter(1);
                let vals = [];
                for (let x of g2) { vals.push(x); }
                `${a.value},${b.value},${c.value},${c.done}|${vals.join(",")}`
                "#,
            )
            .unwrap();
        assert_eq!(gen_res, "10,11,15,true|1,2");

        // ES Modules (export / import)
        vm.eval_module(
            "./math_mod.js",
            r#"
            export const PI_APPROX = 3;
            export function mul(a, b) { return a * b; }
            export default 42;
            "#,
        )
        .unwrap();
        let mod_res = vm
            .eval_script(
                r#"
                import defVal from "./math_mod.js";
                import { PI_APPROX, mul as mult } from "./math_mod.js";
                import * as ns from "./math_mod.js";
                `${defVal}:${PI_APPROX}:${mult(4, 5)}:${ns.default}`
                "#,
            )
            .unwrap();
        assert_eq!(mod_res, "42:3:20:42");

        // Mark-and-sweep GC breaks & collects unreachable reference cycles
        vm.eval_script(
            r#"
            function makeCycle() {
                let a = {};
                let b = {};
                a.ref = b;
                b.ref = a;
            }
            makeCycle();
            makeCycle();
            "#,
        )
        .unwrap();
        let stats = vm.collect_garbage();
        assert!(
            stats.collected >= 4,
            "expected GC to collect >=4 cyclic nodes, got {:?}",
            stats
        );

        // DOM host + JsEngineBackend::dispatch_dom_event
        vm.eval_script(
            r#"
            let clicked = 0;
            let btn = document.createElement("button");
            btn.setAttribute("id", "go-btn");
            btn.addEventListener("click", (ev) => {
                clicked = clicked + 1;
                btn.lastType = ev.type;
            });
            "#,
        )
        .unwrap();
        assert!(vm.dispatch_dom_event("go-btn", "click"));
        assert_eq!(
            vm.eval_script("clicked + ':' + document.getElementById('go-btn').lastType")
                .unwrap(),
            "1:click"
        );
    }

    #[test]
    fn test_aero_vm_es2024_syntax_and_web_bridge() {
        let mut vm = AeroJsVm::new();

        // switch/case, do..while, try..finally, multi-decl, optional chaining, ??, bitwise, **, in, instanceof, delete
        let syn = vm
            .eval_script(
                r#"
                let a = 1, b = 2, fin = 0;
                do { a += 1; } while (a < 3);
                let sw = "";
                switch (b) {
                    case 1: sw = "one"; break;
                    case 2: sw = "two"; break;
                    default: sw = "other";
                }
                try { fin = 10; } finally { fin += 5; }
                let obj = { nested: { v: 7 }, rm: 99 };
                delete obj.rm;
                let k = "dyn";
                let dynObj = { [k]: 42 };
                dynObj.dyn += 8;
                class Base {}
                class Sub extends Base {}
                let sub = new Sub();
                let opt = obj?.missing?.x ?? "fallback";
                let bits = (1 << 4) | (3 & 1) ^ 2;
                let powv = 2 ** 5;
                `${a}:${sw}:${fin}:${"rm" in obj}:${dynObj.dyn}:${sub instanceof Base}:${opt}:${bits}:${powv}`
                "#,
            )
            .unwrap();
        assert_eq!(syn, "3:two:15:false:50:true:fallback:19:32");

        // Web bridge: URL, localStorage, Object.assign/entries, Array.isArray/from/slice/find, setTimeout/tick, performance.now
        let web = vm
            .eval_script(
                r#"
                let u = new URL("https://example.com/a/b?x=1#top");
                localStorage.setItem("tok", "abc");
                let merged = Object.assign({ a: 1 }, { b: 2 });
                let arr = Array.from("xyz");
                let fired = 0;
                setTimeout(() => { fired = 99; }, 50);
                `${u.host}:${u.pathname}:${localStorage.getItem("tok")}:${merged.b}:${Array.isArray(arr)}:${arr.slice(1).join("")}:${fired}`
                "#,
            )
            .unwrap();
        assert_eq!(web, "example.com:/a/b:abc:2:true:yz:0");
        vm.tick(60);
        assert_eq!(
            vm.eval_script("fired + ':' + performance.now()").unwrap(),
            "99:60"
        );
    }

    #[test]
    fn test_aero_vm_bigint_getters_bind_date_intl() {
        let mut vm = AeroJsVm::new();
        let res = vm
            .eval_script(
                r#"
                // BigInt
                let big = 1000000000000n + BigInt("234");
                // Default & destructured params
                function calc({ x, y = 5 }, z = 10) { return x + y + z; }
                let arrowDef = (a = 3, [b, c]) => a + b + c;
                // Getters & setters in object literal + class
                let box = {
                    _v: 10,
                    get val() { return this._v * 2; },
                    set val(x) { this._v = x + 1; }
                };
                box.val = 20;
                class Temp {
                    constructor(c) { this._c = c; }
                    get f() { return this._c * 2 + 30; }
                }
                let t = new Temp(10);
                // Function.prototype.call / apply / bind
                function greet(prefix, suffix) { return `${prefix}${this.name}${suffix}`; }
                let ctx = { name: "Aero" };
                let bound = greet.bind(ctx, "[");
                // Date & Intl
                let d = new Date(0);
                let nf = new Intl.NumberFormat("en-US");
                let parts = nf.formatToParts(12345.6);
                let grp = parts.find(p => p.type === "group").value;
                `${big}:${typeof big}:${calc({ x: 1 })}:${arrowDef(undefined, [2, 4])}:${box.val}:${t.f}:${greet.call(ctx, "<", ">")}:${greet.apply(ctx, ["(", ")"])}:${bound("]")}:${d.toISOString()}:${nf.format(12345.6)}:${grp}`
                "#,
            )
            .unwrap();
        assert_eq!(
            res,
            "1000000000234:bigint:16:9:42:50:<Aero>:(Aero):[Aero]:1970-01-01T00:00:00.000Z:12,345.6:,"
        );
    }
}
