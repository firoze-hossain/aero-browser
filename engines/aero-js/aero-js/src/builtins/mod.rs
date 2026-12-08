//! Full ECMAScript Builtins (M0-M5):
//! Object, Array, String, Number, Boolean, Math, JSON (parse + stringify),
//! Error, Promise (+ microtasks), RegExp, Map, Set, WeakMap, WeakSet,
//! Proxy, Reflect, Symbol, BigInt, Date, Intl, console.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::heap::{GcHeap, GcKind, GcPtr};
use crate::interp::Vm;
use crate::job::Job;
use crate::object::{JsObject, ObjectKind, PropAttrs};
use crate::realm::{PromiseReaction, PromiseState, Realm};
use crate::regexp::CompiledRegExp;
use crate::string::JsString;
use crate::value::{JsBigInt, Value};

pub fn install_builtins(realm: &mut Realm, heap: &mut GcHeap) {
    // console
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

    // Global primitives & helpers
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
    for (name, func) in [
        ("abs", math_abs as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("floor", math_floor),
        ("ceil", math_ceil),
        ("round", math_round),
        ("sqrt", math_sqrt),
        ("pow", math_pow),
        ("min", math_min),
        ("max", math_max),
        ("sin", math_sin),
        ("cos", math_cos),
        ("trunc", math_trunc),
        ("sign", math_sign),
        ("cbrt", math_cbrt),
        ("hypot", math_hypot),
        ("log2", math_log2),
        ("log10", math_log10),
        ("clz32", math_clz32),
        ("imul", math_imul),
        ("fround", math_fround),
        ("acosh", math_acosh),
        ("asinh", math_asinh),
        ("atanh", math_atanh),
        ("cosh", math_cosh),
        ("sinh", math_sinh),
        ("tanh", math_tanh),
        ("expm1", math_expm1),
        ("log1p", math_log1p),
    ] {
        let arity = match name {
            "pow" | "imul" => 2,
            "min" | "max" | "hypot" => 2,
            _ => 1,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(math, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    realm.set_prop_on(math, "PI", Value::from_f64(core::f64::consts::PI));
    realm.set_prop_on(math, "E", Value::from_f64(core::f64::consts::E));
    realm.set_prop_on(math, "LN2", Value::from_f64(core::f64::consts::LN_2));
    realm.set_prop_on(math, "LN10", Value::from_f64(core::f64::consts::LN_10));
    realm.set_prop_on(math, "SQRT2", Value::from_f64(core::f64::consts::SQRT_2));
    realm.set_global("Math", math.as_value());

    // Array & Array.prototype
    let arr_proto = realm.array_proto;
    for (name, func) in [
        ("push", array_push as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("pop", array_pop),
        ("join", array_join),
        ("map", array_map),
        ("filter", array_filter),
        ("reduce", array_reduce),
        ("forEach", array_for_each),
        ("slice", array_slice),
        ("indexOf", array_index_of),
        ("includes", array_includes),
        ("find", array_find),
        ("some", array_some),
        ("every", array_every),
        ("concat", array_concat),
        ("sort", array_sort),
        ("reverse", array_reverse),
        ("shift", array_shift),
        ("unshift", array_unshift),
        ("findIndex", array_find_index),
        ("lastIndexOf", array_last_index_of),
        ("fill", array_fill),
        ("splice", array_splice),
        ("flat", array_flat),
        ("flatMap", array_flat_map),
        ("findLast", array_find_last),
        ("findLastIndex", array_find_last_index),
        ("at", array_at),
        ("toReversed", array_to_reversed),
        ("toSorted", array_to_sorted),
        ("toSpliced", array_to_spliced),
        ("copyWithin", array_copy_within),
        ("values", array_values),
        ("reduceRight", array_reduce_right),
        ("toLocaleString", array_join),
    ] {
        let arity = match name {
            "push" | "unshift" | "concat" | "map" | "filter" | "reduce" | "reduceRight"
            | "forEach" | "find" | "findIndex" | "findLast" | "findLastIndex" | "some"
            | "every" | "includes" | "indexOf" | "lastIndexOf" | "sort" | "join" | "at"
            | "flatMap" | "toSorted" => 1,
            "slice" | "copyWithin" | "splice" | "toSpliced" => 2,
            "fill" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(arr_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let array_ctor = realm.register_native_fn(heap, array_ctor_fn, "Array", 1);
    let is_array = realm.register_native_fn(heap, array_is_array, "isArray", 1).as_value();
    let array_from_v = realm.register_native_fn(heap, array_from, "from", 1).as_value();
    let array_from_async_v = realm.register_native_fn(heap, array_from_async, "fromAsync", 1).as_value();
    let array_of_v = realm.register_native_fn(heap, array_of, "of", 0).as_value();
    realm.define_prop_with_attrs(array_ctor, "isArray", Some(is_array), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "from", Some(array_from_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "fromAsync", Some(array_from_async_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "of", Some(array_of_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(array_ctor, "prototype", arr_proto.as_value());
    realm.set_global("Array", array_ctor.as_value());

    // String.prototype
    let str_proto = realm.string_proto;
    for (name, func) in [
        ("slice", string_slice as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("indexOf", string_index_of),
        ("includes", string_includes),
        ("startsWith", string_starts_with),
        ("endsWith", string_ends_with),
        ("trim", string_trim),
        ("toLowerCase", string_to_lower),
        ("toUpperCase", string_to_upper),
        ("split", string_split),
        ("replace", string_replace),
        ("match", string_match),
        ("matchAll", string_match_all),
        ("search", string_search),
        ("charAt", string_char_at),
        ("charCodeAt", string_char_code_at),
        ("substring", string_substring),
        ("at", string_at),
        ("padStart", string_pad_start),
        ("padEnd", string_pad_end),
        ("repeat", string_repeat),
        ("replaceAll", string_replace_all),
        ("trimStart", string_trim_start),
        ("trimEnd", string_trim_end),
        ("codePointAt", string_code_point_at),
        ("toLocaleUpperCase", string_to_upper),
        ("toLocaleLowerCase", string_to_lower),
    ] {
        let f = realm.register_native(heap, func).as_value();
        realm.set_prop_on(str_proto, name, f);
    }
    let str_ctor = realm.register_native_fn(heap, string_ctor_fn, "String", 1);
    let str_fcc = realm.register_native(heap, string_from_char_code).as_value();
    let str_fcp = realm.register_native(heap, string_from_code_point).as_value();
    realm.set_prop_on(str_ctor, "fromCharCode", str_fcc);
    realm.set_prop_on(str_ctor, "fromCodePoint", str_fcp);
    realm.set_prop_on(str_ctor, "prototype", str_proto.as_value());
    realm.set_prop_on(str_proto, "constructor", str_ctor.as_value());
    realm.set_global("String", str_ctor.as_value());

    // Object
    let obj_ctor = realm.register_native_fn(heap, object_ctor_fn, "Object", 1);
    let obj_keys = realm.register_native_fn(heap, object_keys, "keys", 1).as_value();
    let obj_assign = realm.register_native_fn(heap, object_assign, "assign", 2).as_value();
    let obj_create = realm.register_native_fn(heap, object_create, "create", 2).as_value();
    let obj_get_proto = realm.register_native_fn(heap, object_get_proto, "getPrototypeOf", 1).as_value();
    let obj_set_proto = realm.register_native_fn(heap, object_set_proto, "setPrototypeOf", 2).as_value();
    let obj_def_prop = realm.register_native_fn(heap, object_define_property, "defineProperty", 3).as_value();
    let obj_def_props = realm.register_native_fn(heap, object_define_properties, "defineProperties", 2).as_value();
    let obj_gopd = realm.register_native_fn(heap, object_get_own_property_descriptor, "getOwnPropertyDescriptor", 2).as_value();
    let obj_entries = realm.register_native_fn(heap, object_entries, "entries", 1).as_value();
    let obj_values = realm.register_native_fn(heap, object_values, "values", 1).as_value();
    realm.set_prop_on(obj_ctor, "keys", obj_keys);
    realm.set_prop_on(obj_ctor, "assign", obj_assign);
    realm.set_prop_on(obj_ctor, "create", obj_create);
    realm.set_prop_on(obj_ctor, "getPrototypeOf", obj_get_proto);
    realm.set_prop_on(obj_ctor, "setPrototypeOf", obj_set_proto);
    realm.set_prop_on(obj_ctor, "defineProperty", obj_def_prop);
    realm.set_prop_on(obj_ctor, "defineProperties", obj_def_props);
    realm.set_prop_on(obj_ctor, "getOwnPropertyDescriptor", obj_gopd);
    realm.set_prop_on(obj_ctor, "entries", obj_entries);
    realm.set_prop_on(obj_ctor, "values", obj_values);
    for (name, func) in [
        ("is", object_is as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("fromEntries", object_from_entries),
        ("hasOwn", object_has_own),
        ("getOwnPropertyNames", object_get_own_property_names),
        ("getOwnPropertySymbols", object_get_own_property_symbols),
        ("getOwnPropertyDescriptors", object_get_own_property_descriptors),
        ("freeze", object_freeze as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("seal", object_seal),
        ("preventExtensions", object_prevent_extensions),
        ("isFrozen", object_is_frozen),
        ("isSealed", object_is_sealed),
        ("isExtensible", object_is_extensible),
        ("groupBy", object_group_by),
    ] {
        let arity = match name {
            "groupBy" | "is" => 2,
            _ => 1,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(obj_ctor, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    realm.set_prop_on(obj_ctor, "prototype", realm.object_proto.as_value());
    let op = realm.object_proto;
    realm.set_prop_on(op, "constructor", obj_ctor.as_value());
    let op_hop = realm.register_native(heap, object_proto_has_own_property).as_value();
    let op_pie = realm.register_native(heap, object_proto_prop_is_enum).as_value();
    let op_ipo = realm.register_native(heap, object_proto_is_proto_of).as_value();
    realm.set_prop_on(op, "hasOwnProperty", op_hop);
    realm.set_prop_on(op, "propertyIsEnumerable", op_pie);
    realm.set_prop_on(op, "isPrototypeOf", op_ipo);
    realm.set_global("Object", obj_ctor.as_value());

    // Function.prototype.{call, apply, bind, toString}
    let fn_proto = realm.function_proto;
    let fn_call = realm.register_native(heap, function_call).as_value();
    let fn_apply = realm.register_native(heap, function_apply).as_value();
    let fn_bind = realm.register_native(heap, function_bind).as_value();
    let fn_ts = realm.register_native(heap, function_to_string).as_value();
    realm.set_prop_on(fn_proto, "call", fn_call);
    realm.set_prop_on(fn_proto, "apply", fn_apply);
    realm.set_prop_on(fn_proto, "bind", fn_bind);
    realm.set_prop_on(fn_proto, "toString", fn_ts);
    realm.set_prop_on(fn_proto, "apply", fn_apply);
    realm.set_prop_on(fn_proto, "bind", fn_bind);

    // ArrayBuffer & Uint8Array
    let ab_ctor = realm.register_native(heap, arraybuffer_ctor_fn);
    realm.set_prop_on(ab_ctor, "prototype", realm.arraybuffer_proto.as_value());
    realm.set_global("ArrayBuffer", ab_ctor.as_value());

    let ta_proto = realm.typedarray_proto;
    for (prop, getter) in [
        ("byteLength", typedarray_get_byte_length as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("byteOffset", typedarray_get_byte_offset),
        ("length", typedarray_get_length),
        ("buffer", typedarray_get_buffer),
    ] {
        let g = realm.register_native(heap, getter).as_value();
        realm.define_accessor_on(ta_proto, prop, g, Value::UNDEFINED);
    }

    let mut ta_ctor = realm.register_native_fn(heap, uint8array_ctor_fn, "TypedArray", 0);
    realm.define_prop_with_attrs(ta_ctor, "prototype", Some(ta_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(ta_proto, "constructor", Some(ta_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let ta_from = realm.register_native_fn(heap, array_from, "from", 1).as_value();
    let ta_of = realm.register_native_fn(heap, array_of, "of", 0).as_value();
    realm.define_prop_with_attrs(ta_ctor, "from", Some(ta_from), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(ta_ctor, "of", Some(ta_of), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);

    let u8_proto = realm.uint8array_proto;
    for (name, func) in [
        ("reduce", typedarray_reduce as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("map", typedarray_map),
        ("filter", typedarray_filter),
        ("forEach", typedarray_for_each),
        ("slice", typedarray_slice),
        ("join", typedarray_join),
        ("fill", typedarray_fill),
        ("indexOf", typedarray_index_of),
        ("includes", typedarray_includes),
        ("set", typedarray_set),
        ("at", typedarray_at),
        ("every", typedarray_every),
        ("some", typedarray_some),
        ("find", typedarray_find),
        ("findIndex", typedarray_find_index),
        ("findLast", typedarray_find_last),
        ("findLastIndex", typedarray_find_last_index),
        ("copyWithin", typedarray_copy_within),
    ] {
        let arity = match name {
            "at" | "every" | "some" | "find" | "findIndex" | "findLast" | "findLastIndex"
            | "map" | "filter" | "forEach" | "reduce" | "indexOf" | "includes" | "set"
            | "fill" | "join" => 1,
            "slice" | "copyWithin" => 2,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(ta_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
        realm.define_prop_with_attrs(u8_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let mut u8_ctor = realm.register_native_fn(heap, uint8array_ctor_fn, "Uint8Array", 3);
    u8_ctor.prototype = Some(ta_ctor);
    realm.set_prop_on(u8_ctor, "prototype", u8_proto.as_value());
    for ta_name in [
        "Uint8Array",
        "Int8Array",
        "Uint8ClampedArray",
        "Int16Array",
        "Uint16Array",
        "Int32Array",
        "Uint32Array",
        "Float32Array",
        "Float64Array",
        "BigInt64Array",
        "BigUint64Array",
        "DataView",
    ] {
        realm.set_global(ta_name, u8_ctor.as_value());
    }

    // Generator.prototype.next
    let gen_proto = realm.generator_proto;
    let gen_next = realm.register_native(heap, generator_next_fn).as_value();
    realm.set_prop_on(gen_proto, "next", gen_next);

    // WeakRef
    let wr_proto = realm.weakref_proto;
    let wr_deref = realm.register_native(heap, weakref_deref_fn).as_value();
    realm.set_prop_on(wr_proto, "deref", wr_deref);
    let wr_ctor = realm.register_native(heap, weakref_ctor_fn);
    realm.set_prop_on(wr_ctor, "prototype", wr_proto.as_value());
    realm.set_global("WeakRef", wr_ctor.as_value());

    // Number / Boolean / Error
    let num_ctor = realm.register_native_fn(heap, number_ctor_fn, "Number", 1);
    realm.set_prop_on(num_ctor, "MAX_VALUE", Value::from_f64(f64::MAX));
    realm.set_prop_on(num_ctor, "MIN_VALUE", Value::from_f64(f64::MIN_POSITIVE * 2.220446049250313e-16_f64.max(5e-324)));
    realm.set_prop_on(num_ctor, "POSITIVE_INFINITY", Value::from_f64(f64::INFINITY));
    realm.set_prop_on(num_ctor, "NEGATIVE_INFINITY", Value::from_f64(f64::NEG_INFINITY));
    realm.set_prop_on(num_ctor, "NaN", Value::from_f64(f64::NAN));
    realm.set_prop_on(num_ctor, "EPSILON", Value::from_f64(f64::EPSILON));
    realm.set_prop_on(num_ctor, "MAX_SAFE_INTEGER", Value::from_f64(9007199254740991.0));
    realm.set_prop_on(num_ctor, "MIN_SAFE_INTEGER", Value::from_f64(-9007199254740991.0));
    let n_isnan = realm.register_native(heap, number_is_nan_fn).as_value();
    let n_isfin = realm.register_native(heap, number_is_finite_fn).as_value();
    let n_isint = realm.register_native_fn(heap, number_is_integer_fn, "isInteger", 1).as_value();
    let n_issafe = realm.register_native_fn(heap, number_is_safe_integer_fn, "isSafeInteger", 1).as_value();
    realm.set_prop_on(num_ctor, "isNaN", n_isnan);
    realm.set_prop_on(num_ctor, "isFinite", n_isfin);
    realm.set_prop_on(num_ctor, "isInteger", n_isint);
    realm.set_prop_on(num_ctor, "isSafeInteger", n_issafe);
    let num_proto = realm.number_proto;
    let num_ts = realm.register_native_fn(heap, number_to_string, "toString", 1).as_value();
    let num_tf = realm.register_native_fn(heap, number_to_fixed, "toFixed", 1).as_value();
    let num_te = realm.register_native_fn(heap, number_to_exponential, "toExponential", 1).as_value();
    let num_tp = realm.register_native_fn(heap, number_to_precision, "toPrecision", 1).as_value();
    let num_vo = realm.register_native_fn(heap, box_prim_value_of, "valueOf", 0).as_value();
    realm.define_prop_with_attrs(num_proto, "toExponential", Some(num_te), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "toPrecision", Some(num_tp), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(num_proto, "toString", num_ts);
    realm.set_prop_on(num_proto, "toFixed", num_tf);
    realm.set_prop_on(num_proto, "valueOf", num_vo);
    realm.set_prop_on(num_ctor, "prototype", num_proto.as_value());
    realm.set_prop_on(num_proto, "constructor", num_ctor.as_value());
    realm.set_global("Number", num_ctor.as_value());
    realm.set_global("Infinity", Value::from_f64(f64::INFINITY));
    realm.set_global("NaN", Value::from_f64(f64::NAN));
    realm.set_global("undefined", Value::UNDEFINED);
    let g_isnan = realm.register_native(heap, global_is_nan_fn).as_value();
    let g_isfin = realm.register_native(heap, global_is_finite_fn).as_value();
    let g_enc_uri_comp = realm.register_native(heap, encode_uri_component_fn).as_value();
    let g_dec_uri_comp = realm.register_native(heap, decode_uri_component_fn).as_value();
    realm.set_global("isNaN", g_isnan);
    realm.set_global("isFinite", g_isfin);
    realm.set_global("encodeURIComponent", g_enc_uri_comp);
    realm.set_global("decodeURIComponent", g_dec_uri_comp);
    let obj_proto = realm.object_proto;
    let op_ts = realm.register_native(heap, object_proto_to_string).as_value();
    let op_vo = realm.register_native(heap, object_proto_value_of).as_value();
    let op_tls = realm.register_native(heap, object_proto_to_locale_string).as_value();
    realm.set_prop_on(obj_proto, "toString", op_ts);
    realm.set_prop_on(obj_proto, "valueOf", op_vo);
    realm.set_prop_on(obj_proto, "toLocaleString", op_tls);
    let bool_ctor = realm.register_native_fn(heap, boolean_ctor_fn, "Boolean", 1);
    let bool_proto = realm.boolean_proto;
    let bp_ts = realm.register_native_fn(heap, boolean_to_string, "toString", 0).as_value();
    let bp_vo = realm.register_native_fn(heap, box_prim_value_of, "valueOf", 0).as_value();
    realm.set_prop_on(bool_proto, "toString", bp_ts);
    realm.set_prop_on(bool_proto, "valueOf", bp_vo);
    realm.set_prop_on(bool_proto, "constructor", bool_ctor.as_value());
    realm.set_prop_on(bool_ctor, "prototype", bool_proto.as_value());
    realm.set_global("Boolean", bool_ctor.as_value());
    let err_ctor = realm.register_native(heap, error_ctor_fn);
    let err_name = JsString::from_str_alloc(heap, "Error").as_value();
    realm.set_prop_on(err_ctor, "name", err_name);
    realm.set_prop_on(err_ctor, "prototype", realm.error_proto.as_value());
    realm.set_prop_on(realm.error_proto, "constructor", err_ctor.as_value());
    realm.set_global("Error", err_ctor.as_value());

    let type_err_ctor = realm.register_native(heap, type_error_ctor_fn);
    let te_name = JsString::from_str_alloc(heap, "TypeError").as_value();
    realm.set_prop_on(type_err_ctor, "name", te_name);
    realm.set_prop_on(type_err_ctor, "prototype", realm.type_error_proto.as_value());
    realm.set_prop_on(realm.type_error_proto, "constructor", type_err_ctor.as_value());
    realm.set_global("TypeError", type_err_ctor.as_value());

    let range_err_ctor = realm.register_native(heap, range_error_ctor_fn);
    let re_name = JsString::from_str_alloc(heap, "RangeError").as_value();
    realm.set_prop_on(range_err_ctor, "name", re_name);
    realm.set_prop_on(range_err_ctor, "prototype", realm.range_error_proto.as_value());
    realm.set_prop_on(realm.range_error_proto, "constructor", range_err_ctor.as_value());
    realm.set_global("RangeError", range_err_ctor.as_value());

    let ref_err_ctor = realm.register_native(heap, reference_error_ctor_fn);
    let rfe_name = JsString::from_str_alloc(heap, "ReferenceError").as_value();
    realm.set_prop_on(ref_err_ctor, "name", rfe_name);
    realm.set_prop_on(ref_err_ctor, "prototype", realm.reference_error_proto.as_value());
    realm.set_prop_on(realm.reference_error_proto, "constructor", ref_err_ctor.as_value());
    realm.set_global("ReferenceError", ref_err_ctor.as_value());

    let syn_err_ctor = realm.register_native(heap, syntax_error_ctor_fn);
    let se_name = JsString::from_str_alloc(heap, "SyntaxError").as_value();
    realm.set_prop_on(syn_err_ctor, "name", se_name);
    realm.set_prop_on(syn_err_ctor, "prototype", realm.syntax_error_proto.as_value());
    realm.set_prop_on(realm.syntax_error_proto, "constructor", syn_err_ctor.as_value());
    realm.set_global("SyntaxError", syn_err_ctor.as_value());
    let uri_err_ctor = realm.register_native(heap, uri_error_ctor_fn);
    let ue_name = JsString::from_str_alloc(heap, "URIError").as_value();
    realm.set_prop_on(uri_err_ctor, "name", ue_name);
    realm.set_prop_on(uri_err_ctor, "prototype", realm.uri_error_proto.as_value());
    realm.set_prop_on(realm.uri_error_proto, "constructor", uri_err_ctor.as_value());
    realm.set_global("URIError", uri_err_ctor.as_value());
    let eval_err_ctor = realm.register_native(heap, eval_error_ctor_fn);
    let ee_name = JsString::from_str_alloc(heap, "EvalError").as_value();
    realm.set_prop_on(eval_err_ctor, "name", ee_name);
    realm.set_prop_on(eval_err_ctor, "prototype", realm.eval_error_proto.as_value());
    realm.set_prop_on(realm.eval_error_proto, "constructor", eval_err_ctor.as_value());
    realm.set_global("EvalError", eval_err_ctor.as_value());
    realm.set_global("globalThis", realm.global.as_value());
    let print_fn = realm.register_native_fn(heap, console_log, "print", 1).as_value();
    realm.set_global("print", print_fn);
    let eval_fn_obj = realm.register_native(heap, builtin_eval_fn);
    realm.set_global("eval", eval_fn_obj.as_value());
    let fn_ctor = realm.register_native_fn(heap, function_ctor_fn, "Function", 1);
    realm.set_prop_on(fn_ctor, "prototype", realm.function_proto.as_value());
    realm.set_global("Function", fn_ctor.as_value());
    let throw_type_err = realm.register_native(heap, fn_throw_type_error).as_value();
    realm.define_accessor_on(realm.function_proto, "caller", throw_type_err, throw_type_err);
    realm.define_accessor_on(realm.function_proto, "arguments", throw_type_err, throw_type_err);

    // JSON
    let mut json = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let json_stringify = realm.register_native_fn(heap, json_stringify_fn, "stringify", 3).as_value();
    let json_parse = realm.register_native_fn(heap, json_parse_fn, "parse", 2).as_value();
    let non_enum = PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE;
    realm.define_prop_with_attrs(json, "stringify", Some(json_stringify), non_enum);
    realm.define_prop_with_attrs(json, "parse", Some(json_parse), non_enum);
    realm.set_global("JSON", json.as_value());

    // Promise
    let p_proto = realm.promise_proto;
    let p_then = realm.register_native(heap, promise_then).as_value();
    let p_catch = realm.register_native(heap, promise_catch).as_value();
    let p_finally = realm.register_native(heap, promise_finally).as_value();
    realm.set_prop_on(p_proto, "then", p_then);
    realm.set_prop_on(p_proto, "catch", p_catch);
    realm.set_prop_on(p_proto, "finally", p_finally);

    let promise_ctor = realm.register_native(heap, promise_ctor_fn);
    let p_res = realm.register_native(heap, promise_resolve_static).as_value();
    let p_rej = realm.register_native(heap, promise_reject_static).as_value();
    let p_all = realm.register_native(heap, promise_all_static).as_value();
    let p_race = realm.register_native(heap, promise_race_static).as_value();
    let p_all_settled = realm.register_native(heap, promise_all_settled_static).as_value();
    let p_any = realm.register_native(heap, promise_any_static).as_value();
    let p_with_res = realm.register_native_fn(heap, promise_with_resolvers_static, "withResolvers", 0).as_value();
    let p_all_keyed = realm.register_native_fn(heap, promise_all_keyed_static, "allKeyed", 1).as_value();
    let p_all_settled_keyed = realm.register_native_fn(heap, promise_all_settled_keyed_static, "allSettledKeyed", 1).as_value();
    realm.set_prop_on(promise_ctor, "allSettledKeyed", p_all_settled_keyed);
    realm.set_prop_on(promise_ctor, "resolve", p_res);
    realm.set_prop_on(promise_ctor, "reject", p_rej);
    realm.set_prop_on(promise_ctor, "all", p_all);
    realm.set_prop_on(promise_ctor, "race", p_race);
    realm.set_prop_on(promise_ctor, "allSettled", p_all_settled);
    realm.set_prop_on(promise_ctor, "any", p_any);
    realm.set_prop_on(promise_ctor, "withResolvers", p_with_res);
    realm.set_prop_on(promise_ctor, "allKeyed", p_all_keyed);
    realm.set_prop_on(promise_ctor, "prototype", p_proto.as_value());
    realm.set_global("Promise", promise_ctor.as_value());

    // RegExp
    let re_proto = realm.regexp_proto;
    let re_test = realm.register_native(heap, regexp_test).as_value();
    let re_exec = realm.register_native(heap, regexp_exec).as_value();
    realm.set_prop_on(re_proto, "test", re_test);
    realm.set_prop_on(re_proto, "exec", re_exec);
    let re_ctor = realm.register_native_fn(heap, regexp_ctor_fn, "RegExp", 2);
    let re_escape = realm.register_native_fn(heap, regexp_escape_fn, "escape", 1).as_value();
    realm.define_prop_with_attrs(re_ctor, "escape", Some(re_escape), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(re_ctor, "prototype", re_proto.as_value());
    realm.set_global("RegExp", re_ctor.as_value());

    // Map & Set
    let mut m_proto = realm.map_proto;
    for (name, func) in [
        ("get", map_get as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("set", map_set),
        ("has", map_has),
        ("delete", map_delete),
        ("clear", map_clear),
        ("forEach", map_for_each),
        ("keys", map_keys),
        ("values", map_values),
        ("entries", map_entries),
    ] {
        let arity = match name {
            "get" | "has" | "delete" | "forEach" => 1,
            "set" => 2,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(m_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let map_ctor = realm.register_native_fn(heap, map_ctor_fn, "Map", 0);
    let map_gb = realm.register_native_fn(heap, map_group_by, "groupBy", 2).as_value();
    realm.define_prop_with_attrs(map_ctor, "groupBy", Some(map_gb), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(map_ctor, "prototype", m_proto.as_value());
    realm.set_global("Map", map_ctor.as_value());

    let mut s_proto = realm.set_proto;
    for (name, func) in [
        ("add", set_add as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("has", set_has),
        ("delete", set_delete),
        ("clear", set_clear),
        ("forEach", set_for_each),
        ("keys", set_values),
        ("values", set_values),
        ("entries", set_entries),
    ] {
        let arity = match name {
            "add" | "has" | "delete" | "forEach" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(s_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let set_ctor = realm.register_native_fn(heap, set_ctor_fn, "Set", 0);
    realm.set_prop_on(set_ctor, "prototype", s_proto.as_value());
    realm.set_global("Set", set_ctor.as_value());

    // WeakMap & WeakSet
    let wm_proto = realm.weakmap_proto;
    for (name, func) in [
        ("get", weakmap_get as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("set", weakmap_set),
        ("has", weakmap_has),
        ("delete", weakmap_delete),
    ] {
        let f = realm.register_native(heap, func).as_value();
        realm.set_prop_on(wm_proto, name, f);
    }
    let wm_ctor = realm.register_native(heap, weakmap_ctor_fn);
    realm.set_global("WeakMap", wm_ctor.as_value());

    let ws_proto = realm.weakset_proto;
    for (name, func) in [
        ("add", weakset_add as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("has", weakset_has),
        ("delete", weakset_delete),
    ] {
        let f = realm.register_native(heap, func).as_value();
        realm.set_prop_on(ws_proto, name, f);
    }
    let ws_ctor = realm.register_native(heap, weakset_ctor_fn);
    realm.set_global("WeakSet", ws_ctor.as_value());

    // Proxy & Reflect
    let proxy_ctor = realm.register_native_fn(heap, proxy_ctor_fn, "Proxy", 2);
    let proxy_rev = realm.register_native_fn(heap, proxy_revocable_fn, "revocable", 2).as_value();
    realm.define_prop_with_attrs(proxy_ctor, "revocable", Some(proxy_rev), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Proxy", proxy_ctor.as_value());

    let reflect = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    for (name, func) in [
        ("get", reflect_get as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("set", reflect_set),
        ("has", reflect_has),
        ("apply", reflect_apply),
        ("ownKeys", reflect_own_keys),
        ("construct", reflect_construct),
        ("deleteProperty", reflect_delete_property),
        ("defineProperty", reflect_define_property),
        ("getOwnPropertyDescriptor", reflect_get_own_property_descriptor),
        ("getPrototypeOf", reflect_get_prototype_of),
        ("setPrototypeOf", reflect_set_prototype_of),
        ("isExtensible", reflect_is_extensible),
        ("preventExtensions", reflect_prevent_extensions),
    ] {
        let arity = match name {
            "getOwnPropertyDescriptor" | "has" | "deleteProperty" | "setPrototypeOf" | "construct" => 2,
            "set" | "apply" | "defineProperty" => 3,
            "get" => 2,
            _ => 1,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(reflect, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    realm.set_global("Reflect", reflect.as_value());

    // Symbol
    let sym_ctor = realm.register_native(heap, symbol_ctor_fn);
    let sym_for = realm.register_native(heap, symbol_for_fn).as_value();
    let sym_key_for = realm.register_native(heap, symbol_key_for_fn).as_value();
    let sym_iter = realm.alloc_symbol(Some("Symbol.iterator"));
    let sym_async_iter = realm.alloc_symbol(Some("Symbol.asyncIterator"));
    let sym_tag = realm.alloc_symbol(Some("Symbol.toStringTag"));
    let sym_prim = realm.alloc_symbol(Some("Symbol.toPrimitive"));
    let sym_has_inst = realm.alloc_symbol(Some("Symbol.hasInstance"));
    let sym_species = realm.alloc_symbol(Some("Symbol.species"));
    let sym_match = realm.alloc_symbol(Some("Symbol.match"));
    let sym_match_all = realm.alloc_symbol(Some("Symbol.matchAll"));
    let sym_replace = realm.alloc_symbol(Some("Symbol.replace"));
    let sym_search = realm.alloc_symbol(Some("Symbol.search"));
    let sym_split = realm.alloc_symbol(Some("Symbol.split"));
    let sym_concat_sp = realm.alloc_symbol(Some("Symbol.isConcatSpreadable"));
    let sym_unscopables = realm.alloc_symbol(Some("Symbol.unscopables"));
    realm.sym_to_primitive = sym_prim;
    realm.set_prop_on(sym_ctor, "for", sym_for);
    realm.set_prop_on(sym_ctor, "keyFor", sym_key_for);
    realm.define_prop_with_attrs(sym_ctor, "iterator", Some(sym_iter), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "asyncIterator", Some(sym_async_iter), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "toStringTag", Some(sym_tag), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "toPrimitive", Some(sym_prim), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "hasInstance", Some(sym_has_inst), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "species", Some(sym_species), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "match", Some(sym_match), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "matchAll", Some(sym_match_all), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "replace", Some(sym_replace), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "search", Some(sym_search), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "split", Some(sym_split), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "isConcatSpreadable", Some(sym_concat_sp), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "unscopables", Some(sym_unscopables), PropAttrs::empty());
    let mut sym_proto = realm.symbol_proto;
    realm.define_prop_with_attrs(sym_ctor, "prototype", Some(sym_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_proto, "constructor", Some(sym_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let sym_vo = realm.register_native_fn(heap, symbol_value_of, "valueOf", 0).as_value();
    let sym_ts = realm.register_native_fn(heap, symbol_to_string_fn, "toString", 0).as_value();
    realm.define_prop_with_attrs(sym_proto, "valueOf", Some(sym_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(sym_proto, "toString", Some(sym_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    if let Some(sid) = sym_prim.as_symbol() {
        let tp_fn = realm.register_native_fn(heap, symbol_value_of, "[Symbol.toPrimitive]", 1).as_value();
        sym_proto.symbol_props.insert(sid, tp_fn);
    }
    realm.set_global("Symbol", sym_ctor.as_value());
    if let Some(sid) = sym_has_inst.as_symbol() {
        let hi_fn = realm.register_native_fn(heap, fn_proto_has_instance, "[Symbol.hasInstance]", 1).as_value();
        let mut fp = realm.function_proto;
        fp.symbol_props.insert(sid, hi_fn);
    }
    if let Some(sid) = sym_match_all.as_symbol() {
        let ma_fn = realm.register_native_fn(heap, regexp_match_all, "[Symbol.matchAll]", 1).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, ma_fn);
    }
    if let Some(sid) = sym_tag.as_symbol() {
        let json_tag = JsString::from_str_alloc(heap, "JSON").as_value();
        json.symbol_props.insert(sid, json_tag);
    }
    if let Some(sid) = sym_species.as_symbol() {
        let mut p_c = promise_ctor;
        p_c.symbol_props.insert(sid, promise_ctor.as_value());
        let mut ab_c = ab_ctor;
        ab_c.symbol_props.insert(sid, ab_ctor.as_value());
        let ta_v = ta_ctor.as_value();
        ta_ctor.symbol_props.insert(sid, ta_v);
        let mut arr_c = array_ctor;
        arr_c.symbol_props.insert(sid, array_ctor.as_value());
        let mut map_c = map_ctor;
        map_c.symbol_props.insert(sid, map_ctor.as_value());
        let mut set_c = set_ctor;
        set_c.symbol_props.insert(sid, set_ctor.as_value());
        let mut re_c = re_ctor;
        re_c.symbol_props.insert(sid, re_ctor.as_value());
    }
    // Array.prototype[Symbol.iterator] === Array.prototype.values
    let values_atom = realm.atoms.intern("values");
    let arr_values_val = realm
        .get_prop_on(realm.array_proto, values_atom)
        .unwrap_or(Value::UNDEFINED);
    if let Some(sid) = sym_iter.as_symbol() {
        realm.array_proto.symbol_props.insert(sid, arr_values_val);
        let gen_iter_fn = realm.register_native_fn(heap, return_this_fn, "[Symbol.iterator]", 0).as_value();
        let mut gp = realm.generator_proto;
        gp.symbol_props.insert(sid, gen_iter_fn);
        let map_ent_atom = realm.atoms.intern("entries");
        if let Some(mv) = realm.get_prop_on(m_proto, map_ent_atom) {
            m_proto.symbol_props.insert(sid, mv);
        }
        let set_val_atom = realm.atoms.intern("values");
        if let Some(sv) = realm.get_prop_on(s_proto, set_val_atom) {
            s_proto.symbol_props.insert(sid, sv);
        }
    }

    // BigInt
    let bi_proto = realm.bigint_proto;
    let bi_ts = realm.register_native(heap, bigint_to_string).as_value();
    let bi_vo = realm.register_native(heap, box_prim_value_of).as_value();
    realm.set_prop_on(bi_proto, "toString", bi_ts);
    realm.set_prop_on(bi_proto, "toLocaleString", bi_ts);
    realm.set_prop_on(bi_proto, "valueOf", bi_vo);
    let bigint_ctor = realm.register_native_fn(heap, bigint_ctor_fn, "BigInt", 1);
    let bi_as_int = realm.register_native_fn(heap, bigint_as_int_n, "asIntN", 2).as_value();
    let bi_as_uint = realm.register_native_fn(heap, bigint_as_uint_n, "asUintN", 2).as_value();
    realm.define_prop_with_attrs(bigint_ctor, "asIntN", Some(bi_as_int), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bigint_ctor, "asUintN", Some(bi_as_uint), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(bigint_ctor, "prototype", bi_proto.as_value());
    realm.set_global("BigInt", bigint_ctor.as_value());

    // Date
    let d_proto = realm.date_proto;
    for (name, func) in [
        ("getTime", date_get_time as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("valueOf", date_get_time),
        ("setTime", date_set_time),
        ("toISOString", date_to_iso_string),
        ("getUTCFullYear", date_get_utc_full_year),
        ("getFullYear", date_get_utc_full_year),
        ("getUTCMonth", date_get_utc_month),
        ("getMonth", date_get_utc_month),
        ("getUTCDate", date_get_utc_date),
        ("getDate", date_get_utc_date),
        ("getUTCDay", date_get_utc_day),
        ("getDay", date_get_utc_day),
        ("getUTCHours", date_get_utc_hours),
        ("getHours", date_get_utc_hours),
        ("getUTCMinutes", date_get_utc_minutes),
        ("getMinutes", date_get_utc_minutes),
        ("getUTCSeconds", date_get_utc_seconds),
        ("getSeconds", date_get_utc_seconds),
        ("getUTCMilliseconds", date_get_utc_ms),
        ("getMilliseconds", date_get_utc_ms),
    ] {
        let arity = if name == "setTime" { 1 } else { 0 };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(d_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let date_ctor = realm.register_native_fn(heap, date_ctor_fn, "Date", 7);
    let date_now = realm.register_native_fn(heap, date_now_fn, "now", 0).as_value();
    let date_utc = realm.register_native_fn(heap, date_utc_fn, "UTC", 7).as_value();
    realm.define_prop_with_attrs(date_ctor, "now", Some(date_now), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(date_ctor, "UTC", Some(date_utc), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(date_ctor, "prototype", d_proto.as_value());
    realm.set_prop_on(d_proto, "constructor", date_ctor.as_value());
    realm.set_global("Date", date_ctor.as_value());

    // Intl
    let intl = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let supp_locales = realm.register_native_fn(heap, intl_supported_locales_of, "supportedLocalesOf", 1).as_value();
    let nf_ctor = realm.register_native_fn(heap, intl_number_format_ctor, "NumberFormat", 0);
    let nf_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    realm.set_prop_on(nf_ctor, "prototype", nf_proto.as_value());
    realm.set_prop_on(nf_ctor, "supportedLocalesOf", supp_locales);
    realm.set_prop_on(nf_proto, "constructor", nf_ctor.as_value());
    let df_ctor = realm.register_native_fn(heap, intl_date_format_ctor, "DateTimeFormat", 0);
    let df_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    realm.set_prop_on(df_ctor, "prototype", df_proto.as_value());
    realm.set_prop_on(df_ctor, "supportedLocalesOf", supp_locales);
    realm.set_prop_on(df_proto, "constructor", df_ctor.as_value());
    let col_ctor = realm.register_native_fn(heap, intl_collator_ctor, "Collator", 0);
    let col_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    realm.set_prop_on(col_ctor, "prototype", col_proto.as_value());
    realm.set_prop_on(col_ctor, "supportedLocalesOf", supp_locales);
    realm.set_prop_on(col_proto, "constructor", col_ctor.as_value());
    let pr_ctor = realm.register_native_fn(heap, intl_plural_rules_ctor, "PluralRules", 0);
    let pr_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    realm.set_prop_on(pr_ctor, "prototype", pr_proto.as_value());
    realm.set_prop_on(pr_ctor, "supportedLocalesOf", supp_locales);
    realm.set_prop_on(pr_proto, "constructor", pr_ctor.as_value());
    let loc_ctor = realm.register_native_fn(heap, intl_locale_ctor, "Locale", 1);
    let loc_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    realm.set_prop_on(loc_ctor, "prototype", loc_proto.as_value());
    realm.set_prop_on(loc_proto, "constructor", loc_ctor.as_value());
    let get_canon = realm.register_native_fn(heap, intl_get_canonical_locales, "getCanonicalLocales", 1).as_value();
    let supp_vals = realm.register_native_fn(heap, intl_supported_values_of, "supportedValuesOf", 1).as_value();
    realm.set_prop_on(intl, "NumberFormat", nf_ctor.as_value());
    realm.set_prop_on(intl, "DateTimeFormat", df_ctor.as_value());
    realm.set_prop_on(intl, "Collator", col_ctor.as_value());
    realm.set_prop_on(intl, "PluralRules", pr_ctor.as_value());
    realm.set_prop_on(intl, "RelativeTimeFormat", nf_ctor.as_value());
    realm.set_prop_on(intl, "ListFormat", nf_ctor.as_value());
    realm.set_prop_on(intl, "Segmenter", nf_ctor.as_value());
    realm.set_prop_on(intl, "DisplayNames", nf_ctor.as_value());
    realm.set_prop_on(intl, "Locale", loc_ctor.as_value());
    realm.set_prop_on(intl, "getCanonicalLocales", get_canon);
    realm.set_prop_on(intl, "supportedValuesOf", supp_vals);
    realm.set_global("Intl", intl.as_value());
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
    let radix = args.get(1).copied().and_then(|v| v.as_i32()).unwrap_or(10);
    if !(2..=36).contains(&radix) {
        return Ok(Value::from_f64(f64::NAN));
    }
    match i64::from_str_radix(s.trim(), radix as u32) {
        Ok(n) => Ok(Value::from_f64(n as f64)),
        Err(_) => Ok(Value::from_f64(f64::NAN)),
    }
}

fn global_parse_float(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let t = s.trim_start();
    if t.starts_with("Infinity") || t.starts_with("+Infinity") {
        return Ok(Value::from_f64(f64::INFINITY));
    }
    if t.starts_with("-Infinity") {
        return Ok(Value::from_f64(f64::NEG_INFINITY));
    }
    let mut end = 0usize;
    let bytes = t.as_bytes();
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let mut saw_digit = false;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        saw_digit = true;
        end += 1;
    }
    if end < bytes.len() && bytes[end] == b'.' {
        end += 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            saw_digit = true;
            end += 1;
        }
    }
    if saw_digit && end < bytes.len() && (bytes[end] == b'e' || bytes[end] == b'E') {
        let exp_start = end;
        end += 1;
        if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
            end += 1;
        }
        let mut exp_digits = false;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            exp_digits = true;
            end += 1;
        }
        if !exp_digits {
            end = exp_start;
        }
    }
    let val = if saw_digit {
        t[..end].parse::<f64>().unwrap_or(f64::NAN)
    } else {
        f64::NAN
    };
    Ok(Value::from_f64(val))
}

fn math_abs(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::fabs(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_floor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::floor(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_ceil(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::ceil(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_round(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::round(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_sqrt(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::sqrt(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_pow(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let b = vm.to_number(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::pow(a, b)))
}
fn math_sin(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::sin(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_cos(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::cos(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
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

// --- Array ---

fn array_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if args.len() == 1
        && let Some(len) = args[0].as_i32()
        && len >= 0
    {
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
        .map(|&v| if v.is_nullish() { String::new() } else { vm.format_value(v) })
        .collect::<Vec<_>>()
        .join(&sep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &joined).as_value())
}

fn array_like_len(vm: &mut Vm, this: Value) -> Result<usize, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(s) = this.as_string() {
        return Ok(s.to_rust_string().encode_utf16().count());
    }
    let Some(obj) = this.as_object() else {
        return Ok(0);
    };
    if matches!(obj.kind, ObjectKind::Array) {
        return Ok(obj.elements.len());
    }
    let len_atom = vm.realm.atoms.intern("length");
    let lv = get_desc_prop(vm, obj, len_atom)?.unwrap_or(Value::UNDEFINED);
    let lv_prim = if lv.is_object() { vm.to_primitive(lv, false)? } else { lv };
    let n = vm.to_i32(lv_prim);
    Ok(n.max(0) as usize)
}

fn array_like_get(vm: &mut Vm, this: Value, idx: usize) -> Result<Option<Value>, Value> {
    if let Some(s) = this.as_string() {
        let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
        if idx < units.len() {
            let ch = String::from_utf16_lossy(&units[idx..=idx]);
            return Ok(Some(JsString::from_str_alloc(&mut vm.heap, &ch).as_value()));
        }
        return Ok(None);
    }
    let Some(obj) = this.as_object() else {
        return Ok(None);
    };
    if matches!(obj.kind, ObjectKind::Array) {
        return Ok(obj.elements.get(idx).copied());
    }
    let key = format!("{idx}");
    let atom = vm.realm.atoms.intern(&key);
    get_desc_prop(vm, obj, atom)
}

fn array_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let elem = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        out.push(vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?);
    }
    let mut res = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    res.elements = out;
    Ok(res.as_value())
}

fn array_filter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut out = Vec::new();
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, this, i)?
            && vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?.to_boolean()
        {
            out.push(elem);
        }
    }
    let mut res = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    res.elements = out;
    Ok(res.as_value())
}

fn array_reduce(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let (mut acc, mut start) = if let Some(&init) = args.get(1) {
        (init, 0)
    } else {
        let mut found = None;
        let mut idx = 0;
        while idx < len {
            if let Some(v) = array_like_get(vm, this, idx)? {
                found = Some((v, idx + 1));
                break;
            }
            idx += 1;
        }
        let Some((init, s)) = found else {
            return Err(vm.make_type_error("Reduce of empty array with no initial value"));
        };
        (init, s)
    };
    while start < len {
        if let Some(elem) = array_like_get(vm, this, start)? {
            acc = vm.call_value(cb, Value::UNDEFINED, &[acc, elem, Value::from_i32(start as i32), this])?;
        }
        start += 1;
    }
    Ok(acc)
}

fn array_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, this, i)? {
            vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?;
        }
    }
    Ok(Value::UNDEFINED)
}

// --- String ---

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
    Ok(Value::from_i32(hay.find(&needle).map(|i| i as i32).unwrap_or(-1)))
}

fn string_includes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let needle = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_bool(hay.contains(&needle)))
}

fn string_starts_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let needle = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_bool(hay.starts_with(&needle)))
}

fn string_ends_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let needle = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_bool(hay.ends_with(&needle)))
}

fn string_trim(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim()).as_value())
}

fn string_to_lower(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this).to_lowercase();
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_to_upper(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this).to_uppercase();
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_split(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let sep = args.first().copied().unwrap_or(Value::UNDEFINED);
    let parts: Vec<String> = if let Some(obj) = sep.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get_mut(id as usize)
    {
        re.split(&hay)
    } else if sep.is_undefined() {
        alloc::vec![hay]
    } else {
        let sep_s = vm.format_value(sep);
        hay.split(&sep_s).map(String::from).collect()
    };
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = parts
        .into_iter()
        .map(|p| JsString::from_str_alloc(&mut vm.heap, &p).as_value())
        .collect();
    Ok(arr.as_value())
}

fn string_replace(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    let repl = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let out = if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get_mut(id as usize)
    {
        re.replace(&hay, &repl)
    } else {
        let pat_s = vm.format_value(pat);
        hay.replacen(&pat_s, &repl, 1)
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_match(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
    {
        return regexp_exec_on_str(vm, id, &hay);
    }
    let pat_s = vm.format_value(pat);
    if hay.contains(&pat_s) {
        let mut arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &pat_s).as_value());
        Ok(arr.as_value())
    } else {
        Ok(Value::NULL)
    }
}

fn string_search(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let hay = vm.format_value(this);
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get(id as usize)
    {
        return Ok(Value::from_i32(re.exec_at(&hay, 0).map_or(-1, |(s, _, _)| s as i32)));
    }
    let pat_s = vm.format_value(pat);
    Ok(Value::from_i32(hay.find(&pat_s).map_or(-1, |i| i as i32)))
}

// --- Object / Number / Boolean / Error ---

fn fn_proto_has_instance(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let inst = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (Some(o), Some(c)) = (inst.as_object(), this.as_object()) else {
        return Ok(Value::FALSE);
    };
    let proto_atom = vm.realm.atoms.intern("prototype");
    let Some(target_proto) = vm.realm.get_prop_on(c, proto_atom).and_then(|v| v.as_object()) else {
        return Ok(Value::FALSE);
    };
    let mut cur = o.prototype;
    while let Some(p) = cur {
        if p == target_proto {
            return Ok(Value::TRUE);
        }
        cur = p.prototype;
    }
    Ok(Value::FALSE)
}

fn regexp_match_all(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut out = Vec::new();
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    if let Some(obj) = this.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(mut re) = vm.realm.regexps.get(id as usize).cloned()
    {
        if let Some((_, _, caps)) = re.exec(&s) {
            let mut arr = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            for c in caps {
                arr.elements.push(match c {
                    Some(cs) => JsString::from_str_alloc(&mut vm.heap, &cs).as_value(),
                    None => Value::UNDEFINED,
                });
            }
            out.push(arr.as_value());
        }
    }
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let iter = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let next_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, _args| {
        let i = idx.get();
        let res = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if i < out.len() {
            idx.set(i + 1);
            vm.realm.set_prop_on(res, "value", out[i]);
            vm.realm.set_prop_on(res, "done", Value::FALSE);
        } else {
            vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
            vm.realm.set_prop_on(res, "done", Value::TRUE);
        }
        Ok(res.as_value())
    });
    vm.realm.set_prop_on(iter, "next", next_fn.as_value());
    Ok(iter.as_value())
}

fn string_match_all(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.matchAll called on null or undefined"));
    }
    let regexp = args.first().copied().unwrap_or(Value::UNDEFINED);
    let sym_ctor_atom = vm.realm.atoms.intern("Symbol");
    let ma_atom = vm.realm.atoms.intern("matchAll");
    let sym_ma = vm
        .realm
        .get_prop_on(vm.realm.global, sym_ctor_atom)
        .and_then(|v| v.as_object())
        .and_then(|so| vm.realm.get_prop_on(so, ma_atom))
        .and_then(|v| v.as_symbol());
    if !regexp.is_nullish()
        && let Some(sid) = sym_ma
        && let Some(ro) = regexp.as_object()
    {
        let mut cur = Some(ro);
        while let Some(o) = cur {
            if let Some(&matcher) = o.symbol_props.get(&sid) {
                return vm.call_value(matcher, regexp, &[this]);
            }
            cur = o.prototype;
        }
    }
    let pat = if regexp.is_undefined() {
        String::new()
    } else {
        vm.format_value(regexp)
    };
    let re = CompiledRegExp::compile(&pat, "g").map_err(|e| vm.make_syntax_error(&e))?;
    let id = vm.realm.regexps.len() as u32;
    vm.realm.regexps.push(re);
    let re_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.regexp_proto), ObjectKind::RegExp(id)),
    );
    if let Some(sid) = sym_ma
        && let Some(&matcher) = vm.realm.regexp_proto.symbol_props.get(&sid)
    {
        return vm.call_value(matcher, re_obj.as_value(), &[this]);
    }
    regexp_match_all(vm, re_obj.as_value(), &[this])
}

fn object_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    if val.is_object() {
        return Ok(val);
    }
    if !val.is_nullish() {
        let obj = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        return Ok(wrap_primitive(vm, obj.as_value(), val));
    }
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    Ok(obj.as_value())
}

fn object_keys(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = args.first().and_then(|v| v.as_object())
        && let ObjectKind::Proxy { target, handler } = obj.kind
    {
        let atom = vm.realm.atoms.intern("ownKeys");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, atom)
            && !trap.is_nullish()
        {
            return vm.call_value(trap, handler, &[target]);
        }
        return object_keys(vm, Value::UNDEFINED, &[target]);
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        let shape = vm.realm.shapes.get(obj.shape);
        let mut indices: Vec<(u32, String)> = Vec::new();
        let mut strings: Vec<String> = Vec::new();
        for &atom in &shape.slot_order {
            if let Some((_, attrs)) = shape.slots.get(&atom)
                && !attrs.contains(PropAttrs::ENUMERABLE)
            {
                continue;
            }
            let s = vm.realm.atoms.get(atom).to_string();
            if let Ok(idx) = s.parse::<u32>()
                && idx < u32::MAX
                && idx.to_string() == s
            {
                indices.push((idx, s));
            } else {
                strings.push(s);
            }
        }
        indices.sort_by_key(|(idx, _)| *idx);
        arr.elements = indices
            .into_iter()
            .map(|(_, s)| s)
            .chain(strings)
            .map(|s| JsString::from_str_alloc(&mut vm.heap, &s).as_value())
            .collect();
    }
    Ok(arr.as_value())
}

fn object_assign(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut t_obj) = target.as_object() else {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    };
    for &src in args.iter().skip(1) {
        if let Some(s_obj) = src.as_object() {
            let slot_order = vm.realm.shapes.get(s_obj.shape).slot_order.clone();
            for (i, atom) in slot_order.into_iter().enumerate() {
                let val = s_obj.slots.get(i).copied().unwrap_or(Value::UNDEFINED);
                let (ns, slot) = vm.realm.shapes.transition_add(t_obj.shape, atom, PropAttrs::DEFAULT);
                t_obj.shape = ns;
                if (slot as usize) >= t_obj.slots.len() {
                    t_obj.slots.resize(slot as usize + 1, Value::UNDEFINED);
                }
                t_obj.slots[slot as usize] = val;
            }
        }
    }
    Ok(target)
}

fn box_prim_value_of(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = this.as_object() {
        let atom = vm.realm.atoms.intern("__prim__");
        if let Some(v) = vm.realm.get_prop_on(obj, atom) {
            return Ok(v);
        }
    }
    Ok(this)
}

fn box_prim_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let val = box_prim_value_of(vm, this, &[])?;
    let s = vm.format_value(val);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn wrap_primitive(vm: &mut Vm, this: Value, prim: Value) -> Value {
    if let Some(mut obj) = this.as_object()
        && !this.is_undefined()
        && this != vm.realm.global.as_value()
    {
        if prim.is_string() {
            obj.prototype = Some(vm.realm.string_proto);
            if let Some(s) = prim.as_string() {
                let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
                vm.realm.define_prop_with_attrs(obj, "length", Some(Value::from_i32(units.len() as i32)), PropAttrs::empty());
                for (idx, u) in units.iter().enumerate() {
                    let ch = String::from_utf16_lossy(&[*u]);
                    let v = JsString::from_str_alloc(&mut vm.heap, &ch).as_value();
                    let k = format!("{idx}");
                    vm.realm.define_prop_with_attrs(obj, &k, Some(v), PropAttrs::ENUMERABLE);
                }
            }
        } else if prim.as_i32().is_some() || prim.as_f64().is_some() {
            obj.prototype = Some(vm.realm.number_proto);
        } else if prim.as_bool().is_some() {
            obj.prototype = Some(vm.realm.boolean_proto);
        } else if prim.as_bigint().is_some() {
            obj.prototype = Some(vm.realm.bigint_proto);
        } else if prim.as_symbol().is_some() {
            obj.prototype = Some(vm.realm.symbol_proto);
        }
        vm.realm.define_prop_with_attrs(obj, "__prim__", Some(prim), PropAttrs::empty());
        return this;
    }
    prim
}

fn number_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let prim = Value::from_f64(vm.to_number(args.first().copied().unwrap_or(Value::from_i32(0))));
    Ok(wrap_primitive(vm, this, prim))
}

fn object_proto_to_locale_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ts_atom = vm.realm.atoms.intern("toString");
    if let Some(obj) = this.as_object()
        && let Some(ts) = vm.realm.get_prop_on(obj, ts_atom)
        && ts.as_object().is_some()
    {
        return vm.call_value(ts, this, &[]);
    }
    object_proto_to_string(vm, this, &[])
}

fn boolean_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let b = if let Some(bv) = this.as_bool() {
        bv
    } else if let Some(obj) = this.as_object() {
        let atom = vm.realm.atoms.intern("__prim__");
        if let Some(p) = vm.realm.get_prop_on(obj, atom)
            && let Some(bv) = p.as_bool()
        {
            bv
        } else {
            return Err(vm.make_type_error("Boolean.prototype.toString requires a Boolean"));
        }
    } else {
        return Err(vm.make_type_error("Boolean.prototype.toString requires a Boolean"));
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, if b { "true" } else { "false" }).as_value())
}

fn object_proto_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_undefined() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Undefined]").as_value());
    }
    if this.is_null() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Null]").as_value());
    }
    if this.as_bool().is_some() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Boolean]").as_value());
    }
    if this.as_i32().is_some() || this.as_f64().is_some() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Number]").as_value());
    }
    if this.is_string() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object String]").as_value());
    }
    if this.as_symbol().is_some() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Symbol]").as_value());
    }
    if this.as_bigint().is_some() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "[object BigInt]").as_value());
    }
    if let Some(obj) = this.as_object() {
        let sym_ctor_atom = vm.realm.atoms.intern("Symbol");
        let tag_atom = vm.realm.atoms.intern("toStringTag");
        if let Some(sid) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_ctor_atom)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, tag_atom))
            .and_then(|v| v.as_symbol())
        {
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if let Some(&tv) = o.symbol_props.get(&sid)
                    && let Some(ts) = tv.as_string()
                {
                    let s = format!("[object {}]", ts.to_rust_string());
                    return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
                }
                cur = o.prototype;
            }
        }
        let tag = match obj.kind {
            ObjectKind::Array => "[object Array]",
            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } => "[object Function]",
            ObjectKind::Error => "[object Error]",
            ObjectKind::RegExp(_) => "[object RegExp]",
            ObjectKind::Date(_) => "[object Date]",
            ObjectKind::Map(_) => "[object Map]",
            ObjectKind::Set(_) => "[object Set]",
            ObjectKind::Promise(_) => "[object Promise]",
            ObjectKind::ArrayBuffer(_) => "[object ArrayBuffer]",
            ObjectKind::TypedArray { .. } => "[object Uint8Array]",
            _ => "[object Object]",
        };
        return Ok(JsString::from_str_alloc(&mut vm.heap, tag).as_value());
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, "[object Object]").as_value())
}

fn object_proto_value_of(_vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    Ok(this)
}

fn number_is_nan_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(v.as_f64().is_some_and(f64::is_nan)))
}

fn number_is_finite_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(v.as_i32().is_some() || v.as_f64().is_some_and(f64::is_finite)))
}

fn number_is_integer_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let ok = v.as_i32().is_some()
        || v.as_f64().is_some_and(|f| f.is_finite() && libm::trunc(f) == f);
    Ok(Value::from_bool(ok))
}

fn global_is_nan_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_bool(n.is_nan()))
}

fn global_is_finite_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_bool(n.is_finite()))
}

fn encode_uri_component_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        let ch = *b;
        if ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
            out.push(ch as char);
        } else {
            out.push_str(&format!("%{ch:02X}"));
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn decode_uri_component_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let bytes = s.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hx) = core::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(v) = u8::from_str_radix(hx, 16)
        {
            raw.push(v);
            i += 3;
            continue;
        }
        raw.push(bytes[i]);
        i += 1;
    }
    let out = String::from_utf8_lossy(&raw).into_owned();
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn boolean_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let prim = Value::from_bool(args.first().copied().unwrap_or(Value::UNDEFINED).to_boolean());
    Ok(wrap_primitive(vm, this, prim))
}

fn error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    Ok(vm.make_error(&msg))
}

fn type_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    Ok(vm.make_type_error(&msg))
}

