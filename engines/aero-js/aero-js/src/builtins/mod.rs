//! Core ECMAScript Builtins (M0-M2).
//! Per §1.6: Unimplemented builtins are NOT faked — they throw `TypeError: not implemented`.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::heap::{GcHeap, GcKind};
use crate::interp::Vm;
use crate::object::{JsObject, ObjectKind};
use crate::realm::Realm;
use crate::string::JsString;
use crate::value::Value;

pub fn install_builtins(realm: &mut Realm, heap: &mut GcHeap) {
    // console.log / warn / error
    let console = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let log_fn = realm.register_native(heap, console_log).as_value();
    realm.set_prop_on(console, "log", log_fn);
    realm.set_prop_on(console, "warn", log_fn);
    realm.set_prop_on(console, "error", log_fn);
    realm.set_prop_on(console, "info", log_fn);
    realm.set_global("console", console.as_value());

    // Global primitives
    realm.set_global("undefined", Value::UNDEFINED);
    realm.set_global("NaN", Value::from_f64(f64::NAN));
    realm.set_global("Infinity", Value::from_f64(f64::INFINITY));

    let is_nan_fn = realm.register_native(heap, global_is_nan).as_value();
    let is_fin_fn = realm.register_native(heap, global_is_finite).as_value();
    let parse_int_fn = realm.register_native(heap, global_parse_int).as_value();
    let parse_float_fn = realm.register_native(heap, global_parse_float).as_value();
    realm.set_global("isNaN", is_nan_fn);
    realm.set_global("isFinite", is_fin_fn);
    realm.set_global("parseInt", parse_int_fn);
    realm.set_global("parseFloat", parse_float_fn);

    // Math
    let math = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    realm.set_prop_on(math, "PI", Value::from_f64(core::f64::consts::PI));
    realm.set_prop_on(math, "E", Value::from_f64(core::f64::consts::E));
    let m_abs = realm.register_native(heap, math_abs).as_value();
    let m_floor = realm.register_native(heap, math_floor).as_value();
    let m_ceil = realm.register_native(heap, math_ceil).as_value();
    let m_round = realm.register_native(heap, math_round).as_value();
    let m_sqrt = realm.register_native(heap, math_sqrt).as_value();
    let m_pow = realm.register_native(heap, math_pow).as_value();
    let m_min = realm.register_native(heap, math_min).as_value();
    let m_max = realm.register_native(heap, math_max).as_value();
    let m_sin = realm.register_native(heap, math_sin).as_value();
    let m_cos = realm.register_native(heap, math_cos).as_value();
    realm.set_prop_on(math, "abs", m_abs);
    realm.set_prop_on(math, "floor", m_floor);
    realm.set_prop_on(math, "ceil", m_ceil);
    realm.set_prop_on(math, "round", m_round);
    realm.set_prop_on(math, "sqrt", m_sqrt);
    realm.set_prop_on(math, "pow", m_pow);
    realm.set_prop_on(math, "min", m_min);
    realm.set_prop_on(math, "max", m_max);
    realm.set_prop_on(math, "sin", m_sin);
    realm.set_prop_on(math, "cos", m_cos);
    realm.set_global("Math", math.as_value());

    // Array.prototype methods
    let arr_push = realm.register_native(heap, array_push).as_value();
    let arr_pop = realm.register_native(heap, array_pop).as_value();
    let arr_join = realm.register_native(heap, array_join).as_value();
    let arr_map = realm.register_native(heap, array_map).as_value();
    let arr_filter = realm.register_native(heap, array_filter).as_value();
    let arr_proto = realm.array_proto;
    realm.set_prop_on(arr_proto, "push", arr_push);
    realm.set_prop_on(arr_proto, "pop", arr_pop);
    realm.set_prop_on(arr_proto, "join", arr_join);
    realm.set_prop_on(arr_proto, "map", arr_map);
    realm.set_prop_on(arr_proto, "filter", arr_filter);

    let array_ctor = realm.register_native(heap, array_ctor_fn);
    let is_array = realm.register_native(heap, array_is_array).as_value();
    realm.set_prop_on(array_ctor, "isArray", is_array);
    realm.set_prop_on(array_ctor, "prototype", arr_proto.as_value());
    realm.set_global("Array", array_ctor.as_value());

    // String.prototype methods
    let str_slice = realm.register_native(heap, string_slice).as_value();
    let str_index_of = realm.register_native(heap, string_index_of).as_value();
    let str_proto = realm.string_proto;
    realm.set_prop_on(str_proto, "slice", str_slice);
    realm.set_prop_on(str_proto, "indexOf", str_index_of);

    // Object
    let obj_ctor = realm.register_native(heap, object_ctor_fn);
    let obj_keys = realm.register_native(heap, object_keys).as_value();
    realm.set_prop_on(obj_ctor, "keys", obj_keys);
    realm.set_prop_on(obj_ctor, "prototype", realm.object_proto.as_value());
    realm.set_global("Object", obj_ctor.as_value());

    // Number / Boolean / Error
    let num_ctor = realm.register_native(heap, number_ctor_fn);
    realm.set_global("Number", num_ctor.as_value());
    let bool_ctor = realm.register_native(heap, boolean_ctor_fn);
    realm.set_global("Boolean", bool_ctor.as_value());
    let err_ctor = realm.register_native(heap, error_ctor_fn);
    realm.set_global("Error", err_ctor.as_value());
    let type_err_ctor = realm.register_native(heap, type_error_ctor_fn);
    realm.set_global("TypeError", type_err_ctor.as_value());
    let range_err_ctor = realm.register_native(heap, range_error_ctor_fn);
    realm.set_global("RangeError", range_err_ctor.as_value());

    // JSON
    let json = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let json_stringify = realm.register_native(heap, json_stringify_fn).as_value();
    let json_parse = realm.register_native(heap, not_implemented).as_value();
    realm.set_prop_on(json, "stringify", json_stringify);
    realm.set_prop_on(json, "parse", json_parse);
    realm.set_global("JSON", json.as_value());

    // Unimplemented ES2025 constructors throw TypeError: not implemented (§1.6)
    let ni = realm.register_native(heap, not_implemented).as_value();
    for name in [
        "Promise",
        "Proxy",
        "Reflect",
        "RegExp",
        "Map",
        "Set",
        "WeakMap",
        "WeakSet",
        "Symbol",
        "BigInt",
        "Date",
        "Intl",
    ] {
        realm.set_global(name, ni);
    }
}

