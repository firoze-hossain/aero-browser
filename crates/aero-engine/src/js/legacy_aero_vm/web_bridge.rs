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
                    let db = desc.borrow();
                    let mut tmut = tm.borrow_mut();
                    if let Some(g) = db.get("get").cloned() {
                        tmut.insert(format!("__get_{prop}"), g);
                    }
                    if let Some(s) = db.get("set").cloned() {
                        tmut.insert(format!("__set_{prop}"), s);
                    }
                    if let Some(v) = db.get("value").cloned() {
                        tmut.remove(&format!("__get_{prop}"));
                        tmut.remove(&format!("__set_{prop}"));
                        tmut.insert(prop, v);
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

    // BigInt
    let bigint_fn = JsVal::NativeFn(|_, _, a| match a.first() {
        Some(JsVal::BigInt(n)) => Ok(JsVal::BigInt(*n)),
        Some(JsVal::Num(n)) => Ok(JsVal::BigInt(*n as i128)),
        Some(JsVal::Bool(b)) => Ok(JsVal::BigInt(i128::from(*b))),
        Some(JsVal::Str(s)) => {
            let v = s
                .trim()
                .parse::<i128>()
                .map_err(|_| format!("SyntaxError: Cannot convert {s} to a BigInt"))?;
            Ok(JsVal::BigInt(v))
        }
        _ => Err("TypeError: Cannot convert value to a BigInt".to_string()),
    });

    // Date
    let mut date_ns = BTreeMap::new();
    date_ns.insert(
        "__call".to_string(),
        JsVal::NativeFn(|vm, _, a| {
            let ms = a.first().map_or(vm.now_ms as f64, JsVal::to_num);
            let mut d = BTreeMap::new();
            d.insert("__ms".to_string(), JsVal::Num(ms));
            d.insert(
                "getTime".to_string(),
                JsVal::NativeFn(|_, tv, _| {
                    let v = match tv {
                        JsVal::Obj(m) => m.borrow().get("__ms").cloned().unwrap_or(JsVal::Num(0.0)),
                        _ => JsVal::Num(f64::NAN),
                    };
                    Ok(v)
                }),
            );
            d.insert(
                "valueOf".to_string(),
                JsVal::NativeFn(|_, tv, _| {
                    let v = match tv {
                        JsVal::Obj(m) => m.borrow().get("__ms").cloned().unwrap_or(JsVal::Num(0.0)),
                        _ => JsVal::Num(f64::NAN),
                    };
                    Ok(v)
                }),
            );
            d.insert(
                "toISOString".to_string(),
                JsVal::NativeFn(|_, tv, _| {
                    let ms = match tv {
                        JsVal::Obj(m) => m.borrow().get("__ms").map_or(0.0, JsVal::to_num),
                        _ => 0.0,
                    };
                    Ok(JsVal::Str(ms_to_iso8601(ms as i64)))
                }),
            );
            Ok(JsVal::Obj(Rc::new(RefCell::new(d))))
        }),
    );
    date_ns.insert(
        "now".to_string(),
        JsVal::NativeFn(|vm, _, _| Ok(JsVal::Num(vm.now_ms as f64))),
    );

    // Intl
    let mut intl_ns = BTreeMap::new();
    intl_ns.insert(
        "NumberFormat".to_string(),
        JsVal::NativeFn(|_, _, _| {
            let mut nf = BTreeMap::new();
            nf.insert(
                "format".to_string(),
                JsVal::NativeFn(|_, _, a| {
                    let n = a.first().map_or(0.0, JsVal::to_num);
                    Ok(JsVal::Str(format_num_grouped(n)))
                }),
            );
            nf.insert(
                "formatToParts".to_string(),
                JsVal::NativeFn(|_, _, a| {
                    let n = a.first().map_or(0.0, JsVal::to_num);
                    Ok(JsVal::Arr(Rc::new(RefCell::new(number_format_parts(n)))))
                }),
            );
            nf.insert(
                "resolvedOptions".to_string(),
                JsVal::NativeFn(|_, _, _| {
                    let mut o = BTreeMap::new();
                    o.insert("locale".to_string(), JsVal::Str("en-US".to_string()));
                    Ok(JsVal::Obj(Rc::new(RefCell::new(o))))
                }),
            );
            Ok(JsVal::Obj(Rc::new(RefCell::new(nf))))
        }),
    );
    intl_ns.insert(
        "DateTimeFormat".to_string(),
        JsVal::NativeFn(|_, _, _| {
            let mut df = BTreeMap::new();
            df.insert(
                "format".to_string(),
                JsVal::NativeFn(|_, _, a| {
                    let ms = match a.first() {
                        Some(JsVal::Obj(m)) => m.borrow().get("__ms").map_or(0.0, JsVal::to_num),
                        Some(v) => v.to_num(),
                        None => 0.0,
                    };
                    Ok(JsVal::Str(ms_to_iso8601(ms as i64)))
                }),
            );
            df.insert(
                "resolvedOptions".to_string(),
                JsVal::NativeFn(|_, _, _| {
                    let mut o = BTreeMap::new();
                    o.insert("locale".to_string(), JsVal::Str("en-US".to_string()));
                    o.insert("timeZone".to_string(), JsVal::Str("UTC".to_string()));
                    Ok(JsVal::Obj(Rc::new(RefCell::new(o))))
                }),
            );
            Ok(JsVal::Obj(Rc::new(RefCell::new(df))))
        }),
    );

    let mut g = vm.global_env.borrow_mut();
    g.vars.insert("BigInt".to_string(), bigint_fn);
    g.vars.insert(
        "Date".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(date_ns))),
    );
    g.vars.insert(
        "Intl".to_string(),
        JsVal::Obj(Rc::new(RefCell::new(intl_ns))),
    );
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

