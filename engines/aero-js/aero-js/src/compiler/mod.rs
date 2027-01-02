//! AST -> Register Bytecode Compiler with compile-time slot/upvalue resolution.

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use crate::bytecode::{CodeBlock, FeedbackSlot, FnTemplate, Op, Reg};
use crate::heap::{GcHeap, GcKind, GcPtr};
use crate::parser::{BinOp, ClassMethod, Expr, FnSig, ObjEntry, Pat, PatObjKey, Stmt, UnaryOp, VarKind};
use crate::scope::{resolve_upvalue, BindingKind, ScopeFrame};
use crate::string::{AtomTable, JsString};
use crate::value::Value;

pub struct CompileCtx<'a> {
    pub heap: &'a mut GcHeap,
    pub atoms: &'a mut AtomTable,
}

pub fn compile_program(
    stmts: &[Stmt],
    ctx: &mut CompileCtx<'_>,
) -> Result<GcPtr<CodeBlock>, String> {
    compile_program_with_live_imports(stmts, ctx, &[], None)
}

pub fn compile_script_with_url(
    stmts: &[Stmt],
    ctx: &mut CompileCtx<'_>,
    script_url: Option<String>,
) -> Result<GcPtr<CodeBlock>, String> {
    compile_program_with_live_imports(stmts, ctx, &[], script_url)
}

pub fn compile_module_program(
    stmts: &[Stmt],
    ctx: &mut CompileCtx<'_>,
    live_imports: &[(String, String, String)],
    module_url: Option<String>,
) -> Result<GcPtr<CodeBlock>, String> {
    compile_program_with_live_imports(stmts, ctx, live_imports, module_url)
}

fn compile_program_with_live_imports(
    stmts: &[Stmt],
    ctx: &mut CompileCtx<'_>,
    live_imports: &[(String, String, String)],
    module_url: Option<String>,
) -> Result<GcPtr<CodeBlock>, String> {
    let mut scopes = vec![ScopeFrame::new(true)];
    // Reg 0 = this
    scopes[0].declare("this", BindingKind::Param);
    let mut c = FnCompiler::new("<main>".to_string(), 0, &mut scopes, 0, ctx, live_imports);
    c.module_url = module_url;
    if matches!(stmts.first(), Some(Stmt::Expr(Expr::Str(s))) if s == "use strict") {
        c.in_strict = true;
    }
    c.predeclare_tdz(stmts, false);
    // Top-level statements: last ExprStmt becomes return value
    for (idx, s) in stmts.iter().enumerate() {
        let is_last = idx + 1 == stmts.len();
        if is_last
            && let Stmt::Expr(e) = s {
                let r = c.compile_expr(e)?;
                c.ops.push(Op::Ret { src: r });
                return Ok(c.finish());
            }
        if matches!(s, Stmt::FnDecl(..)) {
            continue;
        }
        c.compile_stmt(s, false)?;
    }
    let ret_r = c.alloc_temp();
    c.ops.push(Op::LoadUndef { dst: ret_r });
    c.ops.push(Op::Ret { src: ret_r });
    Ok(c.finish())
}

struct LoopCtx {
    label: Option<String>,
    breaks: Vec<usize>,
    continues: Vec<usize>,
    continue_target: Option<usize>,
    is_loop: bool,
    try_depth: usize,
    finally_depth: usize,
}

struct FnCompiler<'a, 'b> {
    name: String,
    arity: u16,
    fn_length: u16,
    scopes: &'a mut Vec<ScopeFrame>,
    scope_idx: usize,
    ctx: &'a mut CompileCtx<'b>,
    is_async: bool,
    is_generator: bool,
    in_strict: bool,
    is_class_ctor: bool,
    super_var: Option<String>,
    ops: Vec<Op>,
    line_table: Vec<u32>,
    col_table: Vec<u32>,
    cur_line: u32,
    cur_col: u32,
    consts: Vec<Value>,
    nested_fns: Vec<FnTemplate>,
    ic_count: u16,
    temp_top: u16,
    max_regs: u16,
    loop_stack: Vec<LoopCtx>,
    pending_label: Option<String>,
    finally_stack: Vec<Vec<Stmt>>,
    try_depth: usize,
    source: Option<String>,
    tdz_locals: Vec<Reg>,
    super_called_reg: Option<Reg>,
    next_fn_needs_super: bool,
    block_shadows: Vec<Vec<(String, Option<u16>)>>,
    live_imports: &'a [(String, String, String)],
    module_url: Option<String>,
    depth: usize,
}

const MAX_COMPILE_DEPTH: usize = 256;

impl<'a, 'b> FnCompiler<'a, 'b> {
    fn new(
        name: String,
        arity: u16,
        scopes: &'a mut Vec<ScopeFrame>,
        scope_idx: usize,
        ctx: &'a mut CompileCtx<'b>,
        live_imports: &'a [(String, String, String)],
    ) -> Self {
        let locals_len = scopes[scope_idx].locals.len() as u16;
        Self {
            name,
            arity,
            fn_length: arity,
            scopes,
            scope_idx,
            ctx,
            is_async: false,
            is_generator: false,
            in_strict: false,
            is_class_ctor: false,
            super_var: None,
            ops: Vec::new(),
            line_table: Vec::new(),
            col_table: Vec::new(),
            cur_line: 1,
            cur_col: 1,
            consts: Vec::new(),
            nested_fns: Vec::new(),
            ic_count: 0,
            temp_top: locals_len,
            max_regs: locals_len.max(1),
            loop_stack: Vec::new(),
            pending_label: None,
            finally_stack: Vec::new(),
            try_depth: 0,
            source: None,
            tdz_locals: Vec::new(),
            super_called_reg: None,
            next_fn_needs_super: false,
            block_shadows: Vec::new(),
            live_imports,
            module_url: None,
            depth: 0,
        }
    }

    fn compile_finally_range(&mut self, start: usize, is_fn: bool) -> Result<(), String> {
        if start >= self.finally_stack.len() {
            return Ok(());
        }
        let saved_fin = core::mem::take(&mut self.finally_stack);
        for idx in (start..saved_fin.len()).rev() {
            self.finally_stack.extend(saved_fin[..idx].iter().cloned());
            for s in &saved_fin[idx] {
                self.compile_stmt(s, is_fn)?;
            }
            self.finally_stack.clear();
        }
        self.finally_stack = saved_fin;
        Ok(())
    }

    fn emit_check_super_called(&mut self) -> Result<(), String> {
        let Some(sc) = self.super_called_reg else {
            return Ok(());
        };
        let j_ok = self.ops.len();
        self.ops.push(Op::JumpIfTrue { cond: sc, target: 0 });
        let sp = crate::lexer::Span { line: 1, col: 1 };
        let throw_expr = Expr::New(
            Box::new(Expr::Ident("ReferenceError".to_string(), sp)),
            vec![(
                Expr::Str("Must call super constructor in derived class before accessing 'this' or returning from derived constructor".to_string()),
                false,
            )],
        );
        let er = self.compile_expr(&throw_expr)?;
        self.ops.push(Op::Throw { src: er });
        let ok_pc = self.ops.len() as u32;
        self.ops[j_ok] = Op::JumpIfTrue { cond: sc, target: ok_pc };
        Ok(())
    }

    fn predeclare_block_tdz(&mut self, stmts: &[Stmt], is_fn: bool) {
        for s in stmts {
            let s = match s {
                Stmt::ExportDecl(inner) => inner.as_ref(),
                other => other,
            };
            match s {
                Stmt::FnDecl(name, _, _, _) if self.in_strict && !self.block_shadows.is_empty() => {
                    if is_fn || self.scope_idx > 0 {
                        let r = self.declare_block_local(name, BindingKind::Let);
                        self.ops.push(Op::LoadUndef { dst: r });
                    }
                }
                Stmt::VarDecl(kind @ (VarKind::Let | VarKind::Const), name, _, _) => {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    if is_fn || self.scope_idx > 0 || !self.block_shadows.is_empty() {
                        let r = self.declare_block_local(name, bk);
                        self.ops.push(Op::LoadTdz { dst: r });
                        if !self.tdz_locals.contains(&r) {
                            self.tdz_locals.push(r);
                        }
                    } else {
                        let r = self.alloc_temp();
                        self.ops.push(Op::LoadTdz { dst: r });
                        let atom = self.ctx.atoms.intern(name);
                        let ic = self.alloc_ic();
                        self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                    }
                }
                Stmt::DeclPat(kind @ (VarKind::Let | VarKind::Const), pat, _, _) => {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    let mut names = Vec::new();
                    collect_pat_idents(pat, &mut names);
                    for name in names {
                        if is_fn || self.scope_idx > 0 {
                            let r = self.declare_block_local(&name, bk);
                            self.ops.push(Op::LoadTdz { dst: r });
                            if !self.tdz_locals.contains(&r) {
                                self.tdz_locals.push(r);
                            }
                        } else {
                            let r = self.alloc_temp();
                            self.ops.push(Op::LoadTdz { dst: r });
                            let atom = self.ctx.atoms.intern(&name);
                            let ic = self.alloc_ic();
                            self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                        }
                    }
                }
                Stmt::ClassDecl { name, .. } => {
                    if is_fn || self.scope_idx > 0 {
                        if self.scopes[self.scope_idx].lookup_local(name).is_none() {
                            let r = self.declare_block_local(name, BindingKind::Let);
                            self.ops.push(Op::LoadTdz { dst: r });
                            if !self.tdz_locals.contains(&r) {
                                self.tdz_locals.push(r);
                            }
                        }
                    } else {
                        let r = self.alloc_temp();
                        self.ops.push(Op::LoadTdz { dst: r });
                        let atom = self.ctx.atoms.intern(name);
                        let ic = self.alloc_ic();
                        self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                    }
                }
                Stmt::Multi(inner) => {
                    self.predeclare_block_tdz(inner, is_fn);
                }
                _ => {}
            }
        }
    }