fn not_implemented(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    Err(vm.make_type_error("not implemented"))
}

fn console_log(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let line = args
        .iter()
        .map(|&v| vm.format_value(v))
        .collect::<Vec<_>>()
        .join(" ");
    vm.realm.console_output.push(line);
    Ok(Value::UNDEFINED)
}

fn global_is_nan(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.to_number(v).is_nan()))
}

fn global_is_finite(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.to_number(v).is_finite()))
}

fn global_parse_int(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let radix = args
        .get(1)
        .copied()
        .and_then(|v| v.as_i32())
        .unwrap_or(10);
    if !(2..=36).contains(&radix) {
        return Ok(Value::from_f64(f64::NAN));
    }
    let trimmed = s.trim();
    match i64::from_str_radix(trimmed, radix as u32) {
        Ok(n) => Ok(Value::from_f64(n as f64)),
        Err(_) => Ok(Value::from_f64(f64::NAN)),
    }
}

fn global_parse_float(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let val = s.trim().parse::<f64>().unwrap_or(f64::NAN);
    Ok(Value::from_f64(val))
}

fn math_abs(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::fabs(n)))
}
fn math_floor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::floor(n)))
}
fn math_ceil(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::ceil(n)))
}
fn math_round(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::round(n)))
}
fn math_sqrt(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::sqrt(n)))
}
fn math_pow(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let b = vm.to_number(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::pow(a, b)))
}
fn math_sin(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::sin(n)))
}
fn math_cos(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::cos(n)))
}
fn math_min(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut best = f64::INFINITY;
    for &a in args {
        let n = vm.to_number(a);
        if n.is_nan() {
            return Ok(Value::from_f64(f64::NAN));
        }
        if n < best {
            best = n;
        }
    }
    Ok(Value::from_f64(best))
}
fn math_max(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut best = f64::NEG_INFINITY;
    for &a in args {
        let n = vm.to_number(a);
        if n.is_nan() {
            return Ok(Value::from_f64(f64::NAN));
        }
        if n > best {
            best = n;
        }
    }
    Ok(Value::from_f64(best))
}

fn array_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.array_proto),
            ObjectKind::Array,
        ),
    );
    if args.len() == 1
        && let Some(len) = args[0].as_i32()
            && len >= 0 {
                obj.elements.resize(len as usize, Value::UNDEFINED);
                return Ok(obj.as_value());
            }
    obj.elements.extend_from_slice(args);
    Ok(obj.as_value())
}

fn array_is_array(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let is_arr = args
        .first()
        .and_then(|v| v.as_object())
        .is_some_and(|o| matches!(o.kind, ObjectKind::Array));
    Ok(Value::from_bool(is_arr))
}

fn array_push(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.push called on non-object"));
    };
    obj.elements.extend_from_slice(args);
    Ok(Value::from_i32(obj.elements.len() as i32))
}

fn array_pop(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.pop called on non-object"));
    };
    Ok(obj.elements.pop().unwrap_or(Value::UNDEFINED))
}