fn range_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    Ok(vm.make_range_error(&msg))
}

fn reference_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    Ok(vm.make_reference_error(&msg))
}

fn syntax_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    Ok(vm.make_syntax_error(&msg))
}

fn eval_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    let e = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.eval_error_proto), ObjectKind::Ordinary),
    );
    let msg_v = JsString::from_str_alloc(&mut vm.heap, &msg).as_value();
    let name_v = JsString::from_str_alloc(&mut vm.heap, "EvalError").as_value();
    vm.realm.set_prop_on(e, "message", msg_v);
    vm.realm.set_prop_on(e, "name", name_v);
    Ok(e.as_value())
}

fn uri_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    let e = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.uri_error_proto), ObjectKind::Ordinary),
    );
    let msg_v = JsString::from_str_alloc(&mut vm.heap, &msg).as_value();
    let name_v = JsString::from_str_alloc(&mut vm.heap, "URIError").as_value();
    vm.realm.set_prop_on(e, "message", msg_v);
    vm.realm.set_prop_on(e, "name", name_v);
    Ok(e.as_value())
}

fn eval_source_in_vm(vm: &mut Vm, src: &str) -> Result<Value, Value> {
    let ast = match crate::parser::parse_program(src) {
        Ok(a) => a,
        Err(e) => return Err(vm.make_syntax_error(&e)),
    };
    let cb = {
        let mut ctx = crate::compiler::CompileCtx {
            heap: &mut vm.heap,
            atoms: &mut vm.realm.atoms,
        };
        match crate::compiler::compile_program(&ast, &mut ctx) {
            Ok(cb) => cb,
            Err(e) => return Err(vm.make_syntax_error(&e)),
        }
    };
    let closure = vm.heap.alloc(
        GcKind::Closure,
        crate::object::Closure {
            code: cb,
            upvalues: Vec::new(),
        },
    );
    vm.call_closure(closure, vm.realm.global.as_value(), &[], false)
}

