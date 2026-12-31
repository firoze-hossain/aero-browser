//! ES2025 Parser & AST.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::lexer::{tokenize, Kw, Span, TokKind, Token};

#[derive(Debug, Clone)]
pub enum PatObjKey {
    Str(String),
    Computed(Expr),
}

#[derive(Debug, Clone)]
pub enum Pat {
    Ident(String),
    Elision,
    Arr(Vec<(Pat, bool)>),
    Obj(Vec<(PatObjKey, Pat, bool)>),
    Default(Box<Pat>, Expr),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone)]
pub struct ParamSpec {
    pub pat: Pat,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone)]
pub struct FnSig {
    pub params: Vec<ParamSpec>,
    pub rest: Option<String>,
    pub is_async: bool,
    pub is_generator: bool,
    pub is_arrow: bool,
    pub source: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ObjEntry {
    Prop(String, Expr),
    Computed(Expr, Expr),
    Spread(Expr),
    Getter(String, FnSig, Vec<Stmt>),
    Setter(String, FnSig, Vec<Stmt>),
    ComputedGetter(Expr, FnSig, Vec<Stmt>),
    ComputedSetter(Expr, FnSig, Vec<Stmt>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarKind {
    Let,
    Const,
    Var,
}

#[derive(Debug, Clone)]
pub struct ClassMethod {
    pub name: String,
    pub computed_name: Option<Expr>,
    pub sig: FnSig,
    pub body: Vec<Stmt>,
    pub is_static: bool,
    pub is_getter: bool,
    pub is_setter: bool,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    VarDecl(VarKind, String, Option<Expr>, Span),
    DeclPat(VarKind, Pat, Expr, Span),
    Expr(Expr),
    Block(Vec<Stmt>),
    Multi(Vec<Stmt>),
    If(Expr, Box<Stmt>, Option<Box<Stmt>>),
    While(Expr, Box<Stmt>),
    DoWhile(Box<Stmt>, Expr),
    Switch(Expr, Vec<(Option<Expr>, Vec<Stmt>)>),
    For(Option<Box<Stmt>>, Option<Expr>, Option<Expr>, Box<Stmt>),
    ForOf(Option<VarKind>, String, Expr, Box<Stmt>),
    ForAwaitOf(Option<VarKind>, String, Expr, Box<Stmt>),
    ForIn(Option<VarKind>, String, Expr, Box<Stmt>),
    Break(Option<String>),
    Continue(Option<String>),
    Labeled(String, Box<Stmt>),
    FnDecl(String, FnSig, Vec<Stmt>, Span),
    Return(Option<Expr>),
    TryCatch(Vec<Stmt>, Option<(Pat, Vec<Stmt>)>, Option<Vec<Stmt>>),
    Throw(Expr),
    With(Expr, Box<Stmt>),
    Import {
        specifiers: Vec<(String, String)>,
        default_local: Option<String>,
        ns_local: Option<String>,
        source: String,
    },
    ExportDecl(Box<Stmt>),
    ExportDefault(Expr),
    ExportNamed(Vec<(String, String)>, Option<String>),
    AssignPat(Pat, Expr),
    ClassDecl {
        name: String,
        super_class: Option<Expr>,
        ctor: Option<(FnSig, Vec<Stmt>)>,
        methods: Vec<ClassMethod>,
    },
    LazyBody,
}

#[derive(Debug, Clone, Copy)]
pub enum UnaryOp {
    Neg,
    Not,
    Typeof,
    BitNot,
    Void,
}

#[derive(Debug, Clone, Copy)]
pub enum BinOp {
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

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    BigInt(String),
    Str(String),
    Template(Vec<String>, Vec<Expr>),
    TaggedTemplate(Box<Expr>, Vec<String>, Vec<Expr>),
    RegExp(String, String),
    Bool(bool),
    Null,
    Undefined,
    Hole,
    This,
    Ident(String, Span),
    Array(Vec<(Expr, bool)>),
    Object(Vec<ObjEntry>),
    Func(Option<String>, FnSig, Vec<Stmt>),
    Unary(UnaryOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Ternary(Box<Expr>, Box<Expr>, Box<Expr>),
    Seq(Vec<Expr>),
    Assign(String, Box<Expr>),
    AssignPat(Box<Pat>, Box<Expr>),
    CompoundAssign(String, BinOp, Box<Expr>),
    Update(Box<Expr>, bool, bool),
    Call(Box<Expr>, Vec<(Expr, bool)>),
    CallMethod(Box<Expr>, String, Vec<(Expr, bool)>),
    New(Box<Expr>, Vec<(Expr, bool)>),
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    OptMember(Box<Expr>, String),
    OptIndex(Box<Expr>, Box<Expr>),
    OptCall(Box<Expr>, Vec<(Expr, bool)>),
    SetMember(Box<Expr>, String, Box<Expr>),
    SetIndex(Box<Expr>, Box<Expr>, Box<Expr>),
    DeleteProp(Box<Expr>, Box<Expr>),
    DeleteIdent(String),
    Await(Box<Expr>),
    Yield(Option<Box<Expr>>),
    YieldStar(Box<Expr>),
    SuperCall(Vec<(Expr, bool)>),
    SuperMember(String),
    SuperIndex(Box<Expr>),
    NewTarget,
    ClassExpr {
        name: Option<String>,
        super_class: Option<Box<Expr>>,
        ctor: Option<(FnSig, Vec<Stmt>)>,
        methods: Vec<ClassMethod>,
    },
}

fn expr_to_pat(expr: &Expr) -> Result<Pat, String> {
    match expr {
        Expr::Ident(n, _) => Ok(Pat::Ident(n.clone())),
        Expr::Member(o, p) => Ok(Pat::Member(o.clone(), p.clone())),
        Expr::Index(o, i) => Ok(Pat::Index(o.clone(), i.clone())),
        Expr::Undefined | Expr::Hole => Ok(Pat::Elision),
        Expr::Assign(n, def) => Ok(Pat::Default(Box::new(Pat::Ident(n.clone())), (**def).clone())),
        Expr::SetMember(o, p, def) => Ok(Pat::Default(Box::new(Pat::Member(o.clone(), p.clone())), (**def).clone())),
        Expr::SetIndex(o, i, def) => Ok(Pat::Default(Box::new(Pat::Index(o.clone(), i.clone())), (**def).clone())),
        Expr::AssignPat(pat, def) => Ok(Pat::Default(pat.clone(), (**def).clone())),
        Expr::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (e, is_rest) in items {
                if *is_rest {
                    out.push((expr_to_pat(e)?, true));
                } else if matches!(e, Expr::Undefined | Expr::Hole) {
                    out.push((Pat::Elision, false));
                } else {
                    out.push((expr_to_pat(e)?, false));
                }
            }
            Ok(Pat::Arr(out))
        }
        Expr::Object(entries) => {
            let mut fields = Vec::with_capacity(entries.len());
            for ent in entries {
                match ent {
                    ObjEntry::Prop(k, v) => {
                        fields.push((PatObjKey::Str(k.clone()), expr_to_pat(v)?, false));
                    }
                    ObjEntry::Computed(k, v) => {
                        fields.push((PatObjKey::Computed(k.clone()), expr_to_pat(v)?, false));
                    }
                    ObjEntry::Spread(Expr::Ident(n, _)) => {
                        fields.push((PatObjKey::Str(n.clone()), Pat::Ident(n.clone()), true));
                    }
                    _ => return Err("SyntaxError: invalid destructuring assignment target".to_string()),
                }
            }
            Ok(Pat::Obj(fields))
        }
        _ => Err("SyntaxError: invalid assignment target".to_string()),
    }
}

fn collect_pat_bound_names(pat: &Pat, out: &mut Vec<String>) {
    match pat {
        Pat::Ident(n) => out.push(n.clone()),
        Pat::Elision | Pat::Member(_, _) | Pat::Index(_, _) => {}
        Pat::Default(inner, _) => collect_pat_bound_names(inner, out),
        Pat::Arr(items) => {
            for (p, _) in items {
                collect_pat_bound_names(p, out);
            }
        }
        Pat::Obj(fields) => {
            for (_, p, _) in fields {
                collect_pat_bound_names(p, out);
            }
        }
    }
}

fn check_dup_arrow_params(params: &[ParamSpec], rest: Option<&str>) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::new();
    for ps in params {
        let mut names = Vec::new();
        collect_pat_bound_names(&ps.pat, &mut names);
        for n in names {
            if seen.contains(&n) {
                return Err(format!("SyntaxError: Duplicate parameter name '{n}' not allowed in arrow function"));
            }
            seen.push(n);
        }
    }
    if let Some(r) = rest
        && seen.iter().any(|n| n == r)
    {
        return Err(format!("SyntaxError: Duplicate parameter name '{r}' not allowed in arrow function"));
    }
    Ok(())
}

pub fn parse_program(src: &str) -> Result<Vec<Stmt>, String> {
    parse_program_with_async(src, false, false)
}

pub fn parse_module(src: &str) -> Result<Vec<Stmt>, String> {
    parse_program_with_async(src, true, true)
}

fn parse_program_with_async(src: &str, in_async: bool, in_module: bool) -> Result<Vec<Stmt>, String> {
    let toks = tokenize(src)?;
    let mut line_starts = vec![0usize];
    let bytes = src.as_bytes();
    let mut idx = 0usize;
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'\n' {
            idx += 1;
            line_starts.push(idx);
        } else if b == b'\r' {
            idx += 1;
            if idx < bytes.len() && bytes[idx] == b'\n' {
                idx += 1;
            }
            line_starts.push(idx);
        } else if b == 0xE2 && idx + 2 < bytes.len() && bytes[idx + 1] == 0x80 && (bytes[idx + 2] == 0xA8 || bytes[idx + 2] == 0xA9) {
            idx += 3;
            line_starts.push(idx);
        } else {
            idx += 1;
        }
    }
    let mut p = Parser {
        src,
        line_starts,
        toks,
        pos: 0,
        in_loop: 0,
        in_switch: 0,
        in_fn: 0,
        in_async,
        in_module,
        in_generator: false,
        in_strict: false,
        last_params_simple: true,
        loop_labels: Vec::new(),
        block_labels: Vec::new(),
        pending_labels: Vec::new(),
        depth: 0,
        private_env: Vec::new(),
        pending_rest_destructure: None,
    };
    p.parse_program_inner()
}

#[cfg(debug_assertions)]
const MAX_PARSE_DEPTH: usize = 32;
#[cfg(not(debug_assertions))]
const MAX_PARSE_DEPTH: usize = 512;

struct Parser<'a> {
    src: &'a str,
    line_starts: Vec<usize>,
    toks: Vec<Token>,
    pos: usize,
    in_loop: usize,
    in_switch: usize,
    in_fn: usize,
    in_async: bool,
    in_module: bool,
    in_generator: bool,
    in_strict: bool,
    last_params_simple: bool,
    loop_labels: Vec<String>,
    block_labels: Vec<String>,
    pending_labels: Vec<String>,
    depth: usize,
    private_env: Vec<Vec<String>>,
    pending_rest_destructure: Option<(String, Pat)>,
}

impl<'a> Parser<'a> {
    fn span_offset(&self, sp: Span) -> usize {
        if let Ok(idx) = self.toks.binary_search_by_key(&(sp.line, sp.col), |t| (t.span.line, t.span.col)) {
            return (self.toks[idx].offset as usize).min(self.src.len());
        }
        let line_idx = (sp.line as usize).saturating_sub(1);
        let base = self.line_starts.get(line_idx).copied().unwrap_or(self.src.len());
        let col_off = (sp.col as usize).saturating_sub(1);
        let mut off = base.saturating_add(col_off).min(self.src.len());
        while off > base && !self.src.is_char_boundary(off) {
            off -= 1;
        }
        off
    }

    fn slice_from_span(&self, start: Span) -> Option<String> {
        let s = self.span_offset(start);
        let end_tok = self.toks.get(self.pos.saturating_sub(1))?;
        let e_start = (end_tok.offset as usize).min(self.src.len());
        let tail = &self.src[e_start..];
        let tok_len = match &end_tok.kind {
            TokKind::RBrace | TokKind::RParen | TokKind::RBracket | TokKind::Semi => 1,
            TokKind::Ident(id) => id.len(),
            _ => tail.chars().next().map_or(0, char::len_utf8),
        };
        let e = (e_start + tok_len).min(self.src.len());
        (s <= e).then(|| self.src[s..e].to_string())
    }
    fn cur(&self) -> &TokKind {
        self.toks.get(self.pos).map_or(&TokKind::Eof, |t| &t.kind)
    }

    fn cur_span(&self) -> Span {
        self.toks
            .get(self.pos)
            .map_or(Span { line: 1, col: 1 }, |t| t.span)
    }

    fn peek(&self, offset: usize) -> &TokKind {
        self.toks
            .get(self.pos + offset)
            .map_or(&TokKind::Eof, |t| &t.kind)
    }