fn array_join(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.join called on non-object"));
    };
    let sep = args
        .first()
        .filter(|v| !v.is_undefined())
        .map(|&v| vm.format_value(v))
        .unwrap_or_else(|| ",".to_string());
    let joined = obj
        .elements
        .iter()
        .map(|&v| {
            if v.is_nullish() {
                String::new()
            } else {
                vm.format_value(v)
            }
        })
        .collect::<Vec<_>>()
        .join(&sep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &joined).as_value())
}

fn array_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.map called on non-object"));
    };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let len = obj.elements.len();
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let elem = obj.elements[i];
        let mapped = vm.call_value(cb, Value::UNDEFINED, &[elem, Value::from_i32(i as i32), this])?;
        out.push(mapped);
    }
    let mut res = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.array_proto),
            ObjectKind::Array,
        ),
    );
    res.elements = out;
    Ok(res.as_value())
}

fn array_filter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.filter called on non-object"));
    };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let len = obj.elements.len();
    let mut out = Vec::new();
    for i in 0..len {
        let elem = obj.elements[i];
        let keep = vm.call_value(cb, Value::UNDEFINED, &[elem, Value::from_i32(i as i32), this])?;
        if keep.to_boolean() {
            out.push(elem);
        }
    }
    let mut res = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.array_proto),
            ObjectKind::Array,
        ),
    );
    res.elements = out;
    Ok(res.as_value())
}

fn string_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.to_js_string(this);
    let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
    let len = units.len() as i32;
    let mut start = args.first().copied().map(|v| vm.to_i32(v)).unwrap_or(0);
    let mut end = args
        .get(1)
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_i32(v))
        .unwrap_or(len);
    if start < 0 {
        start = (len + start).max(0);
    }
    if end < 0 {
        end = (len + end).max(0);
    }
    let start = (start as usize).min(units.len());
    let end = (end as usize).min(units.len());
    let sliced = if start < end {
        String::from_utf16_lossy(&units[start..end])
    } else {
        String::new()
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &sliced).as_value())
}

fn string_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let needle = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let pos = hay.find(&needle).map(|i| i as i32).unwrap_or(-1);
    Ok(Value::from_i32(pos))
}

fn object_ctor_fn(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.object_proto),
            ObjectKind::Ordinary,
        ),
    );
    Ok(obj.as_value())
}

fn object_keys(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.array_proto),
            ObjectKind::Array,
        ),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        let shape = vm.realm.shapes.get(obj.shape);
        let keys: Vec<Value> = shape
            .slot_order
            .iter()
            .map(|&atom| {
                let s = vm.realm.atoms.get(atom).to_string();
                JsString::from_str_alloc(&mut vm.heap, &s).as_value()
            })
            .collect();
        arr.elements = keys;
    }
    Ok(arr.as_value())
}

fn number_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::from_i32(0));
    Ok(Value::from_f64(vm.to_number(v)))
}

fn boolean_ctor_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(v.to_boolean()))
}

fn error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args
        .first()
        .filter(|v| !v.is_undefined())
        .map(|&v| vm.format_value(v))
        .unwrap_or_default();
    Ok(vm.make_error(&msg))
}

fn type_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args
        .first()
        .filter(|v| !v.is_undefined())
        .map(|&v| vm.format_value(v))
        .unwrap_or_default();
    Ok(vm.make_type_error(&msg))
}

fn range_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args
        .first()
        .filter(|v| !v.is_undefined())
        .map(|&v| vm.format_value(v))
        .unwrap_or_default();
    Ok(vm.make_range_error(&msg))
}

fn json_stringify_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let s = stringify_val(vm, v);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn stringify_val(vm: &Vm, v: Value) -> String {
    if v.is_null() {
        return "null".to_string();
    }
    if let Some(b) = v.as_bool() {
        return if b { "true" } else { "false" }.to_string();
    }
    if let Some(n) = v.as_f64() {
        if n.is_finite() {
            return vm.format_value(v);
        }
        return "null".to_string();
    }
    if let Some(s) = v.as_string() {
        return format!("{:?}", s.to_rust_string());
    }
    if let Some(obj) = v.as_object() {
        if matches!(obj.kind, ObjectKind::Array) {
            let parts: Vec<String> = obj.elements.iter().map(|&e| stringify_val(vm, e)).collect();
            return format!("[{}]", parts.join(","));
        }
        let shape = vm.realm.shapes.get(obj.shape);
        let mut pairs = Vec::new();
        for (idx, &atom) in shape.slot_order.iter().enumerate() {
            let key = vm.realm.atoms.get(atom);
            let val = obj.slots.get(idx).copied().unwrap_or(Value::UNDEFINED);
            if !val.is_undefined() {
                pairs.push(format!("{key:?}:{}", stringify_val(vm, val)));
            }
        }
        return format!("{{{}}}", pairs.join(","));
    }
    "null".to_string()
}