fn builtin_eval_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(first) = args.first().copied() else {
        return Ok(Value::UNDEFINED);
    };
    let Some(s) = first.as_string() else {
        return Ok(first);
    };
    let src = s.to_rust_string();
    eval_source_in_vm(vm, &src)
}

fn function_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    if args.is_empty() {
        return eval_source_in_vm(vm, "(function(){})");
    }
    let body = vm.format_value(*args.last().unwrap());
    let params: Vec<String> = args[..args.len() - 1]
        .iter()
        .map(|&v| vm.format_value(v))
        .collect();
    let src = alloc::format!("(function({}) {{\n{}\n}})", params.join(","), body);
    eval_source_in_vm(vm, &src)
}

// --- JSON (stringify + real recursive-descent parse) ---

fn json_stringify_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let replacer = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut seen = Vec::new();
    match stringify_val(vm, v, Value::UNDEFINED, "", replacer, &mut seen)? {
        Some(s) => Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value()),
        None => Ok(Value::UNDEFINED),
    }
}

fn stringify_val(
    vm: &mut Vm,
    mut v: Value,
    holder: Value,
    key_str: &str,
    replacer: Value,
    seen: &mut Vec<usize>,
) -> Result<Option<String>, Value> {
    if let Some(obj) = v.as_object() {
        let to_json_atom = vm.realm.atoms.intern("toJSON");
        if let Some(to_json) = get_desc_prop(vm, obj, to_json_atom)?
            && is_callable(to_json)
        {
            let k_val = JsString::from_str_alloc(&mut vm.heap, key_str).as_value();
            v = vm.call_value(to_json, v, &[k_val])?;
        }
    }
    if is_callable(replacer) {
        let k_val = JsString::from_str_alloc(&mut vm.heap, key_str).as_value();
        v = vm.call_value(replacer, holder, &[k_val, v])?;
    }
    if v.is_undefined() || v.as_symbol().is_some() || is_callable(v) {
        return Ok(None);
    }
    if v.is_null() {
        return Ok(Some("null".to_string()));
    }
    if let Some(b) = v.as_bool() {
        return Ok(Some(if b { "true" } else { "false" }.to_string()));
    }
    if let Some(n) = v.as_f64() {
        return Ok(Some(if n.is_finite() { vm.format_value(v) } else { "null".to_string() }));
    }
    if let Some(s) = v.as_string() {
        return Ok(Some(format!("{:?}", s.to_rust_string())));
    }
    if v.as_bigint().is_some() {
        return Err(vm.make_type_error("Do not know how to serialize a BigInt"));
    }
    if let Some(obj) = v.as_object() {
        let ptr_id = obj.as_header().as_ptr() as usize;
        if seen.contains(&ptr_id) {
            return Err(vm.make_type_error("Converting circular structure to JSON"));
        }
        seen.push(ptr_id);
        let res = if matches!(obj.kind, ObjectKind::Array) {
            let mut parts = Vec::with_capacity(obj.elements.len());
            for i in 0..obj.elements.len() {
                let elem = obj.elements[i];
                let ks = format!("{i}");
                let s = stringify_val(vm, elem, v, &ks, replacer, seen)?.unwrap_or_else(|| "null".to_string());
                parts.push(s);
            }
            format!("[{}]", parts.join(","))
        } else {
            let slot_order = vm.realm.shapes.get(obj.shape).slot_order.clone();
            let mut pairs = Vec::new();
            for atom in slot_order {
                let (_, attrs) = vm.realm.shapes.lookup(obj.shape, atom).unwrap_or((0, PropAttrs::DEFAULT));
                if !attrs.contains(PropAttrs::ENUMERABLE) {
                    continue;
                }
                let key = vm.realm.atoms.get(atom).to_string();
                let val = get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED);
                if let Some(s) = stringify_val(vm, val, v, &key, replacer, seen)? {
                    pairs.push(format!("{key:?}:{s}"));
                }
            }
            format!("{{{}}}", pairs.join(","))
        };
        seen.pop();
        return Ok(Some(res));
    }
    Ok(None)
}

