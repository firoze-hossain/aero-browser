//! WebIDL / DOM / Timer / URL / Standard-Object Bridge for `AeroJsVm` (`no_std + alloc`).

#[cfg(not(feature = "std"))]
use alloc as alloc_crate;
#[cfg(feature = "std")]
use std as alloc_crate;

use alloc_crate::collections::BTreeMap;
use alloc_crate::format;
use alloc_crate::rc::Rc;
use alloc_crate::string::{String, ToString};
use alloc_crate::vec;
use alloc_crate::vec::Vec;
use core::cell::RefCell;

use super::{AeroJsVm, JsVal};

#[derive(Clone)]
pub struct TimerEntry {
    pub id: u64,
    pub delay_ms: u64,
    pub elapsed_ms: u64,
    pub callback: JsVal,
    pub cancelled: bool,
}

pub fn install_web_bridge(vm: &mut AeroJsVm) {
    // Error constructors
    for (ename, ctor_name) in [
        ("Error", "Error"),
        ("TypeError", "TypeError"),
        ("RangeError", "RangeError"),
        ("SyntaxError", "SyntaxError"),
    ] {
        let mut ns = BTreeMap::new();
        ns.insert("name".to_string(), JsVal::Str(ename.to_string()));
        ns.insert(
            "__call".to_string(),
            match ctor_name {
                "TypeError" => JsVal::NativeFn(|_, _, a| make_error_obj("TypeError", a)),
                "RangeError" => JsVal::NativeFn(|_, _, a| make_error_obj("RangeError", a)),
                "SyntaxError" => JsVal::NativeFn(|_, _, a| make_error_obj("SyntaxError", a)),
                _ => JsVal::NativeFn(|_, _, a| make_error_obj("Error", a)),
            },
        );
        vm.global_env
            .borrow_mut()
            .vars
            .insert(ename.to_string(), JsVal::Obj(Rc::new(RefCell::new(ns))));
    }

    // Object.* extensions
    if let Some(JsVal::Obj(obj_ns)) = vm.global_env.borrow().vars.get("Object").cloned() {
        let mut ob = obj_ns.borrow_mut();
        ob.insert(
            "assign".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let target = a.first().cloned().unwrap_or(JsVal::Undefined);
                if let JsVal::Obj(ref tm) = target {
                    for src in a.iter().skip(1) {
                        if let JsVal::Obj(sm) = src {
                            let mut tmut = tm.borrow_mut();
                            for (k, v) in sm.borrow().iter() {
                                if !k.starts_with("__") {
                                    tmut.insert(k.clone(), v.clone());
                                }
                            }
                        }
                    }
                }
                Ok(target)
            }),
        );
        ob.insert(
            "entries".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let entries = match a.first() {
                    Some(JsVal::Obj(m)) => m
                        .borrow()
                        .iter()
                        .filter(|(k, _)| !k.starts_with("__"))
                        .map(|(k, v)| {
                            JsVal::Arr(Rc::new(RefCell::new(vec![
                                JsVal::Str(k.clone()),
                                v.clone(),
                            ])))
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                Ok(JsVal::Arr(Rc::new(RefCell::new(entries))))
            }),
        );
        ob.insert(
            "fromEntries".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let mut out = BTreeMap::new();
                if let Some(JsVal::Arr(arr)) = a.first() {
                    for item in arr.borrow().iter() {
                        if let JsVal::Arr(pair) = item {
                            let pb = pair.borrow();
                            if let Some(k) = pb.first() {
                                let v = pb.get(1).cloned().unwrap_or(JsVal::Undefined);
                                out.insert(k.to_prop_key(), v);
                            }
                        }
                    }
                }
                Ok(JsVal::Obj(Rc::new(RefCell::new(out))))
            }),
        );
        ob.insert(
            "create".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let mut out = BTreeMap::new();
                if let Some(JsVal::Obj(proto)) = a.first() {
                    for (k, v) in proto.borrow().iter() {
                        out.insert(k.clone(), v.clone());
                    }
                }
                Ok(JsVal::Obj(Rc::new(RefCell::new(out))))
            }),
        );
        ob.insert(
            "defineProperty".to_string(),
            JsVal::NativeFn(|_, _, a| {
                let target = a.first().cloned().unwrap_or(JsVal::Undefined);
                let prop = a.get(1).map_or_else(String::new, JsVal::to_prop_key);
                if let (JsVal::Obj(ref tm), Some(JsVal::Obj(desc))) = (&target, a.get(2)) {
                    if let Some(v) = desc.borrow().get("value").cloned() {
                        tm.borrow_mut().insert(prop, v);
                    }
                }
                Ok(target)
            }),
        );
    }

    // Array static methods
    let mut arr_ns = BTreeMap::new();
    arr_ns.insert(
        "isArray".to_string(),
        JsVal::NativeFn(|_, _, a| Ok(JsVal::Bool(matches!(a.first(), Some(JsVal::Arr(_)))))),
    );
    arr_ns.insert(
        "from".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let items = a.first().map_or_else(Vec::new, |v| vm.iter_values_vec(v));
            Ok(JsVal::Arr(Rc::new(RefCell::new(items))))
        }),
    );

    // Number & global helpers
    let mut num_ns = BTreeMap::new();
    num_ns.insert(
        "isNaN".to_string(),
        JsVal::NativeFn(|_, _, a| {
            Ok(JsVal::Bool(
                matches!(a.first(), Some(JsVal::Num(n)) if n.is_nan()),
            ))
        }),
    );
    num_ns.insert(
        "isFinite".to_string(),
        JsVal::NativeFn(|_, _, a| {
            Ok(JsVal::Bool(
                matches!(a.first(), Some(JsVal::Num(n)) if n.is_finite()),
            ))
        }),
    );

    let parse_int_fn = JsVal::NativeFn(|_, _, a| {
        let s = a.first().map_or_else(String::new, JsVal::to_js_string);
        let t = s.trim();
        let radix = a.get(1).map_or(10, |v| v.to_num() as u32);
        let r = if (2..=36).contains(&radix) { radix } else { 10 };
        let parsed = i64::from_str_radix(t, r).map_or(f64::NAN, |n| n as f64);
        Ok(JsVal::Num(parsed))
    });
    let parse_float_fn = JsVal::NativeFn(|_, _, a| {
        let s = a.first().map_or_else(String::new, JsVal::to_js_string);
        let parsed = s.trim().parse::<f64>().unwrap_or(f64::NAN);
        Ok(JsVal::Num(parsed))
    });

    // Timers & performance
    let set_timeout_fn = JsVal::NativeFn(|vm, _, a| {
        let cb = a.first().cloned().unwrap_or(JsVal::Undefined);
        let delay = a.get(1).map_or(0, |v| v.to_num().max(0.0) as u64);
        let id = vm.alloc_timer_id();
        vm.timers.push(TimerEntry {
            id,
            delay_ms: delay,
            elapsed_ms: 0,
            callback: cb,
            cancelled: false,
        });
        Ok(JsVal::Num(id as f64))
    });
    let clear_timeout_fn = JsVal::NativeFn(|vm, _, a| {
        let id = a.first().map_or(0, |v| v.to_num() as u64);
        for t in &mut vm.timers {
            if t.id == id {
                t.cancelled = true;
            }
        }
        Ok(JsVal::Undefined)
    });
    let queue_microtask_fn = JsVal::NativeFn(|vm, _, a| {
        let cb = a.first().cloned().unwrap_or(JsVal::Undefined);
        let p = super::builtins::make_promise();
        let _ = super::builtins::promise_then(vm, &p, Some(cb), None);
        super::builtins::fulfill_promise(vm, &p, JsVal::Undefined);
        Ok(JsVal::Undefined)
    });

    let mut perf_ns = BTreeMap::new();
    perf_ns.insert(
        "now".to_string(),
        JsVal::NativeFn(|vm, _, _| Ok(JsVal::Num(vm.now_ms as f64))),
    );

    // URL constructor
    let url_ctor = JsVal::NativeFn(|_, _, a| {
        let raw = a.first().map_or_else(String::new, JsVal::to_js_string);
        let (before_hash, hash) = match raw.split_once('#') {
            Some((b, h)) => (b, format!("#{h}")),
            None => (raw.as_str(), String::new()),
        };
        let (before_q, search) = match before_hash.split_once('?') {
            Some((b, q)) => (b, format!("?{q}")),
            None => (before_hash, String::new()),
        };
        let (protocol, rest) = match before_q.split_once("://") {
            Some((p, r)) => (format!("{p}:"), r),
            None => (String::new(), before_q),
        };
        let (host, pathname) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/"),
        };
        let mut u = BTreeMap::new();
        u.insert("protocol".to_string(), JsVal::Str(protocol));
        u.insert("host".to_string(), JsVal::Str(host.to_string()));
        u.insert("pathname".to_string(), JsVal::Str(pathname.to_string()));
        u.insert("search".to_string(), JsVal::Str(search));
        u.insert("hash".to_string(), JsVal::Str(hash));
        u.insert("href".to_string(), JsVal::Str(raw));
        Ok(JsVal::Obj(Rc::new(RefCell::new(u))))
    });

    // localStorage
    let mut ls = BTreeMap::new();
    let ls_store = JsVal::Obj(Rc::new(RefCell::new(BTreeMap::new())));
    ls.insert("__store".to_string(), ls_store);
    ls.insert(
        "setItem".to_string(),
        JsVal::NativeFn(|_, this_v, a| {
            if let JsVal::Obj(m) = this_v {
                if let Some(JsVal::Obj(st)) = m.borrow().get("__store").cloned() {
                    let k = a.first().map_or_else(String::new, JsVal::to_js_string);
                    let v = a.get(1).map_or_else(String::new, JsVal::to_js_string);
                    st.borrow_mut().insert(k, JsVal::Str(v));
                }
            }
            Ok(JsVal::Undefined)
        }),
    );
    ls.insert(
        "getItem".to_string(),
        JsVal::NativeFn(|_, this_v, a| {
            if let JsVal::Obj(m) = this_v {
                if let Some(JsVal::Obj(st)) = m.borrow().get("__store").cloned() {
                    let k = a.first().map_or_else(String::new, JsVal::to_js_string);
                    return Ok(st.borrow().get(&k).cloned().unwrap_or(JsVal::Null));
                }
            }
            Ok(JsVal::Null)
        }),
    );

    let mut g = vm.global_env.borrow_mut();
    g.vars.insert(
        "Array".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(arr_ns))),
    );
    g.vars.insert(
        "Number".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(num_ns))),
    );
    g.vars.insert("parseInt".to_string(), parse_int_fn);
    g.vars.insert("parseFloat".to_string(), parse_float_fn);
    g.vars.insert("setTimeout".to_string(), set_timeout_fn);
    g.vars.insert("clearTimeout".to_string(), clear_timeout_fn);
    g.vars
        .insert("queueMicrotask".to_string(), queue_microtask_fn);
    g.vars.insert(
        "performance".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(perf_ns))),
    );
    g.vars.insert("URL".to_string(), url_ctor);
    g.vars.insert(
        "localStorage".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(ls))),
    );
}

fn make_error_obj(name: &str, args: &[JsVal]) -> Result<JsVal, String> {
    let msg = args.first().map_or_else(String::new, JsVal::to_js_string);
    let mut m = BTreeMap::new();
    m.insert("name".to_string(), JsVal::Str(name.to_string()));
    m.insert("message".to_string(), JsVal::Str(msg));
    Ok(JsVal::Obj(Rc::new(RefCell::new(m))))
}

pub fn tick_timers(vm: &mut AeroJsVm, delta_ms: u64) {
    vm.now_ms = vm.now_ms.saturating_add(delta_ms);
    let mut ready = Vec::new();
    for t in &mut vm.timers {
        if !t.cancelled {
            t.elapsed_ms = t.elapsed_ms.saturating_add(delta_ms);
            if t.elapsed_ms >= t.delay_ms {
                t.cancelled = true;
                ready.push(t.callback.clone());
            }
        }
    }
    vm.timers.retain(|t| !t.cancelled);
    for cb in ready {
        let _ = vm.call_val(cb, &JsVal::Undefined, &[], 0);
    }
    vm.drain_microtasks();
}