fn format_num_grouped(n: f64) -> String {
    if !n.is_finite() {
        return format!("{n}");
    }
    let neg = n < 0.0;
    let abs_s = if neg {
        format!("{}", -n)
    } else {
        format!("{n}")
    };
    let (int_p, frac_p) = match abs_s.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (abs_s.as_str(), None),
    };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    for (idx, ch) in int_p.chars().enumerate() {
        if idx > 0 && (int_p.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if let Some(f) = frac_p {
        out.push('.');
        out.push_str(f);
    }
    out
}

fn number_format_parts(n: f64) -> Vec<JsVal> {
    let make_part = |ty: &str, val: String| -> JsVal {
        let mut m = BTreeMap::new();
        m.insert("type".to_string(), JsVal::Str(ty.to_string()));
        m.insert("value".to_string(), JsVal::Str(val));
        JsVal::Obj(Rc::new(RefCell::new(m)))
    };
    if !n.is_finite() {
        return vec![make_part("nan", format!("{n}"))];
    }
    let formatted = format_num_grouped(n);
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in formatted.chars() {
        if ch == '-' {
            parts.push(make_part("minusSign", "-".to_string()));
        } else if ch == ',' {
            if !cur.is_empty() {
                parts.push(make_part("integer", core::mem::take(&mut cur)));
            }
            parts.push(make_part("group", ",".to_string()));
        } else if ch == '.' {
            if !cur.is_empty() {
                parts.push(make_part("integer", core::mem::take(&mut cur)));
            }
            parts.push(make_part("decimal", ".".to_string()));
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        let ty = if formatted.contains('.') {
            "fraction"
        } else {
            "integer"
        };
        parts.push(make_part(ty, cur));
    }
    parts
}

fn ms_to_iso8601(ms: i64) -> String {
    let total_secs = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let days = total_secs.div_euclid(86_400);
    let rem_secs = total_secs.rem_euclid(86_400);
    let hour = rem_secs / 3600;
    let min = (rem_secs % 3600) / 60;
    let sec = rem_secs % 60;
    // Civil from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}
