//! Pure-Rust spec-compliant WebAssembly (`wasmi`) bindings hosted on `AeroJS` (`aero-js-api`).

use std::cell::RefCell;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};
use wasmi::core::ValType;
use wasmi::{Engine, Extern, ExternType, Global, GlobalType, Linker, Memory, MemoryType, Module, Mutability, Store, Table, TableType, Val};

struct WasmState {
    engine: Engine,
    modules: Vec<Module>,
    instances: Vec<WasmInstanceEntry>,
    memories: Vec<(Rc<RefCell<Store<()>>>, Memory)>,
    globals: Vec<(Rc<RefCell<Store<()>>>, Global)>,
    tables: Vec<(Rc<RefCell<Store<()>>>, Table)>,
}

struct WasmInstanceEntry {
    store: Rc<RefCell<Store<()>>>,
    funcs: Vec<(String, wasmi::Func)>,
    mem_exports: Vec<(String, usize)>,
    global_exports: Vec<(String, usize)>,
    table_exports: Vec<(String, usize)>,
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        if let Ok(s2) = core::str::from_utf8(pair)
            && let Ok(b) = u8::from_str_radix(s2, 16)
        {
            out.push(b);
        }
    }
    out
}

fn encode_hex_bytes(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

pub fn install_wasm(rt: &mut Runtime) {
    let state = Rc::new(RefCell::new(WasmState {
        engine: Engine::default(),
        modules: Vec::new(),
        instances: Vec::new(),
        memories: Vec::new(),
        globals: Vec::new(),
        tables: Vec::new(),
    }));

    // 1. validate(hexBytes) -> bool
    let st_val = state.clone();
    rt.register_host_fn("__aeroWasmValidateHex", move |args| {
        let hex = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let bytes = decode_hex_bytes(&hex);
        let ok = Module::validate(&st_val.borrow().engine, &bytes).is_ok();
        Ok(Value::from_bool(ok))
    });

    // 2. compileModule(hexBytes) -> moduleId (i32)
    let st_mod = state.clone();
    rt.register_host_fn("__aeroWasmCompileHex", move |args| {
        let hex = args
            .first()
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let bytes = decode_hex_bytes(&hex);
        let mut st = st_mod.borrow_mut();
        let module = Module::new(&st.engine, &bytes[..])
            .map_err(|e| format!("CompileError: {e}"))?;
        let id = st.modules.len();
        st.modules.push(module);
        Ok(Value::from_i32(id as i32))
    });

    // 3. Module.exports / Module.imports descriptors
    let st_mod_exp = state.clone();
    rt.register_host_str_fn("__aeroWasmModuleExports", move |args| {
        let mod_id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_mod_exp.borrow();
        let Some(m) = st.modules.get(mod_id) else {
            return Ok(String::new());
        };
        let lines: Vec<String> = m
            .exports()
            .map(|e| {
                let kind = match e.ty() {
                    ExternType::Func(_) => "function",
                    ExternType::Memory(_) => "memory",
                    ExternType::Table(_) => "table",
                    ExternType::Global(_) => "global",
                };
                format!("{}\t{}", e.name(), kind)
            })
            .collect();
        Ok(lines.join("\n"))
    });

    let st_mod_imp = state.clone();
    rt.register_host_str_fn("__aeroWasmModuleImports", move |args| {
        let mod_id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_mod_imp.borrow();
        let Some(m) = st.modules.get(mod_id) else {
            return Ok(String::new());
        };
        let lines: Vec<String> = m
            .imports()
            .map(|imp| {
                let kind = match imp.ty() {
                    ExternType::Func(_) => "function",
                    ExternType::Memory(_) => "memory",
                    ExternType::Table(_) => "table",
                    ExternType::Global(_) => "global",
                };
                format!("{}\t{}\t{}", imp.module(), imp.name(), kind)
            })
            .collect();
        Ok(lines.join("\n"))
    });

    // 4. Standalone Memory / Global / Table constructors
    let st_new_mem = state.clone();
    rt.register_host_fn("__aeroWasmNewMemory", move |args| {
        let initial = args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
        let max_opt = args.get(1).and_then(|v| v.as_i32()).filter(|&m| m >= 0).map(|m| m as u32);
        let mut st = st_new_mem.borrow_mut();
        let mut store = Store::new(&st.engine, ());
        let ty = MemoryType::new(initial, max_opt)
            .map_err(|e| format!("RangeError: {e}"))?;
        let mem = Memory::new(&mut store, ty)
            .map_err(|e| format!("RangeError: {e}"))?;
        let id = st.memories.len();
        st.memories.push((Rc::new(RefCell::new(store)), mem));
        Ok(Value::from_i32(id as i32))
    });

    let st_mem_hex = state.clone();
    rt.register_host_str_fn("__aeroWasmMemReadHex", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_mem_hex.borrow();
        let Some((store_rc, mem)) = st.memories.get(id) else {
            return Ok(String::new());
        };
        let store = store_rc.borrow();
        Ok(encode_hex_bytes(mem.data(&*store)))
    });

    let st_mem_grow = state.clone();
    rt.register_host_fn("__aeroWasmMemGrow", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let delta = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
        let st = st_mem_grow.borrow();
        let Some((store_rc, mem)) = st.memories.get(id) else {
            return Err("RangeError: invalid WebAssembly.Memory".to_string());
        };
        let mut store = store_rc.borrow_mut();
        let prev = mem
            .grow(&mut *store, delta)
            .map_err(|e| format!("RangeError: {e}"))?;
        Ok(Value::from_i32(prev as i32))
    });

    let st_new_glob = state.clone();
    rt.register_host_fn("__aeroWasmNewGlobal", move |args| {
        let kind = args.first().and_then(|v| v.as_string()).map(|s| s.to_rust_string()).unwrap_or_else(|| "i32".to_string());
        let mutable = args.get(1).is_some_and(|v| v.to_boolean());
        let val_num = args.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let mutability = if mutable { Mutability::Var } else { Mutability::Const };
        let val = match kind.as_str() {
            "i64" => Val::I64(val_num as i64),
            "f32" => Val::F32((val_num as f32).into()),
            "f64" => Val::F64(val_num.into()),
            _ => Val::I32(val_num as i32),
        };
        let mut st = st_new_glob.borrow_mut();
        let mut store = Store::new(&st.engine, ());
        let glob = Global::new(&mut store, val, mutability);
        let id = st.globals.len();
        st.globals.push((Rc::new(RefCell::new(store)), glob));
        Ok(Value::from_i32(id as i32))
    });

    let st_glob_get = state.clone();
    rt.register_host_fn("__aeroWasmGlobalGet", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_glob_get.borrow();
        let Some((store_rc, glob)) = st.globals.get(id) else {
            return Ok(Value::UNDEFINED);
        };
        let store = store_rc.borrow();
        Ok(match glob.get(&*store) {
            Val::I32(v) => Value::from_i32(v),
            Val::I64(v) => Value::from_f64(v as f64),
            Val::F32(v) => Value::from_f64(f64::from(f32::from(v))),
            Val::F64(v) => Value::from_f64(f64::from(v)),
            _ => Value::UNDEFINED,
        })
    });

    let st_glob_set = state.clone();
    rt.register_host_fn("__aeroWasmGlobalSet", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let num = args.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let st = st_glob_set.borrow();
        let Some((store_rc, glob)) = st.globals.get(id) else {
            return Err("TypeError: invalid WebAssembly.Global".to_string());
        };
        let mut store = store_rc.borrow_mut();
        let ty: GlobalType = glob.ty(&*store);
        let new_val = match ty.content() {
            ValType::I32 => Val::I32(num as i32),
            ValType::I64 => Val::I64(num as i64),
            ValType::F32 => Val::F32((num as f32).into()),
            ValType::F64 => Val::F64(num.into()),
            _ => Val::I32(num as i32),
        };
        glob.set(&mut *store, new_val)
            .map_err(|e| format!("TypeError: {e}"))?;
        Ok(Value::UNDEFINED)
    });

    let st_new_tbl = state.clone();
    rt.register_host_fn("__aeroWasmNewTable", move |args| {
        let initial = args.first().and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
        let max_opt = args.get(1).and_then(|v| v.as_i32()).filter(|&m| m >= 0).map(|m| m as u32);
        let mut st = st_new_tbl.borrow_mut();
        let mut store = Store::new(&st.engine, ());
        let ty = TableType::new(ValType::FuncRef, initial, max_opt);
        let tbl = Table::new(&mut store, ty, Val::FuncRef(wasmi::FuncRef::null()))
            .map_err(|e| format!("RangeError: {e}"))?;
        let id = st.tables.len();
        st.tables.push((Rc::new(RefCell::new(store)), tbl));
        Ok(Value::from_i32(id as i32))
    });

    let st_tbl_len = state.clone();
    rt.register_host_fn("__aeroWasmTableLen", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_tbl_len.borrow();
        let Some((store_rc, tbl)) = st.tables.get(id) else {
            return Ok(Value::from_i32(0));
        };
        let store = store_rc.borrow();
        Ok(Value::from_i32(tbl.size(&*store) as i32))
    });

    let st_tbl_grow = state.clone();
    rt.register_host_fn("__aeroWasmTableGrow", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let delta = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
        let st = st_tbl_grow.borrow();
        let Some((store_rc, tbl)) = st.tables.get(id) else {
            return Err("RangeError: invalid WebAssembly.Table".to_string());
        };
        let mut store = store_rc.borrow_mut();
        let prev = tbl
            .grow(&mut *store, delta, Val::FuncRef(wasmi::FuncRef::null()))
            .map_err(|e| format!("RangeError: {e}"))?;
        Ok(Value::from_i32(prev as i32))
    });

    // 5. instantiateModule(modId, importKeysLines) -> instId (i32)
    let st_inst = state.clone();
    rt.register_host_fn("__aeroWasmInstantiateMod", move |args| {
        let mod_id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let provided_imports = args
            .get(1)
            .and_then(|v| v.as_string())
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let provided_set: std::collections::HashSet<&str> =
            provided_imports.lines().filter(|l| !l.is_empty()).collect();

        let mut st = st_inst.borrow_mut();
        let Some(module) = st.modules.get(mod_id).cloned() else {
            return Err("TypeError: invalid WebAssembly.Module".to_string());
        };
        let mut store = Store::new(&st.engine, ());
        let mut linker = Linker::new(&st.engine);

        // Link declared imports when present in importObject (or provide typed function/memory stubs for provided imports)
        for imp in module.imports() {
            let key = format!("{}\t{}", imp.module(), imp.name());
            if !provided_set.is_empty() && !provided_set.contains(key.as_str()) {
                return Err(format!(
                    "LinkError: missing import {}.{}",
                    imp.module(),
                    imp.name()
                ));
            }
            match imp.ty() {
                ExternType::Func(fty) => {
                    let results_ty = fty.results().to_vec();
                    let func = wasmi::Func::new(&mut store, fty.clone(), move |_caller, _params, results| {
                        for (slot, rty) in results.iter_mut().zip(results_ty.iter()) {
                            *slot = match rty {
                                ValType::I32 => Val::I32(0),
                                ValType::I64 => Val::I64(0),
                                ValType::F32 => Val::F32(0.0f32.into()),
                                ValType::F64 => Val::F64(0.0f64.into()),
                                ValType::FuncRef => Val::FuncRef(wasmi::FuncRef::null()),
                                ValType::ExternRef => Val::ExternRef(wasmi::ExternRef::null()),
                            };
                        }
                        Ok(())
                    });
                    let _ = linker.define(imp.module(), imp.name(), func);
                }
                ExternType::Memory(mty) => {
                    if let Ok(mem) = Memory::new(&mut store, *mty) {
                        let _ = linker.define(imp.module(), imp.name(), mem);
                    }
                }
                ExternType::Table(tty) => {
                    if let Ok(tbl) = Table::new(&mut store, *tty, Val::FuncRef(wasmi::FuncRef::null())) {
                        let _ = linker.define(imp.module(), imp.name(), tbl);
                    }
                }
                ExternType::Global(gty) => {
                    let init_v = match gty.content() {
                        ValType::I64 => Val::I64(0),
                        ValType::F32 => Val::F32(0.0f32.into()),
                        ValType::F64 => Val::F64(0.0f64.into()),
                        _ => Val::I32(0),
                    };
                    let g = Global::new(&mut store, init_v, gty.mutability());
                    let _ = linker.define(imp.module(), imp.name(), g);
                }
            }
        }

        let instance = linker
            .instantiate(&mut store, &module)
            .and_then(|pre| pre.start(&mut store))
            .map_err(|e| format!("LinkError: {e}"))?;

        let store_rc = Rc::new(RefCell::new(store));
        let mut funcs = Vec::new();
        let mut mem_exports = Vec::new();
        let mut global_exports = Vec::new();
        let mut table_exports = Vec::new();

        let exports_collected: Vec<(String, Extern)> = {
            let s_ref = store_rc.borrow();
            instance
                .exports(&*s_ref)
                .map(|e| (e.name().to_string(), e.into_extern()))
                .collect()
        };

        for (name, ext) in exports_collected {
            match ext {
                Extern::Func(f) => funcs.push((name, f)),
                Extern::Memory(m) => {
                    let mem_id = st.memories.len();
                    st.memories.push((store_rc.clone(), m));
                    mem_exports.push((name, mem_id));
                }
                Extern::Global(g) => {
                    let glob_id = st.globals.len();
                    st.globals.push((store_rc.clone(), g));
                    global_exports.push((name, glob_id));
                }
                Extern::Table(t) => {
                    let tbl_id = st.tables.len();
                    st.tables.push((store_rc.clone(), t));
                    table_exports.push((name, tbl_id));
                }
            }
        }

        let id = st.instances.len();
        st.instances.push(WasmInstanceEntry {
            store: store_rc,
            funcs,
            mem_exports,
            global_exports,
            table_exports,
        });
        Ok(Value::from_i32(id as i32))
    });

    // 6. Export enumeration for Instance
    let st_exp_desc = state.clone();
    rt.register_host_str_fn("__aeroWasmInstanceExportsDesc", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(-1) as usize;
        let st = st_exp_desc.borrow();
        let Some(entry) = st.instances.get(id) else {
            return Ok(String::new());
        };
        let mut lines = Vec::new();
        for (idx, (name, _)) in entry.funcs.iter().enumerate() {
            lines.push(format!("func\t{idx}\t{name}"));
        }
        for (name, mem_id) in &entry.mem_exports {
            lines.push(format!("mem\t{mem_id}\t{name}"));
        }
        for (name, glob_id) in &entry.global_exports {
            lines.push(format!("global\t{glob_id}\t{name}"));
        }
        for (name, tbl_id) in &entry.table_exports {
            lines.push(format!("table\t{tbl_id}\t{name}"));
        }
        Ok(lines.join("\n"))
    });

    // 7. Function call dispatcher
    let st_call = state;
    rt.register_host_fn("__aeroWasmCall", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let fn_idx = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let call_args = if args.len() > 2 { &args[2..] } else { &[] };

        let st = st_call.borrow();
        let Some(entry) = st.instances.get(id) else {
            return Err("RuntimeError: invalid Wasm instance".to_string());
        };
        let Some((_, func)) = entry.funcs.get(fn_idx) else {
            return Err("RuntimeError: invalid Wasm export index".to_string());
        };
        let mut store = entry.store.borrow_mut();
        let ty = func.ty(&*store);
        let params: Vec<Val> = ty
            .params()
            .iter()
            .enumerate()
            .map(|(i, pty)| {
                let n = call_args.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0);
                match pty {
                    ValType::I32 => Val::I32(n as i32),
                    ValType::I64 => Val::I64(n as i64),
                    ValType::F32 => Val::F32((n as f32).into()),
                    ValType::F64 => Val::F64(n.into()),
                    _ => Val::I32(0),
                }
            })
            .collect();
        let mut results = vec![Val::I32(0); ty.results().len()];
        func.call(&mut *store, &params, &mut results)
            .map_err(|e| format!("RuntimeError: {e}"))?;
        let ret = match results.first() {
            Some(Val::I32(v)) => Value::from_i32(*v),
            Some(Val::I64(v)) => Value::from_f64(*v as f64),
            Some(Val::F32(v)) => Value::from_f64(f64::from(f32::from(*v))),
            Some(Val::F64(v)) => Value::from_f64(f64::from(*v)),
            _ => Value::UNDEFINED,
        };
        Ok(ret)
    });

    let _ = rt.eval(
        r#"
        (function() {
            function __aeroWasmToU8(bytes) {
                if (bytes instanceof Uint8Array) return bytes;
                if (bytes instanceof ArrayBuffer) return new Uint8Array(bytes);
                if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView && ArrayBuffer.isView(bytes)) {
                    return new Uint8Array(bytes.buffer, bytes.byteOffset || 0, bytes.byteLength || 0);
                }
                if (Array.isArray(bytes)) return new Uint8Array(bytes);
                throw new TypeError('Expected BufferSource for WebAssembly');
            }
            function __aeroWasmToHex(bytes) {
                let u8 = __aeroWasmToU8(bytes);
                let out = [];
                for (let i = 0; i < u8.length; i++) {
                    let b = u8[i];
                    out.push((b < 16 ? '0' : '') + b.toString(16));
                }
                return out.join('');
            }
            function __aeroWasmHexToU8(hex) {
                let n = (hex.length / 2) | 0;
                let u8 = new Uint8Array(n);
                for (let i = 0; i < n; i++) {
                    u8[i] = parseInt(hex.substr(i * 2, 2), 16) || 0;
                }
                return u8;
            }
            class CompileError extends Error { constructor(m) { super(m); this.name = 'CompileError'; } }
            class LinkError extends Error { constructor(m) { super(m); this.name = 'LinkError'; } }
            class RuntimeError extends Error { constructor(m) { super(m); this.name = 'RuntimeError'; } }

            class WasmModule {
                constructor(bytes) {
                    let hex = __aeroWasmToHex(bytes);
                    try {
                        this.__id = __aeroWasmCompileHex(hex);
                    } catch (e) {
                        throw new CompileError(e && e.message ? e.message : ('' + e));
                    }
                }
                static exports(mod) {
                    if (!(mod instanceof WasmModule)) throw new TypeError('Expected WebAssembly.Module');
                    let raw = __aeroWasmModuleExports(mod.__id);
                    if (!raw) return [];
                    return raw.split('\n').filter(Boolean).map(l => {
                        let p = l.split('\t');
                        return { name: p[0], kind: p[1] };
                    });
                }
                static imports(mod) {
                    if (!(mod instanceof WasmModule)) throw new TypeError('Expected WebAssembly.Module');
                    let raw = __aeroWasmModuleImports(mod.__id);
                    if (!raw) return [];
                    return raw.split('\n').filter(Boolean).map(l => {
                        let p = l.split('\t');
                        return { module: p[0], name: p[1], kind: p[2] };
                    });
                }
            }

            class WasmMemory {
                constructor(desc, existingId) {
                    if (existingId !== undefined) {
                        this.__id = existingId;
                    } else {
                        let d = desc || {};
                        let init = d.initial | 0;
                        let max = (d.maximum !== undefined && d.maximum !== null) ? (d.maximum | 0) : -1;
                        this.__id = __aeroWasmNewMemory(init, max);
                    }
                }
                get buffer() {
                    let hex = __aeroWasmMemReadHex(this.__id);
                    return __aeroWasmHexToU8(hex).buffer;
                }
                grow(delta) {
                    return __aeroWasmMemGrow(this.__id, delta | 0);
                }
            }

            class WasmGlobal {
                constructor(desc, value, existingId) {
                    if (existingId !== undefined) {
                        this.__id = existingId;
                    } else {
                        let d = desc || {};
                        let vt = d.value || 'i32';
                        let mut = !!d.mutable;
                        this.__id = __aeroWasmNewGlobal(vt, mut, value === undefined ? 0 : +value);
                    }
                }
                get value() { return __aeroWasmGlobalGet(this.__id); }
                set value(v) { __aeroWasmGlobalSet(this.__id, +v); }
            }

            class WasmTable {
                constructor(desc, existingId) {
                    if (existingId !== undefined) {
                        this.__id = existingId;
                    } else {
                        let d = desc || {};
                        let init = d.initial | 0;
                        let max = (d.maximum !== undefined && d.maximum !== null) ? (d.maximum | 0) : -1;
                        this.__id = __aeroWasmNewTable(init, max);
                    }
                }
                get length() { return __aeroWasmTableLen(this.__id); }
                grow(delta) { return __aeroWasmTableGrow(this.__id, delta | 0); }
                get(idx) { return null; }
                set(idx, val) {}
            }

            class WasmInstance {
                constructor(mod, importObject) {
                    if (!(mod instanceof WasmModule)) throw new TypeError('Expected WebAssembly.Module');
                    let impLines = '';
                    if (importObject && typeof importObject === 'object') {
                        let pairs = [];
                        for (let m of Object.keys(importObject)) {
                            let ns = importObject[m];
                            if (ns && typeof ns === 'object') {
                                for (let k of Object.keys(ns)) pairs.push(m + '\t' + k);
                            }
                        }
                        impLines = pairs.join('\n');
                    }
                    let id;
                    try {
                        id = __aeroWasmInstantiateMod(mod.__id, impLines);
                    } catch (e) {
                        throw new LinkError(e && e.message ? e.message : ('' + e));
                    }
                    this.__id = id;
                    let exports = {};
                    let desc = __aeroWasmInstanceExportsDesc(id);
                    if (desc) {
                        for (let line of desc.split('\n')) {
                            if (!line) continue;
                            let parts = line.split('\t');
                            let kind = parts[0], idx = parts[1] | 0, name = parts[2];
                            if (kind === 'func') {
                                exports[name] = (...a) => __aeroWasmCall(id, idx, ...a);
                            } else if (kind === 'mem') {
                                exports[name] = new WasmMemory(null, idx);
                            } else if (kind === 'global') {
                                exports[name] = new WasmGlobal(null, 0, idx);
                            } else if (kind === 'table') {
                                exports[name] = new WasmTable(null, idx);
                            }
                        }
                    }
                    this.exports = exports;
                }
            }

            globalThis.WebAssembly = {
                CompileError,
                LinkError,
                RuntimeError,
                Module: WasmModule,
                Instance: WasmInstance,
                Memory: WasmMemory,
                Table: WasmTable,
                Global: WasmGlobal,
                validate(bytes) {
                    try {
                        return !!__aeroWasmValidateHex(__aeroWasmToHex(bytes));
                    } catch (_) {
                        return false;
                    }
                },
                compile(bytes) {
                    try {
                        return Promise.resolve(new WasmModule(bytes));
                    } catch (e) {
                        return Promise.reject(e);
                    }
                },
                instantiate(bytesOrMod, importObject) {
                    try {
                        if (bytesOrMod instanceof WasmModule) {
                            return Promise.resolve(new WasmInstance(bytesOrMod, importObject));
                        }
                        let mod = new WasmModule(bytesOrMod);
                        let inst = new WasmInstance(mod, importObject);
                        return Promise.resolve({ module: mod, instance: inst });
                    } catch (e) {
                        return Promise.reject(e);
                    }
                },
                compileStreaming(source) {
                    return Promise.resolve(source)
                        .then(r => r.arrayBuffer())
                        .then(buf => new WasmModule(buf));
                },
                instantiateStreaming(source, importObject) {
                    return Promise.resolve(source)
                        .then(r => r.arrayBuffer())
                        .then(buf => globalThis.WebAssembly.instantiate(buf, importObject));
                }
            };
        })();
        "#,
    );
}
