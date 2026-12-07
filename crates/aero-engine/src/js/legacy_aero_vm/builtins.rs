//! ES2022+ Built-in Objects & Microtask Runtime for `AeroJsVm` (`no_std + alloc`).

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::collections::BTreeMap;
use alloc_crate::rc::Rc;
use alloc_crate::string::{String, ToString};
use alloc_crate::vec;
use alloc_crate::vec::Vec;
use core::cell::RefCell;

use super::regex_engine::AeroRegExp;
use super::{
    AeroJsVm, JsVal, PromiseInner, PromiseReaction, PromiseState, ProxyInner, RegExpObj,
    TypedArrayInner, TypedArrayKind,
};

#[derive(Clone)]
pub enum Microtask {
    Settle {
        value: JsVal,
        rejected: bool,
        reaction: PromiseReaction,
    },
}

pub fn make_promise() -> Rc<RefCell<PromiseInner>> {
    Rc::new(RefCell::new(PromiseInner {
        state: PromiseState::Pending,
        reactions: Vec::new(),
    }))
}

pub fn fulfill_promise(vm: &mut AeroJsVm, p: &Rc<RefCell<PromiseInner>>, val: JsVal) {
    if let JsVal::Promise(inner_p) = &val {
        if Rc::ptr_eq(p, inner_p) {
            reject_promise(
                vm,
                p,
                JsVal::Str("TypeError: Chaining cycle detected".to_string()),
            );
            return;
        }
        let inner_state = inner_p.borrow().state.clone();
        match inner_state {
            PromiseState::Fulfilled(v) => fulfill_promise(vm, p, v),
            PromiseState::Rejected(e) => reject_promise(vm, p, e),
            PromiseState::Pending => {
                inner_p.borrow_mut().reactions.push(PromiseReaction {
                    on_fulfilled: None,
                    on_rejected: None,
                    child: p.clone(),
                });
            }
        }
        return;
    }
    let reactions = {
        let mut pb = p.borrow_mut();
        if !matches!(pb.state, PromiseState::Pending) {
            return;
        }
        pb.state = PromiseState::Fulfilled(val.clone());
        core::mem::take(&mut pb.reactions)
    };
    for r in reactions {
        vm.microtasks.push_back(Microtask::Settle {
            value: val.clone(),
            rejected: false,
            reaction: r,
        });
    }
}

pub fn reject_promise(vm: &mut AeroJsVm, p: &Rc<RefCell<PromiseInner>>, reason: JsVal) {
    let reactions = {
        let mut pb = p.borrow_mut();
        if !matches!(pb.state, PromiseState::Pending) {
            return;
        }
        pb.state = PromiseState::Rejected(reason.clone());
        core::mem::take(&mut pb.reactions)
    };
    for r in reactions {
        vm.microtasks.push_back(Microtask::Settle {
            value: reason.clone(),
            rejected: true,
            reaction: r,
        });
    }
}

pub fn promise_then(
    vm: &mut AeroJsVm,
    p: &Rc<RefCell<PromiseInner>>,
    on_fulfilled: Option<JsVal>,
    on_rejected: Option<JsVal>,
) -> Rc<RefCell<PromiseInner>> {
    let child = make_promise();
    let reaction = PromiseReaction {
        on_fulfilled,
        on_rejected,
        child: child.clone(),
    };
    let state = p.borrow().state.clone();
    match state {
        PromiseState::Pending => {
            p.borrow_mut().reactions.push(reaction);
        }
        PromiseState::Fulfilled(v) => {
            vm.microtasks.push_back(Microtask::Settle {
                value: v,
                rejected: false,
                reaction,
            });
        }
        PromiseState::Rejected(e) => {
            vm.microtasks.push_back(Microtask::Settle {
                value: e,
                rejected: true,
                reaction,
            });
        }
    }
    child
}