fn json_revive(vm: &mut Vm, reviver: Value, holder: Value, name: &str) -> Result<Value, Value> {
    let key_val = JsString::from_str_alloc(&mut vm.heap, name).as_value();
    let val = if let Some(h_obj) = holder.as_object() {
        if matches!(h_obj.kind, ObjectKind::Array) {
            if let Ok(idx) = name.parse::<usize>() {
                h_obj.elements.get(idx).copied().unwrap_or(Value::UNDEFINED)
            } else {
                Value::UNDEFINED
            }
        } else {
            let atom = vm.realm.atoms.intern(name);
            get_desc_prop(vm, h_obj, atom)?.unwrap_or(Value::UNDEFINED)
        }
    } else {
        Value::UNDEFINED
    };
    if let Some(mut v_obj) = val.as_object() {
        if let ObjectKind::Proxy { target: inner_t, handler } = v_obj.kind {
            let len = array_like_len(vm, val)?;
            for i in 0..len {
                let ks = format!("{i}");
                let new_el = json_revive(vm, reviver, val, &ks)?;
                let def_atom = vm.realm.atoms.intern("defineProperty");
                if let Some(h_obj) = handler.as_object()
                    && let Some(trap) = vm.realm.get_prop_on(h_obj, def_atom)
                    && !trap.is_nullish()
                {
                    let kv = JsString::from_str_alloc(&mut vm.heap, &ks).as_value();
                    let desc = make_data_desc(vm, new_el, true, true, true);
                    let ok = vm.call_value(trap, handler, &[inner_t, kv, desc])?.to_boolean();
                    if !ok {
                        return Err(vm.make_type_error("Proxy defineProperty trap returned falsy"));
                    }
                }
            }
        } else if matches!(v_obj.kind, ObjectKind::Array) {
            let len = v_obj.elements.len();
            for i in 0..len {
                let ks = format!("{i}");
                let new_el = json_revive(vm, reviver, val, &ks)?;
                if let Some(cur_el) = val.as_object() {
                    if let ObjectKind::Proxy { .. } = cur_el.kind {
                        // handled if reassigned during revive
                    } else if i < cur_el.elements.len() {
                        v_obj.elements[i] = new_el;
                    }
                }
            }
        } else {
            let keys: Vec<String> = vm
                .realm
                .shapes
                .get(v_obj.shape)
                .slot_order
                .iter()
                .map(|&a| vm.realm.atoms.get(a).to_string())
                .collect();
            for k in keys {
                let new_el = json_revive(vm, reviver, val, &k)?;
                let atom = vm.realm.atoms.intern(&k);
                let configurable = vm
                    .realm
                    .shapes
                    .lookup(v_obj.shape, atom)
                    .is_none_or(|(_, a)| a.contains(PropAttrs::CONFIGURABLE));
                if new_el.is_undefined() {
                    if configurable
                        && let Some((ns, slot)) = vm.realm.shapes.remove_prop(v_obj.shape, atom)
                    {
                        v_obj.shape = ns;
                        if slot < v_obj.slots.len() {
                            v_obj.slots.remove(slot);
                        }
                    }
                } else if configurable || v_obj.extensible {
                    vm.realm.set_prop_on(v_obj, &k, new_el);
                }
            }
        }
    }
    vm.call_value(reviver, holder, &[key_val, val])
}

fn json_parse_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let src = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let mut p = JsonParser {
        bytes: src.as_bytes(),
        pos: 0,
    };
    let val = p.parse_value(vm).map_err(|e| vm.make_syntax_error(&e))?;
    p.skip_ws();
    if p.pos < p.bytes.len() {
        return Err(vm.make_syntax_error("Unexpected trailing characters in JSON"));
    }
    if let Some(&reviver) = args.get(1)
        && is_callable(reviver)
    {
        let root = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        vm.realm.set_prop_on(root, "", val);
        return json_revive(vm, reviver, root.as_value(), "");
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self, vm: &mut Vm) -> Result<Value, String> {
        self.skip_ws();
        let &b = self.bytes.get(self.pos).ok_or_else(|| String::from("SyntaxError: Unexpected end of JSON"))?;
        match b {
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(Value::NULL)
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Ok(Value::TRUE)
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Ok(Value::FALSE)
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b'"' => {
                let s = self.parse_string()?;
                Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
            }
            b'[' => {
                self.pos += 1;
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                    return Ok(arr.as_value());
                }
                loop {
                    let elem = self.parse_value(vm)?;
                    arr.elements.push(elem);
                    self.skip_ws();
                    match self.bytes.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b']') => {
                            self.pos += 1;
                            return Ok(arr.as_value());
                        }
                        _ => return Err(String::from("SyntaxError: Expected ',' or ']' in JSON array")),
                    }
                }
            }
            b'{' => {
                self.pos += 1;
                let obj = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
                );
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    return Ok(obj.as_value());
                }
                loop {
                    self.skip_ws();
                    let key = self.parse_string()?;
                    self.skip_ws();
                    if self.bytes.get(self.pos) != Some(&b':') {
                        return Err(String::from("SyntaxError: Expected ':' in JSON object"));
                    }
                    self.pos += 1;
                    let val = self.parse_value(vm)?;
                    vm.realm.set_prop_on(obj, &key, val);
                    self.skip_ws();
                    match self.bytes.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b'}') => {
                            self.pos += 1;
                            return Ok(obj.as_value());
                        }
                        _ => return Err(String::from("SyntaxError: Expected ',' or '}' in JSON object")),
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = self.pos;
                if self.bytes[self.pos] == b'-' {
                    self.pos += 1;
                }
                if self.bytes.get(self.pos) == Some(&b'0')
                    && self.bytes.get(self.pos + 1).is_some_and(|c| c.is_ascii_digit())
                {
                    return Err(String::from("SyntaxError: Leading zero in JSON number"));
                }
                while self.pos < self.bytes.len() {
                    let c = self.bytes[self.pos];
                    if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E') {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let s = core::str::from_utf8(&self.bytes[start..self.pos])
                    .map_err(|_| String::from("SyntaxError: Invalid UTF-8 in number"))?;
                if s.ends_with('.') || s.ends_with('e') || s.ends_with('E') || s.ends_with('+') || s.ends_with('-') {
                    return Err(String::from("SyntaxError: Invalid number in JSON"));
                }
                let n = s.parse::<f64>().map_err(|_| String::from("SyntaxError: Invalid number in JSON"))?;
                Ok(Value::from_f64(n))
            }
            _ => Err(String::from("SyntaxError: Unexpected character in JSON")),
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bytes.get(self.pos) != Some(&b'"') {
            return Err(String::from("SyntaxError: Expected '\"' in JSON"));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or_else(|| String::from("SyntaxError: Unterminated escape"))?;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\x08'),
                    b'f' => out.push('\x0c'),
                    b'u' => {
                        let hex = core::str::from_utf8(
                            self.bytes.get(self.pos + 1..self.pos + 5).ok_or_else(|| String::from("SyntaxError: Bad \\u escape"))?,
                        )
                        .map_err(|_| String::from("SyntaxError: Bad \\u escape"))?;
                        let code = u32::from_str_radix(hex, 16).map_err(|_| String::from("SyntaxError: Bad \\u hex"))?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                        self.pos += 4;
                    }
                    other => return Err(format!("SyntaxError: Bad escape \\{}", other as char)),
                }
                self.pos += 1;
            } else {
                if b < 0x20 {
                    return Err(String::from("SyntaxError: Unescaped control character in JSON string"));
                }
                let s = core::str::from_utf8(&self.bytes[self.pos..]).map_err(|_| String::from("SyntaxError: Invalid UTF-8"))?;
                let ch = s.chars().next().unwrap();
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(String::from("SyntaxError: Unterminated JSON string"))
    }
}

// --- Promise ---

fn promise_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let executor = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (pid, p_val) = vm.create_promise();
    let res_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, a| {
        vm.settle_promise(pid, true, a.first().copied().unwrap_or(Value::UNDEFINED));
        Ok(Value::UNDEFINED)
    });
    let rej_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, a| {
        vm.settle_promise(pid, false, a.first().copied().unwrap_or(Value::UNDEFINED));
        Ok(Value::UNDEFINED)
    });
    if let Err(err) = vm.call_value(executor, Value::UNDEFINED, &[res_fn.as_value(), rej_fn.as_value()]) {
        vm.settle_promise(pid, false, err);
    }
    Ok(p_val)
}

fn promise_then(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Promise.prototype.then called on non-Promise"));
    };
    let ObjectKind::Promise(pid) = obj.kind else {
        return Err(vm.make_type_error("Promise.prototype.then called on non-Promise"));
    };
    let on_fulfilled = args.first().copied().unwrap_or(Value::UNDEFINED);
    let on_rejected = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let (child_pid, child_val) = vm.create_promise();

    let state = vm.realm.promises[pid as usize].state.clone();
    match state {
        PromiseState::Pending => {
            vm.realm.promises[pid as usize].reactions.push(PromiseReaction {
                on_fulfilled,
                on_rejected,
                child_promise: child_pid,
            });
        }
        PromiseState::Fulfilled(v) => {
            if on_fulfilled.is_nullish() {
                vm.settle_promise(child_pid, true, v);
            } else {
                vm.realm.jobs.enqueue(Job {
                    callback: on_fulfilled,
                    this_arg: Value::UNDEFINED,
                    args: alloc::vec![v],
                    resolve_promise: Some(child_pid),
                });
            }
        }
        PromiseState::Rejected(e) => {
            if on_rejected.is_nullish() {
                vm.settle_promise(child_pid, false, e);
            } else {
                vm.realm.jobs.enqueue(Job {
                    callback: on_rejected,
                    this_arg: Value::UNDEFINED,
                    args: alloc::vec![e],
                    resolve_promise: Some(child_pid),
                });
            }
        }
    }
    Ok(child_val)
}

fn promise_catch(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let on_rejected = args.first().copied().unwrap_or(Value::UNDEFINED);
    promise_then(vm, this, &[Value::UNDEFINED, on_rejected])
}

fn promise_finally(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    promise_then(vm, this, &[cb, cb])
}

fn promise_resolve_static(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(obj) = v.as_object()
        && matches!(obj.kind, ObjectKind::Promise(_))
    {
        return Ok(v);
    }
    let (pid, p_val) = vm.create_promise();
    vm.settle_promise(pid, true, v);
    Ok(p_val)
}

fn promise_reject_static(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let e = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (pid, p_val) = vm.create_promise();
    vm.settle_promise(pid, false, e);
    Ok(p_val)
}

fn collect_iterable(vm: &mut Vm, iterable: Value) -> Result<Vec<Value>, Value> {
    if let Some(s) = iterable.as_string() {
        let mut out = Vec::new();
        for ch in s.to_rust_string().chars() {
            let mut buf = [0u8; 4];
            let cs = ch.encode_utf8(&mut buf);
            out.push(JsString::from_str_alloc(&mut vm.heap, cs).as_value());
        }
        return Ok(out);
    }
    let Some(obj) = iterable.as_object() else {
        return Err(vm.make_type_error("Value is not iterable"));
    };
    // Check custom [Symbol.iterator] first if present
    let sym_ctor_atom = vm.realm.atoms.intern("Symbol");
    let iter_atom = vm.realm.atoms.intern("iterator");
    if let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_ctor_atom).and_then(|v| v.as_object())
        && let Some(sym_iter) = vm.realm.get_prop_on(sym_ctor, iter_atom).and_then(|v| v.as_symbol())
    {
        let mut cur = Some(obj);
        while let Some(o) = cur {
            if let Some(&iter_fn) = o.symbol_props.get(&sym_iter)
                && is_callable(iter_fn)
            {
                let iter_obj = vm.call_value(iter_fn, iterable, &[])?;
                let Some(io) = iter_obj.as_object() else {
                    return Err(vm.make_type_error("Iterator result is not an object"));
                };
                let next_atom = vm.realm.atoms.intern("next");
                let done_atom = vm.realm.atoms.intern("done");
                let val_atom = vm.realm.atoms.intern("value");
                let mut out = Vec::new();
                for _ in 0..100_000 {
                    let next_fn = get_desc_prop(vm, io, next_atom)?.unwrap_or(Value::UNDEFINED);
                    if !is_callable(next_fn) {
                        return Err(vm.make_type_error("Iterator.next is not a function"));
                    }
                    let step = vm.call_value(next_fn, iter_obj, &[])?;
                    let Some(so) = step.as_object() else {
                        return Err(vm.make_type_error("Iterator result is not an object"));
                    };
                    if get_desc_prop(vm, so, done_atom)?.unwrap_or(Value::FALSE).to_boolean() {
                        break;
                    }
                    out.push(get_desc_prop(vm, so, val_atom)?.unwrap_or(Value::UNDEFINED));
                }
                return Ok(out);
            }
            cur = o.prototype;
        }
    }
    match obj.kind {
        ObjectKind::Array => Ok(obj.elements.clone()),
        ObjectKind::Set(id) => Ok(vm.realm.sets.get(id as usize).cloned().unwrap_or_default()),
        ObjectKind::Generator(_) => {
            let mut out = Vec::new();
            let done_atom = vm.realm.atoms.intern("done");
            let val_atom = vm.realm.atoms.intern("value");
            for _ in 0..100_000 {
                let step = generator_next_fn(vm, iterable, &[])?;
                let Some(so) = step.as_object() else { break; };
                if get_desc_prop(vm, so, done_atom)?.unwrap_or(Value::FALSE).to_boolean() {
                    break;
                }
                out.push(get_desc_prop(vm, so, val_atom)?.unwrap_or(Value::UNDEFINED));
            }
            Ok(out)
        }
        _ => Err(vm.make_type_error("Value is not iterable")),
    }
}

fn new_promise_capability(vm: &mut Vm, ctor: Value) -> Result<(Value, Value, Value), Value> {
    if !is_callable(ctor) {
        return Err(vm.make_type_error("Promise constructor is not a function"));
    }
    let resolve_cell = alloc::rc::Rc::new(core::cell::RefCell::new(Value::UNDEFINED));
    let reject_cell = alloc::rc::Rc::new(core::cell::RefCell::new(Value::UNDEFINED));
    let r1 = resolve_cell.clone();
    let r2 = reject_cell.clone();
    let executor = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
        if !r1.borrow().is_undefined() || !r2.borrow().is_undefined() {
            return Err(vm.make_type_error("Promise executor already invoked"));
        }
        *r1.borrow_mut() = args.first().copied().unwrap_or(Value::UNDEFINED);
        *r2.borrow_mut() = args.get(1).copied().unwrap_or(Value::UNDEFINED);
        Ok(Value::UNDEFINED)
    });
    let promise = vm.construct_value(ctor, &[executor.as_value()])?;
    let res_fn = *resolve_cell.borrow();
    let rej_fn = *reject_cell.borrow();
    if !is_callable(res_fn) || !is_callable(rej_fn) {
        return Err(vm.make_type_error("Promise resolve or reject function is not callable"));
    }
    Ok((promise, res_fn, rej_fn))
}

fn promise_all_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let mut results = Vec::with_capacity(items.len());
    for item in items {
        if let Some(o) = item.as_object()
            && let ObjectKind::Promise(ipid) = o.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(v)) => results.push(v),
                Some(PromiseState::Rejected(e)) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
                _ => results.push(Value::UNDEFINED),
            }
        } else {
            results.push(item);
        }
    }
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    out.elements = results;
    if let Err(e) = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]) {
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
    }
    Ok(p_val)
}

fn promise_race_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_callable(this) {
        return Err(vm.make_type_error("Promise.race called on non-constructor"));
    }
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (pid, p_val) = vm.create_promise();
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => {
            vm.settle_promise(pid, false, e);
            return Ok(p_val);
        }
    };
    for item in items {
        if let Some(o) = item.as_object()
            && let ObjectKind::Promise(ipid) = o.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(v)) => {
                    vm.settle_promise(pid, true, v);
                    return Ok(p_val);
                }
                Some(PromiseState::Rejected(e)) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
                _ => {}
            }
        } else {
            vm.settle_promise(pid, true, item);
            return Ok(p_val);
        }
    }
    Ok(p_val)
}

// --- RegExp ---

fn regexp_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let pat = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    let flags = args.get(1).filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_default();
    let re = CompiledRegExp::compile(&pat, &flags).map_err(|e| vm.make_syntax_error(&e))?;
    let id = vm.realm.regexps.len() as u32;
    vm.realm.regexps.push(re);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.regexp_proto), ObjectKind::RegExp(id)),
    );
    Ok(obj.as_value())
}

fn regexp_test(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.test called on non-RegExp"));
    };
    let ObjectKind::RegExp(id) = obj.kind else {
        return Err(vm.make_type_error("RegExp.prototype.test called on non-RegExp"));
    };
    let input = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let matched = vm.realm.regexps.get_mut(id as usize).is_some_and(|re| re.test(&input));
    Ok(Value::from_bool(matched))
}

fn regexp_exec(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.exec called on non-RegExp"));
    };
    let ObjectKind::RegExp(id) = obj.kind else {
        return Err(vm.make_type_error("RegExp.prototype.exec called on non-RegExp"));
    };
    let input = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    regexp_exec_on_str(vm, id, &input)
}

fn regexp_exec_on_str(vm: &mut Vm, id: u32, input: &str) -> Result<Value, Value> {
    let (start, end, groups, group_names) = {
        let Some(re) = vm.realm.regexps.get_mut(id as usize) else {
            return Ok(Value::NULL);
        };
        let Some((s, e, g)) = re.exec(input) else {
            return Ok(Value::NULL);
        };
        (s, e, g, re.group_names.clone())
    };
    let chars: Vec<char> = input.chars().collect();
    let full: String = chars[start..end].iter().collect();
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &full).as_value());
    let has_named = group_names.iter().any(|n| n.is_some());
    let groups_obj = if has_named {
        Some(vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        ))
    } else {
        None
    };
    for (i, g) in groups.into_iter().enumerate() {
        let val = match g {
            Some(s) => JsString::from_str_alloc(&mut vm.heap, &s).as_value(),
            None => Value::UNDEFINED,
        };
        arr.elements.push(val);
        if let (Some(go), Some(Some(gname))) = (groups_obj, group_names.get(i)) {
            vm.realm.set_prop_on(go, gname, val);
        }
    }
    if let Some(go) = groups_obj {
        vm.realm.set_prop_on(arr, "groups", go.as_value());
    } else {
        vm.realm.set_prop_on(arr, "groups", Value::UNDEFINED);
    }
    vm.realm.set_prop_on(arr, "index", Value::from_i32(start as i32));
    let inp = JsString::from_str_alloc(&mut vm.heap, input).as_value();
    vm.realm.set_prop_on(arr, "input", inp);
    Ok(arr.as_value())
}

// --- Map / Set / WeakMap / WeakSet ---

fn map_ctor_fn(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.maps.len() as u32;
    vm.realm.maps.push(Vec::new());
    vm.realm.map_buckets.push(hashbrown::HashMap::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.map_proto), ObjectKind::Map(id)),
    );
    Ok(obj.as_value())
}

fn value_hash(v: Value) -> u64 {
    if let Some(i) = v.as_i32() {
        return (i as f64).to_bits();
    }
    if let Some(f) = v.as_f64() {
        return if f == 0.0 { 0 } else { f.to_bits() };
    }
    if let Some(s) = v.as_string() {
        let mut h = 0xcbf29ce484222325u64;
        for b in s.to_rust_string().as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        return h;
    }
    if let Some(bi) = v.as_bigint() {
        return (bi.0 as u64) ^ ((bi.0 >> 64) as u64);
    }
    v.raw_bits()
}

