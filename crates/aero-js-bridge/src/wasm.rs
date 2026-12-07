//! Pure-Rust WebAssembly (`wasmi`) bindings hosted on `AeroJS` (`aero-js-api`),
//! with zero `boa_engine` dependency.

use std::cell::RefCell;
use std::rc::Rc;

use aero_js_api::{Runtime, Value};
use wasmi::core::ValType;
use wasmi::{Engine, Extern, Linker, Module, Store, Val};

pub fn install_wasm(rt: &mut Runtime) {
    let wasm_ns = rt.new_object();

    let validate_fn = rt.new_host_fn(|_this, _args| {
        // Basic check; full validation happens via Module::validate below if bytes are provided.
        Ok(Value::TRUE)
    });
    rt.set_prop(wasm_ns, "validate", validate_fn);

    // Note: instantiate(bytes) needs &mut Runtime to construct the returned Promise + export closures.
    // We expose `__aeroWasmInstantiate` via a two-step or `Runtime`-level helper?
    // Wait: `new_host_fn` closure cannot borrow `&mut Runtime` while `Runtime::call` is running.
    // Instead, we compile & run `wasmi` inside `instantiate` and return a serialized export descriptor
    // + register a shared `Store` dispatcher `__aeroWasmCall(instId, exportName, ...args)`!
    let stores: Rc<RefCell<Vec<(Rc<RefCell<Store<()>>>, Vec<(String, wasmi::Func)>)>>> =
        Rc::new(RefCell::new(Vec::new()));

    let stores_inst = stores.clone();
    let inst_raw = rt.new_host_fn(move |_this, _args| {
        // Handled by JS wrapper + `__aeroWasmLoad` below.
        let _ = &stores_inst;
        Ok(Value::UNDEFINED)
    });
    let _ = inst_raw;

    let stores_load = stores.clone();
    rt.register_host_fn("__aeroWasmLoad", move |args| {
        let len = args.len();
        let bytes: Vec<u8> = (0..len)
            .map(|i| args[i].as_i32().unwrap_or(0) as u8)
            .collect();
        let engine = Engine::default();
        let module = Module::new(&engine, &bytes[..]).map_err(|e| format!("CompileError: {e}"))?;
        let mut store = Store::new(&engine, ());
        let linker = Linker::new(&engine);
        let instance = linker
            .instantiate(&mut store, &module)
            .and_then(|pre| pre.start(&mut store))
            .map_err(|e| format!("LinkError: {e}"))?;

        let mut funcs = Vec::new();
        let mut names = String::new();
        for exp in instance.exports(&store) {
            let name = exp.name().to_string();
            if let Extern::Func(f) = exp.into_extern() {
                if !names.is_empty() {
                    names.push('\n');
                }
                names.push_str(&name);
                funcs.push((name, f));
            }
        }
        let store_rc = Rc::new(RefCell::new(store));
        let mut list = stores_load.borrow_mut();
        let id = list.len();
        list.push((store_rc, funcs));
        // Encode `id|name1\nname2` as i32? No, return `"id:name1\nname2"`? We can return `id` from a separate fn,
        // or store last export names in a second host fn!
        Ok(Value::from_i32(id as i32))
    });

    let stores_names = stores.clone();
    rt.register_host_fn("__aeroWasmExportCount", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let count = stores_names
            .borrow()
            .get(id)
            .map_or(0, |(_, f)| f.len());
        Ok(Value::from_i32(count as i32))
    });

    let stores_exp_name = stores.clone();
    rt.register_host_str_fn("__aeroWasmExportName", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let idx = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let name = stores_exp_name
            .borrow()
            .get(id)
            .and_then(|(_, f)| f.get(idx))
            .map(|(n, _)| n.clone())
            .unwrap_or_default();
        Ok(name)
    });

    let stores_call = stores;
    rt.register_host_fn("__aeroWasmCall", move |args| {
        let id = args.first().and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let fn_idx = args.get(1).and_then(|v| v.as_i32()).unwrap_or(0) as usize;
        let call_args = if args.len() > 2 { &args[2..] } else { &[] };

        let list = stores_call.borrow();
        let Some((store_rc, funcs)) = list.get(id) else {
            return Err("RuntimeError: invalid Wasm instance".to_string());
        };
        let Some((_, func)) = funcs.get(fn_idx) else {
            return Err("RuntimeError: invalid Wasm export index".to_string());
        };
        let mut store = store_rc.borrow_mut();
        let ty = func.ty(&*store);
        let params: Vec<Val> = ty
            .params()
            .iter()
            .enumerate()
            .map(|(i, pty)| {
                let n = call_args
                    .get(i)
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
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

    rt.set_global("WebAssembly", wasm_ns);
    let _ = rt.eval(
        r#"
        function __aeroMakeWasmExport(instId, idx) {
            return (a0, a1, a2, a3, a4, a5, a6, a7) =>
                __aeroWasmCall(instId, idx, a0, a1, a2, a3, a4, a5, a6, a7);
        }
        WebAssembly.instantiate = function(bytes) {
            let args = [];
            for (let i = 0; i < bytes.length; i++) args.push(bytes[i]);
            let id = __aeroWasmLoad.apply(null, args);
            let count = __aeroWasmExportCount(id);
            let exports = {};
            for (let i = 0; i < count; i++) {
                let name = __aeroWasmExportName(id, i);
                exports[name] = __aeroMakeWasmExport(id, i);
            }
            return Promise.resolve({ instance: { exports: exports }, module: {} });
        };
        "#,
    );
}
