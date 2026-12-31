//! ES Modules Loader, Linker & Namespace Evaluator (M4).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use hashbrown::HashMap;

use crate::compiler::{self, CompileCtx};
use crate::heap::{GcKind, GcPtr};
use crate::interp::Vm;
use crate::object::{JsObject, ObjectKind};
use crate::parser::{self, Expr, FnSig, ParamSpec, Pat, Stmt, VarKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ModuleStatus {
    Unlinked,
    Evaluating,
    Evaluated,
}

pub struct ModuleRecord {
    pub specifier: String,
    pub source: String,
    pub status: ModuleStatus,
    pub namespace: Option<GcPtr<JsObject>>,
    pub eval_promise: Option<crate::value::Value>,
}

pub type ModuleFetcher = Box<dyn FnMut(&str) -> Option<(String, String)>>;

#[derive(Default)]
pub struct ModuleRegistry {
    modules: HashMap<String, ModuleRecord>,
    aliases: HashMap<String, String>,
    pub current_specifier: Option<String>,
    fetcher: Option<ModuleFetcher>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
            aliases: HashMap::new(),
            current_specifier: None,
            fetcher: None,
        }
    }

    pub fn register_alias(&mut self, alias: &str, target: &str) {
        self.aliases.insert(alias.to_string(), target.to_string());
    }

    pub fn set_fetcher(&mut self, fetcher: ModuleFetcher) {
        self.fetcher = Some(fetcher);
    }

    pub fn resolve_specifier(&self, raw: &str) -> String {
        self.resolve_specifier_with_base(raw, None)
    }

    pub fn resolve_specifier_with_base(&self, raw: &str, base_override: Option<&str>) -> String {
        if let Some(mapped) = self.aliases.get(raw) {
            return mapped.clone();
        }
        if raw.starts_with("http://") || raw.starts_with("https://") || raw.starts_with("data:") {
            return raw.to_string();
        }
        let Some(base) = base_override.or(self.current_specifier.as_deref()) else {
            return raw.to_string();
        };
        let Some(bp) = base.find("://") else {
            return raw.to_string();
        };
        let proto = &base[..bp + 1];
        if raw.starts_with("//") {
            return format!("{proto}{raw}");
        }
        let rest = &base[bp + 3..];
        let slash = rest.find('/').map(|i| bp + 3 + i).unwrap_or(base.len());
        let origin = &base[..slash];
        if raw.starts_with('/') {
            return format!("{origin}{raw}");
        }
        let base_path = if slash < base.len() { &base[slash..] } else { "/" };
        let base_path = base_path.split(['?', '#']).next().unwrap_or("/");
        let dir = match base_path.rfind('/') {
            Some(pos) => &base_path[..=pos],
            None => "/",
        };
        let (path_part, q_part) = match raw.find(['?', '#']) {
            Some(pos) => (&raw[..pos], &raw[pos..]),
            None => (raw, ""),
        };
        let combined = format!("{dir}{path_part}");
        let mut norm: Vec<&str> = Vec::new();
        for seg in combined.split('/') {
            if seg.is_empty() || seg == "." {
                continue;
            }
            if seg == ".." {
                norm.pop();
            } else {
                norm.push(seg);
            }
        }
        format!("{origin}/{}{q_part}", norm.join("/"))
    }

    pub fn fetch_if_missing(&mut self, specifier: &str) -> bool {
        if self.modules.contains_key(specifier) {
            return true;
        }
        if let Some(ref mut f) = self.fetcher
            && let Some((resolved, src)) = f(specifier)
        {
            self.register(&resolved, &src);
            if resolved != specifier {
                self.register(specifier, &src);
            }
            return true;
        }
        false
    }

    pub fn register(&mut self, specifier: &str, source: &str) {
        if let Some(existing) = self.modules.get(specifier)
            && existing.status != ModuleStatus::Unlinked
            && existing.source == source
        {
            return;
        }
        self.modules.insert(
            specifier.to_string(),
            ModuleRecord {
                specifier: specifier.to_string(),
                source: source.to_string(),
                status: ModuleStatus::Unlinked,
                namespace: None,
                eval_promise: None,
            },
        );
    }

    pub fn get_namespace(&self, specifier: &str) -> Option<GcPtr<JsObject>> {
        self.modules.get(specifier).and_then(|m| m.namespace)
    }

    pub fn list_namespaces(&self) -> Vec<GcPtr<JsObject>> {
        self.modules.values().filter_map(|m| m.namespace).collect()
    }
}