fn same_value_zero(a: Value, b: Value) -> bool {
    if a.raw_bits() == b.raw_bits() {
        return true;
    }
    if let (Some(ia), Some(ib)) = (a.as_i32(), b.as_i32()) {
        return ia == ib;
    }
    if let (Some(na), Some(nb)) = (a.as_f64(), b.as_f64()) {
        return (na.is_nan() && nb.is_nan()) || na == nb;
    }
    if let (Some(sa), Some(sb)) = (a.as_string(), b.as_string()) {
        return sa.to_rust_string() == sb.to_rust_string();
    }
    if let (Some(ba), Some(bb)) = (a.as_bigint(), b.as_bigint()) {
        return ba.0 == bb.0;
    }
    false
}

fn map_set(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let v = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &mut vm.realm.maps[idx];
    let buckets = &mut vm.realm.map_buckets[idx];
    if let Some(list) = buckets.get(&h) {
        for &pos in list {
            if same_value_zero(m[pos].0, k) {
                m[pos].1 = v;
                return Ok(this);
            }
        }
    }
    let pos = m.len();
    m.push((k, v));
    buckets.entry(h).or_default().push(pos);
    Ok(this)
}

fn map_get(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &vm.realm.maps[idx];
    if let Some(list) = vm.realm.map_buckets[idx].get(&h) {
        for &pos in list {
            if same_value_zero(m[pos].0, k) {
                return Ok(m[pos].1);
            }
        }
    }
    Ok(Value::UNDEFINED)
}

fn map_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &vm.realm.maps[idx];
    if let Some(list) = vm.realm.map_buckets[idx].get(&h) {
        for &pos in list {
            if same_value_zero(m[pos].0, k) {
                return Ok(Value::TRUE);
            }
        }
    }
    Ok(Value::FALSE)
}

fn map_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &mut vm.realm.maps[idx];
    let buckets = &mut vm.realm.map_buckets[idx];
    let found = buckets
        .get(&h)
        .and_then(|list| list.iter().copied().find(|&pos| same_value_zero(m[pos].0, k)));
    if let Some(pos) = found {
        let last = m.len() - 1;
        m.swap_remove(pos);
        if let Some(list) = buckets.get_mut(&h) {
            list.retain(|&p| p != pos);
        }
        if pos != last {
            let moved_h = value_hash(m[pos].0);
            if let Some(list) = buckets.get_mut(&moved_h) {
                for p in list.iter_mut() {
                    if *p == last {
                        *p = pos;
                    }
                }
            }
        }
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

fn map_clear(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = this.as_object()
        && let ObjectKind::Map(id) = obj.kind
    {
        vm.realm.maps[id as usize].clear();
        vm.realm.map_buckets[id as usize].clear();
    }
    Ok(Value::UNDEFINED)
}

fn set_ctor_fn(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.sets.len() as u32;
    vm.realm.sets.push(Vec::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.set_proto), ObjectKind::Set(id)),
    );
    Ok(obj.as_value())
}

fn set_add(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let s = &mut vm.realm.sets[id as usize];
    if !s.iter().any(|ev| same_value_zero(*ev, v)) {
        s.push(v);
    }
    Ok(this)
}

fn set_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.realm.sets[id as usize].iter().any(|ev| same_value_zero(*ev, v))))
}

fn set_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let s = &mut vm.realm.sets[id as usize];
    if let Some(pos) = s.iter().position(|ev| same_value_zero(*ev, v)) {
        s.remove(pos);
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

fn set_clear(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = this.as_object()
        && let ObjectKind::Set(id) = obj.kind
    {
        vm.realm.sets[id as usize].clear();
    }
    Ok(Value::UNDEFINED)
}

fn weakmap_ctor_fn(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.weak_maps.len() as u32;
    vm.realm.weak_maps.push(Vec::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.weakmap_proto), ObjectKind::WeakMap(id)),
    );
    Ok(obj.as_value())
}

fn weakmap_set(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !k.is_object() {
        return Err(vm.make_type_error("Invalid value used as weak map key"));
    }
    let v = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let wm = &mut vm.realm.weak_maps[id as usize];
    if let Some(e) = wm.iter_mut().find(|(ek, _)| *ek == k.raw_bits()) {
        e.1 = v;
    } else {
        wm.push((k.raw_bits(), v));
    }
    Ok(this)
}

fn weakmap_get(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(vm.realm.weak_maps[id as usize].iter().find(|(ek, _)| *ek == k.raw_bits()).map_or(Value::UNDEFINED, |&(_, v)| v))
}

fn weakmap_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.realm.weak_maps[id as usize].iter().any(|(ek, _)| *ek == k.raw_bits())))
}

fn weakmap_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let wm = &mut vm.realm.weak_maps[id as usize];
    if let Some(pos) = wm.iter().position(|(ek, _)| *ek == k.raw_bits()) {
        wm.remove(pos);
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

fn weakset_ctor_fn(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.weak_sets.len() as u32;
    vm.realm.weak_sets.push(Vec::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.weakset_proto), ObjectKind::WeakSet(id)),
    );
    Ok(obj.as_value())
}

fn weakset_add(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakSet")); };
    let ObjectKind::WeakSet(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakSet")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !k.is_object() {
        return Err(vm.make_type_error("Invalid value used in weak set"));
    }
    let ws = &mut vm.realm.weak_sets[id as usize];
    if !ws.contains(&k.raw_bits()) {
        ws.push(k.raw_bits());
    }
    Ok(this)
}

fn weakset_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakSet")); };
    let ObjectKind::WeakSet(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakSet")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.realm.weak_sets[id as usize].contains(&k.raw_bits())))
}

fn weakset_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakSet")); };
    let ObjectKind::WeakSet(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakSet")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let ws = &mut vm.realm.weak_sets[id as usize];
    if let Some(pos) = ws.iter().position(|x| *x == k.raw_bits()) {
        ws.remove(pos);
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

// --- Proxy & Reflect ---

fn proxy_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let handler = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() || !handler.is_object() {
        return Err(vm.make_type_error("Cannot create proxy with a non-object as target or handler"));
    }
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.object_proto),
            ObjectKind::Proxy { target, handler },
        ),
    );
    Ok(obj.as_value())
}

fn reflect_get(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let atom = vm.realm.atoms.intern(&key);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.get called on non-object"));
    };
    Ok(vm.realm.get_prop_on(obj, atom).unwrap_or(Value::UNDEFINED))
}

fn reflect_set(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let val = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.set called on non-object"));
    };
    vm.realm.set_prop_on(obj, &key, val);
    Ok(Value::TRUE)
}

fn reflect_has(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let atom = vm.realm.atoms.intern(&key);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.has called on non-object"));
    };
    Ok(Value::from_bool(vm.realm.get_prop_on(obj, atom).is_some()))
}

fn reflect_apply(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let arg_list = args
        .get(2)
        .and_then(|v| v.as_object())
        .map(|o| o.elements.clone())
        .unwrap_or_default();
    vm.call_value(target, this_arg, &arg_list)
}

fn reflect_own_keys(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        let shape = vm.realm.shapes.get(obj.shape);
        let mut indices: Vec<(u32, String)> = Vec::new();
        let mut strings: Vec<String> = Vec::new();
        for &atom in &shape.slot_order {
            let s = vm.realm.atoms.get(atom).to_string();
            if let Ok(idx) = s.parse::<u32>()
                && idx < u32::MAX
                && idx.to_string() == s
            {
                indices.push((idx, s));
            } else {
                strings.push(s);
            }
        }
        indices.sort_by_key(|(idx, _)| *idx);
        for (_, s) in indices {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
        for s in strings {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
        for &sid in obj.symbol_props.keys() {
            arr.elements.push(Value::from_symbol(sid));
        }
    }
    Ok(arr.as_value())
}

// --- Symbol & BigInt ---

fn symbol_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let desc = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v));
    Ok(vm.realm.alloc_symbol(desc.as_deref()))
}

fn symbol_for_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let key = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    if let Some(&id) = vm.realm.symbol_registry.get(&key) {
        return Ok(Value::from_symbol(id));
    }
    let val = vm.realm.alloc_symbol(Some(&key));
    if let Some(id) = val.as_symbol() {
        vm.realm.symbol_registry.insert(key, id);
    }
    Ok(val)
}

fn symbol_key_for_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(sym) = args.first().and_then(|v| v.as_symbol()) else {
        return Err(vm.make_type_error("Symbol.keyFor requires a Symbol"));
    };
    for (k, &id) in &vm.realm.symbol_registry {
        if id == sym {
            return Ok(JsString::from_str_alloc(&mut vm.heap, k).as_value());
        }
    }
    Ok(Value::UNDEFINED)
}

fn bigint_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut v = args.first().copied().unwrap_or(Value::UNDEFINED);
    if v.is_object() {
        v = vm.to_primitive(v, false)?;
    }
    let n = if let Some(bi) = v.as_bigint() {
        bi.0
    } else if let Some(i) = v.as_i32() {
        i128::from(i)
    } else if let Some(f) = v.as_f64() {
        if f.is_nan() || f.is_infinite() || f.fract() != 0.0 {
            return Err(vm.make_range_error("The number cannot be converted to a BigInt because it is not an integer"));
        }
        f as i128
    } else if let Some(b) = v.as_bool() {
        i128::from(b)
    } else if v.is_nullish() || v.is_symbol() {
        return Err(vm.make_type_error("Cannot convert null, undefined, or Symbol to a BigInt"));
    } else {
        let s = vm.format_value(v);
        let trimmed = s.trim();
        if trimmed.is_empty() {
            0
        } else if let Some(rest) = trimmed.strip_prefix("0b").or_else(|| trimmed.strip_prefix("0B")) {
            i128::from_str_radix(rest, 2).map_err(|_| vm.make_syntax_error("Cannot convert to BigInt"))?
        } else if let Some(rest) = trimmed.strip_prefix("0o").or_else(|| trimmed.strip_prefix("0O")) {
            i128::from_str_radix(rest, 8).map_err(|_| vm.make_syntax_error("Cannot convert to BigInt"))?
        } else if let Some(rest) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
            i128::from_str_radix(rest, 16).map_err(|_| vm.make_syntax_error("Cannot convert to BigInt"))?
        } else {
            trimmed.parse::<i128>().map_err(|_| vm.make_syntax_error("Cannot convert to BigInt"))?
        }
    };
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(n)).as_value())
}

// --- Date & Intl ---

fn to_number_checked(vm: &mut Vm, v: Value) -> Result<f64, Value> {
    let prim = if v.is_object() { vm.to_primitive(v, false)? } else { v };
    Ok(vm.to_number(prim))
}

fn date_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ms = if args.is_empty() {
        1_700_000_000_000.0
    } else if args.len() == 1 {
        let arg = args[0];
        if arg.is_undefined() {
            1_700_000_000_000.0
        } else {
            let prim = if arg.is_object() { vm.to_primitive(arg, false)? } else { arg };
            vm.to_number(prim)
        }
    } else {
        let utc_v = date_utc_fn(vm, Value::UNDEFINED, args)?;
        utc_v.as_f64().or_else(|| utc_v.as_i32().map(|i| i as f64)).unwrap_or(f64::NAN)
    };
    if this.as_object().is_none() || this == vm.realm.global.as_value() {
        let d = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.date_proto), ObjectKind::Date(ms)),
        );
        return date_to_iso_string(vm, d.as_value(), &[]);
    }
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.date_proto), ObjectKind::Date(ms)),
    );
    Ok(obj.as_value())
}

fn date_now_fn(_vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(1_700_000_000_000.0))
}

fn date_get_time(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = this.as_object()
        && let ObjectKind::Date(ms) = obj.kind
    {
        return Ok(Value::from_f64(ms));
    }
    Err(vm.make_type_error("Date.prototype.getTime called on non-Date"))
}

fn date_to_iso_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = this.as_object()
        && let ObjectKind::Date(ms) = obj.kind
    {
        let secs = (ms / 1000.0) as i64;
        let millis = (ms as i64).rem_euclid(1000);
        let days = secs.div_euclid(86_400);
        let tod = secs.rem_euclid(86_400);
        let h = tod / 3600;
        let m = (tod % 3600) / 60;
        let s = tod % 60;
        // Civil date from Unix days (Howard Hinnant's algorithm)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let mo = if mp < 10 { mp + 3 } else { mp - 9 };
        let yr = y + i64::from(mo <= 2);
        let iso = format!("{yr:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}.{millis:03}Z");
        return Ok(JsString::from_str_alloc(&mut vm.heap, &iso).as_value());
    }
    Err(vm.make_type_error("Date.prototype.toISOString called on non-Date"))
}

fn intl_supported_locales_of(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    Ok(arr.as_value())
}

fn intl_get_canonical_locales(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(arg) = args.first().copied() && !arg.is_undefined() {
        if arg.is_string() {
            arr.elements.push(arg);
        } else if let Some(o) = arg.as_object() {
            arr.elements.extend_from_slice(&o.elements);
        }
    }
    Ok(arr.as_value())
}

fn intl_supported_values_of(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    Ok(arr.as_value())
}

fn intl_collator_ctor(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let cmp = vm.realm.register_native_fn(&mut vm.heap, intl_collator_compare, "compare", 2).as_value();
    let ro = vm.realm.register_native_fn(&mut vm.heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    vm.realm.set_prop_on(obj, "compare", cmp);
    vm.realm.set_prop_on(obj, "resolvedOptions", ro);
    Ok(obj.as_value())
}

fn intl_collator_compare(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let b = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let ord = match a.cmp(&b) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    };
    Ok(Value::from_i32(ord))
}

fn intl_plural_rules_ctor(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let sel = vm.realm.register_native_fn(&mut vm.heap, intl_plural_select, "select", 1).as_value();
    let ro = vm.realm.register_native_fn(&mut vm.heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    vm.realm.set_prop_on(obj, "select", sel);
    vm.realm.set_prop_on(obj, "resolvedOptions", ro);
    Ok(obj.as_value())
}

fn intl_plural_select(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let tag = if n == 1.0 { "one" } else { "other" };
    Ok(JsString::from_str_alloc(&mut vm.heap, tag).as_value())
}

fn intl_locale_ctor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let tag = args.first().map(|&v| vm.format_value(v)).unwrap_or_else(|| "und".into());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let base = JsString::from_str_alloc(&mut vm.heap, &tag).as_value();
    vm.realm.set_prop_on(obj, "baseName", base);
    let lang = JsString::from_str_alloc(&mut vm.heap, tag.split('-').next().unwrap_or("und")).as_value();
    vm.realm.set_prop_on(obj, "language", lang);
    Ok(obj.as_value())
}

fn intl_resolved_options(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let loc = JsString::from_str_alloc(&mut vm.heap, "en-US").as_value();
    vm.realm.set_prop_on(obj, "locale", loc);
    Ok(obj.as_value())
}

fn intl_number_format_ctor(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let fmt = vm.realm.register_native(&mut vm.heap, intl_number_format_fn).as_value();
    vm.realm.set_prop_on(obj, "format", fmt);
    Ok(obj.as_value())
}

fn intl_number_format_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    if !n.is_finite() {
        let s = if n.is_nan() {
            "NaN"
        } else if n.is_sign_positive() {
            "∞"
        } else {
            "-∞"
        };
        return Ok(JsString::from_str_alloc(&mut vm.heap, s).as_value());
    }
    let neg = n.is_sign_negative();
    let abs_n = n.abs();
    let raw = format!("{abs_n}");
    let (int_part, frac_part) = match raw.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (raw.as_str(), None),
    };
    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3 + 2);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let int_fmt: String = grouped.chars().rev().collect();
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&int_fmt);
    if let Some(frac) = frac_part {
        out.push('.');
        out.push_str(frac);
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn intl_date_format_ctor(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let fmt = vm.realm.register_native(&mut vm.heap, intl_date_format_fn).as_value();
    vm.realm.set_prop_on(obj, "format", fmt);
    Ok(obj.as_value())
}

fn intl_date_format_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(obj) = arg.as_object()
        && matches!(obj.kind, ObjectKind::Date(_))
    {
        return date_to_iso_string(vm, arg, &[]);
    }
    let ms = vm.to_number(arg);
    let d = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.date_proto), ObjectKind::Date(ms)),
    );
    date_to_iso_string(vm, d.as_value(), &[])
}

// --- Additional ES / WebIDL Prototype Methods ---

fn function_call(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    vm.call_value(this, this_arg, rest)
}

fn function_apply(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let call_args: Vec<Value> = args
        .get(1)
        .and_then(|v| v.as_object())
        .map(|o| o.elements.clone())
        .unwrap_or_default();
    vm.call_value(this, this_arg, &call_args)
}

fn function_bind(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.function_proto),
            ObjectKind::BoundFunction { target: this, this_arg },
        ),
    );
    Ok(obj.as_value())
}

fn object_create(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let proto_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let proto = if proto_arg.is_null() {
        None
    } else if let Some(p) = proto_arg.as_object() {
        Some(p)
    } else {
        return Err(vm.make_type_error("Object prototype may only be an Object or null"));
    };
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), proto, ObjectKind::Ordinary),
    );
    if let Some(&props) = args.get(1)
        && !props.is_undefined()
    {
        object_define_properties(vm, Value::UNDEFINED, &[obj.as_value(), props])?;
    }
    Ok(obj.as_value())
}

fn object_get_proto(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let proto = args
        .first()
        .and_then(|v| v.as_object())
        .and_then(|o| o.prototype)
        .map_or(Value::NULL, |p| p.as_value());
    Ok(proto)
}

fn object_set_proto(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(mut obj) = target.as_object() {
        obj.prototype = args.get(1).and_then(|v| v.as_object());
    }
    Ok(target)
}

fn is_callable(v: Value) -> bool {
    v.as_object().is_some_and(|o| {
        matches!(
            o.kind,
            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } | ObjectKind::Proxy { .. }
        )
    })
}

fn get_desc_prop(vm: &mut Vm, desc: GcPtr<JsObject>, atom: crate::string::AtomId) -> Result<Option<Value>, Value> {
    let mut cur = Some(desc);
    while let Some(o) = cur {
        if let Some(&(getter, _)) = o.accessors.get(&atom) {
            if getter.is_undefined() {
                return Ok(Some(Value::UNDEFINED));
            }
            return vm.call_value(getter, desc.as_value(), &[]).map(Some);
        }
        if let Some((slot, _)) = vm.realm.shapes.lookup(o.shape, atom) {
            return Ok(Some(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED)));
        }
        cur = o.prototype;
    }
    Ok(None)
}

fn define_property_from_desc(vm: &mut Vm, obj: GcPtr<JsObject>, key: &str, desc: GcPtr<JsObject>) -> Result<(), Value> {
    let get_atom = vm.realm.atoms.intern("get");
    let set_atom = vm.realm.atoms.intern("set");
    let val_atom = vm.realm.atoms.intern("value");
    let w_atom = vm.realm.atoms.intern("writable");
    let e_atom = vm.realm.atoms.intern("enumerable");
    let c_atom = vm.realm.atoms.intern("configurable");

    let getter = get_desc_prop(vm, desc, get_atom)?;
    let setter = get_desc_prop(vm, desc, set_atom)?;
    let has_get = getter.is_some();
    let has_set = setter.is_some();
    let value_opt = get_desc_prop(vm, desc, val_atom)?;
    let writable_opt = get_desc_prop(vm, desc, w_atom)?;
    let enum_opt = get_desc_prop(vm, desc, e_atom)?;
    let conf_opt = get_desc_prop(vm, desc, c_atom)?;

    if let Some(g) = getter && !g.is_undefined() && !is_callable(g) {
        return Err(vm.make_type_error("Getter must be a function"));
    }
    if let Some(s) = setter && !s.is_undefined() && !is_callable(s) {
        return Err(vm.make_type_error("Setter must be a function"));
    }
    if (has_get || has_set) && (value_opt.is_some() || writable_opt.is_some()) {
        return Err(vm.make_type_error("Invalid property descriptor. Cannot both specify accessors and a value or writable attribute"));
    }

    let atom = vm.realm.atoms.intern(key);
    let existing = vm.realm.shapes.lookup(obj.shape, atom);
    let is_existing = existing.is_some() || obj.accessors.contains_key(&atom);
    if !is_existing && !obj.extensible {
        return Err(vm.make_type_error("Cannot define property on non-extensible object"));
    }
    if let Some((slot, ex_attrs)) = existing {
        if !ex_attrs.contains(PropAttrs::CONFIGURABLE) {
            if let Some(c) = conf_opt && c.to_boolean() {
                return Err(vm.make_type_error("Cannot redefine non-configurable property"));
            }
            if let Some(e) = enum_opt && e.to_boolean() != ex_attrs.contains(PropAttrs::ENUMERABLE) {
                return Err(vm.make_type_error("Cannot redefine non-configurable property"));
            }
            let was_acc = obj.accessors.contains_key(&atom);
            if (has_get || has_set) != was_acc && (has_get || has_set || value_opt.is_some() || writable_opt.is_some()) {
                return Err(vm.make_type_error("Cannot redefine non-configurable property"));
            }
            if !was_acc && !ex_attrs.contains(PropAttrs::WRITABLE) {
                if let Some(w) = writable_opt && w.to_boolean() {
                    return Err(vm.make_type_error("Cannot redefine non-configurable property"));
                }
                if let Some(new_v) = value_opt {
                    let old_v = obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
                    if !same_value_zero(new_v, old_v) {
                        return Err(vm.make_type_error("Cannot redefine non-configurable property"));
                    }
                }
            }
        }
    }
    let existing_attrs = existing.map(|(_, a)| a);
    let mut attrs = existing_attrs.unwrap_or(PropAttrs::empty());
    if let Some(e) = enum_opt {
        attrs.set(PropAttrs::ENUMERABLE, e.to_boolean());
    }
    if let Some(c) = conf_opt {
        attrs.set(PropAttrs::CONFIGURABLE, c.to_boolean());
    }

    if has_get || has_set {
        vm.realm.define_accessor_on(
            obj,
            key,
            getter.unwrap_or(Value::UNDEFINED),
            setter.unwrap_or(Value::UNDEFINED),
        );
        vm.realm.define_prop_with_attrs(obj, key, None, attrs);
    } else {
        if let Some(w) = writable_opt {
            attrs.set(PropAttrs::WRITABLE, w.to_boolean());
        }
        let val = value_opt.or_else(|| {
            if existing_attrs.is_none() {
                Some(Value::UNDEFINED)
            } else {
                None
            }
        });
        vm.realm.define_prop_with_attrs(obj, key, val, attrs);
    }
    Ok(())
}