pub fn drain_microtasks(vm: &mut AeroJsVm, depth: usize) {
    let mut steps = 0usize;
    while let Some(task) = vm.microtasks.pop_front() {
        steps += 1;
        if steps > 10_000 {
            break;
        }
        match task {
            Microtask::Settle {
                value,
                rejected,
                reaction,
            } => {
                let handler = if rejected {
                    reaction.on_rejected
                } else {
                    reaction.on_fulfilled
                };
                match handler {
                    Some(cb)
                        if matches!(cb, JsVal::Fn(_) | JsVal::NativeFn(_) | JsVal::Proxy(_)) =>
                    {
                        match vm.call_val(cb, &JsVal::Undefined, &[value], depth + 1) {
                            Ok(res) => fulfill_promise(vm, &reaction.child, res),
                            Err(err) => reject_promise(vm, &reaction.child, JsVal::Str(err)),
                        }
                    }
                    _ => {
                        if rejected {
                            reject_promise(vm, &reaction.child, value);
                        } else {
                            fulfill_promise(vm, &reaction.child, value);
                        }
                    }
                }
            }
        }
    }
}

pub fn install_es2022_builtins(vm: &mut AeroJsVm) {
    // Promise constructor & static methods
    let promise_ctor = JsVal::NativeFn(|vm, _, a| {
        let executor = a.first().cloned().unwrap_or(JsVal::Undefined);
        let p = make_promise();
        // Provide resolve/reject closures via small native helpers? Since NativeFn is fn ptr,
        // we execute executor with two bound-like JS closures or wrapper object:
        let mut box_map = BTreeMap::new();
        box_map.insert("__p".to_string(), JsVal::Promise(p.clone()));
        let box_obj = JsVal::Obj(Rc::new(RefCell::new(box_map)));
        let res_fn = vm
            .eval_val("(function(b){ return function(v){ return b.__p.__resolve(v); }; })")
            .unwrap_or(JsVal::Undefined);
        let rej_fn = vm
            .eval_val("(function(b){ return function(e){ return b.__p.__reject(e); }; })")
            .unwrap_or(JsVal::Undefined);
        let resolve = vm.call_val(
            res_fn,
            &JsVal::Undefined,
            core::slice::from_ref(&box_obj),
            0,
        )?;
        let reject = vm.call_val(rej_fn, &JsVal::Undefined, &[box_obj], 0)?;
        if let Err(err) = vm.call_val(executor, &JsVal::Undefined, &[resolve, reject], 0) {
            reject_promise(vm, &p, JsVal::Str(err));
        }
        Ok(JsVal::Promise(p))
    });

    // Note: attach static methods on Promise via an Obj wrapper? Wait: JsVal::NativeFn cannot have properties,
    // so for constructors that also need static methods (Promise.resolve, Symbol.for), we use an Obj with __call!
    let mut promise_ns = BTreeMap::new();
    promise_ns.insert("__call".to_string(), promise_ctor);
    promise_ns.insert(
        "resolve".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let v = a.first().cloned().unwrap_or(JsVal::Undefined);
            if let JsVal::Promise(p) = v {
                return Ok(JsVal::Promise(p));
            }
            let p = make_promise();
            fulfill_promise(vm, &p, v);
            Ok(JsVal::Promise(p))
        }),
    );
    promise_ns.insert(
        "reject".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let r = a.first().cloned().unwrap_or(JsVal::Undefined);
            let p = make_promise();
            reject_promise(vm, &p, r);
            Ok(JsVal::Promise(p))
        }),
    );
    promise_ns.insert(
        "all".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let items = match a.first() {
                Some(JsVal::Arr(arr)) => arr.borrow().clone(),
                _ => Vec::new(),
            };
            drain_microtasks(vm, 0);
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                match it {
                    JsVal::Promise(p) => match &p.borrow().state {
                        PromiseState::Fulfilled(v) => out.push(v.clone()),
                        PromiseState::Rejected(e) => {
                            let rp = make_promise();
                            reject_promise(vm, &rp, e.clone());
                            return Ok(JsVal::Promise(rp));
                        }
                        PromiseState::Pending => out.push(JsVal::Undefined),
                    },
                    other => out.push(other),
                }
            }
            let rp = make_promise();
            fulfill_promise(vm, &rp, JsVal::Arr(Rc::new(RefCell::new(out))));
            Ok(JsVal::Promise(rp))
        }),
    );
    promise_ns.insert(
        "race".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let items = match a.first() {
                Some(JsVal::Arr(arr)) => arr.borrow().clone(),
                _ => Vec::new(),
            };
            drain_microtasks(vm, 0);
            let rp = make_promise();
            for it in items {
                match it {
                    JsVal::Promise(p) => match &p.borrow().state {
                        PromiseState::Fulfilled(v) => {
                            fulfill_promise(vm, &rp, v.clone());
                            return Ok(JsVal::Promise(rp));
                        }
                        PromiseState::Rejected(e) => {
                            reject_promise(vm, &rp, e.clone());
                            return Ok(JsVal::Promise(rp));
                        }
                        PromiseState::Pending => {}
                    },
                    other => {
                        fulfill_promise(vm, &rp, other);
                        return Ok(JsVal::Promise(rp));
                    }
                }
            }
            Ok(JsVal::Promise(rp))
        }),
    );
    promise_ns.insert(
        "allSettled".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let items = match a.first() {
                Some(JsVal::Arr(arr)) => arr.borrow().clone(),
                _ => Vec::new(),
            };
            drain_microtasks(vm, 0);
            let mut out = Vec::with_capacity(items.len());
            for it in items {
                let mut entry = BTreeMap::new();
                match it {
                    JsVal::Promise(p) => match &p.borrow().state {
                        PromiseState::Fulfilled(v) => {
                            entry.insert("status".to_string(), JsVal::Str("fulfilled".to_string()));
                            entry.insert("value".to_string(), v.clone());
                        }
                        PromiseState::Rejected(e) => {
                            entry.insert("status".to_string(), JsVal::Str("rejected".to_string()));
                            entry.insert("reason".to_string(), e.clone());
                        }
                        PromiseState::Pending => {
                            entry.insert("status".to_string(), JsVal::Str("pending".to_string()));
                        }
                    },
                    other => {
                        entry.insert("status".to_string(), JsVal::Str("fulfilled".to_string()));
                        entry.insert("value".to_string(), other);
                    }
                }
                out.push(JsVal::Obj(Rc::new(RefCell::new(entry))));
            }
            let rp = make_promise();
            fulfill_promise(vm, &rp, JsVal::Arr(Rc::new(RefCell::new(out))));
            Ok(JsVal::Promise(rp))
        }),
    );

    // Symbol
    let sym_iter_id = vm.alloc_symbol_id();
    let mut symbol_ns = BTreeMap::new();
    symbol_ns.insert(
        "__call".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let desc = a
                .first()
                .filter(|v| !matches!(v, JsVal::Undefined))
                .map(JsVal::to_js_string);
            let id = vm.alloc_symbol_id();
            Ok(JsVal::Symbol(id, desc))
        }),
    );
    symbol_ns.insert(
        "iterator".to_string(),
        JsVal::Symbol(sym_iter_id, Some("Symbol.iterator".to_string())),
    );
    symbol_ns.insert(
        "for".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let key = a.first().map_or_else(String::new, JsVal::to_js_string);
            if let Some(&id) = vm.symbol_registry.get(&key) {
                return Ok(JsVal::Symbol(id, Some(key)));
            }
            let id = vm.alloc_symbol_id();
            vm.symbol_registry.insert(key.clone(), id);
            Ok(JsVal::Symbol(id, Some(key)))
        }),
    );
    symbol_ns.insert(
        "keyFor".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            if let Some(JsVal::Symbol(id, _)) = a.first() {
                for (k, v) in &vm.symbol_registry {
                    if v == id {
                        return Ok(JsVal::Str(k.clone()));
                    }
                }
            }
            Ok(JsVal::Undefined)
        }),
    );

    // Reflect
    let mut reflect_ns = BTreeMap::new();
    reflect_ns.insert(
        "get".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let target = a.first().cloned().unwrap_or(JsVal::Undefined);
            let key = a.get(1).map_or_else(String::new, JsVal::to_prop_key);
            vm.get_prop_trapped(&target, &key, 0)
        }),
    );
    reflect_ns.insert(
        "set".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let target = a.first().cloned().unwrap_or(JsVal::Undefined);
            let key = a.get(1).map_or_else(String::new, JsVal::to_prop_key);
            let val = a.get(2).cloned().unwrap_or(JsVal::Undefined);
            vm.set_prop_trapped(&target, &key, val, 0)?;
            Ok(JsVal::Bool(true))
        }),
    );
    reflect_ns.insert(
        "has".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let target = a.first().cloned().unwrap_or(JsVal::Undefined);
            let key = a.get(1).map_or_else(String::new, JsVal::to_prop_key);
            let has = match target {
                JsVal::Obj(m) => m.borrow().contains_key(&key),
                JsVal::Arr(arr) => key.parse::<usize>().is_ok_and(|i| i < arr.borrow().len()),
                _ => false,
            };
            Ok(JsVal::Bool(has))
        }),
    );
    reflect_ns.insert(
        "deleteProperty".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let target = a.first().cloned().unwrap_or(JsVal::Undefined);
            let key = a.get(1).map_or_else(String::new, JsVal::to_prop_key);
            let ok = match target {
                JsVal::Obj(m) => m.borrow_mut().remove(&key).is_some(),
                _ => false,
            };
            Ok(JsVal::Bool(ok))
        }),
    );
    reflect_ns.insert(
        "ownKeys".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let keys = match a.first() {
                Some(JsVal::Obj(m)) => m
                    .borrow()
                    .keys()
                    .filter(|k| !k.starts_with("__priv_") && !k.starts_with("__sym_"))
                    .cloned()
                    .map(JsVal::Str)
                    .collect(),
                _ => Vec::new(),
            };
            Ok(JsVal::Arr(Rc::new(RefCell::new(keys))))
        }),
    );
    reflect_ns.insert(
        "apply".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let f = a.first().cloned().unwrap_or(JsVal::Undefined);
            let this_arg = a.get(1).cloned().unwrap_or(JsVal::Undefined);
            let args = match a.get(2) {
                Some(JsVal::Arr(arr)) => arr.borrow().clone(),
                _ => Vec::new(),
            };
            vm.call_val(f, &this_arg, &args, 0)
        }),
    );

    let mut g = vm.global_env.borrow_mut();
    g.vars.insert(
        "Promise".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(promise_ns))),
    );
    g.vars.insert(
        "Symbol".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(symbol_ns))),
    );
    g.vars.insert(
        "Reflect".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(reflect_ns))),
    );

    g.vars.insert(
        "Proxy".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let target = a.first().cloned().unwrap_or(JsVal::Undefined);
            let handler = a.get(1).cloned().unwrap_or(JsVal::Undefined);
            if target.obj_ptr_id().is_none() || handler.obj_ptr_id().is_none() {
                return Err(
                    "TypeError: Cannot create proxy with a non-object as target or handler"
                        .to_string(),
                );
            }
            Ok(JsVal::Proxy(Rc::new(ProxyInner { target, handler })))
        }),
    );
    g.vars.insert(
        "RegExp".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let pat = a.first().map_or_else(String::new, JsVal::to_js_string);
            let flags = a.get(1).map_or_else(String::new, JsVal::to_js_string);
            let re = AeroRegExp::compile(&pat, &flags)?;
            Ok(JsVal::RegExp(Rc::new(RefCell::new(RegExpObj {
                re,
                last_index: 0,
            }))))
        }),
    );
    g.vars.insert(
        "Map".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let mut entries = Vec::new();
            if let Some(JsVal::Arr(init)) = a.first() {
                for item in init.borrow().iter() {
                    if let JsVal::Arr(pair) = item {
                        let pb = pair.borrow();
                        let k = pb.first().cloned().unwrap_or(JsVal::Undefined);
                        let v = pb.get(1).cloned().unwrap_or(JsVal::Undefined);
                        entries.push((k, v));
                    }
                }
            }
            Ok(JsVal::Map(Rc::new(RefCell::new(entries))))
        }),
    );
    g.vars.insert(
        "Set".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let mut items = Vec::new();
            if let Some(JsVal::Arr(init)) = a.first() {
                for item in init.borrow().iter() {
                    if !items.iter().any(|x: &JsVal| x.same_value_zero(item)) {
                        items.push(item.clone());
                    }
                }
            }
            Ok(JsVal::Set(Rc::new(RefCell::new(items))))
        }),
    );
    g.vars.insert(
        "WeakMap".to_string(),
        JsVal::NativeFn(|_, _, _| Ok(JsVal::WeakMap(Rc::new(RefCell::new(Vec::new()))))),
    );
    g.vars.insert(
        "WeakSet".to_string(),
        JsVal::NativeFn(|_, _, _| Ok(JsVal::WeakSet(Rc::new(RefCell::new(Vec::new()))))),
    );
    g.vars.insert(
        "ArrayBuffer".to_string(),
        JsVal::NativeFn(|_, _, a| {
            let len =
                (a.first().map_or(0.0, JsVal::to_num).max(0.0) as usize).min(16 * 1024 * 1024);
            Ok(JsVal::ArrayBuffer(Rc::new(RefCell::new(vec![0u8; len]))))
        }),
    );
    g.vars.insert(
        "Uint8Array".to_string(),
        JsVal::NativeFn(|_, _, a| make_typed_array(TypedArrayKind::Uint8, a)),
    );
    g.vars.insert(
        "Int32Array".to_string(),
        JsVal::NativeFn(|_, _, a| make_typed_array(TypedArrayKind::Int32, a)),
    );
    g.vars.insert(
        "Float64Array".to_string(),
        JsVal::NativeFn(|_, _, a| make_typed_array(TypedArrayKind::Float64, a)),
    );
}

