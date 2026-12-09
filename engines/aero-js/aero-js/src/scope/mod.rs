//! Compile-time Scope Analysis: register slots, upvalues, and TDZ tracking.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use hashbrown::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindingKind {
    Let,
    Const,
    Var,
    Param,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpvalueDesc {
    pub index: u16,
    pub is_local: bool,
}

#[derive(Debug, Clone)]
pub struct LocalSlot {
    pub name: String,
    pub reg: u16,
    pub kind: BindingKind,
    pub is_captured: bool,
}

pub struct ScopeFrame {
    pub locals: Vec<LocalSlot>,
    pub name_to_reg: HashMap<String, u16>,
    pub upvalues: Vec<UpvalueDesc>,
    pub upvalue_names: HashMap<String, u16>,
    pub is_function: bool,
}

impl ScopeFrame {
    pub fn new(is_function: bool) -> Self {
        Self {
            locals: Vec::new(),
            name_to_reg: HashMap::new(),
            upvalues: Vec::new(),
            upvalue_names: HashMap::new(),
            is_function,
        }
    }

    pub fn declare(&mut self, name: &str, kind: BindingKind) -> u16 {
        if let Some(&r) = self.name_to_reg.get(name) {
            return r;
        }
        let reg = self.locals.len() as u16;
        self.locals.push(LocalSlot {
            name: name.to_string(),
            reg,
            kind,
            is_captured: false,
        });
        self.name_to_reg.insert(name.to_string(), reg);
        reg
    }

    pub fn declare_min_reg(&mut self, name: &str, kind: BindingKind, min_reg: u16) -> u16 {
        if let Some(&r) = self.name_to_reg.get(name) {
            return r;
        }
        while (self.locals.len() as u16) < min_reg {
            let idx = self.locals.len() as u16;
            self.locals.push(LocalSlot {
                name: String::new(),
                reg: idx,
                kind: BindingKind::Var,
                is_captured: false,
            });
        }
        let reg = self.locals.len() as u16;
        self.locals.push(LocalSlot {
            name: name.to_string(),
            reg,
            kind,
            is_captured: false,
        });
        self.name_to_reg.insert(name.to_string(), reg);
        reg
    }

    pub fn declare_shadow_reg(&mut self, name: &str, kind: BindingKind, min_reg: u16) -> u16 {
        while (self.locals.len() as u16) < min_reg {
            let idx = self.locals.len() as u16;
            self.locals.push(LocalSlot {
                name: String::new(),
                reg: idx,
                kind: BindingKind::Var,
                is_captured: false,
            });
        }
        let reg = self.locals.len() as u16;
        self.locals.push(LocalSlot {
            name: name.to_string(),
            reg,
            kind,
            is_captured: false,
        });
        self.name_to_reg.insert(name.to_string(), reg);
        reg
    }

    pub fn lookup_local(&self, name: &str) -> Option<u16> {
        self.name_to_reg.get(name).copied()
    }
}

pub fn resolve_upvalue(scopes: &mut [ScopeFrame], depth: usize, name: &str) -> Option<u16> {
    if depth == 0 {
        return None;
    }
    if let Some(&idx) = scopes[depth].upvalue_names.get(name) {
        return Some(idx);
    }
    let parent = depth - 1;
    if let Some(local_reg) = scopes[parent].lookup_local(name) {
        scopes[parent].locals[local_reg as usize].is_captured = true;
        let idx = scopes[depth].upvalues.len() as u16;
        scopes[depth].upvalues.push(UpvalueDesc {
            index: local_reg,
            is_local: true,
        });
        scopes[depth].upvalue_names.insert(name.to_string(), idx);
        return Some(idx);
    }
    if let Some(parent_uv) = resolve_upvalue(scopes, parent, name) {
        let idx = scopes[depth].upvalues.len() as u16;
        scopes[depth].upvalues.push(UpvalueDesc {
            index: parent_uv,
            is_local: false,
        });
        scopes[depth].upvalue_names.insert(name.to_string(), idx);
        return Some(idx);
    }
    None
}