fn object_define_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Object.defineProperty called on non-object"));
    };
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        let atom = vm.realm.atoms.intern("defineProperty");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, atom)
            && !trap.is_nullish()
        {
            let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
            let desc = args.get(2).copied().unwrap_or(Value::UNDEFINED);
            let _ = vm.call_value(trap, handler, &[inner_t, kv, desc])?;
            return Ok(target);
        }
    }
    let Some(desc) = args.get(2).and_then(|v| v.as_object()) else {
        return Err(vm.make_type_error("Property description must be an object"));
    };
    define_property_from_desc(vm, obj, &key, desc)?;
    Ok(target)
}

fn object_define_properties(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Object.defineProperties called on non-object"));
    };
    let props_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if props_arg.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(props_obj) = props_arg.as_object() {
        let shape = vm.realm.shapes.get(props_obj.shape);
        let keys: Vec<(String, Value)> = shape
            .slot_order
            .iter()
            .enumerate()
            .filter_map(|(i, &atom)| {
                let (_, attrs) = vm.realm.shapes.lookup(props_obj.shape, atom)?;
                if !attrs.contains(PropAttrs::ENUMERABLE) {
                    return None;
                }
                let k = vm.realm.atoms.get(atom).to_string();
                let v = props_obj.slots.get(i).copied().unwrap_or(Value::UNDEFINED);
                Some((k, v))
            })
            .collect();
        let acc_keys: Vec<String> = props_obj
            .accessors
            .keys()
            .filter(|&&atom| {
                vm.realm
                    .shapes
                    .lookup(props_obj.shape, atom)
                    .is_none_or(|(_, a)| a.contains(PropAttrs::ENUMERABLE))
            })
            .map(|&atom| vm.realm.atoms.get(atom).to_string())
            .collect();
        for (k, v) in keys {
            if props_obj.accessors.contains_key(&vm.realm.atoms.intern(&k)) {
                continue;
            }
            let Some(desc) = v.as_object() else {
                return Err(vm.make_type_error("Property description must be an object"));
            };
            define_property_from_desc(vm, obj, &k, desc)?;
        }
        for k in acc_keys {
            let atom = vm.realm.atoms.intern(&k);
            if let Some(&(getter, _)) = props_obj.accessors.get(&atom) {
                let v = if getter.is_undefined() {
                    Value::UNDEFINED
                } else {
                    vm.call_value(getter, props_arg, &[])?
                };
                let Some(desc) = v.as_object() else {
                    return Err(vm.make_type_error("Property description must be an object"));
                };
                define_property_from_desc(vm, obj, &k, desc)?;
            }
        }
    }
    Ok(target)
}

fn make_data_desc(vm: &mut Vm, val: Value, writable: bool, enumerable: bool, configurable: bool) -> Value {
    let desc = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(desc, "value", val);
    vm.realm.set_prop_on(desc, "writable", Value::from_bool(writable));
    vm.realm.set_prop_on(desc, "enumerable", Value::from_bool(enumerable));
    vm.realm.set_prop_on(desc, "configurable", Value::from_bool(configurable));
    desc.as_value()
}

fn object_get_own_property_descriptor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(s) = target.as_string() {
        let key = vm.format_value(key_val);
        let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
        if key == "length" {
            return Ok(make_data_desc(vm, Value::from_i32(units.len() as i32), false, false, false));
        }
        if let Ok(idx) = key.parse::<usize>()
            && idx < units.len()
        {
            let ch = String::from_utf16_lossy(&units[idx..=idx]);
            let v = JsString::from_str_alloc(&mut vm.heap, &ch).as_value();
            return Ok(make_data_desc(vm, v, false, true, false));
        }
        return Ok(Value::UNDEFINED);
    }
    let Some(obj) = target.as_object() else {
        return Ok(Value::UNDEFINED);
    };
    if let Some(sid) = key_val.as_symbol() {
        if let Some(&v) = obj.symbol_props.get(&sid) {
            let enumerable = !(obj == vm.realm.array_proto);
            return Ok(make_data_desc(vm, v, true, enumerable, true));
        }
        return Ok(Value::UNDEFINED);
    }
    let key = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&key);
    if let Some(&(getter, setter)) = obj.accessors.get(&atom) {
        let attrs = vm.realm.shapes.lookup(obj.shape, atom).map(|(_, a)| a);
        let enum_b = attrs.map_or(true, |a| a.contains(PropAttrs::ENUMERABLE));
        let conf_b = attrs.map_or(true, |a| a.contains(PropAttrs::CONFIGURABLE));
        let desc = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        vm.realm.set_prop_on(desc, "get", getter);
        vm.realm.set_prop_on(desc, "set", setter);
        vm.realm.set_prop_on(desc, "enumerable", Value::from_bool(enum_b));
        vm.realm.set_prop_on(desc, "configurable", Value::from_bool(conf_b));
        return Ok(desc.as_value());
    }
    if let Some((slot, attrs)) = vm.realm.shapes.lookup(obj.shape, atom) {
        let val = obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
        return Ok(make_data_desc(
            vm,
            val,
            attrs.contains(PropAttrs::WRITABLE),
            attrs.contains(PropAttrs::ENUMERABLE),
            attrs.contains(PropAttrs::CONFIGURABLE),
        ));
    }
    if matches!(obj.kind, ObjectKind::Array) {
        if key == "length" {
            return Ok(make_data_desc(vm, Value::from_i32(obj.elements.len() as i32), true, false, false));
        }
        if let Ok(idx) = key.parse::<usize>()
            && idx < obj.elements.len()
        {
            return Ok(make_data_desc(vm, obj.elements[idx], true, true, true));
        }
    }
    match obj.kind {
        ObjectKind::Function(cl) => {
            if key == "length" {
                return Ok(make_data_desc(vm, Value::from_i32(cl.code.arity as i32), false, false, true));
            }
            if key == "name" {
                let n = if cl.code.name == "<anon>" { "" } else { cl.code.name.as_str() };
                let s = JsString::from_str_alloc(&mut vm.heap, n).as_value();
                return Ok(make_data_desc(vm, s, false, false, true));
            }
        }
        ObjectKind::Native(id) => {
            if key == "length" {
                let arity = vm.realm.native_meta.get(id as usize).map_or(0, |m| m.0);
                return Ok(make_data_desc(vm, Value::from_i32(arity as i32), false, false, true));
            }
            if key == "name" {
                let n = vm.realm.native_meta.get(id as usize).map_or("", |m| m.1);
                let s = JsString::from_str_alloc(&mut vm.heap, n).as_value();
                return Ok(make_data_desc(vm, s, false, false, true));
            }
        }
        _ => {}
    }
    Ok(Value::UNDEFINED)
}

fn object_entries(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        let slot_order = vm.realm.shapes.get(obj.shape).slot_order.clone();
        for (i, atom) in slot_order.into_iter().enumerate() {
            let k = vm.realm.atoms.get(atom).to_string();
            let kv = JsString::from_str_alloc(&mut vm.heap, &k).as_value();
            let vv = obj.slots.get(i).copied().unwrap_or(Value::UNDEFINED);
            let mut pair = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            pair.elements.push(kv);
            pair.elements.push(vv);
            arr.elements.push(pair.as_value());
        }
    }
    Ok(arr.as_value())
}

fn object_values(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        arr.elements = obj.slots.clone();
    }
    Ok(arr.as_value())
}

fn array_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not an Array")); };
    let len = obj.elements.len() as i32;
    let mut s = args.first().copied().map(|v| vm.to_i32(v)).unwrap_or(0);
    let mut e = args.get(1).copied().filter(|v| !v.is_undefined()).map(|v| vm.to_i32(v)).unwrap_or(len);
    if s < 0 { s = (len + s).max(0); }
    if e < 0 { e = (len + e).max(0); }
    let s = (s as usize).min(obj.elements.len());
    let e = (e as usize).min(obj.elements.len());
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if s < e {
        out.elements.extend_from_slice(&obj.elements[s..e]);
    }
    Ok(out.as_value())
}


fn array_index_of(_vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Ok(Value::from_i32(-1)); };
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let pos = obj.elements.iter().position(|&e| same_value_zero(e, target)).map_or(-1, |i| i as i32);
    Ok(Value::from_i32(pos))
}

fn array_includes(_vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Ok(Value::FALSE); };
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(obj.elements.iter().any(|&e| same_value_zero(e, target))))
}

fn array_find(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let elem = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        if vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(elem);
        }
    }
    Ok(Value::UNDEFINED)
}

fn array_some(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, this, i)?
            && vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?.to_boolean()
        {
            return Ok(Value::TRUE);
        }
    }
    Ok(Value::FALSE)
}

fn array_every(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, this, i)?
            && !vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), this])?.to_boolean()
        {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn array_concat(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = this.as_object() {
        out.elements.extend_from_slice(&obj.elements);
    }
    for &a in args {
        if let Some(ao) = a.as_object() && matches!(ao.kind, ObjectKind::Array) {
            out.elements.extend_from_slice(&ao.elements);
        } else {
            out.elements.push(a);
        }
    }
    Ok(out.as_value())
}


fn string_char_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let idx = args.first().copied().map(|v| vm.to_i32(v)).unwrap_or(0);
    let out = if idx >= 0 {
        s.chars().nth(idx as usize).map(|c| c.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_char_code_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let idx = args.first().copied().map(|v| vm.to_i32(v)).unwrap_or(0);
    let code = if idx >= 0 {
        s.encode_utf16().nth(idx as usize).map_or(f64::NAN, f64::from)
    } else {
        f64::NAN
    };
    Ok(Value::from_f64(code))
}

fn string_substring(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let units: Vec<u16> = vm.format_value(this).encode_utf16().collect();
    let len = units.len();
    let mut a = args.first().copied().map(|v| vm.to_i32(v).max(0) as usize).unwrap_or(0).min(len);
    let mut b = args.get(1).copied().filter(|v| !v.is_undefined()).map(|v| vm.to_i32(v).max(0) as usize).unwrap_or(len).min(len);
    if a > b { core::mem::swap(&mut a, &mut b); }
    let s = String::from_utf16_lossy(&units[a..b]);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = args.first().copied().map(|v| vm.format_value(v)).unwrap_or_default();
    let prim = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    Ok(wrap_primitive(vm, this, prim))
}

fn string_from_char_code(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let units: Vec<u16> = args.iter().map(|&v| (vm.to_i32(v) & 0xFFFF) as u16).collect();
    let s = String::from_utf16_lossy(&units);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn generator_next_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Generator.prototype.next called on non-Generator"));
    };
    let ObjectKind::Generator(gid) = obj.kind else {
        return Err(vm.make_type_error("Generator.prototype.next called on non-Generator"));
    };
    let sent = args.first().copied().unwrap_or(Value::UNDEFINED);
    vm.resume_generator(gid, sent)
}

fn weakref_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() {
        return Err(vm.make_type_error("WeakRef: target must be an object"));
    }
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.weakref_proto),
            ObjectKind::WeakRef(target.raw_bits()),
        ),
    );
    Ok(obj.as_value())
}

fn weakref_deref_fn(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("WeakRef.prototype.deref called on non-WeakRef"));
    };
    let ObjectKind::WeakRef(bits) = obj.kind else {
        return Err(vm.make_type_error("WeakRef.prototype.deref called on non-WeakRef"));
    };
    Ok(Value::from_raw_bits(bits))
}

fn arraybuffer_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = args.first().copied().map(|v| vm.to_i32(v).max(0) as usize).unwrap_or(0);
    let bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(alloc::vec![0u8; len]);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(bid)),
    );
    Ok(obj.as_value())
}

fn uint8array_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let first = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (buf_id, len) = if let Some(obj) = first.as_object() {
        if let ObjectKind::ArrayBuffer(bid) = obj.kind {
            let blen = vm.realm.buffers.get(bid as usize).map_or(0, Vec::len);
            (bid, blen)
        } else if matches!(obj.kind, ObjectKind::Array) {
            let bytes: Vec<u8> = obj.elements.iter().map(|&v| (vm.to_i32(v) & 0xFF) as u8).collect();
            let blen = bytes.len();
            let bid = vm.realm.buffers.len() as u32;
            vm.realm.buffers.push(bytes);
            (bid, blen)
        } else {
            let bid = vm.realm.buffers.len() as u32;
            vm.realm.buffers.push(Vec::new());
            (bid, 0)
        }
    } else {
        let len = vm.to_i32(first).max(0) as usize;
        let bid = vm.realm.buffers.len() as u32;
        vm.realm.buffers.push(alloc::vec![0u8; len]);
        (bid, len)
    };
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.uint8array_proto),
            ObjectKind::TypedArray {
                buf_id,
                kind: crate::object::TypedArrayKind::Uint8,
                byte_offset: 0,
                len,
            },
        ),
    );
    Ok(obj.as_value())
}

fn format_int_radix(mut n: u128, neg: bool, radix: u32) -> String {
    if n == 0 {
        return String::from("0");
    }
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    let r = radix as u128;
    while n > 0 {
        out.push(DIGITS[(n % r) as usize] as char);
        n /= r;
    }
    if neg {
        out.push('-');
    }
    out.into_iter().rev().collect()
}

fn number_to_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = box_prim_value_of(vm, this, &[])?;
    let n = vm.to_number(val);
    let radix = args.first().filter(|v| !v.is_undefined()).map_or(10, |&v| vm.to_i32(v));
    if !(2..=36).contains(&radix) {
        return Err(vm.make_range_error("toString() radix argument must be between 2 and 36"));
    }
    let s = if radix == 10 || !n.is_finite() {
        vm.format_value(Value::from_f64(n))
    } else if libm::trunc(n) == n && n.abs() < (i64::MAX as f64) {
        let iv = n as i64;
        format_int_radix(iv.unsigned_abs() as u128, iv < 0, radix as u32)
    } else {
        vm.format_value(Value::from_f64(n))
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn number_to_fixed(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = box_prim_value_of(vm, this, &[])?;
    let n = vm.to_number(val);
    let digits = args.first().filter(|v| !v.is_undefined()).map_or(0, |&v| vm.to_i32(v));
    if !(0..=100).contains(&digits) {
        return Err(vm.make_range_error("toFixed() digits argument must be between 0 and 100"));
    }
    let s = if !n.is_finite() {
        vm.format_value(Value::from_f64(n))
    } else {
        format!("{n:.*}", digits as usize)
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn bigint_to_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = box_prim_value_of(vm, this, &[])?;
    let Some(bi) = val.as_bigint() else {
        return Err(vm.make_type_error("BigInt.prototype.toString requires a BigInt"));
    };
    let radix = args.first().filter(|v| !v.is_undefined()).map_or(10, |&v| vm.to_i32(v));
    if !(2..=36).contains(&radix) {
        return Err(vm.make_range_error("toString() radix argument must be between 2 and 36"));
    }
    let s = format_int_radix(bi.0.unsigned_abs(), bi.0 < 0, radix as u32);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn array_sort(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.sort called on non-object"));
    };
    let cmp = args.first().copied().filter(|v| !v.is_undefined());
    let mut elems = obj.elements.clone();
    if let Some(cmp_fn) = cmp {
        let len = elems.len();
        for i in 1..len {
            let mut j = i;
            while j > 0 {
                let c = vm.call_value(cmp_fn, Value::UNDEFINED, &[elems[j - 1], elems[j]])?;
                if vm.to_number(c) > 0.0 {
                    elems.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
    } else {
        elems.sort_by(|&a, &b| {
            if a.is_undefined() && b.is_undefined() {
                core::cmp::Ordering::Equal
            } else if a.is_undefined() {
                core::cmp::Ordering::Greater
            } else if b.is_undefined() {
                core::cmp::Ordering::Less
            } else {
                vm.format_value(a).cmp(&vm.format_value(b))
            }
        });
    }
    obj.elements = elems;
    Ok(this)
}

fn array_reverse(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.reverse called on non-object"));
    };
    obj.elements.reverse();
    Ok(this)
}

fn array_shift(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.shift called on non-object"));
    };
    if obj.elements.is_empty() {
        Ok(Value::UNDEFINED)
    } else {
        Ok(obj.elements.remove(0))
    }
}

fn array_unshift(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.unshift called on non-object"));
    };
    for (i, &v) in args.iter().enumerate() {
        obj.elements.insert(i, v);
    }
    Ok(Value::from_i32(obj.elements.len() as i32))
}

fn array_find_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.findIndex called on non-object"));
    };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let len = obj.elements.len();
    for i in 0..len {
        let el = obj.elements[i];
        if vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn array_last_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.lastIndexOf called on non-object"));
    };
    let needle = args.first().copied().unwrap_or(Value::UNDEFINED);
    for (i, &el) in obj.elements.iter().enumerate().rev() {
        if same_value_zero(el, needle) && !(el.as_f64().is_some_and(f64::is_nan)) {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn array_fill(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.fill called on non-object"));
    };
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let len = obj.elements.len() as i32;
    let start = args.get(1).filter(|v| !v.is_undefined()).map_or(0, |&v| {
        let s = vm.to_i32(v);
        if s < 0 { (len + s).max(0) } else { s.min(len) }
    }) as usize;
    let end = args.get(2).filter(|v| !v.is_undefined()).map_or(len, |&v| {
        let e = vm.to_i32(v);
        if e < 0 { (len + e).max(0) } else { e.min(len) }
    }) as usize;
    for slot in &mut obj.elements[start..end.max(start)] {
        *slot = val;
    }
    Ok(this)
}

fn array_splice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.splice called on non-object"));
    };
    let len = obj.elements.len() as i32;
    let start = args.first().map_or(0, |&v| {
        let s = vm.to_i32(v);
        if s < 0 { (len + s).max(0) } else { s.min(len) }
    }) as usize;
    let del_count = if args.len() >= 2 {
        vm.to_i32(args[1]).max(0).min((len as usize - start) as i32) as usize
    } else {
        len as usize - start
    };
    let insert: Vec<Value> = if args.len() > 2 { args[2..].to_vec() } else { Vec::new() };
    let removed: Vec<Value> = obj.elements.splice(start..start + del_count, insert).collect();
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    out.elements = removed;
    Ok(out.as_value())
}


fn array_from(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let src = args.first().copied().unwrap_or(Value::UNDEFINED);
    let map_fn = args.get(1).copied().filter(|v| !v.is_undefined());
    let mut elems = Vec::new();
    if let Some(s) = src.as_string() {
        for ch in s.to_rust_string().chars() {
            let mut buf = [0u8; 4];
            let cs = ch.encode_utf8(&mut buf);
            elems.push(JsString::from_str_alloc(&mut vm.heap, cs).as_value());
        }
    } else if let Some(obj) = src.as_object() {
        if let Ok(iter_items) = collect_iterable(vm, src) {
            elems = iter_items;
        } else if matches!(obj.kind, ObjectKind::Array) {
            elems = obj.elements.clone();
        } else if let ObjectKind::Set(id) = obj.kind {
            elems = vm.realm.sets[id as usize].clone();
        } else {
            let len_atom = vm.realm.atoms.intern("length");
            let len = vm
                .realm
                .get_prop_on(obj, len_atom)
                .map_or(0, |v| vm.to_i32(v).max(0) as usize);
            for i in 0..len {
                let k = format!("{i}");
                let a = vm.realm.atoms.intern(&k);
                elems.push(vm.realm.get_prop_on(obj, a).unwrap_or(Value::UNDEFINED));
            }
        }
    }
    if let Some(mf) = map_fn {
        for (i, item) in elems.iter_mut().enumerate() {
            *item = vm.call_value(mf, Value::UNDEFINED, &[*item, Value::from_i32(i as i32)])?;
        }
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = elems;
    Ok(arr.as_value())
}

fn array_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if is_callable(this)
        && let Some(ctor) = this.as_object()
        && !matches!(ctor.kind, ObjectKind::Native(_))
    {
        let instance = vm.construct_value(this, &[Value::from_i32(args.len() as i32)])?;
        if let Some(inst_obj) = instance.as_object() {
            for (i, &val) in args.iter().enumerate() {
                let key = format!("{i}");
                let atom = vm.realm.atoms.intern(&key);
                if let Some((_, attrs)) = vm.realm.shapes.lookup(inst_obj.shape, atom)
                    && !attrs.contains(PropAttrs::CONFIGURABLE)
                    && !attrs.contains(PropAttrs::WRITABLE)
                {
                    return Err(vm.make_type_error("Cannot redefine non-configurable property"));
                }
                vm.realm.define_prop_with_attrs(inst_obj, &key, Some(val), PropAttrs::DEFAULT);
            }
            let len_atom = vm.realm.atoms.intern("length");
            if let Some((_, attrs)) = vm.realm.shapes.lookup(inst_obj.shape, len_atom)
                && !attrs.contains(PropAttrs::WRITABLE)
            {
                return Err(vm.make_type_error("Cannot assign to read only property 'length'"));
            }
            vm.realm.set_prop_on(inst_obj, "length", Value::from_i32(args.len() as i32));
        }
        return Ok(instance);
    }
    arr.elements = args.to_vec();
    Ok(arr.as_value())
}