fn resolve_module_specifier(base: &str, dep: &str) -> String {
    if !(dep.starts_with("./") || dep.starts_with("../") || dep.starts_with('/')) {
        return dep.to_string();
    }
    if let Some(scheme_end) = base.find("://") {
        let after_scheme = scheme_end + 3;
        let host_end = base[after_scheme..]
            .find('/')
            .map(|i| after_scheme + i)
            .unwrap_or(base.len());
        let origin = &base[..host_end];
        if dep.starts_with('/') {
            return format!("{origin}{dep}");
        }
        let path_part = &base[host_end..];
        let dir = match path_part.rfind('/') {
            Some(i) => &path_part[..=i],
            None => "/",
        };
        let mut segs: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
        for part in dep.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    segs.pop();
                }
                p => segs.push(p),
            }
        }
        return format!("{origin}/{}", segs.join("/"));
    }
    dep.to_string()
}

pub fn evaluate_module(vm: &mut Vm, specifier: &str) -> Result<GcPtr<JsObject>, String> {
    let resolved_top = vm
        .realm
        .modules
        .aliases
        .get(specifier)
        .cloned()
        .unwrap_or_else(|| specifier.to_string());
    let specifier = resolved_top.as_str();
    if let Some(rec) = vm.realm.modules.modules.get(specifier)
        && rec.status != ModuleStatus::Unlinked
        && let Some(ns) = rec.namespace
    {
        return Ok(ns);
    }

    let source = vm
        .realm
        .modules
        .modules
        .get(specifier)
        .map(|r| r.source.clone())
        .ok_or_else(|| format!("ReferenceError: Module '{specifier}' not found"))?;

    let ns = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.object_proto),
            ObjectKind::Ordinary,
        ),
    );
    if let Some(rec) = vm.realm.modules.modules.get_mut(specifier) {
        rec.status = ModuleStatus::Evaluating;
        rec.namespace = Some(ns);
    }

    let stmts = parser::parse_module(&source)?;

    // 1. Evaluate dependencies first and collect module-local import bindings.
    //    Each module executes in its own isolated function scope so minified top-level
    //    variables (`e`, `t`, `r`, `n`, `o`) never clobber other modules or globals.
    let mut import_params: Vec<ParamSpec> = vec![ParamSpec {
        pat: Pat::Ident("__aero_cur_ns".to_string()),
        default: None,
    }];
    let mut import_values: Vec<crate::value::Value> = vec![ns.as_value()];
    let mut import_arg_exprs: Vec<(Expr, bool)> = vec![(
        Expr::Ident(
            "__aero_cur_ns_arg".to_string(),
            crate::lexer::Span { line: 1, col: 1 },
        ),
        false,
    )];
    let mut seen_locals: Vec<String> = vec!["__aero_cur_ns".to_string()];
    let mut live_imports: Vec<(String, String, String)> = Vec::new();
    let mut ns_idx = 0usize;
    let mut reexport_ns: Vec<String> = Vec::new();

    for stmt in &stmts {
        let dep_spec_opt = match stmt {
            Stmt::Import { source: dep_spec, .. } => Some((dep_spec, true)),
            Stmt::ExportNamed(_, Some(dep_spec)) => Some((dep_spec, false)),
            _ => None,
        };
        if let Some((dep_spec, is_import)) = dep_spec_opt {
            let resolved_dep = vm
                .realm
                .modules
                .resolve_specifier_with_base(dep_spec, Some(specifier));
            if !vm.realm.modules.modules.contains_key(&resolved_dep) {
                vm.realm.modules.fetch_if_missing(&resolved_dep);
            }
            let target_spec = if vm.realm.modules.modules.contains_key(&resolved_dep) {
                resolved_dep.as_str()
            } else {
                dep_spec.as_str()
            };
            let dep_ns = evaluate_module(vm, target_spec)?;
            let dep_promise = vm
                .realm
                .modules
                .modules
                .get(target_spec)
                .and_then(|r| r.eval_promise);
            let ns_param_name = format!("__aero_imp_ns_{ns_idx}");
            ns_idx += 1;
            let arg_name = format!("__aero_imp_{}", import_values.len());
            seen_locals.push(ns_param_name.clone());
            import_params.push(ParamSpec {
                pat: Pat::Ident(ns_param_name.clone()),
                default: None,
            });
            import_values.push(dep_ns.as_value());
            import_arg_exprs.push((
                Expr::Ident(arg_name, crate::lexer::Span { line: 1, col: 1 }),
                false,
            ));
            if let Some(dp) = dep_promise {
                let dp_param = format!("__aero_imp_p_{ns_idx}");
                let dp_arg = format!("__aero_imp_{}", import_values.len());
                seen_locals.push(dp_param.clone());
                import_params.push(ParamSpec {
                    pat: Pat::Ident(dp_param.clone()),
                    default: None,
                });
                import_values.push(dp);
                import_arg_exprs.push((
                    Expr::Ident(dp_arg, crate::lexer::Span { line: 1, col: 1 }),
                    false,
                ));
            }
            if is_import {
                if let Stmt::Import {
                    specifiers,
                    default_local,
                    ns_local,
                    ..
                } = stmt
                {
                    if let Some(def_name) = default_local {
                        live_imports.push((def_name.clone(), ns_param_name.clone(), "default".to_string()));
                    }
                    if let Some(ns_name) = ns_local {
                        if !seen_locals.contains(ns_name) {
                            let arg_name = format!("__aero_imp_{}", import_values.len());
                            seen_locals.push(ns_name.clone());
                            import_params.push(ParamSpec {
                                pat: Pat::Ident(ns_name.clone()),
                                default: None,
                            });
                            import_values.push(dep_ns.as_value());
                            import_arg_exprs.push((
                                Expr::Ident(arg_name, crate::lexer::Span { line: 1, col: 1 }),
                                false,
                            ));
                        }
                    }
                    for (imported, local) in specifiers {
                        live_imports.push((local.clone(), ns_param_name.clone(), imported.clone()));
                    }
                }
            } else {
                reexport_ns.push(ns_param_name);
            }
        }
    }
    let mut reexport_idx = 0usize;

    // 2. Rewrite export statements so live bindings populate `ns` immediately as they execute.
    let mut body_stmts: Vec<Stmt> = Vec::with_capacity(stmts.len() * 2 + 4);
    body_stmts.push(Stmt::Expr(Expr::Str("use strict".to_string())));
    body_stmts.push(Stmt::VarDecl(
        VarKind::Const,
        "__aero_import_meta_url".to_string(),
        Some(Expr::Str(specifier.to_string())),
        crate::lexer::Span { line: 1, col: 1 },
    ));
    for p in &import_params {
        if let Pat::Ident(ref pname) = p.pat
            && pname.starts_with("__aero_imp_p_")
        {
            body_stmts.push(Stmt::Expr(Expr::Await(Box::new(Expr::Ident(
                pname.clone(),
                crate::lexer::Span { line: 1, col: 1 },
            )))));
        }
    }
    for stmt in &stmts {
        match stmt {
            Stmt::Import { .. } => {}
            Stmt::ExportDecl(inner) => {
                body_stmts.push(inner.as_ref().clone());
                match inner.as_ref() {
                    Stmt::VarDecl(_, name, _, _)
                    | Stmt::FnDecl(name, _, _, _)
                    | Stmt::ClassDecl { name, .. } => {
                        body_stmts.push(Stmt::Expr(Expr::SetMember(
                            Box::new(Expr::Ident(
                                "__aero_cur_ns".to_string(),
                                crate::lexer::Span { line: 1, col: 1 },
                            )),
                            name.clone(),
                            Box::new(Expr::Ident(
                                name.clone(),
                                crate::lexer::Span { line: 1, col: 1 },
                            )),
                        )));
                    }
                    _ => {}
                }
            }
            Stmt::ExportDefault(expr) => {
                body_stmts.push(Stmt::Expr(Expr::SetMember(
                    Box::new(Expr::Ident(
                        "__aero_cur_ns".to_string(),
                        crate::lexer::Span { line: 1, col: 1 },
                    )),
                    "default".to_string(),
                    Box::new(expr.clone()),
                )));
            }
            Stmt::ExportNamed(pairs, from_opt) => {
                let sp = crate::lexer::Span { line: 1, col: 1 };
                let ns_param_opt = if from_opt.is_some() {
                    let p = reexport_ns.get(reexport_idx).cloned();
                    reexport_idx += 1;
                    p
                } else {
                    None
                };
                for (local, exported) in pairs {
                    if let Some(ref ns_param) = ns_param_opt {
                        if local == "*" && exported == "*" {
                            // export * from "..."
                            let copy_stmt = format!(
                                "for (const __k of Object.keys({ns_param})) {{ if (__k !== 'default' && !Object.prototype.hasOwnProperty.call(__aero_cur_ns, __k)) {{ Object.defineProperty(__aero_cur_ns, __k, {{ get() {{ return {ns_param}[__k]; }}, enumerable: true, configurable: true }}); }} }}"
                            );
                            if let Ok(mut parsed) = parser::parse_module(&copy_stmt) {
                                body_stmts.append(&mut parsed);
                            }
                            continue;
                        }
                        let ret_expr = if local == "*" {
                            Expr::Ident(ns_param.clone(), sp)
                        } else {
                            Expr::Member(Box::new(Expr::Ident(ns_param.clone(), sp)), local.clone())
                        };
                        let getter = Expr::Func(
                            None,
                            FnSig {
                                params: Vec::new(),
                                rest: None,
                                is_async: false,
                                is_generator: false,
                                is_arrow: false,
                                source: None,
                            },
                            vec![Stmt::Return(Some(ret_expr))],
                        );
                        let desc = Expr::Object(vec![
                            crate::parser::ObjEntry::Prop("get".to_string(), getter),
                            crate::parser::ObjEntry::Prop("enumerable".to_string(), Expr::Bool(true)),
                            crate::parser::ObjEntry::Prop("configurable".to_string(), Expr::Bool(true)),
                        ]);
                        let def_call = Expr::Call(
                            Box::new(Expr::Member(
                                Box::new(Expr::Ident("Object".to_string(), sp)),
                                "defineProperty".to_string(),
                            )),
                            vec![
                                (Expr::Ident("__aero_cur_ns".to_string(), sp), false),
                                (Expr::Str(exported.clone()), false),
                                (desc, false),
                            ],
                        );
                        body_stmts.push(Stmt::Expr(def_call));
                        continue;
                    }
                    let getter = Expr::Func(
                        None,
                        FnSig {
                            params: Vec::new(),
                            rest: None,
                            is_async: false,
                            is_generator: false,
                            is_arrow: false,
                            source: None,
                        },
                        vec![Stmt::Return(Some(Expr::Ident(local.clone(), sp)))],
                    );
                    let desc = Expr::Object(vec![
                        crate::parser::ObjEntry::Prop("get".to_string(), getter),
                        crate::parser::ObjEntry::Prop("enumerable".to_string(), Expr::Bool(true)),
                        crate::parser::ObjEntry::Prop("configurable".to_string(), Expr::Bool(true)),
                    ]);
                    let def_call = Expr::Call(
                        Box::new(Expr::Member(
                            Box::new(Expr::Ident("Object".to_string(), sp)),
                            "defineProperty".to_string(),
                        )),
                        vec![
                            (Expr::Ident("__aero_cur_ns".to_string(), sp), false),
                            (Expr::Str(exported.clone()), false),
                            (desc, false),
                        ],
                    );
                    body_stmts.push(Stmt::Expr(def_call));
                }
            }
            other => body_stmts.push(other.clone()),
        }
    }

    // Bind import arguments on global right before invoking the module wrapper function.
    vm.realm.set_global("__aero_cur_ns_arg", import_values[0]);
    for (idx, val) in import_values.iter().enumerate().skip(1) {
        let arg_name = format!("__aero_imp_{idx}");
        vm.realm.set_global(&arg_name, *val);
    }

    let is_tla = has_top_level_await_stmts(&body_stmts);
    let wrapper = Stmt::Expr(Expr::Call(
        Box::new(Expr::Func(
            Some(format!("module:{specifier}")),
            FnSig {
                params: import_params,
                rest: None,
                is_async: is_tla,
                is_generator: false,
                is_arrow: false,
                source: None,
            },
            body_stmts,
        )),
        import_arg_exprs,
    ));

    // 3. Compile & execute isolated module body
    let code = {
        let mut ctx = CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        compiler::compile_module_program(&[wrapper], &mut ctx, &live_imports, Some(specifier.to_string()))?
    };
    let prev_spec = vm.realm.modules.current_specifier.replace(specifier.to_string());
    let eval_res = vm.eval_code(code);
    vm.realm.modules.current_specifier = prev_spec;
    let ret_val = eval_res?;

    if let Some(rec) = vm.realm.modules.modules.get_mut(specifier) {
        if is_tla {
            rec.eval_promise = Some(ret_val);
            rec.status = ModuleStatus::Evaluated;
        } else {
            rec.status = ModuleStatus::Evaluated;
        }
    }
    Ok(ns)
}