    fn bump(&mut self) -> Token {
        let t = self
            .toks
            .get(self.pos)
            .cloned()
            .unwrap_or(Token {
                kind: TokKind::Eof,
                span: Span { line: 1, col: 1 },
                offset: 0,
            });
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, want: &TokKind) -> bool {
        if self.cur() == want {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, want: &TokKind) -> Result<(), String> {
        if self.eat(want) {
            Ok(())
        } else {
            let sp = self.cur_span();
            Err(format!(
                "SyntaxError ({}:{}): expected {:?}, got {:?}",
                sp.line,
                sp.col,
                want,
                self.cur()
            ))
        }
    }

    fn expect_ident(&mut self) -> Result<String, String> {
        let t = self.bump();
        match t.kind {
            TokKind::Ident(s) => {
                if (self.in_generator || self.in_strict) && s == "yield" {
                    return Err(format!(
                        "SyntaxError ({}:{}): 'yield' is a reserved identifier",
                        t.span.line, t.span.col
                    ));
                }
                if self.in_async && s == "await" {
                    return Err(format!(
                        "SyntaxError ({}:{}): 'await' is a reserved identifier",
                        t.span.line, t.span.col
                    ));
                }
                Ok(s)
            }
            TokKind::Kw(Kw::Async) => Ok("async".to_string()),
            TokKind::Kw(Kw::Await) if !self.in_async => Ok("await".to_string()),
            TokKind::Kw(Kw::Yield) if !self.in_generator && !self.in_strict => Ok("yield".to_string()),
            TokKind::Kw(Kw::Let) if !self.in_strict => Ok("let".to_string()),
            other => Err(format!(
                "SyntaxError ({}:{}): expected identifier, got {:?}",
                t.span.line, t.span.col, other
            )),
        }
    }

    fn check_fn_use_strict(&mut self) -> Result<bool, String> {
        let prev_strict = self.in_strict;
        let is_simple = core::mem::replace(&mut self.last_params_simple, true);
        if *self.cur() == TokKind::LBrace
            && matches!(self.peek(1), TokKind::Str(s) if s == "use strict")
        {
            let is_directive_end = matches!(self.peek(2), TokKind::Semi | TokKind::RBrace | TokKind::Eof)
                || self.toks.get(self.pos + 2).is_some_and(|t| {
                    self.toks.get(self.pos + 1).is_some_and(|s| t.span.line > s.span.line)
                });
            if is_directive_end {
                if !is_simple {
                    return Err("SyntaxError: Illegal 'use strict' directive in function with non-simple parameter list".to_string());
                }
                self.in_strict = true;
            }
        }
        Ok(prev_strict)
    }

    fn parse_fn_block(&mut self, is_async: bool, is_gen: bool) -> Result<Vec<Stmt>, String> {
        let prev_async = core::mem::replace(&mut self.in_async, is_async);
        let prev_gen = core::mem::replace(&mut self.in_generator, is_gen);
        let rest_pat = self.pending_rest_destructure.take();
        let prev_strict = self.check_fn_use_strict()?;
        self.in_fn += 1;
        let mut res = self.parse_block()?;
        self.in_fn -= 1;
        self.in_async = prev_async;
        self.in_generator = prev_gen;
        self.in_strict = prev_strict;
        if let Some((tmp, pat)) = rest_pat {
            res.insert(
                0,
                Stmt::DeclPat(
                    VarKind::Let,
                    pat,
                    Expr::Ident(tmp, Span { line: 0, col: 0 }),
                    Span { line: 0, col: 0 },
                ),
            );
        }
        Ok(res)
    }

    fn parse_arrow_body(&mut self, is_async: bool) -> Result<Vec<Stmt>, String> {
        let prev_async = core::mem::replace(&mut self.in_async, is_async);
        let prev_gen = core::mem::replace(&mut self.in_generator, false);
        let rest_pat = self.pending_rest_destructure.take();
        let prev_strict = if *self.cur() == TokKind::LBrace {
            self.check_fn_use_strict()?
        } else {
            self.last_params_simple = true;
            self.in_strict
        };
        self.in_fn += 1;
        let res = if *self.cur() == TokKind::LBrace {
            self.parse_block()
        } else {
            self.parse_assign().map(|e| vec![Stmt::Return(Some(e))])
        };
        self.in_fn -= 1;
        self.in_async = prev_async;
        self.in_generator = prev_gen;
        self.in_strict = prev_strict;
        let mut stmts = res?;
        if let Some((tmp, pat)) = rest_pat {
            stmts.insert(
                0,
                Stmt::DeclPat(
                    VarKind::Let,
                    pat,
                    Expr::Ident(tmp, Span { line: 0, col: 0 }),
                    Span { line: 0, col: 0 },
                ),
            );
        }
        Ok(stmts)
    }

    fn parse_program_inner(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        if matches!(self.cur(), TokKind::Str(s) if s == "use strict") {
            self.in_strict = true;
        }
        while *self.cur() != TokKind::Eof {
            if self.eat(&TokKind::Semi) {
                continue;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&TokKind::LBrace)?;
        let mut out = Vec::new();
        while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
            if self.eat(&TokKind::Semi) {
                continue;
            }
            out.push(self.parse_stmt()?);
        }
        self.expect(&TokKind::RBrace)?;
        Ok(out)
    }

    fn skip_lazy_fn_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&TokKind::LBrace)?;
        let mut brace_depth = 1usize;
        while brace_depth > 0 && *self.cur() != TokKind::Eof {
            match self.cur() {
                TokKind::LBrace => brace_depth += 1,
                TokKind::RBrace => brace_depth -= 1,
                _ => {}
            }
            self.bump();
        }
        if brace_depth != 0 {
            return Err("SyntaxError: Unterminated function body".to_string());
        }
        Ok(vec![Stmt::LazyBody])
    }

    fn parse_params(&mut self) -> Result<(Vec<ParamSpec>, Option<String>), String> {
        self.expect(&TokKind::LParen)?;
        let mut params = Vec::new();
        let mut rest = None;
        let mut has_rest_destructure = false;
        while *self.cur() != TokKind::RParen && *self.cur() != TokKind::Eof {
            if self.eat(&TokKind::DotDotDot) {
                let pat = self.parse_pat()?;
                match pat {
                    Pat::Ident(id) => rest = Some(id),
                    other => {
                        let tmp = format!("__rest_pat_{}", self.pos);
                        self.pending_rest_destructure = Some((tmp.clone(), other));
                        rest = Some(tmp);
                        has_rest_destructure = true;
                    }
                }
                break;
            }
            let pat = self.parse_pat()?;
            let default = if self.eat(&TokKind::Assign) {
                Some(self.parse_assign()?)
            } else {
                None
            };
            params.push(ParamSpec { pat, default });
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        self.expect(&TokKind::RParen)?;
        self.last_params_simple = rest.is_none()
            && !has_rest_destructure
            && params.iter().all(|p| p.default.is_none() && matches!(p.pat, Pat::Ident(_)));
        Ok((params, rest))
    }

    fn parse_args(&mut self) -> Result<Vec<(Expr, bool)>, String> {
        self.expect(&TokKind::LParen)?;
        let mut args = Vec::new();
        while *self.cur() != TokKind::RParen && *self.cur() != TokKind::Eof {
            let spread = self.eat(&TokKind::DotDotDot);
            args.push((self.parse_assign()?, spread));
            if !self.eat(&TokKind::Comma) {
                break;
            }
        }
        self.expect(&TokKind::RParen)?;
        Ok(args)
    }

    fn parse_pat(&mut self) -> Result<Pat, String> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err("SyntaxError: Maximum parse nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let res = self.parse_pat_inner();
        self.depth -= 1;
        res
    }

    fn parse_pat_inner(&mut self) -> Result<Pat, String> {
        match self.cur().clone() {
            TokKind::LBracket => {
                self.bump();
                let mut items = Vec::new();
                while *self.cur() != TokKind::RBracket && *self.cur() != TokKind::Eof {
                    if self.eat(&TokKind::Comma) {
                        items.push((Pat::Elision, false));
                        continue;
                    }
                    let rest = self.eat(&TokKind::DotDotDot);
                    let mut p = self.parse_pat()?;
                    if !rest && self.eat(&TokKind::Assign) {
                        p = Pat::Default(Box::new(p), self.parse_assign()?);
                    }
                    items.push((p, rest));
                    if !self.eat(&TokKind::Comma) || rest {
                        break;
                    }
                }
                self.expect(&TokKind::RBracket)?;
                Ok(Pat::Arr(items))
            }
            TokKind::LBrace => {
                self.bump();
                let mut fields = Vec::new();
                while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
                    if self.eat(&TokKind::DotDotDot) {
                        let name = self.expect_ident()?;
                        fields.push((PatObjKey::Str(name.clone()), Pat::Ident(name), true));
                        self.eat(&TokKind::Comma);
                        break;
                    }
                    if self.eat(&TokKind::LBracket) {
                        let kexpr = self.parse_expr()?;
                        self.expect(&TokKind::RBracket)?;
                        self.expect(&TokKind::Colon)?;
                        let mut pat = self.parse_pat()?;
                        if self.eat(&TokKind::Assign) {
                            pat = Pat::Default(Box::new(pat), self.parse_assign()?);
                        }
                        fields.push((PatObjKey::Computed(kexpr), pat, false));
                        if !self.eat(&TokKind::Comma) {
                            break;
                        }
                        continue;
                    }
                    let key = match self.cur().clone() {
                        TokKind::Str(s) => {
                            self.bump();
                            s
                        }
                        TokKind::Num(n) => {
                            self.bump();
                            format!("{n}")
                        }
                        TokKind::Kw(k) => {
                            self.bump();
                            k.as_str().to_string()
                        }
                        _ => self.expect_ident()?,
                    };
                    let mut pat = if self.eat(&TokKind::Colon) {
                        self.parse_pat()?
                    } else {
                        Pat::Ident(key.clone())
                    };
                    if self.eat(&TokKind::Assign) {
                        pat = Pat::Default(Box::new(pat), self.parse_assign()?);
                    }
                    fields.push((PatObjKey::Str(key), pat, false));
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokKind::RBrace)?;
                Ok(Pat::Obj(fields))
            }
            _ => Ok(Pat::Ident(self.expect_ident()?)),
        }
    }

    fn is_lexical_decl(&self, stmt: &Stmt) -> bool {
        match stmt {
            Stmt::VarDecl(VarKind::Let | VarKind::Const, ..)
            | Stmt::DeclPat(VarKind::Let | VarKind::Const, ..)
            | Stmt::ClassDecl { .. } => true,
            Stmt::FnDecl(_, sig, ..) => self.in_strict || sig.is_async || sig.is_generator,
            Stmt::Labeled(_, inner) => {
                matches!(**inner, Stmt::FnDecl(..)) || self.is_lexical_decl(inner)
            }
            _ => false,
        }
    }

    fn reject_decl_in_single_stmt(&self) -> Result<(), String> {
        let is_bad = matches!(self.cur(), TokKind::Kw(Kw::Class | Kw::Const))
            || (*self.cur() == TokKind::Kw(Kw::Let)
                && matches!(self.peek(1), TokKind::Ident(_) | TokKind::LBrace | TokKind::LBracket))
            || (*self.cur() == TokKind::Kw(Kw::Function) && *self.peek(1) == TokKind::Star)
            || (*self.cur() == TokKind::Kw(Kw::Async) && *self.peek(1) == TokKind::Kw(Kw::Function));
        if is_bad {
            let sp = self.cur_span();
            return Err(format!(
                "SyntaxError ({}:{}): Declaration cannot appear in a single-statement context",
                sp.line, sp.col
            ));
        }
        Ok(())
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err("SyntaxError: Maximum parse nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let sp = self.cur_span();
        let is_label = matches!(self.cur(), TokKind::Ident(_)) && *self.peek(1) == TokKind::Colon;
        let is_loop = matches!(self.cur(), TokKind::Kw(Kw::For | Kw::While | Kw::Do));
        let saved_pending = if !is_label && !is_loop {
            core::mem::take(&mut self.pending_labels)
        } else {
            Vec::new()
        };
        let prev_loop_len = self.loop_labels.len();
        if is_loop && !self.pending_labels.is_empty() {
            let pending = core::mem::take(&mut self.pending_labels);
            self.loop_labels.extend(pending);
        }
        let res = self.parse_stmt_inner(sp);
        self.loop_labels.truncate(prev_loop_len);
        if !is_label && !is_loop {
            self.pending_labels = saved_pending;
        }
        self.depth -= 1;
        res
    }

    fn parse_stmt_inner(&mut self, sp: Span) -> Result<Stmt, String> {
        match self.cur().clone() {
            TokKind::Kw(Kw::Let)
                if !self.in_strict
                    && *self.peek(1) == TokKind::LBrace
                    && self.toks.get(self.pos).map(|t| t.span.line)
                        != self.toks.get(self.pos + 1).map(|t| t.span.line) =>
            {
                self.bump();
                self.eat(&TokKind::Semi);
                return Ok(Stmt::Expr(Expr::Ident("let".to_string(), sp)));
            }
            TokKind::Semi => {
                self.bump();
                Ok(Stmt::Block(Vec::new()))
            }
            TokKind::Kw(Kw::Let) | TokKind::Kw(Kw::Const) | TokKind::Kw(Kw::Var) => {
                let kind = match self.bump().kind {
                    TokKind::Kw(Kw::Let) => VarKind::Let,
                    TokKind::Kw(Kw::Const) => VarKind::Const,
                    _ => VarKind::Var,
                };
                let mut decls = Vec::new();
                loop {
                    if matches!(self.cur(), TokKind::LBracket | TokKind::LBrace) {
                        let pat = self.parse_pat()?;
                        self.expect(&TokKind::Assign)?;
                        let init = self.parse_assign()?;
                        decls.push(Stmt::DeclPat(kind, pat, init, sp));
                    } else {
                        let name = self.expect_ident()?;
                        let init = if self.eat(&TokKind::Assign) {
                            Some(self.parse_assign()?)
                        } else {
                            if kind == VarKind::Const {
                                return Err(format!(
                                    "SyntaxError ({}:{}): Missing initializer in const declaration",
                                    sp.line, sp.col
                                ));
                            }
                            None
                        };
                        decls.push(Stmt::VarDecl(kind, name, init, sp));
                    }
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                }
                self.eat(&TokKind::Semi);
                if decls.len() == 1 {
                    Ok(decls.pop().unwrap())
                } else {
                    Ok(Stmt::Multi(decls))
                }
            }
            TokKind::Kw(Kw::Async) if *self.peek(1) == TokKind::Kw(Kw::Function) => {
                self.bump();
                self.bump();
                let is_gen = self.eat(&TokKind::Star);
                let name = self.expect_ident()?;
                let (params, rest) = self.parse_params()?;
                let body = self.parse_fn_block(true, is_gen)?;
                Ok(Stmt::FnDecl(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: true,
                        is_generator: is_gen,
                        is_arrow: false,
                        source: self.slice_from_span(sp),
                    },
                    body,
                    sp,
                ))
            }
            TokKind::Kw(Kw::Import) if !matches!(self.peek(1), TokKind::LParen | TokKind::Dot) => {
                self.parse_import()
            }
            TokKind::Kw(Kw::Export) => self.parse_export(),
            TokKind::Kw(Kw::Class) => self.parse_class_decl(),
            TokKind::Kw(Kw::Function) => {
                self.bump();
                let is_gen = self.eat(&TokKind::Star);
                let name = self.expect_ident()?;
                let (params, rest) = self.parse_params()?;
                let body = if self.src.len() >= 128 * 1024 && self.in_fn == 0 && !self.in_module && !is_gen {
                    self.skip_lazy_fn_block()?
                } else {
                    self.parse_fn_block(false, is_gen)?
                };
                Ok(Stmt::FnDecl(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: false,
                        is_generator: is_gen,
                        is_arrow: false,
                        source: self.slice_from_span(sp),
                    },
                    body,
                    sp,
                ))
            }
            TokKind::Kw(Kw::Return) => {
                if self.in_fn == 0 {
                    return Err(format!(
                        "SyntaxError ({}:{}): Illegal return statement",
                        sp.line, sp.col
                    ));
                }
                self.bump();
                let val = if matches!(
                    self.cur(),
                    TokKind::Semi | TokKind::RBrace | TokKind::Eof
                ) {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.eat(&TokKind::Semi);
                Ok(Stmt::Return(val))
            }
            TokKind::Kw(Kw::If) => {
                let mut branches: Vec<(Expr, Box<Stmt>)> = Vec::new();
                let mut final_else: Option<Box<Stmt>> = None;
                loop {
                    self.bump();
                    self.expect(&TokKind::LParen)?;
                    let cond = self.parse_expr()?;
                    self.expect(&TokKind::RParen)?;
                    let then_b = Box::new(self.parse_stmt()?);
                    if self.is_lexical_decl(&then_b) {
                        return Err(format!(
                            "SyntaxError ({}:{}): Lexical declaration cannot appear in a single-statement context",
                            sp.line, sp.col
                        ));
                    }
                    branches.push((cond, then_b));
                    if self.eat(&TokKind::Kw(Kw::Else)) {
                        if *self.cur() == TokKind::Kw(Kw::If) {
                            continue;
                        }
                        let eb = Box::new(self.parse_stmt()?);
                        if self.is_lexical_decl(&eb) {
                            return Err(format!(
                                "SyntaxError ({}:{}): Lexical declaration cannot appear in a single-statement context",
                                sp.line, sp.col
                            ));
                        }
                        final_else = Some(eb);
                    }
                    break;
                }
                let mut acc = final_else;
                for (c, t) in branches.into_iter().rev() {
                    acc = Some(Box::new(Stmt::If(c, t, acc)));
                }
                Ok(*acc.unwrap())
            }
            TokKind::Kw(Kw::While) => {
                self.bump();
                self.expect(&TokKind::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&TokKind::RParen)?;
                self.reject_decl_in_single_stmt()?;
                self.in_loop += 1;
                let body = Box::new(self.parse_stmt()?);
                self.in_loop -= 1;
                Ok(Stmt::While(cond, body))
            }
            TokKind::Kw(Kw::Do) => {
                self.bump();
                self.reject_decl_in_single_stmt()?;
                self.in_loop += 1;
                let body = Box::new(self.parse_stmt()?);
                self.in_loop -= 1;
                self.expect(&TokKind::Kw(Kw::While))?;
                self.expect(&TokKind::LParen)?;
                let cond = self.parse_expr()?;
                self.expect(&TokKind::RParen)?;
                self.eat(&TokKind::Semi);
                Ok(Stmt::DoWhile(body, cond))
            }
            TokKind::Kw(Kw::For) => {
                self.bump();
                let is_await = self.eat(&TokKind::Kw(Kw::Await));
                self.expect(&TokKind::LParen)?;
                if matches!(
                    self.cur(),
                    TokKind::Kw(Kw::Let) | TokKind::Kw(Kw::Const) | TokKind::Kw(Kw::Var)
                ) && matches!(self.peek(1), TokKind::LBrace | TokKind::LBracket)
                {
                    let save_pos = self.pos;
                    let kind = match self.bump().kind {
                        TokKind::Kw(Kw::Let) => VarKind::Let,
                        TokKind::Kw(Kw::Const) => VarKind::Const,
                        _ => VarKind::Var,
                    };
                    if let Ok(pat) = self.parse_pat() {
                        if *self.cur() == TokKind::Kw(Kw::In) {
                            self.bump();
                            let obj = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = self.parse_stmt()?;
                            self.in_loop -= 1;
                            let tmp = format!("__for_in_pat_{save_pos}");
                            let sp = Span { line: 0, col: 0 };
                            let decl = Stmt::DeclPat(kind, pat, Expr::Ident(tmp.clone(), sp), sp);
                            let wrapped = Stmt::Block(vec![decl, body]);
                            return Ok(Stmt::ForIn(Some(VarKind::Let), tmp, obj, Box::new(wrapped)));
                        }
                        if matches!(self.cur(), TokKind::Ident(s) if s == "of") {
                            self.bump();
                            let iter = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = self.parse_stmt()?;
                            self.in_loop -= 1;
                            let tmp = format!("__for_of_pat_{save_pos}");
                            let sp = Span { line: 0, col: 0 };
                            let decl = Stmt::DeclPat(kind, pat, Expr::Ident(tmp.clone(), sp), sp);
                            let wrapped = Stmt::Block(vec![decl, body]);
                            return Ok(if is_await {
                                Stmt::ForAwaitOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                            } else {
                                Stmt::ForOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                            });
                        }
                    }
                    self.pos = save_pos;
                }
                if matches!(self.cur(), TokKind::LBrace | TokKind::LBracket) {
                    let save_pos = self.pos;
                    if let Ok(pat) = self.parse_pat() {
                        if *self.cur() == TokKind::Kw(Kw::In) {
                            self.bump();
                            let obj = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = self.parse_stmt()?;
                            self.in_loop -= 1;
                            let tmp = format!("__for_in_pat_{save_pos}");
                            let sp = Span { line: 0, col: 0 };
                            let assign = Stmt::AssignPat(pat, Expr::Ident(tmp.clone(), sp));
                            let wrapped = Stmt::Block(vec![assign, body]);
                            return Ok(Stmt::ForIn(Some(VarKind::Let), tmp, obj, Box::new(wrapped)));
                        }
                        if matches!(self.cur(), TokKind::Ident(s) if s == "of") {
                            self.bump();
                            let iter = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = self.parse_stmt()?;
                            self.in_loop -= 1;
                            let tmp = format!("__for_of_pat_{save_pos}");
                            let sp = Span { line: 0, col: 0 };
                            let assign = Stmt::AssignPat(pat, Expr::Ident(tmp.clone(), sp));
                            let wrapped = Stmt::Block(vec![assign, body]);
                            return Ok(if is_await {
                                Stmt::ForAwaitOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                            } else {
                                Stmt::ForOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                            });
                        }
                    }
                    self.pos = save_pos;
                }
                if matches!(
                    self.cur(),
                    TokKind::Kw(Kw::Let) | TokKind::Kw(Kw::Const) | TokKind::Kw(Kw::Var)
                )
                    && let TokKind::Ident(var_name) = self.peek(1).clone() {
                        let kind = match self.cur() {
                            TokKind::Kw(Kw::Let) => VarKind::Let,
                            TokKind::Kw(Kw::Const) => VarKind::Const,
                            _ => VarKind::Var,
                        };
                        if *self.peek(2) == TokKind::Kw(Kw::In) {
                            self.bump();
                            self.bump();
                            self.bump();
                            let obj = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = Box::new(self.parse_stmt()?);
                            self.in_loop -= 1;
                            return Ok(Stmt::ForIn(Some(kind), var_name, obj, body));
                        }
                        if matches!(self.peek(2), TokKind::Ident(s) if s == "of") {
                            self.bump();
                            self.bump();
                            self.bump();
                            let iter = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.reject_decl_in_single_stmt()?;
                            self.in_loop += 1;
                            let body = Box::new(self.parse_stmt()?);
                            self.in_loop -= 1;
                            return Ok(if is_await {
                                Stmt::ForAwaitOf(Some(kind), var_name, iter, body)
                            } else {
                                Stmt::ForOf(Some(kind), var_name, iter, body)
                            });
                        }
                    }
                if let TokKind::Ident(var_name) = self.cur().clone() {
                    if *self.peek(1) == TokKind::Kw(Kw::In) {
                        self.bump();
                        self.bump();
                        let obj = self.parse_expr()?;
                        self.expect(&TokKind::RParen)?;
                        self.in_loop += 1;
                        let body = Box::new(self.parse_stmt()?);
                        self.in_loop -= 1;
                        return Ok(Stmt::ForIn(None, var_name, obj, body));
                    }
                    if matches!(self.peek(1), TokKind::Ident(s) if s == "of") {
                        self.bump();
                        self.bump();
                        let iter = self.parse_expr()?;
                        self.expect(&TokKind::RParen)?;
                        self.reject_decl_in_single_stmt()?;
                        self.in_loop += 1;
                        let body = Box::new(self.parse_stmt()?);
                        self.in_loop -= 1;
                        return Ok(if is_await {
                            Stmt::ForAwaitOf(None, var_name, iter, body)
                        } else {
                            Stmt::ForOf(None, var_name, iter, body)
                        });
                    }
                }
                if *self.cur() == TokKind::LParen {
                    let save_pos = self.pos;
                    let mut depth = 0usize;
                    while *self.cur() == TokKind::LParen {
                        self.bump();
                        depth += 1;
                    }
                    if let TokKind::Ident(var_name) = self.cur().clone() {
                        self.bump();
                        let mut ok = true;
                        for _ in 0..depth {
                            if !self.eat(&TokKind::RParen) {
                                ok = false;
                                break;
                            }
                        }
                        if ok && *self.cur() == TokKind::Kw(Kw::In) {
                            self.bump();
                            let obj = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.in_loop += 1;
                            let body = Box::new(self.parse_stmt()?);
                            self.in_loop -= 1;
                            return Ok(Stmt::ForIn(None, var_name, obj, body));
                        }
                        if ok && matches!(self.cur(), TokKind::Ident(s) if s == "of") {
                            self.bump();
                            let iter = self.parse_expr()?;
                            self.expect(&TokKind::RParen)?;
                            self.reject_decl_in_single_stmt()?;
                            self.in_loop += 1;
                            let body = Box::new(self.parse_stmt()?);
                            self.in_loop -= 1;
                            return Ok(if is_await {
                                Stmt::ForAwaitOf(None, var_name, iter, body)
                            } else {
                                Stmt::ForOf(None, var_name, iter, body)
                            });
                        }
                    }
                    self.pos = save_pos;
                }
                if matches!(self.cur(), TokKind::LBracket | TokKind::LBrace) {
                    let save_pos = self.pos;
                    let parsed_pat = if let Ok(pat) = self.parse_pat()
                        && matches!(self.cur(), TokKind::Ident(s) if s == "of")
                    {
                        Some(pat)
                    } else {
                        self.pos = save_pos;
                        if let Ok(e) = self.parse_primary()
                            && let Ok(pat) = expr_to_pat(&e)
                            && matches!(self.cur(), TokKind::Ident(s) if s == "of")
                        {
                            Some(pat)
                        } else {
                            None
                        }
                    };
                    if let Some(pat) = parsed_pat {
                        self.bump();
                        let iter = self.parse_expr()?;
                        self.expect(&TokKind::RParen)?;
                        self.in_loop += 1;
                        let body = Box::new(self.parse_stmt()?);
                        self.in_loop -= 1;
                        let tmp = format!("__for_pat_{save_pos}");
                        let wrapped = Stmt::Block(vec![
                            Stmt::AssignPat(pat, Expr::Ident(tmp.clone(), sp)),
                            *body,
                        ]);
                        return Ok(if is_await {
                            Stmt::ForAwaitOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                        } else {
                            Stmt::ForOf(Some(VarKind::Let), tmp, iter, Box::new(wrapped))
                        });
                    }
                    self.pos = save_pos;
                }
                let init = if self.eat(&TokKind::Semi) {
                    None
                } else if matches!(
                    self.cur(),
                    TokKind::Kw(Kw::Let) | TokKind::Kw(Kw::Const) | TokKind::Kw(Kw::Var)
                ) {
                    Some(Box::new(self.parse_stmt()?))
                } else {
                    let e = self.parse_expr()?;
                    self.expect(&TokKind::Semi)?;
                    Some(Box::new(Stmt::Expr(e)))
                };
                let cond = if *self.cur() == TokKind::Semi {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&TokKind::Semi)?;
                let step = if *self.cur() == TokKind::RParen {
                    None
                } else {
                    Some(self.parse_expr()?)
                };
                self.expect(&TokKind::RParen)?;
                self.in_loop += 1;
                let body = Box::new(self.parse_stmt()?);
                self.in_loop -= 1;
                Ok(Stmt::For(init, cond, step, body))
            }
            TokKind::Kw(Kw::Switch) => {
                self.bump();
                self.expect(&TokKind::LParen)?;
                let disc = self.parse_expr()?;
                self.expect(&TokKind::RParen)?;
                self.expect(&TokKind::LBrace)?;
                self.in_switch += 1;
                let mut cases = Vec::new();
                while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
                    let test = if self.eat(&TokKind::Kw(Kw::Case)) {
                        let e = self.parse_expr()?;
                        self.expect(&TokKind::Colon)?;
                        Some(e)
                    } else if self.eat(&TokKind::Kw(Kw::Default)) {
                        self.expect(&TokKind::Colon)?;
                        None
                    } else {
                        break;
                    };
                    let mut stmts = Vec::new();
                    while !matches!(
                        self.cur(),
                        TokKind::Kw(Kw::Case | Kw::Default) | TokKind::RBrace | TokKind::Eof
                    ) {
                        if self.eat(&TokKind::Semi) {
                            continue;
                        }
                        stmts.push(self.parse_stmt()?);
                    }
                    cases.push((test, stmts));
                }
                self.in_switch -= 1;
                self.expect(&TokKind::RBrace)?;
                check_switch_redeclarations(&cases)?;
                Ok(Stmt::Switch(disc, cases))
            }
            TokKind::Kw(Kw::Break) => {
                self.bump();
                let lbl = if matches!(self.cur(), TokKind::Ident(_)) && self.cur_span().line == sp.line {
                    let TokKind::Ident(s) = self.cur().clone() else { unreachable!() };
                    self.bump();
                    Some(s)
                } else {
                    None
                };
                if let Some(ref l) = lbl {
                    if !self.block_labels.iter().any(|x| x == l) {
                        return Err(format!(
                            "SyntaxError ({}:{}): Undefined label '{}'",
                            sp.line, sp.col, l
                        ));
                    }
                } else if self.in_loop == 0 && self.in_switch == 0 {
                    return Err(format!(
                        "SyntaxError ({}:{}): Illegal break statement",
                        sp.line, sp.col
                    ));
                }
                self.eat(&TokKind::Semi);
                Ok(Stmt::Break(lbl))
            }
            TokKind::Kw(Kw::Continue) => {
                if self.in_loop == 0 {
                    return Err(format!(
                        "SyntaxError ({}:{}): Illegal continue statement",
                        sp.line, sp.col
                    ));
                }
                self.bump();
                let lbl = if matches!(self.cur(), TokKind::Ident(_)) && self.cur_span().line == sp.line {
                    let TokKind::Ident(s) = self.cur().clone() else { unreachable!() };
                    self.bump();
                    Some(s)
                } else {
                    None
                };
                if let Some(ref l) = lbl
                    && !self.loop_labels.iter().any(|x| x == l)
                {
                    return Err(format!(
                        "SyntaxError ({}:{}): Illegal continue statement: '{}' does not denote an iteration statement",
                        sp.line, sp.col, l
                    ));
                }
                self.eat(&TokKind::Semi);
                Ok(Stmt::Continue(lbl))
            }
            TokKind::Kw(Kw::Try) => {
                self.bump();
                let try_b = self.parse_block()?;
                let catch_b = if self.eat(&TokKind::Kw(Kw::Catch)) {
                    let err_pat = if self.eat(&TokKind::LParen) {
                        let p = self.parse_pat()?;
                        self.expect(&TokKind::RParen)?;
                        p
                    } else {
                        Pat::Ident("_e".to_string())
                    };
                    Some((err_pat, self.parse_block()?))
                } else {
                    None
                };
                let finally_b = if self.eat(&TokKind::Kw(Kw::Finally)) {
                    Some(self.parse_block()?)
                } else {
                    None
                };
                if catch_b.is_none() && finally_b.is_none() {
                    return Err(format!(
                        "SyntaxError ({}:{}): Missing catch or finally after try",
                        sp.line, sp.col
                    ));
                }
                Ok(Stmt::TryCatch(try_b, catch_b, finally_b))
            }
            TokKind::Kw(Kw::Throw) => {
                self.bump();
                let e = self.parse_expr()?;
                self.eat(&TokKind::Semi);
                Ok(Stmt::Throw(e))
            }
            TokKind::Kw(Kw::With) => {
                if self.in_strict {
                    return Err(format!(
                        "SyntaxError ({}:{}): Strict mode code may not include a with statement",
                        sp.line, sp.col
                    ));
                }
                self.bump();
                self.expect(&TokKind::LParen)?;
                let obj = self.parse_expr()?;
                self.expect(&TokKind::RParen)?;
                let body = self.parse_stmt()?;
                Ok(Stmt::With(obj, Box::new(body)))
            }
            TokKind::LBrace => Ok(Stmt::Block(self.parse_block()?)),
            TokKind::Ident(lbl) if *self.peek(1) == TokKind::Colon => {
                self.bump();
                self.bump();
                let saved_len = self.pending_labels.len();
                let saved_block_len = self.block_labels.len();
                self.pending_labels.push(lbl.clone());
                self.block_labels.push(lbl.clone());
                let inner = self.parse_stmt()?;
                self.pending_labels.truncate(saved_len);
                self.block_labels.truncate(saved_block_len);
                if self.in_strict && matches!(inner, Stmt::FnDecl(..)) {
                    return Err(format!(
                        "SyntaxError ({}:{}): Labelled function declarations are not allowed in strict mode",
                        sp.line, sp.col
                    ));
                }
                Ok(Stmt::Labeled(lbl, Box::new(inner)))
            }
            _ => {
                let e = self.parse_expr()?;
                self.eat(&TokKind::Semi);
                Ok(Stmt::Expr(e))
            }
        }
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        if self.depth >= MAX_PARSE_DEPTH {
            return Err("SyntaxError: Maximum parse nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let res = (|| {
            let first = self.parse_assign()?;
            if *self.cur() != TokKind::Comma {
                return Ok(first);
            }
            let mut items = vec![first];
            while self.eat(&TokKind::Comma) {
                items.push(self.parse_assign()?);
            }
            Ok(Expr::Seq(items))
        })();
        self.depth -= 1;
        res
    }

    fn parse_assign(&mut self) -> Result<Expr, String> {
        let sp_start = self.cur_span();
        if let TokKind::Ident(_) = self.cur()
            && *self.peek(1) == TokKind::Arrow {
                let param = self.expect_ident()?;
                self.bump();
                let body = self.parse_arrow_body(false)?;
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
                        is_arrow: true,
                        source: self.slice_from_span(sp_start),
                    },
                    body,
                ));
            }
        if *self.cur() == TokKind::LParen && self.is_arrow_params() {
            let (params, rest) = self.parse_params()?;
            self.expect(&TokKind::Arrow)?;
            check_dup_arrow_params(&params, rest.as_deref())?;
            let body = self.parse_arrow_body(false)?;
            return Ok(Expr::Func(
                None,
                FnSig {
                    params,
                    rest,
                    is_async: false,
                    is_generator: false,
                    is_arrow: true,
                    source: self.slice_from_span(sp_start),
                },
                body,
            ));
        }

        let lhs = self.parse_ternary()?;
        match self.cur() {
            TokKind::Assign => {
                if self.in_strict && matches!(&lhs, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                    return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                }
                self.bump();
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n, _) => Ok(Expr::Assign(n, Box::new(rhs))),
                    Expr::Member(obj, prop) => Ok(Expr::SetMember(obj, prop, Box::new(rhs))),
                    Expr::Index(obj, idx) => Ok(Expr::SetIndex(obj, idx, Box::new(rhs))),
                    Expr::Array(_) | Expr::Object(_) => {
                        let pat = expr_to_pat(&lhs)?;
                        Ok(Expr::AssignPat(Box::new(pat), Box::new(rhs)))
                    }
                    _ => {
                        let sp = self.cur_span();
                        Err(format!("SyntaxError ({}:{}): invalid assignment target", sp.line, sp.col))
                    }
                }
            }
            TokKind::AndAndAssign | TokKind::OrOrAssign | TokKind::NullishAssign => {
                if self.in_strict && matches!(&lhs, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                    return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                }
                let lop = match self.bump().kind {
                    TokKind::AndAndAssign => BinOp::And,
                    TokKind::OrOrAssign => BinOp::Or,
                    _ => BinOp::Nullish,
                };
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n, sp) => Ok(Expr::Binary(
                        lop,
                        Box::new(Expr::Ident(n.clone(), sp)),
                        Box::new(Expr::Assign(n, Box::new(rhs))),
                    )),
                    Expr::Member(obj, prop) => Ok(Expr::Binary(
                        lop,
                        Box::new(Expr::Member(obj.clone(), prop.clone())),
                        Box::new(Expr::SetMember(obj, prop, Box::new(rhs))),
                    )),
                    Expr::Index(obj, idx) => Ok(Expr::Binary(
                        lop,
                        Box::new(Expr::Index(obj.clone(), idx.clone())),
                        Box::new(Expr::SetIndex(obj, idx, Box::new(rhs))),
                    )),
                    _ => {
                        let sp = self.cur_span();
                        Err(format!("SyntaxError ({}:{}): invalid assignment target", sp.line, sp.col))
                    }
                }
            }
            TokKind::PlusAssign
            | TokKind::MinusAssign
            | TokKind::StarAssign
            | TokKind::SlashAssign
            | TokKind::ModAssign
            | TokKind::ExpAssign
            | TokKind::ShlAssign
            | TokKind::ShrAssign
            | TokKind::UShrAssign
            | TokKind::BitAndAssign
            | TokKind::BitOrAssign
            | TokKind::BitXorAssign => {
                if self.in_strict && matches!(&lhs, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                    return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                }
                let op = match self.bump().kind {
                    TokKind::PlusAssign => BinOp::Add,
                    TokKind::MinusAssign => BinOp::Sub,
                    TokKind::StarAssign => BinOp::Mul,
                    TokKind::SlashAssign => BinOp::Div,
                    TokKind::ModAssign => BinOp::Mod,
                    TokKind::ExpAssign => BinOp::Pow,
                    TokKind::ShlAssign => BinOp::Shl,
                    TokKind::ShrAssign => BinOp::Shr,
                    TokKind::UShrAssign => BinOp::UShr,
                    TokKind::BitAndAssign => BinOp::BitAnd,
                    TokKind::BitOrAssign => BinOp::BitOr,
                    _ => BinOp::BitXor,
                };
                let rhs = self.parse_assign()?;
                match lhs {
                    Expr::Ident(n, _) => Ok(Expr::CompoundAssign(n, op, Box::new(rhs))),
                    Expr::Member(obj, prop) => Ok(Expr::SetMember(
                        obj.clone(),
                        prop.clone(),
                        Box::new(Expr::Binary(op, Box::new(Expr::Member(obj, prop)), Box::new(rhs))),
                    )),
                    Expr::Index(obj, idx) => Ok(Expr::SetIndex(
                        obj.clone(),
                        idx.clone(),
                        Box::new(Expr::Binary(op, Box::new(Expr::Index(obj, idx)), Box::new(rhs))),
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
            match &self.toks[p].kind {
                TokKind::LParen | TokKind::LBrace | TokKind::LBracket => depth += 1,
                TokKind::RParen | TokKind::RBrace | TokKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return self.toks.get(p + 1).is_some_and(|t| t.kind == TokKind::Arrow);
                    }
                }
                TokKind::Semi if depth == 1 => return false,
                TokKind::Eof => return false,
                _ => {}
            }
            p += 1;
        }
        false
    }

    fn parse_ternary(&mut self) -> Result<Expr, String> {
        let cond = self.parse_or()?;
        if self.eat(&TokKind::Question) {
            let t = self.parse_assign()?;
            self.expect(&TokKind::Colon)?;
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
                TokKind::OrOr => BinOp::Or,
                TokKind::Nullish => BinOp::Nullish,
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
        while self.eat(&TokKind::AndAnd) {
            let rhs = self.parse_bitor()?;
            lhs = Expr::Binary(BinOp::And, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitor(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_bitxor()?;
        while self.eat(&TokKind::BitOr) {
            let rhs = self.parse_bitxor()?;
            lhs = Expr::Binary(BinOp::BitOr, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitxor(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_bitand()?;
        while self.eat(&TokKind::BitXor) {
            let rhs = self.parse_bitand()?;
            lhs = Expr::Binary(BinOp::BitXor, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_bitand(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_eq()?;
        while self.eat(&TokKind::BitAnd) {
            let rhs = self.parse_eq()?;
            lhs = Expr::Binary(BinOp::BitAnd, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_eq(&mut self) -> Result<Expr, String> {
        let mut lhs = self.parse_cmp()?;
        loop {
            let op = match self.cur() {
                TokKind::EqEq => BinOp::Eq,
                TokKind::BangEq => BinOp::Ne,
                TokKind::EqEqEq => BinOp::StrictEq,
                TokKind::BangEqEq => BinOp::StrictNe,
                _ => break,
            };
            self.bump();
            let rhs = self.parse_cmp()?;
            lhs = Expr::Binary(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn parse_cmp(&mut self) -> Result<Expr, String> {
        if let TokKind::PrivateIdent(priv_name) = self.cur().clone()
            && *self.peek(1) == TokKind::Kw(Kw::In)
        {
            if !self.private_env.iter().any(|s| s.contains(&priv_name)) {
                return Err(format!(
                    "SyntaxError: Private field '#{priv_name}' must be declared in an enclosing class"
                ));
            }
            self.bump();
            self.bump();
            let rhs = self.parse_shift()?;
            let mut lhs = Expr::Binary(
                BinOp::In,
                Box::new(Expr::Str(format!("__priv_{priv_name}"))),
                Box::new(rhs),
            );
            loop {
                let op = match self.cur() {
                    TokKind::Lt => BinOp::Lt,
                    TokKind::Le => BinOp::Le,
                    TokKind::Gt => BinOp::Gt,
                    TokKind::Ge => BinOp::Ge,
                    TokKind::Kw(Kw::In) => BinOp::In,
                    TokKind::Kw(Kw::Instanceof) => BinOp::Instanceof,
                    _ => break,
                };
                self.bump();
                let r2 = self.parse_shift()?;
                lhs = Expr::Binary(op, Box::new(lhs), Box::new(r2));
            }
            return Ok(lhs);
        }
        let mut lhs = self.parse_shift()?;
        loop {
            let op = match self.cur() {
                TokKind::Lt => BinOp::Lt,
                TokKind::Le => BinOp::Le,
                TokKind::Gt => BinOp::Gt,
                TokKind::Ge => BinOp::Ge,
                TokKind::Kw(Kw::In) => BinOp::In,
                TokKind::Kw(Kw::Instanceof) => BinOp::Instanceof,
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
                TokKind::Shl => BinOp::Shl,
                TokKind::Shr => BinOp::Shr,
                TokKind::UShr => BinOp::UShr,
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
                TokKind::Plus => BinOp::Add,
                TokKind::Minus => BinOp::Sub,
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
                TokKind::Star => BinOp::Mul,
                TokKind::Slash => BinOp::Div,
                TokKind::Percent => BinOp::Mod,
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
        if self.eat(&TokKind::StarStar) {
            let rhs = self.parse_pow()?;
            return Ok(Expr::Binary(BinOp::Pow, Box::new(lhs), Box::new(rhs)));
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.cur() {
            TokKind::Plus => {
                self.bump();
                Ok(Expr::Binary(
                    BinOp::Mul,
                    Box::new(self.parse_unary()?),
                    Box::new(Expr::Num(1.0)),
                ))
            }
            TokKind::Minus => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Neg, Box::new(self.parse_unary()?)))
            }
            TokKind::Bang => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Not, Box::new(self.parse_unary()?)))
            }
            TokKind::BitNot => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::BitNot, Box::new(self.parse_unary()?)))
            }
            TokKind::Kw(Kw::Typeof) => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Typeof, Box::new(self.parse_unary()?)))
            }
            TokKind::Kw(Kw::Void) => {
                self.bump();
                Ok(Expr::Unary(UnaryOp::Void, Box::new(self.parse_unary()?)))
            }
            TokKind::Kw(Kw::Await) if self.in_async => {
                self.bump();
                Ok(Expr::Await(Box::new(self.parse_unary()?)))
            }
            TokKind::Kw(Kw::Yield) if self.in_generator => {
                self.bump();
                if self.eat(&TokKind::Star) {
                    let inner = self.parse_assign()?;
                    return Ok(Expr::YieldStar(Box::new(inner)));
                }
                let val = if matches!(
                    self.cur(),
                    TokKind::Semi
                        | TokKind::RBrace
                        | TokKind::RParen
                        | TokKind::RBracket
                        | TokKind::Colon
                        | TokKind::Comma
                        | TokKind::Eof
                ) {
                    None
                } else {
                    Some(Box::new(self.parse_assign()?))
                };
                Ok(Expr::Yield(val))
            }
            TokKind::Kw(Kw::Delete) => {
                let sp = self.cur_span();
                self.bump();
                let target = self.parse_unary()?;
                match target {
                    Expr::Member(obj, prop) => {
                        if prop.starts_with("__priv_") {
                            return Err(format!(
                                "SyntaxError ({}:{}): Private fields can not be deleted",
                                sp.line, sp.col
                            ));
                        }
                        Ok(Expr::DeleteProp(obj, Box::new(Expr::Str(prop))))
                    }
                    Expr::Index(obj, idx) => Ok(Expr::DeleteProp(obj, idx)),
                    Expr::Ident(name, _) => Ok(Expr::DeleteIdent(name)),
                    _ => Ok(Expr::Bool(true)),
                }
            }
            TokKind::PlusPlus => {
                self.bump();
                let target = self.parse_unary()?;
                if self.in_strict && matches!(&target, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                    return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                }
                if !matches!(target, Expr::Ident(..) | Expr::Member(..) | Expr::Index(..)) {
                    return Err("SyntaxError: Invalid left-hand side expression in prefix operation".to_string());
                }
                Ok(Expr::Update(Box::new(target), true, true))
            }
            TokKind::MinusMinus => {
                self.bump();
                let target = self.parse_unary()?;
                if self.in_strict && matches!(&target, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                    return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                }
                if !matches!(target, Expr::Ident(..) | Expr::Member(..) | Expr::Index(..)) {
                    return Err("SyntaxError: Invalid left-hand side expression in prefix operation".to_string());
                }
                Ok(Expr::Update(Box::new(target), false, true))
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        let mut in_opt_chain = false;
        loop {
            match self.cur().clone() {
                TokKind::LParen => {
                    let args = self.parse_args()?;
                    expr = if in_opt_chain {
                        Expr::OptCall(Box::new(expr), args)
                    } else {
                        match expr {
                            Expr::Member(obj, prop) => Expr::CallMethod(obj, prop, args),
                            other => Expr::Call(Box::new(other), args),
                        }
                    };
                }
                TokKind::Dot => {
                    self.bump();
                    let prop = match self.bump().kind {
                        TokKind::Ident(p) => p,
                        TokKind::PrivateIdent(p) => {
                            if !self.private_env.iter().any(|env| env.iter().any(|n| n == &p)) {
                                return Err(format!("SyntaxError: Private field '#{p}' must be declared in an enclosing class"));
                            }
                            format!("__priv_{p}")
                        }
                        TokKind::Kw(k) => k.as_str().to_string(),
                        other => {
                            return Err(format!("SyntaxError: expected property name, got {:?}", other))
                        }
                    };
                    expr = if in_opt_chain {
                        Expr::OptMember(Box::new(expr), prop)
                    } else {
                        Expr::Member(Box::new(expr), prop)
                    };
                }
                TokKind::LBracket => {
                    self.bump();
                    let idx = self.parse_expr()?;
                    self.expect(&TokKind::RBracket)?;
                    expr = if in_opt_chain {
                        Expr::OptIndex(Box::new(expr), Box::new(idx))
                    } else {
                        Expr::Index(Box::new(expr), Box::new(idx))
                    };
                }
                TokKind::Template(parts, raw_exprs) => {
                    self.bump();
                    let mut parsed = Vec::with_capacity(raw_exprs.len());
                    for es in raw_exprs {
                        let etoks = tokenize(&es)?;
                        let mut sub = Parser {
                            src: "",
                            line_starts: vec![0],
                            toks: etoks,
                            pos: 0,
                            in_loop: self.in_loop,
                            in_switch: self.in_switch,
                            in_fn: self.in_fn,
                            in_async: self.in_async,
                            in_module: self.in_module,
                            in_generator: self.in_generator,
                            in_strict: self.in_strict,
            last_params_simple: true,
                            loop_labels: Vec::new(),
                            block_labels: Vec::new(),
                            pending_labels: Vec::new(),
                            depth: self.depth + 1,
                            private_env: self.private_env.clone(),
                            pending_rest_destructure: None,
                        };
                        parsed.push(sub.parse_expr()?);
                    }
                    expr = Expr::TaggedTemplate(Box::new(expr), parts, parsed);
                }
                TokKind::OptChain => {
                    self.bump();
                    in_opt_chain = true;
                    if *self.cur() == TokKind::LParen {
                        let args = self.parse_args()?;
                        expr = Expr::OptCall(Box::new(expr), args);
                    } else if self.eat(&TokKind::LBracket) {
                        let idx = self.parse_expr()?;
                        self.expect(&TokKind::RBracket)?;
                        expr = Expr::OptIndex(Box::new(expr), Box::new(idx));
                    } else {
                        let prop = match self.bump().kind {
                            TokKind::Ident(p) => p,
                            TokKind::PrivateIdent(p) => {
                                if !self.private_env.iter().any(|env| env.iter().any(|n| n == &p)) {
                                    return Err(format!("SyntaxError: Private field '#{p}' must be declared in an enclosing class"));
                                }
                                format!("__priv_{p}")
                            }
                            TokKind::Kw(k) => k.as_str().to_string(),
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
                TokKind::PlusPlus => {
                    let prev_line = self.toks.get(self.pos.saturating_sub(1)).map_or(0, |t| t.span.line);
                    if self.cur_span().line != prev_line {
                        break;
                    }
                    if matches!(expr, Expr::Ident(..) | Expr::Member(..) | Expr::Index(..)) {
                        if self.in_strict && matches!(&expr, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                            return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                        }
                        self.bump();
                        expr = Expr::Update(Box::new(expr), true, false);
                    } else {
                        break;
                    }
                }
                TokKind::MinusMinus => {
                    let prev_line = self.toks.get(self.pos.saturating_sub(1)).map_or(0, |t| t.span.line);
                    if self.cur_span().line != prev_line {
                        break;
                    }
                    if matches!(expr, Expr::Ident(..) | Expr::Member(..) | Expr::Index(..)) {
                        if self.in_strict && matches!(&expr, Expr::Ident(n, _) if n == "eval" || n == "arguments") {
                            return Err("SyntaxError: Assignment to eval or arguments is not allowed in strict mode".to_string());
                        }
                        self.bump();
                        expr = Expr::Update(Box::new(expr), false, false);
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
        if self.depth >= MAX_PARSE_DEPTH {
            return Err("SyntaxError: Maximum parse nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let res = self.parse_primary_inner();
        self.depth -= 1;
        res
    }

    fn parse_primary_inner(&mut self) -> Result<Expr, String> {
        let t = self.bump();
        let sp = t.span;
        match t.kind {
            TokKind::Num(n) => Ok(Expr::Num(n)),
            TokKind::LegacyOctalNum(n) => {
                if self.in_strict {
                    return Err(format!("SyntaxError ({}:{}): Octal literals are not allowed in strict mode", sp.line, sp.col));
                }
                Ok(Expr::Num(n))
            }
            TokKind::BigInt(s) => Ok(Expr::BigInt(s)),
            TokKind::Str(s) => Ok(Expr::Str(s)),
            TokKind::LegacyStr(s) => {
                if self.in_strict {
                    return Err(format!("SyntaxError ({}:{}): Octal escape sequences are not allowed in strict mode", sp.line, sp.col));
                }
                Ok(Expr::Str(s))
            }
            TokKind::Template(parts, raw_exprs) => {
                let mut parsed = Vec::with_capacity(raw_exprs.len());
                for es in raw_exprs {
                    let etoks = tokenize(&es)?;
                    let mut sub = Parser {
                        src: "",
                        line_starts: vec![0],
                        toks: etoks,
                        pos: 0,
                        in_loop: self.in_loop,
                        in_switch: self.in_switch,
                        in_fn: self.in_fn,
                        in_async: self.in_async,
                        in_module: self.in_module,
                        in_generator: self.in_generator,
                        in_strict: self.in_strict,
            last_params_simple: true,
                        loop_labels: Vec::new(),
                        block_labels: Vec::new(),
                        pending_labels: Vec::new(),
                        depth: self.depth + 1,
                        private_env: self.private_env.clone(),
                        pending_rest_destructure: None,
                    };
                    parsed.push(sub.parse_expr()?);
                }
                Ok(Expr::Template(parts, parsed))
            }
            TokKind::RegExp(p, f) => {
                if crate::regexp::CompiledRegExp::compile(&p, &f).is_err() {
                    return Err(format!("SyntaxError: Invalid regular expression: /{p}/{f}"));
                }
                let mut seen = 0u16;
                for ch in f.chars() {
                    let bit = match ch {
                        'd' => 1, 'g' => 2, 'i' => 4, 'm' => 8,
                        's' => 16, 'u' => 32, 'v' => 64, 'y' => 128,
                        _ => return Err(format!("SyntaxError: Invalid regular expression flags: {f}")),
                    };
                    if (seen & bit) != 0 {
                        return Err(format!("SyntaxError: Duplicate regular expression flag: {ch}"));
                    }
                    seen |= bit;
                }
                if (seen & 32) != 0 && (seen & 64) != 0 {
                    return Err(format!("SyntaxError: Invalid regular expression flags: {f}"));
                }
                Ok(Expr::RegExp(p, f))
            }
            TokKind::Kw(Kw::True) => Ok(Expr::Bool(true)),
            TokKind::Kw(Kw::False) => Ok(Expr::Bool(false)),
            TokKind::Kw(Kw::Null) => Ok(Expr::Null),
            TokKind::Kw(Kw::Undefined) => Ok(Expr::Undefined),
            TokKind::Kw(Kw::This) => Ok(Expr::This),
            TokKind::Ident(s) => {
                if (self.in_generator || self.in_strict) && s == "yield" {
                    return Err(format!(
                        "SyntaxError ({}:{}): 'yield' is a reserved identifier",
                        sp.line, sp.col
                    ));
                }
                if self.in_async && s == "await" {
                    return Err(format!(
                        "SyntaxError ({}:{}): 'await' is a reserved identifier",
                        sp.line, sp.col
                    ));
                }
                Ok(Expr::Ident(s, sp))
            }
            TokKind::Kw(Kw::Await) if !self.in_async => Ok(Expr::Ident("await".to_string(), sp)),
            TokKind::Kw(Kw::Yield) if !self.in_generator && !self.in_strict => Ok(Expr::Ident("yield".to_string(), sp)),
            TokKind::Kw(Kw::Let) if !self.in_strict => Ok(Expr::Ident("let".to_string(), sp)),
            TokKind::Kw(Kw::Import) if *self.cur() == TokKind::LParen => {
                let args = self.parse_args()?;
                Ok(Expr::Call(Box::new(Expr::Ident("__aero_import".to_string(), sp)), args))
            }
            TokKind::Kw(Kw::Import) if *self.cur() == TokKind::Dot => {
                self.bump();
                if !matches!(self.cur(), TokKind::Ident(s) if s == "meta") {
                    let sp2 = self.cur_span();
                    return Err(format!(
                        "SyntaxError ({}:{}): expected 'meta' after 'import.'",
                        sp2.line, sp2.col
                    ));
                }
                self.bump();
                Ok(Expr::Object(vec![ObjEntry::Prop(
                    "url".to_string(),
                    Expr::Ident("__aero_import_meta_url".to_string(), sp),
                )]))
            }
            TokKind::Kw(Kw::Async) => {
                if self.eat(&TokKind::Kw(Kw::Function)) {
                    let is_generator = self.eat(&TokKind::Star);
                    let name = if let TokKind::Ident(n) = self.cur().clone() {
                        self.bump();
                        Some(n)
                    } else {
                        None
                    };
                    let (params, rest) = self.parse_params()?;
                    let body = self.parse_fn_block(true, is_generator)?;
                    Ok(Expr::Func(
                        name,
                        FnSig {
                            params,
                            rest,
                            is_async: true,
                            is_generator,
                            is_arrow: false,
                            source: self.slice_from_span(sp),
                        },
                        body,
                    ))
                } else if *self.cur() == TokKind::LParen && self.cur_span().line == sp.line {
                    let save_pos = self.pos;
                    if let Ok((params, rest)) = self.parse_params()
                        && self.eat(&TokKind::Arrow)
                    {
                        check_dup_arrow_params(&params, rest.as_deref())?;
                        let body = self.parse_arrow_body(true)?;
                        return Ok(Expr::Func(
                            None,
                            FnSig {
                                params,
                                rest,
                                is_async: true,
                                is_generator: false,
                                is_arrow: true,
                                source: self.slice_from_span(sp),
                            },
                            body,
                        ));
                    }
                    self.pos = save_pos;
                    Ok(Expr::Ident("async".to_string(), sp))
                } else if *self.peek(1) == TokKind::Arrow
                    && self.cur_span().line == sp.line
                    && matches!(
                        self.cur(),
                        TokKind::Ident(_) | TokKind::Kw(Kw::Async | Kw::Await | Kw::Yield | Kw::Let)
                    )
                {
                    let param = self.expect_ident()?;
                    self.expect(&TokKind::Arrow)?;
                    let body = self.parse_arrow_body(true)?;
                    Ok(Expr::Func(
                        None,
                        FnSig {
                            params: vec![ParamSpec {
                                pat: Pat::Ident(param),
                                default: None,
                            }],
                            rest: None,
                            is_async: true,
                            is_generator: false,
                            is_arrow: true,
                            source: self.slice_from_span(sp),
                        },
                        body,
                    ))
                } else {
                    Ok(Expr::Ident("async".to_string(), sp))
                }
            }
            TokKind::LParen => {
                let e = self.parse_expr()?;
                self.expect(&TokKind::RParen)?;
                Ok(e)
            }
            TokKind::Kw(Kw::Super) => {
                if *self.cur() == TokKind::LParen {
                    let args = self.parse_args()?;
                    Ok(Expr::SuperCall(args))
                } else if self.eat(&TokKind::LBracket) {
                    let key = self.parse_expr()?;
                    self.expect(&TokKind::RBracket)?;
                    Ok(Expr::SuperIndex(Box::new(key)))
                } else {
                    self.expect(&TokKind::Dot)?;
                    let prop = match self.bump().kind {
                        TokKind::Ident(p) => p,
                        TokKind::PrivateIdent(_) => {
                            return Err(format!(
                                "SyntaxError ({}:{}): private fields/methods cannot be accessed on super",
                                sp.line, sp.col
                            ));
                        }
                        TokKind::Kw(k) => k.as_str().to_string(),
                        other => return Err(format!("SyntaxError: expected property name after super., got {other:?}")),
                    };
                    Ok(Expr::SuperMember(prop))
                }
            }
            TokKind::Kw(Kw::Class) => {
                let (name, super_class, ctor, methods) = self.parse_class_body(false)?;
                Ok(Expr::ClassExpr {
                    name,
                    super_class: super_class.map(Box::new),
                    ctor,
                    methods,
                })
            }
            TokKind::Kw(Kw::New) => {
                if self.eat(&TokKind::Dot) {
                    if let TokKind::Ident(s) = self.cur().clone()
                        && s == "target"
                    {
                        self.bump();
                        if self.in_fn == 0 {
                            return Err("SyntaxError: new.target expression is not allowed here".to_string());
                        }
                        return Ok(Expr::NewTarget);
                    }
                    return Err("SyntaxError: unexpected token after 'new.'".to_string());
                }
                let mut callee = self.parse_primary()?;
                loop {
                    if self.eat(&TokKind::Dot) {
                        let prop = match self.bump().kind {
                            TokKind::Ident(p) => p,
                            TokKind::Kw(k) => k.as_str().to_string(),
                            other => {
                                return Err(format!(
                                    "SyntaxError: expected property name, got {:?}",
                                    other
                                ))
                            }
                        };
                        callee = Expr::Member(Box::new(callee), prop);
                    } else if self.eat(&TokKind::LBracket) {
                        let idx = self.parse_expr()?;
                        self.expect(&TokKind::RBracket)?;
                        callee = Expr::Index(Box::new(callee), Box::new(idx));
                    } else {
                        break;
                    }
                }
                let args = if *self.cur() == TokKind::LParen {
                    self.parse_args()?
                } else {
                    Vec::new()
                };
                Ok(Expr::New(Box::new(callee), args))
            }
            TokKind::LBracket => {
                let mut items = Vec::new();
                while *self.cur() != TokKind::RBracket && *self.cur() != TokKind::Eof {
                    if self.eat(&TokKind::Comma) {
                        items.push((Expr::Hole, false));
                        continue;
                    }
                    let spread = self.eat(&TokKind::DotDotDot);
                    items.push((self.parse_assign()?, spread));
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokKind::RBracket)?;
                Ok(Expr::Array(items))
            }
            TokKind::LBrace => {
                let mut entries = Vec::new();
                while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
                    if self.eat(&TokKind::DotDotDot) {
                        entries.push(ObjEntry::Spread(self.parse_assign()?));
                        if !self.eat(&TokKind::Comma) {
                            break;
                        }
                        continue;
                    }
                    let m_sp = self.cur_span();
                    let is_async = matches!(self.cur(), TokKind::Kw(Kw::Async))
                        && !matches!(
                            self.peek(1),
                            TokKind::Colon | TokKind::Comma | TokKind::RBrace | TokKind::LParen
                        );
                    if is_async {
                        self.bump();
                    }
                    let is_gen = self.eat(&TokKind::Star);
                    if self.eat(&TokKind::LBracket) {
                        let k = self.parse_expr()?;
                        self.expect(&TokKind::RBracket)?;
                        let v = if *self.cur() == TokKind::LParen {
                            let prev_a = core::mem::replace(&mut self.in_async, is_async);
                            let prev_g = core::mem::replace(&mut self.in_generator, is_gen);
                            let p_res = self.parse_params();
                            self.in_async = prev_a;
                            self.in_generator = prev_g;
                            let (params, rest) = p_res?;
                            let body = self.parse_fn_block(is_async, is_gen)?;
                            Expr::Func(
                                None,
                                FnSig {
                                    params,
                                    rest,
                                    is_async,
                                    is_generator: is_gen,
                                    is_arrow: false,
                                    source: self.slice_from_span(m_sp),
                                },
                                body,
                            )
                        } else {
                            self.expect(&TokKind::Colon)?;
                            self.parse_assign()?
                        };
                        entries.push(ObjEntry::Computed(k, v));
                        if !self.eat(&TokKind::Comma) {
                            break;
                        }
                        continue;
                    }
                    let key_tok = self.bump().kind;
                    let is_shorthand_ident = matches!(key_tok, TokKind::Ident(_) | TokKind::Kw(_));
                    let key = match key_tok {
                        TokKind::Ident(k) | TokKind::Str(k) => k,
                        TokKind::Num(n) => {
                            if (n as i64 as f64) == n && n.abs() < 9_007_199_254_740_992.0 {
                                format!("{}", n as i64)
                            } else {
                                format!("{n}")
                            }
                        }
                        TokKind::Kw(k) => k.as_str().to_string(),
                        other => return Err(format!("SyntaxError: invalid object key {:?}", other)),
                    };
                    if !is_async
                        && !is_gen
                        && (key == "get" || key == "set")
                        && matches!(
                            self.cur(),
                            TokKind::Ident(_)
                                | TokKind::Str(_)
                                | TokKind::Num(_)
                                | TokKind::LBracket
                                | TokKind::Kw(_)
                        )
                    {
                        if self.eat(&TokKind::LBracket) {
                            let kexpr = self.parse_assign()?;
                            self.expect(&TokKind::RBracket)?;
                            let (params, rest) = self.parse_params()?;
                            let body = self.parse_fn_block(false, false)?;
                            let sig = FnSig {
                                params,
                                rest,
                                is_async: false,
                                is_generator: false,
                                is_arrow: false,
                                source: self.slice_from_span(m_sp),
                            };
                            entries.push(if key == "get" {
                                ObjEntry::ComputedGetter(kexpr, sig, body)
                            } else {
                                ObjEntry::ComputedSetter(kexpr, sig, body)
                            });
                        } else {
                            let prop = match self.bump().kind {
                                TokKind::Ident(s) | TokKind::Str(s) => s,
                                TokKind::Num(n) => {
                                    if (n as i64 as f64) == n && n.abs() < 9_007_199_254_740_992.0 {
                                        format!("{}", n as i64)
                                    } else {
                                        format!("{n}")
                                    }
                                }
                                TokKind::Kw(k) => k.as_str().to_string(),
                                _ => unreachable!(),
                            };
                            let (params, rest) = self.parse_params()?;
                            let body = self.parse_fn_block(false, false)?;
                            let sig = FnSig {
                                params,
                                rest,
                                is_async: false,
                                is_generator: false,
                                is_arrow: false,
                                source: self.slice_from_span(m_sp),
                            };
                            entries.push(if key == "get" {
                                ObjEntry::Getter(prop, sig, body)
                            } else {
                                ObjEntry::Setter(prop, sig, body)
                            });
                        }
                    } else if !is_gen && self.eat(&TokKind::Colon) {
                        let val = self.parse_assign()?;
                        entries.push(ObjEntry::Prop(key, val));
                    } else if *self.cur() == TokKind::LParen {
                        let prev_a = core::mem::replace(&mut self.in_async, is_async);
                        let prev_g = core::mem::replace(&mut self.in_generator, is_gen);
                        let p_res = self.parse_params();
                        self.in_async = prev_a;
                        self.in_generator = prev_g;
                        let (params, rest) = p_res?;
                        let body = self.parse_fn_block(is_async, is_gen)?;
                        entries.push(ObjEntry::Prop(
                            key.clone(),
                            Expr::Func(
                                None,
                                FnSig {
                                    params,
                                    rest,
                                    is_async,
                                    is_generator: is_gen,
                                    is_arrow: false,
                                    source: self.slice_from_span(m_sp),
                                },
                                body,
                            ),
                        ));
                    } else if self.eat(&TokKind::Assign) {
                        let def = self.parse_assign()?;
                        entries.push(ObjEntry::Prop(key.clone(), Expr::Assign(key, Box::new(def))));
                    } else if !is_shorthand_ident {
                        return Err("SyntaxError: invalid shorthand property in object literal".to_string());
                    } else {
                        entries.push(ObjEntry::Prop(key.clone(), Expr::Ident(key, sp)));
                    }
                    if !self.eat(&TokKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokKind::RBrace)?;
                Ok(Expr::Object(entries))
            }
            TokKind::Kw(Kw::Function) => {
                let is_gen = self.eat(&TokKind::Star);
                let name = if let TokKind::Ident(s) = self.cur().clone() {
                    self.bump();
                    Some(s)
                } else {
                    None
                };
                let (params, rest) = self.parse_params()?;
                let body = self.parse_fn_block(false, is_gen)?;
                Ok(Expr::Func(
                    name,
                    FnSig {
                        params,
                        rest,
                        is_async: false,
                        is_generator: is_gen,
                        is_arrow: false,
                        source: self.slice_from_span(sp),
                    },
                    body,
                ))
            }
            other => Err(format!(
                "SyntaxError ({}:{}): unexpected token {:?}",
                sp.line, sp.col, other
            )),
        }
    }

    fn parse_import(&mut self) -> Result<Stmt, String> {
        self.bump(); // consume `import`
        let mut default_local = None;
        let mut ns_local = None;
        let mut specifiers = Vec::new();

        if let TokKind::Str(src) = self.cur().clone() {
            self.bump();
            self.eat(&TokKind::Semi);
            return Ok(Stmt::Import {
                specifiers,
                default_local,
                ns_local,
                source: src,
            });
        }

        if let TokKind::Ident(def_name) = self.cur().clone() {
            self.bump();
            default_local = Some(def_name);
            let _ = self.eat(&TokKind::Comma);
        }
        if self.eat(&TokKind::Star) {
            self.expect_kw_or_ident("as")?;
            ns_local = Some(self.expect_ident()?);
        } else if self.eat(&TokKind::LBrace) {
            while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
                let imported = self.expect_module_export_name()?;
                let local = if matches!(self.cur(), TokKind::Ident(s) if s == "as") {
                    self.bump();
                    self.expect_ident()?
                } else {
                    imported.clone()
                };
                specifiers.push((imported, local));
                if !self.eat(&TokKind::Comma) {
                    break;
                }
            }
            self.expect(&TokKind::RBrace)?;
        }

        self.expect_kw_or_ident("from")?;
        let source = match self.bump().kind {
            TokKind::Str(s) => s,
            other => return Err(format!("SyntaxError: expected module specifier string, got {other:?}")),
        };
        self.eat(&TokKind::Semi);
        Ok(Stmt::Import {
            specifiers,
            default_local,
            ns_local,
            source,
        })
    }

    fn expect_module_export_name(&mut self) -> Result<String, String> {
        let t = self.bump();
        match t.kind {
            TokKind::Ident(s) => Ok(s),
            TokKind::Kw(k) => Ok(k.as_str().to_string()),
            TokKind::Str(s) => Ok(s),
            other => Err(format!(
                "SyntaxError ({}:{}): expected identifier, got {:?}",
                t.span.line, t.span.col, other
            )),
        }
    }

    fn parse_export(&mut self) -> Result<Stmt, String> {
        self.bump(); // consume `export`
        if self.eat(&TokKind::Kw(Kw::Default)) {
            let expr = self.parse_assign()?;
            self.eat(&TokKind::Semi);
            return Ok(Stmt::ExportDefault(expr));
        }
        if self.eat(&TokKind::Star) {
            let mut pairs = Vec::new();
            if matches!(self.cur(), TokKind::Ident(s) if s == "as") {
                self.bump();
                let exported = self.expect_module_export_name()?;
                pairs.push((String::from("*"), exported));
            } else {
                pairs.push((String::from("*"), String::from("*")));
            }
            self.expect_kw_or_ident("from")?;
            let src = match self.bump().kind {
                TokKind::Str(s) => s,
                other => return Err(format!("SyntaxError: expected module specifier string, got {other:?}")),
            };
            self.eat(&TokKind::Semi);
            return Ok(Stmt::ExportNamed(pairs, Some(src)));
        }
        if self.eat(&TokKind::LBrace) {
            let mut pairs = Vec::new();
            while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
                let local = self.expect_module_export_name()?;
                let exported = if matches!(self.cur(), TokKind::Ident(s) if s == "as") {
                    self.bump();
                    self.expect_module_export_name()?
                } else {
                    local.clone()
                };
                pairs.push((local, exported));
                if !self.eat(&TokKind::Comma) {
                    break;
                }
            }
            self.expect(&TokKind::RBrace)?;
            let from_src = if matches!(self.cur(), TokKind::Ident(s) if s == "from") {
                self.bump();
                let s = match self.bump().kind {
                    TokKind::Str(s) => s,
                    other => return Err(format!("SyntaxError: expected module specifier string, got {other:?}")),
                };
                Some(s)
            } else {
                None
            };
            self.eat(&TokKind::Semi);
            return Ok(Stmt::ExportNamed(pairs, from_src));
        }
        let decl = self.parse_stmt()?;
        Ok(Stmt::ExportDecl(Box::new(decl)))
    }

    fn expect_kw_or_ident(&mut self, expected: &str) -> Result<(), String> {
        match self.bump().kind {
            TokKind::Ident(s) if s == expected => Ok(()),
            other => Err(format!("SyntaxError: expected '{expected}', got {other:?}")),
        }
    }

    fn parse_class_decl(&mut self) -> Result<Stmt, String> {
        self.bump(); // consume `class`
        let (name_opt, super_class, ctor, methods) = self.parse_class_body(true)?;
        let name = name_opt.ok_or_else(|| String::from("SyntaxError: class declaration requires a name"))?;
        Ok(Stmt::ClassDecl {
            name,
            super_class,
            ctor,
            methods,
        })
    }

    #[allow(clippy::type_complexity)]
    fn parse_class_body(
        &mut self,
        require_name: bool,
    ) -> Result<(Option<String>, Option<Expr>, Option<(FnSig, Vec<Stmt>)>, Vec<ClassMethod>), String> {
        let prev_strict = self.in_strict;
        self.in_strict = true;
        let res = self.parse_class_body_inner(require_name);
        self.in_strict = prev_strict;
        res
    }

    #[allow(clippy::type_complexity)]
    fn parse_class_body_inner(
        &mut self,
        require_name: bool,
    ) -> Result<(Option<String>, Option<Expr>, Option<(FnSig, Vec<Stmt>)>, Vec<ClassMethod>), String> {
        let class_sp = self.toks.get(self.pos.saturating_sub(1)).map_or(self.cur_span(), |t| t.span);
        let name = if let TokKind::Ident(n) = self.cur().clone() {
            self.bump();
            Some(n)
        } else if require_name {
            return Err(String::from("SyntaxError: expected class name"));
        } else {
            None
        };
        let super_class = if self.eat(&TokKind::Kw(Kw::Extends)) {
            Some(self.parse_postfix()?)
        } else {
            None
        };
        self.expect(&TokKind::LBrace)?;
        let mut class_privs = Vec::new();
        {
            let mut scan = self.pos;
            let mut bdepth = 0usize;
            while scan < self.toks.len() {
                match &self.toks[scan].kind {
                    TokKind::LBrace => bdepth += 1,
                    TokKind::RBrace => {
                        if bdepth == 0 {
                            break;
                        }
                        bdepth -= 1;
                    }
                    TokKind::PrivateIdent(pn) if bdepth == 0 => {
                        if !class_privs.contains(pn) {
                            class_privs.push(pn.clone());
                        }
                    }
                    _ => {}
                }
                scan += 1;
            }
        }
        self.private_env.push(class_privs);
        let mut ctor = None;
        let mut methods = Vec::new();
        let mut inst_fields: Vec<(Option<Expr>, String, Expr)> = Vec::new();
        let mut static_fields: Vec<(Option<Expr>, String, Expr)> = Vec::new();
        while *self.cur() != TokKind::RBrace && *self.cur() != TokKind::Eof {
            if self.eat(&TokKind::Semi) {
                continue;
            }
            let is_static = matches!(self.cur(), TokKind::Ident(s) if s == "static")
                && !matches!(
                    self.peek(1),
                    TokKind::LParen | TokKind::Assign | TokKind::Semi | TokKind::RBrace
                );
            if is_static {
                self.bump();
                if *self.cur() == TokKind::LBrace {
                    let body = self.parse_block()?;
                    let block_fn = Expr::Func(
                        None,
                        FnSig {
                            params: Vec::new(),
                            rest: None,
                            is_async: false,
                            is_generator: false,
                            is_arrow: true,
                            source: None,
                        },
                        body,
                    );
                    let call_expr = Expr::Call(Box::new(block_fn), Vec::new());
                    static_fields.push((None, String::from("__aero_static_block__"), call_expr));
                    continue;
                }
            }
            let m_sp = self.cur_span();
            let is_async = matches!(self.cur(), TokKind::Kw(Kw::Async))
                && !matches!(
                    self.peek(1),
                    TokKind::LParen | TokKind::Assign | TokKind::Semi | TokKind::RBrace
                );
            if is_async {
                self.bump();
            }
            let is_generator = self.eat(&TokKind::Star);
            let next_same_line = self
                .toks
                .get(self.pos + 1)
                .is_none_or(|t| t.span.line == self.cur_span().line);
            let is_getter = !is_async
                && !is_generator
                && next_same_line
                && matches!(self.cur(), TokKind::Ident(s) if s == "get")
                && !matches!(
                    self.peek(1),
                    TokKind::LParen | TokKind::Assign | TokKind::Semi | TokKind::RBrace
                );
            let is_setter = !is_async
                && !is_generator
                && !is_getter
                && next_same_line
                && matches!(self.cur(), TokKind::Ident(s) if s == "set")
                && !matches!(
                    self.peek(1),
                    TokKind::LParen | TokKind::Assign | TokKind::Semi | TokKind::RBrace
                );
            if is_getter || is_setter {
                self.bump();
            }
            let (mname, computed_name) = if self.eat(&TokKind::LBracket) {
                let kexpr = self.parse_assign()?;
                self.expect(&TokKind::RBracket)?;
                (String::from("<computed>"), Some(kexpr))
            } else {
                let n = match self.bump().kind {
                    TokKind::Ident(s) => s,
                    TokKind::Kw(k) => k.as_str().to_string(),
                    TokKind::Str(s) => s,
                    TokKind::Num(n) => format!("{n}"),
                    TokKind::PrivateIdent(s) => {
                        if s == "constructor" {
                            return Err(format!(
                                "SyntaxError ({}:{}): Classes may not have a private field named '#constructor'",
                                self.cur_span().line,
                                self.cur_span().col
                            ));
                        }
                        format!("__priv_{s}")
                    }
                    other => return Err(format!("SyntaxError: expected method name, got {other:?}")),
                };
                (n, None)
            };
            // Class field initializer (`x = 1;` or `static s = 3;` or `x\n  m() {}`)
            if !is_getter
                && !is_setter
                && !is_async
                && !is_generator
                && (*self.cur() == TokKind::Assign
                    || *self.cur() == TokKind::Semi
                    || *self.cur() == TokKind::RBrace
                    || *self.cur() != TokKind::LParen)
            {
                let init = if self.eat(&TokKind::Assign) {
                    self.parse_assign()?
                } else {
                    Expr::Undefined
                };
                if expr_contains_arguments(&init) {
                    return Err(format!(
                        "SyntaxError ({}:{}): 'arguments' is not allowed in class field initializer",
                        m_sp.line, m_sp.col
                    ));
                }
                self.eat(&TokKind::Semi);
                if mname.starts_with("__priv_") {
                    if methods.iter().any(|cm: &ClassMethod| cm.name == mname)
                        || inst_fields.iter().any(|(_, n, _)| n == &mname)
                        || static_fields.iter().any(|(_, n, _)| n == &mname)
                    {
                        return Err(format!(
                            "SyntaxError ({}:{}): Duplicate private identifier",
                            m_sp.line, m_sp.col
                        ));
                    }
                }
                if is_static {
                    static_fields.push((computed_name, mname, init));
                } else {
                    inst_fields.push((computed_name, mname, init));
                }
                continue;
            }
            if mname.starts_with("__priv_") {
                let is_acc = is_getter || is_setter;
                let dup_field = inst_fields.iter().any(|(_, n, _)| n == &mname)
                    || static_fields.iter().any(|(_, n, _)| n == &mname);
                let dup_meth = methods.iter().any(|cm| {
                    cm.name == mname
                        && (!is_acc
                            || (!cm.is_getter && !cm.is_setter)
                            || (is_getter && cm.is_getter)
                            || (is_setter && cm.is_setter))
                });
                if dup_field || dup_meth {
                    return Err(format!(
                        "SyntaxError ({}:{}): Duplicate private identifier",
                        m_sp.line, m_sp.col
                    ));
                }
            }
            let prev_a = core::mem::replace(&mut self.in_async, is_async);
            let prev_g = core::mem::replace(&mut self.in_generator, is_generator);
            let p_res = self.parse_params();
            self.in_async = prev_a;
            self.in_generator = prev_g;
            let (params, rest) = p_res?;
            let body = self.parse_fn_block(is_async, is_generator)?;
            if (is_static || mname != "constructor") && stmts_contain_super_call(&body) {
                return Err(format!(
                    "SyntaxError ({}:{}): 'super()' is only valid in derived class constructors",
                    m_sp.line, m_sp.col
                ));
            }
            let sig = FnSig {
                params,
                rest,
                is_async,
                is_generator,
                is_arrow: false,
                source: self.slice_from_span(m_sp),
            };
            if !is_static && computed_name.is_none() && mname == "constructor" {
                ctor = Some((sig, body));
            } else {
                methods.push(ClassMethod {
                    name: mname,
                    computed_name,
                    sig,
                    body,
                    is_static,
                    is_getter,
                    is_setter,
                });
            }
        }
        self.expect(&TokKind::RBrace)?;
        self.private_env.pop();
        if let Some((ref mut sig, _)) = ctor {
            sig.source = self.slice_from_span(class_sp);
        }
        if !inst_fields.is_empty() {
            let field_stmts: Vec<Stmt> = inst_fields
                .into_iter()
                .map(|(cname, fname, init)| {
                    if let Some(kexpr) = cname {
                        Stmt::Expr(Expr::SetIndex(Box::new(Expr::This), Box::new(kexpr), Box::new(init)))
                    } else {
                        Stmt::Expr(Expr::SetMember(Box::new(Expr::This), fname, Box::new(init)))
                    }
                })
                .collect();
            let (sig, mut body) = ctor.unwrap_or_else(|| {
                if super_class.is_some() {
                    let sp = crate::lexer::Span { line: 1, col: 1 };
                    (
                        FnSig {
                            params: Vec::new(),
                            rest: Some("__super_args".to_string()),
                            is_async: false,
                            is_generator: false,
                            is_arrow: false,
                            source: None,
                        },
                        vec![Stmt::Expr(Expr::SuperCall(vec![(
                            Expr::Ident("__super_args".to_string(), sp),
                            true,
                        )]))],
                    )
                } else {
                    (
                        FnSig {
                            params: Vec::new(),
                            rest: None,
                            is_async: false,
                            is_generator: false,
                            is_arrow: false,
                            source: None,
                        },
                        Vec::new(),
                    )
                }
            });
            if matches!(body.first(), Some(Stmt::Expr(Expr::SuperCall(_)))) {
                let tail = body.split_off(1);
                body.extend(field_stmts);
                body.extend(tail);
            } else if let Some(Stmt::Expr(Expr::Seq(items))) = body.first_mut()
                && matches!(items.first(), Some(Expr::SuperCall(_)))
            {
                let mut rest_items = std::mem::take(items);
                let super_expr = rest_items.remove(0);
                let tail = body.split_off(1);
                let mut new_body = Vec::with_capacity(1 + field_stmts.len() + 1 + tail.len());
                new_body.push(Stmt::Expr(super_expr));
                new_body.extend(field_stmts);
                if !rest_items.is_empty() {
                    new_body.push(Stmt::Expr(Expr::Seq(rest_items)));
                }
                new_body.extend(tail);
                body = new_body;
            } else if super_class.is_some() {
                fn has_super_expr(e: &Expr) -> bool {
                    match e {
                        Expr::SuperCall(_) => true,
                        Expr::Assign(_, r) | Expr::Unary(_, r) | Expr::Await(r) => has_super_expr(r),
                        Expr::Seq(items) => items.iter().any(has_super_expr),
                        Expr::Binary(_, l, r) => has_super_expr(l) || has_super_expr(r),
                        _ => false,
                    }
                }
                let super_pos = body.iter().position(|s| match s {
                    Stmt::Expr(e) => has_super_expr(e),
                    Stmt::VarDecl(_, _, Some(e), _) => has_super_expr(e),
                    _ => false,
                });
                if let Some(pos) = super_pos {
                    let tail = body.split_off(pos + 1);
                    body.extend(field_stmts);
                    body.extend(tail);
                } else {
                    body.extend(field_stmts);
                }
            } else {
                let tail = body;
                body = field_stmts;
                body.extend(tail);
            }
            ctor = Some((sig, body));
        }
        if !static_fields.is_empty() {
            let static_stmts: Vec<Stmt> = static_fields
                .into_iter()
                .map(|(cname, fname, init)| {
                    if let Some(kexpr) = cname {
                        Stmt::Expr(Expr::SetIndex(Box::new(Expr::This), Box::new(kexpr), Box::new(init)))
                    } else if fname == "__aero_static_block__" {
                        Stmt::Expr(init)
                    } else {
                        Stmt::Expr(Expr::SetMember(Box::new(Expr::This), fname, Box::new(init)))
                    }
                })
                .collect();
            methods.push(ClassMethod {
                name: "__aero_static_init".to_string(),
                computed_name: None,
                sig: FnSig {
                    params: Vec::new(),
                    rest: None,
                    is_async: false,
                    is_generator: false,
                    is_arrow: false,
                    source: None,
                },
                body: static_stmts,
                is_static: true,
                is_getter: false,
                is_setter: false,
            });
        }
        Ok((name, super_class, ctor, methods))
    }
}

fn collect_pat_idents(pat: &Pat, out: &mut Vec<String>) {
    match pat {
        Pat::Ident(n) => out.push(n.clone()),
        Pat::Arr(items) => {
            for (p, _) in items {
                collect_pat_idents(p, out);
            }
        }
        Pat::Obj(props) => {
            for (_, p, _) in props {
                collect_pat_idents(p, out);
            }
        }
        Pat::Default(p, _) => collect_pat_idents(p, out),
        Pat::Elision | Pat::Member(_, _) | Pat::Index(_, _) => {}
    }
}

fn collect_switch_names(stmt: &Stmt, vars: &mut Vec<String>, lex: &mut Vec<String>) {
    match stmt {
        Stmt::VarDecl(kind, name, _, _) => {
            if *kind == VarKind::Var {
                vars.push(name.clone());
            } else {
                lex.push(name.clone());
            }
        }
        Stmt::DeclPat(kind, pat, _, _) => {
            if *kind == VarKind::Var {
                collect_pat_idents(pat, vars);
            } else {
                collect_pat_idents(pat, lex);
            }
        }
        Stmt::ClassDecl { name, .. } => lex.push(name.clone()),
        Stmt::Multi(inner) => {
            for s in inner {
                collect_switch_names(s, vars, lex);
            }
        }
        Stmt::Block(inner) => {
            for s in inner {
                collect_switch_var_only(s, vars);
            }
        }
        Stmt::If(_, t, e) => {
            collect_switch_var_only(t, vars);
            if let Some(eb) = e {
                collect_switch_var_only(eb, vars);
            }
        }
        Stmt::While(_, b) | Stmt::DoWhile(b, _) | Stmt::With(_, b) | Stmt::Labeled(_, b) => {
            collect_switch_var_only(b, vars);
        }
        Stmt::For(init, _, _, b) => {
            if let Some(i) = init {
                collect_switch_var_only(i, vars);
            }
            collect_switch_var_only(b, vars);
        }
        Stmt::TryCatch(b, c, f) => {
            for s in b { collect_switch_var_only(s, vars); }
            if let Some((_, cs)) = c {
                for s in cs { collect_switch_var_only(s, vars); }
            }
            if let Some(fs) = f {
                for s in fs { collect_switch_var_only(s, vars); }
            }
        }
        _ => {}
    }
}

fn collect_switch_var_only(stmt: &Stmt, vars: &mut Vec<String>) {
    match stmt {
        Stmt::VarDecl(VarKind::Var, name, _, _) => vars.push(name.clone()),
        Stmt::DeclPat(VarKind::Var, pat, _, _) => collect_pat_idents(pat, vars),
        Stmt::Multi(inner) | Stmt::Block(inner) => {
            for s in inner {
                collect_switch_var_only(s, vars);
            }
        }
        Stmt::If(_, t, e) => {
            collect_switch_var_only(t, vars);
            if let Some(eb) = e { collect_switch_var_only(eb, vars); }
        }
        Stmt::While(_, b) | Stmt::DoWhile(b, _) | Stmt::With(_, b) | Stmt::Labeled(_, b) => {
            collect_switch_var_only(b, vars);
        }
        _ => {}
    }
}

fn check_switch_redeclarations(cases: &[(Option<Expr>, Vec<Stmt>)]) -> Result<(), String> {
    let mut vars = Vec::new();
    let mut lex = Vec::new();
    for (_, stmts) in cases {
        for s in stmts {
            collect_switch_names(s, &mut vars, &mut lex);
        }
    }
    for (i, name) in lex.iter().enumerate() {
        if vars.iter().any(|v| v == name) {
            return Err(format!("SyntaxError: Identifier '{name}' has already been declared"));
        }
        if lex[i + 1..].iter().any(|l| l == name) {
            return Err(format!("SyntaxError: Identifier '{name}' has already been declared"));
        }
    }
    Ok(())
}

/// Fast single-pass preparser (`T7`): validates balanced delimiters outside strings/comments
/// and extracts top-level `function <name>` offsets for lazy compilation & cache indexing.
pub fn preparse_summary(src: &str) -> Result<Vec<(String, usize)>, String> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut depth = 0i32;
    let mut fns = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let q = b;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        match b {
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => {
                depth -= 1;
                if depth < 0 {
                    return Err(String::from("SyntaxError: Unmatched closing delimiter"));
                }
            }
            b'f' if depth == 0 && bytes[i..].starts_with(b"function") => {
                let after = i + 8;
                if bytes.get(after).is_some_and(|c| c.is_ascii_whitespace()) {
                    let mut j = after;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let start = j;
                    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'$') {
                        j += 1;
                    }
                    if j > start {
                        if let Ok(name) = core::str::from_utf8(&bytes[start..j]) {
                            fns.push((String::from(name), i));
                        }
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if depth != 0 {
        return Err(String::from("SyntaxError: Unclosed delimiter"));
    }
    Ok(fns)
}

fn expr_contains_arguments(e: &Expr) -> bool {
    match e {
        Expr::Ident(n, _) => n == "arguments",
        Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::OptIndex(a, b) => {
            expr_contains_arguments(a) || expr_contains_arguments(b)
        }
        Expr::Unary(_, a)
        | Expr::Member(a, _)
        | Expr::OptMember(a, _)
        | Expr::Await(a)
        | Expr::Yield(Some(a))
        | Expr::YieldStar(a) => expr_contains_arguments(a),
        Expr::Ternary(a, b, c) => {
            expr_contains_arguments(a) || expr_contains_arguments(b) || expr_contains_arguments(c)
        }
        Expr::Array(items) => items.iter().any(|(x, _)| expr_contains_arguments(x)),
        Expr::Object(ents) => ents.iter().any(|ent| match ent {
            ObjEntry::Prop(_, v) | ObjEntry::Spread(v) => expr_contains_arguments(v),
            ObjEntry::Computed(k, v) => expr_contains_arguments(k) || expr_contains_arguments(v),
            _ => false,
        }),
        Expr::Call(c, args) | Expr::New(c, args) | Expr::OptCall(c, args) => {
            expr_contains_arguments(c) || args.iter().any(|(a, _)| expr_contains_arguments(a))
        }
        Expr::Assign(_, a) | Expr::SetMember(_, _, a) | Expr::SetIndex(_, _, a) => {
            expr_contains_arguments(a)
        }
        _ => false,
    }
}

fn expr_contains_super_call(e: &Expr) -> bool {
    match e {
        Expr::SuperCall(_) => true,
        Expr::Binary(_, a, b) | Expr::Index(a, b) | Expr::OptIndex(a, b) => {
            expr_contains_super_call(a) || expr_contains_super_call(b)
        }
        Expr::Unary(_, a)
        | Expr::Member(a, _)
        | Expr::OptMember(a, _)
        | Expr::Await(a)
        | Expr::Yield(Some(a))
        | Expr::YieldStar(a) => expr_contains_super_call(a),
        Expr::Ternary(a, b, c) => {
            expr_contains_super_call(a) || expr_contains_super_call(b) || expr_contains_super_call(c)
        }
        Expr::Array(items) => items.iter().any(|(x, _)| expr_contains_super_call(x)),
        Expr::Call(c, args) | Expr::New(c, args) | Expr::OptCall(c, args) => {
            expr_contains_super_call(c) || args.iter().any(|(a, _)| expr_contains_super_call(a))
        }
        Expr::Assign(_, a) | Expr::SetMember(_, _, a) | Expr::SetIndex(_, _, a) => {
            expr_contains_super_call(a)
        }
        _ => false,
    }
}

fn stmts_contain_super_call(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Expr(e) | Stmt::Throw(e) => expr_contains_super_call(e),
        Stmt::Return(Some(e)) => expr_contains_super_call(e),
        Stmt::VarDecl(_, _, Some(e), _) | Stmt::DeclPat(_, _, e, _) => expr_contains_super_call(e),
        Stmt::Block(ss) | Stmt::Multi(ss) => stmts_contain_super_call(ss),
        Stmt::If(c, t, e) => {
            expr_contains_super_call(c)
                || stmts_contain_super_call(core::slice::from_ref(t.as_ref()))
                || e.as_ref().is_some_and(|eb| stmts_contain_super_call(core::slice::from_ref(eb.as_ref())))
        }
        Stmt::While(c, b) | Stmt::DoWhile(b, c) => {
            expr_contains_super_call(c) || stmts_contain_super_call(core::slice::from_ref(b.as_ref()))
        }
        Stmt::TryCatch(tb, cb, fb) => {
            stmts_contain_super_call(tb)
                || cb.as_ref().is_some_and(|(_, cs)| stmts_contain_super_call(cs))
                || fb.as_ref().is_some_and(|fs| stmts_contain_super_call(fs))
        }
        _ => false,
    })
}