fn typedarray_bytes(vm: &mut Vm, this: Value) -> Result<(u32, usize, usize), Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, byte_offset, len, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    Ok((buf_id, byte_offset, len))
}

fn typedarray_reduce(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let mut start = 0usize;
    let mut acc = if args.len() >= 2 {
        args[1]
    } else if len == 0 {
        return Err(vm.make_type_error("Reduce of empty TypedArray with no initial value"));
    } else {
        start = 1;
        Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset]))
    };
    for i in start..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        acc = vm.call_value(cb, Value::UNDEFINED, &[acc, el, Value::from_i32(i as i32), this])?;
    }
    Ok(acc)
}

fn typedarray_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        let mapped = vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?;
        out.push((vm.to_i32(mapped) & 0xFF) as u8);
    }
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(out);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.uint8array_proto),
            ObjectKind::TypedArray {
                buf_id: new_bid,
                kind: crate::object::TypedArrayKind::Uint8,
                byte_offset: 0,
                len,
            },
        ),
    );
    Ok(obj.as_value())
}

fn typedarray_filter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    let mut out = Vec::new();
    for i in 0..len {
        let b = vm.realm.buffers[buf_id as usize][byte_offset + i];
        let el = Value::from_i32(i32::from(b));
        if vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            out.push(b);
        }
    }
    let out_len = out.len();
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(out);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.uint8array_proto),
            ObjectKind::TypedArray {
                buf_id: new_bid,
                kind: crate::object::TypedArrayKind::Uint8,
                byte_offset: 0,
                len: out_len,
            },
        ),
    );
    Ok(obj.as_value())
}

fn typedarray_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        let _ = vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?;
    }
    Ok(Value::UNDEFINED)
}

fn typedarray_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let ilen = len as i32;
    let s = args.first().filter(|v| !v.is_undefined()).map_or(0, |&v| {
        let x = vm.to_i32(v);
        if x < 0 { (ilen + x).max(0) } else { x.min(ilen) }
    }) as usize;
    let e = args.get(1).filter(|v| !v.is_undefined()).map_or(ilen, |&v| {
        let x = vm.to_i32(v);
        if x < 0 { (ilen + x).max(0) } else { x.min(ilen) }
    }) as usize;
    let out = if e > s {
        vm.realm.buffers[buf_id as usize][byte_offset + s..byte_offset + e].to_vec()
    } else {
        Vec::new()
    };
    let out_len = out.len();
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(out);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.uint8array_proto),
            ObjectKind::TypedArray {
                buf_id: new_bid,
                kind: crate::object::TypedArrayKind::Uint8,
                byte_offset: 0,
                len: out_len,
            },
        ),
    );
    Ok(obj.as_value())
}

fn typedarray_join(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let sep = args.first().filter(|v| !v.is_undefined()).map_or_else(|| ",".to_string(), |&v| vm.format_value(v));
    let parts: Vec<String> = vm.realm.buffers[buf_id as usize][byte_offset..byte_offset + len]
        .iter()
        .map(|b| format!("{b}"))
        .collect();
    let s = parts.join(&sep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn typedarray_fill(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let val = (vm.to_i32(args.first().copied().unwrap_or(Value::UNDEFINED)) & 0xFF) as u8;
    for b in &mut vm.realm.buffers[buf_id as usize][byte_offset..byte_offset + len] {
        *b = val;
    }
    Ok(this)
}

fn typedarray_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let needle = vm.to_i32(args.first().copied().unwrap_or(Value::UNDEFINED));
    if (0..=255).contains(&needle) {
        let nb = needle as u8;
        if let Some(pos) = vm.realm.buffers[buf_id as usize][byte_offset..byte_offset + len]
            .iter()
            .position(|&b| b == nb)
        {
            return Ok(Value::from_i32(pos as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn typedarray_includes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let pos = typedarray_index_of(vm, this, args)?;
    Ok(Value::from_bool(pos.as_i32().is_some_and(|i| i >= 0)))
}

fn typedarray_set(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let offset = args.get(1).map_or(0, |&v| vm.to_i32(v).max(0) as usize);
    let src = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(so) = src.as_object() {
        let bytes: Vec<u8> = match so.kind {
            ObjectKind::Array => so.elements.iter().map(|&v| (vm.to_i32(v) & 0xFF) as u8).collect(),
            ObjectKind::TypedArray { buf_id: sb, byte_offset: sbo, len: sl, .. } => {
                vm.realm.buffers[sb as usize][sbo..sbo + sl].to_vec()
            }
            _ => Vec::new(),
        };
        let dst = &mut vm.realm.buffers[buf_id as usize];
        for (i, b) in bytes.into_iter().enumerate() {
            if offset + i < len && byte_offset + offset + i < dst.len() {
                dst[byte_offset + offset + i] = b;
            }
        }
    }
    Ok(Value::UNDEFINED)
}

// --- T4: Math / Object / Function / Array / String / Promise expansions ---

fn math_trunc(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::trunc(n)))
}
fn math_sign(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let r = if n.is_nan() || n == 0.0 { n } else if n > 0.0 { 1.0 } else { -1.0 };
    Ok(Value::from_f64(r))
}
fn math_cbrt(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::cbrt(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_hypot(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut sum = 0.0_f64;
    for &a in args {
        let v = vm.to_number(a);
        if v.is_infinite() {
            return Ok(Value::from_f64(f64::INFINITY));
        }
        sum += v * v;
    }
    Ok(Value::from_f64(libm::sqrt(sum)))
}
fn math_log2(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::log2(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_log10(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::log10(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_clz32(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let u = vm.to_i32(args.first().copied().unwrap_or(Value::UNDEFINED)) as u32;
    Ok(Value::from_i32(u.leading_zeros() as i32))
}
fn math_imul(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = vm.to_i32(args.first().copied().unwrap_or(Value::UNDEFINED));
    let b = vm.to_i32(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_i32(a.wrapping_mul(b)))
}
fn math_fround(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64((n as f32) as f64))
}

fn object_is(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = args.first().copied().unwrap_or(Value::UNDEFINED);
    let b = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if let (Some(fa), Some(fb)) = (a.as_f64(), b.as_f64()) {
        if fa.is_nan() && fb.is_nan() {
            return Ok(Value::TRUE);
        }
        if fa == 0.0 && fb == 0.0 {
            return Ok(Value::from_bool(fa.is_sign_negative() == fb.is_sign_negative()));
        }
        return Ok(Value::from_bool(fa == fb));
    }
    Ok(Value::from_bool(same_value_zero(a, b)))
}

fn object_from_entries(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    if let Some(src) = args.first().and_then(|v| v.as_object()) {
        let pairs = src.elements.clone();
        for p in pairs {
            if let Some(po) = p.as_object() {
                let k_val = po.elements.first().copied().unwrap_or(Value::UNDEFINED);
                let v_val = po.elements.get(1).copied().unwrap_or(Value::UNDEFINED);
                let ks = vm.format_value(k_val);
                vm.realm.set_prop_on(out, &ks, v_val);
            }
        }
    }
    Ok(out.as_value())
}


fn object_has_own(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().and_then(|v| v.as_object()) else {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    };
    let key_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if let Some(sid) = key_val.as_symbol() {
        return Ok(Value::from_bool(obj.symbol_props.contains_key(&sid)));
    }
    let k = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&k);
    let has = vm.realm.shapes.lookup(obj.shape, atom).is_some()
        || obj.accessors.contains_key(&atom)
        || (matches!(obj.kind, ObjectKind::Array)
            && (k == "length" || k.parse::<usize>().is_ok_and(|i| i < obj.elements.len())))
        || (matches!(obj.kind, ObjectKind::Function(_) | ObjectKind::Native(_))
            && (k == "length" || k == "name"));
    Ok(Value::from_bool(has))
}

fn object_get_own_property_names(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        let shape = vm.realm.shapes.get(obj.shape);
        let names: Vec<String> = shape
            .slot_order
            .iter()
            .map(|&atom| vm.realm.atoms.get(atom).to_string())
            .collect();
        for s in names {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
    }
    Ok(arr.as_value())
}

fn object_get_own_property_symbols(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = args.first().and_then(|v| v.as_object()) {
        for &sid in obj.symbol_props.keys() {
            arr.elements.push(Value::from_symbol(sid));
        }
    }
    Ok(arr.as_value())
}

fn object_prevent_extensions(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(mut obj) = target.as_object() {
        obj.extensible = false;
    }
    Ok(target)
}

fn object_seal(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(mut obj) = target.as_object() {
        obj.extensible = false;
        let atoms: Vec<(crate::string::AtomId, PropAttrs)> = vm
            .realm
            .shapes
            .get(obj.shape)
            .slot_order
            .iter()
            .filter_map(|&a| vm.realm.shapes.lookup(obj.shape, a).map(|(_, at)| (a, at)))
            .collect();
        for (atom, mut attrs) in atoms {
            attrs.remove(PropAttrs::CONFIGURABLE);
            let name = vm.realm.atoms.get(atom).to_string();
            vm.realm.define_prop_with_attrs(obj, &name, None, attrs);
        }
    }
    Ok(target)
}

fn object_freeze(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(mut obj) = target.as_object() {
        obj.extensible = false;
        let atoms: Vec<(crate::string::AtomId, PropAttrs)> = vm
            .realm
            .shapes
            .get(obj.shape)
            .slot_order
            .iter()
            .filter_map(|&a| vm.realm.shapes.lookup(obj.shape, a).map(|(_, at)| (a, at)))
            .collect();
        for (atom, mut attrs) in atoms {
            attrs.remove(PropAttrs::CONFIGURABLE);
            attrs.remove(PropAttrs::WRITABLE);
            let name = vm.realm.atoms.get(atom).to_string();
            vm.realm.define_prop_with_attrs(obj, &name, None, attrs);
        }
    }
    Ok(target)
}

fn object_is_extensible(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().and_then(|v| v.as_object()) else {
        return Ok(Value::FALSE);
    };
    Ok(Value::from_bool(obj.extensible))
}

fn object_is_sealed(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().and_then(|v| v.as_object()) else {
        return Ok(Value::TRUE);
    };
    if obj.extensible {
        return Ok(Value::FALSE);
    }
    let shape = vm.realm.shapes.get(obj.shape);
    for &atom in &shape.slot_order {
        if let Some((_, attrs)) = shape.slots.get(&atom)
            && attrs.contains(PropAttrs::CONFIGURABLE)
        {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn object_is_frozen(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().and_then(|v| v.as_object()) else {
        return Ok(Value::TRUE);
    };
    if obj.extensible {
        return Ok(Value::FALSE);
    }
    let shape = vm.realm.shapes.get(obj.shape);
    for &atom in &shape.slot_order {
        if let Some((_, attrs)) = shape.slots.get(&atom)
            && (attrs.contains(PropAttrs::CONFIGURABLE)
                || (!obj.accessors.contains_key(&atom) && attrs.contains(PropAttrs::WRITABLE)))
        {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn object_proto_has_own_property(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let key = args.first().copied().unwrap_or(Value::UNDEFINED);
    object_has_own(vm, Value::UNDEFINED, &[this, key])
}

fn object_proto_prop_is_enum(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Ok(Value::FALSE);
    };
    let k = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let atom = vm.realm.atoms.intern(&k);
    let is_enum = vm
        .realm
        .shapes
        .lookup(obj.shape, atom)
        .is_some_and(|(_, attrs)| attrs.contains(PropAttrs::ENUMERABLE));
    Ok(Value::from_bool(is_enum))
}

fn object_proto_is_proto_of(_vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(target_proto) = this.as_object() else {
        return Ok(Value::FALSE);
    };
    let mut cur = args.first().and_then(|v| v.as_object()).and_then(|o| o.prototype);
    while let Some(p) = cur {
        if p == target_proto {
            return Ok(Value::TRUE);
        }
        cur = p.prototype;
    }
    Ok(Value::FALSE)
}

fn function_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Function.prototype.toString requires a Function"));
    };
    let s = match obj.kind {
        ObjectKind::Function(cl) => format!("function {}() {{ [bytecode] }}", cl.code.name),
        ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } => {
            String::from("function () { [native code] }")
        }
        _ => return Err(vm.make_type_error("Function.prototype.toString requires a Function")),
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn flatten_into(out: &mut Vec<Value>, elems: &[Value], depth: i32) {
    for &v in elems {
        if depth > 0
            && let Some(sub) = v.as_object()
            && matches!(sub.kind, ObjectKind::Array)
        {
            flatten_into(out, &sub.elements, depth - 1);
            continue;
        }
        out.push(v);
    }
}

fn array_flat(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.flat called on non-object"));
    };
    let depth = args.first().filter(|v| !v.is_undefined()).map_or(1, |&v| vm.to_i32(v).max(0));
    let mut out = Vec::new();
    flatten_into(&mut out, &obj.elements, depth);
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = out;
    Ok(arr.as_value())
}

fn array_flat_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mapped = array_map(vm, this, args)?;
    array_flat(vm, mapped, &[Value::from_i32(1)])
}

fn array_find_last(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.findLast called on non-object"));
    };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    for i in (0..obj.elements.len()).rev() {
        let el = obj.elements[i];
        if vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn array_find_last_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.findLastIndex called on non-object"));
    };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    for i in (0..obj.elements.len()).rev() {
        let el = obj.elements[i];
        if vm.call_value(cb, Value::UNDEFINED, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn array_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.at called on non-object"));
    };
    let len = obj.elements.len() as i32;
    let mut idx = vm.to_i32(args.first().copied().unwrap_or(Value::from_i32(0)));
    if idx < 0 {
        idx += len;
    }
    if idx < 0 || idx >= len {
        Ok(Value::UNDEFINED)
    } else {
        Ok(obj.elements[idx as usize])
    }
}

fn array_to_reversed(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.toReversed called on non-object"));
    };
    let mut elems = obj.elements.clone();
    elems.reverse();
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = elems;
    Ok(arr.as_value())
}

fn array_to_sorted(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.toSorted called on non-object"));
    };
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = obj.elements.clone();
    array_sort(vm, arr.as_value(), args)
}

fn array_to_spliced(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.toSpliced called on non-object"));
    };
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = obj.elements.clone();
    let _ = array_splice(vm, arr.as_value(), args)?;
    Ok(arr.as_value())
}

fn string_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len() as i32;
    let mut idx = vm.to_i32(args.first().copied().unwrap_or(Value::from_i32(0)));
    if idx < 0 {
        idx += len;
    }
    if idx < 0 || idx >= len {
        Ok(Value::UNDEFINED)
    } else {
        let mut buf = [0u8; 4];
        let cs = chars[idx as usize].encode_utf8(&mut buf);
        Ok(JsString::from_str_alloc(&mut vm.heap, cs).as_value())
    }
}

fn string_pad_helper(vm: &mut Vm, this: Value, args: &[Value], start: bool) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let target_len = vm.to_i32(args.first().copied().unwrap_or(Value::from_i32(0))).max(0) as usize;
    let cur_len = s.chars().count();
    if target_len <= cur_len {
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let fill = args
        .get(1)
        .filter(|v| !v.is_undefined())
        .map_or_else(|| " ".to_string(), |&v| vm.format_value(v));
    if fill.is_empty() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let need = target_len - cur_len;
    let pad: String = fill.chars().cycle().take(need).collect();
    let out = if start { format!("{pad}{s}") } else { format!("{s}{pad}") };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_pad_start(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    string_pad_helper(vm, this, args, true)
}
fn string_pad_end(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    string_pad_helper(vm, this, args, false)
}

fn string_repeat(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let count = vm.to_i32(args.first().copied().unwrap_or(Value::from_i32(0)));
    if count < 0 {
        return Err(vm.make_range_error("Invalid count value"));
    }
    let out = s.repeat(count as usize);
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_replace_all(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let pat = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    let rep = vm.format_value(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    let out = s.replace(&pat, &rep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_trim_start(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim_start()).as_value())
}
fn string_trim_end(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim_end()).as_value())
}

fn string_code_point_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(this);
    let idx = vm.to_i32(args.first().copied().unwrap_or(Value::from_i32(0)));
    if idx < 0 {
        return Ok(Value::UNDEFINED);
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    let i = idx as usize;
    if i >= units.len() {
        return Ok(Value::UNDEFINED);
    }
    let first = units[i];
    if (0xD800..=0xDBFF).contains(&first)
        && i + 1 < units.len()
        && (0xDC00..=0xDFFF).contains(&units[i + 1])
    {
        let cp = 0x10000 + (((u32::from(first) - 0xD800) << 10) | (u32::from(units[i + 1]) - 0xDC00));
        return Ok(Value::from_i32(cp as i32));
    }
    Ok(Value::from_i32(i32::from(first)))
}

fn string_from_code_point(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut out = String::new();
    for &a in args {
        let cp = vm.to_i32(a);
        if !(0..=0x10FFFF).contains(&cp) {
            return Err(vm.make_range_error("Invalid code point"));
        }
        if let Some(ch) = char::from_u32(cp as u32) {
            out.push(ch);
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn promise_all_settled_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_callable(this) {
        return Err(vm.make_type_error("Promise.allSettled called on non-constructor"));
    }
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => return promise_reject_static(vm, Value::UNDEFINED, &[e]),
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let entry = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if let Some(po) = item.as_object()
            && let ObjectKind::Promise(pid) = po.kind
        {
            match vm.realm.promises.get(pid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Rejected(err)) => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "rejected").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "reason", err);
                }
                Some(PromiseState::Fulfilled(v)) => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "value", v);
                }
                _ => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "value", Value::UNDEFINED);
                }
            }
        } else {
            let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "value", item);
        }
        out.push(entry.as_value());
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = out;
    promise_resolve_static(vm, Value::UNDEFINED, &[arr.as_value()])
}

fn promise_any_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_callable(this) {
        return Err(vm.make_type_error("Promise.any called on non-constructor"));
    }
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => return promise_reject_static(vm, Value::UNDEFINED, &[e]),
    };
    for item in items {
        if let Some(po) = item.as_object()
            && let ObjectKind::Promise(pid) = po.kind
            && let Some(PromiseState::Fulfilled(v)) = vm.realm.promises.get(pid as usize).map(|p| p.state.clone())
        {
            return promise_resolve_static(vm, Value::UNDEFINED, &[v]);
        } else if !item.as_object().is_some_and(|o| matches!(o.kind, ObjectKind::Promise(_))) {
            return promise_resolve_static(vm, Value::UNDEFINED, &[item]);
        }
    }
    let err = vm.make_error("AggregateError: All promises were rejected");
    promise_reject_static(vm, Value::UNDEFINED, &[err])
}

fn promise_with_resolvers_static(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let pid = vm.realm.promises.len() as u32;
    vm.realm.promises.push(crate::realm::PromiseRecord {
        state: PromiseState::Pending,
        reactions: Vec::new(),
    });
    let p_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.promise_proto), ObjectKind::Promise(pid)),
    );
    let resolve_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
        let v = args.first().copied().unwrap_or(Value::UNDEFINED);
        vm.settle_promise(pid, true, v);
        Ok(Value::UNDEFINED)
    });
    let reject_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
        let e = args.first().copied().unwrap_or(Value::UNDEFINED);
        vm.settle_promise(pid, false, e);
        Ok(Value::UNDEFINED)
    });
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(out, "promise", p_obj.as_value());
    vm.realm.set_prop_on(out, "resolve", resolve_fn.as_value());
    vm.realm.set_prop_on(out, "reject", reject_fn.as_value());
    Ok(out.as_value())
}

fn typedarray_get_byte_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { len, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    Ok(Value::from_i32(len as i32))
}

fn typedarray_get_byte_offset(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { byte_offset, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    Ok(Value::from_i32(byte_offset as i32))
}

fn typedarray_get_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { len, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    Ok(Value::from_i32(len as i32))
}

fn typedarray_get_buffer(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ab = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(buf_id)),
    );
    Ok(ab.as_value())
}

fn array_copy_within(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)? as isize;
    if len == 0 {
        return Ok(this);
    }
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.copyWithin called on non-object"));
    };
    let rel_idx = |v: Value, default: isize| -> isize {
        if v.is_undefined() {
            return default;
        }
        let n = vm.to_i32(v) as isize;
        if n < 0 { (len + n).max(0) } else { n.min(len) }
    };
    let to = rel_idx(args.first().copied().unwrap_or(Value::UNDEFINED), 0);
    let from = rel_idx(args.get(1).copied().unwrap_or(Value::UNDEFINED), 0);
    let fin = rel_idx(args.get(2).copied().unwrap_or(Value::UNDEFINED), len);
    let count = (fin - from).min(len - to);
    if count > 0 && from as usize + count as usize <= obj.elements.len() && to as usize + count as usize <= obj.elements.len() {
        let slice = obj.elements[from as usize..(from + count) as usize].to_vec();
        obj.elements[to as usize..(to + count) as usize].copy_from_slice(&slice);
    }
    Ok(this)
}