fn has_top_level_await_stmts(stmts: &[Stmt]) -> bool {
    stmts.iter().any(has_top_level_await_stmt)
}

fn has_top_level_await_stmt(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Expr(e) | Stmt::Return(Some(e)) | Stmt::Throw(e) => has_top_level_await_expr(e),
        Stmt::VarDecl(_, _, Some(e), _) | Stmt::DeclPat(_, _, e, _) | Stmt::AssignPat(_, e) => {
            has_top_level_await_expr(e)
        }
        Stmt::Block(ss) | Stmt::Multi(ss) => has_top_level_await_stmts(ss),
        Stmt::If(c, t, e) => {
            has_top_level_await_expr(c)
                || has_top_level_await_stmt(t)
                || e.as_deref().is_some_and(has_top_level_await_stmt)
        }
        Stmt::While(c, b) => has_top_level_await_expr(c) || has_top_level_await_stmt(b),
        Stmt::DoWhile(b, c) => has_top_level_await_stmt(b) || has_top_level_await_expr(c),
        Stmt::For(i, c, u, b) => {
            i.as_deref().is_some_and(has_top_level_await_stmt)
                || c.as_ref().is_some_and(has_top_level_await_expr)
                || u.as_ref().is_some_and(has_top_level_await_expr)
                || has_top_level_await_stmt(b)
        }
        Stmt::ForIn(_, _, o, b) | Stmt::ForOf(_, _, o, b) => {
            has_top_level_await_expr(o) || has_top_level_await_stmt(b)
        }
        Stmt::ForAwaitOf(_, _, _, _) => true,
        Stmt::Switch(e, cases) => {
            has_top_level_await_expr(e)
                || cases.iter().any(|(ce, ss)| {
                    ce.as_ref().is_some_and(has_top_level_await_expr)
                        || has_top_level_await_stmts(ss)
                })
        }
        Stmt::TryCatch(t, c, f) => {
            has_top_level_await_stmts(t)
                || c.as_ref().is_some_and(|(_, ss)| has_top_level_await_stmts(ss))
                || f.as_ref().is_some_and(|ss| has_top_level_await_stmts(ss))
        }
        Stmt::Labeled(_, b) | Stmt::With(_, b) => has_top_level_await_stmt(b),
        _ => false,
    }
}

