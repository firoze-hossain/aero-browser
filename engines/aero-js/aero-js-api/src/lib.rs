#![no_std]
#![forbid(unsafe_code)]

//! AeroJS Public Embedding API (`no_std + alloc`, `#![forbid(unsafe_code)]`).
//! Only public surface intended for embedders.

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use aero_js::heap::GcKind;
use aero_js::object::{JsObject, ObjectKind, TypedArrayKind};
use aero_js::string::JsString;
pub use aero_js::value::Value;

pub struct Runtime {
    vm: aero_js::interp::Vm,
}

impl Runtime {
    pub fn new() -> Self {
        let mut vm = aero_js::interp::Vm::new();
        #[cfg(feature = "std")]
        {
            if std::env::var("AERO_NOJIT").is_ok_and(|v| v == "1") {
                vm.jit_enabled = false;
            } else if std::env::var("AERO_JIT").is_ok_and(|v| v == "1") {
                vm.jit_enabled = true;
            }
        }
        Self { vm }
    }

    pub fn set_jit_enabled(&mut self, enabled: bool) {
        self.vm.jit_enabled = enabled;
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

    pub fn set_max_steps(&mut self, max_steps: u64) {
        self.vm.limits.max_steps = max_steps;
    }

    pub fn set_max_wall_ms(&mut self, max_wall_ms: u64) {
        self.vm.limits.max_wall_ms = max_wall_ms;
    }

    pub fn interrupt(&self) {
        self.vm.limits.interrupt.store(true, Ordering::Relaxed);
    }

    pub fn clear_interrupt(&self) {
        self.vm.limits.interrupt.store(false, Ordering::Relaxed);
    }

    pub fn interrupt_handle(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.vm.limits.interrupt.clone()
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

    pub fn register_host_str_fn<F>(&mut self, name: &str, mut func: F)
    where
        F: FnMut(&[Value]) -> Result<String, String> + 'static,
    {
        let obj = self.vm.realm.register_host(&mut self.vm.heap, move |vm, _this, args| {
            let s = func(args).map_err(|msg| vm.make_error(&msg))?;
            Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
        });
        self.vm.realm.set_global(name, obj.as_value());
    }

    /// Registers a host function taking `(handle_id: i64, bytes: &[u8])` with zero-copy
    /// extraction from `ArrayBuffer` or `TypedArray` (`Uint8Array`, etc.) and returning a `String`.
    pub fn register_host_bytes_to_str_fn<F>(&mut self, name: &str, mut func: F)
    where
        F: FnMut(i64, &[u8]) -> Result<String, String> + 'static,
    {
        let obj = self.vm.realm.register_host(&mut self.vm.heap, move |vm, _this, args| {
            let handle = args
                .first()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64;
            let val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
            let owned: Vec<u8>;
            let slice: &[u8] = if let Some(o) = val.as_object() {
                match o.kind {
                    ObjectKind::ArrayBuffer(buf_id) => vm
                        .realm
                        .buffers
                        .get(buf_id as usize)
                        .map(|v| v.as_slice())
                        .unwrap_or(&[]),
                    ObjectKind::TypedArray {
                        buf_id,
                        kind,
                        byte_offset,
                        len,
                    } => {
                        let byte_len = len.saturating_mul(kind.elem_size());
                        vm.realm
                            .buffers
                            .get(buf_id as usize)
                            .and_then(|v| v.get(byte_offset..byte_offset.saturating_add(byte_len)))
                            .unwrap_or(&[])
                    }
                    ObjectKind::Array => {
                        owned = o
                            .elements
                            .iter()
                            .map(|e| e.as_i32().unwrap_or(0) as u8)
                            .collect();
                        &owned
                    }
                    _ => &[],
                }
            } else {
                &[]
            };
            match func(handle, slice) {
                Ok(s) => Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value()),
                Err(msg) => Err(vm.make_error(&msg)),
            }
        });
        let realm = &mut self.vm.realm;
        let global = realm.global;
        realm.set_prop_on(global, name, obj.as_value());
    }

    /// Registers a host function taking `(handle_id: i64, bytes: &[u8])` with zero-copy
    /// extraction from `ArrayBuffer` or `TypedArray` (`Uint8Array`, etc.).
    pub fn register_host_bytes_fn<F>(&mut self, name: &str, mut func: F)
    where
        F: FnMut(i64, &[u8]) -> Result<Value, String> + 'static,
    {
        let obj = self.vm.realm.register_host(&mut self.vm.heap, move |vm, _this, args| {
            let handle = args
                .first()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as i64;
            let val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
            let owned: Vec<u8>;
            let slice: &[u8] = if let Some(o) = val.as_object() {
                match o.kind {
                    ObjectKind::ArrayBuffer(buf_id) => vm
                        .realm
                        .buffers
                        .get(buf_id as usize)
                        .map(|v| v.as_slice())
                        .unwrap_or(&[]),
                    ObjectKind::TypedArray {
                        buf_id,
                        kind,
                        byte_offset,
                        len,
                    } => {
                        let byte_len = len.saturating_mul(kind.elem_size());
                        vm.realm
                            .buffers
                            .get(buf_id as usize)
                            .and_then(|v| v.get(byte_offset..byte_offset.saturating_add(byte_len)))
                            .unwrap_or(&[])
                    }
                    ObjectKind::Array => {
                        owned = o
                            .elements
                            .iter()
                            .map(|e| e.as_i32().unwrap_or(0) as u8)
                            .collect();
                        &owned
                    }
                    _ => &[],
                }
            } else {
                &[]
            };
            func(handle, slice).map_err(|msg| vm.make_error(&msg))
        });
        self.vm.realm.set_global(name, obj.as_value());
    }

    pub fn new_host_fn<F>(&mut self, mut func: F) -> Value
    where
        F: FnMut(Value, &[Value]) -> Result<Value, String> + 'static,
    {
        self.vm
            .realm
            .register_host(&mut self.vm.heap, move |vm, this, args| {
                func(this, args).map_err(|msg| vm.make_error(&msg))
            })
            .as_value()
    }

    pub fn new_string(&mut self, s: &str) -> Value {
        JsString::from_str_alloc(&mut self.vm.heap, s).as_value()
    }

    pub fn new_object(&mut self) -> Value {
        self.vm
            .heap
            .alloc(
                GcKind::Object,
                JsObject::new(
                    self.vm.realm.shapes.root(),
                    Some(self.vm.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            )
            .as_value()
    }

    pub fn new_array(&mut self, items: &[Value]) -> Value {
        let mut obj = self.vm.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.vm.realm.shapes.root(),
                Some(self.vm.realm.array_proto),
                ObjectKind::Array,
            ),
        );
        obj.elements.extend_from_slice(items);
        obj.as_value()
    }

    pub fn new_uint8_array(&mut self, bytes: &[u8]) -> Value {
        let len = bytes.len();
        let buf_id = self.vm.realm.buffers.len() as u32;
        self.vm.realm.buffers.push(bytes.to_vec());
        self.vm
            .heap
            .alloc(
                GcKind::Object,
                JsObject::new(
                    self.vm.realm.shapes.root(),
                    Some(self.vm.realm.uint8array_proto),
                    ObjectKind::TypedArray {
                        buf_id,
                        kind: TypedArrayKind::Uint8,
                        byte_offset: 0,
                        len,
                    },
                ),
            )
            .as_value()
    }

    pub fn read_bytes(&self, val: Value) -> Option<Vec<u8>> {
        let obj = val.as_object()?;
        match obj.kind {
            ObjectKind::ArrayBuffer(bid) => self.vm.realm.buffers.get(bid as usize).cloned(),
            ObjectKind::TypedArray {
                buf_id,
                byte_offset,
                len,
                ..
            } => {
                let buf = self.vm.realm.buffers.get(buf_id as usize)?;
                let end = (byte_offset + len).min(buf.len());
                Some(buf[byte_offset..end].to_vec())
            }
            ObjectKind::Array => Some(
                obj.elements
                    .iter()
                    .map(|&v| (self.vm.to_i32(v) & 0xFF) as u8)
                    .collect(),
            ),
            _ => None,
        }
    }

    pub fn set_prop(&mut self, obj: Value, name: &str, val: Value) -> bool {
        let Some(o) = obj.as_object() else {
            return false;
        };
        self.vm.realm.set_prop_on(o, name, val);
        true
    }

    pub fn define_accessor(&mut self, obj: Value, name: &str, getter: Value, setter: Value) -> bool {
        let Some(o) = obj.as_object() else {
            return false;
        };
        self.vm.realm.define_accessor_on(o, name, getter, setter);
        true
    }

    pub fn is_callable(&self, v: Value) -> bool {
        let mut cur = v;
        for _ in 0..32 {
            let Some(o) = cur.as_object() else {
                return false;
            };
            match o.kind {
                ObjectKind::Function(_)
                | ObjectKind::Native(_)
                | ObjectKind::BoundFunction { .. } => return true,
                ObjectKind::Proxy { target, .. } => cur = target,
                _ => return false,
            }
        }
        false
    }

    pub fn call(&mut self, callee: Value, this_arg: Value, args: &[Value]) -> Result<Value, String> {
        self.vm.reset_step_budget_if_idle();
        self.vm
            .call_value(callee, this_arg, args)
            .map_err(|e| self.vm.format_value(e))
    }

    pub fn new_resolved_promise(&mut self, val: Value) -> Value {
        let (pid, p_val) = self.vm.create_promise();
        self.vm.settle_promise(pid, true, val);
        p_val
    }

    pub fn new_rejected_promise(&mut self, msg: &str) -> Value {
        let err = self.vm.make_error(msg);
        let (pid, p_val) = self.vm.create_promise();
        self.vm.settle_promise(pid, false, err);
        p_val
    }

    pub fn new_host_object<T: 'static>(&mut self, data: T) -> Value {
        let id = self.vm.realm.host_data.len() as u32;
        self.vm.realm.host_data.push(alloc::boxed::Box::new(data));
        self.vm
            .heap
            .alloc(
                GcKind::Object,
                JsObject::new(
                    self.vm.realm.shapes.root(),
                    Some(self.vm.realm.object_proto),
                    ObjectKind::HostData(id),
                ),
            )
            .as_value()
    }