fn array_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(arr_obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.values called on non-object"));
    };
    let items = arr_obj.elements.clone();
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let iter = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let next_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, _args| {
        let i = idx.get();
        let res = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if i < items.len() {
            idx.set(i + 1);
            vm.realm.set_prop_on(res, "value", items[i]);
            vm.realm.set_prop_on(res, "done", Value::FALSE);
        } else {
            vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
            vm.realm.set_prop_on(res, "done", Value::TRUE);
        }
        Ok(res.as_value())
    });
    vm.realm.set_prop_on(iter, "next", next_fn.as_value());
    Ok(iter.as_value())
}

fn array_reduce_right(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let (mut acc, mut i) = if let Some(&init) = args.get(1) {
        (init, len as isize - 1)
    } else {
        let mut found = None;
        let mut idx = len as isize - 1;
        while idx >= 0 {
            if let Some(v) = array_like_get(vm, this, idx as usize)? {
                found = Some((v, idx - 1));
                break;
            }
            idx -= 1;
        }
        let Some((init, s)) = found else {
            return Err(vm.make_type_error("Reduce of empty array with no initial value"));
        };
        (init, s)
    };
    while i >= 0 {
        if let Some(elem) = array_like_get(vm, this, i as usize)? {
            acc = vm.call_value(cb, Value::UNDEFINED, &[acc, elem, Value::from_i32(i as i32), this])?;
        }
        i -= 1;
    }
    Ok(acc)
}

fn object_get_own_property_descriptors(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    };
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let slot_order = vm.realm.shapes.get(obj.shape).slot_order.clone();
    for atom in slot_order {
        let key = vm.realm.atoms.get(atom).to_string();
        let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
        let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[target, kv])?;
        if !desc.is_undefined() {
            vm.realm.set_prop_on(out, &key, desc);
        }
    }
    let sym_keys: Vec<u32> = obj.symbol_props.keys().copied().collect();
    for sid in sym_keys {
        let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[target, Value::from_symbol(sid)])?;
        if !desc.is_undefined() {
            out.symbol_props.insert(sid, desc);
        }
    }
    Ok(out.as_value())
}

fn object_group_by(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let cb = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Object.groupBy callback must be a function"));
    }
    let items = collect_iterable(vm, items_val)?;
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
    );
    for (i, item) in items.into_iter().enumerate() {
        let key_v = vm.call_value(cb, Value::UNDEFINED, &[item, Value::from_i32(i as i32)])?;
        let key = vm.format_value(key_v);
        let atom = vm.realm.atoms.intern(&key);
        let mut group = if let Some(existing) = vm.realm.get_prop_on(out, atom).and_then(|v| v.as_object()) {
            existing
        } else {
            let arr = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            vm.realm.set_prop_on(out, &key, arr.as_value());
            arr
        };
        group.elements.push(item);
    }
    Ok(out.as_value())
}

fn array_from_async(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let map_fn = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let this_arg = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    let (pid, p_val) = vm.create_promise();
    let items = match collect_iterable(vm, items_val) {
        Ok(v) => v,
        Err(e) => {
            vm.settle_promise(pid, false, e);
            return Ok(p_val);
        }
    };
    let mut out = Vec::with_capacity(items.len());
    for (i, item) in items.into_iter().enumerate() {
        let mut v = item;
        if let Some(o) = v.as_object()
            && let ObjectKind::Promise(ipid) = o.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(fv)) => v = fv,
                Some(PromiseState::Rejected(re)) => {
                    vm.settle_promise(pid, false, re);
                    return Ok(p_val);
                }
                _ => {}
            }
        }
        if is_callable(map_fn) {
            match vm.call_value(map_fn, this_arg, &[v, Value::from_i32(i as i32)]) {
                Ok(mv) => v = mv,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            }
        }
        out.push(v);
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = out;
    vm.settle_promise(pid, true, arr.as_value());
    Ok(p_val)
}

fn proxy_revocable_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let handler = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() || !handler.is_object() {
        return Err(vm.make_type_error("Cannot create proxy with a non-object as target or handler"));
    }
    let proxy = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.object_proto),
            ObjectKind::Proxy { target, handler },
        ),
    );
    let mut p_ref = proxy;
    let revoke = vm.realm.register_host(&mut vm.heap, move |_vm, _this, _args| {
        p_ref.kind = ObjectKind::Proxy {
            target: Value::NULL,
            handler: Value::NULL,
        };
        Ok(Value::UNDEFINED)
    });
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(out, "proxy", proxy.as_value());
    vm.realm.set_prop_on(out, "revoke", revoke.as_value());
    Ok(out.as_value())
}

fn promise_all_keyed_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let obj_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = obj_val.as_object() else {
        let e = vm.make_type_error("Promise.allKeyed requires an object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let keys: Vec<String> = vm
        .realm
        .shapes
        .get(obj.shape)
        .slot_order
        .iter()
        .map(|&a| vm.realm.atoms.get(a).to_string())
        .collect();
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    for k in keys {
        let atom = vm.realm.atoms.intern(&k);
        let v = vm.realm.get_prop_on(obj, atom).unwrap_or(Value::UNDEFINED);
        let settled = if let Some(po) = v.as_object()
            && let ObjectKind::Promise(ipid) = po.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(fv)) => fv,
                Some(PromiseState::Rejected(re)) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[re]);
                    return Ok(p_val);
                }
                _ => Value::UNDEFINED,
            }
        } else {
            v
        };
        vm.realm.set_prop_on(out, &k, settled);
    }
    let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
    Ok(p_val)
}

fn make_array_iter(vm: &mut Vm, items: Vec<Value>) -> Value {
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let iter = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let next_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, _args| {
        let i = idx.get();
        let res = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if i < items.len() {
            idx.set(i + 1);
            vm.realm.set_prop_on(res, "value", items[i]);
            vm.realm.set_prop_on(res, "done", Value::FALSE);
        } else {
            vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
            vm.realm.set_prop_on(res, "done", Value::TRUE);
        }
        Ok(res.as_value())
    });
    vm.realm.set_prop_on(iter, "next", next_fn.as_value());
    iter.as_value()
}

fn map_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let pairs = vm.realm.maps.get(id as usize).cloned().unwrap_or_default();
    for (k, v) in pairs {
        vm.call_value(cb, this_arg, &[v, k, this])?;
    }
    Ok(Value::UNDEFINED)
}

fn map_keys(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let keys: Vec<Value> = vm.realm.maps.get(id as usize).map_or_default(|m| m.iter().map(|&(k, _)| k).collect());
    Ok(make_array_iter(vm, keys))
}

fn map_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let vals: Vec<Value> = vm.realm.maps.get(id as usize).map_or_default(|m| m.iter().map(|&(_, v)| v).collect());
    Ok(make_array_iter(vm, vals))
}

fn map_entries(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let pairs = vm.realm.maps.get(id as usize).cloned().unwrap_or_default();
    let mut items = Vec::with_capacity(pairs.len());
    for (k, v) in pairs {
        let mut arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        arr.elements.push(k);
        arr.elements.push(v);
        items.push(arr.as_value());
    }
    Ok(make_array_iter(vm, items))
}

fn map_group_by(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let cb = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Map.groupBy callback must be a function")); }
    let items = collect_iterable(vm, items_val)?;
    let mid = vm.realm.maps.len() as u32;
    vm.realm.maps.push(Vec::new());
    vm.realm.map_buckets.push(hashbrown::HashMap::new());
    let map_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.map_proto), ObjectKind::Map(mid)),
    );
    for (i, item) in items.into_iter().enumerate() {
        let key = vm.call_value(cb, Value::UNDEFINED, &[item, Value::from_i32(i as i32)])?;
        let existing = map_get(vm, map_obj.as_value(), &[key])?;
        if let Some(mut arr) = existing.as_object() {
            arr.elements.push(item);
        } else {
            let mut arr = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            arr.elements.push(item);
            map_set(vm, map_obj.as_value(), &[key, arr.as_value()])?;
        }
    }
    Ok(map_obj.as_value())
}

fn set_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let vals = vm.realm.sets.get(id as usize).cloned().unwrap_or_default();
    for v in vals {
        vm.call_value(cb, this_arg, &[v, v, this])?;
    }
    Ok(Value::UNDEFINED)
}

fn set_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let vals = vm.realm.sets.get(id as usize).cloned().unwrap_or_default();
    Ok(make_array_iter(vm, vals))
}

fn set_entries(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let vals = vm.realm.sets.get(id as usize).cloned().unwrap_or_default();
    let mut items = Vec::with_capacity(vals.len());
    for v in vals {
        let mut arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        arr.elements.push(v);
        arr.elements.push(v);
        items.push(arr.as_value());
    }
    Ok(make_array_iter(vm, items))
}

fn reflect_construct(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let list = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let call_args = list.as_object().map(|o| o.elements.clone()).unwrap_or_default();
    let res = vm.construct_value(target, &call_args)?;
    if let Some(new_target) = args.get(2).and_then(|v| v.as_object())
        && let Some(mut res_obj) = res.as_object()
    {
        let proto_atom = vm.realm.atoms.intern("prototype");
        if let Some(p) = vm.realm.get_prop_on(new_target, proto_atom).and_then(|v| v.as_object()) {
            res_obj.prototype = Some(p);
        }
    }
    Ok(res)
}

fn reflect_delete_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.deleteProperty called on non-object"));
    };
    let key_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if let Some(sid) = key_val.as_symbol() {
        obj.symbol_props.remove(&sid);
        return Ok(Value::TRUE);
    }
    let key = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&key);
    if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, atom) {
        if !attrs.contains(PropAttrs::CONFIGURABLE) {
            return Ok(Value::FALSE);
        }
        if let Some((ns, slot)) = vm.realm.shapes.remove_prop(obj.shape, atom) {
            obj.shape = ns;
            if slot < obj.slots.len() { obj.slots.remove(slot); }
        }
    }
    obj.accessors.remove(&atom);
    Ok(Value::TRUE)
}

fn reflect_define_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    match object_define_property(vm, Value::UNDEFINED, args) {
        Ok(_) => Ok(Value::TRUE),
        Err(_) => Ok(Value::FALSE),
    }
}

fn reflect_get_own_property_descriptor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() {
        return Err(vm.make_type_error("Reflect.getOwnPropertyDescriptor called on non-object"));
    }
    object_get_own_property_descriptor(vm, Value::UNDEFINED, args)
}

fn reflect_get_prototype_of(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() {
        return Err(vm.make_type_error("Reflect.getPrototypeOf called on non-object"));
    }
    object_get_proto(vm, Value::UNDEFINED, args)
}

fn reflect_set_prototype_of(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.setPrototypeOf called on non-object"));
    };
    let proto_v = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !proto_v.is_null() && !proto_v.is_object() {
        return Err(vm.make_type_error("Object prototype may only be an Object or null"));
    }
    if !obj.extensible {
        return Ok(Value::FALSE);
    }
    obj.prototype = proto_v.as_object();
    Ok(Value::TRUE)
}

fn reflect_is_extensible(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.isExtensible called on non-object"));
    };
    Ok(Value::from_bool(obj.extensible))
}

fn reflect_prevent_extensions(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.preventExtensions called on non-object"));
    };
    obj.extensible = false;
    Ok(Value::TRUE)
}

fn date_ms(vm: &mut Vm, this: Value) -> Result<f64, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("this is not a Date object"));
    };
    let ObjectKind::Date(ms) = obj.kind else {
        return Err(vm.make_type_error("this is not a Date object"));
    };
    Ok(ms)
}

fn date_civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m as u32, d as u32)
}

fn date_days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - i64::from(m <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m_adj = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * m_adj + 2) / 5 + (d as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn date_utc_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y_raw = match args.first() { Some(&v) => to_number_checked(vm, v)?, None => f64::NAN };
    let m_raw = match args.get(1) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let d_raw = match args.get(2) { Some(&v) => to_number_checked(vm, v)?, None => 1.0 };
    let h_raw = match args.get(3) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let min_raw = match args.get(4) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let sec_raw = match args.get(5) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let ms_raw = match args.get(6) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    if y_raw.is_nan() || m_raw.is_nan() || d_raw.is_nan() || h_raw.is_nan() || min_raw.is_nan() || sec_raw.is_nan() || ms_raw.is_nan() {
        return Ok(Value::from_f64(f64::NAN));
    }
    let yi = y_raw as i64;
    let yr = if (0..=99).contains(&yi) { 1900 + yi } else { yi };
    let mi = m_raw as i64;
    let y_adj = yr + mi.div_euclid(12);
    let m_adj = mi.rem_euclid(12) + 1;
    let days = date_days_from_civil(y_adj, m_adj, 1) + (d_raw as i64 - 1);
    let total = (days as f64) * 86_400_000.0
        + (h_raw as i64 as f64) * 3_600_000.0
        + (min_raw as i64 as f64) * 60_000.0
        + (sec_raw as i64 as f64) * 1_000.0
        + (ms_raw as i64 as f64);
    Ok(Value::from_f64(total))
}

fn date_set_time(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else { return Err(vm.make_type_error("Not a Date")); };
    let ms = args.first().map_or(f64::NAN, |&v| vm.to_number(v));
    obj.kind = ObjectKind::Date(ms);
    Ok(Value::from_f64(ms))
}

fn date_get_utc_full_year(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = (ms / 86_400_000.0).floor() as i64;
    Ok(Value::from_f64(date_civil_from_days(days).0 as f64))
}

fn date_get_utc_month(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = (ms / 86_400_000.0).floor() as i64;
    Ok(Value::from_i32((date_civil_from_days(days).1 - 1) as i32))
}

fn date_get_utc_date(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = (ms / 86_400_000.0).floor() as i64;
    Ok(Value::from_i32(date_civil_from_days(days).2 as i32))
}

fn date_get_utc_day(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = (ms / 86_400_000.0).floor() as i64;
    Ok(Value::from_i32((days + 4).rem_euclid(7) as i32))
}

fn date_get_utc_hours(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let tod = (ms as i64).rem_euclid(86_400_000);
    Ok(Value::from_i32((tod / 3_600_000) as i32))
}

fn date_get_utc_minutes(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let tod = (ms as i64).rem_euclid(86_400_000);
    Ok(Value::from_i32(((tod / 60_000) % 60) as i32))
}

fn date_get_utc_seconds(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let tod = (ms as i64).rem_euclid(86_400_000);
    Ok(Value::from_i32(((tod / 1_000) % 60) as i32))
}

fn date_get_utc_ms(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let tod = (ms as i64).rem_euclid(86_400_000);
    Ok(Value::from_i32((tod % 1_000) as i32))
}

fn typedarray_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let ilen = len as isize;
    let mut k = args.first().map_or(0, |&v| vm.to_i32(v) as isize);
    if k < 0 { k += ilen; }
    if k < 0 || k >= ilen { return Ok(Value::UNDEFINED); }
    Ok(Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + k as usize])))
}

fn typedarray_every(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if !vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn typedarray_some(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::TRUE);
        }
    }
    Ok(Value::FALSE)
}

fn typedarray_find(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn typedarray_find_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn typedarray_copy_within(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let ilen = len as isize;
    let rel = |v: Value, def: isize| -> isize {
        if v.is_undefined() { return def; }
        let n = vm.to_i32(v) as isize;
        if n < 0 { (ilen + n).max(0) } else { n.min(ilen) }
    };
    let to = rel(args.first().copied().unwrap_or(Value::UNDEFINED), 0);
    let from = rel(args.get(1).copied().unwrap_or(Value::UNDEFINED), 0);
    let fin = rel(args.get(2).copied().unwrap_or(Value::UNDEFINED), ilen);
    let count = (fin - from).min(ilen - to);
    if count > 0 {
        let buf = &mut vm.realm.buffers[buf_id as usize];
        buf.copy_within(byte_offset + from as usize..byte_offset + (from + count) as usize, byte_offset + to as usize);
    }
    Ok(this)
}

fn math_acosh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::acosh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_asinh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::asinh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_atanh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::atanh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_cosh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::cosh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_sinh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::sinh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_tanh(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::tanh(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_expm1(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::expm1(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_log1p(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::log1p(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}

fn number_is_safe_integer_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let ok = if v.as_i32().is_some() {
        true
    } else if let Some(f) = v.as_f64() {
        f.is_finite() && libm::trunc(f) == f && f.abs() <= 9007199254740991.0
    } else {
        false
    };
    Ok(Value::from_bool(ok))
}

fn number_to_exponential(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(this);
    if !n.is_finite() {
        let s = vm.format_value(Value::from_f64(n));
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let s = if let Some(&d) = args.first().filter(|v| !v.is_undefined()) {
        let p = vm.to_i32(d).clamp(0, 100) as usize;
        format!("{n:.p$e}")
    } else {
        format!("{n:e}")
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn number_to_precision(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(this);
    if args.first().is_none_or(|v| v.is_undefined()) || !n.is_finite() {
        let s = vm.format_value(Value::from_f64(n));
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let p = vm.to_i32(args[0]);
    if !(1..=100).contains(&p) {
        return Err(vm.make_range_error("toPrecision() argument must be between 1 and 100"));
    }
    let s = format!("{n:.*}", (p as usize).saturating_sub(1));
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn regexp_escape_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(s) = args.first().and_then(|v| v.as_string()) else {
        return Err(vm.make_type_error("RegExp.escape requires a string argument"));
    };
    let raw = s.to_rust_string();
    let mut out = String::with_capacity(raw.len() * 2);
    for (i, ch) in raw.chars().enumerate() {
        if i == 0 && ch.is_ascii_alphanumeric() {
            out.push_str(&format!("\\x{:02x}", ch as u32));
        } else if matches!(ch, '^' | '$' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '/') {
            out.push('\\');
            out.push(ch);
        } else {
            out.push(ch);
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn fn_throw_type_error(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    Err(vm.make_type_error("'caller', 'callee', and 'arguments' properties may not be accessed on strict mode functions"))
}

fn return_this_fn(_vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    Ok(this)
}

fn symbol_value_of(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.as_symbol().is_some() {
        return Ok(this);
    }
    if let Some(obj) = this.as_object() {
        let atom = vm.realm.atoms.intern("__prim__");
        if let Some(p) = vm.realm.get_prop_on(obj, atom)
            && p.as_symbol().is_some()
        {
            return Ok(p);
        }
    }
    Err(vm.make_type_error("Symbol.prototype.valueOf requires that 'this' be a Symbol"))
}

fn symbol_to_string_fn(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let sym = symbol_value_of(vm, this, &[])?;
    let s = vm.format_value(sym);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn to_bigint_val(vm: &mut Vm, v: Value) -> Result<i128, Value> {
    if let Some(bi) = v.as_bigint() {
        return Ok(bi.0);
    }
    let prim = if v.is_object() { vm.to_primitive(v, false)? } else { v };
    if let Some(bi) = prim.as_bigint() {
        return Ok(bi.0);
    }
    Err(vm.make_type_error("Cannot convert value to a BigInt"))
}

fn bigint_as_int_n(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let bits_f = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let bits = if bits_f.is_nan() { 0 } else { bits_f as i64 };
    if bits < 0 {
        return Err(vm.make_range_error("Invalid bits for BigInt.asIntN"));
    }
    let val = to_bigint_val(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let b = (bits as u32).min(128);
    let out = if b == 0 {
        0
    } else if b >= 128 {
        val
    } else {
        let mask = (1i128 << b) - 1;
        let modv = val & mask;
        let sign = 1i128 << (b - 1);
        if (modv & sign) != 0 { modv - (1i128 << b) } else { modv }
    };
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value())
}

fn bigint_as_uint_n(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let bits_f = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let bits = if bits_f.is_nan() { 0 } else { bits_f as i64 };
    if bits < 0 {
        return Err(vm.make_range_error("Invalid bits for BigInt.asUintN"));
    }
    let val = to_bigint_val(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let b = (bits as u32).min(127);
    let out = if b == 0 {
        0
    } else {
        let mask = (1i128 << b) - 1;
        val & mask
    };
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value())
}

fn typedarray_find_last(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn typedarray_find_last_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, byte_offset, len) = typedarray_bytes(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = Value::from_i32(i32::from(vm.realm.buffers[buf_id as usize][byte_offset + i]));
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn promise_all_settled_keyed_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let obj_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = obj_val.as_object() else {
        let e = vm.make_type_error("Promise.allSettledKeyed requires an object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let keys: Vec<String> = vm
        .realm
        .shapes
        .get(obj.shape)
        .slot_order
        .iter()
        .map(|&a| vm.realm.atoms.get(a).to_string())
        .collect();
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    for k in keys {
        let atom = vm.realm.atoms.intern(&k);
        let v = vm.realm.get_prop_on(obj, atom).unwrap_or(Value::UNDEFINED);
        let entry = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if let Some(po) = v.as_object()
            && let ObjectKind::Promise(ipid) = po.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Rejected(re)) => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "rejected").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "reason", re);
                }
                Some(PromiseState::Fulfilled(fv)) => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "value", fv);
                }
                _ => {
                    let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
                    vm.realm.set_prop_on(entry, "status", s);
                    vm.realm.set_prop_on(entry, "value", Value::UNDEFINED);
                }
            }
        } else {
            let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "value", v);
        }
        vm.realm.set_prop_on(out, &k, entry.as_value());
    }
    let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
    Ok(p_val)
}
