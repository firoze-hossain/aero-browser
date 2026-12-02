//! # Native Pure-Rust WebAssembly Runtime (`wasmi`)
//!
//! Connects `WebAssembly.validate`, `WebAssembly.compile`, `WebAssembly.instantiate`,
//! `WebAssembly.instantiateStreaming`, `Instance.exports`, and `Memory` in AeroJS
//! to the pure-Rust `wasmi` interpreter.

use std::cell::RefCell;
use std::rc::Rc;

use boa_engine::object::builtins::{JsArrayBuffer, JsUint8Array};
use boa_engine::object::FunctionObjectBuilder;
use boa_engine::{js_string, Context, JsNativeError, JsObject, JsValue, NativeFunction};
use wasmi::core::ValType;
use wasmi::{Engine, Extern, Linker, Module, Store, Val};

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct WasmFuncCap {
    #[unsafe_ignore_trace]
    store: Rc<RefCell<Store<()>>>,
    #[unsafe_ignore_trace]
    func: wasmi::Func,
}

#[derive(Clone, boa_engine::Trace, boa_engine::Finalize)]
struct WasmMemCap {
    #[unsafe_ignore_trace]
    store: Rc<RefCell<Store<()>>>,
    #[unsafe_ignore_trace]
    mem: wasmi::Memory,
}

fn read_js_bytes(val: &JsValue, ctx: &mut Context) -> Vec<u8> {
    let Some(obj) = val.as_object() else {
        return Vec::new();
    };
    // Support ArrayBuffer or TypedArray/DataView
    if let Ok(ab) = JsArrayBuffer::from_object(obj.clone()) {
        if let Some(slice) = ab.data() {
            return slice.to_vec();
        }
    }
    let len = obj
        .get(js_string!("length"), ctx)
        .ok()
        .and_then(|v| v.to_number(ctx).ok())
        .map(|n| n as usize)
        .unwrap_or(0)
        .min(16 * 1024 * 1024);
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let b = obj
            .get(i, ctx)
            .ok()
            .and_then(|v| v.to_number(ctx).ok())
            .map(|n| n as u8)
            .unwrap_or(0);
        out.push(b);
    }
    out
}

fn js_to_wasm_val(val: &JsValue, ty: ValType, ctx: &mut Context) -> Val {
    let n = val.to_number(ctx).unwrap_or(0.0);
    match ty {
        ValType::I32 => Val::I32(n as i32),
        ValType::I64 => Val::I64(n as i64),
        ValType::F32 => Val::F32((n as f32).into()),
        ValType::F64 => Val::F64(n.into()),
        _ => Val::I32(0),
    }
}

fn wasm_to_js_val(val: &Val) -> JsValue {
    match val {
        Val::I32(v) => JsValue::from(*v),
        Val::I64(v) => JsValue::from(*v as f64),
        Val::F32(v) => JsValue::from(f32::from(*v) as f64),
        Val::F64(v) => JsValue::from(f64::from(*v)),
        _ => JsValue::undefined(),
    }
}