    fn predeclare_tdz(&mut self, stmts: &[Stmt], is_fn: bool) {
        // Pass 0: declare all bindings in this scope before compiling any hoisted FnDecl bodies.
        for s in stmts {
            let s = match s {
                Stmt::ExportDecl(inner) => inner.as_ref(),
                other => other,
            };
            match s {
                Stmt::VarDecl(kind, name, _, _) => {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    if matches!(kind, VarKind::Let | VarKind::Const) {
                        if is_fn || self.scope_idx > 0 {
                            let r = self.declare_local(name, bk);
                            self.ops.push(Op::LoadTdz { dst: r });
                            self.tdz_locals.push(r);
                        } else {
                            let r = self.alloc_temp();
                            self.ops.push(Op::LoadTdz { dst: r });
                            let atom = self.ctx.atoms.intern(name);
                            let ic = self.alloc_ic();
                            self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                        }
                    } else if is_fn || self.scope_idx > 0 {
                        if self.scopes[self.scope_idx].lookup_local(name).is_none() {
                            let r = self.declare_local(name, BindingKind::Var);
                            self.ops.push(Op::LoadUndef { dst: r });
                        }
                    } else {
                        let r = self.alloc_temp();
                        self.ops.push(Op::LoadUndef { dst: r });
                        let atom = self.ctx.atoms.intern(name);
                        let ic = self.alloc_ic();
                        self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                    }
                }
                Stmt::FnDecl(name, _, _, _) => {
                    if is_fn || self.scope_idx > 0 {
                        if self.scopes[self.scope_idx].lookup_local(name).is_none() {
                            let r = self.declare_local(name, BindingKind::Var);
                            self.ops.push(Op::LoadUndef { dst: r });
                        }
                    }
                }
                Stmt::DeclPat(kind, pat, _, _) => {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    let mut names = Vec::new();
                    collect_pat_idents(pat, &mut names);
                    for name in names {
                        if matches!(kind, VarKind::Let | VarKind::Const) {
                            if is_fn || self.scope_idx > 0 {
                                if self.scopes[self.scope_idx].lookup_local(&name).is_none() {
                                    let r = self.declare_local(&name, bk);
                                    self.ops.push(Op::LoadTdz { dst: r });
                                    self.tdz_locals.push(r);
                                }
                            } else {
                                let r = self.alloc_temp();
                                self.ops.push(Op::LoadTdz { dst: r });
                                let atom = self.ctx.atoms.intern(&name);
                                let ic = self.alloc_ic();
                                self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                            }
                        } else if is_fn || self.scope_idx > 0 {
                            if self.scopes[self.scope_idx].lookup_local(&name).is_none() {
                                let r = self.declare_local(&name, BindingKind::Var);
                                self.ops.push(Op::LoadUndef { dst: r });
                            }
                        }
                    }
                }
                Stmt::ClassDecl { name, .. } => {
                    if is_fn || self.scope_idx > 0 {
                        if self.scopes[self.scope_idx].lookup_local(name).is_none() {
                            let r = self.declare_local(name, BindingKind::Let);
                            self.ops.push(Op::LoadTdz { dst: r });
                            self.tdz_locals.push(r);
                        }
                    } else {
                        let r = self.alloc_temp();
                        self.ops.push(Op::LoadTdz { dst: r });
                        let atom = self.ctx.atoms.intern(name);
                        let ic = self.alloc_ic();
                        self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
                    }
                }
                Stmt::Multi(inner) => {
                    self.predeclare_tdz(inner, is_fn);
                }
                _ => self.hoist_nested_vars(s, is_fn),
            }
        }
        // Pass 1: compile hoisted FnDecl bodies now that all sibling locals/functions are declared.
        for s in stmts {
            if let Stmt::FnDecl(name, sig, body, _) = s
                && let Ok(tmpl) = self.compile_fn_template(name.clone(), sig, body, false)
            {
                let fn_idx = self.nested_fns.len() as u16;
                self.nested_fns.push(tmpl);
                let dst = if is_fn || self.scope_idx > 0 {
                    self.declare_local(name, BindingKind::Var)
                } else {
                    self.alloc_temp()
                };
                self.ops.push(Op::Closure { dst, fn_idx });
                if !(is_fn || self.scope_idx > 0) {
                    let atom = self.ctx.atoms.intern(name);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal { src: dst, name: atom, ic });
                }
            }
        }
    }

    fn hoist_nested_vars(&mut self, stmt: &Stmt, is_fn: bool) {
        let mut declare_var = |name: &str| {
            if is_fn || self.scope_idx > 0 {
                if self.scopes[self.scope_idx].lookup_local(name).is_none() {
                    let r = self.declare_local(name, BindingKind::Var);
                    self.ops.push(Op::LoadUndef { dst: r });
                }
            } else {
                let atom = self.ctx.atoms.intern(name);
                let r = self.alloc_temp();
                self.ops.push(Op::LoadUndef { dst: r });
                let ic = self.alloc_ic();
                self.ops.push(Op::SetGlobal { src: r, name: atom, ic });
            }
        };
        match stmt {
            Stmt::VarDecl(VarKind::Var, name, _, _) => declare_var(name),
            Stmt::DeclPat(VarKind::Var, pat, _, _) => {
                let mut names = Vec::new();
                collect_pat_idents(pat, &mut names);
                for name in names {
                    declare_var(&name);
                }
            }
            Stmt::Block(ss) | Stmt::Multi(ss) => {
                for s in ss {
                    self.hoist_nested_vars(s, is_fn);
                }
            }
            Stmt::If(_, t, e) => {
                self.hoist_nested_vars(t, is_fn);
                if let Some(eb) = e {
                    self.hoist_nested_vars(eb, is_fn);
                }
            }
            Stmt::While(_, b) | Stmt::DoWhile(b, _) => self.hoist_nested_vars(b, is_fn),
            Stmt::ForOf(kind, name, _, b)
            | Stmt::ForAwaitOf(kind, name, _, b)
            | Stmt::ForIn(kind, name, _, b) => {
                if matches!(kind, Some(VarKind::Var)) {
                    declare_var(name);
                }
                self.hoist_nested_vars(b, is_fn);
            }
            Stmt::With(_, b)
            | Stmt::Labeled(_, b) => self.hoist_nested_vars(b, is_fn),
            Stmt::For(init, _, _, b) => {
                if let Some(i) = init {
                    self.hoist_nested_vars(i, is_fn);
                }
                self.hoist_nested_vars(b, is_fn);
            }
            Stmt::TryCatch(tb, cb, fb) => {
                for s in tb {
                    self.hoist_nested_vars(s, is_fn);
                }
                if let Some((_, cs)) = cb {
                    for s in cs {
                        self.hoist_nested_vars(s, is_fn);
                    }
                }
                if let Some(fs) = fb {
                    for s in fs {
                        self.hoist_nested_vars(s, is_fn);
                    }
                }
            }
            Stmt::Switch(_, cases) => {
                for (_, ss) in cases {
                    for s in ss {
                        self.hoist_nested_vars(s, is_fn);
                    }
                }
            }
            _ => {}
        }
    }

    fn alloc_temp(&mut self) -> Reg {
        let r = self.temp_top;
        self.temp_top += 1;
        if self.temp_top > self.max_regs {
            self.max_regs = self.temp_top;
        }
        r
    }

    fn declare_local(&mut self, name: &str, kind: BindingKind) -> Reg {
        let r = self.scopes[self.scope_idx].declare_min_reg(name, kind, self.temp_top);
        let new_len = self.scopes[self.scope_idx].locals.len() as u16;
        if self.temp_top < new_len {
            self.temp_top = new_len;
        }
        if self.temp_top > self.max_regs {
            self.max_regs = self.temp_top;
        }
        r
    }

    fn push_block_scope(&mut self) {
        self.block_shadows.push(Vec::new());
    }

    fn pop_block_scope_closing_upvals(&mut self) {
        if let Some(shadows) = self.block_shadows.pop() {
            for (name, prev) in shadows.into_iter().rev() {
                if let Some(r) = self.scopes[self.scope_idx].lookup_local(&name) {
                    self.ops.push(Op::CloseUpval { reg: r });
                }
                if let Some(r) = prev {
                    self.scopes[self.scope_idx].name_to_reg.insert(name, r);
                } else {
                    self.scopes[self.scope_idx].name_to_reg.remove(&name);
                }
            }
        }
    }

    fn pop_block_scope(&mut self) {
        if let Some(shadows) = self.block_shadows.pop() {
            for (name, prev) in shadows.into_iter().rev() {
                if let Some(r) = prev {
                    self.scopes[self.scope_idx].name_to_reg.insert(name, r);
                } else {
                    self.scopes[self.scope_idx].name_to_reg.remove(&name);
                }
            }
        }
    }

    fn declare_block_local(&mut self, name: &str, kind: BindingKind) -> Reg {
        if let Some(cur_block) = self.block_shadows.last_mut() {
            if cur_block.iter().any(|(n, _)| n == name) {
                if let Some(existing) = self.scopes[self.scope_idx].lookup_local(name) {
                    return existing;
                }
            } else {
                let prev = self.scopes[self.scope_idx].lookup_local(name);
                cur_block.push((name.to_string(), prev));
            }
            let r = self.scopes[self.scope_idx].declare_shadow_reg(name, kind, self.temp_top);
            let new_len = self.scopes[self.scope_idx].locals.len() as u16;
            if self.temp_top < new_len {
                self.temp_top = new_len;
            }
            if self.temp_top > self.max_regs {
                self.max_regs = self.temp_top;
            }
            return r;
        }
        self.declare_local(name, kind)
    }

    fn alloc_ic(&mut self) -> u16 {
        if self.ic_count >= u16::MAX {
            return u16::MAX;
        }
        let id = self.ic_count;
        self.ic_count += 1;
        id
    }

    fn add_const(&mut self, v: Value) -> u16 {
        let idx = self.consts.len() as u16;
        self.consts.push(v);
        idx
    }

    fn sync_span(&mut self, span: crate::lexer::Span) {
        if self.line_table.len() < self.ops.len() {
            self.line_table.resize(self.ops.len(), self.cur_line);
            self.col_table.resize(self.ops.len(), self.cur_col);
        }
        self.cur_line = span.line;
        self.cur_col = span.col;
    }

    fn peephole_fuse_ops(&mut self) {
        let n = self.ops.len();
        if n < 2 {
            return;
        }
        let mut is_target = vec![false; n + 1];
        for &op in &self.ops {
            match op {
                Op::Jump { target }
                | Op::JumpIfFalse { target, .. }
                | Op::JumpIfTrue { target, .. }
                | Op::JumpIfNullish { target, .. }
                | Op::LtImmJumpFalse { target, .. }
                | Op::PushTry { catch_pc: target, .. } => {
                    if (target as usize) <= n {
                        is_target[target as usize] = true;
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::with_capacity(n);
        let mut out_lines = Vec::with_capacity(n);
        let mut out_cols = Vec::with_capacity(n);
        let mut old_to_new = vec![0u32; n + 1];
        let mut i = 0;
        while i < n {
            old_to_new[i] = out.len() as u32;
            if i + 1 < n
                && !is_target[i + 1]
                && let Op::LtImm { dst, a, imm } = self.ops[i]
                && let Op::JumpIfFalse { cond, target } = self.ops[i + 1]
                && dst == cond
            {
                out.push(Op::LtImmJumpFalse { a, imm, target });
                out_lines.push(self.line_table.get(i).copied().unwrap_or(0));
                out_cols.push(self.col_table.get(i).copied().unwrap_or(0));
                old_to_new[i + 1] = out.len() as u32;
                i += 2;
                continue;
            }
            out.push(self.ops[i]);
            out_lines.push(self.line_table.get(i).copied().unwrap_or(0));
            out_cols.push(self.col_table.get(i).copied().unwrap_or(0));
            i += 1;
        }
        old_to_new[n] = out.len() as u32;
        for op in &mut out {
            match op {
                Op::Jump { target }
                | Op::JumpIfFalse { target, .. }
                | Op::JumpIfTrue { target, .. }
                | Op::JumpIfNullish { target, .. }
                | Op::LtImmJumpFalse { target, .. }
                | Op::PushTry { catch_pc: target, .. } => {
                    if let Some(&mapped) = old_to_new.get(*target as usize) {
                        *target = mapped;
                    }
                }
                _ => {}
            }
        }
        self.ops = out;
        self.line_table = out_lines;
        self.col_table = out_cols;
    }

    fn finish(mut self) -> GcPtr<CodeBlock> {
        self.sync_span(crate::lexer::Span { line: self.cur_line, col: self.cur_col });
        self.peephole_fuse_ops();
        let feedback = vec![FeedbackSlot::Uninitialized; self.ic_count as usize];
        let upvalues = self.scopes[self.scope_idx].upvalues.clone();
        self.ctx.heap.alloc(
            GcKind::CodeBlock,
            CodeBlock {
                name: self.name,
                arity: self.arity,
                fn_length: self.fn_length,
                max_regs: self.max_regs,
                is_async: self.is_async,
                is_generator: self.is_generator,
                is_strict: self.in_strict,
                is_class_ctor: self.is_class_ctor,
                lazy: false,
                ops: alloc::sync::Arc::new(self.ops),
                consts: alloc::sync::Arc::new(self.consts),
                upvalues,
                nested_fns: alloc::sync::Arc::new(self.nested_fns),
                feedback,
                line_table: alloc::sync::Arc::new(self.line_table),
                col_table: alloc::sync::Arc::new(self.col_table),
                hot_count: 0,
                jit_attempted: false,
                value_jit_attempted: false,
                jit_code: None,
                value_jit_code: None,
                source: self.source,
                module_url: self.module_url,
            },
        )
    }

    fn finish_template(mut self) -> FnTemplate {
        self.sync_span(crate::lexer::Span { line: self.cur_line, col: self.cur_col });
        self.peephole_fuse_ops();
        let upvalues = self.scopes[self.scope_idx].upvalues.clone();
        FnTemplate {
            name: self.name,
            arity: self.arity,
            fn_length: self.fn_length,
            max_regs: self.max_regs,
            is_async: self.is_async,
            is_generator: self.is_generator,
            is_strict: self.in_strict,
            is_class_ctor: self.is_class_ctor,
            lazy: false,
            ops: alloc::sync::Arc::new(self.ops),
            consts: alloc::sync::Arc::new(self.consts),
            upvalues,
            nested_fns: alloc::sync::Arc::new(self.nested_fns),
            ic_count: self.ic_count,
            line_table: alloc::sync::Arc::new(self.line_table),
            col_table: alloc::sync::Arc::new(self.col_table),
            source: self.source,
            module_url: self.module_url,
        }
    }

    fn compile_fn_template(
        &mut self,
        name: String,
        sig: &FnSig,
        body: &[Stmt],
        is_fn_expr: bool,
    ) -> Result<FnTemplate, String> {
        let mut owned_body: Option<Vec<Stmt>> = None;
        if matches!(body, [Stmt::LazyBody]) {
            let has_top_lexical = self.scopes.len() > 1
                || self.scopes[0]
                    .locals
                    .iter()
                    .any(|l| matches!(l.kind, BindingKind::Let | BindingKind::Const));
            if !has_top_lexical && sig.source.is_some() {
                return Ok(FnTemplate {
                    name,
                    arity: sig.params.len() as u16,
                    fn_length: sig.params.iter().take_while(|p| p.default.is_none()).count() as u16,
                    max_regs: (sig.params.len() as u16).saturating_add(2),
                    is_async: sig.is_async,
                    is_generator: sig.is_generator,
                    is_strict: self.in_strict,
                    is_class_ctor: false,
                    lazy: true,
                    ops: alloc::sync::Arc::new(Vec::new()),
                    consts: alloc::sync::Arc::new(Vec::new()),
                    upvalues: Vec::new(),
                    nested_fns: alloc::sync::Arc::new(Vec::new()),
                    ic_count: 0,
                    line_table: alloc::sync::Arc::new(Vec::new()),
                    col_table: alloc::sync::Arc::new(Vec::new()),
                    source: sig.source.clone(),
                    module_url: self.module_url.clone(),
                });
            }
            if let Some(ref src) = sig.source {
                let mut stmts = crate::parser::parse_program(src)?;
                if let Some(Stmt::FnDecl(_, _, parsed_body, _)) = stmts.pop() {
                    owned_body = Some(parsed_body);
                }
            }
        }
        let body = owned_body.as_deref().unwrap_or(body);
        let child_idx = self.scopes.len();
        self.scopes.push(ScopeFrame::new(true));
        if sig.is_arrow {
            self.scopes[child_idx].declare("<arrow_this>", BindingKind::Param);
        } else {
            self.scopes[child_idx].declare("this", BindingKind::Param);
        }

        let mut param_names = Vec::with_capacity(sig.params.len());
        let mut prelude = Vec::new();
        for (i, ps) in sig.params.iter().enumerate() {
            let has_def = ps.default.is_some();
            let raw_name = match &ps.pat {
                Pat::Ident(s) if !has_def => s.clone(),
                _ => format!("__arg_{i}"),
            };
            self.scopes[child_idx].declare(&raw_name, BindingKind::Param);
            if let Some(ref def) = ps.default {
                if let Pat::Ident(ref s) = ps.pat {
                    prelude.push(Stmt::VarDecl(
                        VarKind::Let,
                        s.clone(),
                        Some(Expr::Ternary(
                            Box::new(Expr::Binary(
                                BinOp::StrictEq,
                                Box::new(Expr::Ident(
                                    raw_name.clone(),
                                    crate::lexer::Span { line: 1, col: 1 },
                                )),
                                Box::new(Expr::Undefined),
                            )),
                            Box::new(def.clone()),
                            Box::new(Expr::Ident(
                                raw_name.clone(),
                                crate::lexer::Span { line: 1, col: 1 },
                            )),
                        )),
                        crate::lexer::Span { line: 1, col: 1 },
                    ));
                } else {
                    prelude.push(Stmt::If(
                        Expr::Binary(
                            BinOp::StrictEq,
                            Box::new(Expr::Ident(
                                raw_name.clone(),
                                crate::lexer::Span { line: 1, col: 1 },
                            )),
                            Box::new(Expr::Undefined),
                        ),
                        Box::new(Stmt::Expr(Expr::Assign(
                            raw_name.clone(),
                            Box::new(def.clone()),
                        ))),
                        None,
                    ));
                }
            }
            if !matches!(ps.pat, Pat::Ident(_)) {
                prelude.push(Stmt::DeclPat(
                    VarKind::Let,
                    ps.pat.clone(),
                    Expr::Ident(raw_name.clone(), crate::lexer::Span { line: 1, col: 1 }),
                    crate::lexer::Span { line: 1, col: 1 },
                ));
            }
            param_names.push(raw_name);
        }
        if let Some(ref rest_n) = sig.rest {
            self.scopes[child_idx].declare(rest_n, BindingKind::Param);
        }

        let mut sub = FnCompiler::new(
            name,
            sig.params.len() as u16,
            self.scopes,
            child_idx,
            self.ctx,
            self.live_imports,
        );
        sub.fn_length = sig.params.iter().take_while(|p| p.default.is_none()).count() as u16;
        sub.is_async = sig.is_async;
        sub.is_generator = sig.is_generator;
        sub.source = sig.source.clone();
        sub.module_url = self.module_url.clone();
        if self.next_fn_needs_super {
            self.next_fn_needs_super = false;
            let sc = sub.alloc_temp();
            sub.ops.push(Op::LoadBool { dst: sc, val: false });
            sub.super_called_reg = Some(sc);
        }
        sub.in_strict = self.in_strict
            || matches!(body.first(), Some(Stmt::Expr(Expr::Str(s))) if s == "use strict");
        sub.super_var = self.super_var.clone();
        if !sig.is_arrow
            && (stmts_mention_ident(&prelude, "arguments")
                || stmts_mention_ident(body, "arguments")
                || stmts_mention_ident(body, "eval"))
        {
            let arg_r = sub.declare_local("arguments", BindingKind::Var);
            sub.ops.push(Op::LoadArguments { dst: arg_r });
        }
        if let Some(ref rest_n) = sig.rest
            && let Some(rest_r) = sub.scopes[sub.scope_idx].lookup_local(rest_n)
        {
            sub.ops.push(Op::LoadRest {
                dst: rest_r,
                start: sig.params.len() as u16,
            });
        }
        if is_fn_expr
            && sub.name != "<anon>"
            && sub.name != "<class>"
            && !sub.name.starts_with("get ")
            && !sub.name.starts_with("set ")
            && sub.scopes[sub.scope_idx].lookup_local(&sub.name).is_none()
            && stmts_mention_ident(body, &sub.name)
        {
            let fname = sub.name.clone();
            let self_r = sub.declare_local(&fname, BindingKind::Var);
            sub.ops.push(Op::LoadSelf { dst: self_r });
        }
        sub.predeclare_tdz(&prelude, true);
        sub.predeclare_tdz(body, true);
        for s in &prelude {
            sub.compile_stmt(s, true)?;
        }
        if sig.is_generator {
            let yr = sub.alloc_temp();
            sub.ops.push(Op::LoadUndef { dst: yr });
            sub.ops.push(Op::Yield { dst: yr, src: yr });
        }
        for s in body {
            if matches!(s, Stmt::FnDecl(..)) {
                continue;
            }
            sub.compile_stmt(s, true)?;
        }
        sub.emit_check_super_called()?;
        let u = sub.alloc_temp();
        sub.ops.push(Op::LoadUndef { dst: u });
        sub.ops.push(Op::Ret { src: u });
        let tmpl = sub.finish_template();
        self.scopes.pop();
        Ok(tmpl)
    }

    fn compile_stmt(&mut self, stmt: &Stmt, is_fn: bool) -> Result<(), String> {
        if self.depth >= MAX_COMPILE_DEPTH {
            return Err("SyntaxError: Maximum compile nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let res = self.compile_stmt_inner(stmt, is_fn);
        self.depth -= 1;
        res
    }

    fn compile_stmt_inner(&mut self, stmt: &Stmt, is_fn: bool) -> Result<(), String> {
        let saved_temp = self.temp_top;
        match stmt {
            Stmt::VarDecl(kind, name, init, _) => {
                if *kind == VarKind::Var && init.is_none() && (is_fn || self.scope_idx > 0) {
                    return Ok(());
                }
                let r = if let Some(init_expr) = init {
                    self.compile_named_init(init_expr, Some(name))?
                } else {
                    let u = self.alloc_temp();
                    self.ops.push(Op::LoadUndef { dst: u });
                    u
                };
                if is_fn || self.scope_idx > 0 || (matches!(kind, VarKind::Let | VarKind::Const) && !self.block_shadows.is_empty()) {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    let dst = if matches!(kind, VarKind::Let | VarKind::Const) {
                        self.declare_block_local(name, bk)
                    } else {
                        self.declare_local(name, bk)
                    };
                    if r != dst {
                        self.ops.push(Op::Move { dst, src: r });
                    }
                } else {
                    let atom = self.ctx.atoms.intern(name);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal {
                        src: r,
                        name: atom,
                        ic,
                    });
                }
            }
            Stmt::DeclPat(kind, pat, init, _) => {
                let r = self.compile_expr(init)?;
                self.compile_pat(*kind, pat, r, is_fn)?;
            }
            Stmt::AssignPat(pat, init) => {
                let r = self.compile_expr(init)?;
                self.compile_assign_pat(pat, r)?;
            }
            Stmt::Expr(e) => {
                let _ = self.compile_expr(e)?;
            }
            Stmt::Multi(ss) => {
                for s in ss {
                    self.compile_stmt(s, is_fn)?;
                }
            }
            Stmt::Block(ss) => {
                if is_fn || self.scope_idx > 0 {
                    self.push_block_scope();
                }
                self.predeclare_block_tdz(ss, is_fn);
                for s in ss {
                    self.compile_stmt(s, is_fn)?;
                }
                if is_fn || self.scope_idx > 0 {
                    self.pop_block_scope_closing_upvals();
                }
            }
            Stmt::If(cond, tb, eb) => {
                let mut end_jumps: Vec<usize> = Vec::new();
                let mut cur_cond = cond;
                let mut cur_then = tb;
                let mut cur_else = eb.as_deref();
                loop {
                    let cr = self.compile_expr(cur_cond)?;
                    let jf = self.ops.len();
                    self.ops.push(Op::JumpIfFalse {
                        cond: cr,
                        target: 0,
                    });
                    self.compile_stmt(cur_then, is_fn)?;
                    if let Some(else_s) = cur_else {
                        let je = self.ops.len();
                        self.ops.push(Op::Jump { target: 0 });
                        end_jumps.push(je);
                        let else_pc = self.ops.len() as u32;
                        self.ops[jf] = Op::JumpIfFalse {
                            cond: cr,
                            target: else_pc,
                        };
                        if let Stmt::If(c2, t2, e2) = else_s {
                            cur_cond = c2;
                            cur_then = t2;
                            cur_else = e2.as_deref();
                            continue;
                        }
                        self.compile_stmt(else_s, is_fn)?;
                    } else {
                        let end_pc = self.ops.len() as u32;
                        self.ops[jf] = Op::JumpIfFalse {
                            cond: cr,
                            target: end_pc,
                        };
                    }
                    break;
                }
                let end_pc = self.ops.len() as u32;
                for je in end_jumps {
                    self.ops[je] = Op::Jump { target: end_pc };
                }
            }
            Stmt::While(cond, body) => {
                let label = self.pending_label.take();
                let start_pc = self.ops.len();
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: Some(start_pc),
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                let cr = self.compile_expr(cond)?;
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse {
                    cond: cr,
                    target: 0,
                });
                self.compile_stmt(body, is_fn)?;
                self.ops.push(Op::Jump {
                    target: start_pc as u32,
                });
                let exit_pc = self.ops.len() as u32;
                self.ops[jf] = Op::JumpIfFalse {
                    cond: cr,
                    target: exit_pc,
                };
                let lctx = self.loop_stack.pop().unwrap();
                for b in lctx.breaks {
                    self.ops[b] = Op::Jump { target: exit_pc };
                }
            }
            Stmt::DoWhile(body, cond) => {
                let label = self.pending_label.take();
                let start_pc = self.ops.len();
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: None,
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                self.compile_stmt(body, is_fn)?;
                let cond_pc = self.ops.len() as u32;
                let cr = self.compile_expr(cond)?;
                self.ops.push(Op::JumpIfTrue {
                    cond: cr,
                    target: start_pc as u32,
                });
                let exit_pc = self.ops.len() as u32;
                let lctx = self.loop_stack.pop().unwrap();
                for c in lctx.continues {
                    self.ops[c] = Op::Jump { target: cond_pc };
                }
                for b in lctx.breaks {
                    self.ops[b] = Op::Jump { target: exit_pc };
                }
            }
            Stmt::For(init, cond, step, body) => {
                let label = self.pending_label.take();
                let has_lexical_init = init.as_deref().is_some_and(|i| match i {
                    Stmt::VarDecl(VarKind::Let | VarKind::Const, ..)
                    | Stmt::DeclPat(VarKind::Let | VarKind::Const, ..) => true,
                    Stmt::Multi(ss) => ss
                        .iter()
                        .any(|s| matches!(s, Stmt::VarDecl(VarKind::Let | VarKind::Const, ..))),
                    _ => false,
                });
                if has_lexical_init {
                    self.push_block_scope();
                }
                let mut let_loop_reg = None;
                if let Some(i) = init {
                    if let Stmt::VarDecl(VarKind::Let, lname, init_expr, _) = i.as_ref() {
                        let r = if let Some(ie) = init_expr {
                            self.compile_expr(ie)?
                        } else {
                            let u = self.alloc_temp();
                            self.ops.push(Op::LoadUndef { dst: u });
                            u
                        };
                        let lreg = self.declare_block_local(lname, BindingKind::Let);
                        if r != lreg {
                            self.ops.push(Op::Move { dst: lreg, src: r });
                        }
                        let_loop_reg = Some(lreg);
                    } else {
                        self.compile_stmt(i, is_fn)?;
                    }
                }
                let cond_pc = self.ops.len();
                let jf = if let Some(c) = cond {
                    let cr = self.compile_expr(c)?;
                    let j = self.ops.len();
                    self.ops.push(Op::JumpIfFalse {
                        cond: cr,
                        target: 0,
                    });
                    Some((j, cr))
                } else {
                    None
                };
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: None,
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                self.compile_stmt(body, is_fn)?;
                let step_pc = self.ops.len() as u32;
                if let Some(reg) = let_loop_reg
                    && self.ops[cond_pc..step_pc as usize].iter().any(|op| matches!(op, Op::Closure { .. }))
                {
                    self.ops.push(Op::CloseUpval { reg });
                }
                if let Some(st) = step {
                    let _ = self.compile_expr(st)?;
                }
                self.ops.push(Op::Jump {
                    target: cond_pc as u32,
                });
                let exit_pc = self.ops.len() as u32;
                if let Some((j, cr)) = jf {
                    self.ops[j] = Op::JumpIfFalse {
                        cond: cr,
                        target: exit_pc,
                    };
                }
                let lctx = self.loop_stack.pop().unwrap();
                for c in lctx.continues {
                    self.ops[c] = Op::Jump { target: step_pc };
                }
                for b in lctx.breaks {
                    self.ops[b] = Op::Jump { target: exit_pc };
                }
                if has_lexical_init {
                    self.pop_block_scope_closing_upvals();
                }
            }
            Stmt::ForOf(kind, var_name, iter_expr, body) => {
                let iter_src = self.compile_expr(iter_expr)?;
                let it_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: it_r, src: iter_src });
                let val_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                let loop_pc = self.ops.len() as u32;
                self.ops.push(Op::IterNext {
                    dst_val: val_r,
                    dst_done: done_r,
                    iter: it_r,
                });
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfTrue {
                    cond: done_r,
                    target: 0,
                });
                let label = self.pending_label.take();
                let push_lex = is_fn || self.scope_idx > 0 || matches!(kind, Some(VarKind::Let | VarKind::Const));
                if push_lex {
                    self.push_block_scope();
                }
                match kind {
                    Some(k) => self.compile_pat(*k, &Pat::Ident(var_name.clone()), val_r, is_fn)?,
                    None => self.compile_assign_pat(&Pat::Ident(var_name.clone()), val_r)?,
                }
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: Some(loop_pc as usize),
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                self.compile_stmt(body, is_fn)?;
                if push_lex {
                    self.pop_block_scope_closing_upvals();
                }
                self.ops.push(Op::Jump { target: loop_pc });
                let exit_pc = self.ops.len() as u32;
                self.ops[j_exit] = Op::JumpIfTrue {
                    cond: done_r,
                    target: exit_pc,
                };
                if let Some(lctx) = self.loop_stack.pop() {
                    for bpc in lctx.breaks {
                        self.ops[bpc] = Op::Jump { target: exit_pc };
                    }
                }
            }
            Stmt::ForAwaitOf(kind, var_name, iter_expr, body) => {
                let iter_src = self.compile_expr(iter_expr)?;
                let it_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: it_r, src: iter_src });
                let next_atom = self.ctx.atoms.intern("next");
                let done_atom = self.ctx.atoms.intern("done");
                let val_atom = self.ctx.atoms.intern("value");
                let loop_pc = self.ops.len() as u32;
                let next_ic = self.alloc_ic();
                let next_fn_r = self.alloc_temp();
                self.ops.push(Op::GetById { dst: next_fn_r, obj: it_r, name: next_atom, ic: next_ic });
                let step_p_r = self.alloc_temp();
                let args_base = self.alloc_temp();
                self.ops.push(Op::Call { dst: step_p_r, callee: next_fn_r, this_reg: it_r, arg_start: args_base, argc: 0 });
                let step_r = self.alloc_temp();
                self.ops.push(Op::Await { dst: step_r, src: step_p_r });
                let done_ic = self.alloc_ic();
                let done_r = self.alloc_temp();
                self.ops.push(Op::GetById { dst: done_r, obj: step_r, name: done_atom, ic: done_ic });
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                let val_ic = self.alloc_ic();
                let raw_val_r = self.alloc_temp();
                self.ops.push(Op::GetById { dst: raw_val_r, obj: step_r, name: val_atom, ic: val_ic });
                let val_r = self.alloc_temp();
                self.ops.push(Op::Await { dst: val_r, src: raw_val_r });
                let label = self.pending_label.take();
                let push_lex = is_fn || self.scope_idx > 0 || matches!(kind, Some(VarKind::Let | VarKind::Const));
                if push_lex {
                    self.push_block_scope();
                }
                match kind {
                    Some(k) => self.compile_pat(*k, &Pat::Ident(var_name.clone()), val_r, is_fn)?,
                    None => self.compile_assign_pat(&Pat::Ident(var_name.clone()), val_r)?,
                }
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: Some(loop_pc as usize),
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                self.compile_stmt(body, is_fn)?;
                if push_lex {
                    self.pop_block_scope_closing_upvals();
                }
                self.ops.push(Op::Jump { target: loop_pc });
                let exit_pc = self.ops.len() as u32;
                self.ops[j_exit] = Op::JumpIfTrue { cond: done_r, target: exit_pc };
                if let Some(lctx) = self.loop_stack.pop() {
                    for bpc in lctx.breaks {
                        self.ops[bpc] = Op::Jump { target: exit_pc };
                    }
                }
            }
            Stmt::ForIn(kind, var_name, obj_expr, body) => {
                let obj_r = self.compile_expr(obj_expr)?;
                let keys_r = self.alloc_temp();
                self.ops.push(Op::ForInKeys { dst: keys_r, obj: obj_r });
                let it_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: it_r, src: keys_r });
                let loop_pc = self.ops.len() as u32;
                let val_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                self.ops.push(Op::IterNext {
                    dst_val: val_r,
                    dst_done: done_r,
                    iter: it_r,
                });
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfTrue {
                    cond: done_r,
                    target: 0,
                });
                let label = self.pending_label.take();
                let push_lex = is_fn || self.scope_idx > 0 || matches!(kind, Some(VarKind::Let | VarKind::Const));
                if push_lex {
                    self.push_block_scope();
                }
                match kind {
                    Some(k) => self.compile_pat(*k, &Pat::Ident(var_name.clone()), val_r, is_fn)?,
                    None => self.compile_assign_pat(&Pat::Ident(var_name.clone()), val_r)?,
                }
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: Some(loop_pc as usize),
                    is_loop: true,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                self.compile_stmt(body, is_fn)?;
                if push_lex {
                    self.pop_block_scope_closing_upvals();
                }
                self.ops.push(Op::Jump { target: loop_pc });
                let exit_pc = self.ops.len() as u32;
                self.ops[j_exit] = Op::JumpIfTrue {
                    cond: done_r,
                    target: exit_pc,
                };
                if let Some(lctx) = self.loop_stack.pop() {
                    for bpc in lctx.breaks {
                        self.ops[bpc] = Op::Jump { target: exit_pc };
                    }
                }
            }
            Stmt::Switch(disc, cases) => {
                let label = self.pending_label.take();
                let dr = self.compile_expr(disc)?;
                let pushed_scope = true;
                self.push_block_scope();
                for (_, ss) in cases {
                    self.predeclare_block_tdz(ss, is_fn);
                }
                self.loop_stack.push(LoopCtx {
                    label,
                    breaks: Vec::new(),
                    continues: Vec::new(),
                    continue_target: None,
                    is_loop: false,
                    try_depth: self.try_depth,
                    finally_depth: self.finally_stack.len(),
                });
                let mut case_jumps = Vec::new();
                let mut def_idx = None;
                for (i, (test, _)) in cases.iter().enumerate() {
                    if let Some(te) = test {
                        let tr = self.compile_expr(te)?;
                        let eq_r = self.alloc_temp();
                        self.ops.push(Op::StrictEq {
                            dst: eq_r,
                            a: dr,
                            b: tr,
                        });
                        let j = self.ops.len();
                        self.ops.push(Op::JumpIfTrue {
                            cond: eq_r,
                            target: 0,
                        });
                        case_jumps.push((i, j, eq_r));
                    } else {
                        def_idx = Some(i);
                    }
                }
                let j_def = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let mut body_pcs = vec![0u32; cases.len()];
                for (i, (_, ss)) in cases.iter().enumerate() {
                    body_pcs[i] = self.ops.len() as u32;
                    for s in ss {
                        self.compile_stmt(s, is_fn)?;
                    }
                }
                let exit_pc = self.ops.len() as u32;
                for (ci, jpc, cond) in case_jumps {
                    self.ops[jpc] = Op::JumpIfTrue {
                        cond,
                        target: body_pcs[ci],
                    };
                }
                self.ops[j_def] = Op::Jump {
                    target: def_idx.map_or(exit_pc, |di| body_pcs[di]),
                };
                let lctx = self.loop_stack.pop().unwrap();
                for b in lctx.breaks {
                    self.ops[b] = Op::Jump { target: exit_pc };
                }
                if pushed_scope {
                    self.pop_block_scope();
                }
            }
            Stmt::Break(lbl) => {
                let target_idx = if let Some(l) = lbl {
                    self.loop_stack.iter().rposition(|c| c.label.as_deref() == Some(l.as_str()))
                } else {
                    self.loop_stack.len().checked_sub(1)
                };
                if let Some(idx) = target_idx {
                    let pops = self.try_depth.saturating_sub(self.loop_stack[idx].try_depth);
                    let fin_start = self.loop_stack[idx].finally_depth;
                    for _ in 0..pops {
                        self.ops.push(Op::PopTry);
                    }
                    self.compile_finally_range(fin_start, is_fn)?;
                    let j = self.ops.len();
                    self.ops.push(Op::Jump { target: 0 });
                    self.loop_stack[idx].breaks.push(j);
                }
            }
            Stmt::Continue(lbl) => {
                let target_idx = if let Some(l) = lbl {
                    self.loop_stack.iter().rposition(|c| c.is_loop && c.label.as_deref() == Some(l.as_str()))
                } else {
                    self.loop_stack.iter().rposition(|c| c.is_loop)
                };
                if let Some(idx) = target_idx {
                    let pops = self.try_depth.saturating_sub(self.loop_stack[idx].try_depth);
                    let fin_start = self.loop_stack[idx].finally_depth;
                    let cont_target = self.loop_stack[idx].continue_target;
                    for _ in 0..pops {
                        self.ops.push(Op::PopTry);
                    }
                    self.compile_finally_range(fin_start, is_fn)?;
                    if let Some(t) = cont_target {
                        self.ops.push(Op::Jump { target: t as u32 });
                    } else {
                        let j = self.ops.len();
                        self.ops.push(Op::Jump { target: 0 });
                        self.loop_stack[idx].continues.push(j);
                    }
                }
            }
            Stmt::Labeled(lbl, inner) => {
                let is_loop_or_switch = matches!(
                    **inner,
                    Stmt::While(..)
                        | Stmt::DoWhile(..)
                        | Stmt::For(..)
                        | Stmt::ForOf(..)
                        | Stmt::ForAwaitOf(..)
                        | Stmt::ForIn(..)
                        | Stmt::Switch(..)
                );
                if is_loop_or_switch {
                    self.pending_label = Some(lbl.clone());
                    self.compile_stmt(inner, is_fn)?;
                    self.pending_label = None;
                } else {
                    self.loop_stack.push(LoopCtx {
                        label: Some(lbl.clone()),
                        breaks: Vec::new(),
                        continues: Vec::new(),
                        continue_target: None,
                        is_loop: false,
                        try_depth: self.try_depth,
                        finally_depth: self.finally_stack.len(),
                    });
                    self.compile_stmt(inner, is_fn)?;
                    let exit_pc = self.ops.len() as u32;
                    let lctx = self.loop_stack.pop().unwrap();
                    for b in lctx.breaks {
                        self.ops[b] = Op::Jump { target: exit_pc };
                    }
                }
            }
            Stmt::FnDecl(name, sig, body, _) => {
                let tmpl = self.compile_fn_template(name.clone(), sig, body, false)?;
                let fn_idx = self.nested_fns.len() as u16;
                self.nested_fns.push(tmpl);
                let dst = if is_fn || self.scope_idx > 0 {
                    if self.in_strict && !self.block_shadows.is_empty() {
                        self.declare_block_local(name, BindingKind::Let)
                    } else {
                        self.declare_local(name, BindingKind::Var)
                    }
                } else {
                    self.alloc_temp()
                };
                self.ops.push(Op::Closure { dst, fn_idx });
                if !(is_fn || self.scope_idx > 0) {
                    let atom = self.ctx.atoms.intern(name);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal {
                        src: dst,
                        name: atom,
                        ic,
                    });
                }
            }
            Stmt::Return(val) => {
                if val.is_none() {
                    self.emit_check_super_called()?;
                }
                if self.in_strict
                    && self.finally_stack.is_empty()
                    && !self.is_async
                    && !self.is_generator
                    && let Some(Expr::Call(callee, args)) = val
                    && !matches!(callee.as_ref(), Expr::Index(..) | Expr::Member(..) | Expr::SuperMember(..))
                    && args.iter().all(|(_, sp)| !sp)
                {
                    let cr = self.compile_expr(callee)?;
                    let this_r = self.alloc_temp();
                    self.ops.push(Op::LoadUndef { dst: this_r });
                    let mut arg_regs = Vec::with_capacity(args.len());
                    for (a, _) in args {
                        let r = self.compile_expr(a)?;
                        let snap = self.alloc_temp();
                        self.ops.push(Op::Move { dst: snap, src: r });
                        arg_regs.push(snap);
                    }
                    let arg_start = self.temp_top;
                    for r in arg_regs {
                        let slot = self.alloc_temp();
                        self.ops.push(Op::Move { dst: slot, src: r });
                    }
                    self.ops.push(Op::TailCall {
                        callee: cr,
                        this_reg: this_r,
                        arg_start,
                        argc: args.len() as u16,
                    });
                    self.temp_top = saved_temp;
                    return Ok(());
                }
                if !self.is_async
                    && !self.is_generator
                    && let Some(Expr::Ternary(cond, t_expr, e_expr)) = val
                {
                    let cr = self.compile_expr(cond)?;
                    let jf = self.ops.len();
                    self.ops.push(Op::JumpIfFalse { cond: cr, target: 0 });
                    self.compile_stmt(&Stmt::Return(Some(t_expr.as_ref().clone())), is_fn)?;
                    let else_pc = self.ops.len() as u32;
                    self.ops[jf] = Op::JumpIfFalse { cond: cr, target: else_pc };
                    self.compile_stmt(&Stmt::Return(Some(e_expr.as_ref().clone())), is_fn)?;
                    self.temp_top = saved_temp;
                    return Ok(());
                }
                let r = if let Some(e) = val {
                    self.compile_expr(e)?
                } else {
                    let u = self.alloc_temp();
                    self.ops.push(Op::LoadUndef { dst: u });
                    u
                };
                self.compile_finally_range(0, is_fn)?;
                self.ops.push(Op::Ret { src: r });
            }
            Stmt::TryCatch(tb, cb, fb) => {
                if let Some(fin_ss) = fb {
                    self.finally_stack.push(fin_ss.clone());
                }
                let err_reg = self.alloc_temp();
                let push_idx = self.ops.len();
                self.ops.push(Op::PushTry {
                    catch_pc: 0,
                    err_reg,
                });
                if is_fn || self.scope_idx > 0 {
                    self.push_block_scope();
                }
                self.predeclare_block_tdz(tb, is_fn);
                self.try_depth += 1;
                for s in tb {
                    self.compile_stmt(s, is_fn)?;
                }
                self.try_depth -= 1;
                if is_fn || self.scope_idx > 0 {
                    self.pop_block_scope_closing_upvals();
                }
                self.ops.push(Op::PopTry);
                let j_after = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let catch_pc = self.ops.len() as u32;
                self.ops[push_idx] = Op::PushTry { catch_pc, err_reg };
                if let Some((epat, catch_ss)) = cb {
                    if let Some(fin_ss) = fb {
                        let catch_err_reg = self.alloc_temp();
                        let catch_push_idx = self.ops.len();
                        self.ops.push(Op::PushTry {
                            catch_pc: 0,
                            err_reg: catch_err_reg,
                        });
                        self.push_block_scope();
                        self.compile_pat(VarKind::Let, epat, err_reg, is_fn)?;
                        self.predeclare_block_tdz(catch_ss, is_fn);
                        for s in catch_ss {
                            self.compile_stmt(s, is_fn)?;
                        }
                        self.pop_block_scope();
                        self.ops.push(Op::PopTry);
                        let j_catch_ok = self.ops.len();
                        self.ops.push(Op::Jump { target: 0 });
                        let catch_throw_pc = self.ops.len() as u32;
                        self.ops[catch_push_idx] = Op::PushTry {
                            catch_pc: catch_throw_pc,
                            err_reg: catch_err_reg,
                        };
                        let _ = self.finally_stack.pop();
                        for s in fin_ss {
                            self.compile_stmt(s, is_fn)?;
                        }
                        self.ops.push(Op::Throw { src: catch_err_reg });
                        self.finally_stack.push(fin_ss.clone());
                        let catch_ok_pc = self.ops.len() as u32;
                        self.ops[j_catch_ok] = Op::Jump { target: catch_ok_pc };
                    } else {
                        self.push_block_scope();
                        self.compile_pat(VarKind::Let, epat, err_reg, is_fn)?;
                        self.predeclare_block_tdz(catch_ss, is_fn);
                        for s in catch_ss {
                            self.compile_stmt(s, is_fn)?;
                        }
                        self.pop_block_scope();
                    }
                } else if let Some(fin_ss) = fb {
                    let _ = self.finally_stack.pop();
                    for s in fin_ss {
                        self.compile_stmt(s, is_fn)?;
                    }
                    self.ops.push(Op::Throw { src: err_reg });
                }
                let after_pc = self.ops.len() as u32;
                self.ops[j_after] = Op::Jump { target: after_pc };
                if let Some(fin_ss) = fb {
                    if cb.is_some() {
                        let _ = self.finally_stack.pop();
                    }
                    for s in fin_ss {
                        self.compile_stmt(s, is_fn)?;
                    }
                }
            }
            Stmt::Throw(e) => {
                let r = self.compile_expr(e)?;
                self.ops.push(Op::Throw { src: r });
            }
            Stmt::With(obj_expr, body) => {
                let r = self.compile_expr(obj_expr)?;
                self.ops.push(Op::PushWith { obj: r });
                self.compile_stmt(body, is_fn)?;
                self.ops.push(Op::PopWith);
            }
            Stmt::Import { .. } => {
                // Handled by module::evaluate_module linker before execution.
            }
            Stmt::ExportDecl(inner) => {
                self.compile_stmt(inner, is_fn)?;
            }
            Stmt::ExportDefault(expr) => {
                let r = self.compile_expr(expr)?;
                let atom = self.ctx.atoms.intern("__export_default__");
                let ic = self.alloc_ic();
                self.ops.push(Op::SetGlobal {
                    src: r,
                    name: atom,
                    ic,
                });
            }
            Stmt::ExportNamed(_, _) => {
                // Handled by module::evaluate_module linker after execution.
            }
            Stmt::ClassDecl {
                name,
                super_class,
                ctor,
                methods,
            } => {
                let pre_reg = if is_fn || self.scope_idx > 0 {
                    Some(
                        self.scopes[self.scope_idx]
                            .lookup_local(name)
                            .unwrap_or_else(|| self.declare_block_local(name, BindingKind::Let)),
                    )
                } else {
                    None
                };
                let cls_r = self.compile_class(Some(name.clone()), super_class.as_ref(), ctor.as_ref(), methods)?;
                if let Some(dst) = pre_reg {
                    if dst != cls_r {
                        self.ops.push(Op::Move { dst, src: cls_r });
                    }
                } else {
                    self.compile_pat(VarKind::Let, &Pat::Ident(name.clone()), cls_r, is_fn)?;
                }
            }
            Stmt::LazyBody => {}
        }
        self.temp_top = saved_temp.max(self.scopes[self.scope_idx].locals.len() as u16);
        Ok(())
    }

    fn compile_assign_pat(&mut self, pat: &Pat, val_reg: Reg) -> Result<(), String> {
        match pat {
            Pat::Elision => {}
            Pat::Ident(n) => {
                if let Some(reg) = self.scopes[self.scope_idx].lookup_local(n) {
                    if reg != val_reg {
                        self.ops.push(Op::Move { dst: reg, src: val_reg });
                    }
                } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, n) {
                    self.ops.push(Op::SetUpval { uv, src: val_reg });
                } else {
                    let atom = self.ctx.atoms.intern(n);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal { src: val_reg, name: atom, ic });
                }
            }
            Pat::Default(inner, def) => {
                let ur = self.alloc_temp();
                self.ops.push(Op::LoadUndef { dst: ur });
                let eq = self.alloc_temp();
                self.ops.push(Op::StrictEq { dst: eq, a: val_reg, b: ur });
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse { cond: eq, target: 0 });
                let inferred = match inner.as_ref() {
                    Pat::Ident(n) => Some(n.as_str()),
                    _ => None,
                };
                let dr = self.compile_named_init(def, inferred)?;
                self.ops.push(Op::Move { dst: val_reg, src: dr });
                let end_pc = self.ops.len() as u32;
                self.ops[jf] = Op::JumpIfFalse { cond: eq, target: end_pc };
                self.compile_assign_pat(inner, val_reg)?;
            }
            Pat::Arr(items) => {
                let iter_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: iter_r, src: val_reg });
                let val_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                self.ops.push(Op::LoadBool { dst: done_r, val: false });
                let mut had_rest = false;
                let arr_err_r = self.alloc_temp();
                let arr_push_idx = self.ops.len();
                self.ops.push(Op::PushTry { catch_pc: 0, err_reg: arr_err_r });
                for (sub, is_rest) in items {
                    if *is_rest {
                        had_rest = true;
                        let rest_arr = self.alloc_temp();
                        self.ops.push(Op::NewArr { dst: rest_arr, start: 0, count: 0 });
                        let loop_start = self.ops.len() as u32;
                        self.ops.push(Op::IterNext { dst_val: val_r, dst_done: done_r, iter: iter_r });
                        let j_done = self.ops.len();
                        self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                        self.ops.push(Op::ArrPush { arr: rest_arr, val: val_r });
                        self.ops.push(Op::Jump { target: loop_start });
                        let after = self.ops.len() as u32;
                        self.ops[j_done] = Op::JumpIfTrue { cond: done_r, target: after };
                        self.compile_assign_pat(sub, rest_arr)?;
                    } else {
                        self.ops.push(Op::IterNext { dst_val: val_r, dst_done: done_r, iter: iter_r });
                        let j_done = self.ops.len();
                        self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                        let elem = self.alloc_temp();
                        self.ops.push(Op::Move { dst: elem, src: val_r });
                        let j_after = self.ops.len();
                        self.ops.push(Op::Jump { target: 0 });
                        let done_pc = self.ops.len() as u32;
                        self.ops[j_done] = Op::JumpIfTrue { cond: done_r, target: done_pc };
                        self.ops.push(Op::LoadUndef { dst: elem });
                        let after_pc = self.ops.len() as u32;
                        self.ops[j_after] = Op::Jump { target: after_pc };
                        self.compile_assign_pat(sub, elem)?;
                    }
                }
                self.ops.push(Op::PopTry);
                if !had_rest {
                    let j_skip = self.ops.len();
                    self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                    self.ops.push(Op::IterClose { iter: iter_r });
                    let end_pc = self.ops.len() as u32;
                    self.ops[j_skip] = Op::JumpIfTrue { cond: done_r, target: end_pc };
                }
                let j_ok = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let catch_pc = self.ops.len() as u32;
                self.ops[arr_push_idx] = Op::PushTry { catch_pc, err_reg: arr_err_r };
                if !had_rest {
                    let j_done_catch = self.ops.len();
                    self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                    let dummy_err = self.alloc_temp();
                    let ic_push = self.ops.len();
                    self.ops.push(Op::PushTry { catch_pc: 0, err_reg: dummy_err });
                    self.ops.push(Op::IterClose { iter: iter_r });
                    self.ops.push(Op::PopTry);
                    let after_ic = self.ops.len() as u32;
                    self.ops[ic_push] = Op::PushTry { catch_pc: after_ic, err_reg: dummy_err };
                    self.ops[j_done_catch] = Op::JumpIfTrue { cond: done_r, target: after_ic };
                }
                self.ops.push(Op::Throw { src: arr_err_r });
                let ok_pc = self.ops.len() as u32;
                self.ops[j_ok] = Op::Jump { target: ok_pc };
            }
            Pat::Obj(fields) => {
                self.ops.push(Op::RequireObj { src: val_reg });
                let mut excluded: Vec<String> = Vec::new();
                for (key, sub, is_rest) in fields {
                    if *is_rest {
                        let rest_r = self.emit_object_rest(val_reg, &excluded);
                        self.compile_assign_pat(sub, rest_r)?;
                    } else {
                        let prop = self.alloc_temp();
                        match key {
                            PatObjKey::Str(k) => {
                                excluded.push(k.clone());
                                let atom = self.ctx.atoms.intern(k);
                                let ic = self.alloc_ic();
                                self.ops.push(Op::GetById { dst: prop, obj: val_reg, name: atom, ic });
                            }
                            PatObjKey::Computed(kexpr) => {
                                let kr = self.compile_expr(kexpr)?;
                                self.ops.push(Op::GetByVal { dst: prop, obj: val_reg, key: kr });
                            }
                        }
                        self.compile_assign_pat(sub, prop)?;
                    }
                }
            }
            Pat::Member(obj, prop) => {
                let obj_r = self.compile_expr(obj)?;
                let atom = self.ctx.atoms.intern(prop);
                let ic = self.alloc_ic();
                self.ops.push(Op::SetById { obj: obj_r, name: atom, val: val_reg, ic });
            }
            Pat::Index(obj, idx) => {
                let obj_r = self.compile_expr(obj)?;
                let idx_r = self.compile_expr(idx)?;
                self.ops.push(Op::SetByVal { obj: obj_r, key: idx_r, val: val_reg });
            }
        }
        Ok(())
    }

    fn emit_object_rest(&mut self, val_reg: Reg, excluded: &[String]) -> Reg {
        let rest_r = self.alloc_temp();
        self.ops.push(Op::NewObj { dst: rest_r });
        let obj_atom = self.ctx.atoms.intern("Object");
        let o_ic = self.alloc_ic();
        let obj_r = self.alloc_temp();
        self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
        let assign_atom = self.ctx.atoms.intern("assign");
        let a_ic = self.alloc_ic();
        let assign_r = self.alloc_temp();
        self.ops.push(Op::GetById { dst: assign_r, obj: obj_r, name: assign_atom, ic: a_ic });
        let arg0 = self.alloc_temp();
        let arg1 = self.alloc_temp();
        self.ops.push(Op::Move { dst: arg0, src: rest_r });
        self.ops.push(Op::Move { dst: arg1, src: val_reg });
        let ignored = self.alloc_temp();
        self.ops.push(Op::Call { dst: ignored, callee: assign_r, this_reg: obj_r, arg_start: arg0, argc: 2 });
        for k in excluded {
            let atom = self.ctx.atoms.intern(k);
            let del_dst = self.alloc_temp();
            self.ops.push(Op::DeleteById { dst: del_dst, obj: rest_r, name: atom });
        }
        rest_r
    }

    fn compile_pat(
        &mut self,
        kind: VarKind,
        pat: &Pat,
        val_reg: Reg,
        is_fn: bool,
    ) -> Result<(), String> {
        match pat {
            Pat::Elision => {}
            Pat::Ident(n) => {
                if is_fn || self.scope_idx > 0 || (matches!(kind, VarKind::Let | VarKind::Const) && !self.block_shadows.is_empty()) {
                    let bk = match kind {
                        VarKind::Let => BindingKind::Let,
                        VarKind::Const => BindingKind::Const,
                        VarKind::Var => BindingKind::Var,
                    };
                    let dst = if matches!(kind, VarKind::Let | VarKind::Const) {
                        self.declare_block_local(n, bk)
                    } else {
                        self.declare_local(n, bk)
                    };
                    if dst != val_reg {
                        self.ops.push(Op::Move { dst, src: val_reg });
                    }
                } else {
                    let atom = self.ctx.atoms.intern(n);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal {
                        src: val_reg,
                        name: atom,
                        ic,
                    });
                }
            }
            Pat::Default(inner, def) => {
                let ur = self.alloc_temp();
                self.ops.push(Op::LoadUndef { dst: ur });
                let eq = self.alloc_temp();
                self.ops.push(Op::StrictEq {
                    dst: eq,
                    a: val_reg,
                    b: ur,
                });
                let jf = self.ops.len();
                self.ops.push(Op::JumpIfFalse {
                    cond: eq,
                    target: 0,
                });
                let inferred = match inner.as_ref() {
                    Pat::Ident(n) => Some(n.as_str()),
                    _ => None,
                };
                let dr = self.compile_named_init(def, inferred)?;
                self.ops.push(Op::Move {
                    dst: val_reg,
                    src: dr,
                });
                let end_pc = self.ops.len() as u32;
                self.ops[jf] = Op::JumpIfFalse {
                    cond: eq,
                    target: end_pc,
                };
                self.compile_pat(kind, inner, val_reg, is_fn)?;
            }
            Pat::Arr(items) => {
                let iter_r = self.alloc_temp();
                self.ops.push(Op::GetIter {
                    dst: iter_r,
                    src: val_reg,
                });
                let val_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                self.ops.push(Op::LoadBool { dst: done_r, val: false });
                let mut had_rest = false;
                let arr_err_r = self.alloc_temp();
                let arr_push_idx = self.ops.len();
                self.ops.push(Op::PushTry { catch_pc: 0, err_reg: arr_err_r });
                for (sub, is_rest) in items {
                    if *is_rest {
                        had_rest = true;
                        let rest_arr = self.alloc_temp();
                        self.ops.push(Op::NewArr {
                            dst: rest_arr,
                            start: 0,
                            count: 0,
                        });
                        let loop_pc = self.ops.len() as u32;
                        self.ops.push(Op::IterNext {
                            dst_val: val_r,
                            dst_done: done_r,
                            iter: iter_r,
                        });
                        let j_exit = self.ops.len();
                        self.ops.push(Op::JumpIfTrue {
                            cond: done_r,
                            target: 0,
                        });
                        self.ops.push(Op::ArrPush {
                            arr: rest_arr,
                            val: val_r,
                        });
                        self.ops.push(Op::Jump { target: loop_pc });
                        let exit_pc = self.ops.len() as u32;
                        self.ops[j_exit] = Op::JumpIfTrue {
                            cond: done_r,
                            target: exit_pc,
                        };
                        self.compile_pat(kind, sub, rest_arr, is_fn)?;
                    } else {
                        self.ops.push(Op::IterNext {
                            dst_val: val_r,
                            dst_done: done_r,
                            iter: iter_r,
                        });
                        let j_done = self.ops.len();
                        self.ops.push(Op::JumpIfTrue {
                            cond: done_r,
                            target: 0,
                        });
                        let elem = self.alloc_temp();
                        self.ops.push(Op::Move {
                            dst: elem,
                            src: val_r,
                        });
                        let j_after = self.ops.len();
                        self.ops.push(Op::Jump { target: 0 });
                        let done_pc = self.ops.len() as u32;
                        self.ops[j_done] = Op::JumpIfTrue {
                            cond: done_r,
                            target: done_pc,
                        };
                        self.ops.push(Op::LoadUndef { dst: elem });
                        let after_pc = self.ops.len() as u32;
                        self.ops[j_after] = Op::Jump { target: after_pc };
                        self.compile_pat(kind, sub, elem, is_fn)?;
                    }
                }
                self.ops.push(Op::PopTry);
                if !had_rest {
                    let j_skip = self.ops.len();
                    self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                    self.ops.push(Op::IterClose { iter: iter_r });
                    let end_pc = self.ops.len() as u32;
                    self.ops[j_skip] = Op::JumpIfTrue { cond: done_r, target: end_pc };
                }
                let j_ok = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let catch_pc = self.ops.len() as u32;
                self.ops[arr_push_idx] = Op::PushTry { catch_pc, err_reg: arr_err_r };
                if !had_rest {
                    let j_done_catch = self.ops.len();
                    self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                    let dummy_err = self.alloc_temp();
                    let ic_push = self.ops.len();
                    self.ops.push(Op::PushTry { catch_pc: 0, err_reg: dummy_err });
                    self.ops.push(Op::IterClose { iter: iter_r });
                    self.ops.push(Op::PopTry);
                    let after_ic = self.ops.len() as u32;
                    self.ops[ic_push] = Op::PushTry { catch_pc: after_ic, err_reg: dummy_err };
                    self.ops[j_done_catch] = Op::JumpIfTrue { cond: done_r, target: after_ic };
                }
                self.ops.push(Op::Throw { src: arr_err_r });
                let ok_pc = self.ops.len() as u32;
                self.ops[j_ok] = Op::Jump { target: ok_pc };
            }
            Pat::Obj(fields) => {
                self.ops.push(Op::RequireObj { src: val_reg });
                let mut excluded: Vec<String> = Vec::new();
                for (key, sub, is_rest) in fields {
                    if *is_rest {
                        let rest_r = self.emit_object_rest(val_reg, &excluded);
                        self.compile_pat(kind, sub, rest_r, is_fn)?;
                    } else {
                        let prop = self.alloc_temp();
                        match key {
                            PatObjKey::Str(k) => {
                                excluded.push(k.clone());
                                let atom = self.ctx.atoms.intern(k);
                                let ic = self.alloc_ic();
                                self.ops.push(Op::GetById {
                                    dst: prop,
                                    obj: val_reg,
                                    name: atom,
                                    ic,
                                });
                            }
                            PatObjKey::Computed(kexpr) => {
                                let kr = self.compile_expr(kexpr)?;
                                self.ops.push(Op::GetByVal {
                                    dst: prop,
                                    obj: val_reg,
                                    key: kr,
                                });
                            }
                        }
                        self.compile_pat(kind, sub, prop, is_fn)?;
                    }
                }
            }
            Pat::Member(obj, prop) => {
                let obj_r = self.compile_expr(obj)?;
                let atom = self.ctx.atoms.intern(prop);
                let ic = self.alloc_ic();
                self.ops.push(Op::SetById { obj: obj_r, name: atom, val: val_reg, ic });
            }
            Pat::Index(obj, idx) => {
                let obj_r = self.compile_expr(obj)?;
                let idx_r = self.compile_expr(idx)?;
                self.ops.push(Op::SetByVal { obj: obj_r, key: idx_r, val: val_reg });
            }
        }
        Ok(())
    }

    fn compile_named_init(&mut self, init: &Expr, inferred_name: Option<&str>) -> Result<Reg, String> {
        if let Some(name) = inferred_name {
            match init {
                Expr::ClassExpr {
                    name: None,
                    super_class,
                    ctor,
                    methods,
                } if !methods.iter().any(|m| m.is_static && m.name == "name") => {
                    return self.compile_class(
                        Some(name.to_string()),
                        super_class.as_deref(),
                        ctor.as_ref(),
                        methods,
                    );
                }
                Expr::Func(None, sig, body) => {
                    let mut tmpl = self.compile_fn_template("<anon>".to_string(), sig, body, true)?;
                    tmpl.name = name.to_string();
                    let fn_idx = self.nested_fns.len() as u16;
                    self.nested_fns.push(tmpl);
                    let fd = self.alloc_temp();
                    self.ops.push(Op::Closure { dst: fd, fn_idx });
                    return Ok(fd);
                }
                _ => {}
            }
        }
        self.compile_expr(init)
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<Reg, String> {
        if self.depth >= MAX_COMPILE_DEPTH {
            return Err("SyntaxError: Maximum compile nesting depth exceeded".to_string());
        }
        self.depth += 1;
        let res = self.compile_expr_inner(expr);
        self.depth -= 1;
        res
    }

    fn compile_expr_inner(&mut self, expr: &Expr) -> Result<Reg, String> {
        let dst = self.alloc_temp();
        match expr {
            Expr::Num(n) => {
                let v = Value::from_f64(*n);
                if let Some(i) = v.as_i32() {
                    self.ops.push(Op::LoadI32 { dst, val: i });
                } else {
                    let k = self.add_const(v);
                    self.ops.push(Op::LoadK { dst, k });
                }
            }
            Expr::BigInt(s) => {
                let parsed = crate::bigint::BigIntVal::parse_js_literal(s)
                    .unwrap_or_else(crate::bigint::BigIntVal::zero);
                let bi = self
                    .ctx
                    .heap
                    .alloc(GcKind::BigInt, crate::value::JsBigInt(parsed));
                let k = self.add_const(bi.as_value());
                self.ops.push(Op::LoadK { dst, k });
            }
            Expr::RegExp(pat, flags) => {
                let ps = JsString::from_str_alloc(self.ctx.heap, pat);
                let fs = JsString::from_str_alloc(self.ctx.heap, flags);
                let pk = self.add_const(ps.as_value());
                let fk = self.add_const(fs.as_value());
                self.ops.push(Op::NewRegExp {
                    dst,
                    pat: pk,
                    flags: fk,
                });
            }
            Expr::DeleteProp(obj, key) => {
                let or = self.compile_expr(obj)?;
                if let Expr::Str(prop) = key.as_ref() {
                    let atom = self.ctx.atoms.intern(prop);
                    self.ops.push(Op::DeleteById { dst, obj: or, name: atom });
                } else {
                    let kr = self.compile_expr(key)?;
                    self.ops.push(Op::DeleteByVal { dst, obj: or, key: kr });
                }
            }
            Expr::Await(inner) => {
                let src = self.compile_expr(inner)?;
                self.ops.push(Op::Await { dst, src });
            }
            Expr::Yield(inner) => {
                let src = if let Some(e) = inner {
                    self.compile_expr(e)?
                } else {
                    let u = self.alloc_temp();
                    self.ops.push(Op::LoadUndef { dst: u });
                    u
                };
                self.ops.push(Op::Yield { dst, src });
            }
            Expr::YieldStar(inner) => {
                let ir = self.compile_expr(inner)?;
                let it_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: it_r, src: ir });
                let next_atom = self.ctx.atoms.intern("next");
                let done_atom = self.ctx.atoms.intern("done");
                let val_atom = self.ctx.atoms.intern("value");
                let next_ic = self.alloc_ic();
                let next_fn_r = self.alloc_temp();
                self.ops.push(Op::GetById { dst: next_fn_r, obj: it_r, name: next_atom, ic: next_ic });
                let recv_r = self.alloc_temp();
                self.ops.push(Op::LoadUndef { dst: recv_r });
                let has_recv_r = self.alloc_temp();
                self.ops.push(Op::LoadBool { dst: has_recv_r, val: false });
                let step_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                let val_r = self.alloc_temp();

                let loop_pc = self.ops.len() as u32;
                let j_first = self.ops.len();
                self.ops.push(Op::JumpIfFalse { cond: has_recv_r, target: 0 });
                let arg0 = self.alloc_temp();
                self.ops.push(Op::Move { dst: arg0, src: recv_r });
                self.ops.push(Op::Call { dst: step_r, callee: next_fn_r, this_reg: it_r, arg_start: arg0, argc: 1 });
                let j_after_call = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });

                let first_pc = self.ops.len() as u32;
                self.ops[j_first] = Op::JumpIfFalse { cond: has_recv_r, target: first_pc };
                self.ops.push(Op::LoadBool { dst: has_recv_r, val: true });
                let arg_empty = self.alloc_temp();
                self.ops.push(Op::Call { dst: step_r, callee: next_fn_r, this_reg: it_r, arg_start: arg_empty, argc: 0 });

                let after_call_pc = self.ops.len() as u32;
                self.ops[j_after_call] = Op::Jump { target: after_call_pc };
                let done_ic = self.alloc_ic();
                self.ops.push(Op::GetById { dst: done_r, obj: step_r, name: done_atom, ic: done_ic });
                let val_ic = self.alloc_ic();
                self.ops.push(Op::GetById { dst: val_r, obj: step_r, name: val_atom, ic: val_ic });
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfTrue { cond: done_r, target: 0 });
                self.ops.push(Op::Yield { dst: recv_r, src: val_r });
                self.ops.push(Op::Jump { target: loop_pc });
                let exit_pc = self.ops.len() as u32;
                self.ops[j_exit] = Op::JumpIfTrue { cond: done_r, target: exit_pc };
                self.ops.push(Op::Move { dst, src: val_r });
            }
            Expr::Str(s) => {
                let js_s = JsString::from_str_alloc(self.ctx.heap, s);
                let k = self.add_const(js_s.as_value());
                self.ops.push(Op::LoadK { dst, k });
            }
            Expr::Template(parts, exprs) => {
                let first = JsString::from_str_alloc(
                    self.ctx.heap,
                    parts.first().map_or("", String::as_str),
                );
                let k = self.add_const(first.as_value());
                self.ops.push(Op::LoadK { dst, k });
                for (i, e) in exprs.iter().enumerate() {
                    let er = self.compile_expr(e)?;
                    self.ops.push(Op::Add { dst, a: dst, b: er });
                    if let Some(p) = parts.get(i + 1)
                        && !p.is_empty() {
                            let ps = JsString::from_str_alloc(self.ctx.heap, p);
                            let pk = self.add_const(ps.as_value());
                            let pr = self.alloc_temp();
                            self.ops.push(Op::LoadK { dst: pr, k: pk });
                            self.ops.push(Op::Add { dst, a: dst, b: pr });
                        }
                }
            }
            Expr::Bool(b) => self.ops.push(Op::LoadBool { dst, val: *b }),
            Expr::Null => self.ops.push(Op::LoadNull { dst }),
            Expr::Undefined => self.ops.push(Op::LoadUndef { dst }),
            Expr::Hole => self.ops.push(Op::LoadTdz { dst }),
            Expr::This => {
                self.emit_check_super_called()?;
                if let Some(local) = self.scopes[self.scope_idx].lookup_local("this") {
                    self.ops.push(Op::Move { dst, src: local });
                } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, "this") {
                    self.ops.push(Op::GetUpval { dst, uv });
                } else {
                    self.ops.push(Op::Move { dst, src: 0 });
                }
            }
            Expr::Ident(name, span) => {
                self.sync_span(*span);
                if let Some(local) = self.scopes[self.scope_idx].lookup_local(name) {
                    if self.tdz_locals.contains(&local) {
                        self.ops.push(Op::CheckTdz { reg: local });
                    }
                    return Ok(local);
                } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, name) {
                    self.ops.push(Op::GetUpval { dst, uv });
                } else if let Some((_, ns_param, imp_name)) = self.live_imports.iter().find(|(loc, _, _)| loc == name) {
                    let m = Expr::Member(
                        Box::new(Expr::Ident(ns_param.clone(), *span)),
                        imp_name.clone(),
                    );
                    return self.compile_expr(&m);
                } else {
                    let atom = self.ctx.atoms.intern(name);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::GetGlobal { dst, name: atom, ic });
                }
            }
            Expr::Assign(name, rhs) => {
                let r = self.compile_expr(rhs)?;
                if let Some(local) = self.scopes[self.scope_idx].lookup_local(name) {
                    if self.tdz_locals.contains(&local) {
                        self.ops.push(Op::CheckTdz { reg: local });
                    }
                    self.ops.push(Op::Move { dst: local, src: r });
                    self.ops.push(Op::Move { dst, src: local });
                } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, name) {
                    self.ops.push(Op::SetUpval { src: r, uv });
                    self.ops.push(Op::Move { dst, src: r });
                } else {
                    let atom = self.ctx.atoms.intern(name);
                    self.ops.push(Op::SetGlobal {
                        src: r,
                        name: atom,
                        ic: u16::MAX,
                    });
                    self.ops.push(Op::Move { dst, src: r });
                }
            }
            Expr::CompoundAssign(name, op, rhs) => {
                let cur = self.compile_expr(&Expr::Ident(
                    name.clone(),
                    crate::lexer::Span { line: 1, col: 1 },
                ))?;
                let rv = self.compile_expr(rhs)?;
                self.emit_binop(*op, dst, cur, rv);
                if let Some(local) = self.scopes[self.scope_idx].lookup_local(name) {
                    self.ops.push(Op::Move {
                        dst: local,
                        src: dst,
                    });
                } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, name) {
                    self.ops.push(Op::SetUpval { src: dst, uv });
                } else {
                    let atom = self.ctx.atoms.intern(name);
                    let ic = self.alloc_ic();
                    self.ops.push(Op::SetGlobal {
                        src: dst,
                        name: atom,
                        ic,
                    });
                }
            }
            Expr::Update(target, is_inc, is_prefix) => {
                match target.as_ref() {
                    Expr::Ident(name, sp) => {
                        if let Some(local) = self.scopes[self.scope_idx].lookup_local(name) {
                            self.ops.push(Op::UpdateLocal {
                                dst,
                                reg: local,
                                delta: if *is_inc { 1 } else { -1 },
                                is_prefix: *is_prefix,
                            });
                            return Ok(dst);
                        }
                        let cur = self.compile_expr(&Expr::Ident(name.clone(), *sp))?;
                        let tmp = self.alloc_temp();
                        self.ops.push(Op::Move { dst: tmp, src: cur });
                        self.ops.push(Op::UpdateLocal {
                            dst,
                            reg: tmp,
                            delta: if *is_inc { 1 } else { -1 },
                            is_prefix: *is_prefix,
                        });
                        if let Some(local) = self.scopes[self.scope_idx].lookup_local(name) {
                            self.ops.push(Op::Move { dst: local, src: tmp });
                        } else if let Some(uv) = resolve_upvalue(self.scopes, self.scope_idx, name) {
                            self.ops.push(Op::SetUpval { src: tmp, uv });
                        } else {
                            let atom = self.ctx.atoms.intern(name);
                            let ic = self.alloc_ic();
                            self.ops.push(Op::SetGlobal { src: tmp, name: atom, ic });
                        }
                    }
                    Expr::Member(obj, prop) => {
                        let obj_r = self.compile_expr(obj)?;
                        let atom = self.ctx.atoms.intern(prop);
                        let get_ic = self.alloc_ic();
                        let cur = self.alloc_temp();
                        self.ops.push(Op::GetById { dst: cur, obj: obj_r, name: atom, ic: get_ic });
                        self.ops.push(Op::UpdateLocal {
                            dst,
                            reg: cur,
                            delta: if *is_inc { 1 } else { -1 },
                            is_prefix: *is_prefix,
                        });
                        let set_ic = self.alloc_ic();
                        self.ops.push(Op::SetById { obj: obj_r, name: atom, val: cur, ic: set_ic });
                    }
                    Expr::Index(obj, idx) => {
                        let obj_r = self.compile_expr(obj)?;
                        let idx_r = self.compile_expr(idx)?;
                        self.ops.push(Op::ToPropKey { dst: idx_r, src: idx_r });
                        let cur = self.alloc_temp();
                        self.ops.push(Op::GetByVal { dst: cur, obj: obj_r, key: idx_r });
                        self.ops.push(Op::UpdateLocal {
                            dst,
                            reg: cur,
                            delta: if *is_inc { 1 } else { -1 },
                            is_prefix: *is_prefix,
                        });
                        self.ops.push(Op::SetByVal { obj: obj_r, key: idx_r, val: cur });
                    }
                    _ => return Err("SyntaxError: invalid update target".to_string()),
                }
            }
            Expr::Unary(op, inner) => {
                if matches!(op, UnaryOp::Typeof)
                    && let Expr::Ident(name, _) = inner.as_ref()
                    && self.scopes[self.scope_idx].lookup_local(name).is_none()
                    && resolve_upvalue(self.scopes, self.scope_idx, name).is_none()
                {
                    let atom = self.ctx.atoms.intern(name);
                    self.ops.push(Op::TypeOfGlobal { dst, name: atom });
                } else {
                    let r = self.compile_expr(inner)?;
                    match op {
                        UnaryOp::Neg => self.ops.push(Op::Neg { dst, src: r }),
                        UnaryOp::Not => self.ops.push(Op::Not { dst, src: r }),
                        UnaryOp::BitNot => self.ops.push(Op::BitNot { dst, src: r }),
                        UnaryOp::Typeof => self.ops.push(Op::TypeOf { dst, src: r }),
                        UnaryOp::Void => self.ops.push(Op::LoadUndef { dst }),
                    }
                }
            }
            Expr::Binary(BinOp::And, _, _) => {
                let mut chain: Vec<&Expr> = Vec::new();
                let mut cur = expr;
                while let Expr::Binary(BinOp::And, bl, br) = cur {
                    chain.push(br.as_ref());
                    cur = bl.as_ref();
                }
                let lr = self.compile_expr(cur)?;
                self.ops.push(Op::Move { dst, src: lr });
                let mut jumps = Vec::with_capacity(chain.len());
                for br in chain.into_iter().rev() {
                    let jf = self.ops.len();
                    self.ops.push(Op::JumpIfFalse { cond: dst, target: 0 });
                    jumps.push(jf);
                    let rr = self.compile_expr(br)?;
                    self.ops.push(Op::Move { dst, src: rr });
                }
                let end = self.ops.len() as u32;
                for jf in jumps {
                    self.ops[jf] = Op::JumpIfFalse { cond: dst, target: end };
                }
            }
            Expr::Binary(BinOp::Or, _, _) => {
                let mut chain: Vec<&Expr> = Vec::new();
                let mut cur = expr;
                while let Expr::Binary(BinOp::Or, bl, br) = cur {
                    chain.push(br.as_ref());
                    cur = bl.as_ref();
                }
                let lr = self.compile_expr(cur)?;
                self.ops.push(Op::Move { dst, src: lr });
                let mut jumps = Vec::with_capacity(chain.len());
                for br in chain.into_iter().rev() {
                    let jt = self.ops.len();
                    self.ops.push(Op::JumpIfTrue { cond: dst, target: 0 });
                    jumps.push(jt);
                    let rr = self.compile_expr(br)?;
                    self.ops.push(Op::Move { dst, src: rr });
                }
                let end = self.ops.len() as u32;
                for jt in jumps {
                    self.ops[jt] = Op::JumpIfTrue { cond: dst, target: end };
                }
            }
            Expr::Binary(BinOp::Nullish, _, _) => {
                let mut chain: Vec<&Expr> = Vec::new();
                let mut cur = expr;
                while let Expr::Binary(BinOp::Nullish, bl, br) = cur {
                    chain.push(br.as_ref());
                    cur = bl.as_ref();
                }
                let lr = self.compile_expr(cur)?;
                self.ops.push(Op::Move { dst, src: lr });
                let mut end_jumps = Vec::with_capacity(chain.len());
                for br in chain.into_iter().rev() {
                    let jn = self.ops.len();
                    self.ops.push(Op::JumpIfNullish { cond: dst, target: 0 });
                    let je = self.ops.len();
                    self.ops.push(Op::Jump { target: 0 });
                    end_jumps.push(je);
                    let null_pc = self.ops.len() as u32;
                    self.ops[jn] = Op::JumpIfNullish { cond: dst, target: null_pc };
                    let rr = self.compile_expr(br)?;
                    self.ops.push(Op::Move { dst, src: rr });
                }
                let end = self.ops.len() as u32;
                for je in end_jumps {
                    self.ops[je] = Op::Jump { target: end };
                }
            }
            Expr::Binary(op, l, r) => {
                if !matches!(op, BinOp::And | BinOp::Or | BinOp::Nullish) {
                    let mut chain: Vec<(BinOp, &Expr)> = Vec::new();
                    let mut cur = expr;
                    while let Expr::Binary(bop, bl, br) = cur {
                        if matches!(bop, BinOp::And | BinOp::Or | BinOp::Nullish) {
                            break;
                        }
                        chain.push((*bop, br.as_ref()));
                        cur = bl.as_ref();
                    }
                    if chain.len() > 1 {
                        let mut acc = self.compile_expr(cur)?;
                        for (bop, br) in chain.into_iter().rev() {
                            let rr = self.compile_expr(br)?;
                            let tmp = self.alloc_temp();
                            self.emit_binop(bop, tmp, acc, rr);
                            acc = tmp;
                        }
                        self.ops.push(Op::Move { dst, src: acc });
                        return Ok(dst);
                    }
                }
                if let Expr::Num(n) = r.as_ref()
                    && libm::trunc(*n) == *n
                    && *n >= i32::MIN as f64
                    && *n <= i32::MAX as f64
                {
                    let imm = *n as i32;
                    match op {
                        BinOp::Add => {
                            let lr = self.compile_expr(l)?;
                            self.ops.push(Op::AddImm { dst, a: lr, imm });
                            return Ok(dst);
                        }
                        BinOp::Sub => {
                            let lr = self.compile_expr(l)?;
                            self.ops.push(Op::SubImm { dst, a: lr, imm });
                            return Ok(dst);
                        }
                        BinOp::Lt => {
                            let lr = self.compile_expr(l)?;
                            self.ops.push(Op::LtImm { dst, a: lr, imm });
                            return Ok(dst);
                        }
                        _ => {}
                    }
                }
                let lr = self.compile_expr(l)?;
                let rr = self.compile_expr(r)?;
                self.emit_binop(*op, dst, lr, rr);
            }
            Expr::Ternary(_, _, _) => {
                let mut cur = expr;
                let mut end_jumps = Vec::new();
                while let Expr::Ternary(c, t, f) = cur {
                    let cr = self.compile_expr(c)?;
                    let jf = self.ops.len();
                    self.ops.push(Op::JumpIfFalse {
                        cond: cr,
                        target: 0,
                    });
                    let tr = self.compile_expr(t)?;
                    self.ops.push(Op::Move { dst, src: tr });
                    let je = self.ops.len();
                    self.ops.push(Op::Jump { target: 0 });
                    end_jumps.push(je);
                    let f_pc = self.ops.len() as u32;
                    self.ops[jf] = Op::JumpIfFalse {
                        cond: cr,
                        target: f_pc,
                    };
                    cur = f.as_ref();
                }
                let fr = self.compile_expr(cur)?;
                self.ops.push(Op::Move { dst, src: fr });
                let end = self.ops.len() as u32;
                for je in end_jumps {
                    self.ops[je] = Op::Jump { target: end };
                }
            }
            Expr::Seq(items) => {
                let mut last = dst;
                for item in items {
                    last = self.compile_expr(item)?;
                }
                if last != dst {
                    self.ops.push(Op::Move { dst, src: last });
                }
            }
            Expr::Array(items) => {
                if items.len() > 64 || items.iter().any(|(_, spread)| *spread) {
                    self.compile_array_with_spread(dst, items)?;
                } else {
                    let saved_top = self.temp_top;
                    let mut item_regs = Vec::with_capacity(items.len());
                    for (it, _) in items {
                        item_regs.push(self.compile_expr(it)?);
                    }
                    let start = self.temp_top;
                    for r in item_regs {
                        let slot = self.alloc_temp();
                        if r != slot {
                            self.ops.push(Op::Move { dst: slot, src: r });
                        }
                    }
                    self.ops.push(Op::NewArr {
                        dst,
                        start,
                        count: items.len() as u16,
                    });
                    self.temp_top = saved_top;
                }
            }
            Expr::Object(entries) => {
                self.ops.push(Op::NewObj { dst });
                let saved_top = self.temp_top;
                for ent in entries {
                    self.temp_top = saved_top;
                    match ent {
                        ObjEntry::Prop(k, v) => {
                            let vr = if let Expr::Func(None, sig, body) = v {
                                let tmpl = self.compile_fn_template(k.clone(), sig, body, false)?;
                                let fn_idx = self.nested_fns.len() as u16;
                                self.nested_fns.push(tmpl);
                                let fd = self.alloc_temp();
                                self.ops.push(Op::Closure { dst: fd, fn_idx });
                                fd
                            } else {
                                self.compile_expr(v)?
                            };
                            let atom = self.ctx.atoms.intern(k);
                            let ic = self.alloc_ic();
                            self.ops.push(Op::SetById {
                                obj: dst,
                                name: atom,
                                val: vr,
                                ic,
                            });
                        }
                        ObjEntry::Computed(k, v) => {
                            let kr = self.compile_expr(k)?;
                            let vr = self.compile_expr(v)?;
                            self.ops.push(Op::SetByVal {
                                obj: dst,
                                key: kr,
                                val: vr,
                            });
                        }
                        ObjEntry::Getter(prop, sig, body) => {
                            let tmpl = self.compile_fn_template(format!("get {prop}"), sig, body, false)?;
                            let fn_idx = self.nested_fns.len() as u16;
                            self.nested_fns.push(tmpl);
                            let fn_r = self.alloc_temp();
                            self.ops.push(Op::Closure { dst: fn_r, fn_idx });
                            self.emit_define_accessor(dst, prop, fn_r, true, true);
                        }
                        ObjEntry::Setter(prop, sig, body) => {
                            let tmpl = self.compile_fn_template(format!("set {prop}"), sig, body, false)?;
                            let fn_idx = self.nested_fns.len() as u16;
                            self.nested_fns.push(tmpl);
                            let fn_r = self.alloc_temp();
                            self.ops.push(Op::Closure { dst: fn_r, fn_idx });
                            self.emit_define_accessor(dst, prop, fn_r, false, true);
                        }
                        ObjEntry::ComputedGetter(kexpr, sig, body) | ObjEntry::ComputedSetter(kexpr, sig, body) => {
                            let is_get = matches!(ent, ObjEntry::ComputedGetter(..));
                            let kr = self.compile_expr(kexpr)?;
                            let label = if is_get { "get" } else { "set" };
                            let tmpl = self.compile_fn_template(label.to_string(), sig, body, false)?;
                            let fn_idx = self.nested_fns.len() as u16;
                            self.nested_fns.push(tmpl);
                            let fn_r = self.alloc_temp();
                            self.ops.push(Op::Closure { dst: fn_r, fn_idx });
                            let desc_r = self.alloc_temp();
                            self.ops.push(Op::NewObj { dst: desc_r });
                            let acc_atom = self.ctx.atoms.intern(label);
                            let ic1 = self.alloc_ic();
                            self.ops.push(Op::SetById { obj: desc_r, name: acc_atom, val: fn_r, ic: ic1 });
                            let true_r = self.alloc_temp();
                            self.ops.push(Op::LoadBool { dst: true_r, val: true });
                            let enum_atom = self.ctx.atoms.intern("enumerable");
                            let ic2 = self.alloc_ic();
                            self.ops.push(Op::SetById { obj: desc_r, name: enum_atom, val: true_r, ic: ic2 });
                            let cfg_atom = self.ctx.atoms.intern("configurable");
                            let ic3 = self.alloc_ic();
                            self.ops.push(Op::SetById { obj: desc_r, name: cfg_atom, val: true_r, ic: ic3 });
                            let obj_atom = self.ctx.atoms.intern("Object");
                            let o_ic = self.alloc_ic();
                            let obj_r = self.alloc_temp();
                            self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
                            let dp_atom = self.ctx.atoms.intern("defineProperty");
                            let dp_ic = self.alloc_ic();
                            let dp_r = self.alloc_temp();
                            self.ops.push(Op::GetById { dst: dp_r, obj: obj_r, name: dp_atom, ic: dp_ic });
                            let args_base = self.alloc_temp();
                            let a1 = self.alloc_temp();
                            let a2 = self.alloc_temp();
                            self.ops.push(Op::Move { dst: args_base, src: dst });
                            self.ops.push(Op::Move { dst: a1, src: kr });
                            self.ops.push(Op::Move { dst: a2, src: desc_r });
                            let ignored = self.alloc_temp();
                            self.ops.push(Op::Call { dst: ignored, callee: dp_r, this_reg: obj_r, arg_start: args_base, argc: 3 });
                        }
                        ObjEntry::Spread(expr) => {
                            let sr = self.compile_expr(expr)?;
                            let obj_atom = self.ctx.atoms.intern("Object");
                            let o_ic = self.alloc_ic();
                            let obj_r = self.alloc_temp();
                            self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
                            let assign_atom = self.ctx.atoms.intern("assign");
                            let a_ic = self.alloc_ic();
                            let assign_r = self.alloc_temp();
                            self.ops.push(Op::GetById { dst: assign_r, obj: obj_r, name: assign_atom, ic: a_ic });
                            let a0 = self.alloc_temp();
                            let a1 = self.alloc_temp();
                            self.ops.push(Op::Move { dst: a0, src: dst });
                            self.ops.push(Op::Move { dst: a1, src: sr });
                            let dummy = self.alloc_temp();
                            self.ops.push(Op::Call { dst: dummy, callee: assign_r, this_reg: obj_r, arg_start: a0, argc: 2 });
                        }
                    }
                }
            }
            Expr::OptMember(obj, prop) => {
                let or = self.compile_expr(obj)?;
                let j_null = self.ops.len();
                self.ops.push(Op::JumpIfNullish { cond: or, target: 0 });
                let atom = self.ctx.atoms.intern(prop);
                let ic = self.alloc_ic();
                self.ops.push(Op::GetById { dst, obj: or, name: atom, ic });
                let j_end = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let null_pc = self.ops.len() as u32;
                self.ops[j_null] = Op::JumpIfNullish { cond: or, target: null_pc };
                self.ops.push(Op::LoadUndef { dst });
                let end_pc = self.ops.len() as u32;
                self.ops[j_end] = Op::Jump { target: end_pc };
            }
            Expr::OptIndex(obj, idx) => {
                let or = self.compile_expr(obj)?;
                let j_null = self.ops.len();
                self.ops.push(Op::JumpIfNullish { cond: or, target: 0 });
                let kr = self.compile_expr(idx)?;
                self.ops.push(Op::GetByVal { dst, obj: or, key: kr });
                let j_end = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let null_pc = self.ops.len() as u32;
                self.ops[j_null] = Op::JumpIfNullish { cond: or, target: null_pc };
                self.ops.push(Op::LoadUndef { dst });
                let end_pc = self.ops.len() as u32;
                self.ops[j_end] = Op::Jump { target: end_pc };
            }
            Expr::TaggedTemplate(tag, parts, exprs) => {
                let this_r = self.alloc_temp();
                let cr = match tag.as_ref() {
                    Expr::Member(obj, prop) => {
                        let or = self.compile_expr(obj)?;
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let atom = self.ctx.atoms.intern(prop);
                        let ic = self.alloc_ic();
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetById { dst: f, obj: or, name: atom, ic });
                        f
                    }
                    Expr::Index(obj, key) => {
                        let or = self.compile_expr(obj)?;
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let kr = self.compile_expr(key)?;
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetByVal { dst: f, obj: or, key: kr });
                        f
                    }
                    _ => {
                        self.ops.push(Op::LoadUndef { dst: this_r });
                        self.compile_expr(tag)?
                    }
                };
                let tmpl_r = self.alloc_temp();
                let part_start = self.temp_top;
                for p in parts {
                    let s = self.alloc_temp();
                    let pv = JsString::from_str_alloc(self.ctx.heap, p).as_value();
                    let k = self.add_const(pv);
                    self.ops.push(Op::LoadK { dst: s, k });
                }
                self.ops.push(Op::NewArr { dst: tmpl_r, start: part_start, count: parts.len() as u16 });
                let raw_r = self.alloc_temp();
                let raw_start = self.temp_top;
                for p in parts {
                    let s = self.alloc_temp();
                    let pv = JsString::from_str_alloc(self.ctx.heap, p).as_value();
                    let k = self.add_const(pv);
                    self.ops.push(Op::LoadK { dst: s, k });
                }
                self.ops.push(Op::NewArr { dst: raw_r, start: raw_start, count: parts.len() as u16 });
                let raw_atom = self.ctx.atoms.intern("raw");
                let raw_ic = self.alloc_ic();
                self.ops.push(Op::SetById { obj: tmpl_r, name: raw_atom, val: raw_r, ic: raw_ic });
                let mut arg_regs = Vec::with_capacity(1 + exprs.len());
                arg_regs.push(tmpl_r);
                for e in exprs {
                    let r = self.compile_expr(e)?;
                    let snap = self.alloc_temp();
                    self.ops.push(Op::Move { dst: snap, src: r });
                    arg_regs.push(snap);
                }
                let arg_start = self.temp_top;
                for r in arg_regs {
                    let slot = self.alloc_temp();
                    self.ops.push(Op::Move { dst: slot, src: r });
                }
                self.ops.push(Op::Call {
                    dst,
                    callee: cr,
                    this_reg: this_r,
                    arg_start,
                    argc: (1 + exprs.len()) as u16,
                });
            }
            Expr::OptCall(callee, args) => {
                let this_r = self.alloc_temp();
                let mut j_base_null: Option<(usize, Reg)> = None;
                let cr = match callee.as_ref() {
                    Expr::OptMember(obj, prop) => {
                        let or = self.compile_expr(obj)?;
                        let jn = self.ops.len();
                        self.ops.push(Op::JumpIfNullish { cond: or, target: 0 });
                        j_base_null = Some((jn, or));
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let atom = self.ctx.atoms.intern(prop);
                        let ic = self.alloc_ic();
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetById { dst: f, obj: or, name: atom, ic });
                        f
                    }
                    Expr::OptIndex(obj, key) => {
                        let or = self.compile_expr(obj)?;
                        let jn = self.ops.len();
                        self.ops.push(Op::JumpIfNullish { cond: or, target: 0 });
                        j_base_null = Some((jn, or));
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let kr = self.compile_expr(key)?;
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetByVal { dst: f, obj: or, key: kr });
                        f
                    }
                    Expr::Member(obj, prop) => {
                        let or = self.compile_expr(obj)?;
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let atom = self.ctx.atoms.intern(prop);
                        let ic = self.alloc_ic();
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetById { dst: f, obj: or, name: atom, ic });
                        f
                    }
                    Expr::Index(obj, key) => {
                        let or = self.compile_expr(obj)?;
                        self.ops.push(Op::Move { dst: this_r, src: or });
                        let kr = self.compile_expr(key)?;
                        let f = self.alloc_temp();
                        self.ops.push(Op::GetByVal { dst: f, obj: or, key: kr });
                        f
                    }
                    _ => {
                        self.ops.push(Op::LoadUndef { dst: this_r });
                        self.compile_expr(callee)?
                    }
                };
                let j_null = self.ops.len();
                self.ops.push(Op::JumpIfNullish { cond: cr, target: 0 });
                if args.iter().any(|(_, spread)| *spread) {
                    let args_arr = self.alloc_temp();
                    self.compile_array_with_spread(args_arr, args)?;
                    self.ops.push(Op::CallSpread {
                        dst,
                        callee: cr,
                        this_reg: this_r,
                        args_arr,
                    });
                } else {
                    let mut arg_regs = Vec::with_capacity(args.len());
                    for (a, _) in args {
                        let r = self.compile_expr(a)?;
                        let snap = self.alloc_temp();
                        self.ops.push(Op::Move { dst: snap, src: r });
                        arg_regs.push(snap);
                    }
                    let arg_start = self.temp_top;
                    for r in arg_regs {
                        let slot = self.alloc_temp();
                        self.ops.push(Op::Move { dst: slot, src: r });
                    }
                    self.ops.push(Op::Call {
                        dst,
                        callee: cr,
                        this_reg: this_r,
                        arg_start,
                        argc: args.len() as u16,
                    });
                }
                let j_end = self.ops.len();
                self.ops.push(Op::Jump { target: 0 });
                let null_pc = self.ops.len() as u32;
                if let Some((jn, or)) = j_base_null {
                    self.ops[jn] = Op::JumpIfNullish { cond: or, target: null_pc };
                }
                self.ops[j_null] = Op::JumpIfNullish { cond: cr, target: null_pc };
                self.ops.push(Op::LoadUndef { dst });
                let end_pc = self.ops.len() as u32;
                self.ops[j_end] = Op::Jump { target: end_pc };
            }
            Expr::Member(_, _) => {
                let mut props: Vec<&str> = Vec::new();
                let mut cur = expr;
                while let Expr::Member(obj, prop) = cur {
                    props.push(prop.as_str());
                    cur = obj.as_ref();
                }
                let mut or = self.compile_expr(cur)?;
                let len = props.len();
                for (i, prop) in props.into_iter().rev().enumerate() {
                    let atom = self.ctx.atoms.intern(prop);
                    let ic = self.alloc_ic();
                    let target = if i + 1 == len { dst } else { self.alloc_temp() };
                    self.ops.push(Op::GetById {
                        dst: target,
                        obj: or,
                        name: atom,
                        ic,
                    });
                    or = target;
                }
            }
            Expr::Index(obj, idx) => {
                let or = self.compile_expr(obj)?;
                let kr = self.compile_expr(idx)?;
                self.ops.push(Op::GetByVal {
                    dst,
                    obj: or,
                    key: kr,
                });
            }
            Expr::SetMember(obj, prop, val) => {
                let or = self.compile_expr(obj)?;
                let vr = self.compile_expr(val)?;
                let atom = self.ctx.atoms.intern(prop);
                let ic = self.alloc_ic();
                self.ops.push(Op::SetById {
                    obj: or,
                    name: atom,
                    val: vr,
                    ic,
                });
                self.ops.push(Op::Move { dst, src: vr });
            }
            Expr::SetIndex(obj, idx, val) => {
                let or = self.compile_expr(obj)?;
                let kr = self.compile_expr(idx)?;
                let vr = self.compile_expr(val)?;
                self.ops.push(Op::SetByVal {
                    obj: or,
                    key: kr,
                    val: vr,
                });
                self.ops.push(Op::Move { dst, src: vr });
            }
            Expr::Call(callee, args) => {
                let (cr, this_reg) = match callee.as_ref() {
                    Expr::Index(obj, key) => {
                        let or = self.compile_expr(obj)?;
                        let kr = self.compile_expr(key)?;
                        let c = self.alloc_temp();
                        self.ops.push(Op::GetByVal {
                            dst: c,
                            obj: or,
                            key: kr,
                        });
                        (c, or)
                    }
                    _ => {
                        let c = self.compile_expr(callee)?;
                        let tr = self.alloc_temp();
                        if matches!(callee.as_ref(), Expr::SuperMember(_) | Expr::SuperIndex(_)) {
                            self.ops.push(Op::Move { dst: tr, src: 0 });
                        } else {
                            self.ops.push(Op::LoadUndef { dst: tr });
                        }
                        (c, tr)
                    }
                };
                if args.iter().any(|(_, spread)| *spread) {
                    let args_arr = self.alloc_temp();
                    self.compile_array_with_spread(args_arr, args)?;
                    self.ops.push(Op::CallSpread {
                        dst,
                        callee: cr,
                        this_reg,
                        args_arr,
                    });
                } else {
                    let mut arg_regs = Vec::with_capacity(args.len());
                    for (a, _) in args {
                        let r = self.compile_expr(a)?;
                        let snap = self.alloc_temp();
                        self.ops.push(Op::Move { dst: snap, src: r });
                        arg_regs.push(snap);
                    }
                    let arg_start = self.temp_top;
                    for ar in arg_regs {
                        let slot = self.alloc_temp();
                        if ar != slot {
                            self.ops.push(Op::Move { dst: slot, src: ar });
                        }
                    }
                    self.ops.push(Op::Call {
                        dst,
                        callee: cr,
                        this_reg,
                        arg_start,
                        argc: args.len() as u16,
                    });
                }
            }
            Expr::CallMethod(obj, method, args) => {
                let or = self.compile_expr(obj)?;
                let atom = self.ctx.atoms.intern(method);
                let ic = self.alloc_ic();
                let callee = self.alloc_temp();
                self.ops.push(Op::GetById {
                    dst: callee,
                    obj: or,
                    name: atom,
                    ic,
                });
                if args.iter().any(|(_, spread)| *spread) {
                    let args_arr = self.alloc_temp();
                    self.compile_array_with_spread(args_arr, args)?;
                    self.ops.push(Op::CallSpread {
                        dst,
                        callee,
                        this_reg: or,
                        args_arr,
                    });
                } else {
                    let mut arg_regs = Vec::with_capacity(args.len());
                    for (a, _) in args {
                        let r = self.compile_expr(a)?;
                        let snap = self.alloc_temp();
                        self.ops.push(Op::Move { dst: snap, src: r });
                        arg_regs.push(snap);
                    }
                    let arg_start = self.temp_top;
                    for ar in arg_regs {
                        let slot = self.alloc_temp();
                        if ar != slot {
                            self.ops.push(Op::Move { dst: slot, src: ar });
                        }
                    }
                    self.ops.push(Op::Call {
                        dst,
                        callee,
                        this_reg: or,
                        arg_start,
                        argc: args.len() as u16,
                    });
                }
            }
            Expr::New(ctor, args) => {
                let cr = self.compile_expr(ctor)?;
                if args.iter().any(|(_, spread)| *spread) {
                    let args_arr = self.alloc_temp();
                    self.compile_array_with_spread(args_arr, args)?;
                    self.ops.push(Op::NewSpread {
                        dst,
                        ctor: cr,
                        args_arr,
                    });
                } else {
                    let mut arg_regs = Vec::with_capacity(args.len());
                    for (a, _) in args {
                        let r = self.compile_expr(a)?;
                        let snap = self.alloc_temp();
                        self.ops.push(Op::Move { dst: snap, src: r });
                        arg_regs.push(snap);
                    }
                    let arg_start = self.temp_top;
                    for ar in arg_regs {
                        let slot = self.alloc_temp();
                        if ar != slot {
                            self.ops.push(Op::Move { dst: slot, src: ar });
                        }
                    }
                    self.ops.push(Op::New {
                        dst,
                        ctor: cr,
                        arg_start,
                        argc: args.len() as u16,
                    });
                }
            }
            Expr::Func(name, sig, body) => {
                let tmpl = self.compile_fn_template(
                    name.clone().unwrap_or_else(|| "<anon>".to_string()),
                    sig,
                    body,
                    true,
                )?;
                let fn_idx = self.nested_fns.len() as u16;
                self.nested_fns.push(tmpl);
                self.ops.push(Op::Closure { dst, fn_idx });
            }
            Expr::ClassExpr {
                name,
                super_class,
                ctor,
                methods,
            } => {
                let r = self.compile_class(name.clone(), super_class.as_deref(), ctor.as_ref(), methods)?;
                self.ops.push(Op::Move { dst, src: r });
            }
            Expr::SuperCall(args) => {
                if let Some(sup_name) = self.super_var.clone() {
                    let saved_sc = self.super_called_reg.take();
                    let sp = crate::lexer::Span { line: 1, col: 1 };
                    let mut call_args = Vec::with_capacity(args.len() + 2);
                    call_args.push((Expr::Ident(sup_name, sp), false));
                    call_args.push((Expr::This, false));
                    call_args.extend(args.iter().cloned());
                    let call_expr = Expr::Call(
                        Box::new(Expr::Ident("__aero_super_call".to_string(), sp)),
                        call_args,
                    );
                    let r = self.compile_expr(&call_expr)?;
                    self.ops.push(Op::Move { dst: 0, src: r });
                    self.ops.push(Op::Move { dst, src: r });
                    self.super_called_reg = saved_sc;
                    if let Some(sc) = self.super_called_reg {
                        self.ops.push(Op::LoadBool { dst: sc, val: true });
                    }
                } else {
                    return Err("SyntaxError: 'super' keyword unexpected here".to_string());
                }
            }
            Expr::SuperMember(prop) => {
                if let Some(sup_name) = self.super_var.clone() {
                    let mem_expr = Expr::Member(
                        Box::new(Expr::Member(
                            Box::new(Expr::Ident(sup_name, crate::lexer::Span { line: 1, col: 1 })),
                            "prototype".to_string(),
                        )),
                        prop.clone(),
                    );
                    let r = self.compile_expr(&mem_expr)?;
                    self.ops.push(Op::Move { dst, src: r });
                } else {
                    let sp = crate::lexer::Span { line: 1, col: 1 };
                    let proto_expr = Expr::Call(
                        Box::new(Expr::Member(
                            Box::new(Expr::Ident("Object".to_string(), sp)),
                            "getPrototypeOf".to_string(),
                        )),
                        vec![(Expr::This, false)],
                    );
                    let mem_expr = Expr::Member(Box::new(proto_expr), prop.clone());
                    let r = self.compile_expr(&mem_expr)?;
                    self.ops.push(Op::Move { dst, src: r });
                }
            }
            Expr::SuperIndex(key_expr) => {
                if let Some(sup_name) = self.super_var.clone() {
                    let idx_expr = Expr::Index(
                        Box::new(Expr::Member(
                            Box::new(Expr::Ident(sup_name, crate::lexer::Span { line: 1, col: 1 })),
                            "prototype".to_string(),
                        )),
                        key_expr.clone(),
                    );
                    let r = self.compile_expr(&idx_expr)?;
                    self.ops.push(Op::Move { dst, src: r });
                } else {
                    let sp = crate::lexer::Span { line: 1, col: 1 };
                    let proto_expr = Expr::Call(
                        Box::new(Expr::Member(
                            Box::new(Expr::Ident("Object".to_string(), sp)),
                            "getPrototypeOf".to_string(),
                        )),
                        vec![(Expr::This, false)],
                    );
                    let idx_expr = Expr::Index(Box::new(proto_expr), key_expr.clone());
                    let r = self.compile_expr(&idx_expr)?;
                    self.ops.push(Op::Move { dst, src: r });
                }
            }
            Expr::NewTarget => {
                self.ops.push(Op::LoadNewTarget { dst });
            }
            Expr::AssignPat(pat, rhs) => {
                let r = self.compile_expr(rhs)?;
                self.compile_assign_pat(pat, r)?;
                self.ops.push(Op::Move { dst, src: r });
            }
            Expr::DeleteIdent(name) => {
                if self.scopes[self.scope_idx].lookup_local(name).is_some()
                    || resolve_upvalue(self.scopes, self.scope_idx, name).is_some()
                {
                    self.ops.push(Op::LoadBool { dst, val: false });
                } else {
                    let prop_atom = self.ctx.atoms.intern(name);
                    self.ops.push(Op::DeleteGlobal { dst, name: prop_atom });
                }
            }
        }
        Ok(dst)
    }

    fn compile_class(
        &mut self,
        name: Option<String>,
        super_class: Option<&Expr>,
        ctor: Option<&(FnSig, Vec<Stmt>)>,
        methods: &[ClassMethod],
    ) -> Result<Reg, String> {
        let _sp = crate::lexer::Span { line: 1, col: 1 };
        let sup_var_name = if let Some(sc) = super_class {
            static NEXT_SUPER_ID: core::sync::atomic::AtomicUsize =
                core::sync::atomic::AtomicUsize::new(1);
            let uid = NEXT_SUPER_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            let vn = format!("__aero_super_{uid}");
            let sr = self.compile_expr(sc)?;
            if self.scope_idx > 0 {
                let lr = self.declare_local(&vn, BindingKind::Var);
                self.ops.push(Op::Move { dst: lr, src: sr });
            } else {
                let atom = self.ctx.atoms.intern(&vn);
                let ic = self.alloc_ic();
                self.ops.push(Op::SetGlobal { src: sr, name: atom, ic });
            }
            Some(vn)
        } else {
            None
        };

        let prev_super = self.super_var.clone();
        self.super_var = sup_var_name.clone();
        let prev_strict = self.in_strict;
        self.in_strict = true;

        let class_scope_reg = if let Some(ref cname) = name {
            self.push_block_scope();
            Some(self.declare_block_local(cname, BindingKind::Let))
        } else {
            None
        };

        let (ctor_sig, ctor_body) = match ctor {
            Some((s, b)) => (s.clone(), b.clone()),
            None => {
                let s = FnSig {
                    params: Vec::new(),
                    rest: None,
                    is_async: false,
                    is_generator: false,
                    is_arrow: false,
                    source: None,
                };
                if let Some(sup) = &sup_var_name {
                    let sp = crate::lexer::Span { line: 1, col: 1 };
                    let s = FnSig {
                        params: Vec::new(),
                        rest: Some("__super_args".to_string()),
                        is_async: false,
                        is_generator: false,
                        is_arrow: false,
                        source: None,
                    };
                    let b = vec![Stmt::Expr(Expr::SuperCall(vec![(
                        Expr::Ident("__super_args".to_string(), sp),
                        true,
                    )]))];
                    let _ = sup;
                    (s, b)
                } else {
                    (s, Vec::new())
                }
            }
        };

        self.next_fn_needs_super = sup_var_name.is_some();
        let mut ctor_tmpl = self.compile_fn_template(
            name.unwrap_or_else(|| "<anon>".to_string()),
            &ctor_sig,
            &ctor_body,
            false,
        )?;
        ctor_tmpl.is_class_ctor = true;
        let fn_idx = self.nested_fns.len() as u16;
        self.nested_fns.push(ctor_tmpl);
        let cls_r = self.alloc_temp();
        self.ops.push(Op::Closure { dst: cls_r, fn_idx });
        if let Some(cr) = class_scope_reg {
            self.ops.push(Op::Move { dst: cr, src: cls_r });
        }

        let proto_atom = self.ctx.atoms.intern("prototype");
        let ic_p = self.alloc_ic();
        let proto_r = self.alloc_temp();
        self.ops.push(Op::GetById {
            dst: proto_r,
            obj: cls_r,
            name: proto_atom,
            ic: ic_p,
        });

        if let Some(ref sv) = sup_var_name {
            let sup_r = self.compile_expr(&Expr::Ident(sv.clone(), _sp))?;
            let sup_proto_r = self.alloc_temp();
            let sp_ic = self.alloc_ic();
            self.ops.push(Op::GetById { dst: sup_proto_r, obj: sup_r, name: proto_atom, ic: sp_ic });

            // Object.setPrototypeOf(cls.prototype, sup.prototype) & Object.setPrototypeOf(cls, sup)
            let obj_atom = self.ctx.atoms.intern("Object");
            let o_ic = self.alloc_ic();
            let obj_r = self.alloc_temp();
            self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
            let set_proto_atom = self.ctx.atoms.intern("setPrototypeOf");
            let spf_ic = self.alloc_ic();
            let spf_r = self.alloc_temp();
            self.ops.push(Op::GetById { dst: spf_r, obj: obj_r, name: set_proto_atom, ic: spf_ic });

            let arg0 = self.alloc_temp();
            let arg1 = self.alloc_temp();
            self.ops.push(Op::Move { dst: arg0, src: proto_r });
            self.ops.push(Op::Move { dst: arg1, src: sup_proto_r });
            let dummy = self.alloc_temp();
            self.ops.push(Op::Call { dst: dummy, callee: spf_r, this_reg: obj_r, arg_start: arg0, argc: 2 });

            let arg2 = self.alloc_temp();
            let arg3 = self.alloc_temp();
            self.ops.push(Op::Move { dst: arg2, src: cls_r });
            self.ops.push(Op::Move { dst: arg3, src: sup_r });
            self.ops.push(Op::Call { dst: dummy, callee: spf_r, this_reg: obj_r, arg_start: arg2, argc: 2 });
        }

        let mut has_static_init = false;
        for m in methods {
            let fn_name = if let Some(p) = m.name.strip_prefix("__priv_") {
                format!("#{p}")
            } else {
                m.name.clone()
            };
            let m_tmpl = self.compile_fn_template(fn_name, &m.sig, &m.body, false)?;
            let m_idx = self.nested_fns.len() as u16;
            self.nested_fns.push(m_tmpl);
            let m_r = self.alloc_temp();
            self.ops.push(Op::Closure { dst: m_r, fn_idx: m_idx });
            let target_r = if m.is_static { cls_r } else { proto_r };
            if m.is_static && m.name == "__aero_static_init" {
                has_static_init = true;
            }
            if let Some(key_expr) = &m.computed_name {
                let kr = self.compile_expr(key_expr)?;
                if m.is_getter || m.is_setter {
                    let obj_atom = self.ctx.atoms.intern("Object");
                    let o_ic = self.alloc_ic();
                    let obj_r = self.alloc_temp();
                    self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
                    let def_atom = self.ctx.atoms.intern("defineProperty");
                    let d_ic = self.alloc_ic();
                    let def_r = self.alloc_temp();
                    self.ops.push(Op::GetById { dst: def_r, obj: obj_r, name: def_atom, ic: d_ic });
                    let desc_r = self.alloc_temp();
                    self.ops.push(Op::NewObj { dst: desc_r });
                    let kind_atom = self.ctx.atoms.intern(if m.is_getter { "get" } else { "set" });
                    let k_ic = self.alloc_ic();
                    self.ops.push(Op::SetById { obj: desc_r, name: kind_atom, val: m_r, ic: k_ic });
                    let enum_atom = self.ctx.atoms.intern("enumerable");
                    let e_ic = self.alloc_ic();
                    let false_r = self.alloc_temp();
                    self.ops.push(Op::LoadBool { dst: false_r, val: false });
                    self.ops.push(Op::SetById { obj: desc_r, name: enum_atom, val: false_r, ic: e_ic });
                    let conf_atom = self.ctx.atoms.intern("configurable");
                    let c_ic = self.alloc_ic();
                    let true_r = self.alloc_temp();
                    self.ops.push(Op::LoadBool { dst: true_r, val: true });
                    self.ops.push(Op::SetById { obj: desc_r, name: conf_atom, val: true_r, ic: c_ic });
                    let a0 = self.alloc_temp();
                    let a1 = self.alloc_temp();
                    let a2 = self.alloc_temp();
                    self.ops.push(Op::Move { dst: a0, src: target_r });
                    self.ops.push(Op::Move { dst: a1, src: kr });
                    self.ops.push(Op::Move { dst: a2, src: desc_r });
                    let dummy = self.alloc_temp();
                    self.ops.push(Op::Call { dst: dummy, callee: def_r, this_reg: obj_r, arg_start: a0, argc: 3 });
                } else {
                    self.emit_define_method_prop(target_r, kr, m_r);
                }
            } else if m.is_getter || m.is_setter {
                self.emit_define_accessor(target_r, &m.name, m_r, m.is_getter, false);
            } else {
                let kr = self.compile_expr(&Expr::Str(m.name.clone()))?;
                self.emit_define_method_prop(target_r, kr, m_r);
            }
        }

        if has_static_init {
            let init_atom = self.ctx.atoms.intern("__aero_static_init");
            let init_ic = self.alloc_ic();
            let init_r = self.alloc_temp();
            self.ops.push(Op::GetById { dst: init_r, obj: cls_r, name: init_atom, ic: init_ic });
            let dummy = self.alloc_temp();
            let arg_start = self.temp_top;
            self.ops.push(Op::Call { dst: dummy, callee: init_r, this_reg: cls_r, arg_start, argc: 0 });
        }

        if class_scope_reg.is_some() {
            self.pop_block_scope_closing_upvals();
        }
        self.in_strict = prev_strict;
        self.super_var = prev_super;
        Ok(cls_r)
    }

    fn compile_array_with_spread(&mut self, dst: Reg, items: &[(Expr, bool)]) -> Result<(), String> {
        self.ops.push(Op::NewArr {
            dst,
            start: 0,
            count: 0,
        });
        let saved_top = self.temp_top;
        for (it, is_spread) in items {
            self.temp_top = saved_top;
            let ir = self.compile_expr(it)?;
            if *is_spread {
                let it_r = self.alloc_temp();
                self.ops.push(Op::GetIter { dst: it_r, src: ir });
                let val_r = self.alloc_temp();
                let done_r = self.alloc_temp();
                let loop_pc = self.ops.len() as u32;
                self.ops.push(Op::IterNext {
                    dst_val: val_r,
                    dst_done: done_r,
                    iter: it_r,
                });
                let j_exit = self.ops.len();
                self.ops.push(Op::JumpIfTrue {
                    cond: done_r,
                    target: 0,
                });
                self.ops.push(Op::ArrPush { arr: dst, val: val_r });
                self.ops.push(Op::Jump { target: loop_pc });
                let exit_pc = self.ops.len() as u32;
                self.ops[j_exit] = Op::JumpIfTrue {
                    cond: done_r,
                    target: exit_pc,
                };
            } else {
                self.ops.push(Op::ArrPush { arr: dst, val: ir });
            }
        }
        Ok(())
    }

    fn emit_define_method_prop(&mut self, target_r: Reg, key_r: Reg, fn_r: Reg) {
        let obj_atom = self.ctx.atoms.intern("Object");
        let o_ic = self.alloc_ic();
        let obj_r = self.alloc_temp();
        self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
        let def_atom = self.ctx.atoms.intern("defineProperty");
        let d_ic = self.alloc_ic();
        let def_r = self.alloc_temp();
        self.ops.push(Op::GetById { dst: def_r, obj: obj_r, name: def_atom, ic: d_ic });
        let desc_r = self.alloc_temp();
        self.ops.push(Op::NewObj { dst: desc_r });
        let val_atom = self.ctx.atoms.intern("value");
        let v_ic = self.alloc_ic();
        self.ops.push(Op::SetById { obj: desc_r, name: val_atom, val: fn_r, ic: v_ic });
        let true_r = self.alloc_temp();
        self.ops.push(Op::LoadBool { dst: true_r, val: true });
        let false_r = self.alloc_temp();
        self.ops.push(Op::LoadBool { dst: false_r, val: false });
        let w_atom = self.ctx.atoms.intern("writable");
        let w_ic = self.alloc_ic();
        self.ops.push(Op::SetById { obj: desc_r, name: w_atom, val: true_r, ic: w_ic });
        let e_atom = self.ctx.atoms.intern("enumerable");
        let e_ic = self.alloc_ic();
        self.ops.push(Op::SetById { obj: desc_r, name: e_atom, val: false_r, ic: e_ic });
        let c_atom = self.ctx.atoms.intern("configurable");
        let c_ic = self.alloc_ic();
        self.ops.push(Op::SetById { obj: desc_r, name: c_atom, val: true_r, ic: c_ic });
        let a0 = self.alloc_temp();
        let a1 = self.alloc_temp();
        let a2 = self.alloc_temp();
        self.ops.push(Op::Move { dst: a0, src: target_r });
        self.ops.push(Op::Move { dst: a1, src: key_r });
        self.ops.push(Op::Move { dst: a2, src: desc_r });
        let dummy = self.alloc_temp();
        self.ops.push(Op::Call { dst: dummy, callee: def_r, this_reg: obj_r, arg_start: a0, argc: 3 });
    }

    fn emit_define_accessor(&mut self, target_r: Reg, prop: &str, fn_r: Reg, is_getter: bool, enumerable: bool) {
        let obj_atom = self.ctx.atoms.intern("Object");
        let o_ic = self.alloc_ic();
        let obj_r = self.alloc_temp();
        self.ops.push(Op::GetGlobal { dst: obj_r, name: obj_atom, ic: o_ic });
        let def_atom = self.ctx.atoms.intern("defineProperty");
        let d_ic = self.alloc_ic();
        let def_r = self.alloc_temp();
        self.ops.push(Op::GetById { dst: def_r, obj: obj_r, name: def_atom, ic: d_ic });

        let desc_r = self.alloc_temp();
        self.ops.push(Op::NewObj { dst: desc_r });
        let kind_atom = self.ctx.atoms.intern(if is_getter { "get" } else { "set" });
        let k_ic = self.alloc_ic();
        self.ops.push(Op::SetById { obj: desc_r, name: kind_atom, val: fn_r, ic: k_ic });
        let enum_atom = self.ctx.atoms.intern("enumerable");
        let e_ic = self.alloc_ic();
        let enum_r = self.alloc_temp();
        self.ops.push(Op::LoadBool { dst: enum_r, val: enumerable });
        self.ops.push(Op::SetById { obj: desc_r, name: enum_atom, val: enum_r, ic: e_ic });
        let cfg_atom = self.ctx.atoms.intern("configurable");
        let c_ic = self.alloc_ic();
        let true_r = self.alloc_temp();
        self.ops.push(Op::LoadBool { dst: true_r, val: true });
        self.ops.push(Op::SetById { obj: desc_r, name: cfg_atom, val: true_r, ic: c_ic });

        let ks = JsString::from_str_alloc(self.ctx.heap, prop);
        let kk = self.add_const(ks.as_value());
        let arg0 = self.alloc_temp();
        let arg1 = self.alloc_temp();
        let arg2 = self.alloc_temp();
        self.ops.push(Op::Move { dst: arg0, src: target_r });
        self.ops.push(Op::LoadK { dst: arg1, k: kk });
        self.ops.push(Op::Move { dst: arg2, src: desc_r });
        let dummy = self.alloc_temp();
        self.ops.push(Op::Call { dst: dummy, callee: def_r, this_reg: obj_r, arg_start: arg0, argc: 3 });
    }

    fn emit_binop(&mut self, op: BinOp, dst: Reg, a: Reg, b: Reg) {
        let inst = match op {
            BinOp::Add => Op::Add { dst, a, b },
            BinOp::Sub => Op::Sub { dst, a, b },
            BinOp::Mul => Op::Mul { dst, a, b },
            BinOp::Div => Op::Div { dst, a, b },
            BinOp::Mod => Op::Mod { dst, a, b },
            BinOp::Pow => Op::Pow { dst, a, b },
            BinOp::Shl => Op::Shl { dst, a, b },
            BinOp::Shr => Op::Shr { dst, a, b },
            BinOp::UShr => Op::UShr { dst, a, b },
            BinOp::BitAnd => Op::BitAnd { dst, a, b },
            BinOp::BitOr => Op::BitOr { dst, a, b },
            BinOp::BitXor => Op::BitXor { dst, a, b },
            BinOp::Lt => Op::Lt { dst, a, b },
            BinOp::Le => Op::Le { dst, a, b },
            BinOp::Gt => Op::Gt { dst, a, b },
            BinOp::Ge => Op::Ge { dst, a, b },
            BinOp::Eq => Op::Eq { dst, a, b },
            BinOp::Ne => Op::Ne { dst, a, b },
            BinOp::StrictEq => Op::StrictEq { dst, a, b },
            BinOp::StrictNe => Op::StrictNe { dst, a, b },
            BinOp::In => Op::HasProp { dst, key: a, obj: b },
            BinOp::Instanceof => Op::InstanceOf { dst, obj: a, ctor: b },
            _ => Op::StrictEq { dst, a, b },
        };
        self.ops.push(inst);
    }
}