fn has_top_level_await_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Await(_) => true,
        Expr::Func(_, _, _) | Expr::ClassExpr { .. } => false,
        Expr::Unary(_, e)
        | Expr::Update(e, _, _)
        | Expr::Assign(_, e)
        | Expr::AssignPat(_, e)
        | Expr::CompoundAssign(_, _, e)
        | Expr::Member(e, _)
        | Expr::OptMember(e, _) => has_top_level_await_expr(e),
        Expr::Binary(_, a, b)
        | Expr::Index(a, b)
        | Expr::OptIndex(a, b)
        | Expr::DeleteProp(a, b)
        | Expr::SetMember(a, _, b) => has_top_level_await_expr(a) || has_top_level_await_expr(b),
        Expr::SetIndex(a, b, c) | Expr::Ternary(a, b, c) => {
            has_top_level_await_expr(a)
                || has_top_level_await_expr(b)
                || has_top_level_await_expr(c)
        }
        Expr::Call(c, args)
        | Expr::CallMethod(c, _, args)
        | Expr::OptCall(c, args)
        | Expr::New(c, args) => {
            has_top_level_await_expr(c) || args.iter().any(|(a, _)| has_top_level_await_expr(a))
        }
        Expr::Array(items) => items.iter().any(|(e, _)| has_top_level_await_expr(e)),
        Expr::Object(entries) => entries.iter().any(|ent| match ent {
            crate::parser::ObjEntry::Prop(_, e) | crate::parser::ObjEntry::Spread(e) => {
                has_top_level_await_expr(e)
            }
            crate::parser::ObjEntry::Computed(k, v) => {
                has_top_level_await_expr(k) || has_top_level_await_expr(v)
            }
            _ => false,
        }),
        Expr::Template(_, es) => es.iter().any(has_top_level_await_expr),
        Expr::TaggedTemplate(t, _, es) => {
            has_top_level_await_expr(t) || es.iter().any(has_top_level_await_expr)
        }
        Expr::Seq(es) => es.iter().any(has_top_level_await_expr),
        _ => false,
    }
}
