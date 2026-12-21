//! ES Modules Loader, Linker & Namespace Evaluator (M4).

use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use hashbrown::HashMap;

use crate::compiler::{self, CompileCtx};
use crate::heap::{GcKind, GcPtr};
use crate::interp::Vm;
use crate::object::{JsObject, ObjectKind};
use crate::parser::{self, Expr, Stmt};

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
}

#[derive(Default)]
pub struct ModuleRegistry {
    modules: HashMap<String, ModuleRecord>,
}

impl ModuleRegistry {
    pub fn new() -> Self {
        Self {
            modules: HashMap::new(),
        }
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

    let stmts = parser::parse_program(&source)?;

    // 1. Evaluate dependencies first and collect bindings so later deps don't clobber globals.
    let mut pending_bindings: Vec<(String, crate::value::Value)> = Vec::new();
    for stmt in &stmts {
        if let Stmt::Import {
            specifiers,
            default_local,
            ns_local,
            source: dep_spec,
        } = stmt
        {
            let resolved_dep = resolve_module_specifier(specifier, dep_spec);
            let target_spec = if vm.realm.modules.modules.contains_key(&resolved_dep) {
                resolved_dep.as_str()
            } else {
                dep_spec.as_str()
            };
            let dep_ns = evaluate_module(vm, target_spec)?;
            if let Some(def_name) = default_local {
                let def_atom = vm.realm.atoms.intern("default");
                let val = vm
                    .realm
                    .get_prop_on(dep_ns, def_atom)
                    .unwrap_or(crate::value::Value::UNDEFINED);
                pending_bindings.push((def_name.clone(), val));
            }
            if let Some(ns_name) = ns_local {
                pending_bindings.push((ns_name.clone(), dep_ns.as_value()));
            }
            for (imported, local) in specifiers {
                let imp_atom = vm.realm.atoms.intern(imported);
                let val = vm
                    .realm
                    .get_prop_on(dep_ns, imp_atom)
                    .unwrap_or(crate::value::Value::UNDEFINED);
                pending_bindings.push((local.clone(), val));
            }
        }
    }
    for (local, val) in pending_bindings {
        vm.realm.set_global(&local, val);
    }

    // 2. Rewrite export statements so live bindings populate `ns` immediately as they execute
    //    (needed for self-imports like `import * as o from "./self.js"; t.C(o)`).
    let cur_ns_atom = vm.realm.atoms.intern("__aero_cur_ns");
    let prev_ns = vm.realm.get_prop_on(vm.realm.global, cur_ns_atom);
    vm.realm.set_global("__aero_cur_ns", ns.as_value());

    let mut exec_stmts: Vec<Stmt> = Vec::with_capacity(stmts.len() * 2);
    for stmt in &stmts {
        exec_stmts.push(stmt.clone());
        match stmt {
            Stmt::ExportDecl(inner) => match inner.as_ref() {
                Stmt::VarDecl(_, name, _, _)
                | Stmt::FnDecl(name, _, _, _)
                | Stmt::ClassDecl { name, .. } => {
                    exec_stmts.push(Stmt::Expr(Expr::SetMember(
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
            },
            Stmt::ExportDefault(_) => {
                exec_stmts.push(Stmt::Expr(Expr::SetMember(
                    Box::new(Expr::Ident(
                        "__aero_cur_ns".to_string(),
                        crate::lexer::Span { line: 1, col: 1 },
                    )),
                    "default".to_string(),
                    Box::new(Expr::Ident(
                        "__export_default__".to_string(),
                        crate::lexer::Span { line: 1, col: 1 },
                    )),
                )));
            }
            Stmt::ExportNamed(pairs) => {
                for (local, exported) in pairs {
                    exec_stmts.push(Stmt::Expr(Expr::SetMember(
                        Box::new(Expr::Ident(
                            "__aero_cur_ns".to_string(),
                            crate::lexer::Span { line: 1, col: 1 },
                        )),
                        exported.clone(),
                        Box::new(Expr::Ident(
                            local.clone(),
                            crate::lexer::Span { line: 1, col: 1 },
                        )),
                    )));
                }
            }
            _ => {}
        }
    }

    // 3. Compile & execute module body
    let code = {
        let mut ctx = CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        compiler::compile_program(&exec_stmts, &mut ctx)?
    };
    let eval_res = vm.eval_code(code);
    if let Some(p) = prev_ns {
        vm.realm.set_global("__aero_cur_ns", p);
    }
    eval_res?;

    // 4. Ensure exported bindings are synced onto namespace object
    for stmt in &stmts {
        match stmt {
            Stmt::ExportDecl(inner) => match inner.as_ref() {
                Stmt::VarDecl(_, name, _, _)
                | Stmt::FnDecl(name, _, _, _)
                | Stmt::ClassDecl { name, .. } => {
                    let atom = vm.realm.atoms.intern(name);
                    let val = vm
                        .realm
                        .get_prop_on(vm.realm.global, atom)
                        .unwrap_or(crate::value::Value::UNDEFINED);
                    vm.realm.set_prop_on(ns, name, val);
                }
                _ => {}
            },
            Stmt::ExportDefault(_) => {
                let atom = vm.realm.atoms.intern("__export_default__");
                let val = vm
                    .realm
                    .get_prop_on(vm.realm.global, atom)
                    .unwrap_or(crate::value::Value::UNDEFINED);
                vm.realm.set_prop_on(ns, "default", val);
            }
            Stmt::ExportNamed(pairs) => {
                for (local, exported) in pairs {
                    let atom = vm.realm.atoms.intern(local);
                    let val = vm
                        .realm.get_prop_on(vm.realm.global, atom)
                        .unwrap_or(crate::value::Value::UNDEFINED);
                    vm.realm.set_prop_on(ns, exported, val);
                }
            }
            _ => {}
        }
    }

    if let Some(rec) = vm.realm.modules.modules.get_mut(specifier) {
        rec.status = ModuleStatus::Evaluated;
    }
    Ok(ns)
}