fn make_typed_array(kind: TypedArrayKind, args: &[JsVal]) -> Result<JsVal, String> {
    let elem_size = match kind {
        TypedArrayKind::Uint8 => 1,
        TypedArrayKind::Int32 => 4,
        TypedArrayKind::Float64 => 8,
    };
    match args.first() {
        Some(JsVal::ArrayBuffer(buf)) => {
            let blen = buf.borrow().len();
            Ok(JsVal::TypedArray(Rc::new(TypedArrayInner {
                kind,
                buffer: buf.clone(),
                byte_offset: 0,
                length: blen / elem_size,
            })))
        }
        Some(JsVal::Arr(arr)) => {
            let items = arr.borrow();
            let buf = Rc::new(RefCell::new(vec![0u8; items.len() * elem_size]));
            let ta = Rc::new(TypedArrayInner {
                kind,
                buffer: buf,
                byte_offset: 0,
                length: items.len(),
            });
            for (i, v) in items.iter().enumerate() {
                ta.set(i, v);
            }
            Ok(JsVal::TypedArray(ta))
        }
        other => {
            let len = (other.map_or(0.0, JsVal::to_num).max(0.0) as usize).min(4 * 1024 * 1024);
            let buf = Rc::new(RefCell::new(vec![0u8; len * elem_size]));
            Ok(JsVal::TypedArray(Rc::new(TypedArrayInner {
                kind,
                buffer: buf,
                byte_offset: 0,
                length: len,
            })))
        }
    }
}