pub fn install_wasm_runtime(context: &mut Context) {
    let global = context.global_object();

    let validate_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let bytes = args
            .first()
            .map(|v| read_js_bytes(v, ctx))
            .unwrap_or_default();
        let ok = Module::validate(&Engine::default(), &bytes).is_ok();
        Ok(JsValue::from(ok))
    });
    let _ = global.set(
        js_string!("__aeroWasmValidate"),
        validate_fn.to_js_function(context.realm()),
        false,
        context,
    );

    let instantiate_fn = NativeFunction::from_fn_ptr(|_, args, ctx| {
        let bytes = args
            .first()
            .map(|v| read_js_bytes(v, ctx))
            .unwrap_or_default();
        let engine = Engine::default();
        let module = Module::new(&engine, &bytes).map_err(|e| {
            JsNativeError::typ().with_message(format!("WebAssembly compile error: {}", e))
        })?;
        let mut store = Store::new(&engine, ());
        let linker = Linker::<()>::new(&engine);
        let pre = linker.instantiate(&mut store, &module).map_err(|e| {
            JsNativeError::typ().with_message(format!("WebAssembly instantiate error: {}", e))
        })?;
        let instance = pre.start(&mut store).map_err(|e| {
            JsNativeError::typ().with_message(format!("WebAssembly start error: {}", e))
        })?;

        let export_entries: Vec<(String, Extern)> = instance
            .exports(&store)
            .map(|e| (e.name().to_owned(), e.into_extern()))
            .collect();
        let store_rc = Rc::new(RefCell::new(store));
        let exports_obj = JsObject::with_object_proto(ctx.intrinsics());

        for (name, ext) in export_entries {
            match ext {
                Extern::Func(func) => {
                    let cap = WasmFuncCap {
                        store: store_rc.clone(),
                        func,
                    };
                    let js_fn = FunctionObjectBuilder::new(
                        ctx.realm(),
                        NativeFunction::from_copy_closure_with_captures(
                            |_, fargs, c, fctx| {
                                let mut st = c.store.borrow_mut();
                                let fty = c.func.ty(&*st);
                                let params: Vec<Val> = fty
                                    .params()
                                    .iter()
                                    .enumerate()
                                    .map(|(i, &ty)| {
                                        let v = fargs.get(i).cloned().unwrap_or_default();
                                        js_to_wasm_val(&v, ty, fctx)
                                    })
                                    .collect();
                                let mut results = vec![Val::I32(0); fty.results().len()];
                                c.func.call(&mut *st, &params, &mut results).map_err(|e| {
                                    JsNativeError::typ().with_message(format!("Wasm trap: {}", e))
                                })?;
                                Ok(results
                                    .first()
                                    .map(wasm_to_js_val)
                                    .unwrap_or_else(JsValue::undefined))
                            },
                            cap,
                        ),
                    )
                    .build();
                    let _ = exports_obj.set(js_string!(name.as_str()), js_fn, false, ctx);
                }
                Extern::Memory(mem) => {
                    let mem_obj = JsObject::with_object_proto(ctx.intrinsics());
                    let data_bytes = mem.data(&*store_rc.borrow()).to_vec();
                    if let Ok(u8a) = JsUint8Array::from_iter(data_bytes, ctx) {
                        if let Ok(ab) = u8a.buffer(ctx) {
                            let _ = mem_obj.set(js_string!("buffer"), ab, false, ctx);
                        }
                    }
                    let cap = WasmMemCap {
                        store: store_rc.clone(),
                        mem,
                    };
                    let grow_fn = FunctionObjectBuilder::new(
                        ctx.realm(),
                        NativeFunction::from_copy_closure_with_captures(
                            |this, gargs, c, gctx| {
                                let delta = gargs
                                    .first()
                                    .and_then(|v| v.to_number(gctx).ok())
                                    .unwrap_or(0.0)
                                    as u32;
                                let prev = {
                                    let mut st = c.store.borrow_mut();
                                    c.mem.grow(&mut *st, delta).unwrap_or(u32::MAX)
                                };
                                if prev == u32::MAX {
                                    return Err(JsNativeError::range()
                                        .with_message("Wasm memory.grow failed")
                                        .into());
                                }
                                let data_bytes = c.mem.data(&*c.store.borrow()).to_vec();
                                if let Some(this_obj) = this.as_object() {
                                    if let Ok(u8a) = JsUint8Array::from_iter(data_bytes, gctx) {
                                        if let Ok(ab) = u8a.buffer(gctx) {
                                            let _ =
                                                this_obj.set(js_string!("buffer"), ab, false, gctx);
                                        }
                                    }
                                }
                                Ok(JsValue::from(prev))
                            },
                            cap,
                        ),
                    )
                    .build();
                    let _ = mem_obj.set(js_string!("grow"), grow_fn, false, ctx);
                    let _ = exports_obj.set(js_string!(name.as_str()), mem_obj, false, ctx);
                }
                Extern::Global(g) => {
                    let val = g.get(&*store_rc.borrow());
                    let _ = exports_obj.set(
                        js_string!(name.as_str()),
                        wasm_to_js_val(&val),
                        false,
                        ctx,
                    );
                }
                _ => {}
            }
        }

        let inst_obj = JsObject::with_object_proto(ctx.intrinsics());
        let _ = inst_obj.set(js_string!("exports"), exports_obj, false, ctx);
        Ok(inst_obj.into())
    });
    let _ = global.set(
        js_string!("__aeroWasmInstantiate"),
        instantiate_fn.to_js_function(context.realm()),
        false,
        context,
    );
}
