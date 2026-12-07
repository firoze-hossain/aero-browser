#![no_std]
#![forbid(unsafe_code)]

//! AeroJS Public Embedding API (`no_std + alloc`, `#![forbid(unsafe_code)]`).
//! Only public surface intended for embedders.

extern crate alloc;

use alloc::string::String;
use core::sync::atomic::Ordering;

pub use aero_js::value::Value;

pub struct Runtime {
    vm: aero_js::interp::Vm,
}

impl Runtime {
    pub fn new() -> Self {
        Self {
            vm: aero_js::interp::Vm::new(),
        }
    }

    pub fn eval(&mut self, source: &str) -> Result<Value, String> {
        aero_js::eval_in_vm(&mut self.vm, source)
    }

    pub fn eval_formatted(&mut self, source: &str) -> Result<String, String> {
        let val = self.eval(source)?;
        Ok(self.vm.format_value(val))
    }

    pub fn format(&self, val: Value) -> String {
        self.vm.format_value(val)
    }

    pub fn set_limits(&mut self, max_frames: usize, max_regs: usize, max_heap_bytes: usize) {
        self.vm.limits.max_frames = max_frames;
        self.vm.limits.max_regs = max_regs;
        self.vm.limits.max_heap_bytes = max_heap_bytes;
    }

    pub fn interrupt(&self) {
        self.vm.limits.interrupt.store(true, Ordering::Relaxed);
    }

    pub fn clear_interrupt(&self) {
        self.vm.limits.interrupt.store(false, Ordering::Relaxed);
    }

    pub fn console_output(&self) -> &[String] {
        &self.vm.realm.console_output
    }

    pub fn register_host_fn<F>(&mut self, name: &str, mut func: F)
    where
        F: FnMut(&[Value]) -> Result<Value, String> + 'static,
    {
        let obj = self.vm.realm.register_host(&mut self.vm.heap, move |vm, _this, args| {
            func(args).map_err(|msg| vm.make_error(&msg))
        });
        self.vm.realm.set_global(name, obj.as_value());
    }

    pub fn collect_gc(&mut self) -> usize {
        self.vm.heap.collect(&[self.vm.realm.global.as_value()])
    }

    pub fn heap_live_objects(&self) -> usize {
        self.vm.heap.live_count()
    }

    pub fn heap_collections(&self) -> usize {
        self.vm.heap.collections()
    }

    pub fn register_module(&mut self, specifier: &str, source: &str) {
        self.vm.realm.modules.register(specifier, source);
    }

    pub fn eval_module(&mut self, specifier: &str) -> Result<Value, String> {
        let ns = aero_js::module::evaluate_module(&mut self.vm, specifier)?;
        Ok(ns.as_value())
    }

    pub fn get_prop(&mut self, obj: Value, name: &str) -> Option<Value> {
        let o = obj.as_object()?;
        let atom = self.vm.realm.atoms.intern(name);
        self.vm.realm.get_prop_on(o, atom)
    }

    pub fn set_global(&mut self, name: &str, val: Value) {
        self.vm.realm.set_global(name, val);
    }

    pub fn run_microtasks(&mut self) {
        self.vm.run_microtasks();
    }

    pub fn code_cache_len(&self) -> usize {
        self.vm.code_cache.len()
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}