pub fn call_es2022_method(
    vm: &mut AeroJsVm,
    receiver: &JsVal,
    method: &str,
    args: &[JsVal],
    depth: usize,
) -> Option<Result<JsVal, String>> {
    match receiver {
        JsVal::Promise(p) => match method {
            "__resolve" => {
                let v = args.first().cloned().unwrap_or(JsVal::Undefined);
                fulfill_promise(vm, p, v);
                Some(Ok(JsVal::Undefined))
            }
            "__reject" => {
                let r = args.first().cloned().unwrap_or(JsVal::Undefined);
                reject_promise(vm, p, r);
                Some(Ok(JsVal::Undefined))
            }
            "then" => {
                let on_f = args.first().cloned();
                let on_r = args.get(1).cloned();
                Some(Ok(JsVal::Promise(promise_then(vm, p, on_f, on_r))))
            }
            "catch" => {
                let on_r = args.first().cloned();
                Some(Ok(JsVal::Promise(promise_then(vm, p, None, on_r))))
            }
            "finally" => {
                let cb = args.first().cloned().unwrap_or(JsVal::Undefined);
                if let Some(JsVal::Fn(_) | JsVal::NativeFn(_)) = Some(&cb) {
                    let _ = vm.call_val(cb, &JsVal::Undefined, &[], depth + 1);
                }
                Some(Ok(JsVal::Promise(p.clone())))
            }
            _ => None,
        },
        JsVal::Map(m) => match method {
            "set" => {
                let k = args.first().cloned().unwrap_or(JsVal::Undefined);
                let v = args.get(1).cloned().unwrap_or(JsVal::Undefined);
                let mut mb = m.borrow_mut();
                if let Some(pair) = mb.iter_mut().find(|(ek, _)| ek.same_value_zero(&k)) {
                    pair.1 = v;
                } else {
                    mb.push((k, v));
                }
                Some(Ok(JsVal::Map(m.clone())))
            }
            "get" => {
                let k = args.first().cloned().unwrap_or(JsVal::Undefined);
                let v = m
                    .borrow()
                    .iter()
                    .find(|(ek, _)| ek.same_value_zero(&k))
                    .map_or(JsVal::Undefined, |(_, ev)| ev.clone());
                Some(Ok(v))
            }
            "has" => {
                let k = args.first().cloned().unwrap_or(JsVal::Undefined);
                Some(Ok(JsVal::Bool(
                    m.borrow().iter().any(|(ek, _)| ek.same_value_zero(&k)),
                )))
            }
            "delete" => {
                let k = args.first().cloned().unwrap_or(JsVal::Undefined);
                let mut mb = m.borrow_mut();
                if let Some(pos) = mb.iter().position(|(ek, _)| ek.same_value_zero(&k)) {
                    mb.remove(pos);
                    Some(Ok(JsVal::Bool(true)))
                } else {
                    Some(Ok(JsVal::Bool(false)))
                }
            }
            "clear" => {
                m.borrow_mut().clear();
                Some(Ok(JsVal::Undefined))
            }
            "keys" => {
                let ks = m.borrow().iter().map(|(k, _)| k.clone()).collect();
                Some(Ok(JsVal::Arr(Rc::new(RefCell::new(ks)))))
            }
            "values" => {
                let vs = m.borrow().iter().map(|(_, v)| v.clone()).collect();
                Some(Ok(JsVal::Arr(Rc::new(RefCell::new(vs)))))
            }
            "entries" => {
                let es = m
                    .borrow()
                    .iter()
                    .map(|(k, v)| JsVal::Arr(Rc::new(RefCell::new(vec![k.clone(), v.clone()]))))
                    .collect();
                Some(Ok(JsVal::Arr(Rc::new(RefCell::new(es)))))
            }
            _ => None,
        },
        JsVal::Set(s) => match method {
            "add" => {
                let v = args.first().cloned().unwrap_or(JsVal::Undefined);
                let mut sb = s.borrow_mut();
                if !sb.iter().any(|x| x.same_value_zero(&v)) {
                    sb.push(v);
                }
                Some(Ok(JsVal::Set(s.clone())))
            }
            "has" => {
                let v = args.first().cloned().unwrap_or(JsVal::Undefined);
                Some(Ok(JsVal::Bool(
                    s.borrow().iter().any(|x| x.same_value_zero(&v)),
                )))
            }
            "delete" => {
                let v = args.first().cloned().unwrap_or(JsVal::Undefined);
                let mut sb = s.borrow_mut();
                if let Some(pos) = sb.iter().position(|x| x.same_value_zero(&v)) {
                    sb.remove(pos);
                    Some(Ok(JsVal::Bool(true)))
                } else {
                    Some(Ok(JsVal::Bool(false)))
                }
            }
            "clear" => {
                s.borrow_mut().clear();
                Some(Ok(JsVal::Undefined))
            }
            "values" | "keys" => Some(Ok(JsVal::Arr(Rc::new(RefCell::new(s.borrow().clone()))))),
            _ => None,
        },
        JsVal::WeakMap(wm) => match method {
            "set" => {
                let Some(id) = args.first().and_then(JsVal::obj_ptr_id) else {
                    return Some(Err(
                        "TypeError: Invalid value used as weak map key".to_string()
                    ));
                };
                let v = args.get(1).cloned().unwrap_or(JsVal::Undefined);
                let mut wb = wm.borrow_mut();
                if let Some(pair) = wb.iter_mut().find(|(ek, _)| *ek == id) {
                    pair.1 = v;
                } else {
                    wb.push((id, v));
                }
                Some(Ok(JsVal::WeakMap(wm.clone())))
            }
            "get" => {
                let Some(id) = args.first().and_then(JsVal::obj_ptr_id) else {
                    return Some(Ok(JsVal::Undefined));
                };
                let v = wm
                    .borrow()
                    .iter()
                    .find(|(ek, _)| *ek == id)
                    .map_or(JsVal::Undefined, |(_, ev)| ev.clone());
                Some(Ok(v))
            }
            "has" => {
                let has = args
                    .first()
                    .and_then(JsVal::obj_ptr_id)
                    .is_some_and(|id| wm.borrow().iter().any(|(ek, _)| *ek == id));
                Some(Ok(JsVal::Bool(has)))
            }
            "delete" => {
                let Some(id) = args.first().and_then(JsVal::obj_ptr_id) else {
                    return Some(Ok(JsVal::Bool(false)));
                };
                let mut wb = wm.borrow_mut();
                if let Some(pos) = wb.iter().position(|(ek, _)| *ek == id) {
                    wb.remove(pos);
                    Some(Ok(JsVal::Bool(true)))
                } else {
                    Some(Ok(JsVal::Bool(false)))
                }
            }
            _ => None,
        },
        JsVal::WeakSet(ws) => match method {
            "add" => {
                let Some(id) = args.first().and_then(JsVal::obj_ptr_id) else {
                    return Some(Err("TypeError: Invalid value used in weak set".to_string()));
                };
                let mut wb = ws.borrow_mut();
                if !wb.contains(&id) {
                    wb.push(id);
                }
                Some(Ok(JsVal::WeakSet(ws.clone())))
            }
            "has" => {
                let has = args
                    .first()
                    .and_then(JsVal::obj_ptr_id)
                    .is_some_and(|id| ws.borrow().contains(&id));
                Some(Ok(JsVal::Bool(has)))
            }
            "delete" => {
                let Some(id) = args.first().and_then(JsVal::obj_ptr_id) else {
                    return Some(Ok(JsVal::Bool(false)));
                };
                let mut wb = ws.borrow_mut();
                if let Some(pos) = wb.iter().position(|ek| *ek == id) {
                    wb.remove(pos);
                    Some(Ok(JsVal::Bool(true)))
                } else {
                    Some(Ok(JsVal::Bool(false)))
                }
            }
            _ => None,
        },
        JsVal::RegExp(r) => match method {
            "test" => {
                let input = args.first().map_or_else(String::new, JsVal::to_js_string);
                let mut rb = r.borrow_mut();
                let start = if rb.re.global { rb.last_index } else { 0 };
                if let Some(m) = rb.re.exec_at(&input, start) {
                    if rb.re.global {
                        rb.last_index = if m.end > m.start { m.end } else { m.end + 1 };
                    }
                    Some(Ok(JsVal::Bool(true)))
                } else {
                    if rb.re.global {
                        rb.last_index = 0;
                    }
                    Some(Ok(JsVal::Bool(false)))
                }
            }
            "exec" => {
                let input = args.first().map_or_else(String::new, JsVal::to_js_string);
                let mut rb = r.borrow_mut();
                let start = if rb.re.global { rb.last_index } else { 0 };
                if let Some(m) = rb.re.exec_at(&input, start) {
                    if rb.re.global {
                        rb.last_index = if m.end > m.start { m.end } else { m.end + 1 };
                    }
                    let chars: Vec<char> = input.chars().collect();
                    let full: String = chars[m.start..m.end].iter().collect();
                    let mut out = vec![JsVal::Str(full)];
                    for cap in m.captures {
                        out.push(cap.map_or(JsVal::Undefined, JsVal::Str));
                    }
                    Some(Ok(JsVal::Arr(Rc::new(RefCell::new(out)))))
                } else {
                    if rb.re.global {
                        rb.last_index = 0;
                    }
                    Some(Ok(JsVal::Null))
                }
            }
            _ => None,
        },
        JsVal::TypedArray(ta) => match method {
            "fill" => {
                let v = args.first().cloned().unwrap_or(JsVal::Num(0.0));
                for i in 0..ta.length {
                    ta.set(i, &v);
                }
                Some(Ok(JsVal::TypedArray(ta.clone())))
            }
            "slice" => {
                let mut out = Vec::with_capacity(ta.length);
                for i in 0..ta.length {
                    out.push(ta.get(i));
                }
                Some(Ok(JsVal::Arr(Rc::new(RefCell::new(out)))))
            }
            _ => None,
        },
        JsVal::Str(s) => match method {
            "match" => {
                let Some(JsVal::RegExp(r)) = args.first() else {
                    return None;
                };
                let rb = r.borrow();
                let chars: Vec<char> = s.chars().collect();
                if rb.re.global {
                    let ms = rb.re.find_all(s);
                    if ms.is_empty() {
                        Some(Ok(JsVal::Null))
                    } else {
                        let arr: Vec<JsVal> = ms
                            .into_iter()
                            .map(|m| JsVal::Str(chars[m.start..m.end].iter().collect()))
                            .collect();
                        Some(Ok(JsVal::Arr(Rc::new(RefCell::new(arr)))))
                    }
                } else if let Some(m) = rb.re.exec_at(s, 0) {
                    let full: String = chars[m.start..m.end].iter().collect();
                    let mut out = vec![JsVal::Str(full)];
                    for cap in m.captures {
                        out.push(cap.map_or(JsVal::Undefined, JsVal::Str));
                    }
                    Some(Ok(JsVal::Arr(Rc::new(RefCell::new(out)))))
                } else {
                    Some(Ok(JsVal::Null))
                }
            }
            "search" => {
                let Some(JsVal::RegExp(r)) = args.first() else {
                    return None;
                };
                let idx = r.borrow().re.exec_at(s, 0).map_or(-1.0, |m| m.start as f64);
                Some(Ok(JsVal::Num(idx)))
            }
            "replace" => {
                let repl = args.get(1).map_or_else(String::new, JsVal::to_js_string);
                match args.first() {
                    Some(JsVal::RegExp(r)) => {
                        let rb = r.borrow();
                        let chars: Vec<char> = s.chars().collect();
                        let ms = if rb.re.global {
                            rb.re.find_all(s)
                        } else {
                            rb.re.exec_at(s, 0).into_iter().collect()
                        };
                        let mut out = String::new();
                        let mut last = 0usize;
                        for m in ms {
                            out.extend(chars[last..m.start].iter());
                            out.push_str(&repl);
                            last = m.end;
                        }
                        out.extend(chars[last..].iter());
                        Some(Ok(JsVal::Str(out)))
                    }
                    Some(pat) => {
                        let p = pat.to_js_string();
                        Some(Ok(JsVal::Str(s.replacen(&p, &repl, 1))))
                    }
                    None => Some(Ok(JsVal::Str(s.clone()))),
                }
            }
            _ => None,
        },
        _ => None,
    }
}