fn collect_pat_idents(pat: &Pat, out: &mut Vec<String>) {
    match pat {
        Pat::Ident(n) => out.push(n.clone()),
        Pat::Elision | Pat::Member(..) | Pat::Index(..) => {}
        Pat::Default(inner, _) => collect_pat_idents(inner, out),
        Pat::Arr(items) => {
            for (p, _) in items {
                collect_pat_idents(p, out);
            }
        }
        Pat::Obj(fields) => {
            for (_, p, _) in fields {
                collect_pat_idents(p, out);
            }
        }
    }
}

fn stmts_mention_ident(stmts: &[Stmt], target: &str) -> bool {
    stmts.iter().any(|s| stmt_mentions_ident(s, target))
}

fn stmt_mentions_ident(stmt: &Stmt, target: &str) -> bool {
    match stmt {
        Stmt::VarDecl(_, _, e, _) => e.as_ref().is_some_and(|expr| expr_mentions_ident(expr, target)),
        Stmt::DeclPat(_, _, e, _) | Stmt::AssignPat(_, e) | Stmt::Expr(e) | Stmt::Throw(e) => {
            expr_mentions_ident(e, target)
        }
        Stmt::With(e, b) => expr_mentions_ident(e, target) || stmt_mentions_ident(b, target),
        Stmt::Block(ss) | Stmt::Multi(ss) => stmts_mention_ident(ss, target),
        Stmt::If(c, t, e) => {
            expr_mentions_ident(c, target)
                || stmt_mentions_ident(t, target)
                || e.as_deref().is_some_and(|es| stmt_mentions_ident(es, target))
        }
        Stmt::While(c, b) | Stmt::DoWhile(b, c) => {
            expr_mentions_ident(c, target) || stmt_mentions_ident(b, target)
        }
        Stmt::For(i, c, s, b) => {
            i.as_deref().is_some_and(|is| stmt_mentions_ident(is, target))
                || c.as_ref().is_some_and(|ce| expr_mentions_ident(ce, target))
                || s.as_ref().is_some_and(|se| expr_mentions_ident(se, target))
                || stmt_mentions_ident(b, target)
        }
        Stmt::ForOf(_, _, e, b) | Stmt::ForAwaitOf(_, _, e, b) | Stmt::ForIn(_, _, e, b) => {
            expr_mentions_ident(e, target) || stmt_mentions_ident(b, target)
        }
        Stmt::Switch(d, cs) => {
            expr_mentions_ident(d, target)
                || cs.iter().any(|(t, ss)| {
                    t.as_ref().is_some_and(|te| expr_mentions_ident(te, target))
                        || stmts_mention_ident(ss, target)
                })
        }
        Stmt::Return(Some(e)) | Stmt::ExportDefault(e) => expr_mentions_ident(e, target),
        Stmt::TryCatch(tb, cb, fb) => {
            stmts_mention_ident(tb, target)
                || cb.as_ref().is_some_and(|(_, ss)| stmts_mention_ident(ss, target))
                || fb.as_deref().is_some_and(|ss| stmts_mention_ident(ss, target))
        }
        Stmt::Labeled(_, s) | Stmt::ExportDecl(s) => stmt_mentions_ident(s, target),
        _ => false,
    }
}

