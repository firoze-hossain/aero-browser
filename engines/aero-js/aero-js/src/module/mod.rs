//! ES Modules Loader, Linker & Namespace Evaluator (M4).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use hashbrown::HashMap;

use crate::compiler::{self, CompileCtx};
use crate::heap::{GcKind, GcPtr};
use crate::interp::Vm;
use crate::object::{JsObject, ObjectKind};
use crate::parser::{self, Stmt};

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

pub fn evaluate_module(vm: &mut Vm, specifier: &str) -> Result<GcPtr<JsObject>, String> {
    if let Some(rec) = vm.realm.modules.modules.get(specifier)
        && rec.status != ModuleStatus::Unlinked
            && let Some(ns) = rec.namespace {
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

    // 1. Resolve & bind imports into global scope for this module evaluation
    for stmt in &stmts {
        if let Stmt::Import {
            specifiers,
            default_local,
            ns_local,
            source: dep_spec,
        } = stmt
        {
            let dep_ns = evaluate_module(vm, dep_spec)?;
            if let Some(def_name) = default_local {
                let def_atom = vm.realm.atoms.intern("default");
                let val = vm
                    .realm
                    .get_prop_on(dep_ns, def_atom)
                    .unwrap_or(crate::value::Value::UNDEFINED);
                vm.realm.set_global(def_name, val);
            }
            if let Some(ns_name) = ns_local {
                vm.realm.set_global(ns_name, dep_ns.as_value());
            }
            for (imported, local) in specifiers {
                let imp_atom = vm.realm.atoms.intern(imported);
                let val = vm
                    .realm
                    .get_prop_on(dep_ns, imp_atom)
                    .unwrap_or(crate::value::Value::UNDEFINED);
                vm.realm.set_global(local, val);
            }
        }
    }

    // 2. Compile & execute module body
    let code = {
        let mut ctx = CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        compiler::compile_program(&stmts, &mut ctx)?
    };
    vm.eval_code(code)?;

    // 3. Populate exported bindings onto namespace object
    for stmt in &stmts {
        match stmt {
            Stmt::ExportDecl(inner) => match inner.as_ref() {
                Stmt::VarDecl(_, name, _, _) | Stmt::FnDecl(name, _, _, _) => {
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
                        .realm
                        .get_prop_on(vm.realm.global, atom)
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