    pub fn downcast_host<T: 'static>(&self, val: Value) -> Option<&T> {
        let obj = val.as_object()?;
        if let ObjectKind::HostData(id) = obj.kind {
            self.vm.realm.host_data.get(id as usize)?.downcast_ref::<T>()
        } else {
            None
        }
    }

    pub fn downcast_host_mut<T: 'static>(&mut self, val: Value) -> Option<&mut T> {
        let obj = val.as_object()?;
        if let ObjectKind::HostData(id) = obj.kind {
            self.vm.realm.host_data.get_mut(id as usize)?.downcast_mut::<T>()
        } else {
            None
        }
    }

    pub fn collect_gc(&mut self) -> usize {
        self.vm.collect_gc()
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

    pub fn register_module_alias(&mut self, alias: &str, target: &str) {
        self.vm.realm.modules.register_alias(alias, target);
    }

    pub fn set_module_fetcher(&mut self, fetcher: alloc::boxed::Box<dyn FnMut(&str) -> Option<(String, String)>>) {
        self.vm.realm.modules.set_fetcher(fetcher);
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

    pub fn drain_unhandled_rejections(&mut self) -> Vec<String> {
        core::mem::take(&mut self.vm.unhandled_rejections)
    }

    pub fn dump_native_prof(&self) -> (u64, u64, Vec<(String, u64, u64)>) {
        self.vm.dump_native_prof()
    }

    pub fn code_cache_len(&self) -> usize {
        self.vm.code_cache.len()
    }

    pub fn preparse(&self, source: &str) -> Result<Vec<(String, usize)>, String> {
        aero_js::parser::preparse_summary(source)
    }

    pub fn source_cache_key(&self, url: &str, source: &str) -> u64 {
        let h_url = aero_js::bytecode::CodeBlock::hash_source(url);
        let h_src = aero_js::bytecode::CodeBlock::hash_source(source);
        h_url ^ h_src.rotate_left(17)
    }

    /// Evaluate a script with URL+hash cache lookup and `code_cache` reuse (`T7`).
    pub fn eval_cached(&mut self, url: &str, source: &str) -> Result<(Value, bool), String> {
        let key = self.source_cache_key(url, source);
        let hit = self.vm.code_cache.contains_key(&key);
        self.vm.last_source = Some(String::from(source));
        if let Some(&cb) = self.vm.code_cache.get(&key) {
            let val = self.vm.eval_code(cb)?;
            return Ok((val, true));
        }
        let stmts = aero_js::parser::parse_program(source)?;
        let murl = if url.starts_with("http://") || url.starts_with("https://") {
            Some(String::from(url))
        } else {
            None
        };
        let cb = {
            let mut ctx = aero_js::compiler::CompileCtx {
                heap: &mut self.vm.heap,
                atoms: &mut self.vm.realm.atoms,
            };
            aero_js::compiler::compile_script_with_url(&stmts, &mut ctx, murl)?
        };
        self.vm.code_cache.insert(key, cb);
        let val = self.vm.eval_code(cb)?;
        Ok((val, hit))
    }

    /// Install the TC39 test262 host `$262` object (`global`, `gc`, `detachArrayBuffer`, `evalScript`, `createRealm`, `agent`).
    pub fn install_test262_host(&mut self) {
        let gc_fn = self
            .vm
            .realm
            .register_native_fn(&mut self.vm.heap, |vm, _this, _args| {
                vm.collect_gc();
                Ok(Value::UNDEFINED)
            }, "gc", 0)
            .as_value();
        let detach_fn = self
            .vm
            .realm
            .register_native_fn(&mut self.vm.heap, |vm, _this, args| {
                if let Some(obj) = args.first().and_then(|v| v.as_object())
                    && let aero_js::object::ObjectKind::ArrayBuffer(bid) = obj.kind
                    && let Some(buf) = vm.realm.buffers.get_mut(bid as usize)
                {
                    buf.clear();
                    vm.realm.detached_buffers.insert(bid);
                }
                Ok(Value::UNDEFINED)
            }, "detachArrayBuffer", 1)
            .as_value();
        let create_realm_fn = self
            .vm
            .realm
            .register_native_fn(&mut self.vm.heap, |vm, _this, _args| {
                let child_global = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
                );
                vm.realm.set_prop_on(child_global, "globalThis", child_global.as_value());
                // Distinct Symbol constructor + for/keyFor sharing vm.realm.symbol_registry
                let sym_for = vm.realm.register_native_fn(&mut vm.heap, |vm, _this, args| {
                    let arg = args.first().copied().unwrap_or(Value::UNDEFINED);
                    let key = if let Some(s) = arg.as_string() {
                        s.to_rust_string()
                    } else if arg.is_symbol() {
                        return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
                    } else {
                        vm.format_value(arg)
                    };
                    if let Some(&id) = vm.realm.symbol_registry.get(&key) {
                        return Ok(Value::from_symbol(id));
                    }
                    let val = vm.realm.alloc_symbol(Some(&key));
                    if let Some(id) = val.as_symbol() {
                        vm.realm.symbol_registry.insert(key, id);
                    }
                    Ok(val)
                }, "for", 1).as_value();
                let sym_key_for = vm.realm.register_native_fn(&mut vm.heap, |vm, _this, args| {
                    let Some(sym) = args.first().and_then(|v| v.as_symbol()) else {
                        return Err(vm.make_type_error("Symbol.keyFor requires a Symbol"));
                    };
                    for (k, &id) in &vm.realm.symbol_registry {
                        if id == sym {
                            return Ok(JsString::from_str_alloc(&mut vm.heap, k).as_value());
                        }
                    }
                    Ok(Value::UNDEFINED)
                }, "keyFor", 1).as_value();
                let sym_obj = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.function_proto), ObjectKind::Ordinary),
                );
                vm.realm.set_prop_on(sym_obj, "for", sym_for);
                vm.realm.set_prop_on(sym_obj, "keyFor", sym_key_for);
                let sym_a = vm.realm.atoms.intern("Symbol");
                if let Some(orig_sym) = vm.realm.get_prop_on(vm.realm.global, sym_a).and_then(|v| v.as_object()) {
                    for wk in ["iterator", "asyncIterator", "toStringTag", "toPrimitive", "hasInstance", "species", "match", "matchAll", "replace", "search", "split", "isConcatSpreadable", "unscopables", "prototype"] {
                        let wa = vm.realm.atoms.intern(wk);
                        if let Some(wv) = vm.realm.get_prop_on(orig_sym, wa) {
                            vm.realm.set_prop_on(sym_obj, wk, wv);
                        }
                    }
                }
                vm.realm.set_prop_on(child_global, "Symbol", sym_obj.as_value());
                for gname in [
                    "Object", "Array", "Function", "String", "Number", "Boolean",
                    "Date", "BigInt", "RegExp", "Map", "Set", "WeakMap", "WeakSet",
                    "Promise", "JSON", "Math", "Intl", "Proxy", "Reflect",
                    "ArrayBuffer", "DataView", "Int8Array", "Uint8Array", "Int32Array", "Float64Array",
                    "Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "URIError", "EvalError",
                    "eval", "parseInt", "parseFloat", "isNaN", "isFinite", "undefined", "NaN", "Infinity",
                ] {
                    let ga = vm.realm.atoms.intern(gname);
                    if let Some(gv) = vm.realm.get_prop_on(vm.realm.global, ga) {
                        vm.realm.set_prop_on(child_global, gname, gv);
                    }
                }
                let realm_obj = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
                );
                vm.realm.set_prop_on(realm_obj, "global", child_global.as_value());
                let g262_a = vm.realm.atoms.intern("$262");
                if let Some(g262) = vm.realm.get_prop_on(vm.realm.global, g262_a).and_then(|v| v.as_object()) {
                    for k in ["evalScript", "gc", "detachArrayBuffer", "createRealm"] {
                        let ka = vm.realm.atoms.intern(k);
                        if let Some(kv) = vm.realm.get_prop_on(g262, ka) {
                            vm.realm.set_prop_on(realm_obj, k, kv);
                        }
                    }
                }
                Ok(realm_obj.as_value())
            }, "createRealm", 0)
            .as_value();
        let obj = self.new_object();
        let g = self.vm.realm.global.as_value();
        self.set_prop(obj, "global", g);
        self.set_prop(obj, "gc", gc_fn);
        self.set_prop(obj, "detachArrayBuffer", detach_fn);
        self.set_prop(obj, "createRealm", create_realm_fn);
        self.set_global("$262", obj);
        let _ = self.eval(
            "$262.evalScript = function(s) { return eval(s); };\n\
             $262.agent = { start: function(){}, broadcast: function(){}, getReport: function(){ return null; }, sleep: function(){} };",
        );
    }

    /// Persistent disk bytecode cache (`F6`): caches full serialized `CodeBlock` bytecode
    /// (`<cache_dir>/<key>.aeroc`) and decodes/runs it on warm hits without re-parsing/compiling.
    #[cfg(feature = "std")]
    pub fn eval_cached_disk(
        &mut self,
        cache_dir: &std::path::Path,
        url: &str,
        source: &str,
    ) -> Result<(Value, bool), String> {
        let key = self.source_cache_key(url, source);
        self.vm.last_source = Some(String::from(source));
        if let Some(&cb) = self.vm.code_cache.get(&key) {
            let val = self.vm.eval_code(cb)?;
            return Ok((val, true));
        }
        let _ = std::fs::create_dir_all(cache_dir);
        let cache_file = cache_dir.join(format!("{key:016x}.aeroc"));
        if let Ok(bytes) = std::fs::read(&cache_file)
            && bytes.len() >= 24
            && bytes[..8] == *b"AEROC005"
            && bytes[8..16] == key.to_le_bytes()
            && bytes[16..24] == (source.len() as u64).to_le_bytes()
            && let Ok(cb) = aero_js::bytecode::codec::decode_code_block(
                &bytes[24..],
                &mut self.vm.heap,
                &mut self.vm.realm.atoms,
            )
        {
            self.vm.code_cache.insert(key, cb);
            let val = self.vm.eval_code(cb)?;
            return Ok((val, true));
        }

        let (val, _) = self.eval_cached(url, source)?;
        if let Some(&cb) = self.vm.code_cache.get(&key) {
            let encoded = aero_js::bytecode::codec::encode_code_block(&cb, &self.vm.realm.atoms);
            let mut blob = Vec::with_capacity(24 + encoded.len());
            blob.extend_from_slice(b"AEROC005");
            blob.extend_from_slice(&key.to_le_bytes());
            blob.extend_from_slice(&(source.len() as u64).to_le_bytes());
            blob.extend_from_slice(&encoded);
            let _ = std::fs::write(&cache_file, blob);
        }
        Ok((val, false))
    }

    /// Snapshot compiled `code_cache` bytecode (`AEROSNAP2`) and restore into a fresh `Runtime`.
    pub fn save_snapshot(&self) -> Vec<u8> {
        let mut out = Vec::from(&b"AEROSNAP2"[..]);
        let n = (self.vm.code_cache.len() as u32).to_le_bytes();
        out.extend_from_slice(&n);
        for (&key, &cb) in &self.vm.code_cache {
            let encoded = aero_js::bytecode::codec::encode_code_block(&cb, &self.vm.realm.atoms);
            out.extend_from_slice(&key.to_le_bytes());
            out.extend_from_slice(&(encoded.len() as u32).to_le_bytes());
            out.extend_from_slice(&encoded);
        }
        out
    }

    pub fn from_snapshot(bytes: &[u8]) -> Result<Self, String> {
        if bytes.starts_with(b"AEROSNAP1") {
            return Ok(Self::new());
        }
        if !bytes.starts_with(b"AEROSNAP2") || bytes.len() < 13 {
            return Err(String::from("Invalid AeroJS startup snapshot"));
        }
        let mut rt = Self::new();
        let count = u32::from_le_bytes([bytes[9], bytes[10], bytes[11], bytes[12]]) as usize;
        let mut pos = 13usize;
        for _ in 0..count {
            if pos + 12 > bytes.len() {
                return Err(String::from("Truncated AeroJS snapshot"));
            }
            let key = u64::from_le_bytes([
                bytes[pos],
                bytes[pos + 1],
                bytes[pos + 2],
                bytes[pos + 3],
                bytes[pos + 4],
                bytes[pos + 5],
                bytes[pos + 6],
                bytes[pos + 7],
            ]);
            let len = u32::from_le_bytes([
                bytes[pos + 8],
                bytes[pos + 9],
                bytes[pos + 10],
                bytes[pos + 11],
            ]) as usize;
            pos += 12;
            if pos + len > bytes.len() {
                return Err(String::from("Truncated AeroJS snapshot entry"));
            }
            let cb = aero_js::bytecode::codec::decode_code_block(
                &bytes[pos..pos + len],
                &mut rt.vm.heap,
                &mut rt.vm.realm.atoms,
            )?;
            rt.vm.code_cache.insert(key, cb);
            pos += len;
        }
        Ok(rt)
    }
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}