fn expr_mentions_ident(expr: &Expr, target: &str) -> bool {
    match expr {
        Expr::Ident(n, _) => n == target,
        Expr::Unary(_, e)
        | Expr::Await(e)
        | Expr::Yield(Some(e))
        | Expr::YieldStar(e)
        | Expr::SuperIndex(e)
        | Expr::Member(e, _)
        | Expr::OptMember(e, _)
        | Expr::Assign(_, e)
        | Expr::AssignPat(_, e)
        | Expr::Update(e, _, _)
        | Expr::CompoundAssign(_, _, e) => expr_mentions_ident(e, target),
        Expr::DeleteProp(a, b) => {
            expr_mentions_ident(a, target) || expr_mentions_ident(b, target)
        }
        Expr::Func(_, sig, body) => {
            sig.is_arrow
                && (sig
                    .params
                    .iter()
                    .any(|p| p.default.as_ref().is_some_and(|d| expr_mentions_ident(d, target)))
                    || stmts_mention_ident(body, target))
        }
        Expr::SuperCall(args) => args.iter().any(|(a, _)| expr_mentions_ident(a, target)),
        Expr::ClassExpr { super_class, .. } => super_class
            .as_deref()
            .is_some_and(|e| expr_mentions_ident(e, target)),
        Expr::Binary(_, a, b)
        | Expr::Index(a, b)
        | Expr::OptIndex(a, b)
        | Expr::SetMember(a, _, b) => {
            expr_mentions_ident(a, target) || expr_mentions_ident(b, target)
        }
        Expr::SetIndex(a, b, c) | Expr::Ternary(a, b, c) => {
            expr_mentions_ident(a, target)
                || expr_mentions_ident(b, target)
                || expr_mentions_ident(c, target)
        }
        Expr::Call(c, args) | Expr::New(c, args) | Expr::OptCall(c, args) => {
            expr_mentions_ident(c, target)
                || args.iter().any(|(a, _)| expr_mentions_ident(a, target))
        }
        Expr::CallMethod(o, _, args) => {
            expr_mentions_ident(o, target)
                || args.iter().any(|(a, _)| expr_mentions_ident(a, target))
        }
        Expr::Array(items) => items.iter().any(|(e, _)| expr_mentions_ident(e, target)),
        Expr::Seq(items) => items.iter().any(|e| expr_mentions_ident(e, target)),
        Expr::Template(_, es) => es.iter().any(|e| expr_mentions_ident(e, target)),
        Expr::TaggedTemplate(tag, _, es) => {
            expr_mentions_ident(tag, target) || es.iter().any(|e| expr_mentions_ident(e, target))
        }
        Expr::Object(ents) => ents.iter().any(|ent| match ent {
            ObjEntry::Prop(_, e) | ObjEntry::Spread(e) => expr_mentions_ident(e, target),
            ObjEntry::Computed(k, v) => {
                expr_mentions_ident(k, target) || expr_mentions_ident(v, target)
            }
            ObjEntry::ComputedGetter(k, _, _) | ObjEntry::ComputedSetter(k, _, _) => {
                expr_mentions_ident(k, target)
            }
            _ => false,
        }),
        _ => false,
    }
}
