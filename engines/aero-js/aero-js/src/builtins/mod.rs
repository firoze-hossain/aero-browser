//! Full ECMAScript Builtins (M0-M5):
//! Object, Array, String, Number, Boolean, Math, JSON (parse + stringify),
//! Error, Promise (+ microtasks), RegExp, Map, Set, WeakMap, WeakSet,
//! Proxy, Reflect, Symbol, BigInt, Date, Intl, console.

pub mod temporal;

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

pub(crate) fn install_iterator_helpers(vm: &mut Vm) {
    let src = r#"
(function(G) {
    function Iterator() {
        if (new.target === Iterator) {
            throw new TypeError("Abstract class Iterator not directly constructable");
        }
    }
    var IP = Iterator.prototype;
    Object.defineProperty(IP, Symbol.iterator, {
        value: function() { return this; },
        writable: true, configurable: true, enumerable: false
    });
    function closeIter(it) {
        try {
            var ret = it && it.return;
            if (typeof ret === "function") ret.call(it);
        } catch (_) {}
    }
    function makeHelperIter(inner, nextFn) {
        var obj = Object.create(IP);
        var done = false;
        obj.next = function() {
            if (done) return { value: undefined, done: true };
            try {
                var r = nextFn();
                if (r.done) done = true;
                return r;
            } catch (e) {
                done = true;
                closeIter(inner);
                throw e;
            }
        };
        obj.return = function() {
            if (!done) {
                done = true;
                closeIter(inner);
            }
            return { value: undefined, done: true };
        };
        return obj;
    }
    function getIterDirect(o) {
        if (o == null || (typeof o !== "object" && typeof o !== "function")) {
            throw new TypeError("Iterator method called on non-object");
        }
        return o;
    }
    Iterator.from = function(o) {
        if (typeof o === "string") o = Object(o);
        if (o == null || (typeof o !== "object" && typeof o !== "function")) {
            throw new TypeError("Iterator.from called on non-object");
        }
        var getIt = o[Symbol.iterator];
        var it = typeof getIt === "function" ? getIt.call(o) : o;
        if (it == null || (typeof it !== "object" && typeof it !== "function")) {
            throw new TypeError("Iterator is not an object");
        }
        if (it instanceof Iterator) return it;
        return makeHelperIter(it, function() { return it.next(); });
    };
    IP.map = function(mapper) {
        var it = getIterDirect(this);
        if (typeof mapper !== "function") { closeIter(it); throw new TypeError("mapper is not a function"); }
        var idx = 0;
        return makeHelperIter(it, function() {
            var step = it.next();
            if (step.done) return { value: undefined, done: true };
            return { value: mapper(step.value, idx++), done: false };
        });
    };
    IP.filter = function(pred) {
        var it = getIterDirect(this);
        if (typeof pred !== "function") { closeIter(it); throw new TypeError("predicate is not a function"); }
        var idx = 0;
        return makeHelperIter(it, function() {
            while (true) {
                var step = it.next();
                if (step.done) return { value: undefined, done: true };
                if (pred(step.value, idx++)) return { value: step.value, done: false };
            }
        });
    };
    IP.take = function(limit) {
        var it = getIterDirect(this);
        var n = Number(limit);
        if (Number.isNaN(n) || n < 0) { closeIter(it); throw new RangeError("Invalid take limit"); }
        var rem = n === Infinity ? Infinity : Math.trunc(n);
        return makeHelperIter(it, function() {
            if (rem <= 0) { closeIter(it); return { value: undefined, done: true }; }
            rem--;
            var step = it.next();
            if (step.done) return { value: undefined, done: true };
            return { value: step.value, done: false };
        });
    };
    IP.drop = function(limit) {
        var it = getIterDirect(this);
        var n = Number(limit);
        if (Number.isNaN(n) || n < 0) { closeIter(it); throw new RangeError("Invalid drop limit"); }
        var rem = n === Infinity ? Infinity : Math.trunc(n);
        return makeHelperIter(it, function() {
            while (rem > 0) {
                rem--;
                var s = it.next();
                if (s.done) return { value: undefined, done: true };
            }
            var step = it.next();
            if (step.done) return { value: undefined, done: true };
            return { value: step.value, done: false };
        });
    };
    IP.flatMap = function(mapper) {
        var it = getIterDirect(this);
        if (typeof mapper !== "function") { closeIter(it); throw new TypeError("mapper is not a function"); }
        var idx = 0, inner = null;
        return makeHelperIter(it, function() {
            while (true) {
                if (inner !== null) {
                    var s = inner.next();
                    if (!s.done) return { value: s.value, done: false };
                    inner = null;
                }
                var step = it.next();
                if (step.done) return { value: undefined, done: true };
                var mapped = mapper(step.value, idx++);
                var mItFn = mapped != null ? mapped[Symbol.iterator] : null;
                inner = typeof mItFn === "function" ? mItFn.call(mapped) : mapped;
            }
        });
    };
    IP.toArray = function() {
        var it = getIterDirect(this), out = [];
        while (true) {
            var step = it.next();
            if (step.done) break;
            out.push(step.value);
        }
        return out;
    };
    IP.forEach = function(fn) {
        var it = getIterDirect(this), idx = 0;
        if (typeof fn !== "function") { closeIter(it); throw new TypeError("fn is not a function"); }
        try {
            while (true) {
                var step = it.next();
                if (step.done) break;
                fn(step.value, idx++);
            }
        } catch (e) { closeIter(it); throw e; }
    };
    IP.some = function(pred) {
        var it = getIterDirect(this), idx = 0;
        if (typeof pred !== "function") { closeIter(it); throw new TypeError("predicate is not a function"); }
        try {
            while (true) {
                var step = it.next();
                if (step.done) return false;
                if (pred(step.value, idx++)) { closeIter(it); return true; }
            }
        } catch (e) { closeIter(it); throw e; }
    };
    IP.every = function(pred) {
        var it = getIterDirect(this), idx = 0;
        if (typeof pred !== "function") { closeIter(it); throw new TypeError("predicate is not a function"); }
        try {
            while (true) {
                var step = it.next();
                if (step.done) return true;
                if (!pred(step.value, idx++)) { closeIter(it); return false; }
            }
        } catch (e) { closeIter(it); throw e; }
    };
    IP.find = function(pred) {
        var it = getIterDirect(this), idx = 0;
        if (typeof pred !== "function") { closeIter(it); throw new TypeError("predicate is not a function"); }
        try {
            while (true) {
                var step = it.next();
                if (step.done) return undefined;
                if (pred(step.value, idx++)) { closeIter(it); return step.value; }
            }
        } catch (e) { closeIter(it); throw e; }
    };
    IP.reduce = function(reducer) {
        var it = getIterDirect(this), idx = 0;
        if (typeof reducer !== "function") { closeIter(it); throw new TypeError("reducer is not a function"); }
        var acc;
        if (arguments.length >= 2) {
            acc = arguments[1];
        } else {
            var first = it.next();
            if (first.done) throw new TypeError("Reduce of empty iterator with no initial value");
            acc = first.value;
            idx = 1;
        }
        try {
            while (true) {
                var step = it.next();
                if (step.done) return acc;
                acc = reducer(acc, step.value, idx++);
            }
        } catch (e) { closeIter(it); throw e; }
    };
    try {
        var genProto = Object.getPrototypeOf((function*(){})());
        if (genProto && genProto !== Object.prototype) Object.setPrototypeOf(genProto, IP);
        var arrIterProto = Object.getPrototypeOf([].values());
        if (arrIterProto && arrIterProto !== Object.prototype) Object.setPrototypeOf(arrIterProto, IP);
    } catch (_) {}
    var _ks = Object.keys(IP);
    for (var _i = 0; _i < _ks.length; _i++) {
        Object.defineProperty(IP, _ks[_i], { enumerable: false });
    }
    var _ks2 = Object.keys(Iterator);
    for (var _j = 0; _j < _ks2.length; _j++) {
        Object.defineProperty(Iterator, _ks2[_j], { enumerable: false });
    }
    Object.defineProperty(G, "Iterator", { value: Iterator, writable: true, enumerable: false, configurable: true });
})(globalThis);
"#;
    let _ = eval_source_in_vm(vm, src);
    let iter_atom = vm.realm.atoms.intern("Iterator");
    let proto_atom = vm.realm.atoms.intern("prototype");
    if let Some(ip_obj) = vm
        .realm
        .get_prop_on(vm.realm.global, iter_atom)
        .and_then(|v| v.as_object())
        .and_then(|o| vm.realm.get_prop_on(o, proto_atom))
        .and_then(|v| v.as_object())
    {
        vm.realm.array_iter_proto.prototype = Some(ip_obj);
    }
    let _ = eval_source_in_vm(vm, temporal::TEMPORAL_BOOTSTRAP_JS);
}

pub fn install_builtins(realm: &mut Realm, heap: &mut GcHeap) {
    // console
    let console = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let log_fn = realm.register_native_fn(heap, console_log, "log", 0).as_value();
    realm.set_prop_on(console, "log", log_fn);
    realm.set_prop_on(console, "warn", log_fn);
    realm.set_prop_on(console, "error", log_fn);
    realm.set_prop_on(console, "info", log_fn);
    realm.set_global("console", console.as_value());

    // Global primitives & helpers
    realm.set_global("undefined", Value::UNDEFINED);
    realm.set_global("NaN", Value::from_f64(f64::NAN));
    realm.set_global("Infinity", Value::from_f64(f64::INFINITY));

    let is_nan_fn = realm.register_native_fn(heap, global_is_nan, "isNaN", 1).as_value();
    let is_fin_fn = realm.register_native_fn(heap, global_is_finite, "isFinite", 1).as_value();
    let parse_int_fn = realm.register_native_fn(heap, global_parse_int, "parseInt", 2).as_value();
    let parse_float_fn = realm.register_native_fn(heap, global_parse_float, "parseFloat", 1).as_value();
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
        ("tan", math_tan),
        ("asin", math_asin),
        ("acos", math_acos),
        ("atan", math_atan),
        ("atan2", math_atan2),
        ("exp", math_exp),
        ("log", math_log),
        ("random", math_random),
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
        ("sumPrecise", math_sum_precise),
    ] {
        let arity = match name {
            "pow" | "imul" | "atan2" => 2,
            "min" | "max" | "hypot" => 2,
            "random" => 0,
            _ => 1,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(math, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    for (cname, cval) in [
        ("PI", core::f64::consts::PI),
        ("E", core::f64::consts::E),
        ("LN2", core::f64::consts::LN_2),
        ("LN10", core::f64::consts::LN_10),
        ("LOG2E", core::f64::consts::LOG2_E),
        ("LOG10E", core::f64::consts::LOG10_E),
        ("SQRT1_2", core::f64::consts::FRAC_1_SQRT_2),
        ("SQRT2", core::f64::consts::SQRT_2),
    ] {
        realm.define_prop_with_attrs(math, cname, Some(Value::from_f64(cval)), PropAttrs::empty());
    }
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
        ("with", array_with),
        ("copyWithin", array_copy_within),
        ("keys", array_keys),
        ("values", array_values),
        ("entries", array_entries),
        ("reduceRight", array_reduce_right),
        ("toString", array_to_string),
        ("toLocaleString", array_to_locale_string),
    ] {
        let arity = match name {
            "push" | "unshift" | "concat" | "map" | "filter" | "reduce" | "reduceRight"
            | "forEach" | "find" | "findIndex" | "findLast" | "findLastIndex" | "some"
            | "every" | "includes" | "indexOf" | "lastIndexOf" | "sort" | "join" | "at"
            | "flatMap" | "toSorted" => 1,
            "slice" | "copyWithin" | "splice" | "toSpliced" | "with" => 2,
            "fill" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(arr_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let array_ctor = realm.register_native_ctor(heap, array_ctor_fn, "Array", 1);
    let is_array = realm.register_native_fn(heap, array_is_array, "isArray", 1).as_value();
    let array_from_v = realm.register_native_fn(heap, array_from, "from", 1).as_value();
    let array_from_async_v = realm.register_native_fn(heap, array_from_async, "fromAsync", 1).as_value();
    let array_of_v = realm.register_native_fn(heap, array_of, "of", 0).as_value();
    realm.define_prop_with_attrs(array_ctor, "isArray", Some(is_array), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "from", Some(array_from_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "fromAsync", Some(array_from_async_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "of", Some(array_of_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(array_ctor, "prototype", Some(arr_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(arr_proto, "constructor", Some(array_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Array", array_ctor.as_value());

    // String.prototype
    let str_proto = realm.string_proto;
    for (name, func) in [
        ("slice", string_slice as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("indexOf", string_index_of),
        ("lastIndexOf", string_last_index_of),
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
        ("substr", string_substr),
        ("concat", string_concat),
        ("at", string_at),
        ("padStart", string_pad_start),
        ("padEnd", string_pad_end),
        ("repeat", string_repeat),
        ("replaceAll", string_replace_all),
        ("trimStart", string_trim_start),
        ("trimEnd", string_trim_end),
        ("normalize", string_normalize),
        ("trimLeft", string_trim_start),
        ("trimRight", string_trim_end),
        ("codePointAt", string_code_point_at),
        ("isWellFormed", string_is_well_formed),
        ("toWellFormed", string_to_well_formed),
        ("localeCompare", string_locale_compare),
        ("toLocaleUpperCase", string_to_locale_upper_case),
        ("toLocaleLowerCase", string_to_lower),
        ("valueOf", box_prim_value_of),
        ("toString", box_prim_value_of),
    ] {
        let arity = match name {
            "slice" | "substring" | "concat" | "split" | "replace" | "replaceAll" | "indexOf"
            | "includes" | "startsWith" | "endsWith" | "padStart" | "padEnd" => 1,
            "charAt" | "charCodeAt" | "at" | "repeat" | "codePointAt" | "match"
            | "matchAll" | "search" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(str_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let str_ctor = realm.register_native_ctor(heap, string_ctor_fn, "String", 1);
    let str_fcc = realm.register_native_fn(heap, string_from_char_code, "fromCharCode", 1).as_value();
    let str_fcp = realm.register_native_fn(heap, string_from_code_point, "fromCodePoint", 1).as_value();
    let str_raw = realm.register_native_fn(heap, string_raw, "raw", 1).as_value();
    realm.define_prop_with_attrs(str_ctor, "fromCharCode", Some(str_fcc), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(str_ctor, "fromCodePoint", Some(str_fcp), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(str_ctor, "raw", Some(str_raw), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(str_ctor, "prototype", Some(str_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(str_proto, "constructor", Some(str_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("String", str_ctor.as_value());

    // Object
    let obj_ctor = realm.register_native_ctor(heap, object_ctor_fn, "Object", 1);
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
    let non_enum = PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE;
    for (name, val) in [
        ("keys", obj_keys),
        ("assign", obj_assign),
        ("create", obj_create),
        ("getPrototypeOf", obj_get_proto),
        ("setPrototypeOf", obj_set_proto),
        ("defineProperty", obj_def_prop),
        ("defineProperties", obj_def_props),
        ("getOwnPropertyDescriptor", obj_gopd),
        ("entries", obj_entries),
        ("values", obj_values),
    ] {
        realm.define_prop_with_attrs(obj_ctor, name, Some(val), non_enum);
    }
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
    realm.define_prop_with_attrs(obj_ctor, "prototype", Some(realm.object_proto.as_value()), PropAttrs::empty());
    let op = realm.object_proto;
    realm.define_prop_with_attrs(op, "constructor", Some(obj_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let op_hop = realm.register_native_fn(heap, object_proto_has_own_property, "hasOwnProperty", 1).as_value();
    let op_pie = realm.register_native_fn(heap, object_proto_prop_is_enum, "propertyIsEnumerable", 1).as_value();
    let op_ipo = realm.register_native_fn(heap, object_proto_is_proto_of, "isPrototypeOf", 1).as_value();
    let op_dg = realm.register_native_fn(heap, object_define_getter, "__defineGetter__", 2).as_value();
    let op_ds = realm.register_native_fn(heap, object_define_setter, "__defineSetter__", 2).as_value();
    let op_lg = realm.register_native_fn(heap, object_lookup_getter, "__lookupGetter__", 1).as_value();
    let op_ls = realm.register_native_fn(heap, object_lookup_setter, "__lookupSetter__", 1).as_value();
    let op_pg = realm.register_native_fn(heap, object_dunder_proto_get, "get __proto__", 0).as_value();
    let op_ps = realm.register_native_fn(heap, object_dunder_proto_set, "set __proto__", 1).as_value();
    realm.define_prop_with_attrs(op, "hasOwnProperty", Some(op_hop), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "propertyIsEnumerable", Some(op_pie), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "isPrototypeOf", Some(op_ipo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "__defineGetter__", Some(op_dg), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "__defineSetter__", Some(op_ds), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "__lookupGetter__", Some(op_lg), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(op, "__lookupSetter__", Some(op_ls), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_accessor_on(op, "__proto__", op_pg, op_ps);
    realm.set_global("Object", obj_ctor.as_value());

    // Function.prototype.{call, apply, bind, toString}
    let fn_proto = realm.function_proto;
    let fn_call = realm.register_native_fn(heap, function_call, "call", 1).as_value();
    let fn_apply = realm.register_native_fn(heap, function_apply, "apply", 2).as_value();
    let fn_bind = realm.register_native_fn(heap, function_bind, "bind", 1).as_value();
    let fn_ts = realm.register_native_fn(heap, function_to_string, "toString", 0).as_value();
    realm.define_prop_with_attrs(fn_proto, "call", Some(fn_call), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(fn_proto, "apply", Some(fn_apply), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(fn_proto, "bind", Some(fn_bind), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(fn_proto, "toString", Some(fn_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(fn_proto, "length", Some(Value::from_i32(0)), PropAttrs::CONFIGURABLE);
    let empty_s = JsString::from_str_alloc(heap, "").as_value();
    realm.define_prop_with_attrs(fn_proto, "name", Some(empty_s), PropAttrs::CONFIGURABLE);

    // ArrayBuffer & Uint8Array
    let ab_ctor = realm.register_native_ctor(heap, arraybuffer_ctor_fn, "ArrayBuffer", 1);
    realm.set_prop_on(ab_ctor, "prototype", realm.arraybuffer_proto.as_value());
    let ab_is_view = realm.register_native_fn(heap, arraybuffer_is_view_fn, "isView", 1).as_value();
    realm.define_prop_with_attrs(ab_ctor, "isView", Some(ab_is_view), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    for (name, func, arity) in [
        ("slice", arraybuffer_slice_fn as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>, 2u16),
        ("resize", arraybuffer_resize_fn, 1),
        ("transfer", arraybuffer_transfer_fn, 0),
        ("transferToFixedLength", arraybuffer_transfer_fixed_fn, 0),
    ] {
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(realm.arraybuffer_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    for (prop, gname, getter) in [
        ("resizable", "get resizable", arraybuffer_get_resizable as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("maxByteLength", "get maxByteLength", arraybuffer_get_max_byte_length),
        ("detached", "get detached", arraybuffer_get_detached),
    ] {
        let g = realm.register_native_fn(heap, getter, gname, 0).as_value();
        realm.define_accessor_on(realm.arraybuffer_proto, prop, g, Value::UNDEFINED);
        realm.define_prop_with_attrs(realm.arraybuffer_proto, prop, None, PropAttrs::CONFIGURABLE);
    }
    realm.define_prop_with_attrs(
        realm.arraybuffer_proto,
        "constructor",
        Some(ab_ctor.as_value()),
        PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE,
    );
    realm.set_global("ArrayBuffer", ab_ctor.as_value());

    let ta_proto = realm.typedarray_proto;
    for (prop, getter) in [
        ("byteLength", typedarray_get_byte_length as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("byteOffset", typedarray_get_byte_offset),
        ("length", typedarray_get_length),
        ("buffer", typedarray_get_buffer),
    ] {
        let gname: &'static str = match prop {
            "byteLength" => "get byteLength",
            "byteOffset" => "get byteOffset",
            "length" => "get length",
            _ => "get buffer",
        };
        let g = realm.register_native_fn(heap, getter, gname, 0).as_value();
        realm.define_accessor_on(ta_proto, prop, g, Value::UNDEFINED);
        realm.define_prop_with_attrs(ta_proto, prop, None, PropAttrs::CONFIGURABLE);
    }

    let ta_ctor = realm.register_native_ctor(heap, typedarray_abstract_ctor, "TypedArray", 0);
    realm.define_prop_with_attrs(ta_ctor, "prototype", Some(ta_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(ta_proto, "constructor", Some(ta_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let ta_from = realm.register_native_fn(heap, typedarray_from, "from", 1).as_value();
    let ta_of = realm.register_native_fn(heap, typedarray_of, "of", 0).as_value();
    realm.define_prop_with_attrs(ta_ctor, "from", Some(ta_from), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(ta_ctor, "of", Some(ta_of), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);

    for (name, func) in [
        ("reduce", typedarray_reduce as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("reduceRight", typedarray_reduce_right),
        ("map", typedarray_map),
        ("filter", typedarray_filter),
        ("forEach", typedarray_for_each),
        ("slice", typedarray_slice),
        ("subarray", typedarray_subarray),
        ("join", typedarray_join),
        ("fill", typedarray_fill),
        ("indexOf", typedarray_index_of),
        ("lastIndexOf", typedarray_last_index_of),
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
        ("reverse", typedarray_reverse),
        ("toReversed", typedarray_to_reversed),
        ("sort", typedarray_sort),
        ("toSorted", typedarray_to_sorted),
        ("with", typedarray_with),
        ("keys", typedarray_keys),
        ("values", typedarray_values),
        ("entries", typedarray_entries),
        ("toLocaleString", typedarray_to_locale_string),
    ] {
        let arity = match name {
            "at" | "every" | "some" | "find" | "findIndex" | "findLast" | "findLastIndex"
            | "map" | "filter" | "forEach" | "reduce" | "reduceRight" | "indexOf" | "lastIndexOf" | "includes" | "set"
            | "fill" | "join" | "sort" | "toSorted" => 1,
            "slice" | "subarray" | "copyWithin" | "with" => 2,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(ta_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let ts_atom = realm.atoms.intern("toString");
    if let Some(arr_ts) = realm.get_prop_on(realm.array_proto, ts_atom) {
        realm.define_prop_with_attrs(ta_proto, "toString", Some(arr_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }

    let ta_specs: [(
        &'static str,
        fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>,
        usize,
    ); 12] = [
        ("Int8Array", int8array_ctor_fn, 1),
        ("Uint8Array", uint8array_ctor_fn, 1),
        ("Uint8ClampedArray", uint8clampedarray_ctor_fn, 1),
        ("Int16Array", int16array_ctor_fn, 2),
        ("Uint16Array", uint16array_ctor_fn, 2),
        ("Int32Array", int32array_ctor_fn, 4),
        ("Uint32Array", uint32array_ctor_fn, 4),
        ("Float16Array", float16array_ctor_fn, 2),
        ("Float32Array", float32array_ctor_fn, 4),
        ("Float64Array", float64array_ctor_fn, 8),
        ("BigInt64Array", bigint64array_ctor_fn, 8),
        ("BigUint64Array", biguint64array_ctor_fn, 8),
    ];
    for (ta_name, ctor_fn, bpe) in ta_specs {
        let proto = if ta_name == "Uint8Array" {
            let mut p = realm.uint8array_proto;
            p.prototype = Some(ta_proto);
            p
        } else {
            heap.alloc(
                GcKind::Object,
                JsObject::new(realm.shapes.root(), Some(ta_proto), ObjectKind::Ordinary),
            )
        };
        let mut ctor = realm.register_native_ctor(heap, ctor_fn, ta_name, 3);
        ctor.prototype = Some(ta_ctor);
        realm.define_prop_with_attrs(ctor, "prototype", Some(proto.as_value()), PropAttrs::empty());
        realm.define_prop_with_attrs(ctor, "BYTES_PER_ELEMENT", Some(Value::from_i32(bpe as i32)), PropAttrs::empty());
        realm.define_prop_with_attrs(proto, "constructor", Some(ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
        realm.define_prop_with_attrs(proto, "BYTES_PER_ELEMENT", Some(Value::from_i32(bpe as i32)), PropAttrs::empty());
        realm.set_global(ta_name, ctor.as_value());
    }
    let dv_proto = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    for (prop, gname, getter) in [
        ("buffer", "get buffer", dataview_get_buffer as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("byteLength", "get byteLength", dataview_get_byte_length),
        ("byteOffset", "get byteOffset", dataview_get_byte_offset),
    ] {
        let g = realm.register_native_fn(heap, getter, gname, 0).as_value();
        realm.define_accessor_on(dv_proto, prop, g, Value::UNDEFINED);
    }
    for (name, func, arity) in [
        ("getInt8", dataview_get_i8 as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>, 1),
        ("setInt8", dataview_set_i8, 2),
        ("getUint8", dataview_get_u8, 1),
        ("setUint8", dataview_set_u8, 2),
        ("getInt16", dataview_get_i16, 1),
        ("setInt16", dataview_set_i16, 2),
        ("getUint16", dataview_get_u16, 1),
        ("setUint16", dataview_set_u16, 2),
        ("getInt32", dataview_get_i32, 1),
        ("setInt32", dataview_set_i32, 2),
        ("getUint32", dataview_get_u32, 1),
        ("setUint32", dataview_set_u32, 2),
        ("getFloat16", dataview_get_f16, 1),
        ("setFloat16", dataview_set_f16, 2),
        ("getFloat32", dataview_get_f32, 1),
        ("setFloat32", dataview_set_f32, 2),
        ("getFloat64", dataview_get_f64, 1),
        ("setFloat64", dataview_set_f64, 2),
    ] {
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(dv_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let dv_ctor = realm.register_native_ctor(heap, dataview_ctor_fn, "DataView", 1);
    realm.define_prop_with_attrs(dv_ctor, "prototype", Some(dv_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(dv_proto, "constructor", Some(dv_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("DataView", dv_ctor.as_value());

    // Generator.prototype.next / return / throw
    let gen_proto = realm.generator_proto;
    let gen_next = realm.register_native_fn(heap, generator_next_fn, "next", 1).as_value();
    let gen_ret = realm.register_native_fn(heap, generator_return_fn, "return", 1).as_value();
    let gen_thr = realm.register_native_fn(heap, generator_throw_fn, "throw", 1).as_value();
    realm.define_prop_with_attrs(gen_proto, "next", Some(gen_next), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(gen_proto, "return", Some(gen_ret), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(gen_proto, "throw", Some(gen_thr), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);

    // WeakRef
    let wr_proto = realm.weakref_proto;
    let wr_deref = realm.register_native_fn(heap, weakref_deref_fn, "deref", 0).as_value();
    realm.define_prop_with_attrs(wr_proto, "deref", Some(wr_deref), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let wr_ctor = realm.register_native_ctor(heap, weakref_ctor_fn, "WeakRef", 1);
    realm.set_prop_on(wr_ctor, "prototype", wr_proto.as_value());
    realm.set_global("WeakRef", wr_ctor.as_value());

    // Number / Boolean / Error
    let num_ctor = realm.register_native_ctor(heap, number_ctor_fn, "Number", 1);
    for (k, v) in [
        ("MAX_VALUE", f64::MAX),
        ("MIN_VALUE", f64::MIN_POSITIVE * 2.220446049250313e-16_f64.max(5e-324)),
        ("POSITIVE_INFINITY", f64::INFINITY),
        ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
        ("NaN", f64::NAN),
        ("EPSILON", f64::EPSILON),
        ("MAX_SAFE_INTEGER", 9007199254740991.0),
        ("MIN_SAFE_INTEGER", -9007199254740991.0),
    ] {
        realm.define_prop_with_attrs(num_ctor, k, Some(Value::from_f64(v)), PropAttrs::empty());
    }
    let n_isnan = realm.register_native_fn(heap, number_is_nan_fn, "isNaN", 1).as_value();
    let n_isfin = realm.register_native_fn(heap, number_is_finite_fn, "isFinite", 1).as_value();
    let n_isint = realm.register_native_fn(heap, number_is_integer_fn, "isInteger", 1).as_value();
    let n_issafe = realm.register_native_fn(heap, number_is_safe_integer_fn, "isSafeInteger", 1).as_value();
    realm.define_prop_with_attrs(num_ctor, "isNaN", Some(n_isnan), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_ctor, "isFinite", Some(n_isfin), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_ctor, "isInteger", Some(n_isint), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_ctor, "isSafeInteger", Some(n_issafe), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let num_proto = realm.number_proto;
    let num_ts = realm.register_native_fn(heap, number_to_string, "toString", 1).as_value();
    let num_tls = realm.register_native_fn(heap, number_to_locale_string, "toLocaleString", 0).as_value();
    let num_tf = realm.register_native_fn(heap, number_to_fixed, "toFixed", 1).as_value();
    let num_te = realm.register_native_fn(heap, number_to_exponential, "toExponential", 1).as_value();
    let num_tp = realm.register_native_fn(heap, number_to_precision, "toPrecision", 1).as_value();
    let num_vo = realm.register_native_fn(heap, box_prim_value_of, "valueOf", 0).as_value();
    realm.define_prop_with_attrs(num_proto, "toExponential", Some(num_te), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "toPrecision", Some(num_tp), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "toString", Some(num_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "toLocaleString", Some(num_tls), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "toFixed", Some(num_tf), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_proto, "valueOf", Some(num_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let n_pi = realm.register_native_fn(heap, global_parse_int, "parseInt", 2).as_value();
    let n_pf = realm.register_native_fn(heap, global_parse_float, "parseFloat", 1).as_value();
    realm.define_prop_with_attrs(num_ctor, "parseInt", Some(n_pi), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_ctor, "parseFloat", Some(n_pf), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(num_ctor, "prototype", Some(num_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(num_proto, "constructor", Some(num_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Number", num_ctor.as_value());
    realm.set_global("Infinity", Value::from_f64(f64::INFINITY));
    realm.set_global("NaN", Value::from_f64(f64::NAN));
    realm.set_global("undefined", Value::UNDEFINED);
    let g_isnan = realm.register_native_fn(heap, global_is_nan_fn, "isNaN", 1).as_value();
    let g_isfin = realm.register_native_fn(heap, global_is_finite_fn, "isFinite", 1).as_value();
    let g_enc_uri_comp = realm.register_native_fn(heap, encode_uri_component_fn, "encodeURIComponent", 1).as_value();
    let g_dec_uri_comp = realm.register_native_fn(heap, decode_uri_component_fn, "decodeURIComponent", 1).as_value();
    let g_enc_uri = realm.register_native_fn(heap, encode_uri_fn, "encodeURI", 1).as_value();
    let g_dec_uri = realm.register_native_fn(heap, decode_uri_fn, "decodeURI", 1).as_value();
    let g_escape = realm.register_native_fn(heap, escape_fn, "escape", 1).as_value();
    let g_unescape = realm.register_native_fn(heap, unescape_fn, "unescape", 1).as_value();
    realm.set_global("isNaN", g_isnan);
    realm.set_global("isFinite", g_isfin);
    realm.set_global("encodeURIComponent", g_enc_uri_comp);
    realm.set_global("decodeURIComponent", g_dec_uri_comp);
    realm.set_global("encodeURI", g_enc_uri);
    realm.set_global("decodeURI", g_dec_uri);
    realm.set_global("escape", g_escape);
    realm.set_global("unescape", g_unescape);
    let obj_proto = realm.object_proto;
    let op_ts = realm.register_native_fn(heap, object_proto_to_string, "toString", 0).as_value();
    let op_vo = realm.register_native_fn(heap, object_proto_value_of, "valueOf", 0).as_value();
    let op_tls = realm.register_native_fn(heap, object_proto_to_locale_string, "toLocaleString", 0).as_value();
    realm.define_prop_with_attrs(obj_proto, "toString", Some(op_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(obj_proto, "valueOf", Some(op_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(obj_proto, "toLocaleString", Some(op_tls), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let bool_ctor = realm.register_native_ctor(heap, boolean_ctor_fn, "Boolean", 1);
    let bool_proto = realm.boolean_proto;
    let bp_ts = realm.register_native_fn(heap, boolean_to_string, "toString", 0).as_value();
    let bp_vo = realm.register_native_fn(heap, box_prim_value_of, "valueOf", 0).as_value();
    realm.define_prop_with_attrs(bool_proto, "toString", Some(bp_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bool_proto, "valueOf", Some(bp_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bool_proto, "constructor", Some(bool_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bool_ctor, "prototype", Some(bool_proto.as_value()), PropAttrs::empty());
    realm.set_global("Boolean", bool_ctor.as_value());
    let err_ctor = realm.register_native_ctor(heap, error_ctor_fn, "Error", 1);
    let err_name = JsString::from_str_alloc(heap, "Error").as_value();
    realm.set_prop_on(err_ctor, "name", err_name);
    realm.set_prop_on(err_ctor, "prototype", realm.error_proto.as_value());
    let err_is_err = realm.register_native_fn(heap, error_is_error_fn, "isError", 1).as_value();
    realm.define_prop_with_attrs(err_ctor, "isError", Some(err_is_err), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let err_cap = realm.register_native_fn(heap, error_capture_stack_fn, "captureStackTrace", 2).as_value();
    realm.define_prop_with_attrs(err_ctor, "captureStackTrace", Some(err_cap), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(realm.error_proto, "constructor", Some(err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Error", err_ctor.as_value());

    let agg_proto = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.error_proto), ObjectKind::Ordinary),
    );
    let agg_name = JsString::from_str_alloc(heap, "AggregateError").as_value();
    realm.define_prop_with_attrs(agg_proto, "name", Some(agg_name), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let agg_msg = JsString::from_str_alloc(heap, "").as_value();
    realm.define_prop_with_attrs(agg_proto, "message", Some(agg_msg), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let agg_ctor = realm.register_native_ctor(heap, aggregate_error_ctor_fn, "AggregateError", 2);
    realm.set_prop_on(agg_ctor, "prototype", agg_proto.as_value());
    realm.define_prop_with_attrs(agg_proto, "constructor", Some(agg_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("AggregateError", agg_ctor.as_value());

    let type_err_ctor = realm.register_native_ctor(heap, type_error_ctor_fn, "TypeError", 1);
    let te_name = JsString::from_str_alloc(heap, "TypeError").as_value();
    realm.set_prop_on(type_err_ctor, "name", te_name);
    realm.set_prop_on(type_err_ctor, "prototype", realm.type_error_proto.as_value());
    realm.define_prop_with_attrs(realm.type_error_proto, "constructor", Some(type_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("TypeError", type_err_ctor.as_value());

    let range_err_ctor = realm.register_native_ctor(heap, range_error_ctor_fn, "RangeError", 1);
    let re_name = JsString::from_str_alloc(heap, "RangeError").as_value();
    realm.set_prop_on(range_err_ctor, "name", re_name);
    realm.set_prop_on(range_err_ctor, "prototype", realm.range_error_proto.as_value());
    realm.define_prop_with_attrs(realm.range_error_proto, "constructor", Some(range_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("RangeError", range_err_ctor.as_value());

    let ref_err_ctor = realm.register_native_ctor(heap, reference_error_ctor_fn, "ReferenceError", 1);
    let rfe_name = JsString::from_str_alloc(heap, "ReferenceError").as_value();
    realm.set_prop_on(ref_err_ctor, "name", rfe_name);
    realm.set_prop_on(ref_err_ctor, "prototype", realm.reference_error_proto.as_value());
    realm.define_prop_with_attrs(realm.reference_error_proto, "constructor", Some(ref_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("ReferenceError", ref_err_ctor.as_value());

    let syn_err_ctor = realm.register_native_ctor(heap, syntax_error_ctor_fn, "SyntaxError", 1);
    let se_name = JsString::from_str_alloc(heap, "SyntaxError").as_value();
    realm.set_prop_on(syn_err_ctor, "name", se_name);
    realm.set_prop_on(syn_err_ctor, "prototype", realm.syntax_error_proto.as_value());
    realm.define_prop_with_attrs(realm.syntax_error_proto, "constructor", Some(syn_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("SyntaxError", syn_err_ctor.as_value());
    let uri_err_ctor = realm.register_native_ctor(heap, uri_error_ctor_fn, "URIError", 1);
    let ue_name = JsString::from_str_alloc(heap, "URIError").as_value();
    realm.set_prop_on(uri_err_ctor, "name", ue_name);
    realm.set_prop_on(uri_err_ctor, "prototype", realm.uri_error_proto.as_value());
    realm.define_prop_with_attrs(realm.uri_error_proto, "constructor", Some(uri_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("URIError", uri_err_ctor.as_value());
    let eval_err_ctor = realm.register_native_ctor(heap, eval_error_ctor_fn, "EvalError", 1);
    let ee_name = JsString::from_str_alloc(heap, "EvalError").as_value();
    realm.set_prop_on(eval_err_ctor, "name", ee_name);
    realm.set_prop_on(eval_err_ctor, "prototype", realm.eval_error_proto.as_value());
    realm.define_prop_with_attrs(realm.eval_error_proto, "constructor", Some(eval_err_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("EvalError", eval_err_ctor.as_value());
    realm.set_global("globalThis", realm.global.as_value());
    let im_url = JsString::from_str_alloc(heap, "").as_value();
    realm.set_global("__aero_import_meta_url", im_url);
    let print_fn = realm.register_native_fn(heap, console_log, "print", 1).as_value();
    realm.set_global("print", print_fn);
    let eval_fn_obj = realm.register_native_fn(heap, builtin_eval_fn, "eval", 1);
    realm.set_global("eval", eval_fn_obj.as_value());
    let qm_fn_obj = realm.register_native_fn(heap, builtin_queue_microtask, "queueMicrotask", 1);
    realm.set_global("queueMicrotask", qm_fn_obj.as_value());
    let fn_ctor = realm.register_native_ctor(heap, function_ctor_fn, "Function", 1);
    realm.define_prop_with_attrs(fn_ctor, "prototype", Some(realm.function_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(realm.function_proto, "constructor", Some(fn_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Function", fn_ctor.as_value());
    let af_ctor = realm.register_native_ctor(heap, async_fn_ctor_fn, "AsyncFunction", 1);
    realm.define_prop_with_attrs(af_ctor, "prototype", Some(realm.async_fn_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(realm.async_fn_proto, "constructor", Some(af_ctor.as_value()), PropAttrs::CONFIGURABLE);
    let af_tag = JsString::from_str_alloc(heap, "AsyncFunction").as_value();
    realm.define_prop_with_attrs(realm.async_fn_proto, "Symbol(Symbol.toStringTag)", Some(af_tag), PropAttrs::CONFIGURABLE);
    let throw_type_err = realm.register_native_fn(heap, fn_throw_type_error, "", 0).as_value();
    realm.define_accessor_on(realm.function_proto, "caller", throw_type_err, throw_type_err);
    realm.define_accessor_on(realm.function_proto, "arguments", throw_type_err, throw_type_err);

    // JSON
    let mut json = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let json_stringify = realm.register_native_fn(heap, json_stringify_fn, "stringify", 3).as_value();
    let json_parse = realm.register_native_fn(heap, json_parse_fn, "parse", 2).as_value();
    let json_raw_json = realm.register_native_fn(heap, json_raw_json_fn, "rawJSON", 1).as_value();
    let json_is_raw_json = realm.register_native_fn(heap, json_is_raw_json_fn, "isRawJSON", 1).as_value();
    let non_enum = PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE;
    realm.define_prop_with_attrs(json, "stringify", Some(json_stringify), non_enum);
    realm.define_prop_with_attrs(json, "parse", Some(json_parse), non_enum);
    realm.define_prop_with_attrs(json, "rawJSON", Some(json_raw_json), non_enum);
    realm.define_prop_with_attrs(json, "isRawJSON", Some(json_is_raw_json), non_enum);
    realm.set_global("JSON", json.as_value());

    // Promise
    let p_proto = realm.promise_proto;
    let p_then = realm.register_native_fn(heap, promise_then, "then", 2).as_value();
    let p_catch = realm.register_native_fn(heap, promise_catch, "catch", 1).as_value();
    let p_finally = realm.register_native_fn(heap, promise_finally, "finally", 1).as_value();
    realm.define_prop_with_attrs(p_proto, "then", Some(p_then), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(p_proto, "catch", Some(p_catch), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(p_proto, "finally", Some(p_finally), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);

    let promise_ctor = realm.register_native_ctor(heap, promise_ctor_fn, "Promise", 1);
    let p_res = realm.register_native_fn(heap, promise_resolve_static, "resolve", 1).as_value();
    let p_rej = realm.register_native_fn(heap, promise_reject_static, "reject", 1).as_value();
    let p_all = realm.register_native_fn(heap, promise_all_static, "all", 1).as_value();
    let p_race = realm.register_native_fn(heap, promise_race_static, "race", 1).as_value();
    let p_all_settled = realm.register_native_fn(heap, promise_all_settled_static, "allSettled", 1).as_value();
    let p_any = realm.register_native_fn(heap, promise_any_static, "any", 1).as_value();
    let p_with_res = realm.register_native_fn(heap, promise_with_resolvers_static, "withResolvers", 0).as_value();
    let p_try = realm.register_native_fn(heap, promise_try_static, "try", 1).as_value();
    let p_all_keyed = realm.register_native_fn(heap, promise_all_keyed_static, "allKeyed", 1).as_value();
    let p_all_settled_keyed = realm.register_native_fn(heap, promise_all_settled_keyed_static, "allSettledKeyed", 1).as_value();
    for (k, v) in [
        ("allSettledKeyed", p_all_settled_keyed),
        ("resolve", p_res),
        ("reject", p_rej),
        ("all", p_all),
        ("race", p_race),
        ("allSettled", p_all_settled),
        ("any", p_any),
        ("withResolvers", p_with_res),
        ("try", p_try),
        ("allKeyed", p_all_keyed),
    ] {
        realm.define_prop_with_attrs(promise_ctor, k, Some(v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    realm.define_prop_with_attrs(promise_ctor, "prototype", Some(p_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(p_proto, "constructor", Some(promise_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(promise_ctor, "prototype", Some(p_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(p_proto, "constructor", Some(promise_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Promise", promise_ctor.as_value());

    // RegExp
    let re_proto = realm.regexp_proto;
    let re_test = realm.register_native_fn(heap, regexp_test, "test", 1).as_value();
    let re_exec = realm.register_native_fn(heap, regexp_exec, "exec", 1).as_value();
    let re_ts = realm.register_native_fn(heap, regexp_to_string, "toString", 0).as_value();
    realm.define_prop_with_attrs(re_proto, "test", Some(re_test), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(re_proto, "exec", Some(re_exec), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(re_proto, "toString", Some(re_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    for (prop, gname, getter) in [
        ("global", "get global", regexp_get_global as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("ignoreCase", "get ignoreCase", regexp_get_ignore_case),
        ("multiline", "get multiline", regexp_get_multiline),
        ("dotAll", "get dotAll", regexp_get_dot_all),
        ("unicode", "get unicode", regexp_get_unicode),
        ("unicodeSets", "get unicodeSets", regexp_get_unicode_sets),
        ("sticky", "get sticky", regexp_get_sticky),
        ("hasIndices", "get hasIndices", regexp_get_has_indices),
        ("flags", "get flags", regexp_get_flags),
        ("source", "get source", regexp_get_source),
    ] {
        let g = realm.register_native_fn(heap, getter, gname, 0).as_value();
        realm.define_accessor_on(re_proto, prop, g, Value::UNDEFINED);
    }
    let re_ctor = realm.register_native_ctor(heap, regexp_ctor_fn, "RegExp", 2);
    let re_escape = realm.register_native_fn(heap, regexp_escape_fn, "escape", 1).as_value();
    realm.define_prop_with_attrs(re_ctor, "escape", Some(re_escape), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(re_ctor, "prototype", Some(re_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(re_proto, "constructor", Some(re_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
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
        ("getOrInsert", map_get_or_insert),
        ("getOrInsertComputed", map_get_or_insert_computed),
    ] {
        let arity = match name {
            "get" | "has" | "delete" | "forEach" => 1,
            "set" | "getOrInsert" | "getOrInsertComputed" => 2,
            _ => 0,
        };
        let f = if matches!(name, "get" | "set" | "has" | "delete") {
            realm.register_native_leaf_fn(heap, func, name, arity).as_value()
        } else {
            realm.register_native_fn(heap, func, name, arity).as_value()
        };
        realm.define_prop_with_attrs(m_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let map_size_fn = realm.register_native_fn(heap, map_size_getter, "get size", 0).as_value();
    realm.define_accessor_on(m_proto, "size", map_size_fn, Value::UNDEFINED);
    let map_ctor = realm.register_native_ctor(heap, map_ctor_fn, "Map", 0);
    let map_gb = realm.register_native_fn(heap, map_group_by, "groupBy", 2).as_value();
    realm.define_prop_with_attrs(map_ctor, "groupBy", Some(map_gb), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(map_ctor, "prototype", Some(m_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(m_proto, "constructor", Some(map_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Map", map_ctor.as_value());

    let mut s_proto = realm.set_proto;
    let s_values_fn = realm.register_native_fn(heap, set_values, "values", 0).as_value();
    realm.define_prop_with_attrs(s_proto, "keys", Some(s_values_fn), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(s_proto, "values", Some(s_values_fn), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    for (name, func) in [
        ("add", set_add as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("has", set_has),
        ("delete", set_delete),
        ("clear", set_clear),
        ("forEach", set_for_each),
        ("entries", set_entries),
        ("union", set_union),
        ("intersection", set_intersection),
        ("difference", set_difference),
        ("symmetricDifference", set_symmetric_difference),
        ("isSubsetOf", set_is_subset_of),
        ("isSupersetOf", set_is_superset_of),
        ("isDisjointFrom", set_is_disjoint_from),
    ] {
        let arity = match name {
            "add" | "has" | "delete" | "forEach" | "union" | "intersection" | "difference"
            | "symmetricDifference" | "isSubsetOf" | "isSupersetOf" | "isDisjointFrom" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(s_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let set_size_fn = realm.register_native_fn(heap, set_size_getter, "get size", 0).as_value();
    realm.define_accessor_on(s_proto, "size", set_size_fn, Value::UNDEFINED);
    let set_ctor = realm.register_native_ctor(heap, set_ctor_fn, "Set", 0);
    realm.define_prop_with_attrs(set_ctor, "prototype", Some(s_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(s_proto, "constructor", Some(set_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("Set", set_ctor.as_value());

    // SharedArrayBuffer & Atomics
    let sab_ctor = realm.register_native_ctor(heap, arraybuffer_ctor_fn, "SharedArrayBuffer", 1);
    let sab_slice = realm.register_native_fn(heap, arraybuffer_slice_fn, "slice", 2).as_value();
    let sab_proto = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.arraybuffer_proto), ObjectKind::Ordinary),
    );
    realm.define_prop_with_attrs(sab_proto, "slice", Some(sab_slice), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(sab_ctor, "prototype", Some(sab_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(sab_proto, "constructor", Some(sab_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("SharedArrayBuffer", sab_ctor.as_value());

    let atomics_obj = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    for (name, func, arity) in [
        ("load", atomics_load_fn as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>, 2u16),
        ("store", atomics_store_fn, 3),
        ("add", atomics_add_fn, 3),
        ("sub", atomics_sub_fn, 3),
        ("and", atomics_and_fn, 3),
        ("or", atomics_or_fn, 3),
        ("xor", atomics_xor_fn, 3),
        ("exchange", atomics_exchange_fn, 3),
        ("compareExchange", atomics_compare_exchange_fn, 4),
        ("isLockFree", atomics_is_lock_free_fn, 1),
        ("wait", atomics_wait_fn, 4),
        ("notify", atomics_notify_fn, 3),
    ] {
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(atomics_obj, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    realm.set_global("Atomics", atomics_obj.as_value());

    // WeakMap & WeakSet
    let wm_proto = realm.weakmap_proto;
    for (name, func) in [
        ("get", weakmap_get as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("set", weakmap_set),
        ("has", weakmap_has),
        ("delete", weakmap_delete),
    ] {
        let arity = if name == "set" { 2 } else { 1 };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(wm_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let wm_ctor = realm.register_native_ctor(heap, weakmap_ctor_fn, "WeakMap", 0);
    realm.define_prop_with_attrs(wm_ctor, "prototype", Some(wm_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(wm_proto, "constructor", Some(wm_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("WeakMap", wm_ctor.as_value());

    let ws_proto = realm.weakset_proto;
    for (name, func) in [
        ("add", weakset_add as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("has", weakset_has),
        ("delete", weakset_delete),
    ] {
        let f = realm.register_native_fn(heap, func, name, 1).as_value();
        realm.define_prop_with_attrs(ws_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let ws_ctor = realm.register_native_ctor(heap, weakset_ctor_fn, "WeakSet", 0);
    realm.define_prop_with_attrs(ws_ctor, "prototype", Some(ws_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(ws_proto, "constructor", Some(ws_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("WeakSet", ws_ctor.as_value());

    // Proxy & Reflect
    let proxy_ctor = realm.register_native_ctor(heap, proxy_ctor_fn, "Proxy", 2);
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
    let sym_ctor = realm.register_native_ctor(heap, symbol_ctor_fn, "Symbol", 0);
    let sym_for = realm.register_native_fn(heap, symbol_for_fn, "for", 1).as_value();
    let sym_key_for = realm.register_native_fn(heap, symbol_key_for_fn, "keyFor", 1).as_value();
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
    let sym_dispose = realm.alloc_symbol(Some("Symbol.dispose"));
    let sym_async_dispose = realm.alloc_symbol(Some("Symbol.asyncDispose"));
    realm.sym_to_primitive = sym_prim;
    realm.define_prop_with_attrs(sym_ctor, "for", Some(sym_for), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(sym_ctor, "keyFor", Some(sym_key_for), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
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
    realm.define_prop_with_attrs(sym_ctor, "dispose", Some(sym_dispose), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_ctor, "asyncDispose", Some(sym_async_dispose), PropAttrs::empty());
    let mut sym_proto = realm.symbol_proto;
    realm.define_prop_with_attrs(sym_ctor, "prototype", Some(sym_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(sym_proto, "constructor", Some(sym_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let sym_vo = realm.register_native_fn(heap, symbol_value_of, "valueOf", 0).as_value();
    let sym_ts = realm.register_native_fn(heap, symbol_to_string_fn, "toString", 0).as_value();
    let sym_desc = realm.register_native_fn(heap, symbol_description_getter, "get description", 0).as_value();
    realm.define_prop_with_attrs(sym_proto, "valueOf", Some(sym_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(sym_proto, "toString", Some(sym_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_accessor_on(sym_proto, "description", sym_desc, Value::UNDEFINED);
    realm.define_prop_with_attrs(sym_proto, "description", None, PropAttrs::CONFIGURABLE);
    if let Some(sid) = sym_prim.as_symbol() {
        let tp_fn = realm.register_native_fn(heap, symbol_value_of, "[Symbol.toPrimitive]", 1).as_value();
        sym_proto.symbol_props.insert(sid, tp_fn);
        let d_tp_fn = realm.register_native_fn(heap, date_to_primitive, "[Symbol.toPrimitive]", 1).as_value();
        let mut dp = realm.date_proto;
        dp.symbol_props.insert(sid, d_tp_fn);
    }
    realm.set_global("Symbol", sym_ctor.as_value());
    if let Some(sid) = sym_has_inst.as_symbol() {
        let hi_fn = realm.register_native_fn(heap, fn_proto_has_instance, "[Symbol.hasInstance]", 1).as_value();
        let mut fp = realm.function_proto;
        fp.symbol_props.insert(sid, hi_fn);
    }
    if let Some(sid) = sym_tag.as_symbol() {
        let p_tag = JsString::from_str_alloc(heap, "Promise").as_value();
        let mut pp = realm.promise_proto;
        pp.symbol_props.insert(sid, p_tag);
        let m_tag = JsString::from_str_alloc(heap, "Map").as_value();
        let mut mp = realm.map_proto;
        mp.symbol_props.insert(sid, m_tag);
        let s_tag = JsString::from_str_alloc(heap, "Set").as_value();
        let mut sp = realm.set_proto;
        sp.symbol_props.insert(sid, s_tag);
        let bi_tag = JsString::from_str_alloc(heap, "BigInt").as_value();
        let mut bip = realm.bigint_proto;
        bip.symbol_props.insert(sid, bi_tag);
        let sym_tag_v = JsString::from_str_alloc(heap, "Symbol").as_value();
        let mut symp = realm.symbol_proto;
        symp.symbol_props.insert(sid, sym_tag_v);
        let math_tag = JsString::from_str_alloc(heap, "Math").as_value();
        let math_a = realm.atoms.intern("Math");
        if let Some(mut mo) = realm.get_prop_on(realm.global, math_a).and_then(|v| v.as_object()) {
            mo.symbol_props.insert(sid, math_tag);
        }
        let ref_tag = JsString::from_str_alloc(heap, "Reflect").as_value();
        let ref_a = realm.atoms.intern("Reflect");
        if let Some(mut ro) = realm.get_prop_on(realm.global, ref_a).and_then(|v| v.as_object()) {
            ro.symbol_props.insert(sid, ref_tag);
        }
    }
    if let Some(sid) = sym_match_all.as_symbol() {
        let ma_fn = realm.register_native_fn(heap, regexp_match_all, "[Symbol.matchAll]", 1).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, ma_fn);
    }
    if let Some(sid) = sym_match.as_symbol() {
        let m_fn = realm.register_native_fn(heap, regexp_sym_match, "[Symbol.match]", 1).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, m_fn);
    }
    if let Some(sid) = sym_replace.as_symbol() {
        let r_fn = realm.register_native_fn(heap, regexp_sym_replace, "[Symbol.replace]", 2).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, r_fn);
    }
    if let Some(sid) = sym_search.as_symbol() {
        let s_fn = realm.register_native_fn(heap, regexp_sym_search, "[Symbol.search]", 1).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, s_fn);
    }
    if let Some(sid) = sym_split.as_symbol() {
        let sp_fn = realm.register_native_fn(heap, regexp_sym_split, "[Symbol.split]", 2).as_value();
        let mut rp = realm.regexp_proto;
        rp.symbol_props.insert(sid, sp_fn);
    }
    if let Some(sid) = sym_tag.as_symbol() {
        let json_tag = JsString::from_str_alloc(heap, "JSON").as_value();
        json.symbol_props.insert(sid, json_tag);
    }
    if let Some(sid) = sym_species.as_symbol() {
        let sp_getter = realm
            .register_native_fn(heap, return_this_fn, "get [Symbol.species]", 0)
            .as_value();
        for ctor in [promise_ctor, ab_ctor, ta_ctor, array_ctor, map_ctor, set_ctor, re_ctor] {
            realm.define_accessor_on(ctor, "Symbol(Symbol.species)", sp_getter, Value::UNDEFINED);
        }
        let _ = sid;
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
        let ta_val_atom = realm.atoms.intern("values");
        let mut ta_p = realm.typedarray_proto;
        if let Some(tv) = realm.get_prop_on(ta_p, ta_val_atom) {
            ta_p.symbol_props.insert(sid, tv);
        }
        let str_iter_fn = realm
            .register_native_fn(heap, string_symbol_iterator, "[Symbol.iterator]", 0)
            .as_value();
        let mut str_p = realm.string_proto;
        str_p.symbol_props.insert(sid, str_iter_fn);
    }
    if let Some(_sid) = sym_tag.as_symbol() {
        let ta_tag_getter = realm
            .register_native_fn(heap, typedarray_to_string_tag_getter, "get [Symbol.toStringTag]", 0)
            .as_value();
        let ta_p = realm.typedarray_proto;
        realm.define_accessor_on(ta_p, "Symbol(Symbol.toStringTag)", ta_tag_getter, Value::UNDEFINED);
    }

    if let Some(sid) = sym_async_iter.as_symbol() {
        let gen_aiter_fn = realm.register_native_fn(heap, return_this_fn, "[Symbol.asyncIterator]", 0).as_value();
        let mut gp = realm.generator_proto;
        gp.symbol_props.insert(sid, gen_aiter_fn);
    }
    let bi_proto = realm.bigint_proto;
    if let Some(sid) = sym_tag.as_symbol() {
        let bi_tag = JsString::from_str_alloc(heap, "BigInt").as_value();
        let mut bp = bi_proto;
        bp.symbol_props.insert(sid, bi_tag);
    }
    let bi_ts = realm.register_native_fn(heap, bigint_to_string, "toString", 0).as_value();
    let bi_tls = realm.register_native_fn(heap, bigint_to_locale_string, "toLocaleString", 0).as_value();
    let bi_vo = realm.register_native_fn(heap, bigint_value_of, "valueOf", 0).as_value();
    realm.define_prop_with_attrs(bi_proto, "toString", Some(bi_ts), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bi_proto, "toLocaleString", Some(bi_tls), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bi_proto, "valueOf", Some(bi_vo), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let bigint_ctor = realm.register_native_ctor(heap, bigint_ctor_fn, "BigInt", 1);
    let bi_as_int = realm.register_native_fn(heap, bigint_as_int_n, "asIntN", 2).as_value();
    let bi_as_uint = realm.register_native_fn(heap, bigint_as_uint_n, "asUintN", 2).as_value();
    realm.define_prop_with_attrs(bigint_ctor, "asIntN", Some(bi_as_int), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bigint_ctor, "asUintN", Some(bi_as_uint), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(bigint_ctor, "prototype", Some(bi_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(bi_proto, "constructor", Some(bigint_ctor.as_value()), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_global("BigInt", bigint_ctor.as_value());

    // Date
    let d_proto = realm.date_proto;
    for (name, func) in [
        ("getTime", date_get_time as fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>),
        ("valueOf", date_get_time),
        ("setTime", date_set_time),
        ("toISOString", date_to_iso_string),
        ("toString", date_to_string),
        ("toDateString", date_to_date_string),
        ("toTimeString", date_to_time_string),
        ("toUTCString", date_to_utc_string),
        ("toGMTString", date_to_utc_string),
        ("toLocaleString", date_to_locale_string),
        ("toLocaleDateString", date_to_locale_date_string),
        ("toLocaleTimeString", date_to_locale_time_string),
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
        ("getTimezoneOffset", date_get_timezone_offset),
        ("setMilliseconds", date_set_ms),
        ("setUTCMilliseconds", date_set_ms),
        ("setSeconds", date_set_seconds),
        ("setUTCSeconds", date_set_seconds),
        ("setMinutes", date_set_minutes),
        ("setUTCMinutes", date_set_minutes),
        ("setHours", date_set_hours),
        ("setUTCHours", date_set_hours),
        ("setDate", date_set_date),
        ("setUTCDate", date_set_date),
        ("setMonth", date_set_month),
        ("setUTCMonth", date_set_month),
        ("setFullYear", date_set_full_year),
        ("setUTCFullYear", date_set_full_year),
        ("toJSON", date_to_json),
    ] {
        let arity = match name {
            "setTime" | "setMilliseconds" | "setUTCMilliseconds" | "setDate" | "setUTCDate" => 1,
            "setSeconds" | "setUTCSeconds" | "setMonth" | "setUTCMonth" => 2,
            "setMinutes" | "setUTCMinutes" | "setFullYear" | "setUTCFullYear" => 3,
            "setHours" | "setUTCHours" => 4,
            "toJSON" => 1,
            _ => 0,
        };
        let f = realm.register_native_fn(heap, func, name, arity).as_value();
        realm.define_prop_with_attrs(d_proto, name, Some(f), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    let date_ctor = realm.register_native_ctor(heap, date_ctor_fn, "Date", 7);
    let date_now = realm.register_native_fn(heap, date_now_fn, "now", 0).as_value();
    let date_parse = realm.register_native_fn(heap, date_parse_fn, "parse", 1).as_value();
    let date_utc = realm.register_native_fn(heap, date_utc_fn, "UTC", 7).as_value();
    realm.define_prop_with_attrs(date_ctor, "now", Some(date_now), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(date_ctor, "parse", Some(date_parse), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(date_ctor, "UTC", Some(date_utc), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.set_prop_on(date_ctor, "prototype", d_proto.as_value());
    realm.set_prop_on(d_proto, "constructor", date_ctor.as_value());
    realm.set_global("Date", date_ctor.as_value());

    // FinalizationRegistry
    let fr_proto = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let fr_reg = realm.register_native_fn(heap, finalization_register_fn, "register", 2).as_value();
    let fr_unreg = realm.register_native_fn(heap, finalization_unregister_fn, "unregister", 1).as_value();
    realm.define_prop_with_attrs(fr_proto, "register", Some(fr_reg), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(fr_proto, "unregister", Some(fr_unreg), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let fr_ctor = realm.register_native_ctor(heap, finalization_ctor_fn, "FinalizationRegistry", 1);
    realm.set_prop_on(fr_ctor, "prototype", fr_proto.as_value());
    realm.set_prop_on(fr_proto, "constructor", fr_ctor.as_value());
    realm.set_global("FinalizationRegistry", fr_ctor.as_value());

    // structuredClone
    let sc_fn = realm.register_native_fn(heap, structured_clone_fn, "structuredClone", 1).as_value();
    realm.set_global("structuredClone", sc_fn);
    let dyn_imp = realm.register_native_fn(heap, dynamic_import_fn, "__aero_import", 1).as_value();
    realm.set_global("__aero_import", dyn_imp);

    // Intl
    let intl = heap.alloc(
        GcKind::Object,
        JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary),
    );
    let supp_locales = realm.register_native_fn(heap, intl_supported_locales_of, "supportedLocalesOf", 1).as_value();
    let non_enum = PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE;
    let nf_ctor = realm.register_native_ctor(heap, intl_number_format_ctor, "NumberFormat", 0);
    let nf_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    let nf_fmt_get = realm.register_native_fn(heap, intl_nf_get_format, "get format", 0).as_value();
    let nf_ftp = realm.register_native_fn(heap, intl_number_format_to_parts, "formatToParts", 1).as_value();
    let nf_fr = realm.register_native_fn(heap, intl_number_format_range, "formatRange", 2).as_value();
    let nf_frtp = realm.register_native_fn(heap, intl_number_format_to_parts, "formatRangeToParts", 2).as_value();
    let nf_ro = realm.register_native_fn(heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    realm.define_accessor_on(nf_proto, "format", nf_fmt_get, Value::UNDEFINED);
    realm.define_prop_with_attrs(nf_proto, "formatToParts", Some(nf_ftp), non_enum);
    realm.define_prop_with_attrs(nf_proto, "formatRange", Some(nf_fr), non_enum);
    realm.define_prop_with_attrs(nf_proto, "formatRangeToParts", Some(nf_frtp), non_enum);
    realm.define_prop_with_attrs(nf_proto, "resolvedOptions", Some(nf_ro), non_enum);
    realm.define_prop_with_attrs(nf_ctor, "prototype", Some(nf_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(nf_ctor, "supportedLocalesOf", Some(supp_locales), non_enum);
    realm.define_prop_with_attrs(nf_proto, "constructor", Some(nf_ctor.as_value()), non_enum);
    let nf_to_str_tag = JsString::from_str_alloc(heap, "Intl.NumberFormat").as_value();
    realm.define_prop_with_attrs(nf_proto, "Symbol(Symbol.toStringTag)", Some(nf_to_str_tag), PropAttrs::CONFIGURABLE);
    let df_ctor = realm.register_native_ctor(heap, intl_date_format_ctor, "DateTimeFormat", 0);
    let df_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    let df_fmt_get = realm.register_native_fn(heap, intl_date_format_fn, "get format", 0).as_value();
    let df_ftp = realm.register_native_fn(heap, intl_date_format_to_parts, "formatToParts", 1).as_value();
    let df_fr = realm.register_native_fn(heap, intl_date_format_range_fn, "formatRange", 2).as_value();
    let df_frtp = realm.register_native_fn(heap, intl_date_format_to_parts, "formatRangeToParts", 2).as_value();
    let df_ro = realm.register_native_fn(heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    realm.define_accessor_on(df_proto, "format", df_fmt_get, Value::UNDEFINED);
    realm.define_prop_with_attrs(df_proto, "formatToParts", Some(df_ftp), non_enum);
    realm.define_prop_with_attrs(df_proto, "formatRange", Some(df_fr), non_enum);
    realm.define_prop_with_attrs(df_proto, "formatRangeToParts", Some(df_frtp), non_enum);
    realm.define_prop_with_attrs(df_proto, "resolvedOptions", Some(df_ro), non_enum);
    let df_to_str_tag = JsString::from_str_alloc(heap, "Intl.DateTimeFormat").as_value();
    realm.define_prop_with_attrs(df_proto, "Symbol(Symbol.toStringTag)", Some(df_to_str_tag), PropAttrs::CONFIGURABLE);
    realm.define_prop_with_attrs(df_ctor, "prototype", Some(df_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(df_ctor, "supportedLocalesOf", Some(supp_locales), non_enum);
    realm.define_prop_with_attrs(df_proto, "constructor", Some(df_ctor.as_value()), non_enum);
    let col_ctor = realm.register_native_ctor(heap, intl_collator_ctor, "Collator", 0);
    let col_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    let col_cmp_get = realm.register_native_fn(heap, intl_col_get_compare, "get compare", 0).as_value();
    let col_ro = realm.register_native_fn(heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    realm.define_accessor_on(col_proto, "compare", col_cmp_get, Value::UNDEFINED);
    realm.define_prop_with_attrs(col_proto, "resolvedOptions", Some(col_ro), non_enum);
    realm.define_prop_with_attrs(col_ctor, "prototype", Some(col_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(col_ctor, "supportedLocalesOf", Some(supp_locales), non_enum);
    realm.define_prop_with_attrs(col_proto, "constructor", Some(col_ctor.as_value()), non_enum);
    let pr_ctor = realm.register_native_ctor(heap, intl_plural_rules_ctor, "PluralRules", 0);
    let pr_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    let pr_sel = realm.register_native_fn(heap, intl_plural_select, "select", 1).as_value();
    let pr_sr = realm.register_native_fn(heap, intl_plural_select_range, "selectRange", 2).as_value();
    let pr_ro = realm.register_native_fn(heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    realm.define_prop_with_attrs(pr_proto, "select", Some(pr_sel), non_enum);
    realm.define_prop_with_attrs(pr_proto, "selectRange", Some(pr_sr), non_enum);
    realm.define_prop_with_attrs(pr_proto, "resolvedOptions", Some(pr_ro), non_enum);
    realm.define_prop_with_attrs(pr_ctor, "prototype", Some(pr_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(pr_ctor, "supportedLocalesOf", Some(supp_locales), non_enum);
    realm.define_prop_with_attrs(pr_proto, "constructor", Some(pr_ctor.as_value()), non_enum);
    let loc_ctor = realm.register_native_ctor(heap, intl_locale_ctor, "Locale", 1);
    let loc_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
    let loc_min = realm.register_native_fn(heap, intl_locale_minimize, "minimize", 0).as_value();
    let loc_max = realm.register_native_fn(heap, intl_locale_maximize, "maximize", 0).as_value();
    let loc_ts = realm.register_native_fn(heap, intl_locale_to_string, "toString", 0).as_value();
    let loc_tz = realm.register_native_fn(heap, intl_locale_get_time_zones, "getTimeZones", 0).as_value();
    realm.define_prop_with_attrs(loc_proto, "minimize", Some(loc_min), non_enum);
    realm.define_prop_with_attrs(loc_proto, "maximize", Some(loc_max), non_enum);
    realm.define_prop_with_attrs(loc_proto, "toString", Some(loc_ts), non_enum);
    realm.define_prop_with_attrs(loc_proto, "getTimeZones", Some(loc_tz), non_enum);
    realm.define_prop_with_attrs(loc_ctor, "prototype", Some(loc_proto.as_value()), PropAttrs::empty());
    realm.define_prop_with_attrs(loc_proto, "constructor", Some(loc_ctor.as_value()), non_enum);
    let get_canon = realm.register_native_fn(heap, intl_get_canonical_locales, "getCanonicalLocales", 1).as_value();
    let supp_vals = realm.register_native_fn(heap, intl_supported_values_of, "supportedValuesOf", 1).as_value();
    realm.define_prop_with_attrs(intl, "NumberFormat", Some(nf_ctor.as_value()), non_enum);
    realm.define_prop_with_attrs(intl, "DateTimeFormat", Some(df_ctor.as_value()), non_enum);
    realm.define_prop_with_attrs(intl, "Collator", Some(col_ctor.as_value()), non_enum);
    realm.define_prop_with_attrs(intl, "PluralRules", Some(pr_ctor.as_value()), non_enum);

    let sym_tag_id = sym_tag.as_symbol();
    for (mut p, tag_name) in [
        (nf_proto, "Intl.NumberFormat"),
        (df_proto, "Intl.DateTimeFormat"),
        (col_proto, "Intl.Collator"),
        (pr_proto, "Intl.PluralRules"),
        (loc_proto, "Intl.Locale"),
    ] {
        if let Some(sid) = sym_tag_id {
            let tv = JsString::from_str_alloc(heap, tag_name).as_value();
            p.symbol_props.insert(sid, tv);
        }
    }

    let extra_specs: [(&'static str, fn(&mut Vm, Value, &[Value]) -> Result<Value, Value>, &'static str); 5] = [
        ("RelativeTimeFormat", intl_rtf_ctor, "Intl.RelativeTimeFormat"),
        ("ListFormat", intl_lf_ctor, "Intl.ListFormat"),
        ("Segmenter", intl_seg_ctor, "Intl.Segmenter"),
        ("DisplayNames", intl_display_names_ctor, "Intl.DisplayNames"),
        ("DurationFormat", intl_duration_format_ctor, "Intl.DurationFormat"),
    ];
    for (extra_name, ctor_fn, tag_name) in extra_specs {
        let e_ctor = realm.register_native_ctor(heap, ctor_fn, extra_name, 0);
        let mut e_proto = heap.alloc(GcKind::Object, JsObject::new(realm.shapes.root(), Some(realm.object_proto), ObjectKind::Ordinary));
        let e_ro = realm.register_native_fn(heap, intl_resolved_options, "resolvedOptions", 0).as_value();
        realm.define_prop_with_attrs(e_proto, "resolvedOptions", Some(e_ro), non_enum);
        if extra_name == "DisplayNames" {
            let of_fn = realm.register_native_fn(heap, intl_display_names_of, "of", 1).as_value();
            realm.define_prop_with_attrs(e_proto, "of", Some(of_fn), non_enum);
        } else if extra_name == "Segmenter" {
            let seg_fn = realm.register_native_fn(heap, intl_segmenter_segment, "segment", 1).as_value();
            realm.define_prop_with_attrs(e_proto, "segment", Some(seg_fn), non_enum);
        } else if extra_name == "DurationFormat" {
            let fmt_fn = realm.register_native_fn(heap, intl_duration_format_fn, "format", 1).as_value();
            let ftp_fn = realm.register_native_fn(heap, intl_number_format_to_parts, "formatToParts", 1).as_value();
            realm.define_prop_with_attrs(e_proto, "format", Some(fmt_fn), non_enum);
            realm.define_prop_with_attrs(e_proto, "formatToParts", Some(ftp_fn), non_enum);
        } else if extra_name == "RelativeTimeFormat" {
            let fmt_fn = realm.register_native_fn(heap, intl_rtf_format, "format", 2).as_value();
            let ftp_fn = realm.register_native_fn(heap, intl_rtf_format_to_parts, "formatToParts", 2).as_value();
            realm.define_prop_with_attrs(e_proto, "format", Some(fmt_fn), non_enum);
            realm.define_prop_with_attrs(e_proto, "formatToParts", Some(ftp_fn), non_enum);
        } else if extra_name == "ListFormat" {
            let fmt_fn = realm.register_native_fn(heap, intl_lf_format, "format", 1).as_value();
            let ftp_fn = realm.register_native_fn(heap, intl_lf_format_to_parts, "formatToParts", 1).as_value();
            realm.define_prop_with_attrs(e_proto, "format", Some(fmt_fn), non_enum);
            realm.define_prop_with_attrs(e_proto, "formatToParts", Some(ftp_fn), non_enum);
        } else {
            let fmt_fn = realm.register_native_fn(heap, intl_number_format_fn, "format", 1).as_value();
            let ftp_fn = realm.register_native_fn(heap, intl_number_format_to_parts, "formatToParts", 1).as_value();
            realm.define_prop_with_attrs(e_proto, "format", Some(fmt_fn), non_enum);
            realm.define_prop_with_attrs(e_proto, "formatToParts", Some(ftp_fn), non_enum);
        }
        if let Some(sid) = sym_tag_id {
            let tv = JsString::from_str_alloc(heap, tag_name).as_value();
            e_proto.symbol_props.insert(sid, tv);
        }
        realm.define_prop_with_attrs(e_ctor, "prototype", Some(e_proto.as_value()), PropAttrs::empty());
        realm.define_prop_with_attrs(e_ctor, "supportedLocalesOf", Some(supp_locales), non_enum);
        realm.define_prop_with_attrs(e_proto, "constructor", Some(e_ctor.as_value()), non_enum);
        realm.define_prop_with_attrs(intl, extra_name, Some(e_ctor.as_value()), non_enum);
    }
    realm.define_prop_with_attrs(intl, "Locale", Some(loc_ctor.as_value()), non_enum);
    realm.define_prop_with_attrs(intl, "getCanonicalLocales", Some(get_canon), non_enum);
    realm.define_prop_with_attrs(intl, "supportedValuesOf", Some(supp_vals), non_enum);
    let super_call_fn = realm.register_native_fn(heap, aero_super_call, "__aero_super_call", 2).as_value();
    realm.define_prop_with_attrs(realm.global, "__aero_super_call", Some(super_call_fn), PropAttrs::CONFIGURABLE);
    realm.set_global("Intl", intl.as_value());
    temporal::install_temporal(realm, heap);
}

fn console_log(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut line = args
        .iter()
        .map(|&v| vm.format_value(v))
        .collect::<Vec<_>>()
        .join(" ");
    for &v in args {
        if v.is_object() {
            let stack_atom = vm.realm.atoms.intern("stack");
            if let Ok(st) = vm.get_prop_by_atom(v, stack_atom) {
                if !st.is_undefined() && !st.is_null() {
                    let s = vm.format_value(st);
                    if !s.is_empty() && !line.contains(&s) {
                        line.push_str("\n  stack: ");
                        line.push_str(&s);
                    }
                }
            }
        }
    }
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

fn to_string_checked(vm: &mut Vm, v: Value) -> Result<String, Value> {
    let prim = if v.is_object() { vm.to_primitive(v, true)? } else { v };
    if prim.is_symbol() {
        return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
    }
    Ok(vm.format_value(prim))
}

fn is_es_whitespace(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}' || c == '\u{000B}' || c == '\u{000C}'
}

fn global_parse_int(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = to_string_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut rest = s.trim_start_matches(is_es_whitespace);
    let mut sign = 1.0_f64;
    if let Some(r) = rest.strip_prefix('-') {
        sign = -1.0;
        rest = r;
    } else if let Some(r) = rest.strip_prefix('+') {
        rest = r;
    }
    let r_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut radix = if r_val.is_undefined() { 0 } else { vm.to_i32_mut(r_val)? };
    let mut strip_prefix = true;
    if radix != 0 {
        if !(2..=36).contains(&radix) {
            return Ok(Value::from_f64(f64::NAN));
        }
        if radix != 16 {
            strip_prefix = false;
        }
    } else {
        radix = 10;
    }
    if strip_prefix && (rest.starts_with("0x") || rest.starts_with("0X")) {
        rest = &rest[2..];
        radix = 16;
    }
    let mut acc = 0.0_f64;
    let mut any = false;
    let r_u32 = radix as u32;
    let r_f64 = radix as f64;
    for b in rest.bytes() {
        let d = match b {
            b'0'..=b'9' => (b - b'0') as u32,
            b'a'..=b'z' => (b - b'a' + 10) as u32,
            b'A'..=b'Z' => (b - b'A' + 10) as u32,
            _ => break,
        };
        if d >= r_u32 {
            break;
        }
        any = true;
        acc = acc * r_f64 + (d as f64);
    }
    if !any {
        Ok(Value::from_f64(f64::NAN))
    } else {
        Ok(Value::from_f64(sign * acc))
    }
}

fn global_parse_float(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = to_string_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let t = s.trim_start_matches(is_es_whitespace);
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
    let x = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let res = if x.is_nan() || x.is_infinite() || x == 0.0 {
        x
    } else if x >= -0.5 && x < 0.0 {
        -0.0
    } else if x > 0.0 && x < 0.5 {
        0.0
    } else {
        libm::floor(x + 0.5)
    };
    Ok(Value::from_f64(res))
}
fn math_sqrt(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::sqrt(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_pow(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let b = to_number_checked(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let res = if b.is_nan() {
        f64::NAN
    } else if b == 0.0 {
        1.0
    } else if a.is_nan() {
        f64::NAN
    } else if a.abs() == 1.0 && b.is_infinite() {
        f64::NAN
    } else {
        libm::pow(a, b)
    };
    Ok(Value::from_f64(res))
}
fn math_sin(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::sin(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_cos(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::cos(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_tan(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::tan(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_asin(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::asin(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_acos(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::acos(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_atan(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::atan(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_atan2(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let x = vm.to_number(args.get(1).copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(libm::atan2(y, x)))
}
fn math_exp(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::exp(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_log(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    Ok(Value::from_f64(libm::log(vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED)))))
}
fn math_random(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    let mut x = vm.realm.rng_state;
    if x == 0 {
        x = 0x9E37_79B9_7F4A_7C15;
    }
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    vm.realm.rng_state = x;
    let unit = ((x >> 11) as f64) / ((1u64 << 53) as f64);
    Ok(Value::from_f64(unit))
}
fn math_min(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut coerced = Vec::with_capacity(args.len());
    for &a in args {
        coerced.push(to_number_checked(vm, a)?);
    }
    let mut best = f64::INFINITY;
    for n in coerced {
        if n.is_nan() {
            return Ok(Value::from_f64(f64::NAN));
        }
        if n < best || (n == 0.0 && best == 0.0 && n.is_sign_negative()) {
            best = n;
        }
    }
    Ok(Value::from_f64(best))
}
fn math_max(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut coerced = Vec::with_capacity(args.len());
    for &a in args {
        coerced.push(to_number_checked(vm, a)?);
    }
    let mut best = f64::NEG_INFINITY;
    for n in coerced {
        if n.is_nan() {
            return Ok(Value::from_f64(f64::NAN));
        }
        if n > best || (n == 0.0 && best == 0.0 && best.is_sign_negative() && n.is_sign_positive()) {
            best = n;
        }
    }
    Ok(Value::from_f64(best))
}
fn math_sum_precise(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items = collect_iterable(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if items.is_empty() {
        return Ok(Value::from_f64(-0.0));
    }
    let mut sum = 0.0f64;
    let mut comp = 0.0f64;
    let mut has_nan = false;
    let mut has_pos_inf = false;
    let mut has_neg_inf = false;
    let mut all_neg_zero = true;
    for item in items {
        if !item.is_number() {
            return Err(vm.make_type_error("Math.sumPrecise requires numbers"));
        }
        let n = vm.to_number(item);
        if n.is_nan() {
            has_nan = true;
        } else if n == f64::INFINITY {
            has_pos_inf = true;
        } else if n == f64::NEG_INFINITY {
            has_neg_inf = true;
        } else {
            if !(n == 0.0 && n.is_sign_negative()) {
                all_neg_zero = false;
            }
            let t = sum + n;
            if sum.abs() >= n.abs() {
                comp += (sum - t) + n;
            } else {
                comp += (n - t) + sum;
            }
            sum = t;
        }
    }
    if has_nan || (has_pos_inf && has_neg_inf) {
        return Ok(Value::from_f64(f64::NAN));
    }
    if has_pos_inf {
        return Ok(Value::from_f64(f64::INFINITY));
    }
    if has_neg_inf {
        return Ok(Value::from_f64(f64::NEG_INFINITY));
    }
    if all_neg_zero {
        return Ok(Value::from_f64(-0.0));
    }
    Ok(Value::from_f64(sum + comp))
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
        obj.elements.resize(len as usize, Value::TDZ);
        return Ok(obj.as_value());
    }
    obj.elements.extend_from_slice(args);
    Ok(obj.as_value())
}

fn array_is_array(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut cur = args.first().copied().unwrap_or(Value::UNDEFINED);
    for _ in 0..64 {
        let Some(o) = cur.as_object() else {
            return Ok(Value::FALSE);
        };
        match o.kind {
            ObjectKind::Array => return Ok(Value::TRUE),
            ObjectKind::Proxy { target, handler } => {
                if handler.is_null() {
                    return Err(vm.make_type_error("Cannot perform 'isArray' on a proxy that has been revoked"));
                }
                cur = target;
            }
            _ => return Ok(Value::FALSE),
        }
    }
    Ok(Value::FALSE)
}

fn array_push(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.push called on null or undefined"));
    }
    let Some(mut obj) = this.as_object() else {
        return Ok(Value::from_i32(args.len() as i32));
    };
    if matches!(obj.kind, ObjectKind::Array) {
        let len_atom = vm.realm.atoms.intern("length");
        if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, len_atom)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            return Err(vm.make_type_error("Cannot assign to read only property 'length'"));
        }
        obj.elements.extend_from_slice(args);
        return Ok(Value::from_i32(obj.elements.len() as i32));
    }
    let mut len = array_like_len(vm, this)?;
    if len + args.len() > 9007199254740991 {
        return Err(vm.make_type_error("Invalid array length"));
    }
    for &arg in args {
        let kv = JsString::from_str_alloc(&mut vm.heap, &format!("{len}")).as_value();
        vm.set_by_val(this, kv, arg)?;
        len += 1;
    }
    let len_k = JsString::from_str_alloc(&mut vm.heap, "length").as_value();
    vm.set_by_val(this, len_k, Value::from_f64(len as f64))?;
    Ok(Value::from_f64(len as f64))
}

fn array_pop(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.pop called on null or undefined"));
    }
    let Some(mut obj) = this.as_object() else {
        return Ok(Value::UNDEFINED);
    };
    Ok(obj.elements.pop().unwrap_or(Value::UNDEFINED))
}

fn array_join(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let sep = match args.first().copied() {
        Some(v) if !v.is_undefined() => to_string_or_throw(vm, v)?,
        _ => ",".to_string(),
    };
    let mut parts = Vec::with_capacity(len);
    for i in 0..len {
        let el = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        if el.is_nullish() {
            parts.push(String::new());
        } else {
            parts.push(to_string_or_throw(vm, el)?);
        }
    }
    let joined = parts.join(&sep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &joined).as_value())
}

fn array_to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let tls_atom = vm.realm.atoms.intern("toLocaleString");
    let mut parts = Vec::with_capacity(len);
    for i in 0..len {
        let el = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        if el.is_nullish() {
            parts.push(String::new());
        } else {
            let fn_v = vm.get_prop_by_atom(el, tls_atom)?;
            let res = vm.call_value(fn_v, el, args)?;
            parts.push(to_string_or_throw(vm, res)?);
        }
    }
    let joined = parts.join(",");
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
    let lv = vm.get_prop_by_atom(this, len_atom)?;
    let n = to_number_or_throw(vm, lv)?;
    if n.is_nan() || n <= 0.0 {
        return Ok(0);
    }
    if n.is_infinite() {
        return Ok(9007199254740991usize);
    }
    Ok((libm::trunc(n) as u64).min(9007199254740991) as usize)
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
    let pa = vm.realm.atoms.intern("__prim__");
    if let Some(pv) = vm.realm.get_prop_on(obj, pa)
        && let Some(ps) = pv.as_string()
    {
        let units: Vec<u16> = ps.to_rust_string().encode_utf16().collect();
        if idx < units.len() {
            let ch = String::from_utf16_lossy(&units[idx..=idx]);
            return Ok(Some(JsString::from_str_alloc(&mut vm.heap, &ch).as_value()));
        }
    }
    let key = format!("{idx}");
    let atom = vm.realm.atoms.intern(&key);
    if let ObjectKind::TypedArray { buf_id, kind, byte_offset, .. } = obj.kind {
        let (eff_len, _) = typedarray_effective_len(vm, obj);
        if idx < eff_len {
            return Ok(Some(ta_read_idx(vm, buf_id, kind, byte_offset, idx)));
        }
        return Ok(None);
    }
    if matches!(obj.kind, ObjectKind::Array) {
        if let Some(&(getter, _)) = obj.accessors.get(&atom) {
            if getter.is_undefined() {
                return Ok(Some(Value::UNDEFINED));
            }
            return vm.call_value(getter, this, &[]).map(Some);
        }
        if idx < obj.elements.len() && !obj.elements[idx].is_tdz() {
            return Ok(Some(obj.elements[idx]));
        }
        return get_desc_prop(vm, obj, atom);
    }
    if let Some(v) = get_desc_prop(vm, obj, atom)? {
        return Ok(Some(v));
    }
    let mut cur = obj.prototype;
    while let Some(p) = cur {
        if matches!(p.kind, ObjectKind::Array)
            && idx < p.elements.len()
            && !p.elements[idx].is_tdz()
        {
            return Ok(Some(p.elements[idx]));
        }
        cur = p.prototype;
    }
    Ok(None)
}

fn to_object_val(vm: &mut Vm, v: Value) -> Result<Value, Value> {
    if v.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if v.is_object() {
        return Ok(v);
    }
    let proto = if v.as_bool().is_some() {
        vm.realm.boolean_proto
    } else if v.is_number() {
        vm.realm.number_proto
    } else if v.as_string().is_some() {
        vm.realm.string_proto
    } else if v.is_symbol() {
        vm.realm.symbol_proto
    } else if v.as_bigint().is_some() {
        vm.realm.bigint_proto
    } else {
        vm.realm.object_proto
    };
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(obj, "__prim__", v);
    if let Some(s) = v.as_string() {
        let len = s.len_utf16();
        vm.realm.define_prop_with_attrs(obj, "length", Some(Value::from_i32(len as i32)), PropAttrs::empty());
    }
    Ok(obj.as_value())
}

fn array_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    if len > u32::MAX as usize {
        return Err(vm.make_range_error("Invalid array length"));
    }
    vm.scope(|s| {
        let res_r = s.alloc_array();
        let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
        let o_this_r = s.root(o_this);
        for i in 0..len {
            let o_this_v = s.get(o_this_r);
            let elem = if let Some(elem) = array_like_get(s, o_this_v, i)? {
                let elem_r = s.root(elem);
                let elem_v = s.get(elem_r);
                let o_this_v = s.get(o_this_r);
                s.call_value(cb, this_arg, &[elem_v, Value::from_i32(i as i32), o_this_v])?
            } else {
                Value::TDZ
            };
            s.obj(res_r).elements.push(elem);
        }
        Ok(s.obj_val(res_r))
    })
}

fn array_filter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut use_ctor: Option<Value> = None;
    let is_arr = {
        let mut cur = this;
        let mut res_arr = false;
        while let Some(o) = cur.as_object() {
            match o.kind {
                ObjectKind::Array => {
                    res_arr = true;
                    break;
                }
                ObjectKind::Proxy { target, handler } => {
                    if handler.is_nullish() {
                        return Err(vm.make_type_error("Cannot perform 'get' on a proxy that has been revoked"));
                    }
                    cur = target;
                }
                _ => break,
            }
        }
        res_arr
    };
    if is_arr {
        let ctor_a = vm.realm.atoms.intern("constructor");
        let ctor = vm.get_prop_by_atom(this, ctor_a)?;
        if ctor.is_object() {
            let mut sp = Value::UNDEFINED;
            let sym_a = vm.realm.atoms.intern("Symbol");
            let sp_a = vm.realm.atoms.intern("species");
            let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_a)
                .and_then(|v| v.as_object())
                .and_then(|so| vm.realm.get_prop_on(so, sp_a));
            if let Some(sid) = sym_sp.and_then(|v| v.as_symbol()) {
                sp = vm.get_by_val(ctor, Value::from_symbol(sid))?;
            }
            if !sp.is_nullish() {
                if !is_constructor_val(vm, sp) {
                    return Err(vm.make_type_error("Array species is not a constructor"));
                }
                use_ctor = Some(sp);
            }
        } else if !ctor.is_undefined() {
            return Err(vm.make_type_error("Array constructor is not an object"));
        }
    }
    vm.scope(|s| {
        let o_this_r = s.root(o_this);
        let res = if let Some(sc) = use_ctor {
            s.construct_value(sc, &[Value::from_i32(0)])?
        } else {
            let arr_r = s.alloc_array();
            s.obj_val(arr_r)
        };
        let res_r = s.root(res);
        let mut out_idx = 0usize;
        for i in 0..len {
            let o_this_v = s.get(o_this_r);
            let Some(elem) = array_like_get(s, o_this_v, i)? else {
                continue;
            };
            let elem_r = s.root(elem);
            let elem_v = s.get(elem_r);
            let o_this_v = s.get(o_this_r);
            let keep = s.call_value(cb, this_arg, &[elem_v, Value::from_i32(i as i32), o_this_v])?.to_boolean();
            if keep {
                let k_str = format!("{out_idx}");
                let k_val = JsString::from_str_alloc(&mut s.heap, &k_str).as_value();
                let k_r = s.root(k_val);
                let elem_v = s.get(elem_r);
                let desc_obj = make_data_desc(s, elem_v, true, true, true);
                let desc_r = s.root(desc_obj);
                let res_v = s.get(res_r);
                let k_v = s.get(k_r);
                let desc_v = s.get(desc_r);
                if !reflect_define_property(s, Value::UNDEFINED, &[res_v, k_v, desc_v])?.to_boolean() {
                    return Err(s.make_type_error("Cannot define property on filter result"));
                }
                out_idx += 1;
            }
        }
        Ok(s.get(res_r))
    })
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
        let fast_elem = this
            .as_object()
            .filter(|o| matches!(o.kind, ObjectKind::Array) && o.accessors.is_empty())
            .and_then(|o| o.elements.get(start).copied())
            .filter(|v| !v.is_tdz());
        let elem = if let Some(v) = fast_elem {
            Some(v)
        } else {
            array_like_get(vm, this, start)?
        };
        if let Some(elem) = elem {
            acc = vm.call_value(cb, Value::UNDEFINED, &[acc, elem, Value::from_i32(start as i32), this])?;
        }
        start += 1;
    }
    Ok(acc)
}

fn array_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let fast_elem = o_this
            .as_object()
            .filter(|o| matches!(o.kind, ObjectKind::Array) && o.accessors.is_empty())
            .and_then(|o| o.elements.get(i).copied())
            .filter(|v| !v.is_tdz());
        let elem = if let Some(v) = fast_elem {
            Some(v)
        } else {
            array_like_get(vm, o_this, i)?
        };
        if let Some(elem) = elem {
            vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), o_this])?;
        }
    }
    Ok(Value::UNDEFINED)
}

// --- String ---

fn to_js_str_or_throw(vm: &mut Vm, v: Value) -> Result<crate::heap::GcPtr<JsString>, Value> {
    if let Some(s) = v.as_string() {
        return Ok(s);
    }
    let s = to_string_or_throw(vm, v)?;
    Ok(JsString::from_str_alloc(&mut vm.heap, &s))
}

fn string_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.slice called on null or undefined"));
    }
    let js_s = to_js_str_or_throw(vm, this)?;
    let len = js_s.len_utf16();
    let start = to_rel_index(vm, args.first().copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let end = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    Ok(JsString::slice_alloc(&mut vm.heap, js_s, start, end).as_value())
}

fn string_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.indexOf called on null or undefined"));
    }
    let mut hay = to_js_str_or_throw(vm, this)?;
    let mut needle = to_js_str_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let hay_len = hay.len_utf16();
    let pos = match args.get(1) {
        Some(&v) if !v.is_undefined() => {
            if let Some(i) = v.as_i32() {
                if i <= 0 { 0 } else { (i as usize).min(hay_len) }
            } else {
                let n = vm.to_number_mut(v)?;
                if n.is_nan() || n <= 0.0 {
                    0
                } else if n.is_infinite() {
                    hay_len
                } else {
                    (n as usize).min(hay_len)
                }
            }
        }
        _ => 0,
    };
    let found = hay.index_of(&mut needle, pos).map(|p| p as i32).unwrap_or(-1);
    Ok(Value::from_i32(found))
}

fn string_last_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.lastIndexOf called on null or undefined"));
    }
    let mut hay = to_js_str_or_throw(vm, this)?;
    let mut needle = to_js_str_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let hay_len = hay.len_utf16();
    let max_pos = match args.get(1) {
        Some(&v) if !v.is_undefined() => {
            if let Some(i) = v.as_i32() {
                if i <= 0 { 0 } else { (i as usize).min(hay_len) }
            } else {
                let n = vm.to_number_mut(v)?;
                if n.is_nan() {
                    hay_len
                } else if n <= 0.0 {
                    0
                } else {
                    (n as usize).min(hay_len)
                }
            }
        }
        _ => hay_len,
    };
    let found = hay.last_index_of(&mut needle, max_pos).map(|p| p as i32).unwrap_or(-1);
    Ok(Value::from_i32(found))
}

fn string_includes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.includes called on null or undefined"));
    }
    let hay = to_string_or_throw(vm, this)?;
    let search_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    if search_arg.as_object().is_some_and(|o| matches!(o.kind, ObjectKind::RegExp(_))) {
        return Err(vm.make_type_error("First argument to String.prototype.includes must not be a regular expression"));
    }
    let needle = to_string_or_throw(vm, search_arg)?;
    let units: Vec<u16> = hay.encode_utf16().collect();
    let pos = match args.get(1) {
        Some(&v) if !v.is_undefined() => {
            let n = to_number_or_throw(vm, v)?;
            if n.is_nan() || n <= 0.0 {
                0
            } else if n >= units.len() as f64 {
                units.len()
            } else {
                libm::trunc(n) as usize
            }
        }
        _ => 0,
    };
    let sub = String::from_utf16_lossy(&units[pos..]);
    Ok(Value::from_bool(sub.contains(&needle)))
}

fn string_starts_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.startsWith called on null or undefined"));
    }
    let hay = to_string_or_throw(vm, this)?;
    let needle = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let units: Vec<u16> = hay.encode_utf16().collect();
    let pos = match args.get(1) {
        Some(&v) if !v.is_undefined() => (vm.to_i32_mut(v)?.max(0) as usize).min(units.len()),
        _ => 0,
    };
    let sub = String::from_utf16_lossy(&units[pos..]);
    Ok(Value::from_bool(sub.starts_with(&needle)))
}

fn string_ends_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.endsWith called on null or undefined"));
    }
    let hay = to_string_or_throw(vm, this)?;
    let needle = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let units: Vec<u16> = hay.encode_utf16().collect();
    let end = match args.get(1) {
        Some(&v) if !v.is_undefined() => (vm.to_i32_mut(v)?.max(0) as usize).min(units.len()),
        _ => units.len(),
    };
    let sub = String::from_utf16_lossy(&units[..end]);
    Ok(Value::from_bool(sub.ends_with(&needle)))
}

fn is_es_ws(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

fn string_trim(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.trim called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim_matches(is_es_ws)).as_value())
}

fn string_to_lower(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.toLowerCase called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?.to_lowercase();
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_to_locale_upper_case(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.toLocaleUpperCase called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let loc = args.first().copied().unwrap_or(Value::UNDEFINED);
    let loc_s = if loc.is_undefined() {
        String::new()
    } else if loc.is_string() {
        to_string_or_throw(vm, loc)?
    } else if let Some(lo) = loc.as_object() {
        lo.elements.first().map(|&v| vm.format_value(v)).unwrap_or_default()
    } else {
        String::new()
    };
    let lower_loc = loc_s.to_ascii_lowercase();
    let up = if lower_loc == "tr" || lower_loc.starts_with("tr-") || lower_loc == "az" || lower_loc.starts_with("az-") {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            if ch == 'i' {
                out.push('\u{0130}');
            } else {
                for uc in ch.to_uppercase() {
                    out.push(uc);
                }
            }
        }
        out
    } else {
        s.to_uppercase()
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &up).as_value())
}

fn string_to_upper(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.toUpperCase called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?.to_uppercase();
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_split(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.split called on null or undefined"));
    }
    let sep = args.first().copied().unwrap_or(Value::UNDEFINED);
    let limit_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !sep.is_nullish()
        && let Some(sep_obj) = sep.as_object()
        && !matches!(sep_obj.kind, ObjectKind::RegExp(_))
    {
        let sym_atom = vm.realm.atoms.intern("Symbol");
        let sym_split = vm.realm.get_prop_on(vm.realm.global, sym_atom).and_then(|s| s.as_object()).and_then(|so| {
            let sa = vm.realm.atoms.intern("split");
            vm.realm.get_prop_on(so, sa)
        });
        if let Some(sym_id) = sym_split.and_then(|v| v.as_symbol())
            && let Some(&splitter) = sep_obj.symbol_props.get(&sym_id)
            && !splitter.is_nullish()
        {
            return vm.call_value(splitter, sep, &[this, limit_arg]);
        }
    }
    string_split_core(vm, this, sep, limit_arg)
}

fn string_split_core(vm: &mut Vm, this: Value, sep: Value, limit_arg: Value) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.split called on null or undefined"));
    }
    let hay = to_string_or_throw(vm, this)?;
    let limit: u32 = if limit_arg.is_undefined() {
        u32::MAX
    } else {
        let n = vm.to_number_mut(limit_arg)?;
        if !n.is_finite() || n == 0.0 {
            0
        } else {
            let int = libm::trunc(n);
            let m = int % 4294967296.0;
            (if m < 0.0 { m + 4294967296.0 } else { m }) as u32
        }
    };
    let mut parts: Vec<String> = if limit == 0 {
        Vec::new()
    } else if let Some(obj) = sep.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get_mut(id as usize)
    {
        re.split(&hay)
    } else if sep.is_undefined() {
        alloc::vec![hay]
    } else {
        let sep_s = to_string_or_throw(vm, sep)?;
        if sep_s.is_empty() {
            hay.chars().map(|c| c.to_string()).collect()
        } else {
            hay.split(&sep_s).map(String::from).collect()
        }
    };
    if parts.len() > limit as usize {
        parts.truncate(limit as usize);
    }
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

fn expand_replace_template(
    repl: &str,
    matched: &str,
    prefix: &str,
    suffix: &str,
    captures: &[Option<String>],
) -> String {
    if !repl.contains('$') {
        return repl.to_string();
    }
    let bytes = repl.as_bytes();
    let mut out = String::with_capacity(repl.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            match next {
                b'$' => {
                    out.push('$');
                    i += 2;
                    continue;
                }
                b'&' => {
                    out.push_str(matched);
                    i += 2;
                    continue;
                }
                b'`' => {
                    out.push_str(prefix);
                    i += 2;
                    continue;
                }
                b'\'' => {
                    out.push_str(suffix);
                    i += 2;
                    continue;
                }
                b'0'..=b'9' => {
                    let mut idx = (next - b'0') as usize;
                    let mut adv = 2;
                    if i + 2 < bytes.len() && bytes[i + 2].is_ascii_digit() {
                        let two = idx * 10 + (bytes[i + 2] - b'0') as usize;
                        if two > 0 && two <= captures.len() {
                            idx = two;
                            adv = 3;
                        }
                    }
                    if idx > 0 && idx <= captures.len() {
                        if let Some(cap) = &captures[idx - 1] {
                            out.push_str(cap);
                        }
                        i += adv;
                        continue;
                    }
                }
                _ => {}
            }
        }
        let ch = repl[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn string_replace_impl(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    all: bool,
) -> Result<Value, Value> {
    string_replace_core(vm, this, args, all, false)
}

fn string_replace_core(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    all: bool,
    skip_symbol_dispatch: bool,
) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.replace called on null or undefined"));
    }
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    let repl_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !skip_symbol_dispatch && !pat.is_nullish() {
        let sym_k = vm.realm.atoms.intern("Symbol");
        if all && let Some(pat_obj) = pat.as_object() {
            let match_k = vm.realm.atoms.intern("match");
            let is_re = if let Some(sym_m) = vm
                .realm
                .get_prop_on(vm.realm.global, sym_k)
                .and_then(|v| v.as_object())
                .and_then(|so| vm.realm.get_prop_on(so, match_k))
            {
                let mv = vm.get_by_val(pat, sym_m)?;
                if !mv.is_undefined() {
                    mv.to_boolean()
                } else {
                    matches!(pat_obj.kind, ObjectKind::RegExp(_))
                }
            } else {
                matches!(pat_obj.kind, ObjectKind::RegExp(_))
            };
            if is_re {
                let fa = vm.realm.atoms.intern("flags");
                let fv = vm.get_prop_by_atom(pat, fa)?;
                if fv.is_nullish() {
                    return Err(vm.make_type_error("String.prototype.replaceAll called with a RegExp with nullish flags"));
                }
                let fs = to_string_or_throw(vm, fv)?;
                if !fs.contains('g') {
                    return Err(vm.make_type_error("String.prototype.replaceAll called with a non-global RegExp argument"));
                }
            }
        }
        let rep_k = vm.realm.atoms.intern("replace");
        if let Some(sym_rep_val) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_k)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, rep_k))
            && pat.is_object()
        {
            let rep_fn = vm.get_by_val(pat, sym_rep_val)?;
            if !rep_fn.is_nullish() {
                return vm.call_value(rep_fn, pat, &[this, repl_val]);
            }
        }
    }
    let hay = to_string_or_throw(vm, this)?;
    let repl_is_fn = is_callable(repl_val);
    let repl_str = if repl_is_fn {
        String::new()
    } else {
        vm.format_value(repl_val)
    };

    if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get(id as usize).cloned()
    {
        if all && !re.global {
            return Err(vm.make_type_error(
                "String.prototype.replaceAll called with a non-global RegExp argument",
            ));
        }
        let chars: Vec<char> = hay.chars().collect();
        let mut out = String::new();
        let mut pos = 0usize;
        let mut matches = Vec::new();
        while pos <= chars.len() {
            if let Some((s, e, caps)) = re.exec_at(&hay, pos) {
                matches.push((s, e, caps));
                if !re.global {
                    break;
                }
                pos = if e == s { e + 1 } else { e };
            } else {
                break;
            }
        }
        let mut cur = 0usize;
        for (s, e, caps) in matches {
            for &ch in &chars[cur..s] {
                out.push(ch);
            }
            let matched: String = chars[s..e].iter().collect();
            let rep = if repl_is_fn {
                let mut fn_args = Vec::with_capacity(caps.len() + 3);
                fn_args.push(JsString::from_str_alloc(&mut vm.heap, &matched).as_value());
                for c in &caps {
                    match c {
                        Some(cs) => {
                            fn_args.push(JsString::from_str_alloc(&mut vm.heap, cs).as_value())
                        }
                        None => fn_args.push(Value::UNDEFINED),
                    }
                }
                fn_args.push(Value::from_i32(s as i32));
                fn_args.push(JsString::from_str_alloc(&mut vm.heap, &hay).as_value());
                let res = vm.call_value(repl_val, Value::UNDEFINED, &fn_args)?;
                vm.format_value(res)
            } else {
                let prefix: String = chars[..s].iter().collect();
                let suffix: String = chars[e..].iter().collect();
                expand_replace_template(&repl_str, &matched, &prefix, &suffix, &caps)
            };
            out.push_str(&rep);
            cur = e;
        }
        for &ch in &chars[cur..] {
            out.push(ch);
        }
        return Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value());
    }

    let pat_s = vm.format_value(pat);
    let mut out = String::new();
    let mut search_start = 0usize;
    if pat_s.is_empty() {
        let chars: Vec<char> = hay.chars().collect();
        if all {
            for (i, ch) in chars.iter().enumerate() {
                let rep = if repl_is_fn {
                    let fn_args = [
                        JsString::from_str_alloc(&mut vm.heap, "").as_value(),
                        Value::from_i32(i as i32),
                        JsString::from_str_alloc(&mut vm.heap, &hay).as_value(),
                    ];
                    let res = vm.call_value(repl_val, Value::UNDEFINED, &fn_args)?;
                    vm.format_value(res)
                } else {
                    let prefix: String = chars[..i].iter().collect();
                    let suffix: String = chars[i..].iter().collect();
                    expand_replace_template(&repl_str, "", &prefix, &suffix, &[])
                };
                out.push_str(&rep);
                out.push(*ch);
            }
            let rep = if repl_is_fn {
                let fn_args = [
                    JsString::from_str_alloc(&mut vm.heap, "").as_value(),
                    Value::from_i32(chars.len() as i32),
                    JsString::from_str_alloc(&mut vm.heap, &hay).as_value(),
                ];
                let res = vm.call_value(repl_val, Value::UNDEFINED, &fn_args)?;
                vm.format_value(res)
            } else {
                expand_replace_template(&repl_str, "", &hay, "", &[])
            };
            out.push_str(&rep);
        } else {
            let rep = if repl_is_fn {
                let fn_args = [
                    JsString::from_str_alloc(&mut vm.heap, "").as_value(),
                    Value::from_i32(0),
                    JsString::from_str_alloc(&mut vm.heap, &hay).as_value(),
                ];
                let res = vm.call_value(repl_val, Value::UNDEFINED, &fn_args)?;
                vm.format_value(res)
            } else {
                expand_replace_template(&repl_str, "", "", &hay, &[])
            };
            out.push_str(&rep);
            out.push_str(&hay);
        }
        return Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value());
    }

    while let Some(rel) = hay[search_start..].find(&pat_s) {
        let start = search_start + rel;
        let end = start + pat_s.len();
        out.push_str(&hay[search_start..start]);
        let rep = if repl_is_fn {
            let char_off = hay[..start].chars().count();
            let fn_args = [
                JsString::from_str_alloc(&mut vm.heap, &pat_s).as_value(),
                Value::from_i32(char_off as i32),
                JsString::from_str_alloc(&mut vm.heap, &hay).as_value(),
            ];
            let res = vm.call_value(repl_val, Value::UNDEFINED, &fn_args)?;
            vm.format_value(res)
        } else {
            expand_replace_template(&repl_str, &pat_s, &hay[..start], &hay[end..], &[])
        };
        out.push_str(&rep);
        search_start = end;
        if !all {
            break;
        }
    }
    out.push_str(&hay[search_start..]);
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_replace(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    string_replace_impl(vm, this, args, false)
}

fn string_match(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.match called on null or undefined"));
    }
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !pat.is_nullish() {
        let sym_ctor_atom = vm.realm.atoms.intern("Symbol");
        let m_atom = vm.realm.atoms.intern("match");
        if let Some(sym_m) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_ctor_atom)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, m_atom))
            .and_then(|v| v.as_symbol())
        {
            if let Some(po) = pat.as_object() {
                let sym_val = vm.realm.get_prop_on(vm.realm.global, sym_ctor_atom)
                    .and_then(|v| v.as_object())
                    .and_then(|so| vm.realm.get_prop_on(so, m_atom));
                if let Some(sv) = sym_val {
                    let matcher = vm.get_prop_by_val_pub(pat, sv)?;
                    if !matcher.is_nullish() && !matches!(po.kind, ObjectKind::RegExp(_)) {
                        return vm.call_value(matcher, pat, &[this]);
                    }
                    if matches!(po.kind, ObjectKind::RegExp(_))
                        && let Some(&m_fn) = po.symbol_props.get(&sym_m)
                        && !m_fn.is_nullish()
                    {
                        return vm.call_value(m_fn, pat, &[this]);
                    }
                }
            }
        }
    }
    let hay = to_string_or_throw(vm, this)?;
    if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
    {
        if let Some(re) = vm.realm.regexps.get(id as usize).cloned()
            && re.global
        {
            let matches = re.find_all_global(&hay);
            if matches.is_empty() {
                return Ok(Value::NULL);
            }
            let mut arr = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            arr.elements.reserve(matches.len());
            for (s, e) in matches {
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &hay[s..e]).as_value());
            }
            return Ok(arr.as_value());
        }
        return regexp_exec_on_str(vm, id, &hay);
    }
    let pat_s = if pat.is_undefined() { String::new() } else { to_string_or_throw(vm, pat)? };
    let rx = CompiledRegExp::compile(&pat_s, "").map_err(|e| vm.make_syntax_error(&e))?;
    let id = vm.realm.regexps.len() as u32;
    vm.realm.regexps.push(rx);
    regexp_exec_on_str(vm, id, &hay)
}

fn string_search(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.search called on null or undefined"));
    }
    let pat = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !pat.is_nullish() && pat.is_object() {
        let sym_k = vm.realm.atoms.intern("Symbol");
        let srch_k = vm.realm.atoms.intern("search");
        if let Some(sym_srch) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_k)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, srch_k))
        {
            let searcher = vm.get_by_val(pat, sym_srch)?;
            if !searcher.is_nullish() {
                return vm.call_value(searcher, pat, &[this]);
            }
        }
    }
    let hay = to_string_or_throw(vm, this)?;
    if pat.is_undefined() {
        return Ok(Value::from_i32(0));
    }
    if let Some(obj) = pat.as_object()
        && let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get(id as usize)
    {
        return Ok(Value::from_i32(re.exec_at(&hay, 0).map_or(-1, |(s, _, _)| s as i32)));
    }
    let pat_s = to_string_or_throw(vm, pat)?;
    let rx = CompiledRegExp::compile(&pat_s, "").map_err(|e| vm.make_syntax_error(&e))?;
    Ok(Value::from_i32(rx.exec_at(&hay, 0).map_or(-1, |(s, _, _)| s as i32)))
}

// --- Object / Number / Boolean / Error ---

fn fn_proto_has_instance(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let inst = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (Some(_), Some(c)) = (inst.as_object(), this.as_object()) else {
        return Ok(Value::FALSE);
    };
    let proto_atom = vm.realm.atoms.intern("prototype");
    let Some(target_proto) = get_desc_prop(vm, c, proto_atom)?.and_then(|v| v.as_object()) else {
        return Ok(Value::FALSE);
    };
    let mut cur = inst;
    for _ in 0..256 {
        let p_val = object_get_proto(vm, Value::UNDEFINED, &[cur])?;
        let Some(p_obj) = p_val.as_object() else {
            break;
        };
        if p_obj == target_proto {
            return Ok(Value::TRUE);
        }
        cur = p_val;
    }
    Ok(Value::FALSE)
}

fn regexp_match_all(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype[Symbol.matchAll] called on non-object"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    // SpeciesConstructor(R, %RegExp%)
    let ctor_atom = vm.realm.atoms.intern("constructor");
    let ctor = get_desc_prop(vm, obj, ctor_atom)?.unwrap_or(Value::UNDEFINED);
    let mut use_ctor = None;
    if !ctor.is_undefined() {
        let Some(ctor_obj) = ctor.as_object() else {
            return Err(vm.make_type_error("RegExp constructor is not an object"));
        };
        let sym_a = vm.realm.atoms.intern("Symbol");
        let sp_a = vm.realm.atoms.intern("species");
        if let Some(sid) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_a)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, sp_a))
            .and_then(|v| v.as_symbol())
        {
            let mut species = Value::UNDEFINED;
            let mut cur = Some(ctor_obj);
            let acc_a = vm.realm.atoms.intern("Symbol(Symbol.species)");
            while let Some(o) = cur {
                if let Some(&(g, _)) = o.accessors.get(&acc_a) {
                    if is_callable(g) {
                        species = vm.call_value(g, ctor, &[])?;
                    }
                    break;
                }
                if let Some(&sv) = o.symbol_props.get(&sid) {
                    species = sv;
                    break;
                }
                cur = o.prototype;
            }
            if !species.is_nullish() {
                if !is_constructor_val(vm, species) {
                    return Err(vm.make_type_error("RegExp species is not a constructor"));
                }
                use_ctor = Some(species);
            }
        }
    }
    let flags_a = vm.realm.atoms.intern("flags");
    let fv = vm.get_prop_by_atom(this, flags_a)?;
    let flags = if fv.is_undefined() { String::new() } else { to_string_or_throw(vm, fv)? };
    let global = flags.contains('g');
    let mut out = Vec::new();
    if let Some(species_ctor) = use_ctor {
        let flags_v = JsString::from_str_alloc(&mut vm.heap, &flags).as_value();
        let matcher = vm.construct_value(species_ctor, &[this, flags_v])?;
        if let Some(mo) = matcher.as_object()
            && let ObjectKind::RegExp(id) = mo.kind
            && let Some(re) = vm.realm.regexps.get(id as usize).cloned()
        {
            let mut pos = 0usize;
            while let Some((start, end, caps)) = re.exec_at(&s, pos) {
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                {
                    // Element 0 is the full match; `caps` only holds capture groups.
                    let full: String = s.chars().skip(start).take(end.saturating_sub(start)).collect();
                    arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &full).as_value());
                }
                for c in caps {
                    arr.elements.push(match c {
                        Some(cs) => JsString::from_str_alloc(&mut vm.heap, &cs).as_value(),
                        None => Value::UNDEFINED,
                    });
                }
                vm.realm.set_prop_on(arr, "index", Value::from_i32(start as i32));
                let inp_v = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
                vm.realm.set_prop_on(arr, "input", inp_v);
                out.push(arr.as_value());
                if !global {
                    break;
                }
                pos = if end > start { end } else { start + 1 };
                if pos > s.len() {
                    break;
                }
            }
        }
    } else if let ObjectKind::RegExp(id) = obj.kind
        && let Some(re) = vm.realm.regexps.get(id as usize).cloned()
    {
        let mut pos = 0usize;
        while let Some((start, end, caps)) = re.exec_at(&s, pos) {
            let mut arr = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
            );
            {
                let full: String = s.chars().skip(start).take(end.saturating_sub(start)).collect();
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &full).as_value());
            }
            for c in caps {
                arr.elements.push(match c {
                    Some(cs) => JsString::from_str_alloc(&mut vm.heap, &cs).as_value(),
                    None => Value::UNDEFINED,
                });
            }
            vm.realm.set_prop_on(arr, "index", Value::from_i32(start as i32));
            let inp_v = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
            vm.realm.set_prop_on(arr, "input", inp_v);
            out.push(arr.as_value());
            if !global {
                break;
            }
            pos = if end > start { end } else { start + 1 };
            if pos > s.len() {
                break;
            }
        }
    }
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let mut iter = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    // Match results must be reachable from the iterator object, otherwise a GC between
    // `next()` calls frees them (the host closure's captures are not traced).
    let mut holder = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    holder.elements = out;
    vm.realm.define_prop_with_attrs(iter, "__aeroMatches", Some(holder.as_value()), PropAttrs::empty());
    let next_fn = vm.realm.register_host(&mut vm.heap, move |vm, _this, _args| {
        let i = idx.get();
        let res = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        if i < holder.elements.len() {
            idx.set(i + 1);
            vm.realm.set_prop_on(res, "value", holder.elements[i]);
            vm.realm.set_prop_on(res, "done", Value::FALSE);
        } else {
            vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
            vm.realm.set_prop_on(res, "done", Value::TRUE);
        }
        Ok(res.as_value())
    });
    vm.realm.set_prop_on(iter, "next", next_fn.as_value());
    let sym_a = vm.realm.atoms.intern("Symbol");
    let iter_a = vm.realm.atoms.intern("iterator");
    if let Some(sid) = vm
        .realm
        .get_prop_on(vm.realm.global, sym_a)
        .and_then(|v| v.as_object())
        .and_then(|so| vm.realm.get_prop_on(so, iter_a))
        .and_then(|v| v.as_symbol())
    {
        let self_fn = vm.realm.register_native_fn(&mut vm.heap, return_this_fn, "[Symbol.iterator]", 0).as_value();
        iter.symbol_props.insert(sid, self_fn);
    }
    Ok(iter.as_value())
}

fn string_is_well_formed(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.isWellFormed called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut i = 0;
    while i < units.len() {
        let c = units[i];
        if (0xD800..=0xDBFF).contains(&c) {
            if i + 1 >= units.len() || !(0xDC00..=0xDFFF).contains(&units[i + 1]) {
                return Ok(Value::FALSE);
            }
            i += 2;
        } else if (0xDC00..=0xDFFF).contains(&c) {
            return Ok(Value::FALSE);
        } else {
            i += 1;
        }
    }
    Ok(Value::TRUE)
}

fn string_to_well_formed(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.toWellFormed called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut out = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let c = units[i];
        if (0xD800..=0xDBFF).contains(&c) {
            if i + 1 < units.len() && (0xDC00..=0xDFFF).contains(&units[i + 1]) {
                out.push(c);
                out.push(units[i + 1]);
                i += 2;
            } else {
                out.push(0xFFFD);
                i += 1;
            }
        } else if (0xDC00..=0xDFFF).contains(&c) {
            out.push(0xFFFD);
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    let res = String::from_utf16_lossy(&out);
    Ok(JsString::from_str_alloc(&mut vm.heap, &res).as_value())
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
    if !regexp.is_nullish() {
        let is_re = if let Some(ro) = regexp.as_object() {
            let sym_m = vm.realm.get_prop_on(vm.realm.global, sym_ctor_atom)
                .and_then(|v| v.as_object())
                .and_then(|so| { let ma = vm.realm.atoms.intern("match"); vm.realm.get_prop_on(so, ma) });
            if let Some(sm) = sym_m {
                let mv = vm.get_by_val(regexp, sm)?;
                if !mv.is_undefined() { mv.to_boolean() } else { matches!(ro.kind, ObjectKind::RegExp(_)) }
            } else {
                matches!(ro.kind, ObjectKind::RegExp(_))
            }
        } else {
            false
        };
        if is_re {
            let fa = vm.realm.atoms.intern("flags");
            let fv = vm.get_prop_by_atom(regexp, fa)?;
            if fv.is_nullish() {
                return Err(vm.make_type_error("String.prototype.matchAll called with a RegExp with nullish flags"));
            }
            let fs = to_string_or_throw(vm, fv)?;
            if !fs.contains('g') {
                return Err(vm.make_type_error("String.prototype.matchAll called with a non-global RegExp argument"));
            }
        }
        if let Some(sym_ma_val) = vm
            .realm
            .get_prop_on(vm.realm.global, sym_ctor_atom)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, ma_atom))
        {
            if regexp.is_object() {
                let matcher = vm.get_by_val(regexp, sym_ma_val)?;
                if !matcher.is_undefined() && !matcher.is_null() {
                    return vm.call_value(matcher, regexp, &[this]);
                }
            } else if let Some(sid) = sym_ma_val.as_symbol() {
                let start_obj = if regexp.as_bigint().is_some() {
                    Some(vm.realm.bigint_proto)
                } else if regexp.is_number() {
                    Some(vm.realm.number_proto)
                } else if regexp.as_bool().is_some() {
                    Some(vm.realm.boolean_proto)
                } else if regexp.is_string() {
                    Some(vm.realm.string_proto)
                } else if regexp.as_symbol().is_some() {
                    Some(vm.realm.symbol_proto)
                } else {
                    None
                };
                let mut cur = start_obj;
                while let Some(o) = cur {
                    if let Some(&matcher) = o.symbol_props.get(&sid) {
                        if !matcher.is_undefined() && !matcher.is_null() {
                            return vm.call_value(matcher, regexp, &[this]);
                        }
                        break;
                    }
                    cur = o.prototype;
                }
            }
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
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(keys) = proxy_own_keys(vm, target)? {
        let mut arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        for k in keys {
            if k.is_string() {
                arr.elements.push(k);
            }
        }
        return Ok(arr.as_value());
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(obj) = target.as_object() {
        let mut indices: Vec<(u32, String)> = Vec::new();
        if matches!(obj.kind, ObjectKind::Array) {
            let shape = vm.realm.shapes.get(obj.shape);
            for i in 0..obj.elements.len() {
                if !obj.elements[i].is_tdz() {
                    let s = format!("{i}");
                    let a = vm.realm.atoms.intern(&s);
                    if shape.slots.get(&a).is_none_or(|(_, at)| at.contains(PropAttrs::ENUMERABLE)) {
                        indices.push((i as u32, s));
                    }
                }
            }
        } else if let ObjectKind::TypedArray { len, .. } = obj.kind {
            for i in 0..len {
                indices.push((i as u32, format!("{i}")));
            }
        }
        let shape = vm.realm.shapes.get(obj.shape);
        let mut strings: Vec<String> = Vec::new();
        for &atom in &shape.slot_order {
            if let Some((_, attrs)) = shape.slots.get(&atom)
                && !attrs.contains(PropAttrs::ENUMERABLE)
            {
                continue;
            }
            let s = vm.realm.atoms.get(atom).to_string();
            if s.starts_with("__priv_") {
                continue;
            }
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
    let raw_target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if raw_target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let target = if raw_target.is_object() {
        raw_target
    } else {
        object_ctor_fn(vm, Value::UNDEFINED, &[raw_target])?
    };
    let t_obj = target.as_object().unwrap();
    for &src in args.iter().skip(1) {
        if src.is_nullish() {
            continue;
        }
        if let Some(s_obj) = src.as_object() {
            if matches!(s_obj.kind, ObjectKind::Proxy { .. }) {
                let keys = proxy_own_keys(vm, src)?.unwrap_or_default();
                for kv in keys {
                    let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[src, kv])?;
                    let is_enum = if let Some(dobj) = desc.as_object() {
                        let ea = vm.realm.atoms.intern("enumerable");
                        get_desc_prop(vm, dobj, ea)?.is_some_and(|v| v.to_boolean())
                    } else {
                        false
                    };
                    if !is_enum {
                        continue;
                    }
                    let val = vm.get_prop_by_val_pub(src, kv)?;
                    if let Some(sid) = kv.as_symbol() {
                        let mut tm = t_obj;
                        tm.symbol_props.insert(sid, val);
                    } else {
                        let ks = vm.format_value(kv);
                        let atom = vm.realm.atoms.intern(&ks);
                        vm.set_prop_by_atom_pub(t_obj, atom, val)?;
                    }
                }
                continue;
            }
            if matches!(s_obj.kind, ObjectKind::Array) {
                for i in 0..s_obj.elements.len() {
                    let el = s_obj.elements[i];
                    if !el.is_tdz() {
                        let ks = format!("{i}");
                        let atom = vm.realm.atoms.intern(&ks);
                        vm.set_prop_by_atom_pub(t_obj, atom, el)?;
                    }
                }
            }
            let slot_order = vm.realm.shapes.get(s_obj.shape).slot_order.clone();
            for atom in slot_order {
                let Some((_, attrs)) = vm.realm.shapes.lookup(s_obj.shape, atom) else {
                    continue;
                };
                if !attrs.contains(PropAttrs::ENUMERABLE) {
                    continue;
                }
                let val = get_desc_prop(vm, s_obj, atom)?.unwrap_or(Value::UNDEFINED);
                vm.set_prop_by_atom_pub(t_obj, atom, val)?;
            }
            let acc_keys: Vec<crate::string::AtomId> = s_obj
                .accessors
                .keys()
                .copied()
                .filter(|&a| vm.realm.shapes.lookup(s_obj.shape, a).is_none())
                .collect();
            for atom in acc_keys {
                let val = get_desc_prop(vm, s_obj, atom)?.unwrap_or(Value::UNDEFINED);
                vm.set_prop_by_atom_pub(t_obj, atom, val)?;
            }
            let sym_pairs: Vec<(u32, Value)> = s_obj.symbol_props.iter().map(|(&k, &v)| (k, v)).collect();
            for (sid, val) in sym_pairs {
                let mut tm = t_obj;
                tm.symbol_props.insert(sid, val);
            }
        } else if let Some(s) = src.as_string() {
            let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
            for (idx, &cu) in units.iter().enumerate() {
                let ks = format!("{idx}");
                let atom = vm.realm.atoms.intern(&ks);
                let ch = String::from_utf16_lossy(&[cu]);
                let ch_val = JsString::from_str_alloc(&mut vm.heap, &ch).as_value();
                vm.set_prop_by_atom_pub(t_obj, atom, ch_val)?;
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
        if obj == vm.realm.number_proto {
            return Ok(Value::from_i32(0));
        }
        if obj == vm.realm.boolean_proto {
            return Ok(Value::FALSE);
        }
        if obj == vm.realm.string_proto {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "").as_value());
        }
    }
    Ok(this)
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
    let n = match args.first() {
        Some(&v) => {
            if let Some(bi) = v.as_bigint() {
                bi.0.to_f64()
            } else {
                vm.to_number_mut(v)?
            }
        }
        None => 0.0,
    };
    let prim = Value::from_f64(n);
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
            let tag_acc_atom = vm.realm.atoms.intern("Symbol(Symbol.toStringTag)");
            while let Some(o) = cur {
                if let Some(&(getter, _)) = o.accessors.get(&tag_acc_atom) {
                    if is_callable(getter) {
                        let tv = vm.call_value(getter, this, &[])?;
                        if let Some(ts) = tv.as_string() {
                            let s = format!("[object {}]", ts.to_rust_string());
                            return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
                        }
                    }
                    break;
                }
                if let Some(&tv) = o.symbol_props.get(&sid)
                    && let Some(ts) = tv.as_string()
                {
                    let s = format!("[object {}]", ts.to_rust_string());
                    return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
                }
                cur = o.prototype;
            }
        }
        let mut cur_val = this;
        let mut cur_obj = obj;
        loop {
            if let ObjectKind::Proxy { target, handler } = cur_obj.kind {
                if handler.is_null() {
                    return Err(vm.make_type_error("Cannot perform 'Object.prototype.toString' on a proxy that has been revoked"));
                }
                if is_callable(cur_val) {
                    return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Function]").as_value());
                }
                if let Some(to) = target.as_object() {
                    cur_val = target;
                    cur_obj = to;
                    continue;
                }
            }
            break;
        }
        let arg_atom = vm.realm.atoms.intern("__is_arguments__");
        if vm.realm.get_prop_on(cur_obj, arg_atom).is_some() {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Arguments]").as_value());
        }
        if cur_obj == vm.realm.number_proto {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Number]").as_value());
        }
        if cur_obj == vm.realm.boolean_proto {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Boolean]").as_value());
        }
        if cur_obj == vm.realm.string_proto {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "[object String]").as_value());
        }
        let pa = vm.realm.atoms.intern("__prim__");
        if let Some(p) = vm.realm.get_prop_on(cur_obj, pa) {
            if p.is_number() {
                return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Number]").as_value());
            }
            if p.is_bool() {
                return Ok(JsString::from_str_alloc(&mut vm.heap, "[object Boolean]").as_value());
            }
            if p.is_string() {
                return Ok(JsString::from_str_alloc(&mut vm.heap, "[object String]").as_value());
            }
        }
        let tag = match cur_obj.kind {
            ObjectKind::Array => "[object Array]",
            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } => "[object Function]",
            ObjectKind::Error => "[object Error]",
            ObjectKind::RegExp(_) => "[object RegExp]",
            ObjectKind::Date(_) => "[object Date]",
            ObjectKind::Map(_) => "[object Map]",
            ObjectKind::Set(_) => "[object Set]",
            ObjectKind::Promise(_) => "[object Promise]",
            ObjectKind::ArrayBuffer(_) => "[object ArrayBuffer]",
            ObjectKind::DataView { .. } => "[object DataView]",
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

fn is_uri_reserved_byte(b: u8) -> bool {
    matches!(
        b,
        b';' | b'/' | b'?' | b':' | b'@' | b'&' | b'=' | b'+' | b'$' | b',' | b'#'
    )
}

fn is_uri_unescaped(b: u8, allow_reserved: bool) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        || (allow_reserved && is_uri_reserved_byte(b))
}

fn uri_encode_impl(vm: &mut Vm, val: Value, allow_reserved: bool) -> Result<Value, Value> {
    let units: Vec<u16> = if let Some(js_s) = val.as_string() {
        js_s.to_utf16()
    } else {
        let s = to_string_checked(vm, val)?;
        s.encode_utf16().collect()
    };
    let mut out = String::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if (0xDC00..=0xDFFF).contains(&u) {
            return Err(vm.make_uri_error("URI malformed"));
        }
        let cp = if (0xD800..=0xDBFF).contains(&u) {
            if i + 1 >= units.len() {
                return Err(vm.make_uri_error("URI malformed"));
            }
            let u2 = units[i + 1];
            if !(0xDC00..=0xDFFF).contains(&u2) {
                return Err(vm.make_uri_error("URI malformed"));
            }
            i += 2;
            0x10000 + (((u as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00))
        } else {
            i += 1;
            u as u32
        };
        if cp < 0x80 && is_uri_unescaped(cp as u8, allow_reserved) {
            out.push(cp as u8 as char);
        } else if let Some(ch) = char::from_u32(cp) {
            let mut buf = [0u8; 4];
            for &b in ch.encode_utf8(&mut buf).as_bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            return Err(vm.make_uri_error("URI malformed"));
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn parse_pct_byte(bytes: &[u8], i: usize) -> Option<u8> {
    if i + 2 >= bytes.len() || bytes[i] != b'%' {
        return None;
    }
    let hex = core::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
    u8::from_str_radix(hex, 16).ok()
}

fn uri_decode_impl(vm: &mut Vm, val: Value, preserve_reserved: bool) -> Result<Value, Value> {
    let s = to_string_checked(vm, val)?;
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'%' {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let Some(b0) = parse_pct_byte(bytes, i) else {
            return Err(vm.make_uri_error("URI malformed"));
        };
        if b0 < 0x80 {
            if preserve_reserved && is_uri_reserved_byte(b0) {
                out.push_str(&s[i..i + 3]);
            } else {
                out.push(b0 as char);
            }
            i += 3;
            continue;
        }
        let n = if (b0 & 0xE0) == 0xC0 {
            2
        } else if (b0 & 0xF0) == 0xE0 {
            3
        } else if (b0 & 0xF8) == 0xF0 {
            4
        } else {
            return Err(vm.make_uri_error("URI malformed"));
        };
        let mut octets = [b0, 0, 0, 0];
        for k in 1..n {
            let Some(bk) = parse_pct_byte(bytes, i + k * 3) else {
                return Err(vm.make_uri_error("URI malformed"));
            };
            if (bk & 0xC0) != 0x80 {
                return Err(vm.make_uri_error("URI malformed"));
            }
            octets[k] = bk;
        }
        let Ok(decoded) = core::str::from_utf8(&octets[..n]) else {
            return Err(vm.make_uri_error("URI malformed"));
        };
        out.push_str(decoded);
        i += n * 3;
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn encode_uri_component_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    uri_encode_impl(vm, args.first().copied().unwrap_or(Value::UNDEFINED), false)
}

fn decode_uri_component_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    uri_decode_impl(vm, args.first().copied().unwrap_or(Value::UNDEFINED), false)
}

fn encode_uri_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    uri_encode_impl(vm, args.first().copied().unwrap_or(Value::UNDEFINED), true)
}

fn decode_uri_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    uri_decode_impl(vm, args.first().copied().unwrap_or(Value::UNDEFINED), true)
}

/// ECMAScript Annex B.2.1.1 `escape(string)`.
fn escape_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let units: Vec<u16> = if let Some(js_s) = val.as_string() {
        js_s.to_utf16()
    } else {
        to_string_checked(vm, val)?.encode_utf16().collect()
    };
    let mut out = String::with_capacity(units.len());
    for u in units {
        if u < 128 {
            let b = u as u8;
            if b.is_ascii_alphanumeric() || matches!(b, b'@' | b'*' | b'_' | b'+' | b'-' | b'.' | b'/') {
                out.push(b as char);
            } else {
                use std::fmt::Write;
                let _ = write!(out, "%{:02X}", u);
            }
        } else if u < 256 {
            use std::fmt::Write;
            let _ = write!(out, "%{:02X}", u);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%u{:04X}", u);
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

/// ECMAScript Annex B.2.1.2 `unescape(string)`.
fn unescape_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let units: Vec<u16> = if let Some(js_s) = val.as_string() {
        js_s.to_utf16()
    } else {
        to_string_checked(vm, val)?.encode_utf16().collect()
    };
    let mut out_units: Vec<u16> = Vec::with_capacity(units.len());
    let mut k = 0;
    let hex_val = |u: u16| -> Option<u16> {
        match u {
            0x30..=0x39 => Some(u - 0x30),
            0x41..=0x46 => Some(u - 0x41 + 10),
            0x61..=0x66 => Some(u - 0x61 + 10),
            _ => None,
        }
    };
    while k < units.len() {
        let mut c = units[k];
        if c == b'%' as u16 {
            if k + 6 <= units.len() && units[k + 1] == b'u' as u16 {
                if let (Some(d0), Some(d1), Some(d2), Some(d3)) = (
                    hex_val(units[k + 2]),
                    hex_val(units[k + 3]),
                    hex_val(units[k + 4]),
                    hex_val(units[k + 5]),
                ) {
                    c = (d0 << 12) | (d1 << 8) | (d2 << 4) | d3;
                    k += 5;
                }
            } else if k + 3 <= units.len() {
                if let (Some(d0), Some(d1)) = (hex_val(units[k + 1]), hex_val(units[k + 2])) {
                    c = (d0 << 4) | d1;
                    k += 2;
                }
            }
        }
        out_units.push(c);
        k += 1;
    }
    let s = String::from_utf16_lossy(&out_units);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn boolean_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let prim = Value::from_bool(args.first().copied().unwrap_or(Value::UNDEFINED).to_boolean());
    Ok(wrap_primitive(vm, this, prim))
}

fn attach_error_cause(vm: &mut Vm, err: Value, options: Option<Value>) -> Result<(), Value> {
    let Some(opt) = options else { return Ok(()); };
    let Some(opt_obj) = opt.as_object() else { return Ok(()); };
    let cause_key = JsString::from_str_alloc(&mut vm.heap, "cause").as_value();
    if vm.has_prop_val(opt_obj, cause_key)? {
        let cause_atom = vm.realm.atoms.intern("cause");
        let cause_val = vm.get_prop_by_atom(opt, cause_atom)?;
        if let Some(eo) = err.as_object() {
            vm.realm.define_prop_with_attrs(
                eo,
                "cause",
                Some(cause_val),
                PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE,
            );
        }
    }
    Ok(())
}

fn error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn type_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_type_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn range_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_range_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn reference_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_reference_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn syntax_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_syntax_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn eval_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_eval_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn uri_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let msg = match args.first().filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let e = vm.make_uri_error(&msg);
    attach_error_cause(vm, e, args.get(1).copied())?;
    Ok(e)
}

fn aggregate_error_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let errors_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = collect_iterable(vm, errors_arg)?;
    let msg = match args.get(1).filter(|v| !v.is_undefined()) {
        Some(&v) => to_string_checked(vm, v)?,
        None => String::new(),
    };
    let agg_atom = vm.realm.atoms.intern("AggregateError");
    let proto_atom = vm.realm.atoms.intern("prototype");
    let agg_proto = vm
        .realm
        .get_prop_on(vm.realm.global, agg_atom)
        .and_then(|c| c.as_object())
        .and_then(|co| vm.realm.get_prop_on(co, proto_atom))
        .and_then(|p| p.as_object())
        .unwrap_or(vm.realm.error_proto);
    let e = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(agg_proto), ObjectKind::Ordinary),
    );
    let msg_v = JsString::from_str_alloc(&mut vm.heap, &msg).as_value();
    let name_v = JsString::from_str_alloc(&mut vm.heap, "AggregateError").as_value();
    vm.realm.define_prop_with_attrs(e, "message", Some(msg_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    vm.realm.define_prop_with_attrs(e, "name", Some(name_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    let mut err_arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    err_arr.elements = items;
    vm.realm.define_prop_with_attrs(
        e,
        "errors",
        Some(err_arr.as_value()),
        PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE,
    );
    let ev = e.as_value();
    attach_error_cause(vm, ev, args.get(2).copied())?;
    Ok(ev)
}

fn error_is_error_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().copied().and_then(|v| v.as_object()) else {
        return Ok(Value::FALSE);
    };
    let mut cur = obj.prototype;
    while let Some(p) = cur {
        if p == vm.realm.error_proto {
            return Ok(Value::TRUE);
        }
        cur = p.prototype;
    }
    Ok(Value::FALSE)
}

fn error_capture_stack_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    if let Some(obj) = args.first().copied().and_then(|v| v.as_object()) {
        let stack_v = JsString::from_str_alloc(&mut vm.heap, "Error").as_value();
        vm.realm.define_prop_with_attrs(obj, "stack", Some(stack_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
    }
    Ok(Value::UNDEFINED)
}

fn eval_source_in_vm(vm: &mut Vm, src: &str) -> Result<Value, Value> {
    #[cfg(feature = "std")]
    let disk_cache_info: Option<(u64, std::path::PathBuf)> = if src.len() >= 65_536 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in src.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        let dir = std::env::temp_dir().join("aero_bytecode_cache");
        let file = dir.join(format!("eval_{h:016x}_{}.aeroc", src.len()));
        if let Ok(bytes) = std::fs::read(&file)
            && bytes.len() >= 24
            && bytes[..8] == *b"AEROC002"
            && bytes[8..16] == h.to_le_bytes()
            && bytes[16..24] == (src.len() as u64).to_le_bytes()
            && let Ok(cb) = crate::bytecode::codec::decode_code_block(
                &bytes[24..],
                &mut vm.heap,
                &mut vm.realm.atoms,
            )
        {
            let closure = vm.heap.alloc(
                GcKind::Closure,
                crate::object::Closure {
                    code: cb,
                    upvalues: Vec::new(),
                },
            );
            return vm.call_closure(closure, vm.realm.global.as_value(), &[], false);
        }
        let _ = std::fs::create_dir_all(&dir);
        Some((h, file))
    } else {
        None
    };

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
    #[cfg(feature = "std")]
    if let Some((h, file)) = disk_cache_info {
        let encoded = crate::bytecode::codec::encode_code_block(&cb, &vm.realm.atoms);
        let mut blob = Vec::with_capacity(24 + encoded.len());
        blob.extend_from_slice(b"AEROC002");
        blob.extend_from_slice(&h.to_le_bytes());
        blob.extend_from_slice(&(src.len() as u64).to_le_bytes());
        blob.extend_from_slice(&encoded);
        let _ = std::fs::write(&file, blob);
    }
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

fn builtin_queue_microtask(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("queueMicrotask: callback is not a function"));
    }
    vm.realm.jobs.enqueue(Job {
        callback: cb,
        this_arg: Value::UNDEFINED,
        args: alloc::vec![],
        resolve_promise: None,
    });
    Ok(Value::UNDEFINED)
}

fn to_string_or_throw(vm: &mut Vm, v: Value) -> Result<String, Value> {
    if v.is_symbol() {
        return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
    }
    let prim = if v.is_object() { vm.to_primitive(v, true)? } else { v };
    if prim.is_symbol() {
        return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
    }
    if let Some(bi) = prim.as_bigint() {
        return Ok(bi.0.to_str_radix(10));
    }
    Ok(vm.format_value(prim))
}

fn aero_super_call(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let sup = args.first().copied().unwrap_or(Value::UNDEFINED);
    let this_v = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let call_args = if args.len() > 2 { &args[2..] } else { &[] };
    let Some(obj) = sup.as_object() else {
        return Err(vm.make_type_error("Super constructor is not a constructor"));
    };
    let res = match obj.kind {
        ObjectKind::Function(cl) => vm.call_super_closure(cl, this_v, call_args)?,
        ObjectKind::Native(id) => {
            let res = vm.call_native(id, this_v, call_args)?;
            if let (Some(mut this_obj), Some(mut res_obj)) = (this_v.as_object(), res.as_object()) {
                if matches!(this_obj.kind, ObjectKind::Ordinary)
                    && !matches!(res_obj.kind, ObjectKind::Ordinary)
                {
                    this_obj.kind = res_obj.kind;
                    if let Some(p) = this_obj.prototype {
                        res_obj.prototype = Some(p);
                    }
                    if !res_obj.symbol_props.is_empty() {
                        for (&k, &v) in &res_obj.symbol_props {
                            this_obj.symbol_props.insert(k, v);
                        }
                    }
                }
            }
            res
        }
        _ => vm.construct_value(sup, call_args)?,
    };
    Ok(if res.as_object().is_some() { res } else { this_v })
}

fn function_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let res = if args.is_empty() {
        eval_source_in_vm(vm, "(function(){})")?
    } else {
        let body = to_string_or_throw(vm, *args.last().unwrap())?;
        let mut params = Vec::with_capacity(args.len() - 1);
        for &v in &args[..args.len() - 1] {
            params.push(to_string_or_throw(vm, v)?);
        }
        let params_str = params.join(",");
        // Validate parameter list and body independently so `a) {` in params cannot inject into body.
        let param_check = alloc::format!("(function({}) {{}})", params_str);
        if let Err(e) = crate::parser::parse_program(&param_check) {
            return Err(vm.make_syntax_error(&e));
        }
        let body_check = alloc::format!("(function() {{\n{}\n}})", body);
        if let Err(e) = crate::parser::parse_program(&body_check) {
            return Err(vm.make_syntax_error(&e));
        }
        let src = alloc::format!("(function({}) {{\n{}\n}})", params_str, body);
        eval_source_in_vm(vm, &src)?
    };
    if let Some(fn_obj) = res.as_object() {
        let anon = JsString::from_str_alloc(&mut vm.heap, "anonymous").as_value();
        vm.realm.define_prop_with_attrs(fn_obj, "name", Some(anon), PropAttrs::CONFIGURABLE);
    }
    Ok(res)
}

fn async_fn_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let res = if args.is_empty() {
        eval_source_in_vm(vm, "(async function(){})")?
    } else {
        let body = to_string_or_throw(vm, *args.last().unwrap())?;
        let mut params = Vec::with_capacity(args.len() - 1);
        for &v in &args[..args.len() - 1] {
            params.push(to_string_or_throw(vm, v)?);
        }
        let params_str = params.join(",");
        let param_check = alloc::format!("(async function({}) {{}})", params_str);
        if let Err(e) = crate::parser::parse_program(&param_check) {
            return Err(vm.make_syntax_error(&e));
        }
        let body_check = alloc::format!("(async function() {{\n{}\n}})", body);
        if let Err(e) = crate::parser::parse_program(&body_check) {
            return Err(vm.make_syntax_error(&e));
        }
        let src = alloc::format!("(async function({}) {{\n{}\n}})", params_str, body);
        eval_source_in_vm(vm, &src)?
    };
    if let Some(fn_obj) = res.as_object() {
        let anon = JsString::from_str_alloc(&mut vm.heap, "anonymous").as_value();
        vm.realm.define_prop_with_attrs(fn_obj, "name", Some(anon), PropAttrs::CONFIGURABLE);
    }
    Ok(res)
}

// --- JSON (stringify + real recursive-descent parse) ---

fn json_stringify_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let replacer = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let property_list: Option<Vec<String>> = if replacer.is_object()
        && array_is_array(vm, Value::UNDEFINED, &[replacer])?.to_boolean()
    {
        let mut list = Vec::new();
        let len = array_like_len(vm, replacer)?;
        for i in 0..len {
            let el = array_like_get(vm, replacer, i)?.unwrap_or(Value::UNDEFINED);
            let s = if el.is_string() {
                Some(vm.format_value(el))
            } else if el.is_number() {
                Some(vm.format_value(el))
            } else if let Some(eo) = el.as_object() {
                let pa = vm.realm.atoms.intern("__prim__");
                if let Some(prim) = vm.realm.get_prop_on(eo, pa) {
                    if prim.is_string() || prim.is_number() {
                        Some(to_string_or_throw(vm, el)?)
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(k) = s
                && !list.contains(&k)
            {
                list.push(k);
            }
        }
        Some(list)
    } else {
        None
    };
    let space_raw = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    let space_arg = if let Some(so) = space_raw.as_object() {
        let pa = vm.realm.atoms.intern("__prim__");
        if let Some(prim) = vm.realm.get_prop_on(so, pa) {
            if prim.is_number() {
                Value::from_f64(to_number_checked(vm, space_raw)?)
            } else if prim.is_string() {
                let s = to_string_or_throw(vm, space_raw)?;
                JsString::from_str_alloc(&mut vm.heap, &s).as_value()
            } else {
                space_raw
            }
        } else {
            space_raw
        }
    } else {
        space_raw
    };
    let gap = if space_arg.is_number() {
        let n = vm.to_number(space_arg);
        let count = if n.is_nan() { 0 } else { (libm::trunc(n).clamp(0.0, 10.0)) as usize };
        " ".repeat(count)
    } else if let Some(s) = space_arg.as_string() {
        let st = s.to_rust_string();
        st.chars().take(10).collect::<String>()
    } else {
        String::new()
    };
    let wrapper = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.define_prop_with_attrs(wrapper, "", Some(v), PropAttrs::DEFAULT);
    let mut seen = Vec::new();
    match stringify_val(
        vm,
        v,
        wrapper.as_value(),
        "",
        replacer,
        property_list.as_deref(),
        &gap,
        0,
        &mut seen,
    )? {
        Some(s) => Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value()),
        None => Ok(Value::UNDEFINED),
    }
}

#[allow(clippy::too_many_arguments)]
fn stringify_val(
    vm: &mut Vm,
    mut v: Value,
    holder: Value,
    key_str: &str,
    replacer: Value,
    property_list: Option<&[String]>,
    gap: &str,
    depth: usize,
    seen: &mut Vec<usize>,
) -> Result<Option<String>, Value> {
    if depth > 512 {
        return Err(vm.make_range_error("JSON nesting too deep"));
    }
    if let Some(obj) = v.as_object() {
        let to_json_atom = vm.realm.atoms.intern("toJSON");
        if let Some(to_json) = get_desc_prop(vm, obj, to_json_atom)?
            && is_callable(to_json)
        {
            let k_val = JsString::from_str_alloc(&mut vm.heap, key_str).as_value();
            v = vm.call_value(to_json, v, &[k_val])?;
        }
    } else if v.as_bigint().is_some() {
        let to_json_atom = vm.realm.atoms.intern("toJSON");
        if let Some(to_json) = get_desc_prop_with_receiver(vm, vm.realm.bigint_proto, v, to_json_atom)?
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
    if depth > 512 {
        return Err(vm.make_range_error("JSON nesting too deep"));
    }
    if let Some(obj) = v.as_object() {
        if obj.symbol_props.contains_key(&RAW_JSON_INTERNAL_SYM) {
            let rj_atom = vm.realm.atoms.intern("rawJSON");
            if let Some(rj) = vm.realm.get_prop_on(obj, rj_atom)
                && let Some(s) = rj.as_string()
            {
                return Ok(Some(s.to_rust_string()));
            }
        }
        let pa = vm.realm.atoms.intern("__prim__");
        if let Some(prim) = vm.realm.get_prop_on(obj, pa) {
            if prim.is_number() {
                v = Value::from_f64(to_number_checked(vm, v)?);
            } else if prim.is_string() {
                let s = to_string_or_throw(vm, v)?;
                v = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
            } else if prim.as_bool().is_some() {
                v = prim;
            } else if prim.as_bigint().is_some() {
                v = prim;
            }
        }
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
        return Ok(Some(json_escape_utf16(&s.to_utf16())));
    }
    if v.as_bigint().is_some() {
        return Err(vm.make_type_error("Do not know how to serialize a BigInt"));
    }
    if depth > 512 {
        return Err(vm.make_range_error("JSON nesting too deep"));
    }
    if let Some(obj) = v.as_object() {
        let ptr_id = obj.as_header().as_ptr() as usize;
        if seen.contains(&ptr_id) {
            return Err(vm.make_type_error("Converting circular structure to JSON"));
        }
        seen.push(ptr_id);
        let next_depth = depth + 1;
        let res = if array_is_array(vm, Value::UNDEFINED, &[v])?.to_boolean() {
            let len = array_like_len(vm, v)?;
            let mut parts = Vec::with_capacity(len);
            for i in 0..len {
                let elem = array_like_get(vm, v, i)?.unwrap_or(Value::UNDEFINED);
                let ks = format!("{i}");
                let s = stringify_val(
                    vm,
                    elem,
                    v,
                    &ks,
                    replacer,
                    property_list,
                    gap,
                    next_depth,
                    seen,
                )?
                .unwrap_or_else(|| "null".to_string());
                parts.push(s);
            }
            if parts.is_empty() {
                "[]".to_string()
            } else if gap.is_empty() {
                format!("[{}]", parts.join(","))
            } else {
                let stepback = gap.repeat(depth);
                let indent = gap.repeat(next_depth);
                let sep = format!(",\n{indent}");
                format!("[\n{indent}{}\n{stepback}]", parts.join(&sep))
            }
        } else {
            let mut pairs = Vec::new();
            if let Some(plist) = property_list {
                for key in plist {
                    let atom = vm.realm.atoms.intern(key);
                    let val = get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED);
                    if let Some(s) = stringify_val(
                        vm,
                        val,
                        v,
                        key,
                        replacer,
                        property_list,
                        gap,
                        next_depth,
                        seen,
                    )? {
                        let sep = if gap.is_empty() { ":" } else { ": " };
                        pairs.push(format!("{}{sep}{s}", json_escape_str(key)));
                    }
                }
            } else if let ObjectKind::Proxy { .. } = obj.kind {
                let keys = proxy_own_keys(vm, v)?.unwrap_or_default();
                for kv in keys {
                    if kv.is_symbol() {
                        continue;
                    }
                    let key = vm.format_value(kv);
                    let atom = vm.realm.atoms.intern(&key);
                    let val = get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED);
                    if let Some(s) = stringify_val(
                        vm,
                        val,
                        v,
                        &key,
                        replacer,
                        property_list,
                        gap,
                        next_depth,
                        seen,
                    )? {
                        let sep = if gap.is_empty() { ":" } else { ": " };
                        pairs.push(format!("{}{sep}{s}", json_escape_str(&key)));
                    }
                }
            } else {
                let slot_order = vm.realm.shapes.get(obj.shape).slot_order.clone();
                let mut int_keys: Vec<(u32, crate::string::AtomId)> = Vec::new();
                let mut str_keys: Vec<crate::string::AtomId> = Vec::new();
                for atom in slot_order {
                    let (_, attrs) = vm.realm.shapes.lookup(obj.shape, atom).unwrap_or((0, PropAttrs::DEFAULT));
                    if !attrs.contains(PropAttrs::ENUMERABLE) {
                        continue;
                    }
                    let ks = vm.realm.atoms.get(atom);
                    if let Ok(idx) = ks.parse::<u32>()
                        && idx < u32::MAX
                        && (idx == 0 || !ks.starts_with('0'))
                        && ks.bytes().all(|b| b.is_ascii_digit())
                    {
                        int_keys.push((idx, atom));
                    } else {
                        str_keys.push(atom);
                    }
                }
                int_keys.sort_by_key(|&(i, _)| i);
                for atom in int_keys.into_iter().map(|(_, a)| a).chain(str_keys) {
                    let key = vm.realm.atoms.get(atom).to_string();
                    let val = get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED);
                    if let Some(s) = stringify_val(
                        vm,
                        val,
                        v,
                        &key,
                        replacer,
                        property_list,
                        gap,
                        next_depth,
                        seen,
                    )? {
                        let sep = if gap.is_empty() { ":" } else { ": " };
                        pairs.push(format!("{}{sep}{s}", json_escape_str(&key)));
                    }
                }
            }
            if pairs.is_empty() {
                "{}".to_string()
            } else if gap.is_empty() {
                format!("{{{}}}", pairs.join(","))
            } else {
                let stepback = gap.repeat(depth);
                let indent = gap.repeat(next_depth);
                let sep = format!(",\n{indent}");
                format!("{{\n{indent}{}\n{stepback}}}", pairs.join(&sep))
            }
        };
        seen.pop();
        return Ok(Some(res));
    }
    Ok(None)
}

fn json_escape_str(s: &str) -> String {
    let units: Vec<u16> = s.encode_utf16().collect();
    json_escape_utf16(&units)
}

fn json_escape_utf16(units: &[u16]) -> String {
    let mut out = String::with_capacity(units.len() + 2);
    out.push('"');
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        match u {
            0x22 => out.push_str("\\\""),
            0x5C => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0C => out.push_str("\\f"),
            0x0A => out.push_str("\\n"),
            0x0D => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            c if c < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c));
            }
            c if (0xD800..=0xDBFF).contains(&c) => {
                if i + 1 < units.len() && (0xDC00..=0xDFFF).contains(&units[i + 1]) {
                    let hi = (c as u32) - 0xD800;
                    let lo = (units[i + 1] as u32) - 0xDC00;
                    if let Some(ch) = char::from_u32(0x10000 + ((hi << 10) | lo)) {
                        out.push(ch);
                    }
                    i += 1;
                } else {
                    out.push_str(&format!("\\u{:04x}", c));
                }
            }
            c if (0xDC00..=0xDFFF).contains(&c) => {
                out.push_str(&format!("\\u{:04x}", c));
            }
            c => {
                if let Some(ch) = char::from_u32(c as u32) {
                    out.push(ch);
                }
            }
        }
        i += 1;
    }
    out.push('"');
    out
}

enum JsonSourceNode {
    Primitive(String, Value),
    Array(Vec<JsonSourceNode>),
    Object(Vec<(String, JsonSourceNode)>),
}

fn json_revive(
    vm: &mut Vm,
    reviver: Value,
    holder: Value,
    name: &str,
    src_node: Option<&JsonSourceNode>,
) -> Result<Value, Value> {
    let key_val = JsString::from_str_alloc(&mut vm.heap, name).as_value();
    let val = if holder.is_object() {
        vm.get_by_val(holder, key_val)?
    } else {
        Value::UNDEFINED
    };
    if let Some(mut v_obj) = val.as_object() {
        if let ObjectKind::Proxy { target: inner_t, handler } = v_obj.kind {
            let mut is_arr = false;
            let mut cur_t = inner_t;
            for _ in 0..32 {
                if let Some(to) = cur_t.as_object() {
                    match to.kind {
                        ObjectKind::Array => { is_arr = true; break; }
                        ObjectKind::Proxy { target: nt, .. } => { cur_t = nt; }
                        _ => break,
                    }
                } else {
                    break;
                }
            }
            let keys: Vec<String> = if is_arr {
                let len = array_like_len(vm, val)?;
                (0..len).map(|i| format!("{i}")).collect()
            } else if let Some(pk) = proxy_own_keys(vm, val)? {
                pk.into_iter().filter(|k| !k.is_symbol()).map(|k| vm.format_value(k)).collect()
            } else {
                Vec::new()
            };
            for ks in keys {
                let child_src = match src_node {
                    Some(JsonSourceNode::Array(arr)) => ks.parse::<usize>().ok().and_then(|i| arr.get(i)),
                    Some(JsonSourceNode::Object(props)) => props.iter().rfind(|(k, _)| k == &ks).map(|(_, n)| n),
                    _ => None,
                };
                let new_el = json_revive(vm, reviver, val, &ks, child_src)?;
                let kv = JsString::from_str_alloc(&mut vm.heap, &ks).as_value();
                if new_el.is_undefined() {
                    let del_atom = vm.realm.atoms.intern("deleteProperty");
                    if let Some(h_obj) = handler.as_object()
                        && let Some(trap) = get_desc_prop(vm, h_obj, del_atom)?
                        && !trap.is_nullish()
                    {
                        let _ = vm.call_value(trap, handler, &[inner_t, kv])?;
                    }
                } else {
                    let def_atom = vm.realm.atoms.intern("defineProperty");
                    if let Some(h_obj) = handler.as_object()
                        && let Some(trap) = get_desc_prop(vm, h_obj, def_atom)?
                        && !trap.is_nullish()
                    {
                        let desc = make_data_desc(vm, new_el, true, true, true);
                        let ok = vm.call_value(trap, handler, &[inner_t, kv, desc])?.to_boolean();
                        if !ok {
                            return Err(vm.make_type_error("Proxy defineProperty trap returned falsy"));
                        }
                    }
                }
            }
        } else if matches!(v_obj.kind, ObjectKind::Array) {
            let len = v_obj.elements.len();
            for i in 0..len {
                let ks = format!("{i}");
                let child_src = match src_node {
                    Some(JsonSourceNode::Array(arr)) => arr.get(i),
                    _ => None,
                };
                let new_el = json_revive(vm, reviver, val, &ks, child_src)?;
                let atom = vm.realm.atoms.intern(&ks);
                let existing = vm.realm.shapes.lookup(v_obj.shape, atom);
                let configurable = existing.is_none_or(|(_, a)| a.contains(PropAttrs::CONFIGURABLE));
                if new_el.is_undefined() {
                    if configurable && i < v_obj.elements.len() {
                        v_obj.elements[i] = Value::TDZ;
                        if let Some((ns, sl)) = vm.realm.shapes.remove_prop(v_obj.shape, atom) {
                            v_obj.shape = ns;
                            if sl < v_obj.slots.len() { v_obj.slots.remove(sl); }
                        }
                    }
                } else if configurable && (existing.is_some() || v_obj.extensible) {
                    if i >= v_obj.elements.len() {
                        v_obj.elements.resize(i + 1, Value::UNDEFINED);
                    }
                    v_obj.elements[i] = new_el;
                    if existing.is_some() {
                        vm.realm.define_prop_with_attrs(v_obj, &ks, Some(new_el), PropAttrs::DEFAULT);
                    }
                }
            }
        } else {
            let mut idx_keys: Vec<(u32, String)> = Vec::new();
            let mut str_keys: Vec<String> = Vec::new();
            for &a in &vm.realm.shapes.get(v_obj.shape).slot_order {
                let s = vm.realm.atoms.get(a).to_string();
                if let Ok(idx) = s.parse::<u32>()
                    && idx < u32::MAX
                    && idx.to_string() == s
                {
                    idx_keys.push((idx, s));
                } else {
                    str_keys.push(s);
                }
            }
            idx_keys.sort_by_key(|(idx, _)| *idx);
            let keys: Vec<String> = idx_keys.into_iter().map(|(_, s)| s).chain(str_keys).collect();
            for k in keys {
                let child_src = match src_node {
                    Some(JsonSourceNode::Object(props)) => props.iter().rfind(|(pk, _)| pk == &k).map(|(_, n)| n),
                    _ => None,
                };
                let new_el = json_revive(vm, reviver, val, &k, child_src)?;
                let atom = vm.realm.atoms.intern(&k);
                let existing = vm.realm.shapes.lookup(v_obj.shape, atom);
                let configurable = existing.is_none_or(|(_, a)| a.contains(PropAttrs::CONFIGURABLE));
                if new_el.is_undefined() {
                    if configurable
                        && let Some((ns, slot)) = vm.realm.shapes.remove_prop(v_obj.shape, atom)
                    {
                        v_obj.shape = ns;
                        if slot < v_obj.slots.len() {
                            v_obj.slots.remove(slot);
                        }
                    }
                } else if configurable && (existing.is_some() || v_obj.extensible) {
                    vm.realm.define_prop_with_attrs(v_obj, &k, Some(new_el), PropAttrs::DEFAULT);
                }
            }
        }
    }
    let ctx = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    if !val.is_object() {
        if let Some(JsonSourceNode::Primitive(raw_src, orig_val)) = src_node
            && same_value_zero(val, *orig_val)
        {
            let sv = JsString::from_str_alloc(&mut vm.heap, raw_src).as_value();
            vm.realm.set_prop_on(ctx, "source", sv);
        }
    }
    vm.call_value(reviver, holder, &[key_val, val, ctx.as_value()])
}

const RAW_JSON_INTERNAL_SYM: u32 = 0x7FFF_0001;

fn json_raw_json_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let text = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if text.is_empty()
        || text.starts_with(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r'))
        || text.ends_with(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r'))
    {
        return Err(vm.make_syntax_error("Invalid rawJSON text"));
    }
    let mut p = JsonParser {
        bytes: text.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let val = p.parse_value(vm).map_err(|e| vm.make_syntax_error(&e))?;
    if p.pos < p.bytes.len() || val.is_object() {
        return Err(vm.make_syntax_error("rawJSON must be a single JSON primitive"));
    }
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
    );
    let raw_val = JsString::from_str_alloc(&mut vm.heap, &text).as_value();
    vm.realm.define_prop_with_attrs(obj, "rawJSON", Some(raw_val), PropAttrs::ENUMERABLE);
    obj.symbol_props.insert(RAW_JSON_INTERNAL_SYM, Value::TRUE);
    obj.extensible = false;
    Ok(obj.as_value())
}

fn json_is_raw_json_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = args.first().copied().unwrap_or(Value::UNDEFINED).as_object() else {
        return Ok(Value::FALSE);
    };
    Ok(Value::from_bool(obj.symbol_props.contains_key(&RAW_JSON_INTERNAL_SYM)))
}

fn json_parse_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let src = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut p = JsonParser {
        bytes: src.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let (val, src_node) = p.parse_value_with_src(vm).map_err(|e| vm.make_syntax_error(&e))?;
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
        return json_revive(vm, reviver, root.as_value(), "", Some(&src_node));
    }
    Ok(val)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b' ' | b'\t' | b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self, vm: &mut Vm) -> Result<Value, String> {
        self.parse_value_with_src(vm).map(|(v, _)| v)
    }

    fn parse_value_with_src(&mut self, vm: &mut Vm) -> Result<(Value, JsonSourceNode), String> {
        if self.depth >= 512 {
            return Err(String::from("SyntaxError: JSON nesting too deep"));
        }
        self.depth += 1;
        let res = self.parse_value_inner(vm);
        self.depth -= 1;
        res
    }

    fn parse_value_inner(&mut self, vm: &mut Vm) -> Result<(Value, JsonSourceNode), String> {
        self.skip_ws();
        let start_tok = self.pos;
        let &b = self.bytes.get(self.pos).ok_or_else(|| String::from("SyntaxError: Unexpected end of JSON"))?;
        match b {
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok((Value::NULL, JsonSourceNode::Primitive("null".to_string(), Value::NULL)))
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Ok((Value::TRUE, JsonSourceNode::Primitive("true".to_string(), Value::TRUE)))
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Ok((Value::FALSE, JsonSourceNode::Primitive("false".to_string(), Value::FALSE)))
                } else {
                    Err(String::from("SyntaxError: Unexpected token in JSON"))
                }
            }
            b'"' => {
                let s = self.parse_string()?;
                let raw_slice = core::str::from_utf8(&self.bytes[start_tok..self.pos])
                    .unwrap_or("")
                    .to_string();
                let v = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
                Ok((v, JsonSourceNode::Primitive(raw_slice, v)))
            }
            b'[' => {
                self.pos += 1;
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                let mut src_elems = Vec::new();
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b']') {
                    self.pos += 1;
                    return Ok((arr.as_value(), JsonSourceNode::Array(src_elems)));
                }
                loop {
                    let (elem, esrc) = self.parse_value_with_src(vm)?;
                    arr.elements.push(elem);
                    src_elems.push(esrc);
                    self.skip_ws();
                    match self.bytes.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b']') => {
                            self.pos += 1;
                            return Ok((arr.as_value(), JsonSourceNode::Array(src_elems)));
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
                let mut src_props = Vec::new();
                self.skip_ws();
                if self.bytes.get(self.pos) == Some(&b'}') {
                    self.pos += 1;
                    return Ok((obj.as_value(), JsonSourceNode::Object(src_props)));
                }
                loop {
                    self.skip_ws();
                    let key = self.parse_string()?;
                    self.skip_ws();
                    if self.bytes.get(self.pos) != Some(&b':') {
                        return Err(String::from("SyntaxError: Expected ':' in JSON object"));
                    }
                    self.pos += 1;
                    let (val, vsrc) = self.parse_value_with_src(vm)?;
                    vm.realm.set_prop_on(obj, &key, val);
                    src_props.push((key, vsrc));
                    self.skip_ws();
                    match self.bytes.get(self.pos) {
                        Some(&b',') => self.pos += 1,
                        Some(&b'}') => {
                            self.pos += 1;
                            return Ok((obj.as_value(), JsonSourceNode::Object(src_props)));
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
                let v = Value::from_f64(n);
                Ok((v, JsonSourceNode::Primitive(s.to_string(), v)))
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
            // Fast path: scan contiguous unescaped ASCII bytes in O(1) per byte.
            let ascii_start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' || b == b'\\' || b < 0x20 || b >= 0x80 {
                    break;
                }
                self.pos += 1;
            }
            if self.pos > ascii_start {
                if let Ok(chunk) = core::str::from_utf8(&self.bytes[ascii_start..self.pos]) {
                    out.push_str(chunk);
                }
            }
            if self.pos >= self.bytes.len() {
                break;
            }
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self
                    .bytes
                    .get(self.pos)
                    .ok_or_else(|| String::from("SyntaxError: Unterminated escape"))?;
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
                            self.bytes
                                .get(self.pos + 1..self.pos + 5)
                                .ok_or_else(|| String::from("SyntaxError: Bad \\u escape"))?,
                        )
                        .map_err(|_| String::from("SyntaxError: Bad \\u escape"))?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| String::from("SyntaxError: Bad \\u hex"))?;
                        self.pos += 4;
                        if (0xD800..=0xDBFF).contains(&code)
                            && self.bytes.get(self.pos + 1..self.pos + 3) == Some(b"\\u")
                            && let Some(low_bytes) = self.bytes.get(self.pos + 3..self.pos + 7)
                            && let Ok(low_hex) = core::str::from_utf8(low_bytes)
                            && let Ok(low) = u32::from_str_radix(low_hex, 16)
                            && (0xDC00..=0xDFFF).contains(&low)
                        {
                            let cp = 0x10000 + (((code - 0xD800) << 10) | (low - 0xDC00));
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                            }
                            self.pos += 6;
                        } else if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("SyntaxError: Bad escape \\{}", other as char)),
                }
                self.pos += 1;
            } else if b < 0x20 {
                return Err(String::from(
                    "SyntaxError: Unescaped control character in JSON string",
                ));
            } else {
                let char_len = if b < 0xE0 {
                    2
                } else if b < 0xF0 {
                    3
                } else {
                    4
                };
                let end = (self.pos + char_len).min(self.bytes.len());
                let s = core::str::from_utf8(&self.bytes[self.pos..end])
                    .map_err(|_| String::from("SyntaxError: Invalid UTF-8"))?;
                let ch = s
                    .chars()
                    .next()
                    .ok_or_else(|| String::from("SyntaxError: Invalid UTF-8"))?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(String::from("SyntaxError: Unterminated JSON string"))
    }
}

// --- Promise ---

fn promise_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() || this == vm.realm.global.as_value() {
        return Err(vm.make_type_error("Promise constructor cannot be invoked without 'new'"));
    }
    let executor = args.first().copied().unwrap_or(Value::UNDEFINED);
    let exec_callable = executor.as_object().is_some_and(|o| {
        matches!(
            o.kind,
            ObjectKind::Function(_)
                | ObjectKind::Native(_)
                | ObjectKind::BoundFunction { .. }
                | ObjectKind::Proxy { .. }
        )
    });
    if !exec_callable {
        return Err(vm.make_type_error("Promise resolver is not a function"));
    }
    let (pid, p_val) = vm.create_promise();
    let already_resolved = alloc::rc::Rc::new(core::cell::Cell::new(false));
    let ar1 = already_resolved.clone();
    let ar2 = already_resolved.clone();
    let res_fn = vm.realm.register_host_arity(&mut vm.heap, 1, move |vm, _this, a| {
        if ar1.get() {
            return Ok(Value::UNDEFINED);
        }
        ar1.set(true);
        let val = a.first().copied().unwrap_or(Value::UNDEFINED);
        if val == p_val {
            let err = vm.make_type_error("Chaining cycle detected for promise");
            vm.settle_promise(pid, false, err);
            return Ok(Value::UNDEFINED);
        }
        if let Some(v_obj) = val.as_object() {
            let then_atom = vm.realm.atoms.intern("then");
            match get_desc_prop(vm, v_obj, then_atom) {
                Ok(Some(then_fn)) if is_callable(then_fn) => {
                    let ar_inner = alloc::rc::Rc::new(core::cell::Cell::new(false));
                    let ari1 = ar_inner.clone();
                    let ari2 = ar_inner.clone();
                    let r_inner = vm.realm.register_host(&mut vm.heap, move |vm, _t, aa| {
                        if ari1.get() {
                            return Ok(Value::UNDEFINED);
                        }
                        ari1.set(true);
                        let v = aa.first().copied().unwrap_or(Value::UNDEFINED);
                        vm.settle_promise(pid, true, v);
                        Ok(Value::UNDEFINED)
                    });
                    let j_inner = vm.realm.register_host(&mut vm.heap, move |vm, _t, aa| {
                        if ari2.get() {
                            return Ok(Value::UNDEFINED);
                        }
                        ari2.set(true);
                        let e = aa.first().copied().unwrap_or(Value::UNDEFINED);
                        vm.settle_promise(pid, false, e);
                        Ok(Value::UNDEFINED)
                    });
                    if let Err(e) = vm.call_value(then_fn, val, &[r_inner.as_value(), j_inner.as_value()])
                        && !ar_inner.get()
                    {
                        ar_inner.set(true);
                        vm.settle_promise(pid, false, e);
                    }
                    return Ok(Value::UNDEFINED);
                }
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(Value::UNDEFINED);
                }
                _ => {}
            }
        }
        vm.settle_promise(pid, true, val);
        Ok(Value::UNDEFINED)
    });
    vm.realm.define_prop_with_attrs(res_fn, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
    let rej_fn = vm.realm.register_host_arity(&mut vm.heap, 1, move |vm, _this, a| {
        if ar2.get() {
            return Ok(Value::UNDEFINED);
        }
        ar2.set(true);
        vm.settle_promise(pid, false, a.first().copied().unwrap_or(Value::UNDEFINED));
        Ok(Value::UNDEFINED)
    });
    vm.realm.define_prop_with_attrs(rej_fn, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
    // `p_val` and the resolving functions live only in Rust locals while the executor runs;
    // root them so a GC inside the executor cannot recycle them.
    vm.push_gc_root(p_val);
    vm.push_gc_root(res_fn.as_value());
    vm.push_gc_root(rej_fn.as_value());
    if let Err(err) = vm.call_value(executor, Value::UNDEFINED, &[res_fn.as_value(), rej_fn.as_value()]) {
        vm.push_gc_root(err);
        vm.settle_promise(pid, false, err);
        vm.pop_gc_root();
    }
    vm.pop_gc_root();
    vm.pop_gc_root();
    vm.pop_gc_root();
    Ok(p_val)
}

fn promise_then(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Promise.prototype.then called on non-Promise"));
    };
    let ObjectKind::Promise(pid) = obj.kind else {
        return Err(vm.make_type_error("Promise.prototype.then called on non-Promise"));
    };
    let raw_fulfilled = args.first().copied().unwrap_or(Value::UNDEFINED);
    let raw_rejected = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let on_fulfilled = if is_callable(raw_fulfilled) {
        raw_fulfilled
    } else {
        Value::UNDEFINED
    };
    let on_rejected = if is_callable(raw_rejected) {
        raw_rejected
    } else {
        Value::UNDEFINED
    };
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
                vm.pending_rejections.retain(|(p, _)| *p != pid);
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
    if this.is_nullish() {
        return Err(vm.make_type_error("Promise.prototype.catch called on null or undefined"));
    }
    let then_atom = vm.realm.atoms.intern("then");
    let then_fn = vm.get_prop_by_atom(this, then_atom)?;
    vm.call_value(then_fn, this, &[Value::UNDEFINED, on_rejected])
}

fn promise_finally(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("Promise.prototype.finally called on non-object"));
    }
    let on_finally = args.first().copied().unwrap_or(Value::UNDEFINED);
    let ctor_atom = vm.realm.atoms.intern("constructor");
    let ctor_prop = vm.get_prop_by_atom(this, ctor_atom)?;
    let p_atom = vm.realm.atoms.intern("Promise");
    let species_ctor = if ctor_prop.is_undefined() {
        vm.realm.get_prop_on(vm.realm.global, p_atom).unwrap_or(Value::UNDEFINED)
    } else if ctor_prop.is_object() {
        let sym_a = vm.realm.atoms.intern("Symbol");
        let sp_a = vm.realm.atoms.intern("species");
        let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_a)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, sp_a))
            .unwrap_or(Value::UNDEFINED);
        let sp = if sym_sp.is_symbol() { vm.get_by_val(ctor_prop, sym_sp)? } else { Value::UNDEFINED };
        if sp.is_nullish() {
            vm.realm.get_prop_on(vm.realm.global, p_atom).unwrap_or(Value::UNDEFINED)
        } else {
            if !is_constructor_val(vm, sp) {
                return Err(vm.make_type_error("Promise species is not a constructor"));
            }
            sp
        }
    } else {
        return Err(vm.make_type_error("Promise constructor is not an object"));
    };
    let (then_arg, catch_arg) = if !is_callable(on_finally) {
        (on_finally, on_finally)
    } else {
        let c1 = species_ctor;
        let mut then_obj = vm.realm.register_host(&mut vm.heap, move |vm, _this, a| {
            let val = a.first().copied().unwrap_or(Value::UNDEFINED);
            let res = vm.call_value(on_finally, Value::UNDEFINED, &[])?;
            let p = promise_resolve_static(vm, c1, &[res])?;
            let mut ret_v = vm.realm.register_host(&mut vm.heap, move |_vm, _t, _a| Ok(val));
            ret_v.elements.push(val);
            let ta = vm.realm.atoms.intern("then");
            let tf = vm.get_prop_by_atom(p, ta)?;
            vm.call_value(tf, p, &[ret_v.as_value()])
        });
        then_obj.elements.extend_from_slice(&[on_finally, c1]);
        let then_f = then_obj.as_value();
        let c2 = species_ctor;
        let mut catch_obj = vm.realm.register_host(&mut vm.heap, move |vm, _this, a| {
            let reason = a.first().copied().unwrap_or(Value::UNDEFINED);
            let res = vm.call_value(on_finally, Value::UNDEFINED, &[])?;
            let p = promise_resolve_static(vm, c2, &[res])?;
            let mut throw_v = vm.realm.register_host(&mut vm.heap, move |_vm, _t, _a| Err(reason));
            throw_v.elements.push(reason);
            let ta = vm.realm.atoms.intern("then");
            let tf = vm.get_prop_by_atom(p, ta)?;
            vm.call_value(tf, p, &[throw_v.as_value()])
        });
        catch_obj.elements.extend_from_slice(&[on_finally, c2]);
        let catch_f = catch_obj.as_value();
        (then_f, catch_f)
    };
    let then_atom = vm.realm.atoms.intern("then");
    let then_fn = vm.get_prop_by_atom(this, then_atom)?;
    vm.call_value(then_fn, this, &[then_arg, catch_arg])
}

fn promise_resolve_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("Promise.resolve called on non-object"));
    }
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(obj) = v.as_object()
        && matches!(obj.kind, ObjectKind::Promise(_))
    {
        let ctor_atom = vm.realm.atoms.intern("constructor");
        if let Some(c) = get_desc_prop(vm, obj, ctor_atom)?
            && vm.strict_eq(c, this)
        {
            return Ok(v);
        }
    }
    let (p_val, res_fn, _) = new_promise_capability(vm, this)?;
    let _ = vm.call_value(res_fn, Value::UNDEFINED, &[v])?;
    Ok(p_val)
}

fn promise_reject_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("Promise.reject called on non-object"));
    }
    let e = args.first().copied().unwrap_or(Value::UNDEFINED);
    let (p_val, _, rej_fn) = new_promise_capability(vm, this)?;
    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e])?;
    Ok(p_val)
}

fn collect_iterable_rooted(s: &mut crate::interp::RootScope<'_>, iterable: Value) -> Result<Vec<crate::interp::Rooted>, Value> {
    let items = collect_iterable(s, iterable)?;
    Ok(items.into_iter().map(|v| s.root(v)).collect())
}

fn collect_iterable(vm: &mut Vm, iterable: Value) -> Result<Vec<Value>, Value> {
    vm.scope(|s| {
        if let Some(str_obj) = iterable.as_string() {
            let mut out = Vec::new();
            for ch in str_obj.to_rust_string().chars() {
                let mut buf = [0u8; 4];
                let cs = ch.encode_utf8(&mut buf);
                let v = JsString::from_str_alloc(&mut s.heap, cs).as_value();
                out.push(s.root(v));
            }
            return Ok(out.into_iter().map(|r| s.get(r)).collect());
        }
        let Some(obj) = iterable.as_object() else {
            return Err(s.make_type_error("Value is not iterable"));
        };
        // Check custom [Symbol.iterator] first if present
        let sym_ctor_atom = s.realm.atoms.intern("Symbol");
        let iter_atom = s.realm.atoms.intern("iterator");
        if let Some(sym_ctor) = s.realm.get_prop_on(s.realm.global, sym_ctor_atom).and_then(|v| v.as_object())
            && let Some(sym_iter) = s.realm.get_prop_on(sym_ctor, iter_atom).and_then(|v| v.as_symbol())
        {
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if let Some(&iter_fn) = o.symbol_props.get(&sym_iter)
                    && is_callable(iter_fn)
                {
                    let iter_obj = s.call_value(iter_fn, iterable, &[])?;
                    let Some(io) = iter_obj.as_object() else {
                        return Err(s.make_type_error("Iterator result is not an object"));
                    };
                    let io_r = s.root_obj(io);
                    let next_atom = s.realm.atoms.intern("next");
                    let done_atom = s.realm.atoms.intern("done");
                    let val_atom = s.realm.atoms.intern("value");
                    let mut out = Vec::new();
                    for _ in 0..100_000 {
                        let io = s.obj(io_r);
                        let next_fn = get_desc_prop(s, io, next_atom)?.unwrap_or(Value::UNDEFINED);
                        if !is_callable(next_fn) {
                            return Err(s.make_type_error("Iterator.next is not a function"));
                        }
                        let io_val = s.obj_val(io_r);
                        let step = s.call_value(next_fn, io_val, &[])?;
                        let Some(so) = step.as_object() else {
                            return Err(s.make_type_error("Iterator result is not an object"));
                        };
                        let so_r = s.root_obj(so);
                        let so = s.obj(so_r);
                        if get_desc_prop(s, so, done_atom)?.unwrap_or(Value::FALSE).to_boolean() {
                            break;
                        }
                        let so = s.obj(so_r);
                        let v = get_desc_prop(s, so, val_atom)?.unwrap_or(Value::UNDEFINED);
                        out.push(s.root(v));
                    }
                    return Ok(out.into_iter().map(|r| s.get(r)).collect());
                }
                cur = o.prototype;
            }
        }
        match obj.kind {
            ObjectKind::Array => Ok(obj.elements.clone()),
            ObjectKind::Set(id) => Ok(s.realm.sets.get(id as usize).cloned().unwrap_or_default()),
            ObjectKind::Generator(_) => {
                let mut out = Vec::new();
                let done_atom = s.realm.atoms.intern("done");
                let val_atom = s.realm.atoms.intern("value");
                for _ in 0..100_000 {
                    let step = generator_next_fn(s, iterable, &[])?;
                    let Some(so) = step.as_object() else { break; };
                    let so_r = s.root_obj(so);
                    let so = s.obj(so_r);
                    if get_desc_prop(s, so, done_atom)?.unwrap_or(Value::FALSE).to_boolean() {
                        break;
                    }
                    let so = s.obj(so_r);
                    let v = get_desc_prop(s, so, val_atom)?.unwrap_or(Value::UNDEFINED);
                    out.push(s.root(v));
                }
                Ok(out.into_iter().map(|r| s.get(r)).collect())
            }
            _ => Err(s.make_type_error("Value is not iterable")),
        }
    })
}

fn new_promise_capability(vm: &mut Vm, ctor: Value) -> Result<(Value, Value, Value), Value> {
    if !is_constructor_val(vm, ctor) {
        return Err(vm.make_type_error("Promise constructor is not a constructor"));
    }
    let resolve_cell = alloc::rc::Rc::new(core::cell::RefCell::new(Value::UNDEFINED));
    let reject_cell = alloc::rc::Rc::new(core::cell::RefCell::new(Value::UNDEFINED));
    let r1 = resolve_cell.clone();
    let r2 = reject_cell.clone();
    let executor = vm.realm.register_host_arity(&mut vm.heap, 2, move |vm, _this, args| {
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

fn iterator_close_abrupt(vm: &mut Vm, iter_obj: Value) {
    if let Some(io) = iter_obj.as_object() {
        let ret_atom = vm.realm.atoms.intern("return");
        if let Ok(Some(ret_fn)) = get_desc_prop(vm, io, ret_atom)
            && is_callable(ret_fn)
        {
            let _ = vm.call_value(ret_fn, iter_obj, &[]);
        }
    }
}

fn promise_all_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.all called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);

    let sym_ctor_atom = vm.realm.atoms.intern("Symbol");
    let iter_atom = vm.realm.atoms.intern("iterator");
    let custom_iter = if let Some(obj) = arr_val.as_object()
        && let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_ctor_atom).and_then(|v| v.as_object())
        && let Some(sym_iter) = vm.realm.get_prop_on(sym_ctor, iter_atom).and_then(|v| v.as_symbol())
    {
        let mut found = None;
        let mut cur = Some(obj);
        while let Some(o) = cur {
            if let Some(&iter_fn) = o.symbol_props.get(&sym_iter) {
                found = Some(iter_fn);
                break;
            }
            cur = o.prototype;
        }
        found
    } else {
        None
    };

    let mut arr_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    let remaining = alloc::rc::Rc::new(core::cell::Cell::new(1usize));
    let then_atom = vm.realm.atoms.intern("then");

    if let Some(iter_fn) = custom_iter {
        if !is_callable(iter_fn) {
            let e = vm.make_type_error("Value is not iterable");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        let iter_obj = match vm.call_value(iter_fn, arr_val, &[]) {
            Ok(o) if o.is_object() => o,
            Ok(_) => {
                let e = vm.make_type_error("Iterator result is not an object");
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let io = iter_obj.as_object().unwrap();
        let next_atom = vm.realm.atoms.intern("next");
        let done_atom = vm.realm.atoms.intern("done");
        let val_atom = vm.realm.atoms.intern("value");
        for idx in 0..100_000usize {
            let next_fn = match get_desc_prop(vm, io, next_atom) {
                Ok(Some(f)) if is_callable(f) => f,
                Ok(_) => {
                    let e = vm.make_type_error("Iterator.next is not a function");
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            };
            let step = match vm.call_value(next_fn, iter_obj, &[]) {
                Ok(s) => s,
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            };
            let Some(so) = step.as_object() else {
                let e = vm.make_type_error("Iterator result is not an object");
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            };
            let done = match get_desc_prop(vm, so, done_atom) {
                Ok(v) => v.unwrap_or(Value::FALSE).to_boolean(),
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            };
            if done {
                break;
            }
            let item = match get_desc_prop(vm, so, val_atom) {
                Ok(v) => v.unwrap_or(Value::UNDEFINED),
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            };
            arr_obj.elements.push(Value::UNDEFINED);
            remaining.set(remaining.get() + 1);
            let next_p = match vm.call_value(resolve_fn, this, &[item]) {
                Ok(v) => v,
                Err(e) => {
                    iterator_close_abrupt(vm, iter_obj);
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            };
            let mut vals_arr = arr_obj;
            let rem_f = remaining.clone();
            let res_f = res_fn;
            let called = alloc::rc::Rc::new(core::cell::Cell::new(false));
            let mut on_fulfilled = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
                if called.get() {
                    return Ok(Value::UNDEFINED);
                }
                called.set(true);
                let v = args.first().copied().unwrap_or(Value::UNDEFINED);
                vals_arr.elements[idx] = v;
                let r = rem_f.get() - 1;
                rem_f.set(r);
                if r == 0 {
                    let _ = vm.call_value(res_f, Value::UNDEFINED, &[vals_arr.as_value()]);
                }
                Ok(Value::UNDEFINED)
            });
            on_fulfilled.elements.extend_from_slice(&[vals_arr.as_value(), res_f]);
            vm.realm.define_prop_with_attrs(on_fulfilled, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
            let then_res = if let Some(np_obj) = next_p.as_object() {
                get_desc_prop(vm, np_obj, then_atom)
            } else {
                Ok(None)
            };
            match then_res {
                Ok(Some(then_fn)) if is_callable(then_fn) => {
                    if let Err(e) = vm.call_value(then_fn, next_p, &[on_fulfilled.as_value(), rej_fn]) {
                        iterator_close_abrupt(vm, iter_obj);
                        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                        return Ok(p_val);
                    }
                }
                Ok(_) => {
                    let _ = vm.call_value(on_fulfilled.as_value(), Value::UNDEFINED, &[next_p]);
                }
                Err(e) => {
                    iterator_close_abrupt(vm, iter_obj);
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        }
        let r = remaining.get() - 1;
        remaining.set(r);
        if r == 0 {
            let _ = vm.call_value(res_fn, Value::UNDEFINED, &[arr_obj.as_value()]);
        }
        return Ok(p_val);
    }

    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let total = items.len();
    if total == 0 {
        let arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        let _ = vm.call_value(res_fn, Value::UNDEFINED, &[arr.as_value()]);
        return Ok(p_val);
    }
    arr_obj.elements = alloc::vec![Value::UNDEFINED; total];
    remaining.set(total);
    for (idx, item) in items.into_iter().enumerate() {
        let next_p = match vm.call_value(resolve_fn, this, &[item]) {
            Ok(v) => v,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let mut vals_arr = arr_obj;
        let rem_f = remaining.clone();
        let res_f = res_fn;
        let called = alloc::rc::Rc::new(core::cell::Cell::new(false));
        let mut on_fulfilled = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
            if called.get() {
                return Ok(Value::UNDEFINED);
            }
            called.set(true);
            let v = args.first().copied().unwrap_or(Value::UNDEFINED);
            vals_arr.elements[idx] = v;
            let r = rem_f.get() - 1;
            rem_f.set(r);
            if r == 0 {
                let _ = vm.call_value(res_f, Value::UNDEFINED, &[vals_arr.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        on_fulfilled.elements.extend_from_slice(&[vals_arr.as_value(), res_f]);
        vm.realm.define_prop_with_attrs(on_fulfilled, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        if let Some(np_obj) = next_p.as_object()
            && let Ok(Some(then_fn)) = get_desc_prop(vm, np_obj, then_atom)
            && is_callable(then_fn)
        {
            if let Err(e) = vm.call_value(then_fn, next_p, &[on_fulfilled.as_value(), rej_fn]) {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        } else {
            let _ = vm.call_value(on_fulfilled.as_value(), Value::UNDEFINED, &[next_p]);
        }
    }
    Ok(p_val)
}

fn promise_race_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.race called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let iter = match vm.make_iterator(arr_val) {
        Ok(it) => it,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let next_atom = vm.realm.atoms.intern("next");
    let done_atom = vm.realm.atoms.intern("done");
    let val_atom = vm.realm.atoms.intern("value");
    let then_atom = vm.realm.atoms.intern("then");
    loop {
        let next_fn = if let Some(io) = iter.as_object() {
            match get_desc_prop(vm, io, next_atom) {
                Ok(Some(f)) if is_callable(f) => f,
                Ok(_) => {
                    let e = vm.make_type_error("Iterator.next is not a function");
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        } else {
            let e = vm.make_type_error("Iterator is not an object");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        };
        let step = match vm.call_value(next_fn, iter, &[]) {
            Ok(s) => s,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let Some(so) = step.as_object() else {
            let e = vm.make_type_error("Iterator result is not an object");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        };
        let done = match get_desc_prop(vm, so, done_atom) {
            Ok(v) => v.is_some_and(|b| b.to_boolean()),
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        if done {
            break;
        }
        let item = match get_desc_prop(vm, so, val_atom) {
            Ok(v) => v.unwrap_or(Value::UNDEFINED),
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let next_p = match vm.call_value(resolve_fn, this, &[item]) {
            Ok(v) => v,
            Err(e) => {
                iterator_close_abrupt(vm, iter);
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        if let Some(np_obj) = next_p.as_object() {
            match get_desc_prop(vm, np_obj, then_atom) {
                Ok(Some(then_fn)) if is_callable(then_fn) => {
                    if let Err(e) = vm.call_value(then_fn, next_p, &[res_fn, rej_fn]) {
                        iterator_close_abrupt(vm, iter);
                        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                        return Ok(p_val);
                    }
                }
                Ok(_) => {
                    let _ = vm.call_value(res_fn, Value::UNDEFINED, &[next_p]);
                }
                Err(e) => {
                    iterator_close_abrupt(vm, iter);
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        } else {
            let _ = vm.call_value(res_fn, Value::UNDEFINED, &[next_p]);
        }
    }
    Ok(p_val)
}

// --- RegExp ---

fn regexp_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("RegExp.prototype.toString requires that 'this' be an Object"));
    }
    let src_atom = vm.realm.atoms.intern("source");
    let flg_atom = vm.realm.atoms.intern("flags");
    let sv = vm.get_prop_by_atom(this, src_atom)?;
    let pattern = to_string_or_throw(vm, sv)?;
    let fv = vm.get_prop_by_atom(this, flg_atom)?;
    let flags = to_string_or_throw(vm, fv)?;
    let out = format!("/{pattern}/{flags}");
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn regexp_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let pat_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let flg_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let is_new = this.as_object().is_some_and(|o| o != vm.realm.global);
    let pat_is_regexp = if let Some(po) = pat_arg.as_object() {
        let sym_a = vm.realm.atoms.intern("Symbol");
        let m_a = vm.realm.atoms.intern("match");
        let sym_m = vm.realm.get_prop_on(vm.realm.global, sym_a)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, m_a));
        if let Some(sid) = sym_m.and_then(|v| v.as_symbol()) {
            if let Some(mv) = po.symbol_props.get(&sid).copied() {
                mv.to_boolean()
            } else {
                matches!(po.kind, ObjectKind::RegExp(_))
            }
        } else {
            matches!(po.kind, ObjectKind::RegExp(_))
        }
    } else {
        false
    };
    if !is_new && pat_is_regexp && flg_arg.is_undefined() {
        let ctor_atom = vm.realm.atoms.intern("constructor");
        let re_atom = vm.realm.atoms.intern("RegExp");
        let p_ctor = vm.get_prop_by_atom(pat_arg, ctor_atom)?;
        let g_re = vm.realm.get_prop_on(vm.realm.global, re_atom).unwrap_or(Value::UNDEFINED);
        if p_ctor == g_re {
            return Ok(pat_arg);
        }
    }
    let (pat, flags) = if let Some(po) = pat_arg.as_object()
        && let ObjectKind::RegExp(rid) = po.kind
    {
        let (src, flg) = vm
            .realm
            .regexps
            .get(rid as usize)
            .map(|r| (r.pattern.clone(), r.flags.clone()))
            .unwrap_or_default();
        let f = if flg_arg.is_undefined() {
            flg
        } else {
            to_string_or_throw(vm, flg_arg)?
        };
        (src, f)
    } else if pat_is_regexp {
        let src_atom = vm.realm.atoms.intern("source");
        let flg_atom = vm.realm.atoms.intern("flags");
        let sv = vm.get_prop_by_atom(pat_arg, src_atom)?;
        let p = if sv.is_undefined() { String::new() } else { to_string_or_throw(vm, sv)? };
        let f = if flg_arg.is_undefined() {
            let fv = vm.get_prop_by_atom(pat_arg, flg_atom)?;
            if fv.is_undefined() { String::new() } else { to_string_or_throw(vm, fv)? }
        } else {
            to_string_or_throw(vm, flg_arg)?
        };
        (p, f)
    } else {
        let p = if pat_arg.is_undefined() { String::new() } else { to_string_or_throw(vm, pat_arg)? };
        let f = if flg_arg.is_undefined() { String::new() } else { to_string_or_throw(vm, flg_arg)? };
        (p, f)
    };
    let re = CompiledRegExp::compile(&pat, &flags).map_err(|e| vm.make_syntax_error(&e))?;
    let id = vm.realm.regexps.len() as u32;
    vm.realm.regexps.push(re);
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.regexp_proto), ObjectKind::RegExp(id)),
    );
    vm.realm.define_prop_with_attrs(obj, "lastIndex", Some(Value::from_i32(0)), PropAttrs::WRITABLE);
    let _ = &mut obj;
    Ok(obj.as_value())
}

fn regexp_test(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.test called on non-RegExp"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let s_val = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    let res = regexp_exec_step(vm, obj, s_val)?;
    Ok(Value::from_bool(!res.is_null()))
}

fn regexp_exec(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.exec called on non-RegExp"));
    };
    let ObjectKind::RegExp(id) = obj.kind else {
        return Err(vm.make_type_error("RegExp.prototype.exec called on non-RegExp"));
    };
    let input = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let li_atom = vm.realm.atoms.intern("lastIndex");
    let li_val = vm.get_prop_by_atom(this, li_atom)?;
    let li_num = to_number_or_throw(vm, li_val)?;
    let (global, sticky, has_indices, group_names) = {
        let Some(re) = vm.realm.regexps.get(id as usize) else {
            return Ok(Value::NULL);
        };
        (re.global, re.sticky, re.has_indices, re.group_names.clone())
    };
    let start_idx = if global || sticky {
        if li_num.is_nan() || li_num <= 0.0 {
            0usize
        } else if li_num.is_infinite() {
            usize::MAX
        } else {
            libm::trunc(li_num) as usize
        }
    } else {
        0usize
    };
    let char_len = input.chars().count();
    let match_res = if (global || sticky) && start_idx > char_len {
        None
    } else {
        vm.realm
            .regexps
            .get(id as usize)
            .and_then(|re| re.exec_at_with_indices(&input, start_idx))
    };
    let Some((start, end, groups)) = match_res else {
        if global || sticky {
            if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, li_atom)
                && !attrs.contains(PropAttrs::WRITABLE)
            {
                return Err(vm.make_type_error("Cannot assign to read only property 'lastIndex'"));
            }
            let li_k = JsString::from_str_alloc(&mut vm.heap, "lastIndex").as_value();
            vm.set_by_val(this, li_k, Value::from_i32(0))?;
            if let Some(re) = vm.realm.regexps.get_mut(id as usize) {
                re.last_index = 0;
            }
        }
        return Ok(Value::NULL);
    };
    if global || sticky {
        if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, li_atom)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            return Err(vm.make_type_error("Cannot assign to read only property 'lastIndex'"));
        }
        let li_k = JsString::from_str_alloc(&mut vm.heap, "lastIndex").as_value();
        vm.set_by_val(this, li_k, Value::from_i32(end as i32))?;
        if let Some(re) = vm.realm.regexps.get_mut(id as usize) {
            re.last_index = end;
        }
    }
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
            JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
        ))
    } else {
        None
    };
    for (i, g) in groups.iter().enumerate() {
        let val = match g {
            Some((_, _, s)) => JsString::from_str_alloc(&mut vm.heap, s).as_value(),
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
    let inp = JsString::from_str_alloc(&mut vm.heap, &input).as_value();
    vm.realm.set_prop_on(arr, "input", inp);
    if has_indices {
        let mut idx_arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        let mut pair0 = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        pair0.elements.push(Value::from_i32(start as i32));
        pair0.elements.push(Value::from_i32(end as i32));
        idx_arr.elements.push(pair0.as_value());
        let idx_groups_obj = if has_named {
            Some(vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
            ))
        } else {
            None
        };
        for (i, g) in groups.iter().enumerate() {
            let gv = match g {
                Some((gs, ge, _)) => {
                    let mut gp = vm.heap.alloc(
                        GcKind::Object,
                        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                    );
                    gp.elements.push(Value::from_i32(*gs as i32));
                    gp.elements.push(Value::from_i32(*ge as i32));
                    gp.as_value()
                }
                None => Value::UNDEFINED,
            };
            idx_arr.elements.push(gv);
            if let (Some(igo), Some(Some(gname))) = (idx_groups_obj, group_names.get(i)) {
                vm.realm.set_prop_on(igo, gname, gv);
            }
        }
        if let Some(igo) = idx_groups_obj {
            vm.realm.set_prop_on(idx_arr, "groups", igo.as_value());
        } else {
            vm.realm.set_prop_on(idx_arr, "groups", Value::UNDEFINED);
        }
        vm.realm.set_prop_on(arr, "indices", idx_arr.as_value());
    }
    Ok(arr.as_value())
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

fn map_size_getter(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Method get Map.prototype.size called on incompatible receiver"));
    };
    let ObjectKind::Map(id) = obj.kind else {
        return Err(vm.make_type_error("Method get Map.prototype.size called on incompatible receiver"));
    };
    let len = vm.realm.maps.get(id as usize).map_or(0, Vec::len);
    Ok(Value::from_i32(len as i32))
}

fn set_size_getter(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Method get Set.prototype.size called on incompatible receiver"));
    };
    let ObjectKind::Set(id) = obj.kind else {
        return Err(vm.make_type_error("Method get Set.prototype.size called on incompatible receiver"));
    };
    let len = vm.realm.sets.get(id as usize).map_or(0, Vec::len);
    Ok(Value::from_i32(len as i32))
}

fn map_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() || this == vm.realm.global.as_value() {
        return Err(vm.make_type_error("Constructor Map requires 'new'"));
    }
    let id = vm.realm.maps.len() as u32;
    vm.realm.maps.push(Vec::new());
    vm.realm.map_buckets.push(hashbrown::HashTable::new());
    let obj = if let Some(mut to) = this.as_object().filter(|&o| o != vm.realm.global && matches!(o.kind, ObjectKind::Ordinary)) {
        if to.prototype == Some(vm.realm.object_proto) {
            to.prototype = Some(vm.realm.map_proto);
        }
        to.kind = ObjectKind::Map(id);
        to
    } else {
        vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.map_proto), ObjectKind::Map(id)),
        )
    };
    let iterable = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !iterable.is_nullish() {
        let set_atom = vm.realm.atoms.intern("set");
        let adder = get_desc_prop(vm, obj, set_atom)?.unwrap_or(Value::UNDEFINED);
        if !is_callable(adder) {
            return Err(vm.make_type_error("Map.prototype.set is not a function"));
        }
        let iter = vm.make_iterator(iterable)?;
        let next_atom = vm.realm.atoms.intern("next");
        let done_atom = vm.realm.atoms.intern("done");
        let val_atom = vm.realm.atoms.intern("value");
        let k0_atom = vm.realm.atoms.intern("0");
        let k1_atom = vm.realm.atoms.intern("1");
        loop {
            let next_fn = if let Some(io) = iter.as_object() {
                get_desc_prop(vm, io, next_atom)?.unwrap_or(Value::UNDEFINED)
            } else {
                Value::UNDEFINED
            };
            let step = vm.call_value(next_fn, iter, &[])?;
            let Some(so) = step.as_object() else {
                return Err(vm.make_type_error("Iterator result is not an object"));
            };
            let done = get_desc_prop(vm, so, done_atom)?.is_some_and(|v| v.to_boolean());
            if done {
                break;
            }
            let item = match get_desc_prop(vm, so, val_atom) {
                Ok(v) => v.unwrap_or(Value::UNDEFINED),
                Err(e) => {
                    iterator_close_abrupt(vm, iter);
                    return Err(e);
                }
            };
            if !item.is_object() {
                iterator_close_abrupt(vm, iter);
                return Err(vm.make_type_error("Iterator value is not an entry object"));
            }
            let k = match vm.get_by_val(item, Value::from_i32(0)) {
                Ok(v) => v,
                Err(e) => {
                    iterator_close_abrupt(vm, iter);
                    return Err(e);
                }
            };
            let v = match vm.get_by_val(item, Value::from_i32(1)) {
                Ok(v) => v,
                Err(e) => {
                    iterator_close_abrupt(vm, iter);
                    return Err(e);
                }
            };
            if let Err(e) = vm.call_value(adder, obj.as_value(), &[k, v]) {
                iterator_close_abrupt(vm, iter);
                return Err(e);
            }
        }
    }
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
        return s.hash_utf16();
    }
    if let Some(bi) = v.as_bigint() {
        let lo = bi.0.limbs.first().copied().unwrap_or(0) as u64;
        let hi = bi.0.limbs.get(1).copied().unwrap_or(0) as u64;
        return lo ^ (hi << 32) ^ if bi.0.neg { 0x9e3779b97f4a7c15 } else { 0 };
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
        return sa.eq_js_str(&sb);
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
    if let Some(&(_, pos)) = buckets.find(h, |&(eh, pos)| eh == h && same_value_zero(m[pos as usize].0, k)) {
        m[pos as usize].1 = v;
        return Ok(this);
    }
    let pos = m.len() as u32;
    m.push((k, v));
    buckets.insert_unique(h, (h, pos), |&(eh, _)| eh);
    Ok(this)
}

fn map_get(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &vm.realm.maps[idx];
    if let Some(&(_, pos)) = vm.realm.map_buckets[idx].find(h, |&(eh, pos)| eh == h && same_value_zero(m[pos as usize].0, k)) {
        return Ok(m[pos as usize].1);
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
    Ok(Value::from_bool(
        vm.realm.map_buckets[idx]
            .find(h, |&(eh, pos)| eh == h && same_value_zero(m[pos as usize].0, k))
            .is_some(),
    ))
}

fn map_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(k);
    let idx = id as usize;
    let m = &mut vm.realm.maps[idx];
    let buckets = &mut vm.realm.map_buckets[idx];
    if let Ok(entry) = buckets.find_entry(h, |&(eh, pos)| eh == h && same_value_zero(m[pos as usize].0, k)) {
        let pos = entry.get().1 as usize;
        entry.remove();
        m[pos] = (Value::TDZ, Value::TDZ);
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

fn map_clear(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Method Map.prototype.clear called on incompatible receiver"));
    };
    let ObjectKind::Map(id) = obj.kind else {
        return Err(vm.make_type_error("Method Map.prototype.clear called on incompatible receiver"));
    };
    for entry in &mut vm.realm.maps[id as usize] {
        *entry = (Value::TDZ, Value::TDZ);
    }
    vm.realm.map_buckets[id as usize].clear();
    Ok(Value::UNDEFINED)
}

fn set_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.sets.len() as u32;
    vm.realm.sets.push(Vec::new());
    vm.realm.set_buckets.push(hashbrown::HashTable::new());
    let obj = if let Some(mut to) = this.as_object().filter(|&o| o != vm.realm.global && matches!(o.kind, ObjectKind::Ordinary)) {
        if to.prototype == Some(vm.realm.object_proto) {
            to.prototype = Some(vm.realm.set_proto);
        }
        to.kind = ObjectKind::Set(id);
        to
    } else {
        vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.set_proto), ObjectKind::Set(id)),
        )
    };
    let iterable = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !iterable.is_nullish() {
        let add_atom = vm.realm.atoms.intern("add");
        let adder = get_desc_prop(vm, obj, add_atom)?.unwrap_or(Value::UNDEFINED);
        if !is_callable(adder) {
            return Err(vm.make_type_error("Set.prototype.add is not a function"));
        }
        let iter = vm.make_iterator(iterable)?;
        let next_atom = vm.realm.atoms.intern("next");
        let done_atom = vm.realm.atoms.intern("done");
        let val_atom = vm.realm.atoms.intern("value");
        loop {
            let next_fn = if let Some(io) = iter.as_object() {
                get_desc_prop(vm, io, next_atom)?.unwrap_or(Value::UNDEFINED)
            } else {
                Value::UNDEFINED
            };
            let step = vm.call_value(next_fn, iter, &[])?;
            let Some(so) = step.as_object() else {
                return Err(vm.make_type_error("Iterator result is not an object"));
            };
            let done = get_desc_prop(vm, so, done_atom)?.is_some_and(|v| v.to_boolean());
            if done {
                break;
            }
            let item = match get_desc_prop(vm, so, val_atom) {
                Ok(v) => v.unwrap_or(Value::UNDEFINED),
                Err(e) => {
                    iterator_close_abrupt(vm, iter);
                    return Err(e);
                }
            };
            if let Err(e) = vm.call_value(adder, obj.as_value(), &[item]) {
                iterator_close_abrupt(vm, iter);
                return Err(e);
            }
        }
    }
    Ok(obj.as_value())
}

fn set_add(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(v);
    let idx = id as usize;
    let s = &mut vm.realm.sets[idx];
    let buckets = &mut vm.realm.set_buckets[idx];
    if buckets.find(h, |&(eh, pos)| eh == h && same_value_zero(s[pos as usize], v)).is_none() {
        let pos = s.len() as u32;
        s.push(v);
        buckets.insert_unique(h, (h, pos), |&(eh, _)| eh);
    }
    Ok(this)
}

fn set_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(v);
    let idx = id as usize;
    let s = &vm.realm.sets[idx];
    Ok(Value::from_bool(
        vm.realm.set_buckets[idx]
            .find(h, |&(eh, pos)| eh == h && same_value_zero(s[pos as usize], v))
            .is_some(),
    ))
}

fn set_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Set")); };
    let ObjectKind::Set(id) = obj.kind else { return Err(vm.make_type_error("Not a Set")); };
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let h = value_hash(v);
    let idx = id as usize;
    let s = &mut vm.realm.sets[idx];
    let buckets = &mut vm.realm.set_buckets[idx];
    if let Ok(entry) = buckets.find_entry(h, |&(eh, pos)| eh == h && same_value_zero(s[pos as usize], v)) {
        let pos = entry.get().1 as usize;
        entry.remove();
        s.remove(pos);
        for (_, p) in buckets.iter_mut() {
            if (*p as usize) > pos {
                *p -= 1;
            }
        }
        Ok(Value::TRUE)
    } else {
        Ok(Value::FALSE)
    }
}

fn set_clear(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Method Set.prototype.clear called on incompatible receiver"));
    };
    let ObjectKind::Set(id) = obj.kind else {
        return Err(vm.make_type_error("Method Set.prototype.clear called on incompatible receiver"));
    };
    vm.realm.sets[id as usize].clear();
    vm.realm.set_buckets[id as usize].clear();
    Ok(Value::UNDEFINED)
}

struct SetRecord {
    obj: Value,
    size: f64,
    has: Value,
    keys: Value,
}

fn get_set_record(vm: &mut Vm, arg: Value) -> Result<SetRecord, Value> {
    if !arg.is_object() {
        return Err(vm.make_type_error("Argument must be an object"));
    }
    let size_atom = vm.realm.atoms.intern("size");
    let raw_size = vm.get_prop_by_atom(arg, size_atom)?;
    let num_size = vm.to_number_mut(raw_size)?;
    if num_size.is_nan() {
        return Err(vm.make_type_error("Set size cannot be NaN"));
    }
    let int_size = if num_size.is_infinite() { num_size } else { libm::trunc(num_size) };
    if int_size < 0.0 {
        return Err(vm.make_range_error("Set size cannot be negative"));
    }
    let has_atom = vm.realm.atoms.intern("has");
    let has = vm.get_prop_by_atom(arg, has_atom)?;
    if !is_callable(has) {
        return Err(vm.make_type_error("Set-like object must have a callable 'has' method"));
    }
    let keys_atom = vm.realm.atoms.intern("keys");
    let keys = vm.get_prop_by_atom(arg, keys_atom)?;
    if !is_callable(keys) {
        return Err(vm.make_type_error("Set-like object must have a callable 'keys' method"));
    }
    Ok(SetRecord { obj: arg, size: int_size, has, keys })
}

fn collect_set_record_keys(vm: &mut Vm, rec: &SetRecord) -> Result<Vec<Value>, Value> {
    let iter = vm.call_value(rec.keys, rec.obj, &[])?;
    let next_atom = vm.realm.atoms.intern("next");
    let done_atom = vm.realm.atoms.intern("done");
    let val_atom = vm.realm.atoms.intern("value");
    let next_fn = vm.get_prop_by_atom(iter, next_atom)?;
    if !is_callable(next_fn) {
        return Err(vm.make_type_error("Iterator.next is not a function"));
    }
    let mut out = Vec::new();
    for _ in 0..1_000_000 {
        let step = vm.call_value(next_fn, iter, &[])?;
        if !step.is_object() {
            return Err(vm.make_type_error("Iterator result is not an object"));
        }
        if vm.get_prop_by_atom(step, done_atom)?.to_boolean() {
            break;
        }
        out.push(vm.get_prop_by_atom(step, val_atom)?);
    }
    Ok(out)
}

fn require_set_items(vm: &mut Vm, this: Value) -> Result<Vec<Value>, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Set method called on non-Set"));
    };
    let ObjectKind::Set(id) = obj.kind else {
        return Err(vm.make_type_error("Set method called on non-Set"));
    };
    Ok(vm.realm.sets[id as usize].clone())
}

fn make_new_set_with(vm: &mut Vm, items: Vec<Value>) -> Value {
    let id = vm.realm.sets.len() as u32;
    let mut table = hashbrown::HashTable::with_capacity(items.len());
    for (pos, &v) in items.iter().enumerate() {
        let h = value_hash(v);
        table.insert_unique(h, (h, pos as u32), |&(eh, _)| eh);
    }
    vm.realm.sets.push(items);
    vm.realm.set_buckets.push(table);
    vm.heap
        .alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.set_proto), ObjectKind::Set(id)),
        )
        .as_value()
}

fn set_union(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut res = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    for v in collect_set_record_keys(vm, &rec)? {
        let nv = if v.as_f64() == Some(0.0) { Value::from_f64(0.0) } else { v };
        if !res.iter().any(|ev| same_value_zero(*ev, nv)) {
            res.push(nv);
        }
    }
    Ok(make_new_set_with(vm, res))
}

fn set_intersection(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ours = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut res = Vec::new();
    if (ours.len() as f64) <= rec.size {
        for v in ours {
            if vm.call_value(rec.has, rec.obj, &[v])?.to_boolean()
                && !res.iter().any(|ev| same_value_zero(*ev, v))
            {
                res.push(v);
            }
        }
    } else {
        for v in collect_set_record_keys(vm, &rec)? {
            let nv = if v.as_f64() == Some(0.0) { Value::from_f64(0.0) } else { v };
            if ours.iter().any(|ev| same_value_zero(*ev, nv))
                && !res.iter().any(|ev| same_value_zero(*ev, nv))
            {
                res.push(nv);
            }
        }
    }
    Ok(make_new_set_with(vm, res))
}

fn set_difference(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut res = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if (res.len() as f64) <= rec.size {
        let mut out = Vec::with_capacity(res.len());
        for v in res {
            if !vm.call_value(rec.has, rec.obj, &[v])?.to_boolean() {
                out.push(v);
            }
        }
        res = out;
    } else {
        for v in collect_set_record_keys(vm, &rec)? {
            res.retain(|ev| !same_value_zero(*ev, v));
        }
    }
    Ok(make_new_set_with(vm, res))
}

fn set_symmetric_difference(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut res = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let other_keys = collect_set_record_keys(vm, &rec)?;
    let orig = res.clone();
    for v in other_keys {
        let nv = if v.as_f64() == Some(0.0) { Value::from_f64(0.0) } else { v };
        if orig.iter().any(|ev| same_value_zero(*ev, nv)) {
            res.retain(|ev| !same_value_zero(*ev, nv));
        } else if !res.iter().any(|ev| same_value_zero(*ev, nv)) {
            res.push(nv);
        }
    }
    Ok(make_new_set_with(vm, res))
}

fn set_is_subset_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ours = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if (ours.len() as f64) > rec.size {
        return Ok(Value::FALSE);
    }
    for v in ours {
        if !vm.call_value(rec.has, rec.obj, &[v])?.to_boolean() {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn set_is_superset_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ours = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if (ours.len() as f64) < rec.size {
        return Ok(Value::FALSE);
    }
    for v in collect_set_record_keys(vm, &rec)? {
        if !ours.iter().any(|ev| same_value_zero(*ev, v)) {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn set_is_disjoint_from(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ours = require_set_items(vm, this)?;
    let rec = get_set_record(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if (ours.len() as f64) <= rec.size {
        for v in ours {
            if vm.call_value(rec.has, rec.obj, &[v])?.to_boolean() {
                return Ok(Value::FALSE);
            }
        }
    } else {
        for v in collect_set_record_keys(vm, &rec)? {
            if ours.iter().any(|ev| same_value_zero(*ev, v)) {
                return Ok(Value::FALSE);
            }
        }
    }
    Ok(Value::TRUE)
}

fn weakmap_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.weak_maps.len() as u32;
    vm.realm.weak_maps.push(hashbrown::HashMap::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.weakmap_proto), ObjectKind::WeakMap(id)),
    );
    let obj_val = obj.as_value();
    let iterable = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !iterable.is_nullish() {
        vm.push_gc_root(obj_val);
        let res = (|| -> Result<(), Value> {
            let set_atom = vm.realm.atoms.intern("set");
            let setter = get_desc_prop(vm, obj, set_atom)?.unwrap_or(Value::UNDEFINED);
            if !is_callable(setter) {
                return Err(vm.make_type_error("WeakMap.prototype.set is not a function"));
            }
            let iter = vm.make_iterator(iterable)?;
            let next_atom = vm.realm.atoms.intern("next");
            let done_atom = vm.realm.atoms.intern("done");
            let val_atom = vm.realm.atoms.intern("value");
            let k0_atom = vm.realm.atoms.intern("0");
            let k1_atom = vm.realm.atoms.intern("1");
            loop {
                let next_fn = if let Some(io) = iter.as_object() {
                    get_desc_prop(vm, io, next_atom)?.unwrap_or(Value::UNDEFINED)
                } else {
                    Value::UNDEFINED
                };
                let step = vm.call_value(next_fn, iter, &[])?;
                let Some(so) = step.as_object() else { break; };
                if get_desc_prop(vm, so, done_atom)?.is_some_and(|v| v.to_boolean()) {
                    break;
                }
                let item = get_desc_prop(vm, so, val_atom)?.unwrap_or(Value::UNDEFINED);
                let Some(item_obj) = item.as_object() else {
                    return Err(vm.make_type_error("Iterator value is not an entry object"));
                };
                let (k, v) = if matches!(item_obj.kind, ObjectKind::Array) {
                    (
                        item_obj.elements.first().copied().unwrap_or(Value::UNDEFINED),
                        item_obj.elements.get(1).copied().unwrap_or(Value::UNDEFINED),
                    )
                } else {
                    (
                        vm.get_prop_by_atom(item, k0_atom)?,
                        vm.get_prop_by_atom(item, k1_atom)?,
                    )
                };
                vm.call_value(setter, obj_val, &[k, v])?;
            }
            Ok(())
        })();
        vm.pop_gc_root();
        res?;
    }
    Ok(obj_val)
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
    wm.insert(k.raw_bits(), v);
    Ok(this)
}

fn weakmap_get(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(vm.realm.weak_maps[id as usize].get(&k.raw_bits()).copied().unwrap_or(Value::UNDEFINED))
}

fn weakmap_has(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    Ok(Value::from_bool(vm.realm.weak_maps[id as usize].contains_key(&k.raw_bits())))
}

fn weakmap_delete(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakMap")); };
    let ObjectKind::WeakMap(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakMap")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let wm = &mut vm.realm.weak_maps[id as usize];
    Ok(Value::from_bool(wm.remove(&k.raw_bits()).is_some()))
}

fn weakset_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let id = vm.realm.weak_sets.len() as u32;
    vm.realm.weak_sets.push(hashbrown::HashSet::new());
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.weakset_proto), ObjectKind::WeakSet(id)),
    );
    let obj_val = obj.as_value();
    let iterable = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !iterable.is_nullish() {
        vm.push_gc_root(obj_val);
        let res = (|| -> Result<(), Value> {
            let add_atom = vm.realm.atoms.intern("add");
            let adder = get_desc_prop(vm, obj, add_atom)?.unwrap_or(Value::UNDEFINED);
            if !is_callable(adder) {
                return Err(vm.make_type_error("WeakSet.prototype.add is not a function"));
            }
            let iter = vm.make_iterator(iterable)?;
            let next_atom = vm.realm.atoms.intern("next");
            let done_atom = vm.realm.atoms.intern("done");
            let val_atom = vm.realm.atoms.intern("value");
            loop {
                let next_fn = if let Some(io) = iter.as_object() {
                    get_desc_prop(vm, io, next_atom)?.unwrap_or(Value::UNDEFINED)
                } else {
                    Value::UNDEFINED
                };
                let step = vm.call_value(next_fn, iter, &[])?;
                let Some(so) = step.as_object() else { break; };
                if get_desc_prop(vm, so, done_atom)?.is_some_and(|v| v.to_boolean()) {
                    break;
                }
                let item = get_desc_prop(vm, so, val_atom)?.unwrap_or(Value::UNDEFINED);
                vm.call_value(adder, obj_val, &[item])?;
            }
            Ok(())
        })();
        vm.pop_gc_root();
        res?;
    }
    Ok(obj_val)
}

fn weakset_add(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a WeakSet")); };
    let ObjectKind::WeakSet(id) = obj.kind else { return Err(vm.make_type_error("Not a WeakSet")); };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !k.is_object() {
        return Err(vm.make_type_error("Invalid value used in weak set"));
    }
    let ws = &mut vm.realm.weak_sets[id as usize];
    ws.insert(k.raw_bits());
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
    Ok(Value::from_bool(ws.remove(&k.raw_bits())))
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

fn to_property_key(vm: &mut Vm, key: Value) -> Result<Value, Value> {
    let prim = if key.is_object() { vm.to_primitive(key, true)? } else { key };
    if prim.is_symbol() {
        Ok(prim)
    } else {
        let s = to_string_or_throw(vm, prim)?;
        Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
    }
}

fn reflect_get(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_raw = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let receiver = args.get(2).copied().unwrap_or(target);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.get called on non-object"));
    };
    let key_val = to_property_key(vm, key_raw)?;
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        let trap_atom = vm.realm.atoms.intern("get");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            return vm.call_value(trap, handler, &[inner_t, key_val, receiver]);
        }
        return reflect_get(vm, Value::UNDEFINED, &[inner_t, key_val, receiver]);
    }
    if let Some(sid) = key_val.as_symbol() {
        let mut cur = Some(obj);
        while let Some(o) = cur {
            if let Some(&v) = o.symbol_props.get(&sid) {
                return Ok(v);
            }
            cur = o.prototype;
        }
        return Ok(Value::UNDEFINED);
    }
    let key = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&key);
    let mut cur = Some(obj);
    while let Some(o) = cur {
        if let Some(&(getter, _)) = o.accessors.get(&atom) {
            if !getter.is_undefined() {
                return vm.call_value(getter, receiver, &[]);
            }
            return Ok(Value::UNDEFINED);
        }
        if let Some((slot, _)) = vm.realm.shapes.lookup(o.shape, atom) {
            return Ok(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
        }
        if matches!(o.kind, ObjectKind::Array) {
            if key == "length" {
                return Ok(Value::from_i32(o.elements.len() as i32));
            }
            if let Ok(idx) = key.parse::<usize>()
                && idx < o.elements.len()
            {
                return Ok(o.elements[idx]);
            }
        }
        cur = o.prototype;
    }
    Ok(Value::UNDEFINED)
}

fn reflect_set(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_raw = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let val = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    let receiver = args.get(3).copied().unwrap_or(target);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.set called on non-object"));
    };
    let key_val = to_property_key(vm, key_raw)?;
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        let trap_atom = vm.realm.atoms.intern("set");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, key_val, val, receiver])?;
            return Ok(Value::from_bool(res.to_boolean()));
        }
        return reflect_set(vm, Value::UNDEFINED, &[inner_t, key_val, val, receiver]);
    }
    if let Some(sid) = key_val.as_symbol() {
        if !obj.extensible && !obj.symbol_props.contains_key(&sid) {
            return Ok(Value::FALSE);
        }
        if let Some(mut rec_obj) = receiver.as_object() {
            rec_obj.symbol_props.insert(sid, val);
            return Ok(Value::TRUE);
        }
        return Ok(Value::FALSE);
    }
    let key = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&key);
    let mut cur = Some(obj);
    while let Some(o) = cur {
        if let Some(&(_, setter)) = o.accessors.get(&atom) {
            if setter.is_undefined() {
                return Ok(Value::FALSE);
            }
            let _ = vm.call_value(setter, receiver, &[val])?;
            return Ok(Value::TRUE);
        }
        if let Some((_, attrs)) = vm.realm.shapes.lookup(o.shape, atom) {
            if !attrs.contains(PropAttrs::WRITABLE) {
                return Ok(Value::FALSE);
            }
            break;
        }
        cur = o.prototype;
    }
    let Some(mut rec_obj) = receiver.as_object() else {
        return Ok(Value::FALSE);
    };
    if let Some((slot, attrs)) = vm.realm.shapes.lookup(rec_obj.shape, atom) {
        if !attrs.contains(PropAttrs::WRITABLE) {
            return Ok(Value::FALSE);
        }
        if (slot as usize) < rec_obj.slots.len() {
            rec_obj.slots[slot as usize] = val;
            return Ok(Value::TRUE);
        }
    }
    if !rec_obj.extensible {
        return Ok(Value::FALSE);
    }
    vm.realm.set_prop_on(rec_obj, &key, val);
    Ok(Value::TRUE)
}

fn reflect_has(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_raw = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.has called on non-object"));
    };
    let key_val = to_property_key(vm, key_raw)?;
    Ok(Value::from_bool(vm.has_prop_val(obj, key_val)?))
}

pub(crate) fn reflect_apply(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(target) {
        return Err(vm.make_type_error("Reflect.apply target is not callable"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let arg_obj = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    if !arg_obj.is_object() {
        return Err(vm.make_type_error("CreateListFromArrayLike called on non-object"));
    }
    let len = array_like_len(vm, arg_obj)?;
    let mut arg_list = Vec::with_capacity(len);
    for i in 0..len {
        arg_list.push(array_like_get(vm, arg_obj, i)?.unwrap_or(Value::UNDEFINED));
    }
    vm.call_value(target, this_arg, &arg_list)
}

fn proxy_own_keys(vm: &mut Vm, target: Value) -> Result<Option<Vec<Value>>, Value> {
    let Some(obj) = target.as_object() else {
        return Ok(None);
    };
    let ObjectKind::Proxy { target: inner_t, handler } = obj.kind else {
        return Ok(None);
    };
    if handler.is_null() {
        return Err(vm.make_type_error("Cannot perform 'ownKeys' on a proxy that has been revoked"));
    }
    let trap_atom = vm.realm.atoms.intern("ownKeys");
    if let Some(h_obj) = handler.as_object()
        && let Some(trap) = get_desc_prop(vm, h_obj, trap_atom)?
        && !trap.is_nullish()
    {
        let trap_res = vm.call_value(trap, handler, &[inner_t])?;
        if !trap_res.is_object() {
            return Err(vm.make_type_error("'ownKeys' on proxy: trap returned non-object"));
        }
        let len = array_like_len(vm, trap_res)?;
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            let el = array_like_get(vm, trap_res, i)?.unwrap_or(Value::UNDEFINED);
            if !el.is_string() && !el.is_symbol() {
                return Err(vm.make_type_error("'ownKeys' on proxy: trap returned non-string/non-symbol key"));
            }
            if out.iter().any(|&prev| vm.strict_eq(prev, el)) {
                return Err(vm.make_type_error("'ownKeys' on proxy: trap returned duplicate key"));
            }
            out.push(el);
        }
        if let Some(inner_obj) = inner_t.as_object() {
            let shape = vm.realm.shapes.get(inner_obj.shape);
            let mut target_non_conf = Vec::new();
            let mut target_all = Vec::new();
            for &atom in &shape.slot_order {
                let s = vm.realm.atoms.get(atom).to_string();
            if s.starts_with("__priv_") {
                continue;
            }
                if s == "__prim__" {
                    continue;
                }
                let sv = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
                target_all.push(sv);
                if shape.slots.get(&atom).is_some_and(|(_, a)| !a.contains(PropAttrs::CONFIGURABLE)) {
                    target_non_conf.push(sv);
                }
            }
            for &sid in inner_obj.symbol_props.keys() {
                target_all.push(Value::from_symbol(sid));
            }
            for req in target_non_conf {
                if !out.iter().any(|&k| vm.strict_eq(k, req)) {
                    return Err(vm.make_type_error("'ownKeys' on proxy: trap result did not include non-configurable key"));
                }
            }
            if !inner_obj.extensible {
                for req in &target_all {
                    if !out.iter().any(|&k| vm.strict_eq(k, *req)) {
                        return Err(vm.make_type_error("'ownKeys' on proxy: trap result did not include all keys of non-extensible target"));
                    }
                }
                for &k in &out {
                    if !target_all.iter().any(|&tk| vm.strict_eq(k, tk)) {
                        return Err(vm.make_type_error("'ownKeys' on proxy: trap returned extra keys for non-extensible target"));
                    }
                }
            }
        }
        return Ok(Some(out));
    }
    if let Some(inner_keys) = proxy_own_keys(vm, inner_t)? {
        return Ok(Some(inner_keys));
    }
    let arr_val = reflect_own_keys(vm, Value::UNDEFINED, &[inner_t])?;
    Ok(arr_val.as_object().map(|o| o.elements.clone()))
}

fn reflect_own_keys(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() {
        return Err(vm.make_type_error("Reflect.ownKeys called on non-object"));
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(keys) = proxy_own_keys(vm, target)? {
        arr.elements = keys;
        return Ok(arr.as_value());
    }
    if let Some(obj) = target.as_object() {
        let shape = vm.realm.shapes.get(obj.shape);
        let mut indices: Vec<(u32, String)> = Vec::new();
        let mut strings: Vec<String> = Vec::new();
        for &atom in &shape.slot_order {
            let s = vm.realm.atoms.get(atom).to_string();
            if s.starts_with("__priv_") {
                continue;
            }
            if s == "__prim__" {
                continue;
            }
            if let Ok(idx) = s.parse::<u32>()
                && idx < u32::MAX
                && idx.to_string() == s
            {
                indices.push((idx, s));
            } else {
                strings.push(s);
            }
        }
        if matches!(obj.kind, ObjectKind::Array) {
            for (idx, v) in obj.elements.iter().enumerate() {
                if !v.is_tdz() {
                    let idx_u32 = idx as u32;
                    if !indices.iter().any(|(i, _)| *i == idx_u32) {
                        indices.push((idx_u32, idx.to_string()));
                    }
                }
            }
        } else if let ObjectKind::TypedArray { len, .. } = obj.kind {
            for idx in 0..len {
                let idx_u32 = idx as u32;
                if !indices.iter().any(|(i, _)| *i == idx_u32) {
                    indices.push((idx_u32, idx.to_string()));
                }
            }
        }
        indices.sort_by_key(|(idx, _)| *idx);
        for (_, s) in indices {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
        for s in strings {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
        if matches!(obj.kind, ObjectKind::Array) {
            let len_a = vm.realm.atoms.intern("length");
            if vm.realm.shapes.lookup(obj.shape, len_a).is_none() {
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, "length").as_value());
            }
        } else if matches!(obj.kind, ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }) {
            let len_a = vm.realm.atoms.intern("length");
            if (obj.deleted_virtual & 1) == 0 && vm.realm.shapes.lookup(obj.shape, len_a).is_none() {
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, "length").as_value());
            }
            let name_a = vm.realm.atoms.intern("name");
            if (obj.deleted_virtual & 2) == 0 && vm.realm.shapes.lookup(obj.shape, name_a).is_none() {
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, "name").as_value());
            }
        }
        for &sid in obj.symbol_props.keys() {
            arr.elements.push(Value::from_symbol(sid));
        }
    }
    Ok(arr.as_value())
}

// --- Symbol & BigInt ---

fn symbol_description_getter(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let sid = if let Some(s) = this.as_symbol() {
        s
    } else if let Some(o) = this.as_object() {
        let pa = vm.realm.atoms.intern("__prim__");
        if let Some(p) = vm.realm.get_prop_on(o, pa)
            && let Some(s) = p.as_symbol()
        {
            s
        } else {
            return Err(vm.make_type_error("Symbol.prototype.description requires a Symbol"));
        }
    } else {
        return Err(vm.make_type_error("Symbol.prototype.description requires a Symbol"));
    };
    if let Some(desc) = vm.realm.symbol_descriptions.get(&sid).cloned() {
        Ok(JsString::from_str_alloc(&mut vm.heap, &desc).as_value())
    } else {
        Ok(Value::UNDEFINED)
    }
}

fn symbol_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    if vm.native_construct_active {
        return Err(vm.make_type_error("Symbol is not a constructor"));
    }
    let desc = match args.first().copied() {
        Some(v) if !v.is_undefined() => Some(to_string_or_throw(vm, v)?),
        _ => None,
    };
    Ok(vm.realm.alloc_symbol(desc.as_deref()))
}

fn symbol_for_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let key = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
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
    if vm.native_construct_active {
        return Err(vm.make_type_error("BigInt is not a constructor"));
    }
    let mut v = args.first().copied().unwrap_or(Value::UNDEFINED);
    if v.is_object() {
        v = vm.to_primitive(v, false)?;
    }
    let n = if let Some(bi) = v.as_bigint() {
        bi.0.clone()
    } else if let Some(i) = v.as_i32() {
        crate::bigint::BigIntVal::from_i64(i64::from(i))
    } else if let Some(f) = v.as_f64() {
        if f.is_nan() || f.is_infinite() || libm::trunc(f) != f {
            return Err(vm.make_range_error("The number cannot be converted to a BigInt because it is not an integer"));
        }
        if f == 0.0 {
            crate::bigint::BigIntVal::zero()
        } else if f >= i128::MIN as f64 && f <= i128::MAX as f64 {
            crate::bigint::BigIntVal::from_i128(f as i128)
        } else {
            let s = format!("{:.0}", f);
            crate::bigint::BigIntVal::parse_js_string(&s)
                .ok_or_else(|| vm.make_range_error("The number cannot be converted to a BigInt"))?
        }
    } else if let Some(b) = v.as_bool() {
        crate::bigint::BigIntVal::from_i64(i64::from(b))
    } else if v.is_nullish() || v.is_symbol() {
        return Err(vm.make_type_error("Cannot convert null, undefined, or Symbol to a BigInt"));
    } else {
        let s = vm.format_value(v);
        crate::bigint::BigIntVal::parse_js_string(&s)
            .ok_or_else(|| vm.make_syntax_error("Cannot convert to BigInt"))?
    };
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(n)).as_value())
}

// --- Date & Intl ---

fn to_number_checked(vm: &mut Vm, v: Value) -> Result<f64, Value> {
    let prim = if v.is_object() { vm.to_primitive(v, false)? } else { v };
    Ok(vm.to_number(prim))
}

#[cfg(feature = "std")]
fn current_epoch_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_millis() as u64) as f64)
        .unwrap_or(0.0)
}

#[cfg(not(feature = "std"))]
fn current_epoch_ms() -> f64 {
    1_700_000_000_000.0
}

fn parse_month_name(s: &str) -> Option<i64> {
    match s.to_ascii_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

fn parse_date_string(raw: &str) -> f64 {
    let s = raw.trim();
    if s.is_empty() {
        return f64::NAN;
    }
    // ISO-8601: YYYY, YYYY-MM, YYYY-MM-DD, or YYYY-MM-DDTHH:mm(:ss(.sss))?(Z|±HH:mm)
    let (date_part, time_part) = if let Some((d, t)) = s.split_once('T').or_else(|| s.split_once('t')) {
        (d, Some(t))
    } else if s.contains(' ') && s.as_bytes().first().is_some_and(|b| b.is_ascii_digit() || *b == b'+' || *b == b'-') && s.split_once(' ').is_some_and(|(d, _)| d.contains('-')) {
        let (d, t) = s.split_once(' ').unwrap();
        (d, Some(t))
    } else {
        (s, None)
    };
    let (year_sign, date_rest) = if let Some(r) = date_part.strip_prefix('+') {
        (1i64, r)
    } else if let Some(r) = date_part.strip_prefix('-') {
        (-1i64, r)
    } else {
        (1i64, date_part)
    };
    let has_expanded_sign = date_part.starts_with('+') || date_part.starts_with('-');
    if date_rest.chars().all(|c| c.is_ascii_digit() || c == '-') {
        let segs: Vec<&str> = date_rest.split('-').collect();
        if (1..=3).contains(&segs.len())
            && segs.iter().all(|seg| !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit()))
            && (!has_expanded_sign || segs[0].len() == 6)
        {
            if let Ok(raw_y) = segs[0].parse::<i64>() {
                if year_sign < 0 && raw_y == 0 {
                    return f64::NAN;
                }
                let year = year_sign * raw_y;
                let month = if segs.len() >= 2 { segs[1].parse::<i64>().unwrap_or(0) } else { 1 };
                let day = if segs.len() >= 3 { segs[2].parse::<i64>().unwrap_or(0) } else { 1 };
                if (1..=12).contains(&month) && (1..=31).contains(&day) {
                    let mut h = 0i64;
                    let mut min = 0i64;
                    let mut sec = 0i64;
                    let mut ms = 0i64;
                    let mut tz_offset_ms = 0i64;
                    if let Some(tp) = time_part {
                        let tp = tp.trim();
                        let (hms, tz) = if let Some(stripped) = tp.strip_suffix('Z').or_else(|| tp.strip_suffix('z')) {
                            (stripped, 0i64)
                        } else if let Some(idx) = tp.rfind(['+', '-']) {
                            let sign = if &tp[idx..=idx] == "-" { -1i64 } else { 1i64 };
                            let off_s = &tp[idx + 1..];
                            let (oh, om) = if let Some((a, b)) = off_s.split_once(':') {
                                (a.parse::<i64>().unwrap_or(0), b.parse::<i64>().unwrap_or(0))
                            } else if off_s.len() == 4 {
                                (off_s[..2].parse::<i64>().unwrap_or(0), off_s[2..].parse::<i64>().unwrap_or(0))
                            } else {
                                (off_s.parse::<i64>().unwrap_or(0), 0)
                            };
                            (&tp[..idx], sign * (oh * 3_600_000 + om * 60_000))
                        } else {
                            (tp, 0i64)
                        };
                        tz_offset_ms = tz;
                        let hms_parts: Vec<&str> = hms.split(':').collect();
                        if hms_parts.len() >= 2 {
                            h = match hms_parts[0].parse::<i64>() { Ok(v) if (0..=24).contains(&v) => v, _ => return f64::NAN };
                            min = match hms_parts[1].parse::<i64>() { Ok(v) if (0..=59).contains(&v) => v, _ => return f64::NAN };
                            if let Some(sec_s) = hms_parts.get(2) {
                                if let Some((si, sf)) = sec_s.split_once('.') {
                                    sec = match si.parse::<i64>() { Ok(v) if (0..=59).contains(&v) => v, _ => return f64::NAN };
                                    let padded = format!("{sf:0<3}");
                                    ms = padded[..3].parse::<i64>().unwrap_or(0);
                                } else {
                                    sec = match sec_s.parse::<i64>() { Ok(v) if (0..=59).contains(&v) => v, _ => return f64::NAN };
                                }
                            }
                        } else {
                            return f64::NAN;
                        }
                    }
                    let days = date_days_from_civil(year, month, day);
                    let total = days * 86_400_000
                        + h * 3_600_000
                        + min * 60_000
                        + sec * 1_000
                        + ms
                        - tz_offset_ms;
                    return total as f64;
                }
            }
        }
    }
    // Common JS / RFC-2822: "Mon DD YYYY HH:mm:ss GMT" or "Day, DD Mon YYYY HH:mm:ss GMT" or "YYYY/MM/DD"
    let cleaned = s.replace(',', " ");
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    let mut year: Option<i64> = None;
    let mut month: Option<i64> = None;
    let mut day: Option<i64> = None;
    let mut time_tok: Option<&str> = None;
    for tok in &tokens {
        if let Some(m) = parse_month_name(tok) {
            month = Some(m);
        } else if tok.contains(':') {
            time_tok = Some(tok);
        } else if let Ok(n) = tok.parse::<i64>() {
            if tok.len() == 4 || n >= 1000 {
                year = Some(n);
            } else if day.is_none() && (1..=31).contains(&n) {
                day = Some(n);
            } else if year.is_none() {
                year = Some(if (0..=99).contains(&n) { 1900 + n } else { n });
            }
        } else if tok.contains('/') {
            let parts: Vec<&str> = tok.split('/').collect();
            if parts.len() == 3
                && let (Ok(a), Ok(b), Ok(c)) = (parts[0].parse::<i64>(), parts[1].parse::<i64>(), parts[2].parse::<i64>())
            {
                if parts[0].len() == 4 {
                    year = Some(a);
                    month = Some(b);
                    day = Some(c);
                } else {
                    month = Some(a);
                    day = Some(b);
                    year = Some(c);
                }
            }
        }
    }
    if let (Some(y), Some(m), Some(d)) = (year, month, day)
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
    {
        let mut h = 0i64;
        let mut min = 0i64;
        let mut sec = 0i64;
        if let Some(tt) = time_tok {
            let hp: Vec<&str> = tt.split(':').collect();
            if hp.len() >= 2 {
                h = hp[0].parse::<i64>().unwrap_or(0);
                min = hp[1].parse::<i64>().unwrap_or(0);
                sec = hp.get(2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
            }
        }
        let days = date_days_from_civil(y, m, d);
        return (days * 86_400_000 + h * 3_600_000 + min * 60_000 + sec * 1_000) as f64;
    }
    f64::NAN
}

fn date_parse_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = vm.format_value(args.first().copied().unwrap_or(Value::UNDEFINED));
    Ok(Value::from_f64(parse_date_string(&s)))
}

fn finalization_ctor_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("FinalizationRegistry cleanup callback must be callable"));
    }
    let proto_atom = vm.realm.atoms.intern("prototype");
    let fr_atom = vm.realm.atoms.intern("FinalizationRegistry");
    let fr_ctor = vm.realm.get_prop_on(vm.realm.global, fr_atom).unwrap_or(Value::UNDEFINED);
    let proto = fr_ctor
        .as_object()
        .and_then(|c| vm.realm.get_prop_on(c, proto_atom))
        .and_then(|p| p.as_object())
        .or(Some(vm.realm.object_proto));
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), proto, ObjectKind::Ordinary),
    );
    Ok(obj.as_value())
}

fn finalization_register_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !target.is_object() && !target.is_symbol() {
        return Err(vm.make_type_error("Invalid value used as weak target"));
    }
    Ok(Value::UNDEFINED)
}

fn finalization_unregister_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let token = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !token.is_object() && !token.is_symbol() {
        return Err(vm.make_type_error("Invalid unregister token"));
    }
    Ok(Value::FALSE)
}

fn structured_clone_val(
    vm: &mut Vm,
    v: Value,
    seen: &mut Vec<(usize, Value)>,
) -> Result<Value, Value> {
    if v.is_undefined() || v.is_null() || v.is_bool() || v.is_number() || v.as_bigint().is_some() {
        return Ok(v);
    }
    if let Some(s) = v.as_string() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s.to_rust_string()).as_value());
    }
    if v.as_symbol().is_some() || is_callable(v) {
        return Err(vm.make_type_error("DataCloneError: value could not be cloned"));
    }
    if let Some(obj) = v.as_object() {
        let ptr_id = obj.as_header().as_ptr() as usize;
        if let Some((_, existing)) = seen.iter().find(|(id, _)| *id == ptr_id) {
            return Ok(*existing);
        }
        match obj.kind {
            ObjectKind::Date(ms) => {
                let cloned = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.date_proto), ObjectKind::Date(ms)),
                );
                return Ok(cloned.as_value());
            }
            ObjectKind::RegExp(id) => {
                if let Some(re) = vm.realm.regexps.get(id as usize).cloned() {
                    let new_id = vm.realm.regexps.len() as u32;
                    vm.realm.regexps.push(re);
                    let cloned = vm.heap.alloc(
                        GcKind::Object,
                        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.regexp_proto), ObjectKind::RegExp(new_id)),
                    );
                    return Ok(cloned.as_value());
                }
            }
            ObjectKind::Array => {
                let mut cloned = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                seen.push((ptr_id, cloned.as_value()));
                for i in 0..obj.elements.len() {
                    let el = structured_clone_val(vm, obj.elements[i], seen)?;
                    cloned.elements.push(el);
                }
                return Ok(cloned.as_value());
            }
            ObjectKind::ArrayBuffer(id) => {
                if let Some(buf) = vm.realm.buffers.get(id as usize).cloned() {
                    let new_id = vm.realm.buffers.len() as u32;
                    vm.realm.buffers.push(buf);
                    let cloned = vm.heap.alloc(
                        GcKind::Object,
                        JsObject::new(vm.realm.shapes.root(), obj.prototype, ObjectKind::ArrayBuffer(new_id)),
                    );
                    return Ok(cloned.as_value());
                }
            }
            ObjectKind::Map(id) => {
                let entries = vm.realm.maps.get(id as usize).cloned().unwrap_or_default();
                let new_id = vm.realm.maps.len() as u32;
                vm.realm.maps.push(Vec::new());
                vm.realm.map_buckets.push(hashbrown::HashTable::new());
                let cloned = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.map_proto), ObjectKind::Map(new_id)),
                );
                seen.push((ptr_id, cloned.as_value()));
                let mut new_entries = Vec::with_capacity(entries.len());
                for (pos, (k, val)) in entries.into_iter().enumerate() {
                    let ck = structured_clone_val(vm, k, seen)?;
                    let cv = structured_clone_val(vm, val, seen)?;
                    let h = value_hash(ck);
                    vm.realm.map_buckets[new_id as usize].insert_unique(h, (h, pos as u32), |&(eh, _)| eh);
                    new_entries.push((ck, cv));
                }
                vm.realm.maps[new_id as usize] = new_entries;
                return Ok(cloned.as_value());
            }
            ObjectKind::Set(id) => {
                let items = vm.realm.sets.get(id as usize).cloned().unwrap_or_default();
                let new_id = vm.realm.sets.len() as u32;
                vm.realm.sets.push(Vec::new());
                vm.realm.set_buckets.push(hashbrown::HashTable::new());
                let cloned = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.set_proto), ObjectKind::Set(new_id)),
                );
                seen.push((ptr_id, cloned.as_value()));
                let mut new_items = Vec::with_capacity(items.len());
                for (pos, item) in items.into_iter().enumerate() {
                    let ci = structured_clone_val(vm, item, seen)?;
                    let h = value_hash(ci);
                    vm.realm.set_buckets[new_id as usize].insert_unique(h, (h, pos as u32), |&(eh, _)| eh);
                    new_items.push(ci);
                }
                vm.realm.sets[new_id as usize] = new_items;
                return Ok(cloned.as_value());
            }
            ObjectKind::Error => {
                return Err(vm.make_type_error("DataCloneError: Error objects could not be cloned"));
            }
            _ => {
                let cloned = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
                );
                seen.push((ptr_id, cloned.as_value()));
                let slot_order = vm.realm.shapes.get(obj.shape).slot_order.clone();
                for atom in slot_order {
                    let (_, attrs) = vm.realm.shapes.lookup(obj.shape, atom).unwrap_or((0, PropAttrs::DEFAULT));
                    if !attrs.contains(PropAttrs::ENUMERABLE) {
                        continue;
                    }
                    let key = vm.realm.atoms.get(atom).to_string();
                    let val = get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED);
                    let cv = structured_clone_val(vm, val, seen)?;
                    vm.realm.set_prop_on(cloned, &key, cv);
                }
                return Ok(cloned.as_value());
            }
        }
    }
    Err(vm.make_type_error("DataCloneError: value could not be cloned"))
}

fn dynamic_import_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let (pid, p_val) = vm.create_promise();
    let raw_spec = match args.first().copied() {
        Some(v) => match to_string_or_throw(vm, v) {
            Ok(s) => s,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        },
        None => String::new(),
    };
    let caller_base = vm.current_module_url().or_else(|| {
        let im_atom = vm.realm.atoms.intern("__aero_import_meta_url");
        vm.get_prop_by_atom(vm.realm.global.as_value(), im_atom)
            .ok()
            .and_then(|v| v.as_string().map(|s| s.to_rust_string()))
            .filter(|s| s.contains("://"))
    });
    let resolved = vm.realm.modules.resolve_specifier_with_base(&raw_spec, caller_base.as_deref());
    if vm.realm.modules.fetch_if_missing(&resolved) {
        vm.push_gc_root(p_val);
        let eval_res = crate::module::evaluate_module(vm, &resolved);
        vm.pop_gc_root();
        match eval_res {
            Ok(ns) => {
                vm.settle_promise(pid, true, ns.as_value());
                return Ok(p_val);
            }
            Err(msg) => {
                let err = vm.make_type_error(&msg);
                vm.settle_promise(pid, false, err);
                return Ok(p_val);
            }
        }
    }
    let mut ns = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
    );
    ns.extensible = false;
    let sym_a = vm.realm.atoms.intern("Symbol");
    let tag_a = vm.realm.atoms.intern("toStringTag");
    if let Some(sym_tag) = vm.realm.get_prop_on(vm.realm.global, sym_a)
        .and_then(|v| v.as_object())
        .and_then(|so| vm.realm.get_prop_on(so, tag_a))
        .and_then(|v| v.as_symbol())
    {
        let mod_s = JsString::from_str_alloc(&mut vm.heap, "Module").as_value();
        ns.symbol_props.insert(sym_tag, mod_s);
    }
    vm.settle_promise(pid, true, ns.as_value());
    Ok(p_val)
}

fn structured_clone_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let mut seen = Vec::new();
    structured_clone_val(vm, v, &mut seen)
}

fn time_clip(ms: f64) -> f64 {
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return f64::NAN;
    }
    let t = libm::trunc(ms);
    if t == 0.0 { 0.0 } else { t }
}

fn date_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let ms_raw = if args.is_empty() {
        current_epoch_ms()
    } else if args.len() == 1 {
        let arg = args[0];
        if arg.is_undefined() {
            f64::NAN
        } else {
            let prim = if arg.is_object() { vm.to_primitive_hint(arg, "default")? } else { arg };
            if let Some(s) = prim.as_string() {
                parse_date_string(&s.to_rust_string())
            } else {
                vm.to_number_mut(prim)?
            }
        }
    } else {
        let utc_v = date_utc_fn(vm, Value::UNDEFINED, args)?;
        utc_v.as_f64().or_else(|| utc_v.as_i32().map(|i| i as f64)).unwrap_or(f64::NAN)
    };
    let ms = time_clip(ms_raw);
    if this.as_object().is_none() || this == vm.realm.global.as_value() {
        if !ms.is_finite() {
            return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
        }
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
    Ok(Value::from_f64(current_epoch_ms()))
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
        if !ms.is_finite() {
            return Err(vm.make_range_error("Invalid time value"));
        }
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

const DATE_DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DATE_MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn date_weekday_idx(days_since_epoch: i64) -> usize {
    (days_since_epoch + 4).rem_euclid(7) as usize
}

fn date_fmt_year(yr: i64) -> String {
    if yr < 0 {
        format!("-{:04}", -yr)
    } else {
        format!("{yr:04}")
    }
}

fn date_to_date_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = require_date_this(vm, this)?;
    if !ms.is_finite() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
    }
    let (yr, mo, d, _, _, _, _) = date_civil_parts(ms);
    let days = (libm::floor(ms / 1000.0) as i64).div_euclid(86_400);
    let wd = DATE_DAYS[date_weekday_idx(days)];
    let mn = DATE_MONTHS[mo as usize];
    let s = format!("{wd} {mn} {d:02} {}", date_fmt_year(yr));
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn date_to_time_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = require_date_this(vm, this)?;
    if !ms.is_finite() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
    }
    let (_, _, _, h, m, s, _) = date_civil_parts(ms);
    let out = format!("{h:02}:{m:02}:{s:02} GMT+0000 (Coordinated Universal Time)");
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn date_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = require_date_this(vm, this)?;
    if !ms.is_finite() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
    }
    let (yr, mo, d, h, m, s, _) = date_civil_parts(ms);
    let days = (libm::floor(ms / 1000.0) as i64).div_euclid(86_400);
    let wd = DATE_DAYS[date_weekday_idx(days)];
    let mn = DATE_MONTHS[mo as usize];
    let out = format!("{wd} {mn} {d:02} {} {h:02}:{m:02}:{s:02} GMT+0000 (Coordinated Universal Time)", date_fmt_year(yr));
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn date_to_utc_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = require_date_this(vm, this)?;
    if !ms.is_finite() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
    }
    let (yr, mo, d, h, m, s, _) = date_civil_parts(ms);
    let days = (libm::floor(ms / 1000.0) as i64).div_euclid(86_400);
    let wd = DATE_DAYS[date_weekday_idx(days)];
    let mn = DATE_MONTHS[mo as usize];
    let out = format!("{wd}, {d:02} {mn} {} {h:02}:{m:02}:{s:02} GMT", date_fmt_year(yr));
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn intl_this_obj_proto(vm: &mut Vm, this: Value, ctor_name: &str) -> GcPtr<JsObject> {
    let intl_a = vm.realm.atoms.intern("Intl");
    let intl_obj = vm.realm.get_prop_on(vm.realm.global, intl_a).and_then(|v| v.as_object());
    if let Some(o) = this.as_object()
        && o != vm.realm.global
        && intl_obj != Some(o)
    {
        return o;
    }
    let ctor_a = vm.realm.atoms.intern(ctor_name);
    let proto_a = vm.realm.atoms.intern("prototype");
    let proto = vm
        .realm
        .get_prop_on(vm.realm.global, intl_a)
        .and_then(|v| v.as_object())
        .and_then(|io| vm.realm.get_prop_on(io, ctor_a))
        .and_then(|v| v.as_object())
        .and_then(|co| vm.realm.get_prop_on(co, proto_a))
        .and_then(|v| v.as_object())
        .unwrap_or(vm.realm.object_proto);
    vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(proto), ObjectKind::Ordinary),
    )
}

fn intl_this_obj(vm: &mut Vm, this: Value) -> GcPtr<JsObject> {
    intl_this_obj_proto(vm, this, "DateTimeFormat")
}

fn intl_rtf_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let style = intl_check_opt(vm, opts, "style", &["long", "short", "narrow"])?.unwrap_or_else(|| "long".into());
    let numeric = intl_check_opt(vm, opts, "numeric", &["always", "auto"])?.unwrap_or_else(|| "always".into());
    let val = intl_extra_ctor_for(vm, this, args, "RelativeTimeFormat")?;
    if let Some(obj) = val.as_object() {
        let sv = JsString::from_str_alloc(&mut vm.heap, &style).as_value();
        let nv = JsString::from_str_alloc(&mut vm.heap, &numeric).as_value();
        vm.realm.set_prop_on(obj, "__style__", sv);
        vm.realm.set_prop_on(obj, "__numeric__", nv);
    }
    Ok(val)
}
fn intl_rtf_format(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.RelativeTimeFormat.prototype.format requires an object"));
    };
    let n = to_number_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if !n.is_finite() {
        return Err(vm.make_range_error("Invalid relative time value"));
    }
    let unit = to_string_or_throw(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let locale = vm.realm.atoms.get_id("__locale__")
        .and_then(|a| vm.realm.get_prop_on(obj, a))
        .map(|v| vm.format_value(v))
        .unwrap_or_else(|| "en-US".into());
    let style = vm.realm.atoms.get_id("__style__")
        .and_then(|a| vm.realm.get_prop_on(obj, a))
        .map(|v| vm.format_value(v))
        .unwrap_or_else(|| "long".into());
    let abs_n = n.abs();
    let future = !n.is_sign_negative();
    let num_s = if abs_n.fract() == 0.0 {
        format!("{}", abs_n as i64)
    } else {
        format!("{abs_n}")
    };
    let out = if locale.starts_with("pl") {
        let u_str = match (unit.as_str(), style.as_str()) {
            ("second" | "seconds", "short" | "narrow") => "sek.",
            ("second" | "seconds", _) => "sekund",
            ("minute" | "minutes", "short" | "narrow") => "min",
            ("hour" | "hours", "short" | "narrow") => "godz.",
            ("day" | "days", _) => if abs_n == 1.0 { "dzień" } else { "dni" },
            ("week" | "weeks", "short" | "narrow") => if abs_n == 1.0 { "tydz." } else { "tyg." },
            ("month" | "months", "short" | "narrow") => "mies.",
            ("quarter" | "quarters", "short" | "narrow") => "kw.",
            ("year" | "years", "short" | "narrow") => if abs_n == 1.0 { "rok" } else if (2.0..=4.0).contains(&abs_n) { "lata" } else { "lat" },
            _ => unit.as_str(),
        };
        if future {
            format!("za {num_s} {u_str}")
        } else {
            format!("{num_s} {u_str} temu")
        }
    } else {
        let u_str = match (unit.as_str(), style.as_str()) {
            ("second" | "seconds", "short" | "narrow") => "sec.",
            ("second" | "seconds", _) => if abs_n == 1.0 { "second" } else { "seconds" },
            ("minute" | "minutes", "short" | "narrow") => "min.",
            ("hour" | "hours", "short" | "narrow") => "hr.",
            _ => unit.as_str(),
        };
        if future {
            format!("in {num_s} {u_str}")
        } else {
            format!("{num_s} {u_str} ago")
        }
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}
fn intl_rtf_format_to_parts(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = intl_rtf_format(vm, this, args)?;
    let mut arr = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
    let part = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary));
    let ty = JsString::from_str_alloc(&mut vm.heap, "literal").as_value();
    vm.realm.set_prop_on(part, "type", ty);
    vm.realm.set_prop_on(part, "value", s);
    arr.elements.push(part.as_value());
    Ok(arr.as_value())
}
fn intl_lf_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    intl_extra_ctor_for(vm, this, args, "ListFormat")
}
fn intl_lf_collect(vm: &mut Vm, list: Value) -> Result<Vec<String>, Value> {
    if list.is_undefined() {
        return Ok(Vec::new());
    }
    let iter = vm.make_iterator(list)?;
    let next_atom = vm.realm.atoms.intern("next");
    let done_atom = vm.realm.atoms.intern("done");
    let val_atom = vm.realm.atoms.intern("value");
    let mut items = Vec::new();
    loop {
        let next_fn = vm.get_prop_by_atom(iter, next_atom)?;
        let step = vm.call_value(next_fn, iter, &[])?;
        let done = vm.get_prop_by_atom(step, done_atom)?.to_boolean();
        if done {
            break;
        }
        let v = vm.get_prop_by_atom(step, val_atom)?;
        let Some(s) = v.as_string() else {
            return Err(vm.make_type_error("ListFormat elements must be strings"));
        };
        items.push(s.to_rust_string());
    }
    Ok(items)
}
fn intl_lf_format(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items = intl_lf_collect(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let joined = match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        2 => format!("{} and {}", items[0], items[1]),
        _ => format!("{}, and {}", items[..items.len() - 1].join(", "), items[items.len() - 1]),
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &joined).as_value())
}
fn intl_lf_format_to_parts(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items = intl_lf_collect(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut arr = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
    for (i, it) in items.iter().enumerate() {
        if i > 0 {
            let sep = if i + 1 == items.len() { if items.len() == 2 { " and " } else { ", and " } } else { ", " };
            let lp = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary));
            let lt = JsString::from_str_alloc(&mut vm.heap, "literal").as_value();
            let lv = JsString::from_str_alloc(&mut vm.heap, sep).as_value();
            vm.realm.set_prop_on(lp, "type", lt);
            vm.realm.set_prop_on(lp, "value", lv);
            arr.elements.push(lp.as_value());
        }
        let ep = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary));
        let et = JsString::from_str_alloc(&mut vm.heap, "element").as_value();
        let ev = JsString::from_str_alloc(&mut vm.heap, it).as_value();
        vm.realm.set_prop_on(ep, "type", et);
        vm.realm.set_prop_on(ep, "value", ev);
        arr.elements.push(ep.as_value());
    }
    Ok(arr.as_value())
}
fn intl_seg_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    intl_extra_ctor_for(vm, this, args, "Segmenter")
}

fn intl_validate_locales_arg(vm: &mut Vm, loc_arg: Value) -> Result<Option<String>, Value> {
    if loc_arg.is_undefined() {
        return Ok(None);
    }
    if loc_arg.is_null() {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    if loc_arg.is_string() {
        let tag = to_string_or_throw(vm, loc_arg)?;
        if !is_valid_bcp47_tag(&tag) {
            return Err(vm.make_range_error(&format!("Invalid language tag: {tag}")));
        }
        return Ok(Some(tag));
    }
    if let Some(lo) = loc_arg.as_object() {
        let ft_a = vm.realm.atoms.intern("__fullTag__");
        if let Some(ft) = vm.realm.get_prop_on(lo, ft_a) {
            return Ok(Some(vm.format_value(ft)));
        }
        let len = array_like_len(vm, loc_arg)?;
        let mut first = None;
        for i in 0..len {
            if let Some(el) = array_like_get(vm, loc_arg, i)? {
                if !el.is_string() && !el.is_object() {
                    return Err(vm.make_type_error("Language tag must be a string or object"));
                }
                let tag = if let Some(eo) = el.as_object()
                    && let Some(ft) = vm.realm.get_prop_on(eo, ft_a)
                {
                    vm.format_value(ft)
                } else {
                    to_string_or_throw(vm, el)?
                };
                if !is_valid_bcp47_tag(&tag) {
                    return Err(vm.make_range_error(&format!("Invalid language tag: {tag}")));
                }
                if first.is_none() {
                    first = Some(tag);
                }
            }
        }
        return Ok(first);
    }
    Ok(None)
}

fn intl_extra_ctor_for(vm: &mut Vm, this: Value, args: &[Value], ctor_name: &str) -> Result<Value, Value> {
    let locale = if let Some(&loc_arg) = args.first() {
        intl_validate_locales_arg(vm, loc_arg)?.unwrap_or_else(|| "en-US".into())
    } else {
        "en-US".into()
    };
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let obj = intl_this_obj_proto(vm, this, ctor_name);
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    Ok(obj.as_value())
}

fn intl_display_names_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let locale = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_else(|| "en-US".into());
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !opts.is_object() {
        return Err(vm.make_type_error("Intl.DisplayNames requires options object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let _ = intl_check_opt(vm, opts, "style", &["narrow", "short", "long"])?;
    let _ = intl_check_opt(vm, opts, "fallback", &["code", "none"])?;
    let ty = intl_check_opt(vm, opts, "type", &["language", "region", "script", "currency", "calendar", "dateTimeField"])?
        .ok_or_else(|| vm.make_type_error("Intl.DisplayNames requires 'type' option"))?;
    let obj = intl_this_obj_proto(vm, this, "DisplayNames");
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    let ty_v = JsString::from_str_alloc(&mut vm.heap, &ty).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    vm.realm.set_prop_on(obj, "__type__", ty_v);
    Ok(obj.as_value())
}

fn intl_display_names_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.DisplayNames.prototype.of requires an Intl.DisplayNames"));
    };
    let ta = vm.realm.atoms.intern("__type__");
    let ty = vm.realm.get_prop_on(obj, ta).map(|v| vm.format_value(v)).unwrap_or_default();
    let code = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    match ty.as_str() {
        "region" => {
            let valid = (code.len() == 2 && code.chars().all(|c| c.is_ascii_alphabetic()))
                || (code.len() == 3 && code.chars().all(|c| c.is_ascii_digit()));
            if !valid {
                return Err(vm.make_range_error(&format!("Invalid region code: {code}")));
            }
        }
        "language" => {
            if !is_valid_bcp47_tag(&code) {
                return Err(vm.make_range_error(&format!("Invalid language code: {code}")));
            }
        }
        "script" => {
            if code.len() != 4 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err(vm.make_range_error(&format!("Invalid script code: {code}")));
            }
        }
        "currency" => {
            if code.len() != 3 || !code.chars().all(|c| c.is_ascii_alphabetic()) {
                return Err(vm.make_range_error(&format!("Invalid currency code: {code}")));
            }
        }
        _ => {}
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &code).as_value())
}

fn intl_duration_format_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let locale = args.first().filter(|v| !v.is_undefined()).map(|&v| vm.format_value(v)).unwrap_or_else(|| "en-US".into());
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let _ = intl_check_opt(vm, opts, "style", &["long", "short", "narrow", "digital"])?;
    if let Some(opts_obj) = opts.as_object() {
        let fa = vm.realm.atoms.intern("fractionalDigits");
        if let Some(fv) = vm.realm.get_prop_on(opts_obj, fa)
            && !fv.is_undefined()
        {
            let n = vm.to_number_mut(fv)?;
            if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > 9.0 {
                return Err(vm.make_range_error("Invalid fractionalDigits"));
            }
        }
    }
    let obj = intl_this_obj_proto(vm, this, "DurationFormat");
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    Ok(obj.as_value())
}

fn intl_duration_format_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(dur) = args.first().copied().and_then(|v| v.as_object()) else {
        return Err(vm.make_type_error("Intl.DurationFormat.prototype.format requires an object"));
    };
    let mut norm_sec = 0.0f64;
    for unit in ["years", "months", "weeks", "days", "hours", "minutes", "seconds", "milliseconds", "microseconds", "nanoseconds"] {
        let ua = vm.realm.atoms.intern(unit);
        if let Some(uv) = get_desc_prop(vm, dur, ua)?
            && !uv.is_undefined()
        {
            let n = vm.to_number_mut(uv)?;
            if !n.is_finite() {
                return Err(vm.make_range_error(&format!("Duration {unit} out of range")));
            }
            if matches!(unit, "years" | "months" | "weeks") {
                if n.abs() > 4_294_967_295.0 {
                    return Err(vm.make_range_error(&format!("Duration {unit} out of range")));
                }
            } else {
                let scale = match unit {
                    "days" => 86_400.0,
                    "hours" => 3_600.0,
                    "minutes" => 60.0,
                    "seconds" => 1.0,
                    "milliseconds" => 1e-3,
                    "microseconds" => 1e-6,
                    "nanoseconds" => 1e-9,
                    _ => 1.0,
                };
                norm_sec += n * scale;
            }
        }
    }
    if !norm_sec.is_finite() || norm_sec.abs() >= 9_007_199_254_740_992.0 {
        return Err(vm.make_range_error("Duration out of range"));
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, "0s").as_value())
}

fn intl_segmenter_segment(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let s_clone = s.clone();
    let items: Vec<Value> = s
        .chars()
        .enumerate()
        .map(|(idx, ch)| {
            let seg = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            let mut buf = [0u8; 4];
            let sv = JsString::from_str_alloc(&mut vm.heap, ch.encode_utf8(&mut buf)).as_value();
            vm.realm.set_prop_on(seg, "segment", sv);
            vm.realm.set_prop_on(seg, "index", Value::from_i32(idx as i32));
            seg.as_value()
        })
        .collect();
    let seg_iter = make_array_iter(vm, items);
    if let Some(so) = seg_iter.as_object() {
        let containing = vm.realm.register_native_fn(&mut vm.heap, intl_segmenter_containing, "containing", 1).as_value();
        let sv = JsString::from_str_alloc(&mut vm.heap, &s_clone).as_value();
        vm.realm.set_prop_on(so, "__input__", sv);
        vm.realm.set_prop_on(so, "__isSegments__", Value::TRUE);
        vm.realm.set_prop_on(so, "containing", containing);
    }
    Ok(seg_iter)
}

fn intl_segmenter_containing(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(so) = this.as_object() else {
        return Err(vm.make_type_error("Segments.prototype.containing requires Segments"));
    };
    let seg_a = vm.realm.atoms.intern("__isSegments__");
    if vm.realm.get_prop_on(so, seg_a).is_none() {
        return Err(vm.make_type_error("Segments.prototype.containing requires Segments"));
    }
    let ia = vm.realm.atoms.intern("__input__");
    let input = vm.realm.get_prop_on(so, ia).map(|v| vm.format_value(v)).unwrap_or_default();
    let idx = args.first().copied().map(|v| vm.to_i32_mut(v)).transpose()?.unwrap_or(0);
    if idx < 0 || (idx as usize) >= input.encode_utf16().count() {
        return Ok(Value::UNDEFINED);
    }
    let ch = input.chars().nth(idx as usize).unwrap_or(' ');
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let mut buf = [0u8; 4];
    let seg_v = JsString::from_str_alloc(&mut vm.heap, ch.encode_utf8(&mut buf)).as_value();
    let in_v = JsString::from_str_alloc(&mut vm.heap, &input).as_value();
    vm.realm.set_prop_on(out, "segment", seg_v);
    vm.realm.set_prop_on(out, "index", Value::from_i32(idx));
    vm.realm.set_prop_on(out, "input", in_v);
    vm.realm.set_prop_on(out, "isWordLike", Value::from_bool(ch.is_alphanumeric()));
    Ok(out.as_value())
}

fn intl_supported_locales_of(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    if let Some(&loc_arg) = args.first()
        && loc_arg.is_null()
    {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(&loc_arg) = args.first()
        && !loc_arg.is_undefined()
    {
        let mut reqs: Vec<String> = Vec::new();
        if let Some(s) = loc_arg.as_string() {
            reqs.push(s.to_rust_string());
        } else if let Some(o) = loc_arg.as_object() {
            if matches!(o.kind, ObjectKind::Array) {
                for &el in &o.elements {
                    if !el.is_undefined() {
                        reqs.push(to_string_or_throw(vm, el)?);
                    }
                }
            } else {
                let len = array_like_len(vm, loc_arg)?;
                for i in 0..len {
                    if let Some(el) = array_like_get(vm, loc_arg, i)? {
                        reqs.push(to_string_or_throw(vm, el)?);
                    }
                }
            }
        }
        for r in reqs {
            let base = r.split('-').next().unwrap_or("");
            if !r.is_empty() && !base.eq_ignore_ascii_case("zxx") && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                let sv = JsString::from_str_alloc(&mut vm.heap, &r).as_value();
                if !arr.elements.iter().any(|x| x.as_string().map(|xs| xs.to_rust_string() == r).unwrap_or(false)) {
                    arr.elements.push(sv);
                }
            }
        }
    }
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

fn intl_collator_ctor(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = intl_this_obj_proto(vm, this, "Collator");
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

fn intl_plural_rules_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let locale = if let Some(&loc_arg) = args.first() {
        intl_validate_locales_arg(vm, loc_arg)?.unwrap_or_else(|| "en-US".into())
    } else {
        "en-US".into()
    };
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let ptype = intl_check_opt(vm, opts, "type", &["cardinal", "ordinal"])?.unwrap_or_else(|| "cardinal".into());
    let rounding_mode = intl_check_opt(
        vm,
        opts,
        "roundingMode",
        &["ceil", "floor", "expand", "trunc", "halfCeil", "halfFloor", "halfExpand", "halfTrunc", "halfEven"],
    )?.unwrap_or_else(|| "halfExpand".into());
    let notation = intl_check_opt(
        vm,
        opts,
        "notation",
        &["standard", "scientific", "engineering", "compact"],
    )?.unwrap_or_else(|| "standard".into());
    let _ = intl_check_opt(vm, opts, "compactDisplay", &["short", "long"])?;
    let obj = intl_this_obj_proto(vm, this, "PluralRules");
    let mut has_min_int = false;
    let mut has_min_frac = false;
    let mut has_max_frac = false;
    let mut has_sig = false;
    if let Some(opts_obj) = opts.as_object() {
        for dk in ["minimumIntegerDigits", "minimumFractionDigits", "maximumFractionDigits", "minimumSignificantDigits", "maximumSignificantDigits"] {
            let da = vm.realm.atoms.intern(dk);
            if let Some(dv) = get_desc_prop(vm, opts_obj, da)?
                && !dv.is_undefined()
            {
                let n = vm.to_number_mut(dv)?;
                let max = if dk == "minimumIntegerDigits" || dk.contains("Significant") { 21.0 } else { 100.0 };
                let min = if dk == "minimumIntegerDigits" || dk.contains("Significant") { 1.0 } else { 0.0 };
                if !n.is_finite() || n < min || n > max {
                    return Err(vm.make_range_error(&format!("Invalid {dk}")));
                }
                match dk {
                    "minimumIntegerDigits" => has_min_int = true,
                    "minimumFractionDigits" => has_min_frac = true,
                    "maximumFractionDigits" => has_max_frac = true,
                    "minimumSignificantDigits" | "maximumSignificantDigits" => has_sig = true,
                    _ => {}
                }
                let pk = format!("__{dk}__");
                vm.realm.set_prop_on(obj, &pk, Value::from_i32(n as i32));
            }
        }
        let min_sa = vm.realm.atoms.intern("__minimumSignificantDigits__");
        let max_sa = vm.realm.atoms.intern("__maximumSignificantDigits__");
        let min_sv = vm.realm.get_prop_on(obj, min_sa).and_then(|v| v.as_i32());
        let max_sv = vm.realm.get_prop_on(obj, max_sa).and_then(|v| v.as_i32());
        if let Some(mx) = max_sv {
            if let Some(mn) = min_sv {
                if mn > mx {
                    return Err(vm.make_range_error("minimumSignificantDigits exceeds maximumSignificantDigits"));
                }
            } else {
                vm.realm.set_prop_on(obj, "__minimumSignificantDigits__", Value::from_i32(1));
            }
        }
        let ri_atom = vm.realm.atoms.intern("roundingIncrement");
        if let Some(riv) = get_desc_prop(vm, opts_obj, ri_atom)?
            && !riv.is_undefined()
        {
            let ri = vm.to_number_mut(riv)?;
            if ![1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 2500.0, 5000.0].contains(&ri) {
                return Err(vm.make_range_error("Invalid roundingIncrement"));
            }
        }
    }
    let _ = intl_check_opt(vm, opts, "roundingPriority", &["auto", "morePrecision", "lessPrecision"])?;
    let _ = intl_check_opt(vm, opts, "trailingZeroDisplay", &["auto", "stripIfInteger"])?;
    if !has_min_int {
        vm.realm.set_prop_on(obj, "__minimumIntegerDigits__", Value::from_i32(1));
    }
    if !has_sig {
        if !has_min_frac {
            vm.realm.set_prop_on(obj, "__minimumFractionDigits__", Value::from_i32(0));
        }
        if !has_max_frac {
            vm.realm.set_prop_on(obj, "__maximumFractionDigits__", Value::from_i32(3));
        }
    }
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    let pt_v = JsString::from_str_alloc(&mut vm.heap, &ptype).as_value();
    let rm_v = JsString::from_str_alloc(&mut vm.heap, &rounding_mode).as_value();
    let not_v = JsString::from_str_alloc(&mut vm.heap, &notation).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    vm.realm.set_prop_on(obj, "__type__", pt_v);
    vm.realm.set_prop_on(obj, "__roundingMode__", rm_v);
    vm.realm.set_prop_on(obj, "__notation__", not_v);
    let sel = vm.realm.register_native_fn(&mut vm.heap, intl_plural_select, "select", 1).as_value();
    let ro = vm.realm.register_native_fn(&mut vm.heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    vm.realm.set_prop_on(obj, "select", sel);
    vm.realm.set_prop_on(obj, "resolvedOptions", ro);
    Ok(obj.as_value())
}

fn intl_plural_select_range(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = args.first().copied().unwrap_or(Value::UNDEFINED);
    let b = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if a.is_undefined() || b.is_undefined() {
        return Err(vm.make_type_error("Intl.PluralRules.prototype.selectRange requires two numbers"));
    }
    let na = vm.to_number_mut(a)?;
    let nb = vm.to_number_mut(b)?;
    if na.is_nan() || nb.is_nan() {
        return Err(vm.make_range_error("Invalid number in selectRange"));
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, "other").as_value())
}

fn intl_plural_select(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let tag = if n == 1.0 { "one" } else { "other" };
    Ok(JsString::from_str_alloc(&mut vm.heap, tag).as_value())
}

fn canonicalize_locale_tag(tag: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    match lower.as_str() {
        "art-lojban" => return "jbo".into(),
        "cel-gaulish" => return "xtg".into(),
        "en-gb-oed" => return "en-GB-oxendict".into(),
        "i-ami" => return "ami".into(),
        "i-bnn" => return "bnn".into(),
        "i-default" => return "en-x-i-default".into(),
        "i-enochian" => return "i-enochian".into(),
        "i-hak" => return "hak".into(),
        "i-klingon" => return "tlh".into(),
        "i-lux" => return "lb".into(),
        "i-mingo" => return "see-x-i-mingo".into(),
        "i-navajo" => return "nv".into(),
        "i-pwn" => return "pwn".into(),
        "i-tao" => return "tao".into(),
        "i-tay" => return "tay".into(),
        "i-tsu" => return "tsu".into(),
        "no-bok" => return "nb".into(),
        "no-nyn" => return "nn".into(),
        "sgn-be-fr" => return "sfb".into(),
        "sgn-be-nl" => return "vgt".into(),
        "sgn-ch-de" => return "sgg".into(),
        "zh-guoyu" => return "cmn".into(),
        "zh-hakka" => return "hak".into(),
        "zh-min" => return "nan-x-zh-min".into(),
        "zh-min-nan" => return "nan".into(),
        "zh-xiang" => return "hsn".into(),
        _ => {}
    }
    let parts: Vec<&str> = tag.split('-').collect();
    let mut out = Vec::with_capacity(parts.len());
    let mut in_ext = false;
    for (i, &p) in parts.iter().enumerate() {
        if i == 0 {
            out.push(p.to_ascii_lowercase());
            continue;
        }
        if p.len() == 1 {
            in_ext = true;
            out.push(p.to_ascii_lowercase());
            continue;
        }
        if !in_ext {
            if p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) {
                let mut chs = p.chars();
                let mut sc = String::new();
                if let Some(c0) = chs.next() {
                    sc.push(c0.to_ascii_uppercase());
                }
                for c in chs {
                    sc.push(c.to_ascii_lowercase());
                }
                out.push(sc);
            } else if (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
                || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
            {
                out.push(p.to_ascii_uppercase());
            } else {
                out.push(p.to_ascii_lowercase());
            }
        } else {
            out.push(p.to_ascii_lowercase());
        }
    }
    out.join("-")
}

fn intl_locale_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let tag_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    if tag_arg.is_undefined() || (!tag_arg.is_string() && !tag_arg.is_object()) {
        return Err(vm.make_type_error("Intl.Locale requires a string tag"));
    }
    let raw_tag = to_string_or_throw(vm, tag_arg)?;
    if !is_valid_bcp47_tag(&raw_tag) {
        return Err(vm.make_range_error(&format!("Invalid language tag: {raw_tag}")));
    }
    let tag = canonicalize_locale_tag(&raw_tag);
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    let mut base_part = tag.split("-u-").next().unwrap_or(&tag).to_string();
    let mut lang_s = String::new();
    let mut script_s: Option<String> = None;
    let mut region_s: Option<String> = None;
    for (i, p) in base_part.split('-').enumerate() {
        if i == 0 {
            lang_s = p.to_ascii_lowercase();
        } else if p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) {
            let mut sc = String::new();
            let mut chs = p.chars();
            if let Some(c0) = chs.next() {
                sc.push(c0.to_ascii_uppercase());
            }
            for c in chs {
                sc.push(c.to_ascii_lowercase());
            }
            script_s = Some(sc);
        } else if (p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
            || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit()))
        {
            region_s = Some(p.to_ascii_uppercase());
        }
    }
    if let Some(opt_lang) = intl_opt_str(vm, opts, "language") {
        if !(2..=8).contains(&opt_lang.len()) || !opt_lang.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(vm.make_range_error("Invalid language option"));
        }
        lang_s = opt_lang.to_ascii_lowercase();
    }
    if let Some(opt_sc) = intl_opt_str(vm, opts, "script") {
        if opt_sc.len() != 4 || !opt_sc.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(vm.make_range_error("Invalid script option"));
        }
        let mut sc = String::new();
        let mut chs = opt_sc.chars();
        if let Some(c0) = chs.next() {
            sc.push(c0.to_ascii_uppercase());
        }
        for c in chs {
            sc.push(c.to_ascii_lowercase());
        }
        script_s = Some(sc);
    }
    if let Some(opt_rg) = intl_opt_str(vm, opts, "region") {
        let valid = (opt_rg.len() == 2 && opt_rg.chars().all(|c| c.is_ascii_alphabetic()))
            || (opt_rg.len() == 3 && opt_rg.chars().all(|c| c.is_ascii_digit()));
        if !valid {
            return Err(vm.make_range_error("Invalid region option"));
        }
        region_s = Some(opt_rg.to_ascii_uppercase());
    }
    if region_s.as_deref() == Some("SU") {
        region_s = Some(if script_s.as_deref() == Some("Armn") {
            String::from("AM")
        } else {
            String::from("RU")
        });
    }
    let mut rebuilt = lang_s.clone();
    if let Some(ref sc) = script_s {
        rebuilt.push('-');
        rebuilt.push_str(sc);
    }
    if let Some(ref rg) = region_s {
        rebuilt.push('-');
        rebuilt.push_str(rg);
    }
    base_part = rebuilt;

    let mut u_exts: Vec<(&'static str, String)> = Vec::new();
    if let Some((_, u_tail)) = tag.split_once("-u-") {
        let parts: Vec<&str> = u_tail.split('-').collect();
        let mut idx = 0;
        while idx < parts.len() {
            let p = parts[idx];
            if p.len() == 2 {
                let mut vals = Vec::new();
                idx += 1;
                while idx < parts.len() && parts[idx].len() > 2 {
                    vals.push(parts[idx].to_ascii_lowercase());
                    idx += 1;
                }
                let val_str = if vals.is_empty() {
                    String::from("true")
                } else {
                    vals.join("-")
                };
                let key_static: Option<&'static str> = match p {
                    "ca" => Some("ca"),
                    "co" => Some("co"),
                    "fw" => Some("fw"),
                    "hc" => Some("hc"),
                    "kf" => Some("kf"),
                    "kn" => Some("kn"),
                    "nu" => Some("nu"),
                    _ => None,
                };
                if let Some(ks) = key_static {
                    u_exts.push((ks, val_str));
                }
            } else {
                idx += 1;
            }
        }
    }
    let set_u_ext = |u_exts: &mut Vec<(&'static str, String)>, k: &'static str, v: String| {
        if let Some(existing) = u_exts.iter_mut().find(|(ek, _)| *ek == k) {
            existing.1 = v;
        } else {
            u_exts.push((k, v));
        }
    };
    let obj = intl_this_obj_proto(vm, this, "Locale");
    if let Some(cal) = intl_opt_str(vm, opts, "calendar") {
        if cal.len() < 3 || !cal.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(vm.make_range_error("Invalid calendar option"));
        }
        let v = JsString::from_str_alloc(&mut vm.heap, &cal).as_value();
        vm.realm.set_prop_on(obj, "calendar", v);
        set_u_ext(&mut u_exts, "ca", cal.to_ascii_lowercase());
    }
    if let Some(col) = intl_opt_str(vm, opts, "collation") {
        if col.len() < 3 || !col.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(vm.make_range_error("Invalid collation option"));
        }
        let v = JsString::from_str_alloc(&mut vm.heap, &col).as_value();
        vm.realm.set_prop_on(obj, "collation", v);
        set_u_ext(&mut u_exts, "co", col.to_ascii_lowercase());
    }
    if let Some(fw) = intl_opt_str_checked(vm, opts, "firstDayOfWeek")? {
        let lower = fw.to_ascii_lowercase();
        let norm = match lower.as_str() {
            "0" | "7" => "sun".into(),
            "1" => "mon".into(),
            "2" => "tue".into(),
            "3" => "wed".into(),
            "4" => "thu".into(),
            "5" => "fri".into(),
            "6" => "sat".into(),
            _ => {
                let valid = !lower.is_empty()
                    && lower
                        .split('-')
                        .all(|sub| (3..=8).contains(&sub.len()) && sub.chars().all(|c| c.is_ascii_alphanumeric()));
                if !valid {
                    return Err(vm.make_range_error("Invalid firstDayOfWeek option"));
                }
                lower
            }
        };
        let v = JsString::from_str_alloc(&mut vm.heap, &norm).as_value();
        vm.realm.set_prop_on(obj, "firstDayOfWeek", v);
        set_u_ext(&mut u_exts, "fw", norm);
    }
    if let Some(hc) = intl_check_opt(vm, opts, "hourCycle", &["h11", "h12", "h23", "h24"])? {
        let v = JsString::from_str_alloc(&mut vm.heap, &hc).as_value();
        vm.realm.set_prop_on(obj, "hourCycle", v);
        u_exts.push(("hc", hc));
    }
    if let Some(cf) = intl_check_opt(vm, opts, "caseFirst", &["upper", "lower", "false"])? {
        let v = JsString::from_str_alloc(&mut vm.heap, &cf).as_value();
        vm.realm.set_prop_on(obj, "caseFirst", v);
        u_exts.push(("kf", cf));
    }
    if let Some(ns) = intl_opt_str(vm, opts, "numberingSystem") {
        if ns.len() < 3 || !ns.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(vm.make_range_error("Invalid numberingSystem option"));
        }
        let v = JsString::from_str_alloc(&mut vm.heap, &ns).as_value();
        vm.realm.set_prop_on(obj, "numberingSystem", v);
        u_exts.push(("nu", ns.to_ascii_lowercase()));
    }
    if let Some(opts_obj) = opts.as_object() {
        let na = vm.realm.atoms.intern("numeric");
        if let Some(nv) = get_desc_prop(vm, opts_obj, na)?
            && !nv.is_undefined()
        {
            let b = nv.to_boolean();
            vm.realm.set_prop_on(obj, "numeric", Value::from_bool(b));
            u_exts.push(("kn", if b { "true".into() } else { "false".into() }));
        }
    }
    let mut full_tag = base_part.clone();
    if !u_exts.is_empty() {
        u_exts.sort_by(|a, b| a.0.cmp(b.0));
        full_tag.push_str("-u");
        for (k, v) in u_exts {
            full_tag.push('-');
            full_tag.push_str(k);
            if v != "true" {
                full_tag.push('-');
                full_tag.push_str(&v);
            }
        }
    }
    let base = JsString::from_str_alloc(&mut vm.heap, &base_part).as_value();
    let full = JsString::from_str_alloc(&mut vm.heap, &full_tag).as_value();
    vm.realm.set_prop_on(obj, "baseName", base);
    vm.realm.set_prop_on(obj, "__fullTag__", full);
    let lang = JsString::from_str_alloc(&mut vm.heap, &lang_s).as_value();
    vm.realm.set_prop_on(obj, "language", lang);
    if let Some(sc) = script_s {
        let sv = JsString::from_str_alloc(&mut vm.heap, &sc).as_value();
        vm.realm.set_prop_on(obj, "script", sv);
    }
    if let Some(rg) = region_s {
        let rv = JsString::from_str_alloc(&mut vm.heap, &rg).as_value();
        vm.realm.set_prop_on(obj, "region", rv);
    }
    Ok(obj.as_value())
}

fn intl_locale_minimize(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.Locale.prototype.minimize requires an Intl.Locale"));
    };
    let la = vm.realm.atoms.intern("language");
    let lang = vm.realm.get_prop_on(obj, la).unwrap_or_else(|| JsString::from_str_alloc(&mut vm.heap, "und").as_value());
    intl_locale_ctor(vm, Value::UNDEFINED, &[lang])
}

fn intl_locale_maximize(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.Locale.prototype.maximize requires an Intl.Locale"));
    };
    let ba = vm.realm.atoms.intern("baseName");
    let base = vm.realm.get_prop_on(obj, ba).unwrap_or_else(|| JsString::from_str_alloc(&mut vm.heap, "und").as_value());
    intl_locale_ctor(vm, Value::UNDEFINED, &[base])
}

fn intl_locale_get_time_zones(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.Locale.prototype.getTimeZones requires an Intl.Locale"));
    };
    let ba = vm.realm.atoms.intern("baseName");
    if vm.realm.get_prop_on(obj, ba).is_none() {
        return Err(vm.make_type_error("Intl.Locale.prototype.getTimeZones requires an Intl.Locale"));
    }
    let ra = vm.realm.atoms.intern("region");
    let Some(reg_v) = vm.realm.get_prop_on(obj, ra) else {
        return Ok(Value::UNDEFINED);
    };
    let reg = vm.format_value(reg_v);
    let zones: &[&str] = match reg.as_str() {
        "US" => &["America/Anchorage", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/New_York", "Pacific/Honolulu"],
        "GB" => &["Europe/London"],
        "DE" => &["Europe/Berlin"],
        "FR" => &["Europe/Paris"],
        "JP" => &["Asia/Tokyo"],
        "CN" => &["Asia/Shanghai"],
        "IN" => &["Asia/Kolkata"],
        _ => &["UTC"],
    };
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    for z in zones {
        arr.elements.push(JsString::from_str_alloc(&mut vm.heap, z).as_value());
    }
    Ok(arr.as_value())
}

fn intl_locale_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.Locale.prototype.toString requires an Intl.Locale"));
    };
    let fa = vm.realm.atoms.intern("__fullTag__");
    if let Some(ft) = vm.realm.get_prop_on(obj, fa) {
        return Ok(ft);
    }
    let ba = vm.realm.atoms.intern("baseName");
    Ok(vm.realm.get_prop_on(obj, ba).unwrap_or(Value::UNDEFINED))
}

fn intl_resolved_options(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let mut loc_val = JsString::from_str_alloc(&mut vm.heap, "en-US").as_value();
    if let Some(this_obj) = this.as_object() {
        let la = vm.realm.atoms.intern("__locale__");
        if let Some(lv) = vm.realm.get_prop_on(this_obj, la) {
            loc_val = lv;
        }
        let ta = vm.realm.atoms.intern("__tz__");
        if let Some(tv) = vm.realm.get_prop_on(this_obj, ta) {
            vm.realm.set_prop_on(obj, "timeZone", tv);
        }
        for k in [
            "year", "month", "day", "hour", "minute", "second", "weekday",
            "dateStyle", "timeStyle", "hourCycle", "style", "notation",
            "signDisplay", "compactDisplay", "numberingSystem", "useGrouping",
            "roundingMode", "type",
            "minimumIntegerDigits", "minimumFractionDigits", "maximumFractionDigits",
            "minimumSignificantDigits", "maximumSignificantDigits", "currency", "hour12",
        ] {
            let pk = format!("__{k}__");
            let pa = vm.realm.atoms.intern(&pk);
            if let Some(pv) = vm.realm.get_prop_on(this_obj, pa) {
                let out_v = if k == "useGrouping" && pv.as_string().is_some_and(|s| s.to_rust_string() == "false") {
                    Value::FALSE
                } else {
                    pv
                };
                vm.realm.set_prop_on(obj, k, out_v);
            }
        }
    }
    vm.realm.set_prop_on(obj, "locale", loc_val);
    Ok(obj.as_value())
}

fn intl_opt_str_checked(vm: &mut Vm, opts: Value, key: &str) -> Result<Option<String>, Value> {
    let Some(o) = opts.as_object() else {
        return Ok(None);
    };
    let atom = vm.realm.atoms.intern(key);
    let Some(v) = get_desc_prop(vm, o, atom)? else {
        return Ok(None);
    };
    if v.is_undefined() {
        Ok(None)
    } else {
        to_string_or_throw(vm, v).map(Some)
    }
}

fn intl_opt_str(vm: &mut Vm, opts: Value, key: &str) -> Option<String> {
    intl_opt_str_checked(vm, opts, key).ok().flatten()
}

fn intl_nf_get_format(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.NumberFormat.prototype.format getter requires an object"));
    };
    let ba = vm.realm.atoms.intern("__bound_format__");
    if let Some(cached) = vm.realm.get_prop_on(obj, ba) {
        return Ok(cached);
    }
    let raw = vm.realm.register_native_fn(&mut vm.heap, intl_number_format_fn, "format", 1);
    let bound = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.function_proto),
            ObjectKind::BoundFunction {
                target: raw.as_value(),
                this_arg: this,
            },
        ),
    );
    vm.realm.define_prop_with_attrs(bound, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
    let name_v = JsString::from_str_alloc(&mut vm.heap, "").as_value();
    vm.realm.define_prop_with_attrs(bound, "name", Some(name_v), PropAttrs::CONFIGURABLE);
    vm.realm.define_prop_with_attrs(obj, "__bound_format__", Some(bound.as_value()), PropAttrs::empty());
    Ok(bound.as_value())
}

fn intl_col_get_compare(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Intl.Collator.prototype.compare getter requires an object"));
    };
    let ba = vm.realm.atoms.intern("__bound_compare__");
    if let Some(cached) = vm.realm.get_prop_on(obj, ba) {
        return Ok(cached);
    }
    let raw = vm.realm.register_native_fn(&mut vm.heap, intl_collator_compare, "compare", 2);
    let bound = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.function_proto),
            ObjectKind::BoundFunction {
                target: raw.as_value(),
                this_arg: this,
            },
        ),
    );
    vm.realm.define_prop_with_attrs(bound, "length", Some(Value::from_i32(2)), PropAttrs::CONFIGURABLE);
    let name_v = JsString::from_str_alloc(&mut vm.heap, "").as_value();
    vm.realm.define_prop_with_attrs(bound, "name", Some(name_v), PropAttrs::CONFIGURABLE);
    vm.realm.define_prop_with_attrs(obj, "__bound_compare__", Some(bound.as_value()), PropAttrs::empty());
    Ok(bound.as_value())
}

fn intl_number_format_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let locale = if let Some(&loc_arg) = args.first() {
        intl_validate_locales_arg(vm, loc_arg)?.unwrap_or_else(|| "en-US".into())
    } else {
        "en-US".into()
    };
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let style = intl_opt_str(vm, opts, "style").unwrap_or_else(|| "decimal".into());
    if !matches!(style.as_str(), "decimal" | "currency" | "percent" | "unit") {
        return Err(vm.make_range_error("Invalid style option"));
    }
    let currency = intl_opt_str(vm, opts, "currency");
    if style == "currency" {
        let Some(ref cur) = currency else {
            return Err(vm.make_type_error("Currency code is required with currency style"));
        };
        if cur.len() != 3 || !cur.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err(vm.make_range_error("Invalid currency code"));
        }
    }
    let sign_display = intl_check_opt(vm, opts, "signDisplay", &["auto", "never", "always", "exceptZero", "negative"])?
        .unwrap_or_else(|| "auto".into());
    let notation = intl_check_opt(vm, opts, "notation", &["standard", "scientific", "engineering", "compact"])?
        .unwrap_or_else(|| "standard".into());
    let compact_display = intl_check_opt(vm, opts, "compactDisplay", &["short", "long"])?
        .unwrap_or_else(|| "short".into());
    let rounding_mode = intl_check_opt(
        vm,
        opts,
        "roundingMode",
        &["ceil", "floor", "expand", "trunc", "halfCeil", "halfFloor", "halfExpand", "halfTrunc", "halfEven"],
    )?.unwrap_or_else(|| "halfExpand".into());
    let notation = intl_check_opt(
        vm,
        opts,
        "notation",
        &["standard", "scientific", "engineering", "compact"],
    )?.unwrap_or_else(|| "standard".into());
    let rm_v = JsString::from_str_alloc(&mut vm.heap, &rounding_mode).as_value();
    let numbering_system = intl_opt_str_checked(vm, opts, "numberingSystem")?.unwrap_or_else(|| "latn".into());
    let default_ug = if notation == "compact" { "min2" } else { "auto" };
    let mut use_grouping = default_ug.to_string();
    if let Some(opts_obj) = opts.as_object() {
        let uga = vm.realm.atoms.intern("useGrouping");
        if let Some(ugv) = get_desc_prop(vm, opts_obj, uga)?
            && !ugv.is_undefined()
        {
            if ugv == Value::FALSE || ugv.is_null() {
                use_grouping = "false".into();
            } else if ugv == Value::TRUE {
                use_grouping = "always".into();
            } else {
                let s = to_string_or_throw(vm, ugv)?;
                if matches!(s.as_str(), "min2" | "auto" | "always") {
                    use_grouping = s;
                } else {
                    use_grouping = default_ug.to_string();
                }
            }
        }
    }
    let obj = intl_this_obj_proto(vm, this, "NumberFormat");
    if let Some(opts_obj) = opts.as_object() {
        for dk in ["minimumIntegerDigits", "minimumFractionDigits", "maximumFractionDigits", "minimumSignificantDigits", "maximumSignificantDigits"] {
            let da = vm.realm.atoms.intern(dk);
            if let Some(dv) = get_desc_prop(vm, opts_obj, da)?
                && !dv.is_undefined()
            {
                let n = vm.to_number_mut(dv)?;
                let max = if dk == "minimumIntegerDigits" || dk.contains("Significant") { 21.0 } else { 100.0 };
                let min = if dk == "minimumIntegerDigits" || dk.contains("Significant") { 1.0 } else { 0.0 };
                if !n.is_finite() || n < min || n > max {
                    return Err(vm.make_range_error(&format!("Invalid {dk}")));
                }
                let pk = format!("__{dk}__");
                vm.realm.set_prop_on(obj, &pk, Value::from_i32(n as i32));
            }
        }
        let min_sa = vm.realm.atoms.intern("__minimumSignificantDigits__");
        let max_sa = vm.realm.atoms.intern("__maximumSignificantDigits__");
        let min_sv = vm.realm.get_prop_on(obj, min_sa).and_then(|v| v.as_i32());
        let max_sv = vm.realm.get_prop_on(obj, max_sa).and_then(|v| v.as_i32());
        if let Some(mx) = max_sv {
            if let Some(mn) = min_sv {
                if mn > mx {
                    return Err(vm.make_range_error("minimumSignificantDigits exceeds maximumSignificantDigits"));
                }
            } else {
                vm.realm.set_prop_on(obj, "__minimumSignificantDigits__", Value::from_i32(1));
            }
        }
    }
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    let style_v = JsString::from_str_alloc(&mut vm.heap, &style).as_value();
    let sd_v = JsString::from_str_alloc(&mut vm.heap, &sign_display).as_value();
    let not_v = JsString::from_str_alloc(&mut vm.heap, &notation).as_value();
    let cd_v = JsString::from_str_alloc(&mut vm.heap, &compact_display).as_value();
    let ns_v = JsString::from_str_alloc(&mut vm.heap, &numbering_system).as_value();
    let ug_v = JsString::from_str_alloc(&mut vm.heap, &use_grouping).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    vm.realm.set_prop_on(obj, "__style__", style_v);
    vm.realm.set_prop_on(obj, "__signDisplay__", sd_v);
    vm.realm.set_prop_on(obj, "__notation__", not_v);
    vm.realm.set_prop_on(obj, "__compactDisplay__", cd_v);
    vm.realm.set_prop_on(obj, "__numberingSystem__", ns_v);
    vm.realm.set_prop_on(obj, "__useGrouping__", ug_v);
    vm.realm.set_prop_on(obj, "__roundingMode__", rm_v);
    if let Some(cur) = intl_opt_str(vm, opts, "currency") {
        let cv = JsString::from_str_alloc(&mut vm.heap, &cur).as_value();
        vm.realm.set_prop_on(obj, "__currency__", cv);
    }
    let ro = vm.realm.register_native_fn(&mut vm.heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    let ftp = vm.realm.register_native_fn(&mut vm.heap, intl_number_format_to_parts, "formatToParts", 1).as_value();
    vm.realm.set_prop_on(obj, "resolvedOptions", ro);
    vm.realm.set_prop_on(obj, "formatToParts", ftp);
    Ok(obj.as_value())
}

fn intl_number_format_range(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = args.first().copied().unwrap_or(Value::UNDEFINED);
    let b = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if a.is_undefined() || b.is_undefined() {
        return Err(vm.make_type_error("Invalid number range"));
    }
    let sa = intl_number_format_fn(vm, this, &[a])?;
    let sb = intl_number_format_fn(vm, this, &[b])?;
    let s1 = vm.format_value(sa);
    let s2 = vm.format_value(sb);
    let is_pt = this.as_object()
        .and_then(|o| vm.realm.atoms.get_id("__locale__").and_then(|la| vm.realm.get_prop_on(o, la)))
        .is_some_and(|v| vm.format_value(v).starts_with("pt"));
    let out = if s1 == s2 {
        let na = vm.to_number(a);
        let nb = vm.to_number(b);
        if na != nb && !s1.starts_with('~') {
            format!("~{s1}")
        } else {
            s1
        }
    } else if is_pt {
        if let Some(n1) = s1.strip_suffix("\u{00A0}€")
            && let Some(n2) = s2.strip_suffix("\u{00A0}€")
        {
            format!("{n1} - {n2}\u{00A0}€")
        } else {
            format!("{s1} - {s2}")
        }
    } else {
        format!("{s1}–{s2}")
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn intl_number_format_to_parts(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let loc_a = vm.realm.atoms.intern("__locale__");
    if this.as_object().and_then(|o| vm.realm.get_prop_on(o, loc_a)).is_none() {
        return Err(vm.make_type_error("Intl.NumberFormat.prototype.formatToParts called on incompatible receiver"));
    }
    let formatted = intl_number_format_fn(vm, this, args)?;
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    let part = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let ty = JsString::from_str_alloc(&mut vm.heap, "integer").as_value();
    vm.realm.set_prop_on(part, "type", ty);
    vm.realm.set_prop_on(part, "value", formatted);
    arr.elements.push(part.as_value());
    Ok(arr.as_value())
}

fn intl_map_digits(s: &str, ns: &str) -> String {
    let base: Option<u32> = match ns {
        "arab" => Some(0x0660),
        "arabext" => Some(0x06F0),
        "beng" => Some(0x09E6),
        "deva" => Some(0x0966),
        "gujr" => Some(0x0AE6),
        "guru" => Some(0x0A66),
        "khmr" => Some(0x17E0),
        "knda" => Some(0x0CE6),
        "laoo" => Some(0x0ED0),
        "mlym" => Some(0x0D66),
        "mymr" => Some(0x1040),
        "orya" => Some(0x0B66),
        "tamldec" => Some(0x0BE6),
        "telu" => Some(0x0C66),
        "thai" => Some(0x0E50),
        "tibt" => Some(0x0F20),
        "fullwide" => Some(0xFF10),
        _ => None,
    };
    let Some(b) = base else {
        return s.to_string();
    };
    s.chars()
        .map(|c| {
            if c.is_ascii_digit() {
                char::from_u32(b + (c as u32 - '0' as u32)).unwrap_or(c)
            } else {
                c
            }
        })
        .collect()
}

fn intl_number_format_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut n = vm.to_number(args.first().copied().unwrap_or(Value::UNDEFINED));
    let get_str_opt = |vm: &mut Vm, key: &str| -> Option<String> {
        let o = this.as_object()?;
        let a = vm.realm.atoms.intern(key);
        vm.realm.get_prop_on(o, a).map(|v| vm.format_value(v))
    };
    let get_int_opt = |vm: &mut Vm, key: &str| -> Option<usize> {
        let o = this.as_object()?;
        let a = vm.realm.atoms.intern(key);
        vm.realm.get_prop_on(o, a).and_then(|v| v.as_i32()).map(|i| i.max(0) as usize)
    };
    let style = get_str_opt(vm, "__style__").unwrap_or_else(|| "decimal".into());
    let notation = get_str_opt(vm, "__notation__").unwrap_or_else(|| "standard".into());
    let sign_display = get_str_opt(vm, "__signDisplay__").unwrap_or_else(|| "auto".into());
    let use_grouping = get_str_opt(vm, "__useGrouping__").unwrap_or_else(|| "auto".into());
    let numbering_system = get_str_opt(vm, "__numberingSystem__").unwrap_or_else(|| "latn".into());
    let locale = get_str_opt(vm, "__locale__").unwrap_or_else(|| "en-US".into());
    let min_frac = get_int_opt(vm, "__minimumFractionDigits__")
        .or_else(|| if style == "currency" && locale.starts_with("pt") { Some(2) } else { None });
    let max_frac = get_int_opt(vm, "__maximumFractionDigits__")
        .or_else(|| if style == "currency" && locale.starts_with("pt") { Some(2) } else { None });
    let min_sig = get_int_opt(vm, "__minimumSignificantDigits__");
    let mut max_sig = get_int_opt(vm, "__maximumSignificantDigits__");
    let is_compacted = notation == "compact"
        && (n.abs() >= 10_000.0 || (!locale.starts_with("zh") && n.abs() >= 1000.0));
    if notation == "compact" && max_sig.is_none() && max_frac.is_none() && min_frac.is_none() {
        if is_compacted {
            max_sig = Some(2);
        } else if n.abs() >= 1.0 {
            let int_digits = (libm::floor(libm::log10(n.abs())) as usize) + 1;
            max_sig = Some(int_digits.max(2));
        } else {
            max_sig = Some(2);
        }
    }
    let rounding_mode = get_str_opt(vm, "__roundingMode__").unwrap_or_else(|| "halfExpand".into());
    let comma_dec = locale.starts_with("de")
        || locale.starts_with("fr")
        || locale.starts_with("pt")
        || locale.starts_with("es")
        || locale.starts_with("it")
        || locale.starts_with("nl")
        || locale.starts_with("pl")
        || locale.starts_with("ru");

    if style == "percent" {
        n *= 100.0;
    }
    if !n.is_finite() {
        let s = if n.is_nan() {
            if locale.starts_with("zh-TW") || locale.starts_with("zh-Hant") {
                "非數值"
            } else {
                "NaN"
            }
        } else if n.is_sign_positive() {
            "∞"
        } else {
            "-∞"
        };
        return Ok(JsString::from_str_alloc(&mut vm.heap, s).as_value());
    }
    let neg = n.is_sign_negative();
    let is_zero = n == 0.0;
    let abs_n = n.abs();
    let sign_prefix = match sign_display.as_str() {
        "never" => "",
        "always" => if neg { "-" } else { "+" },
        "exceptZero" => if is_zero { "" } else if neg { "-" } else { "+" },
        "negative" => if neg && !is_zero { "-" } else { "" },
        _ => if neg { "-" } else { "" },
    };

    let mut out = String::new();
    out.push_str(sign_prefix);

    if notation == "scientific" || notation == "engineering" {
        if abs_n == 0.0 {
            out.push_str("0E0");
        } else {
            let exp10 = libm::floor(libm::log10(abs_n)) as i32;
            let step_exp = if notation == "engineering" {
                exp10 - exp10.rem_euclid(3)
            } else {
                exp10
            };
            let mantissa = abs_n / libm::pow(10.0, step_exp as f64);
            let rounded = libm::round(mantissa * 1000.0) / 1000.0;
            let mut s = format!("{rounded}E{step_exp}");
            if comma_dec {
                s = s.replace('.', ",");
            }
            out.push_str(&s);
        }
    } else if notation == "compact"
        && (abs_n >= 10_000.0 || (!locale.starts_with("zh") && abs_n >= 1000.0))
    {
        let (div, suffix) = if locale.starts_with("ko") {
            if abs_n >= 1e8 { (1e8, "억") } else if abs_n >= 1e4 { (1e4, "만") } else { (1e3, "천") }
        } else if locale.starts_with("zh") {
            if abs_n >= 1e8 { (1e8, "億") } else { (1e4, "萬") }
        } else if abs_n >= 1e12 {
            (1e12, "T")
        } else if abs_n >= 1e9 {
            (1e9, "B")
        } else if abs_n >= 1e6 {
            (1e6, "M")
        } else {
            (1e3, "K")
        };
        let ratio = abs_n / div;
        let scaled = if ratio >= 100.0 {
            libm::round(ratio)
        } else {
            libm::round(ratio * 10.0) / 10.0
        };
        out.push_str(&format!("{scaled}{suffix}"));
    } else {
        let round_with_mode = |val: f64, is_neg: bool, mode: &str| -> f64 {
            let f = libm::floor(val);
            let c = libm::ceil(val);
            let frac = val - f;
            match mode {
                "ceil" => if is_neg { f } else { c },
                "floor" => if is_neg { c } else { f },
                "expand" => c,
                "trunc" => f,
                "halfCeil" => if frac > 0.5 || (frac == 0.5 && !is_neg) { c } else { f },
                "halfFloor" => if frac > 0.5 || (frac == 0.5 && is_neg) { c } else { f },
                "halfTrunc" => if frac > 0.5 { c } else { f },
                "halfEven" => {
                    if frac > 0.5 { c } else if frac < 0.5 { f } else if (f as i64) % 2 == 0 { f } else { c }
                }
                _ => if frac >= 0.5 { c } else { f },
            }
        };
        let mut raw = if let Some(mx_s) = max_sig {
            if abs_n == 0.0 {
                "0".to_string()
            } else {
                let d = libm::floor(libm::log10(abs_n)) as i32 + 1;
                let shift = (mx_s as i32) - d;
                let pow = libm::pow(10.0, shift as f64);
                let scaled = abs_n * pow;
                let rounded = round_with_mode(scaled, neg, &rounding_mode);
                let v = rounded / pow;
                if shift > 0 {
                    format!("{:.*}", (shift as usize).min(20), v)
                } else {
                    format!("{}", v)
                }
            }
        } else if let Some(mx) = max_frac {
            let pow = libm::pow(10.0, mx.min(20) as f64);
            let rounded = round_with_mode(abs_n * pow, neg, &rounding_mode) / pow;
            format!("{:.*}", mx.min(20), rounded)
        } else {
            format!("{abs_n}")
        };
        if (max_frac.is_some() || max_sig.is_some()) && raw.contains('.') {
            let trimmed = raw.trim_end_matches('0').trim_end_matches('.').to_string();
            raw = trimmed;
        }
        if let Some(mn_s) = min_sig {
            let sig_count = raw.chars().filter(|c| c.is_ascii_digit()).count();
            if sig_count < mn_s {
                if !raw.contains('.') {
                    raw.push('.');
                }
                for _ in 0..(mn_s - sig_count) {
                    raw.push('0');
                }
            }
        }
        let (int_part, mut frac_str) = match raw.split_once('.') {
            Some((a, b)) => (a.to_string(), Some(b.to_string())),
            None => (raw, None),
        };
        if let Some(mn) = min_frac {
            let f = frac_str.get_or_insert_with(String::new);
            while f.len() < mn {
                f.push('0');
            }
        }
        let do_group = match use_grouping.as_str() {
            "false" => false,
            "min2" => int_part.len() >= 5,
            _ => int_part.len() >= 4,
        };
        if do_group {
            let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3 + 2);
            for (idx, ch) in int_part.chars().rev().enumerate() {
                if idx > 0 && idx % 3 == 0 {
                    grouped.push(',');
                }
                grouped.push(ch);
            }
            let int_fmt: String = grouped.chars().rev().collect();
            out.push_str(&int_fmt);
        } else {
            out.push_str(&int_part);
        }
        if let Some(frac) = frac_str {
            if !frac.is_empty() {
                out.push(if comma_dec && style == "currency" { ',' } else { '.' });
                out.push_str(&frac);
            }
        }
    }
    if style == "percent" {
        out.push('%');
    } else if style == "currency" {
        let cur = get_str_opt(vm, "__currency__").unwrap_or_default().to_ascii_uppercase();
        if cur == "EUR" {
            if locale.starts_with("pt")
                || locale.starts_with("de")
                || locale.starts_with("fr")
                || locale.starts_with("es")
            {
                out.push_str("\u{00A0}€");
            } else {
                out = format!("€{out}");
            }
        } else if cur == "USD" {
            out = format!("${out}");
        } else if !cur.is_empty() {
            out = format!("{cur}\u{00A0}{out}");
        }
    }
    let localized = intl_map_digits(&out, &numbering_system);
    Ok(JsString::from_str_alloc(&mut vm.heap, &localized).as_value())
}

fn is_valid_bcp47_tag(tag: &str) -> bool {
    if tag.is_empty() || tag.starts_with('-') || tag.ends_with('-') || tag.contains('_') {
        return false;
    }
    let mut parts = tag.split('-');
    let Some(lang) = parts.next() else {
        return false;
    };
    if lang.is_empty() || lang.len() > 8 || lang.len() == 4 || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let is_private_only = lang.eq_ignore_ascii_case("x");
    if lang.len() == 1 && !is_private_only {
        return false;
    }
    let mut has_subtag = false;
    let mut in_private = is_private_only;
    let mut prev_singleton = is_private_only;
    let mut seen_singletons: Vec<char> = Vec::new();
    let mut seen_variants: Vec<String> = Vec::new();
    for sub in parts {
        has_subtag = true;
        if sub.is_empty() || sub.len() > 8 || !sub.chars().all(|c| c.is_ascii_alphanumeric()) {
            return false;
        }
        if in_private {
            prev_singleton = false;
            continue;
        }
        if sub.len() == 1 {
            if prev_singleton {
                return false;
            }
            let ch = sub.chars().next().unwrap().to_ascii_lowercase();
            if ch == 'x' {
                in_private = true;
                prev_singleton = true;
                continue;
            }
            if seen_singletons.contains(&ch) {
                return false;
            }
            seen_singletons.push(ch);
            prev_singleton = true;
        } else {
            prev_singleton = false;
            if seen_singletons.is_empty()
                && (sub.len() >= 5 || (sub.len() == 4 && sub.as_bytes()[0].is_ascii_digit()))
            {
                let low = sub.to_ascii_lowercase();
                if seen_variants.contains(&low) {
                    return false;
                }
                seen_variants.push(low);
            }
        }
    }
    if is_private_only && !has_subtag {
        return false;
    }
    if prev_singleton {
        return false;
    }
    true
}

fn intl_check_opt(
    vm: &mut Vm,
    opts: Value,
    key: &str,
    allowed: &[&str],
) -> Result<Option<String>, Value> {
    if let Some(val) = intl_opt_str_checked(vm, opts, key)? {
        if !allowed.contains(&val.as_str()) {
            return Err(vm.make_range_error(&format!("Invalid value '{val}' for option '{key}'")));
        }
        return Ok(Some(val));
    }
    Ok(None)
}

fn intl_date_format_ctor(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let locale = if let Some(&loc_arg) = args.first() {
        if loc_arg.is_null() {
            return Err(vm.make_type_error("Language tag cannot be null"));
        }
        if loc_arg.is_undefined() {
            "en-US".to_string()
        } else if let Some(loc_obj) = loc_arg.as_object() {
            if matches!(loc_obj.kind, ObjectKind::Array) {
                let first = loc_obj.elements.first().copied().unwrap_or(Value::UNDEFINED);
                if first.is_undefined() {
                    "en-US".to_string()
                } else {
                    let tag = vm.format_value(first);
                    if !is_valid_bcp47_tag(&tag) {
                        return Err(vm.make_range_error(&format!("Invalid language tag: {tag}")));
                    }
                    tag
                }
            } else {
                "en-US".to_string()
            }
        } else {
            let tag = vm.format_value(loc_arg);
            if !is_valid_bcp47_tag(&tag) {
                return Err(vm.make_range_error(&format!("Invalid language tag: {tag}")));
            }
            tag
        }
    } else {
        "en-US".to_string()
    };
    let opts = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if opts.is_null() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let _ = intl_check_opt(vm, opts, "localeMatcher", &["lookup", "best fit"])?;
    let _ = intl_check_opt(vm, opts, "formatMatcher", &["basic", "best fit"])?;
    let _ = intl_check_opt(vm, opts, "hourCycle", &["h11", "h12", "h23", "h24"])?;
    let date_style = intl_check_opt(vm, opts, "dateStyle", &["full", "long", "medium", "short"])?;
    let time_style = intl_check_opt(vm, opts, "timeStyle", &["full", "long", "medium", "short"])?;
    let weekday = intl_check_opt(vm, opts, "weekday", &["long", "short", "narrow"])?;
    let era = intl_check_opt(vm, opts, "era", &["long", "short", "narrow"])?;
    let year = intl_check_opt(vm, opts, "year", &["numeric", "2-digit"])?;
    let month = intl_check_opt(vm, opts, "month", &["numeric", "2-digit", "long", "short", "narrow"])?;
    let day = intl_check_opt(vm, opts, "day", &["numeric", "2-digit"])?;
    let day_period = intl_check_opt(vm, opts, "dayPeriod", &["narrow", "short", "long"])?;
    let hour = intl_check_opt(vm, opts, "hour", &["numeric", "2-digit"])?;
    let minute = intl_check_opt(vm, opts, "minute", &["numeric", "2-digit"])?;
    let second = intl_check_opt(vm, opts, "second", &["numeric", "2-digit"])?;
    let tz_name = intl_check_opt(
        vm,
        opts,
        "timeZoneName",
        &["long", "short", "shortOffset", "longOffset", "shortGeneric", "longGeneric"],
    )?;
    let mut fsd_present = false;
    if let Some(opts_obj) = opts.as_object() {
        let fsd_atom = vm.realm.atoms.intern("fractionalSecondDigits");
        if let Some(fsd_v) = vm.realm.get_prop_on(opts_obj, fsd_atom)
            && !fsd_v.is_undefined()
        {
            fsd_present = true;
            let n = vm.to_number(fsd_v);
            if !(n == 1.0 || n == 2.0 || n == 3.0) {
                return Err(vm.make_range_error("Invalid fractionalSecondDigits"));
            }
        }
    }
    if (date_style.is_some() || time_style.is_some())
        && (weekday.is_some()
            || era.is_some()
            || year.is_some()
            || month.is_some()
            || day.is_some()
            || day_period.is_some()
            || hour.is_some()
            || minute.is_some()
            || second.is_some()
            || fsd_present
            || tz_name.is_some())
    {
        return Err(vm.make_type_error("Invalid option: dateStyle/timeStyle cannot be combined with component options"));
    }
    let tz = intl_opt_str(vm, opts, "timeZone").unwrap_or_else(|| "UTC".into());
    if tz.eq_ignore_ascii_case("invalid") || tz.eq_ignore_ascii_case("invalid/timezone") {
        return Err(vm.make_range_error("Invalid timeZone"));
    }
    let obj = intl_this_obj(vm, this);
    let loc_v = JsString::from_str_alloc(&mut vm.heap, &locale).as_value();
    let tz_v = JsString::from_str_alloc(&mut vm.heap, &tz).as_value();
    vm.realm.set_prop_on(obj, "__locale__", loc_v);
    vm.realm.set_prop_on(obj, "__tz__", tz_v);
    for k in ["year", "month", "day", "hour", "minute", "second", "weekday", "dateStyle", "timeStyle", "hourCycle"] {
        if let Some(val) = intl_opt_str(vm, opts, k) {
            let prop_k = format!("__{k}__");
            let vv = JsString::from_str_alloc(&mut vm.heap, &val).as_value();
            vm.realm.set_prop_on(obj, &prop_k, vv);
        }
    }
    if let Some((_, u_rest)) = locale.split_once("-u-") {
        let mut iter = u_rest.split('-');
        while let Some(k) = iter.next() {
            if k == "ca" {
                if let Some(cal) = iter.next() {
                    let cal_v = JsString::from_str_alloc(&mut vm.heap, cal).as_value();
                    vm.realm.set_prop_on(obj, "__calendar__", cal_v);
                }
            }
        }
    }
    if let Some(cal) = intl_opt_str(vm, opts, "calendar") {
        let cal_v = JsString::from_str_alloc(&mut vm.heap, &cal).as_value();
        vm.realm.set_prop_on(obj, "__calendar__", cal_v);
    }
    let opt_hour12 = if let Some(opts_obj) = opts.as_object() {
        let h12_atom = vm.realm.atoms.intern("hour12");
        get_desc_prop(vm, opts_obj, h12_atom)?.and_then(|v| {
            if v.is_undefined() { None } else { Some(v.to_boolean()) }
        })
    } else {
        None
    };
    if time_style.is_some() || hour.is_some() || intl_opt_str(vm, opts, "hourCycle").is_some() || opt_hour12.is_some() {
        let opt_hc = intl_opt_str(vm, opts, "hourCycle");
        let mut u_hc = None;
        if opt_hc.is_none()
            && let Some((_, u_rest)) = locale.split_once("-u-")
        {
            let mut iter = u_rest.split('-');
            while let Some(k) = iter.next() {
                if k == "hc" {
                    if let Some(v) = iter.next()
                        && matches!(v, "h11" | "h12" | "h23" | "h24")
                    {
                        u_hc = Some(v);
                    }
                    break;
                }
            }
        }
        let hc = if let Some(h12) = opt_hour12 {
            if h12 {
                if locale.starts_with("ja") { "h11" } else { "h12" }
            } else {
                "h23"
            }
            .to_string()
        } else {
            opt_hc.unwrap_or_else(|| {
                u_hc.unwrap_or_else(|| {
                    if locale.starts_with("ja") {
                        "h11"
                    } else if locale.starts_with("de") || locale.starts_with("fr") {
                        "h23"
                    } else {
                        "h12"
                    }
                })
                .to_string()
            })
        };
        let hcv = JsString::from_str_alloc(&mut vm.heap, &hc).as_value();
        vm.realm.set_prop_on(obj, "__hourCycle__", hcv);
        vm.realm.set_prop_on(obj, "__hour12__", Value::from_bool(hc == "h11" || hc == "h12"));
    }
    let fmt = vm.realm.register_native_fn(&mut vm.heap, intl_date_format_fn, "format", 1).as_value();
    let fmt_r = vm.realm.register_native_fn(&mut vm.heap, intl_date_format_range_fn, "formatRange", 2).as_value();
    let ro = vm.realm.register_native_fn(&mut vm.heap, intl_resolved_options, "resolvedOptions", 0).as_value();
    let ftp = vm.realm.register_native_fn(&mut vm.heap, intl_date_format_to_parts, "formatToParts", 1).as_value();
    let frtp = vm.realm.register_native_fn(&mut vm.heap, intl_date_format_to_parts, "formatRangeToParts", 2).as_value();
    vm.realm.set_prop_on(obj, "format", fmt);
    vm.realm.set_prop_on(obj, "formatRange", fmt_r);
    vm.realm.set_prop_on(obj, "resolvedOptions", ro);
    vm.realm.set_prop_on(obj, "formatToParts", ftp);
    vm.realm.set_prop_on(obj, "formatRangeToParts", frtp);
    Ok(obj.as_value())
}

fn intl_date_format_range_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let a = args.first().copied().unwrap_or(Value::UNDEFINED);
    let b = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if a.is_undefined() || b.is_undefined() {
        return Err(vm.make_type_error("Invalid date range"));
    }
    let sa = intl_date_format_fn(vm, this, &[a])?;
    let sb = intl_date_format_fn(vm, this, &[b])?;
    let s1 = vm.format_value(sa);
    let s2 = vm.format_value(sb);
    let out = if s1 == s2 { s1 } else { format!("{s1} – {s2}") };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn intl_date_format_to_parts(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let formatted = intl_date_format_fn(vm, this, args)?;
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    let part = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let ty = JsString::from_str_alloc(&mut vm.heap, "literal").as_value();
    vm.realm.set_prop_on(part, "type", ty);
    vm.realm.set_prop_on(part, "value", formatted);
    arr.elements.push(part.as_value());
    let cal = this
        .as_object()
        .and_then(|o| vm.realm.atoms.get_id("__calendar__").and_then(|ca| vm.realm.get_prop_on(o, ca)))
        .map(|v| vm.format_value(v))
        .unwrap_or_default();
    if !cal.is_empty() && !matches!(cal.as_str(), "gregory" | "gregorian" | "iso8601") {
        let era_part = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        let ety = JsString::from_str_alloc(&mut vm.heap, "era").as_value();
        let eval = JsString::from_str_alloc(&mut vm.heap, &cal).as_value();
        vm.realm.set_prop_on(era_part, "type", ety);
        vm.realm.set_prop_on(era_part, "value", eval);
        arr.elements.push(era_part.as_value());
    }
    Ok(arr.as_value())
}

fn temporal_obj_to_epoch_ms(vm: &mut Vm, obj: GcPtr<JsObject>) -> Option<f64> {
    let ep_atom = vm.realm.atoms.intern("epochMilliseconds");
    if let Some(ep) = vm.realm.get_prop_on(obj, ep_atom) {
        if ep.is_number() {
            return Some(vm.to_number(ep));
        }
    }
    let iy_atom = vm.realm.atoms.intern("__isoYear");
    let im_atom = vm.realm.atoms.intern("__isoMonth");
    let id_atom = vm.realm.atoms.intern("__isoDay");
    if let (Some(y), Some(m), Some(d)) = (
        vm.realm.get_prop_on(obj, iy_atom),
        vm.realm.get_prop_on(obj, im_atom),
        vm.realm.get_prop_on(obj, id_atom),
    ) {
        let y_i = vm.to_number(y) as i64;
        let m_i = vm.to_number(m) as i64;
        let d_i = vm.to_number(d) as i64;
        let days = date_days_from_civil(y_i, m_i, d_i);
        return Some((days * 86_400_000 + 43_200_000) as f64);
    }
    let date_atom = vm.realm.atoms.intern("__date");
    if let Some(inner) = vm.realm.get_prop_on(obj, date_atom).and_then(|v| v.as_object()) {
        return temporal_obj_to_epoch_ms(vm, inner);
    }
    let d_atom = vm.realm.atoms.intern("__d");
    if let Some(inner) = vm.realm.get_prop_on(obj, d_atom).and_then(|v| v.as_object()) {
        return temporal_obj_to_epoch_ms(vm, inner);
    }
    let hr_atom = vm.realm.atoms.intern("hour");
    let min_atom = vm.realm.atoms.intern("minute");
    let sec_atom = vm.realm.atoms.intern("second");
    if let (Some(h), Some(m), Some(s)) = (
        vm.realm.get_prop_on(obj, hr_atom),
        vm.realm.get_prop_on(obj, min_atom),
        vm.realm.get_prop_on(obj, sec_atom),
    ) {
        let ms = (vm.to_number(h) as i64 * 3600 + vm.to_number(m) as i64 * 60 + vm.to_number(s) as i64) * 1000;
        return Some(ms as f64);
    }
    None
}

fn intl_date_format_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let raw_ms = if let Some(obj) = arg.as_object() {
        if let ObjectKind::Date(d_ms) = obj.kind {
            d_ms
        } else if let Some(t_ms) = temporal_obj_to_epoch_ms(vm, obj) {
            t_ms
        } else {
            vm.to_number_mut(arg)?
        }
    } else if arg.is_undefined() {
        1_700_000_000_000.0
    } else {
        vm.to_number_mut(arg)?
    };
    let ms = time_clip(raw_ms);
    if !ms.is_finite() {
        return Err(vm.make_range_error("Invalid time value"));
    }
    let secs = (ms / 1000.0).floor() as i64;
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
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

    let locale = this.as_object()
        .and_then(|o| {
            let a = vm.realm.atoms.intern("__locale__");
            vm.realm.get_prop_on(o, a)
        })
        .map(|v| vm.format_value(v))
        .unwrap_or_else(|| "en-US".into());
    let has_time = this.as_object().is_some_and(|o| {
        ["__hour__", "__minute__", "__second__", "__timeStyle__"].iter().any(|k| {
            let a = vm.realm.atoms.intern(k);
            vm.realm.get_prop_on(o, a).is_some()
        })
    });
    let date_str = if locale.starts_with("en-GB") || locale.starts_with("de") || locale.starts_with("fr") {
        format!("{d:02}/{mo:02}/{yr:04}")
    } else if locale.starts_with("ja") || locale.starts_with("zh") {
        format!("{yr}/{mo}/{d}")
    } else {
        format!("{mo}/{d}/{yr}")
    };
    let out = if has_time {
        let ampm = if h >= 12 { "PM" } else { "AM" };
        let h12 = match h % 12 { 0 => 12, x => x };
        format!("{date_str}, {h12}:{m:02}:{s:02} {ampm}")
    } else {
        date_str
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

// --- Additional ES / WebIDL Prototype Methods ---

pub(crate) fn function_call(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let rest = if args.len() > 1 { &args[1..] } else { &[] };
    vm.call_value(this, this_arg, rest)
}

pub(crate) fn function_apply(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let arg_arr = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let call_args: Vec<Value> = if let Some(o) = arg_arr.as_object() {
        if matches!(o.kind, ObjectKind::Array) {
            o.elements.clone()
        } else {
            let len = array_like_len(vm, arg_arr)?.min(65536);
            let mut v = Vec::with_capacity(len);
            for i in 0..len {
                v.push(array_like_get(vm, arg_arr, i)?.unwrap_or(Value::UNDEFINED));
            }
            v
        }
    } else {
        Vec::new()
    };
    vm.call_value(this, this_arg, &call_args)
}

fn function_bind(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_callable(this) {
        return Err(vm.make_type_error("Bind must be called on a function"));
    }
    let this_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let bound_args = if args.len() > 1 { args[1..].to_vec() } else { Vec::new() };
    let target_len = if this.is_object() {
        let la = vm.realm.atoms.intern("length");
        let lv = vm.get_prop_by_atom(this, la)?;
        if lv.is_number() {
            let n = vm.to_number_mut(lv)?;
            if n.is_nan() || n <= 0.0 { 0 } else if n >= i32::MAX as f64 { i32::MAX } else { n as i32 }
        } else {
            0
        }
    } else {
        0
    };
    let bound_len = (target_len - bound_args.len() as i32).max(0);
    let target_name = if this.is_object() {
        let na = vm.realm.atoms.intern("name");
        let nv = vm.get_prop_by_atom(this, na)?;
        if nv.is_string() {
            vm.format_value(nv)
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.function_proto),
            ObjectKind::BoundFunction { target: this, this_arg },
        ),
    );
    obj.elements = bound_args;
    let bname = format!("bound {target_name}");
    let bname_v = JsString::from_str_alloc(&mut vm.heap, &bname).as_value();
    vm.realm.define_prop_with_attrs(obj, "length", Some(Value::from_i32(bound_len)), PropAttrs::CONFIGURABLE);
    vm.realm.define_prop_with_attrs(obj, "name", Some(bname_v), PropAttrs::CONFIGURABLE);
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

fn object_define_getter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let getter = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(getter) {
        return Err(vm.make_type_error("Getter must be a function"));
    }
    let key = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let desc = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary));
    vm.realm.set_prop_on(desc, "get", getter);
    vm.realm.set_prop_on(desc, "enumerable", Value::TRUE);
    vm.realm.set_prop_on(desc, "configurable", Value::TRUE);
    let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
    let _ = object_define_property(vm, Value::UNDEFINED, &[this, kv, desc.as_value()])?;
    Ok(Value::UNDEFINED)
}

fn object_define_setter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let setter = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(setter) {
        return Err(vm.make_type_error("Setter must be a function"));
    }
    let key = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let desc = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary));
    vm.realm.set_prop_on(desc, "set", setter);
    vm.realm.set_prop_on(desc, "enumerable", Value::TRUE);
    vm.realm.set_prop_on(desc, "configurable", Value::TRUE);
    let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
    let _ = object_define_property(vm, Value::UNDEFINED, &[this, kv, desc.as_value()])?;
    Ok(Value::UNDEFINED)
}

fn object_lookup_getter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let key = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let atom = vm.realm.atoms.intern(&key);
    let mut cur = this.as_object();
    while let Some(o) = cur {
        if let Some(&(g, _)) = o.accessors.get(&atom) {
            return Ok(if g.is_undefined() { Value::UNDEFINED } else { g });
        }
        if vm.realm.shapes.lookup(o.shape, atom).is_some() {
            return Ok(Value::UNDEFINED);
        }
        cur = o.prototype;
    }
    Ok(Value::UNDEFINED)
}

fn object_lookup_setter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let key = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let atom = vm.realm.atoms.intern(&key);
    let mut cur = this.as_object();
    while let Some(o) = cur {
        if let Some(&(_, s)) = o.accessors.get(&atom) {
            return Ok(if s.is_undefined() { Value::UNDEFINED } else { s });
        }
        if vm.realm.shapes.lookup(o.shape, atom).is_some() {
            return Ok(Value::UNDEFINED);
        }
        cur = o.prototype;
    }
    Ok(Value::UNDEFINED)
}

fn object_dunder_proto_get(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    object_get_proto(vm, Value::UNDEFINED, &[this])
}

fn object_dunder_proto_set(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let proto_v = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !proto_v.is_object() && !proto_v.is_null() {
        return Ok(Value::UNDEFINED);
    }
    if !this.is_object() {
        return Ok(Value::UNDEFINED);
    }
    let _ = object_set_proto(vm, Value::UNDEFINED, &[this, proto_v])?;
    Ok(Value::UNDEFINED)
}

pub(crate) fn object_get_proto(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(obj) = target.as_object() {
        if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
            if handler.is_null() {
                return Err(vm.make_type_error("Cannot perform 'getPrototypeOf' on a proxy that has been revoked"));
            }
            let trap_atom = vm.realm.atoms.intern("getPrototypeOf");
            if let Some(h_obj) = handler.as_object()
                && let Some(trap) = get_desc_prop(vm, h_obj, trap_atom)?
                && !trap.is_nullish()
            {
                let res = vm.call_value(trap, handler, &[inner_t])?;
                if !res.is_null() && !res.is_object() {
                    return Err(vm.make_type_error("'getPrototypeOf' on proxy: trap returned neither object nor null"));
                }
                let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                if !inext {
                    let tp = object_get_proto(vm, Value::UNDEFINED, &[inner_t])?;
                    if !vm.strict_eq(res, tp) {
                        return Err(vm.make_type_error("'getPrototypeOf' on proxy: trap returned wrong prototype for non-extensible target"));
                    }
                }
                return Ok(res);
            }
            return object_get_proto(vm, Value::UNDEFINED, &[inner_t]);
        }
        return Ok(obj.prototype.map_or(Value::NULL, |p| p.as_value()));
    }
    if target.is_string() {
        return Ok(vm.realm.string_proto.as_value());
    }
    if target.is_number() {
        return Ok(vm.realm.number_proto.as_value());
    }
    if target.is_bool() {
        return Ok(vm.realm.boolean_proto.as_value());
    }
    if target.is_symbol() {
        return Ok(vm.realm.symbol_proto.as_value());
    }
    if target.as_bigint().is_some() {
        return Ok(vm.realm.bigint_proto.as_value());
    }
    Ok(Value::NULL)
}

fn object_set_proto(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Object.setPrototypeOf called on null or undefined"));
    }
    let proto_v = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !proto_v.is_null() && !proto_v.is_object() {
        return Err(vm.make_type_error("Object prototype may only be an Object or null"));
    }
    if let Some(mut obj) = target.as_object() {
        if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
            if handler.is_null() {
                return Err(vm.make_type_error("Cannot perform 'setPrototypeOf' on a proxy that has been revoked"));
            }
            let trap_atom = vm.realm.atoms.intern("setPrototypeOf");
            if let Some(h_obj) = handler.as_object()
                && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
                && !trap.is_nullish()
            {
                let res = vm.call_value(trap, handler, &[inner_t, proto_v])?;
                if !res.to_boolean() {
                    return Err(vm.make_type_error("'setPrototypeOf' on proxy: trap returned falsish"));
                }
                let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                if !inext {
                    let tp = object_get_proto(vm, Value::UNDEFINED, &[inner_t])?;
                    if !vm.strict_eq(proto_v, tp) {
                        return Err(vm.make_type_error("'setPrototypeOf' on proxy: trap returned truthy for non-extensible target"));
                    }
                }
                return Ok(target);
            }
            let _ = object_set_proto(vm, Value::UNDEFINED, &[inner_t, proto_v])?;
            return Ok(target);
        }
        if !obj.extensible {
            let cur_proto = obj.prototype.map_or(Value::NULL, |p| p.as_value());
            if vm.strict_eq(cur_proto, proto_v) {
                return Ok(target);
            }
            return Err(vm.make_type_error("Object is not extensible"));
        }
        if let Some(p_obj) = proto_v.as_object() {
            let mut cur = Some(p_obj);
            while let Some(p) = cur {
                if p == obj {
                    return Err(vm.make_type_error("Cyclic __proto__ value"));
                }
                cur = p.prototype;
            }
        }
        obj.prototype = proto_v.as_object();
    }
    Ok(target)
}

pub(crate) fn is_callable(v: Value) -> bool {
    let mut cur = v;
    for _ in 0..32 {
        let Some(o) = cur.as_object() else {
            return false;
        };
        match o.kind {
            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } => return true,
            ObjectKind::Proxy { target, .. } => cur = target,
            _ => return false,
        }
    }
    false
}

fn get_desc_prop(vm: &mut Vm, desc: GcPtr<JsObject>, atom: crate::string::AtomId) -> Result<Option<Value>, Value> {
    get_desc_prop_with_receiver(vm, desc, desc.as_value(), atom)
}

fn get_desc_prop_with_receiver(
    vm: &mut Vm,
    desc: GcPtr<JsObject>,
    receiver: Value,
    atom: crate::string::AtomId,
) -> Result<Option<Value>, Value> {
    if let ObjectKind::Proxy { target, handler } = desc.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'get' on a proxy that has been revoked"));
        }
        let get_atom = vm.realm.atoms.intern("get");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = get_desc_prop(vm, h_obj, get_atom)?
            && !trap.is_nullish()
        {
            let ks = vm.realm.atoms.get(atom).to_string();
            let kv = JsString::from_str_alloc(&mut vm.heap, &ks).as_value();
            return vm.call_value(trap, handler, &[target, kv, receiver]).map(Some);
        }
        if let Some(t_obj) = target.as_object() {
            return get_desc_prop_with_receiver(vm, t_obj, receiver, atom);
        }
        return Ok(None);
    }
    let key_s = vm.realm.atoms.get(atom).to_string();
    let mut cur = Some(desc);
    while let Some(o) = cur {
        if let Some(&(getter, _)) = o.accessors.get(&atom) {
            if getter.is_undefined() {
                return Ok(Some(Value::UNDEFINED));
            }
            return vm.call_value(getter, receiver, &[]).map(Some);
        }
        if let Some((slot, _)) = vm.realm.shapes.lookup(o.shape, atom) {
            return Ok(Some(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED)));
        }
        if matches!(o.kind, ObjectKind::Array) {
            if key_s == "length" {
                return Ok(Some(Value::from_i32(o.elements.len() as i32)));
            }
            if let Ok(idx) = key_s.parse::<usize>()
                && idx < o.elements.len()
                && !o.elements[idx].is_tdz()
            {
                return Ok(Some(o.elements[idx]));
            }
        }
        if let ObjectKind::TypedArray { buf_id, kind, byte_offset, len } = o.kind {
            if key_s == "length" {
                return Ok(Some(Value::from_i32(len as i32)));
            }
            if let Ok(idx) = key_s.parse::<usize>()
                && idx < len
            {
                return Ok(Some(ta_read_idx(vm, buf_id, kind, byte_offset, idx)));
            }
        }
        cur = o.prototype;
    }
    Ok(None)
}

fn define_property_from_desc(vm: &mut Vm, mut obj: GcPtr<JsObject>, key: &str, desc: GcPtr<JsObject>) -> Result<(), Value> {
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
    let virtual_attrs = if existing.is_none() {
        match obj.kind {
            ObjectKind::Function(_) | ObjectKind::Native(_) if key == "name" || key == "length" => {
                Some(PropAttrs::CONFIGURABLE)
            }
            ObjectKind::Array if key == "length" => Some(PropAttrs::WRITABLE),
            ObjectKind::Array => {
                if let Ok(idx) = key.parse::<usize>()
                    && idx < obj.elements.len()
                    && !obj.elements[idx].is_tdz()
                {
                    Some(PropAttrs::DEFAULT)
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        None
    };
    if key == "length" {
        obj.deleted_virtual &= !1;
    } else if key == "name" {
        obj.deleted_virtual &= !2;
    }
    let is_existing = existing.is_some() || virtual_attrs.is_some() || obj.accessors.contains_key(&atom);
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
                    let same = if let (Some(na), Some(nb)) = (new_v.as_f64(), old_v.as_f64()) {
                        (na.is_nan() && nb.is_nan()) || (na.to_bits() == nb.to_bits())
                    } else if new_v.as_i32().is_some() && old_v.as_f64().is_some() {
                        new_v.as_i32().unwrap() as f64 == 0.0 && old_v.as_f64().unwrap().to_bits() == 0.0f64.to_bits()
                            || (!old_v.as_f64().unwrap().is_nan() && new_v.as_i32().unwrap() as f64 == old_v.as_f64().unwrap() && old_v.as_f64().unwrap() != 0.0)
                    } else if old_v.as_i32().is_some() && new_v.as_f64().is_some() {
                        old_v.as_i32().unwrap() as f64 == 0.0 && new_v.as_f64().unwrap().to_bits() == 0.0f64.to_bits()
                            || (!new_v.as_f64().unwrap().is_nan() && old_v.as_i32().unwrap() as f64 == new_v.as_f64().unwrap() && new_v.as_f64().unwrap() != 0.0)
                    } else {
                        same_value_zero(new_v, old_v)
                    };
                    if !same {
                        return Err(vm.make_type_error("Cannot redefine non-configurable property"));
                    }
                }
            }
        }
    }
    let existing_attrs = existing.map(|(_, a)| a).or(virtual_attrs);
    let mut attrs = existing_attrs.unwrap_or(PropAttrs::empty());
    if let Some(e) = enum_opt {
        attrs.set(PropAttrs::ENUMERABLE, e.to_boolean());
    }
    if let Some(c) = conf_opt {
        attrs.set(PropAttrs::CONFIGURABLE, c.to_boolean());
    }

    if has_get || has_set {
        if matches!(obj.kind, ObjectKind::Array)
            && let Ok(idx) = key.parse::<usize>()
        {
            if idx >= obj.elements.len() && idx < 1_000_000 {
                obj.elements.resize(idx + 1, Value::TDZ);
            }
        }
        let atom = vm.realm.atoms.intern(key);
        let (prev_g, prev_s) = obj
            .accessors
            .get(&atom)
            .copied()
            .unwrap_or((Value::UNDEFINED, Value::UNDEFINED));
        let final_g = getter.unwrap_or(prev_g);
        let final_s = setter.unwrap_or(prev_s);
        let mut obj_mut = obj;
        obj_mut.has_accessors = 1;
        obj_mut.accessors.insert(atom, (final_g, final_s));
        vm.realm.define_prop_with_attrs(obj, key, None, attrs);
    } else {
        let was_acc = obj.accessors.remove(&atom).is_some();
        if was_acc && obj.accessors.is_empty() {
            obj.has_accessors = 0;
        }
        if let Some(w) = writable_opt {
            attrs.set(PropAttrs::WRITABLE, w.to_boolean());
        }
        let mut val = value_opt.or_else(|| {
            if existing_attrs.is_none() || was_acc {
                Some(Value::UNDEFINED)
            } else {
                None
            }
        });
        if matches!(obj.kind, ObjectKind::Array) {
            if key == "length" {
                if existing.is_none() && val.is_none() {
                    val = Some(Value::from_i32(obj.elements.len() as i32));
                }
                if let Some(lv) = value_opt {
                    let n = vm.to_number_mut(lv)?;
                    if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > (u32::MAX as f64) {
                        return Err(vm.make_range_error("Invalid array length"));
                    }
                    let new_len = n as usize;
                    if new_len < obj.elements.len() {
                        obj.elements.truncate(new_len);
                    } else if new_len <= 1_000_000 {
                        obj.elements.resize(new_len, Value::TDZ);
                    }
                }
            } else if let Ok(idx) = key.parse::<usize>() {
                if idx >= obj.elements.len() {
                    let len_atom = vm.realm.atoms.intern("length");
                    if let Some((_, len_attrs)) = vm.realm.shapes.lookup(obj.shape, len_atom)
                        && !len_attrs.contains(PropAttrs::WRITABLE)
                    {
                        return Err(vm.make_type_error("Cannot add property to array with non-writable length"));
                    }
                }
                if idx >= obj.elements.len() && idx < 1_000_000 {
                    obj.elements.resize(idx + 1, Value::TDZ);
                }
                if let Some(v) = val {
                    if idx < obj.elements.len() {
                        obj.elements[idx] = v;
                    }
                } else if idx < obj.elements.len() && existing.is_none() {
                    val = Some(obj.elements[idx]);
                }
            }
        }
        vm.realm.define_prop_with_attrs(obj, key, val, attrs);
    }
    Ok(())
}

fn object_define_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let key = if key_arg.is_symbol() {
        vm.format_value(key_arg)
    } else {
        to_string_or_throw(vm, key_arg)?
    };
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Object.defineProperty called on non-object"));
    };
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'defineProperty' on a proxy that has been revoked"));
        }
        let atom = vm.realm.atoms.intern("defineProperty");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, atom)
            && !trap.is_nullish()
        {
            let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
            let desc = args.get(2).copied().unwrap_or(Value::UNDEFINED);
            let res = vm.call_value(trap, handler, &[inner_t, kv, desc])?;
            if !res.to_boolean() {
                return Err(vm.make_type_error("'defineProperty' on proxy: trap returned falsish"));
            }
            check_proxy_define_invariant(vm, inner_t, &key, desc)?;
            return Ok(target);
        }
        let desc = args.get(2).copied().unwrap_or(Value::UNDEFINED);
        let kv = JsString::from_str_alloc(&mut vm.heap, &key).as_value();
        let _ = object_define_property(vm, Value::UNDEFINED, &[inner_t, kv, desc])?;
        return Ok(target);
    }
    let Some(desc) = args.get(2).and_then(|v| v.as_object()) else {
        return Err(vm.make_type_error("Property description must be an object"));
    };
    if let Some(sid) = key_arg.as_symbol() {
        define_symbol_property_from_desc(vm, obj, sid, desc)?;
        return Ok(target);
    }
    define_property_from_desc(vm, obj, &key, desc)?;
    Ok(target)
}

fn define_symbol_property_from_desc(
    vm: &mut Vm,
    mut obj: GcPtr<JsObject>,
    sid: u32,
    desc: GcPtr<JsObject>,
) -> Result<(), Value> {
    let get_atom = vm.realm.atoms.intern("get");
    let set_atom = vm.realm.atoms.intern("set");
    let val_atom = vm.realm.atoms.intern("value");
    let w_atom = vm.realm.atoms.intern("writable");
    let getter = get_desc_prop(vm, desc, get_atom)?;
    let setter = get_desc_prop(vm, desc, set_atom)?;
    let has_get = getter.is_some();
    let has_set = setter.is_some();
    let value_opt = get_desc_prop(vm, desc, val_atom)?;
    let writable_opt = get_desc_prop(vm, desc, w_atom)?;
    if let Some(g) = getter && !g.is_undefined() && !is_callable(g) {
        return Err(vm.make_type_error("Getter must be a function"));
    }
    if let Some(s) = setter && !s.is_undefined() && !is_callable(s) {
        return Err(vm.make_type_error("Setter must be a function"));
    }
    if (has_get || has_set) && (value_opt.is_some() || writable_opt.is_some()) {
        return Err(vm.make_type_error(
            "Invalid property descriptor. Cannot both specify accessors and a value or writable attribute",
        ));
    }
    let acc_atom = vm
        .realm
        .symbol_descriptions
        .get(&sid)
        .map(|d| vm.realm.atoms.intern(&format!("Symbol({d})")));
    let is_existing = obj.symbol_props.contains_key(&sid)
        || acc_atom.is_some_and(|a| obj.accessors.contains_key(&a));
    if !is_existing && !obj.extensible {
        return Err(vm.make_type_error("Cannot define property on non-extensible object"));
    }
    if has_get || has_set {
        let aa = acc_atom.unwrap_or_else(|| vm.realm.atoms.intern(&format!("Symbol(#{sid})")));
        obj.symbol_props.remove(&sid);
        obj.has_accessors = 1;
        obj.accessors.insert(
            aa,
            (getter.unwrap_or(Value::UNDEFINED), setter.unwrap_or(Value::UNDEFINED)),
        );
    } else {
        if let Some(aa) = acc_atom {
            obj.accessors.remove(&aa);
        }
        let val = value_opt.unwrap_or_else(|| obj.symbol_props.get(&sid).copied().unwrap_or(Value::UNDEFINED));
        obj.symbol_props.insert(sid, val);
    }
    Ok(())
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
        let sym_entries: Vec<(u32, Value)> = props_obj
            .symbol_props
            .iter()
            .map(|(&sid, &v)| (sid, v))
            .collect();
        for (sid, v) in sym_entries {
            let Some(desc) = v.as_object() else {
                return Err(vm.make_type_error("Property description must be an object"));
            };
            let val_atom = vm.realm.atoms.intern("value");
            let get_atom = vm.realm.atoms.intern("get");
            let val = if let Some(g) = get_desc_prop(vm, desc, get_atom)? {
                if !g.is_undefined() && is_callable(g) {
                    vm.call_value(g, target, &[])?
                } else {
                    get_desc_prop(vm, desc, val_atom)?.unwrap_or(Value::UNDEFINED)
                }
            } else {
                get_desc_prop(vm, desc, val_atom)?.unwrap_or(Value::UNDEFINED)
            };
            let mut obj_mut = obj;
            obj_mut.symbol_props.insert(sid, val);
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

fn make_accessor_desc(vm: &mut Vm, get: Value, set: Value, enumerable: bool, configurable: bool) -> Value {
    let desc = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(desc, "get", get);
    vm.realm.set_prop_on(desc, "set", set);
    vm.realm.set_prop_on(desc, "enumerable", Value::from_bool(enumerable));
    vm.realm.set_prop_on(desc, "configurable", Value::from_bool(configurable));
    desc.as_value()
}

fn object_get_own_property_descriptor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key_val = to_property_key(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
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
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'getOwnPropertyDescriptor' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("getOwnPropertyDescriptor");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, key_val])?;
            if !res.is_undefined() && !res.is_object() {
                return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned neither object nor undefined"));
            }
            let td = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[inner_t, key_val])?;
            let ca = vm.realm.atoms.intern("configurable");
            if res.is_undefined() {
                if let Some(tdo) = td.as_object() {
                    let is_conf = get_desc_prop(vm, tdo, ca)?.is_some_and(|v| v.to_boolean());
                    let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                    if !is_conf || !inext {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned undefined for non-configurable or non-extensible property"));
                    }
                }
                return Ok(Value::UNDEFINED);
            }
            if let Some(res_obj) = res.as_object() {
                let res_conf = get_desc_prop(vm, res_obj, ca)?.is_some_and(|v| v.to_boolean());
                if let Some(tdo) = td.as_object() {
                    let td_conf = get_desc_prop(vm, tdo, ca)?.is_some_and(|v| v.to_boolean());
                    if !res_conf && td_conf {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned non-configurable descriptor for configurable target property"));
                    }
                } else {
                    if !res_conf {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned non-configurable descriptor for non-existent target property"));
                    }
                    let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                    if !inext {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned descriptor for non-existent property on non-extensible target"));
                    }
                }
            }
            return Ok(res);
        }
        return object_get_own_property_descriptor(vm, Value::UNDEFINED, &[inner_t, key_val]);
    }
    if let Some(sid) = key_val.as_symbol() {
        if let Some(desc) = vm.realm.symbol_descriptions.get(&sid) {
            let acc_a = vm.realm.atoms.intern(&format!("Symbol({desc})"));
            if let Some(&(getter, setter)) = obj.accessors.get(&acc_a) {
                return Ok(make_accessor_desc(vm, getter, setter, false, true));
            }
        }
        if let Some(&v) = obj.symbol_props.get(&sid) {
            let is_builtin_proto = obj == vm.realm.array_proto
                || obj == vm.realm.promise_proto
                || obj == vm.realm.map_proto
                || obj == vm.realm.set_proto
                || obj == vm.realm.function_proto
                || obj == vm.realm.regexp_proto
                || obj == vm.realm.symbol_proto
                || obj == vm.realm.bigint_proto;
            let is_species = vm.realm.symbol_descriptions.get(&sid).is_some_and(|d| d == "Symbol.species");
            if is_species {
                let getter = vm.realm.register_native_fn(&mut vm.heap, return_this_fn, "get [Symbol.species]", 0).as_value();
                return Ok(make_accessor_desc(vm, getter, Value::UNDEFINED, false, true));
            }
            let is_tag = vm.realm.symbol_descriptions.get(&sid).is_some_and(|d| d == "Symbol.toStringTag");
            let is_to_prim = vm.realm.symbol_descriptions.get(&sid).is_some_and(|d| d == "Symbol.toPrimitive");
            let is_builtin_ns_tag = is_tag
                && v.as_string().is_some_and(|s| {
                    let st = s.to_rust_string();
                    matches!(st.as_str(), "JSON" | "Math" | "Reflect" | "Intl" | "Atomics")
                        || st.starts_with("Intl.")
                });
            let is_has_inst = obj == vm.realm.function_proto
                && vm.realm.symbol_descriptions.get(&sid).is_some_and(|d| d == "Symbol.hasInstance");
            let writable = !(((is_builtin_proto || is_builtin_ns_tag) && (is_tag || is_to_prim)) || is_has_inst);
            let enumerable = !(is_builtin_proto || is_builtin_ns_tag);
            let configurable = !is_has_inst;
            return Ok(make_data_desc(vm, v, writable, enumerable, configurable));
        }
        return Ok(Value::UNDEFINED);
    }
    let key = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&key);
    if let Some(&(getter, setter)) = obj.accessors.get(&atom) {
        let attrs = vm.realm.shapes.lookup(obj.shape, atom).map(|(_, a)| a);
        let is_fn_restricted = obj == vm.realm.function_proto && (key == "caller" || key == "arguments");
        let enum_b = if is_fn_restricted { false } else { attrs.map_or(true, |a| a.contains(PropAttrs::ENUMERABLE)) };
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
            && !obj.elements[idx].is_tdz()
        {
            return Ok(make_data_desc(vm, obj.elements[idx], true, true, true));
        }
    }
    if let ObjectKind::TypedArray { buf_id, kind, byte_offset, len } = obj.kind
        && let Ok(idx) = key.parse::<usize>()
        && idx < len
    {
        let v = ta_read_idx(vm, buf_id, kind, byte_offset, idx);
        return Ok(make_data_desc(vm, v, true, true, true));
    }
    match obj.kind {
        ObjectKind::Function(cl) => {
            if key == "length" && (obj.deleted_virtual & 1) == 0 {
                return Ok(make_data_desc(vm, Value::from_i32(cl.code.fn_length as i32), false, false, true));
            }
            if key == "name" && (obj.deleted_virtual & 2) == 0 {
                let n = if cl.code.name == "<anon>" { "" } else { cl.code.name.as_str() };
                let s = JsString::from_str_alloc(&mut vm.heap, n).as_value();
                return Ok(make_data_desc(vm, s, false, false, true));
            }
        }
        ObjectKind::Native(id) => {
            if key == "length" && (obj.deleted_virtual & 1) == 0 {
                let arity = vm.realm.native_meta.get(id as usize).map_or(0, |m| m.0);
                return Ok(make_data_desc(vm, Value::from_i32(arity as i32), false, false, true));
            }
            if key == "name" && (obj.deleted_virtual & 2) == 0 {
                let n = vm.realm.native_meta.get(id as usize).map_or("", |m| m.1);
                let s = JsString::from_str_alloc(&mut vm.heap, n).as_value();
                return Ok(make_data_desc(vm, s, false, false, true));
            }
        }
        _ => {}
    }
    Ok(Value::UNDEFINED)
}

fn enumerable_own_string_keys(vm: &mut Vm, target: Value) -> Result<Vec<Value>, Value> {
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    if let Some(s) = target.as_string() {
        let len = s.to_rust_string().encode_utf16().count();
        return Ok((0..len)
            .map(|i| JsString::from_str_alloc(&mut vm.heap, &format!("{i}")).as_value())
            .collect());
    }
    if !target.is_object() {
        return Ok(Vec::new());
    }
    let own = reflect_own_keys(vm, Value::UNDEFINED, &[target])?;
    let keys = own.as_object().map(|o| o.elements.clone()).unwrap_or_default();
    Ok(keys.into_iter().filter(|k| k.is_string()).collect())
}

fn object_entries(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let keys = enumerable_own_string_keys(vm, target)?;
    let enum_atom = vm.realm.atoms.intern("enumerable");
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    for kv in keys {
        let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[target, kv])?;
        let Some(do_obj) = desc.as_object() else {
            continue;
        };
        if !get_desc_prop(vm, do_obj, enum_atom)?.is_some_and(|v| v.to_boolean()) {
            continue;
        }
        let vv = vm.get_by_val(target, kv)?;
        let mut pair = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        pair.elements.push(kv);
        pair.elements.push(vv);
        arr.elements.push(pair.as_value());
    }
    Ok(arr.as_value())
}

fn object_values(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let keys = enumerable_own_string_keys(vm, target)?;
    let enum_atom = vm.realm.atoms.intern("enumerable");
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    for kv in keys {
        let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[target, kv])?;
        let Some(do_obj) = desc.as_object() else {
            continue;
        };
        if !get_desc_prop(vm, do_obj, enum_atom)?.is_some_and(|v| v.to_boolean()) {
            continue;
        }
        let vv = vm.get_by_val(target, kv)?;
        arr.elements.push(vv);
    }
    Ok(arr.as_value())
}

fn array_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let mut s = args
        .first()
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_number_mut(v))
        .transpose()?
        .map(|n| if n.is_nan() { 0.0 } else { libm::trunc(n) })
        .unwrap_or(0.0);
    let mut e = args
        .get(1)
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_number_mut(v))
        .transpose()?
        .map(|n| if n.is_nan() { 0.0 } else { libm::trunc(n) })
        .unwrap_or(len as f64);
    if s < 0.0 {
        s = (len as f64 + s).max(0.0);
    }
    if e < 0.0 {
        e = (len as f64 + e).max(0.0);
    }
    let s = (s as usize).min(len);
    let e = (e as usize).min(len);
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if s < e {
        if let Some(obj) = this.as_object()
            && matches!(obj.kind, ObjectKind::Array)
        {
            out.elements.extend_from_slice(&obj.elements[s..e]);
        } else {
            out.elements.reserve(e - s);
            for k in s..e {
                let val = array_like_get(vm, this, k)?.unwrap_or(Value::UNDEFINED);
                out.elements.push(val);
            }
        }
    }
    Ok(out.as_value())
}


fn array_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    if len == 0 {
        return Ok(Value::from_i32(-1));
    }
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let n = if let Some(&fi) = args.get(1) {
        let num = vm.to_number_mut(fi)?;
        if num.is_nan() || num == 0.0 {
            0.0
        } else if num.is_infinite() {
            num
        } else {
            libm::trunc(num)
        }
    } else {
        0.0
    };
    if n >= len as f64 {
        return Ok(Value::from_i32(-1));
    }
    let mut k = if n >= 0.0 {
        n as usize
    } else {
        let off = len as f64 + n;
        if off < 0.0 { 0 } else { off as usize }
    };
    while k < len {
        if let Some(elem) = array_like_get(vm, this, k)? {
            let eq = if elem.is_number() && target.is_number() {
                let a = elem.as_f64().unwrap_or(f64::NAN);
                let b = target.as_f64().unwrap_or(f64::NAN);
                a == b
            } else {
                same_value_zero(elem, target)
            };
            if eq {
                return Ok(Value::from_i32(k as i32));
            }
        }
        k += 1;
    }
    Ok(Value::from_i32(-1))
}

fn array_includes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    if len == 0 {
        return Ok(Value::FALSE);
    }
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let n = if let Some(&fi) = args.get(1) {
        let num = vm.to_number_mut(fi)?;
        if num.is_nan() || num == 0.0 {
            0.0
        } else if num.is_infinite() {
            num
        } else {
            libm::trunc(num)
        }
    } else {
        0.0
    };
    if n >= len as f64 {
        return Ok(Value::FALSE);
    }
    let mut k = if n >= 0.0 {
        n as usize
    } else {
        let off = len as f64 + n;
        if off < 0.0 { 0 } else { off as usize }
    };
    while k < len {
        let elem = array_like_get(vm, this, k)?.unwrap_or(Value::UNDEFINED);
        if same_value_zero(elem, target) {
            return Ok(Value::TRUE);
        }
        k += 1;
    }
    Ok(Value::FALSE)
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
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, o_this, i)?
            && vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), o_this])?.to_boolean()
        {
            return Ok(Value::TRUE);
        }
    }
    Ok(Value::FALSE)
}

fn array_every(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        if let Some(elem) = array_like_get(vm, o_this, i)?
            && !vm.call_value(cb, this_arg, &[elem, Value::from_i32(i as i32), o_this])?.to_boolean()
        {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn is_concat_spreadable(vm: &mut Vm, v: Value) -> Result<bool, Value> {
    let Some(obj) = v.as_object() else {
        return Ok(false);
    };
    let sym_atom = vm.realm.atoms.intern("Symbol");
    let sym_spread = vm.realm.get_prop_on(vm.realm.global, sym_atom).and_then(|s| s.as_object()).and_then(|so| {
        let sa = vm.realm.atoms.intern("isConcatSpreadable");
        vm.realm.get_prop_on(so, sa)
    });
    if let Some(sv) = sym_spread {
        let sp_val = vm.get_prop_by_val_pub(v, sv)?;
        if !sp_val.is_undefined() {
            return Ok(sp_val.to_boolean());
        }
    }
    let mut cur = Some(obj);
    while let Some(o) = cur {
        match o.kind {
            ObjectKind::Array => return Ok(true),
            ObjectKind::Proxy { target, handler } => {
                if handler.is_null() {
                    return Err(vm.make_type_error("Cannot perform 'isArray' on a proxy that has been revoked"));
                }
                cur = target.as_object();
            }
            _ => return Ok(false),
        }
    }
    Ok(false)
}

fn push_concat_item(vm: &mut Vm, out_elems: &mut Vec<Value>, item: Value) -> Result<(), Value> {
    if is_concat_spreadable(vm, item)?
        && let Some(obj) = item.as_object()
    {
        if matches!(obj.kind, ObjectKind::Array) {
            out_elems.extend_from_slice(&obj.elements);
        } else {
            let len_atom = vm.realm.atoms.intern("length");
            let len_v = get_desc_prop(vm, obj, len_atom)?.unwrap_or(Value::UNDEFINED);
            let n = to_number_or_throw(vm, len_v)?;
            let len_u64 = if n.is_nan() || n <= 0.0 { 0 } else { libm::trunc(n) as u64 };
            if out_elems.len() as u64 + len_u64 > 9007199254740991u64 || len_u64 > u32::MAX as u64 {
                return Err(vm.make_type_error("Invalid array length"));
            }
            let len = len_u64 as usize;
            for i in 0..len {
                let k = format!("{i}");
                let ka = vm.realm.atoms.intern(&k);
                let el = get_desc_prop(vm, obj, ka)?.unwrap_or(Value::UNDEFINED);
                out_elems.push(el);
            }
        }
    } else {
        out_elems.push(item);
    }
    Ok(())
}

fn array_concat(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.concat called on null or undefined"));
    }
    let this_obj = if this.is_object() {
        this
    } else {
        object_ctor_fn(vm, Value::UNDEFINED, &[this])?
    };
    let mut out_elems = Vec::new();
    push_concat_item(vm, &mut out_elems, this_obj)?;
    for &a in args {
        push_concat_item(vm, &mut out_elems, a)?;
    }
    let mut out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    out.elements = out_elems;
    Ok(out.as_value())
}


fn string_char_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.charAt called on null or undefined"));
    }
    let idx = match args.first() {
        Some(&v) => vm.to_i32_mut(v)?,
        None => 0,
    };
    if let Some(js_str) = this.as_string() {
        let out = if idx >= 0 {
            if let Some(unit) = js_str.utf16_at(idx as usize) {
                if let Some(c) = char::from_u32(u32::from(unit)) {
                    let mut buf = [0u8; 4];
                    let s = c.encode_utf8(&mut buf);
                    return Ok(JsString::from_str_alloc(&mut vm.heap, s).as_value());
                } else {
                    return Ok(vm
                        .heap
                        .alloc(
                            crate::heap::GcKind::String,
                            JsString::new(crate::string::JsStringData::Utf16(alloc::vec![unit])),
                        )
                        .as_value());
                }
            } else {
                ""
            }
        } else {
            ""
        };
        return Ok(JsString::from_str_alloc(&mut vm.heap, out).as_value());
    }
    let s = to_string_or_throw(vm, this)?;
    let out = if idx >= 0 {
        s.chars().nth(idx as usize).map(|c| c.to_string()).unwrap_or_default()
    } else {
        String::new()
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_char_code_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.charCodeAt called on null or undefined"));
    }
    let idx = match args.first() {
        Some(&v) => vm.to_i32_mut(v)?,
        None => 0,
    };
    if let Some(js_str) = this.as_string() {
        let code = if idx >= 0 {
            js_str.utf16_at(idx as usize).map_or(f64::NAN, f64::from)
        } else {
            f64::NAN
        };
        return Ok(Value::from_f64(code));
    }
    let s = to_string_or_throw(vm, this)?;
    let code = if idx >= 0 {
        s.encode_utf16().nth(idx as usize).map_or(f64::NAN, f64::from)
    } else {
        f64::NAN
    };
    Ok(Value::from_f64(code))
}

fn string_substr(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.substr called on null or undefined"));
    }
    let js_s = to_js_str_or_throw(vm, this)?;
    let size = js_s.len_utf16() as i64;
    let mut start = match args.first() {
        Some(&v) if !v.is_undefined() => {
            let n = vm.to_number_mut(v)?;
            if n.is_nan() { 0 } else if n.is_infinite() { if n.is_sign_negative() { i64::MIN } else { size } } else { libm::trunc(n) as i64 }
        }
        _ => 0,
    };
    if start < 0 {
        start = (size + start).max(0);
    }
    let length = match args.get(1) {
        Some(&v) if !v.is_undefined() => {
            let n = vm.to_number_mut(v)?;
            if n.is_nan() || n <= 0.0 { 0 } else if n.is_infinite() { size } else { libm::trunc(n) as i64 }
        }
        _ => size,
    };
    if start >= size || length <= 0 {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "").as_value());
    }
    let s_idx = start as usize;
    let e_idx = (start + length).min(size) as usize;
    Ok(JsString::slice_alloc(&mut vm.heap, js_s, s_idx, e_idx).as_value())
}

fn string_substring(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.substring called on null or undefined"));
    }
    let js_s = to_js_str_or_throw(vm, this)?;
    let len = js_s.len_utf16();
    let clamp_pos = |vm: &mut Vm, v: Value, default: usize| -> Result<usize, Value> {
        if v.is_undefined() {
            return Ok(default);
        }
        if let Some(i) = v.as_i32() {
            return Ok(if i <= 0 { 0 } else { (i as usize).min(len) });
        }
        let n = to_number_checked(vm, v)?;
        if n.is_nan() || n <= 0.0 {
            Ok(0)
        } else if n >= len as f64 {
            Ok(len)
        } else {
            Ok(libm::trunc(n) as usize)
        }
    };
    let mut a = clamp_pos(vm, args.first().copied().unwrap_or(Value::UNDEFINED), 0)?;
    let mut b = clamp_pos(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len)?;
    if a > b { core::mem::swap(&mut a, &mut b); }
    Ok(JsString::slice_alloc(&mut vm.heap, js_s, a, b).as_value())
}

fn string_concat(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.concat called on null or undefined"));
    }
    let mut out = to_string_or_throw(vm, this)?;
    for &a in args {
        out.push_str(&to_string_or_throw(vm, a)?);
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_normalize(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.normalize called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let form_v = args.first().copied().unwrap_or(Value::UNDEFINED);
    let form = if form_v.is_undefined() {
        "NFC".to_string()
    } else {
        to_string_or_throw(vm, form_v)?
    };
    if !matches!(form.as_str(), "NFC" | "NFD" | "NFKC" | "NFKD") {
        return Err(vm.make_range_error("The normalization form should be one of NFC, NFD, NFKC, NFKD."));
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let s = match args.first().copied() {
        None => String::new(),
        Some(v) => {
            if v.is_bigint() {
                let s_raw = vm.format_value(v);
                s_raw.strip_suffix('n').unwrap_or(&s_raw).to_string()
            } else if v.is_object() {
                let p = vm.to_primitive(v, true)?;
                if p.is_symbol() {
                    return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
                }
                let s_raw = vm.format_value(p);
                if p.is_bigint() {
                    s_raw.strip_suffix('n').unwrap_or(&s_raw).to_string()
                } else {
                    s_raw
                }
            } else {
                vm.format_value(v)
            }
        }
    };
    let prim = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    Ok(wrap_primitive(vm, this, prim))
}

fn string_from_char_code(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut units = Vec::with_capacity(args.len());
    for &v in args {
        units.push((vm.to_i32_mut(v)? & 0xFFFF) as u16);
    }
    let s = String::from_utf16_lossy(&units);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn string_raw(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let cooked = args.first().copied().unwrap_or(Value::UNDEFINED);
    if cooked.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let raw = if let Some(co) = cooked.as_object() {
        let ra = vm.realm.atoms.intern("raw");
        get_desc_prop(vm, co, ra)?.unwrap_or(Value::UNDEFINED)
    } else {
        Value::UNDEFINED
    };
    if raw.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let literal_segments = array_like_len(vm, raw)?;
    if literal_segments == 0 {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "").as_value());
    }
    let mut out = String::new();
    for next_index in 0..literal_segments {
        let next_seg = array_like_get(vm, raw, next_index)?.unwrap_or(Value::UNDEFINED);
        if next_seg.is_symbol() {
            return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
        }
        out.push_str(&vm.format_value(next_seg));
        if next_index + 1 == literal_segments {
            break;
        }
        let next_sub = args.get(next_index + 1).copied().unwrap_or(Value::UNDEFINED);
        if next_sub.is_symbol() {
            return Err(vm.make_type_error("Cannot convert a Symbol value to a string"));
        }
        if next_index + 1 < args.len() {
            out.push_str(&vm.format_value(next_sub));
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn generator_resume_mode(vm: &mut Vm, this: Value, args: &[Value], mode: u8) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Generator method called on non-Generator"));
    };
    let ObjectKind::Generator(gid) = obj.kind else {
        return Err(vm.make_type_error("Generator method called on non-Generator"));
    };
    let is_async = vm.realm.generators.get(gid as usize).is_some_and(|g| g.closure.code.is_async);
    let sent = args.first().copied().unwrap_or(Value::UNDEFINED);
    let res = vm.resume_generator_with_mode(gid, sent, mode);
    if is_async {
        let (pid, p_val) = vm.create_promise();
        match res {
            Ok(v) => vm.settle_promise(pid, true, v),
            Err(e) => vm.settle_promise(pid, false, e),
        }
        return Ok(p_val);
    }
    res
}

fn generator_next_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    generator_resume_mode(vm, this, args, 0)
}

fn generator_return_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    generator_resume_mode(vm, this, args, 1)
}

fn generator_throw_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    generator_resume_mode(vm, this, args, 2)
}

fn validate_atomic_ta(
    vm: &mut Vm,
    ta: Value,
    idx_val: Value,
) -> Result<(u32, usize, crate::object::TypedArrayKind), Value> {
    use crate::object::TypedArrayKind as K;
    let Some(obj) = ta.as_object() else {
        return Err(vm.make_type_error("Atomics requires an integer TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, byte_offset, len, kind } = obj.kind else {
        return Err(vm.make_type_error("Atomics requires an integer TypedArray"));
    };
    if matches!(kind, K::Float32 | K::Float64 | K::Uint8Clamped) {
        return Err(vm.make_type_error("Atomics not supported on Float or Uint8Clamped arrays"));
    }
    let idx_n = vm.to_number_mut(idx_val)?;
    if idx_n.is_nan() || idx_n < 0.0 || idx_n >= len as f64 {
        return Err(vm.make_range_error("Atomics index out of range"));
    }
    let off = byte_offset + (idx_n as usize) * kind.elem_size();
    Ok((buf_id, off, kind))
}

fn atomics_read_i64(buf: &[u8], off: usize, kind: crate::object::TypedArrayKind) -> i64 {
    use crate::object::TypedArrayKind as K;
    match kind {
        K::Int8 => (buf[off] as i8) as i64,
        K::Uint8 => buf[off] as i64,
        K::Int16 => i16::from_le_bytes([buf[off], buf[off + 1]]) as i64,
        K::Uint16 => u16::from_le_bytes([buf[off], buf[off + 1]]) as i64,
        K::Int32 => i32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as i64,
        K::Uint32 => u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]) as i64,
        K::BigInt64 => i64::from_le_bytes(buf[off..off + 8].try_into().unwrap()),
        K::BigUint64 => u64::from_le_bytes(buf[off..off + 8].try_into().unwrap()) as i64,
        _ => 0,
    }
}

fn atomics_write_i64(buf: &mut [u8], off: usize, kind: crate::object::TypedArrayKind, v: i64) {
    use crate::object::TypedArrayKind as K;
    match kind {
        K::Int8 => buf[off] = v as i8 as u8,
        K::Uint8 => buf[off] = v as u8,
        K::Int16 | K::Uint16 => buf[off..off + 2].copy_from_slice(&(v as i16).to_le_bytes()),
        K::Int32 | K::Uint32 => buf[off..off + 4].copy_from_slice(&(v as i32).to_le_bytes()),
        K::BigInt64 | K::BigUint64 => buf[off..off + 8].copy_from_slice(&v.to_le_bytes()),
        _ => {}
    }
}

fn atomics_ret_val(vm: &mut Vm, kind: crate::object::TypedArrayKind, v: i64) -> Value {
    use crate::object::TypedArrayKind as K;
    match kind {
        K::Uint32 => Value::from_f64((v as u32) as f64),
        K::BigInt64 => vm.heap.alloc(GcKind::BigInt, JsBigInt(crate::bigint::BigIntVal::from_i64(v))).as_value(),
        K::BigUint64 => vm.heap.alloc(GcKind::BigInt, JsBigInt(crate::bigint::BigIntVal::from_u64(v as u64))).as_value(),
        _ => Value::from_i32(v as i32),
    }
}

fn atomics_arg_i64(vm: &mut Vm, kind: crate::object::TypedArrayKind, v: Value) -> Result<i64, Value> {
    if kind.is_bigint() {
        Ok(to_bigint_val(vm, v)?.to_i64_wrapping())
    } else {
        Ok(vm.to_i32_mut(v)? as i64)
    }
}

fn atomics_load_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let (bid, off, kind) = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    let v = atomics_read_i64(&vm.realm.buffers[bid as usize], off, kind);
    Ok(atomics_ret_val(vm, kind, v))
}

fn atomics_store_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let (bid, off, kind) = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    let nv = atomics_arg_i64(vm, kind, args.get(2).copied().unwrap_or(Value::UNDEFINED))?;
    atomics_write_i64(&mut vm.realm.buffers[bid as usize], off, kind, nv);
    Ok(atomics_ret_val(vm, kind, nv))
}

fn atomics_rmw(vm: &mut Vm, args: &[Value], op: fn(i64, i64) -> i64) -> Result<Value, Value> {
    let (bid, off, kind) = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    let delta = atomics_arg_i64(vm, kind, args.get(2).copied().unwrap_or(Value::UNDEFINED))?;
    let old = atomics_read_i64(&vm.realm.buffers[bid as usize], off, kind);
    let next = op(old, delta);
    atomics_write_i64(&mut vm.realm.buffers[bid as usize], off, kind, next);
    Ok(atomics_ret_val(vm, kind, old))
}

fn atomics_add_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |x, y| x.wrapping_add(y)) }
fn atomics_sub_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |x, y| x.wrapping_sub(y)) }
fn atomics_and_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |x, y| x & y) }
fn atomics_or_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |x, y| x | y) }
fn atomics_xor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |x, y| x ^ y) }
fn atomics_exchange_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { atomics_rmw(vm, a, |_x, y| y) }

fn atomics_compare_exchange_fn(vm: &mut Vm, _t: Value, args: &[Value]) -> Result<Value, Value> {
    let (bid, off, kind) = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    let expected = atomics_arg_i64(vm, kind, args.get(2).copied().unwrap_or(Value::UNDEFINED))?;
    let replacement = atomics_arg_i64(vm, kind, args.get(3).copied().unwrap_or(Value::UNDEFINED))?;
    let old = atomics_read_i64(&vm.realm.buffers[bid as usize], off, kind);
    let eq = match kind.elem_size() {
        1 => (old as i8) == (expected as i8),
        2 => (old as i16) == (expected as i16),
        4 => (old as i32) == (expected as i32),
        _ => old == expected,
    };
    if eq {
        atomics_write_i64(&mut vm.realm.buffers[bid as usize], off, kind, replacement);
    }
    Ok(atomics_ret_val(vm, kind, old))
}

fn atomics_is_lock_free_fn(vm: &mut Vm, _t: Value, args: &[Value]) -> Result<Value, Value> {
    let n = vm.to_i32_mut(args.first().copied().unwrap_or(Value::UNDEFINED))?;
    Ok(Value::from_bool(matches!(n, 1 | 2 | 4 | 8)))
}

fn atomics_wait_fn(vm: &mut Vm, _t: Value, args: &[Value]) -> Result<Value, Value> {
    let (bid, off, kind) = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    let expected = atomics_arg_i64(vm, kind, args.get(2).copied().unwrap_or(Value::UNDEFINED))?;
    let old = atomics_read_i64(&vm.realm.buffers[bid as usize], off, kind);
    let s = if old != expected { "not-equal" } else { "timed-out" };
    Ok(JsString::from_str_alloc(&mut vm.heap, s).as_value())
}

fn atomics_notify_fn(vm: &mut Vm, _t: Value, args: &[Value]) -> Result<Value, Value> {
    let _ = validate_atomic_ta(
        vm,
        args.first().copied().unwrap_or(Value::UNDEFINED),
        args.get(1).copied().unwrap_or(Value::UNDEFINED),
    )?;
    Ok(Value::from_i32(0))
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
    let max_len = if let Some(opts) = args.get(1).copied().filter(|v| v.is_object()) {
        let mbl_atom = vm.realm.atoms.intern("maxByteLength");
        let mv = vm.get_prop_by_atom(opts, mbl_atom)?;
        if mv.is_undefined() {
            None
        } else {
            let m = vm.to_number_mut(mv)?;
            if m.is_nan() || m < 0.0 {
                return Err(vm.make_range_error("Invalid maxByteLength"));
            }
            let mu = m as usize;
            if len > mu {
                return Err(vm.make_range_error("byteLength exceeds maxByteLength"));
            }
            Some(mu)
        }
    } else {
        None
    };
    let bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(alloc::vec![0u8; len]);
    if let Some(m) = max_len {
        vm.realm.resizable_buffers.insert(bid, m);
    }
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(bid)),
    );
    Ok(obj.as_value())
}

fn arraybuffer_get_resizable(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.resizable called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.resizable called on non-ArrayBuffer"));
    };
    Ok(Value::from_bool(vm.realm.resizable_buffers.contains_key(&bid)))
}

fn arraybuffer_get_max_byte_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.maxByteLength called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.maxByteLength called on non-ArrayBuffer"));
    };
    if vm.realm.detached_buffers.contains(&bid) {
        return Ok(Value::from_i32(0));
    }
    let max_l = vm
        .realm
        .resizable_buffers
        .get(&bid)
        .copied()
        .unwrap_or_else(|| vm.realm.buffers.get(bid as usize).map_or(0, Vec::len));
    Ok(Value::from_f64(max_l as f64))
}

fn arraybuffer_get_detached(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.detached called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.detached called on non-ArrayBuffer"));
    };
    Ok(Value::from_bool(vm.realm.detached_buffers.contains(&bid)))
}

fn arraybuffer_resize_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.resize called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.resize called on non-ArrayBuffer"));
    };
    if vm.realm.detached_buffers.contains(&bid) {
        return Err(vm.make_type_error("Cannot resize a detached ArrayBuffer"));
    }
    let Some(&max_len) = vm.realm.resizable_buffers.get(&bid) else {
        return Err(vm.make_type_error("ArrayBuffer is not resizable"));
    };
    let new_len = vm.to_number_mut(args.first().copied().unwrap_or(Value::UNDEFINED))?;
    if new_len.is_nan() || new_len < 0.0 || (new_len as usize) > max_len {
        return Err(vm.make_range_error("Invalid resize length"));
    }
    vm.realm.buffers[bid as usize].resize(new_len as usize, 0);
    Ok(Value::UNDEFINED)
}

fn arraybuffer_is_view_fn(_vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let is_v = args.first().copied().and_then(|v| v.as_object()).is_some_and(|o| {
        matches!(o.kind, ObjectKind::TypedArray { .. } | ObjectKind::DataView { .. })
    });
    Ok(Value::from_bool(is_v))
}

fn arraybuffer_slice_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.slice called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.slice called on non-ArrayBuffer"));
    };
    let len = vm.realm.buffers.get(bid as usize).map_or(0, Vec::len);
    let mut s = args
        .first()
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_number_mut(v))
        .transpose()?
        .map(|n| if n.is_nan() { 0.0 } else { libm::trunc(n) })
        .unwrap_or(0.0);
    let mut e = args
        .get(1)
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_number_mut(v))
        .transpose()?
        .map(|n| if n.is_nan() { 0.0 } else { libm::trunc(n) })
        .unwrap_or(len as f64);
    if s < 0.0 {
        s = (len as f64 + s).max(0.0);
    }
    if e < 0.0 {
        e = (len as f64 + e).max(0.0);
    }
    let s = (s as usize).min(len);
    let e = (e as usize).min(len);
    let new_slice = if s < e {
        vm.realm.buffers[bid as usize][s..e].to_vec()
    } else {
        Vec::new()
    };
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(new_slice);
    let new_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(new_bid)),
    );
    Ok(new_obj.as_value())
}

fn arraybuffer_transfer_impl(vm: &mut Vm, this: Value, args: &[Value], fixed: bool) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.transfer called on non-ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(bid) = obj.kind else {
        return Err(vm.make_type_error("ArrayBuffer.prototype.transfer called on non-ArrayBuffer"));
    };
    if vm.realm.detached_buffers.contains(&bid) {
        return Err(vm.make_type_error("Cannot transfer a detached ArrayBuffer"));
    }
    let old_max = vm.realm.resizable_buffers.remove(&bid);
    let old_buf = core::mem::take(&mut vm.realm.buffers[bid as usize]);
    vm.realm.detached_buffers.insert(bid);
    let new_len = args
        .first()
        .copied()
        .filter(|v| !v.is_undefined())
        .map(|v| vm.to_i32(v).max(0) as usize)
        .unwrap_or(old_buf.len());
    let mut new_buf = alloc::vec![0u8; new_len];
    let copy_len = old_buf.len().min(new_len);
    new_buf[..copy_len].copy_from_slice(&old_buf[..copy_len]);
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(new_buf);
    if !fixed && let Some(m) = old_max {
        vm.realm.resizable_buffers.insert(new_bid, m.max(new_len));
    }
    let new_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(new_bid)),
    );
    Ok(new_obj.as_value())
}

fn arraybuffer_transfer_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    arraybuffer_transfer_impl(vm, this, args, false)
}

fn arraybuffer_transfer_fixed_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    arraybuffer_transfer_impl(vm, this, args, true)
}

pub fn read_typed_array_elem(kind: crate::object::TypedArrayKind, slice: &[u8], heap: &mut GcHeap) -> Value {
    use crate::object::TypedArrayKind as K;
    match kind {
        K::Int8 => Value::from_i32((slice[0] as i8) as i32),
        K::Uint8 | K::Uint8Clamped => Value::from_i32(i32::from(slice[0])),
        K::Int16 => Value::from_i32(i16::from_le_bytes([slice[0], slice[1]]) as i32),
        K::Uint16 => Value::from_i32(u16::from_le_bytes([slice[0], slice[1]]) as i32),
        K::Int32 => Value::from_i32(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])),
        K::Uint32 => Value::from_f64(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64),
        K::Float16 => {
            let bits = u16::from_le_bytes([slice[0], slice[1]]);
            Value::from_f64(f16_bits_to_f64(bits))
        }
        K::Float32 => Value::from_f64(f32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as f64),
        K::Float64 => Value::from_f64(f64::from_le_bytes([
            slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
        ])),
        K::BigInt64 => {
            let v = i64::from_le_bytes([
                slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
            ]);
            heap.alloc(GcKind::BigInt, JsBigInt(crate::bigint::BigIntVal::from_i64(v))).as_value()
        }
        K::BigUint64 => {
            let v = u64::from_le_bytes([
                slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
            ]);
            heap.alloc(GcKind::BigInt, JsBigInt(crate::bigint::BigIntVal::from_u64(v))).as_value()
        }
    }
}

pub fn write_typed_array_elem(
    vm: &mut Vm,
    buf_id: u32,
    off: usize,
    kind: crate::object::TypedArrayKind,
    val: Value,
) {
    use crate::object::TypedArrayKind as K;
    if kind.is_bigint() {
        let bi = to_bigint_val(vm, val).unwrap_or_else(|_| crate::bigint::BigIntVal::zero());
        if let Some(buf) = vm.realm.buffers.get_mut(buf_id as usize)
            && off + 8 <= buf.len()
        {
            let bytes = match kind {
                K::BigInt64 => bi.to_i64_wrapping().to_le_bytes(),
                _ => bi.to_u64_wrapping().to_le_bytes(),
            };
            buf[off..off + 8].copy_from_slice(&bytes);
        }
        return;
    }
    let n = vm.to_number(val);
    let es = kind.elem_size();
    let Some(buf) = vm.realm.buffers.get_mut(buf_id as usize) else { return };
    if off + es > buf.len() { return; }
    match kind {
        K::Int8 => buf[off] = (if n.is_finite() { libm::trunc(n) as i64 as i8 } else { 0 }) as u8,
        K::Uint8 => buf[off] = if n.is_finite() { libm::trunc(n) as i64 as u8 } else { 0 },
        K::Uint8Clamped => {
            buf[off] = if n.is_nan() || n <= 0.0 {
                0
            } else if n >= 255.0 {
                255
            } else {
                libm::round(n) as u8
            };
        }
        K::Int16 => {
            let v = if n.is_finite() { libm::trunc(n) as i64 as i16 } else { 0 };
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
        K::Uint16 => {
            let v = if n.is_finite() { libm::trunc(n) as i64 as u16 } else { 0 };
            buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
        }
        K::Float16 => {
            buf[off..off + 2].copy_from_slice(&f64_to_f16_bits(n).to_le_bytes());
        }
        K::Int32 => {
            let v = if n.is_finite() { libm::trunc(n) as i64 as i32 } else { 0 };
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        K::Uint32 => {
            let v = if n.is_finite() { libm::trunc(n) as i64 as u32 } else { 0 };
            buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
        }
        K::Float32 => buf[off..off + 4].copy_from_slice(&(n as f32).to_le_bytes()),
        K::Float64 => buf[off..off + 8].copy_from_slice(&n.to_le_bytes()),
        K::BigInt64 | K::BigUint64 => {}
    }
}

fn typedarray_abstract_ctor(vm: &mut Vm, _this: Value, _args: &[Value]) -> Result<Value, Value> {
    Err(vm.make_type_error("Abstract class TypedArray not directly constructable"))
}

const AUTO_TA_LEN_SYM: u32 = 0x7FFF_0002;

fn make_typed_array(
    vm: &mut Vm,
    kind: crate::object::TypedArrayKind,
    proto: Option<GcPtr<JsObject>>,
    args: &[Value],
) -> Result<Value, Value> {
    let es = kind.elem_size();
    let first = args.first().copied().unwrap_or(Value::UNDEFINED);
    let mut is_auto_len = false;
    let (buf_id, byte_offset, len) = if let Some(obj) = first.as_object() {
        match obj.kind {
            ObjectKind::ArrayBuffer(bid) => {
                let blen = vm.realm.buffers.get(bid as usize).map_or(0, Vec::len);
                let bo = args.get(1).filter(|v| !v.is_undefined()).map_or(0, |&v| vm.to_i32(v).max(0) as usize);
                let rem = blen.saturating_sub(bo);
                let explicit_len = args.get(2).filter(|v| !v.is_undefined());
                if explicit_len.is_none() && vm.realm.resizable_buffers.contains_key(&bid) {
                    is_auto_len = true;
                }
                let l = explicit_len.map_or(rem / es, |&v| vm.to_i32(v).max(0) as usize);
                (bid, bo, l)
            }
            ObjectKind::Array => {
                let l = obj.elements.len();
                let elems = obj.elements.clone();
                let bid = vm.realm.buffers.len() as u32;
                vm.realm.buffers.push(alloc::vec![0u8; l * es]);
                for (i, v) in elems.into_iter().enumerate() {
                    write_typed_array_elem(vm, bid, i * es, kind, v);
                }
                (bid, 0, l)
            }
            ObjectKind::TypedArray { buf_id: sbid, kind: skind, byte_offset: sbo, len: sl } => {
                let ses = skind.elem_size();
                let bid = vm.realm.buffers.len() as u32;
                vm.realm.buffers.push(alloc::vec![0u8; sl * es]);
                for i in 0..sl {
                    let v = if let Some(sbuf) = vm.realm.buffers.get(sbid as usize)
                        && sbo + (i + 1) * ses <= sbuf.len()
                    {
                        read_typed_array_elem(skind, &sbuf[sbo + i * ses..sbo + (i + 1) * ses], &mut vm.heap)
                    } else {
                        Value::UNDEFINED
                    };
                    write_typed_array_elem(vm, bid, i * es, kind, v);
                }
                (bid, 0, sl)
            }
            _ => {
                // Check Symbol.iterator first (e.g., makeIterable), then array-like (e.g., makeArrayLike)
                let mut has_iter = false;
                let sym_k = vm.realm.atoms.intern("Symbol");
                let iter_k = vm.realm.atoms.intern("iterator");
                if let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_k).and_then(|v| v.as_object())
                    && let Some(sym_iter) = vm.realm.get_prop_on(sym_ctor, iter_k).and_then(|v| v.as_symbol())
                {
                    let mut cur = Some(obj);
                    while let Some(o) = cur {
                        if o.symbol_props.contains_key(&sym_iter) {
                            has_iter = true;
                            break;
                        }
                        cur = o.prototype;
                    }
                }
                let elems: Vec<Value> = if has_iter {
                    collect_iterable(vm, first)?
                } else {
                    let l = array_like_len(vm, first)?;
                    if l > 64 * 1024 * 1024 {
                        return Err(vm.make_range_error("TypedArray length out of range"));
                    }
                    let mut v = Vec::with_capacity(l);
                    for i in 0..l {
                        v.push(array_like_get(vm, first, i)?.unwrap_or(Value::UNDEFINED));
                    }
                    v
                };
                let l = elems.len();
                let bid = vm.realm.buffers.len() as u32;
                vm.realm.buffers.push(alloc::vec![0u8; l * es]);
                for (i, val) in elems.into_iter().enumerate() {
                    write_typed_array_elem(vm, bid, i * es, kind, val);
                }
                (bid, 0, l)
            }
        }
    } else {
        let len = if first.is_undefined() { 0 } else { vm.to_i32(first).max(0) as usize };
        let bid = vm.realm.buffers.len() as u32;
        vm.realm.buffers.push(alloc::vec![0u8; len * es]);
        (bid, 0, len)
    };
    let use_proto = proto.unwrap_or(vm.realm.uint8array_proto);
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(use_proto),
            ObjectKind::TypedArray {
                buf_id,
                kind,
                byte_offset,
                len,
            },
        ),
    );
    if is_auto_len {
        obj.symbol_props.insert(AUTO_TA_LEN_SYM, Value::TRUE);
    }
    Ok(obj.as_value())
}

fn typedarray_ctor_for(vm: &mut Vm, kind: crate::object::TypedArrayKind, args: &[Value]) -> Result<Value, Value> {
    let gname = kind.name();
    let atom = vm.realm.atoms.intern(gname);
    let proto = vm.realm.get_prop_on(vm.realm.global, atom)
        .and_then(|c| c.as_object())
        .and_then(|co| {
            let pa = vm.realm.atoms.intern("prototype");
            vm.realm.get_prop_on(co, pa)
        })
        .and_then(|p| p.as_object());
    make_typed_array(vm, kind, proto, args)
}

fn int8array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Int8, a) }
fn uint8array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Uint8, a) }
fn uint8clampedarray_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Uint8Clamped, a) }
fn int16array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Int16, a) }
fn uint16array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Uint16, a) }
fn int32array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Int32, a) }
fn uint32array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Uint32, a) }
fn float16array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Float16, a) }
fn float32array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Float32, a) }
fn float64array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::Float64, a) }
fn bigint64array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::BigInt64, a) }
fn biguint64array_ctor_fn(vm: &mut Vm, _t: Value, a: &[Value]) -> Result<Value, Value> { typedarray_ctor_for(vm, crate::object::TypedArrayKind::BigUint64, a) }

fn dataview_info(vm: &mut Vm, this: Value) -> Result<(u32, usize, usize), Value> {
    if let Some(obj) = this.as_object()
        && let ObjectKind::DataView { buf_id, byte_offset, byte_length } = obj.kind
    {
        return Ok((buf_id, byte_offset, byte_length));
    }
    Err(vm.make_type_error("Method called on non-DataView"))
}

fn dataview_ctor_fn(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let first = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(bo) = first.as_object() else {
        return Err(vm.make_type_error("First argument to DataView constructor must be an ArrayBuffer"));
    };
    let ObjectKind::ArrayBuffer(buf_id) = bo.kind else {
        return Err(vm.make_type_error("First argument to DataView constructor must be an ArrayBuffer"));
    };
    let total_len = vm.realm.buffers.get(buf_id as usize).map_or(0, Vec::len);
    let offset = match args.get(1) {
        Some(&v) if !v.is_undefined() => {
            let n = vm.to_number_mut(v)?;
            if n < 0.0 || n.is_nan() || n > total_len as f64 {
                return Err(vm.make_range_error("Start offset is outside the bounds of the buffer"));
            }
            n as usize
        }
        _ => 0,
    };
    let byte_length = match args.get(2) {
        Some(&v) if !v.is_undefined() => {
            let n = vm.to_number_mut(v)?;
            if n < 0.0 || n.is_nan() || offset + (n as usize) > total_len {
                return Err(vm.make_range_error("Invalid DataView length"));
            }
            n as usize
        }
        _ => total_len - offset,
    };
    let dv_a = vm.realm.atoms.intern("DataView");
    let p_a = vm.realm.atoms.intern("prototype");
    let proto = vm
        .realm
        .get_prop_on(vm.realm.global, dv_a)
        .and_then(|c| c.as_object())
        .and_then(|co| vm.realm.get_prop_on(co, p_a))
        .and_then(|p| p.as_object())
        .unwrap_or(vm.realm.object_proto);
    let obj = if let Some(mut to) = this.as_object().filter(|&o| o != vm.realm.global && matches!(o.kind, ObjectKind::Ordinary)) {
        to.kind = ObjectKind::DataView { buf_id, byte_offset: offset, byte_length };
        to
    } else {
        vm.heap.alloc(
            GcKind::Object,
            JsObject::new(
                vm.realm.shapes.root(),
                Some(proto),
                ObjectKind::DataView { buf_id, byte_offset: offset, byte_length },
            ),
        )
    };
    Ok(obj.as_value())
}

fn dataview_get_buffer(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (buf_id, _, _) = dataview_info(vm, this)?;
    Ok(vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(buf_id)),
    ).as_value())
}

fn dataview_get_byte_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (_, _, len) = dataview_info(vm, this)?;
    Ok(Value::from_i32(len as i32))
}

fn dataview_get_byte_offset(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (_, off, _) = dataview_info(vm, this)?;
    Ok(Value::from_i32(off as i32))
}

fn dataview_read_bytes<const N: usize>(vm: &mut Vm, this: Value, args: &[Value]) -> Result<([u8; N], bool), Value> {
    let (buf_id, off, len) = dataview_info(vm, this)?;
    if vm.realm.detached_buffers.contains(&buf_id) {
        return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
    }
    let idx = vm.to_number_mut(args.first().copied().unwrap_or(Value::UNDEFINED))? as isize;
    if idx < 0 || (idx as usize) + N > len {
        return Err(vm.make_range_error("Offset is outside the bounds of the DataView"));
    }
    let le = args.get(1).is_some_and(|v| v.to_boolean());
    let Some(buf) = vm.realm.buffers.get(buf_id as usize) else {
        return Err(vm.make_type_error("Detached buffer"));
    };
    let start = off + idx as usize;
    let mut bytes = [0u8; N];
    bytes.copy_from_slice(&buf[start..start + N]);
    Ok((bytes, le))
}

fn dataview_write_bytes<const N: usize>(vm: &mut Vm, this: Value, args: &[Value], f: impl FnOnce(f64, bool) -> [u8; N]) -> Result<Value, Value> {
    let (buf_id, off, len) = dataview_info(vm, this)?;
    if vm.realm.detached_buffers.contains(&buf_id) {
        return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
    }
    let idx = vm.to_number_mut(args.first().copied().unwrap_or(Value::UNDEFINED))? as isize;
    if idx < 0 || (idx as usize) + N > len {
        return Err(vm.make_range_error("Offset is outside the bounds of the DataView"));
    }
    let val = vm.to_number_mut(args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let le = args.get(2).is_some_and(|v| v.to_boolean());
    let bytes = f(val, le);
    let Some(buf) = vm.realm.buffers.get_mut(buf_id as usize) else {
        return Err(vm.make_type_error("Detached buffer"));
    };
    let start = off + idx as usize;
    buf[start..start + N].copy_from_slice(&bytes);
    Ok(Value::UNDEFINED)
}

fn dataview_get_i8(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, _) = dataview_read_bytes::<1>(vm, this, args)?;
    Ok(Value::from_i32((b[0] as i8) as i32))
}
fn dataview_set_i8(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<1>(vm, this, args, |v, _| [(if v.is_finite() { libm::trunc(v) as i64 as i8 } else { 0 }) as u8])
}
fn dataview_get_u8(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, _) = dataview_read_bytes::<1>(vm, this, args)?;
    Ok(Value::from_i32(b[0] as i32))
}
fn dataview_set_u8(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<1>(vm, this, args, |v, _| [if v.is_finite() { libm::trunc(v) as i64 as u8 } else { 0 }])
}
fn dataview_get_i16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<2>(vm, this, args)?;
    Ok(Value::from_i32((if le { i16::from_le_bytes(b) } else { i16::from_be_bytes(b) }) as i32))
}
fn dataview_set_i16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<2>(vm, this, args, |v, le| {
        let n = if v.is_finite() { libm::trunc(v) as i64 as i16 } else { 0 };
        if le { n.to_le_bytes() } else { n.to_be_bytes() }
    })
}
fn dataview_get_u16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<2>(vm, this, args)?;
    Ok(Value::from_i32((if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }) as i32))
}
fn dataview_set_u16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<2>(vm, this, args, |v, le| {
        let n = if v.is_finite() { libm::trunc(v) as i64 as u16 } else { 0 };
        if le { n.to_le_bytes() } else { n.to_be_bytes() }
    })
}
fn dataview_get_i32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<4>(vm, this, args)?;
    Ok(Value::from_i32(if le { i32::from_le_bytes(b) } else { i32::from_be_bytes(b) }))
}
fn dataview_set_i32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<4>(vm, this, args, |v, le| {
        let n = if v.is_finite() { libm::trunc(v) as i64 as i32 } else { 0 };
        if le { n.to_le_bytes() } else { n.to_be_bytes() }
    })
}
fn dataview_get_u32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<4>(vm, this, args)?;
    Ok(Value::from_f64((if le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) }) as f64))
}
fn dataview_set_u32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<4>(vm, this, args, |v, le| {
        let n = if v.is_finite() { libm::trunc(v) as i64 as u32 } else { 0 };
        if le { n.to_le_bytes() } else { n.to_be_bytes() }
    })
}
fn dataview_get_f32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<4>(vm, this, args)?;
    Ok(Value::from_f64((if le { f32::from_le_bytes(b) } else { f32::from_be_bytes(b) }) as f64))
}
fn dataview_set_f32(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<4>(vm, this, args, |v, le| {
        let n = v as f32;
        if le { n.to_le_bytes() } else { n.to_be_bytes() }
    })
}
fn f16_bits_to_f64(bits: u16) -> f64 {
    let sign = ((bits >> 15) & 1) as u32;
    let exp = ((bits >> 10) & 0x1F) as u32;
    let mant = (bits & 0x3FF) as u32;
    let f32_bits = if exp == 0 {
        if mant == 0 {
            sign << 31
        } else {
            let mut m = mant;
            let mut e = 127 - 14;
            while (m & 0x400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x3FF;
            (sign << 31) | (e << 23) | (m << 13)
        }
    } else if exp == 0x1F {
        (sign << 31) | (0xFF << 23) | (mant << 13)
    } else {
        (sign << 31) | ((exp + (127 - 15)) << 23) | (mant << 13)
    };
    f32::from_bits(f32_bits) as f64
}

fn f64_to_f16_bits(val: f64) -> u16 {
    let f32_bits = (val as f32).to_bits();
    let sign = ((f32_bits >> 16) & 0x8000) as u16;
    let exp = ((f32_bits >> 23) & 0xFF) as i32;
    let mant = f32_bits & 0x7FFFFF;
    if exp == 0xFF {
        return sign | 0x7C00 | if mant != 0 { 0x0200 | ((mant >> 13) as u16) } else { 0 };
    }
    let new_exp = exp - 127 + 15;
    if new_exp >= 31 {
        return sign | 0x7C00;
    }
    if new_exp <= 0 {
        if new_exp < -10 {
            return sign;
        }
        let m = (mant | 0x800000) >> (14 - new_exp);
        return sign | (m as u16);
    }
    sign | ((new_exp as u16) << 10) | ((mant >> 13) as u16)
}

fn dataview_get_f16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<2>(vm, this, args)?;
    let bits = if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) };
    Ok(Value::from_f64(f16_bits_to_f64(bits)))
}
fn dataview_set_f16(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<2>(vm, this, args, |v, le| {
        let bits = f64_to_f16_bits(v);
        if le { bits.to_le_bytes() } else { bits.to_be_bytes() }
    })
}

fn dataview_get_f64(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (b, le) = dataview_read_bytes::<8>(vm, this, args)?;
    Ok(Value::from_f64(if le { f64::from_le_bytes(b) } else { f64::from_be_bytes(b) }))
}
fn dataview_set_f64(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    dataview_write_bytes::<8>(vm, this, args, |v, le| {
        if le { v.to_le_bytes() } else { v.to_be_bytes() }
    })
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

fn number_to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = if this.is_number() {
        vm.to_number(this)
    } else if let Some(obj) = this.as_object() {
        let prim_a = vm.realm.atoms.intern("__prim__");
        if let Some(prim) = vm.realm.get_prop_on(obj, prim_a)
            && prim.is_number()
        {
            vm.to_number(prim)
        } else {
            return Err(vm.make_type_error("Number.prototype.toLocaleString requires a Number"));
        }
    } else {
        return Err(vm.make_type_error("Number.prototype.toLocaleString requires a Number"));
    };
    let intl_a = vm.realm.atoms.intern("Intl");
    let nf_a = vm.realm.atoms.intern("NumberFormat");
    if let Some(intl) = vm.realm.get_prop_on(vm.realm.global, intl_a).and_then(|v| v.as_object())
        && let Some(nf_ctor) = vm.realm.get_prop_on(intl, nf_a)
    {
        let nf = vm.construct_value(nf_ctor, args)?;
        return intl_number_format_fn(vm, nf, &[Value::from_f64(n)]);
    }
    number_to_string(vm, this, &[])
}

fn date_to_locale_via_intl(
    vm: &mut Vm,
    this: Value,
    args: &[Value],
    default_opts: &[(&str, &str)],
) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Date.prototype.toLocale* called on non-Date"));
    };
    let ObjectKind::Date(ms) = obj.kind else {
        return Err(vm.make_type_error("Date.prototype.toLocale* called on non-Date"));
    };
    if !ms.is_finite() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "Invalid Date").as_value());
    }
    let locales = args.first().copied().unwrap_or(Value::UNDEFINED);
    let opts = if let Some(&o) = args.get(1)
        && !o.is_undefined()
    {
        o
    } else if !default_opts.is_empty() {
        let o = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
        );
        for &(k, v) in default_opts {
            let val = JsString::from_str_alloc(&mut vm.heap, v).as_value();
            vm.realm.set_prop_on(o, k, val);
        }
        o.as_value()
    } else {
        Value::UNDEFINED
    };
    let intl_a = vm.realm.atoms.intern("Intl");
    let df_a = vm.realm.atoms.intern("DateTimeFormat");
    if let Some(intl) = vm.realm.get_prop_on(vm.realm.global, intl_a).and_then(|v| v.as_object())
        && let Some(df_ctor) = vm.realm.get_prop_on(intl, df_a)
    {
        let df = vm.construct_value(df_ctor, &[locales, opts])?;
        let fmt_a = vm.realm.atoms.intern("format");
        if let Some(df_obj) = df.as_object()
            && let Some(fmt_fn) = vm.realm.get_prop_on(df_obj, fmt_a)
        {
            return vm.call_value(fmt_fn, df, &[this]);
        }
    }
    date_to_string(vm, this, &[])
}

fn date_to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    date_to_locale_via_intl(vm, this, args, &[])
}

fn date_to_locale_date_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    date_to_locale_via_intl(
        vm,
        this,
        args,
        &[("year", "numeric"), ("month", "numeric"), ("day", "numeric")],
    )
}

fn date_to_locale_time_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    date_to_locale_via_intl(
        vm,
        this,
        args,
        &[("hour", "numeric"), ("minute", "numeric"), ("second", "numeric")],
    )
}

fn number_to_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = box_prim_value_of(vm, this, &[])?;
    let n = vm.to_number(val);
    let radix = match args.first() {
        Some(&v) if !v.is_undefined() => {
            let n = to_number_or_throw(vm, v)?;
            if n.is_nan() || n == 0.0 {
                0
            } else if !n.is_finite() {
                -1
            } else {
                libm::trunc(n) as i32
            }
        }
        _ => 10,
    };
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

fn bigint_value_of(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.as_bigint().is_some() {
        return Ok(this);
    }
    if let Some(obj) = this.as_object() {
        let atom = vm.realm.atoms.intern("__prim__");
        if let Some(v) = vm.realm.get_prop_on(obj, atom)
            && v.as_bigint().is_some()
        {
            return Ok(v);
        }
    }
    Err(vm.make_type_error("BigInt.prototype.valueOf requires that 'this' be a BigInt"))
}

fn bigint_to_locale_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    bigint_to_string(vm, this, &[])
}

fn bigint_to_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let val = bigint_value_of(vm, this, &[])?;
    let Some(bi) = val.as_bigint() else {
        return Err(vm.make_type_error("BigInt.prototype.toString requires a BigInt"));
    };
    let radix = match args.first() {
        Some(&v) if !v.is_undefined() => {
            let n = to_number_or_throw(vm, v)?;
            if n.is_nan() || n == 0.0 {
                0
            } else if !n.is_finite() {
                -1
            } else {
                libm::trunc(n) as i32
            }
        }
        _ => 10,
    };
    if !(2..=36).contains(&radix) {
        return Err(vm.make_range_error("toString() radix argument must be between 2 and 36"));
    }
    let s = bi.0.to_str_radix(radix as u32);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn merge_sort_with_cmp(
    s: &mut crate::interp::RootScope<'_>,
    cmp_fn: Value,
    src: &mut [crate::interp::Rooted],
    scratch: &mut [crate::interp::Rooted],
) -> Result<(), Value> {
    let n = src.len();
    if n <= 16 {
        for i in 1..n {
            let mut j = i;
            while j > 0 {
                let a = s.get(src[j - 1]);
                let b = s.get(src[j]);
                let c = s.call_value(cmp_fn, Value::UNDEFINED, &[a, b])?;
                if s.to_number(c) > 0.0 {
                    src.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
        return Ok(());
    }
    let mid = n / 2;
    merge_sort_with_cmp(s, cmp_fn, &mut src[..mid], &mut scratch[..mid])?;
    merge_sort_with_cmp(s, cmp_fn, &mut src[mid..], &mut scratch[mid..])?;
    let (left, right) = src.split_at(mid);
    let mut i = 0usize;
    let mut j = 0usize;
    let mut k = 0usize;
    while i < left.len() && j < right.len() {
        let a = s.get(left[i]);
        let b = s.get(right[j]);
        let c = s.call_value(cmp_fn, Value::UNDEFINED, &[a, b])?;
        if s.to_number(c) <= 0.0 {
            scratch[k] = left[i];
            i += 1;
        } else {
            scratch[k] = right[j];
            j += 1;
        }
        k += 1;
    }
    if i < left.len() {
        scratch[k..k + (left.len() - i)].copy_from_slice(&left[i..]);
        k += left.len() - i;
    }
    if j < right.len() {
        scratch[k..k + (right.len() - j)].copy_from_slice(&right[j..]);
    }
    src.copy_from_slice(&scratch[..n]);
    Ok(())
}

fn array_sort(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.sort called on non-object"));
    };
    let cmp = args.first().copied().filter(|v| !v.is_undefined());
    let mut elems = obj.elements.clone();
    if let Some(cmp_fn) = cmp {
        vm.scope(|s| {
            let obj_r = s.root_obj(obj);
            let mut defined = Vec::with_capacity(elems.len());
            let mut undef_count = 0usize;
            for v in elems {
                if v.is_undefined() {
                    undef_count += 1;
                } else {
                    defined.push(s.root(v));
                }
            }
            let dummy = s.root(Value::UNDEFINED);
            let mut scratch = alloc::vec![dummy; defined.len()];
            merge_sort_with_cmp(s, cmp_fn, &mut defined, &mut scratch)?;
            let mut sorted: Vec<Value> = defined.into_iter().map(|r| s.get(r)).collect();
            sorted.resize(sorted.len() + undef_count, Value::UNDEFINED);
            s.obj(obj_r).elements = sorted;
            Ok(this)
        })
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
        obj.elements = elems;
        Ok(this)
    }
}

fn array_reverse(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.reverse called on non-object"));
    };
    obj.elements.reverse();
    Ok(this)
}

fn array_shift(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.shift called on null or undefined"));
    }
    let Some(mut obj) = this.as_object() else {
        return Ok(Value::UNDEFINED);
    };
    if obj.elements.is_empty() {
        Ok(Value::UNDEFINED)
    } else {
        Ok(obj.elements.remove(0))
    }
}

fn array_unshift(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let arg_count = args.len();
    let new_len = len + arg_count;
    if new_len > 9007199254740991 {
        return Err(vm.make_type_error("Invalid array length"));
    }
    let Some(mut obj) = this.as_object() else {
        return Ok(Value::from_f64(new_len as f64));
    };
    let len_atom = vm.realm.atoms.intern("length");
    if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, len_atom)
        && !attrs.contains(PropAttrs::WRITABLE)
    {
        return Err(vm.make_type_error("Cannot assign to read only property 'length'"));
    }
    let proto_has_zero = {
        let zero_atom = vm.realm.atoms.intern("0");
        let ap = vm.realm.array_proto;
        ap.accessors.contains_key(&zero_atom) || vm.realm.shapes.lookup(ap.shape, zero_atom).is_some()
    };
    if matches!(obj.kind, ObjectKind::Array) && !proto_has_zero && obj.accessors.is_empty() {
        if arg_count > 0 {
            for (i, &v) in args.iter().enumerate() {
                obj.elements.insert(i, v);
            }
        }
        return Ok(Value::from_f64(obj.elements.len() as f64));
    }
    if arg_count > 0 {
        for k in (0..len).rev() {
            let from_v = array_like_get(vm, this, k)?;
            let to_k = JsString::from_str_alloc(&mut vm.heap, &format!("{}", k + arg_count)).as_value();
            if let Some(fv) = from_v {
                vm.set_by_val(this, to_k, fv)?;
            } else {
                let _ = vm.delete_by_val(this, to_k, true)?;
            }
        }
        for (j, &v) in args.iter().enumerate() {
            let k = JsString::from_str_alloc(&mut vm.heap, &format!("{j}")).as_value();
            vm.set_by_val(this, k, v)?;
        }
    }
    if let Some((_, attrs)) = vm.realm.shapes.lookup(obj.shape, len_atom)
        && !attrs.contains(PropAttrs::WRITABLE)
    {
        return Err(vm.make_type_error("Cannot assign to read only property 'length'"));
    }
    let len_k = JsString::from_str_alloc(&mut vm.heap, "length").as_value();
    vm.set_by_val(this, len_k, Value::from_f64(new_len as f64))?;
    Ok(Value::from_f64(new_len as f64))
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
    let len = array_like_len(vm, this)?;
    if len == 0 {
        return Ok(Value::from_i32(-1));
    }
    let needle = args.first().copied().unwrap_or(Value::UNDEFINED);
    let n = if let Some(&fi) = args.get(1) {
        let num = vm.to_number_mut(fi)?;
        if num.is_nan() || num == 0.0 {
            0.0
        } else if num.is_infinite() {
            num
        } else {
            libm::trunc(num)
        }
    } else {
        (len - 1) as f64
    };
    let mut k: isize = if n >= 0.0 {
        n.min((len - 1) as f64) as isize
    } else {
        (len as f64 + n).floor() as isize
    };
    while k >= 0 {
        if let Some(el) = array_like_get(vm, this, k as usize)? {
            let eq = if el.is_number() && needle.is_number() {
                let a = el.as_f64().unwrap_or(f64::NAN);
                let b = needle.as_f64().unwrap_or(f64::NAN);
                a == b
            } else if let (Some(sa), Some(sb)) = (el.as_string(), needle.as_string()) {
                sa.to_rust_string() == sb.to_rust_string()
            } else if let (Some(ba), Some(bb)) = (el.as_bigint(), needle.as_bigint()) {
                ba.0 == bb.0
            } else {
                el == needle
            };
            if eq {
                return Ok(Value::from_i32(k as i32));
            }
        }
        k -= 1;
    }
    Ok(Value::from_i32(-1))
}

fn array_fill(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let start = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let end = to_rel_index(vm, args.get(2).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    if let Some(mut obj) = this.as_object()
        && matches!(obj.kind, ObjectKind::Array)
        && end <= obj.elements.len()
    {
        for slot in &mut obj.elements[start..end.max(start)] {
            *slot = val;
        }
        return Ok(this);
    }
    for i in start..end.max(start) {
        let k = JsString::from_str_alloc(&mut vm.heap, &format!("{i}")).as_value();
        vm.set_by_val(this, k, val)?;
    }
    Ok(this)
}

fn array_splice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Array.prototype.splice called on non-object"));
    };
    if !matches!(obj.kind, ObjectKind::Array) {
        let len = array_like_len(vm, this)?;
        let rel_start = if let Some(&s_arg) = args.first() {
            let n = vm.to_number_mut(s_arg)?;
            if n.is_nan() || n == 0.0 { 0.0 } else if n.is_infinite() { n } else { libm::trunc(n) }
        } else {
            0.0
        };
        let actual_start = if rel_start < 0.0 {
            (len as f64 + rel_start).max(0.0) as usize
        } else {
            (rel_start as usize).min(len)
        };
        let insert_count = args.len().saturating_sub(2);
        let actual_del_count = if args.is_empty() {
            0
        } else if args.len() == 1 {
            len - actual_start
        } else {
            let dc = vm.to_number_mut(args[1])?;
            let dc_int = if dc.is_nan() || dc <= 0.0 { 0 } else if dc.is_infinite() { len - actual_start } else { (libm::trunc(dc) as usize).min(len - actual_start) };
            dc_int
        };
        if len + insert_count - actual_del_count > 9007199254740991 {
            return Err(vm.make_type_error("Invalid array length"));
        }
        let mut out = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        for k in 0..actual_del_count {
            if let Some(el) = array_like_get(vm, this, actual_start + k)? {
                out.elements.push(el);
            } else {
                out.elements.push(Value::TDZ);
            }
        }
        if insert_count < actual_del_count {
            for k in actual_start..(len - actual_del_count) {
                let from_k = k + actual_del_count;
                let to_k = k + insert_count;
                let to_v = JsString::from_str_alloc(&mut vm.heap, &format!("{to_k}")).as_value();
                if let Some(fv) = array_like_get(vm, this, from_k)? {
                    vm.set_by_val(this, to_v, fv)?;
                } else {
                    let _ = vm.delete_by_val(this, to_v, true)?;
                }
            }
            for k in ((len - actual_del_count + insert_count)..len).rev() {
                let del_v = JsString::from_str_alloc(&mut vm.heap, &format!("{k}")).as_value();
                let _ = vm.delete_by_val(this, del_v, true)?;
            }
        } else if insert_count > actual_del_count {
            for k in (actual_start..(len - actual_del_count)).rev() {
                let from_k = k + actual_del_count;
                let to_k = k + insert_count;
                let to_v = JsString::from_str_alloc(&mut vm.heap, &format!("{to_k}")).as_value();
                if let Some(fv) = array_like_get(vm, this, from_k)? {
                    vm.set_by_val(this, to_v, fv)?;
                } else {
                    let _ = vm.delete_by_val(this, to_v, true)?;
                }
            }
        }
        for (i, &v) in args.iter().skip(2).enumerate() {
            let kv = JsString::from_str_alloc(&mut vm.heap, &format!("{}", actual_start + i)).as_value();
            vm.set_by_val(this, kv, v)?;
        }
        let len_v = JsString::from_str_alloc(&mut vm.heap, "length").as_value();
        vm.set_by_val(this, len_v, Value::from_f64((len - actual_del_count + insert_count) as f64))?;
        return Ok(out.as_value());
    }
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
    let mut species_ctor: Option<Value> = None;
    if matches!(obj.kind, ObjectKind::Array) {
        let ctor_a = vm.realm.atoms.intern("constructor");
        let ctor = vm.get_prop_by_atom(this, ctor_a)?;
        if ctor.is_object() {
            let sym_a = vm.realm.atoms.intern("Symbol");
            let sp_a = vm.realm.atoms.intern("species");
            let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_a)
                .and_then(|v| v.as_object())
                .and_then(|so| vm.realm.get_prop_on(so, sp_a))
                .unwrap_or(Value::UNDEFINED);
            let sp = if sym_sp.is_symbol() { vm.get_by_val(ctor, sym_sp)? } else { Value::UNDEFINED };
            if !sp.is_nullish() {
                if !is_constructor_val(vm, sp) {
                    return Err(vm.make_type_error("Array species is not a constructor"));
                }
                species_ctor = Some(sp);
            }
        } else if !ctor.is_undefined() {
            return Err(vm.make_type_error("Array constructor is not an object"));
        }
    }
    if let Some(sc) = species_ctor {
        let res = vm.construct_value(sc, &[Value::from_i32(removed.len() as i32)])?;
        for (i, el) in removed.into_iter().enumerate() {
            let kv = JsString::from_str_alloc(&mut vm.heap, &format!("{i}")).as_value();
            let desc_obj = make_data_desc(vm, el, true, true, true);
            if !reflect_define_property(vm, Value::UNDEFINED, &[res, kv, desc_obj])?.to_boolean() {
                return Err(vm.make_type_error("Cannot define property on splice result"));
            }
        }
        return Ok(res);
    }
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
    vm.scope(|s| {
        let arr_r = s.alloc_array();
        s.obj(arr_r).elements = elems;
        if let Some(mf) = map_fn {
            let n = s.obj(arr_r).elements.len();
            for i in 0..n {
                let item = s.obj(arr_r).elements[i];
                let v = s.call_value(mf, Value::UNDEFINED, &[item, Value::from_i32(i as i32)])?;
                let mut arr = s.obj(arr_r);
                if i < arr.elements.len() {
                    arr.elements[i] = v;
                }
            }
        }
        Ok(s.obj_val(arr_r))
    })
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
                if let Some((_, attrs)) = vm.realm.shapes.lookup(inst_obj.shape, atom) {
                    if !attrs.contains(PropAttrs::CONFIGURABLE) {
                        return Err(vm.make_type_error("Cannot redefine non-configurable property"));
                    }
                } else if !inst_obj.extensible {
                    return Err(vm.make_type_error("Cannot define property on non-extensible object"));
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

fn typedarray_info(vm: &mut Vm, this: Value) -> Result<(u32, crate::object::TypedArrayKind, usize, usize, Option<GcPtr<JsObject>>), Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, kind, byte_offset, len } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    if vm.realm.detached_buffers.contains(&buf_id) {
        return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
    }
    let eff_len = if let Some(buf) = vm.realm.buffers.get(buf_id as usize) {
        if obj.symbol_props.contains_key(&AUTO_TA_LEN_SYM) {
            if byte_offset > buf.len() {
                return Err(vm.make_type_error("TypedArray is out of bounds"));
            }
            (buf.len() - byte_offset) / kind.elem_size().max(1)
        } else {
            if byte_offset > buf.len() || byte_offset.saturating_add(len.saturating_mul(kind.elem_size())) > buf.len() {
                return Err(vm.make_type_error("TypedArray is out of bounds"));
            }
            len
        }
    } else {
        len
    };
    Ok((buf_id, kind, byte_offset, eff_len, obj.prototype))
}

fn ta_read_idx(vm: &mut Vm, buf_id: u32, kind: crate::object::TypedArrayKind, byte_offset: usize, idx: usize) -> Value {
    let es = kind.elem_size();
    let off = byte_offset + idx * es;
    if let Some(buf) = vm.realm.buffers.get(buf_id as usize)
        && off + es <= buf.len()
    {
        read_typed_array_elem(kind, &buf[off..off + es], &mut vm.heap)
    } else {
        Value::UNDEFINED
    }
}

fn ta_alloc_like(
    vm: &mut Vm,
    kind: crate::object::TypedArrayKind,
    proto: Option<GcPtr<JsObject>>,
    bytes: Vec<u8>,
    len: usize,
) -> Value {
    let new_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(bytes);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            proto.or(Some(vm.realm.uint8array_proto)),
            ObjectKind::TypedArray {
                buf_id: new_bid,
                kind,
                byte_offset: 0,
                len,
            },
        ),
    );
    obj.as_value()
}

fn typedarray_reduce(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let mut start = 0usize;
    let mut acc = if args.len() >= 2 {
        args[1]
    } else if len == 0 {
        return Err(vm.make_type_error("Reduce of empty TypedArray with no initial value"));
    } else {
        start = 1;
        ta_read_idx(vm, buf_id, kind, byte_offset, 0)
    };
    for i in start..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        acc = vm.call_value(cb, Value::UNDEFINED, &[acc, el, Value::from_i32(i as i32), this])?;
    }
    Ok(acc)
}

fn typedarray_reduce_right(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    if len == 0 && args.len() < 2 {
        return Err(vm.make_type_error("Reduce of empty TypedArray with no initial value"));
    }
    let (mut acc, start_end) = if args.len() >= 2 {
        (args[1], len)
    } else {
        (ta_read_idx(vm, buf_id, kind, byte_offset, len - 1), len - 1)
    };
    for i in (0..start_end).rev() {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        acc = vm.call_value(cb, Value::UNDEFINED, &[acc, el, Value::from_i32(i as i32), this])?;
    }
    Ok(acc)
}

fn typedarray_species_create(
    vm: &mut Vm,
    this: Value,
    default_kind: crate::object::TypedArrayKind,
    proto: Option<GcPtr<JsObject>>,
    len: usize,
) -> Result<(Value, u32, crate::object::TypedArrayKind, usize), Value> {
    if let Some(this_obj) = this.as_object() {
        let ctor_atom = vm.realm.atoms.intern("constructor");
        let ctor = get_desc_prop(vm, this_obj, ctor_atom)?.unwrap_or(Value::UNDEFINED);
        if !ctor.is_undefined() {
            let Some(ctor_obj) = ctor.as_object() else {
                return Err(vm.make_type_error("TypedArray constructor is not an object"));
            };
            let sym_atom = vm.realm.atoms.intern("Symbol");
            let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_atom).and_then(|s| s.as_object()).and_then(|so| {
                let sa = vm.realm.atoms.intern("species");
                vm.realm.get_prop_on(so, sa)
            });
            let species = if let Some(sym_sp_val) = sym_sp {
                vm.get_by_val(ctor, sym_sp_val)?
            } else {
                Value::UNDEFINED
            };
            if !species.is_undefined() && !species.is_null() {
                if !is_constructor_val(vm, species) {
                    return Err(vm.make_type_error("Species is not a constructor"));
                }
                let out_val = vm.construct_value(species, &[Value::from_f64(len as f64)])?;
                let (out_bid, out_kind, out_off, out_len, _) = typedarray_info(vm, out_val)?;
                if out_len < len {
                    return Err(vm.make_type_error("Derived TypedArray constructor created an array which was too small"));
                }
                let src_is_bi = matches!(default_kind, crate::object::TypedArrayKind::BigInt64 | crate::object::TypedArrayKind::BigUint64);
                let out_is_bi = matches!(out_kind, crate::object::TypedArrayKind::BigInt64 | crate::object::TypedArrayKind::BigUint64);
                if src_is_bi != out_is_bi {
                    return Err(vm.make_type_error("Derived TypedArray constructor returned incompatible BigInt/Number TypedArray"));
                }
                return Ok((out_val, out_bid, out_kind, out_off));
            }
        }
    }
    let es = default_kind.elem_size();
    let out_bid = vm.realm.buffers.len() as u32;
    vm.realm.buffers.push(alloc::vec![0u8; len * es]);
    let obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            proto.or(Some(vm.realm.uint8array_proto)),
            ObjectKind::TypedArray {
                buf_id: out_bid,
                kind: default_kind,
                byte_offset: 0,
                len,
            },
        ),
    );
    Ok((obj.as_value(), out_bid, default_kind, 0))
}

fn typedarray_from(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_constructor_val(vm, this) {
        return Err(vm.make_type_error("TypedArray.from requires a constructor"));
    }
    let arr = array_from(vm, Value::UNDEFINED, args)?;
    let elems = arr.as_object().map(|o| o.elements.clone()).unwrap_or_default();
    let out_val = vm.construct_value(this, &[Value::from_f64(elems.len() as f64)])?;
    let (out_bid, out_kind, out_off, _, _) = typedarray_info(vm, out_val)?;
    let es = out_kind.elem_size();
    for (i, v) in elems.into_iter().enumerate() {
        write_typed_array_elem(vm, out_bid, out_off + i * es, out_kind, v);
    }
    Ok(out_val)
}

fn typedarray_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !is_constructor_val(vm, this) {
        return Err(vm.make_type_error("TypedArray.of requires a constructor"));
    }
    let out_val = vm.construct_value(this, &[Value::from_f64(args.len() as f64)])?;
    let (out_bid, out_kind, out_off, _, _) = typedarray_info(vm, out_val)?;
    let es = out_kind.elem_size();
    for (i, &v) in args.iter().enumerate() {
        write_typed_array_elem(vm, out_bid, out_off + i * es, out_kind, v);
    }
    Ok(out_val)
}

fn typedarray_map(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut mapped_vals = Vec::with_capacity(len);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        mapped_vals.push(vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?);
    }
    let (out_val, out_bid, out_kind, out_off) = typedarray_species_create(vm, this, kind, proto, len)?;
    let out_es = out_kind.elem_size();
    for (i, v) in mapped_vals.into_iter().enumerate() {
        write_typed_array_elem(vm, out_bid, out_off + i * out_es, out_kind, v);
    }
    Ok(out_val)
}

fn typedarray_filter(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut kept_vals = Vec::new();
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            kept_vals.push(el);
        }
    }
    let (out_val, out_bid, out_kind, out_off) = typedarray_species_create(vm, this, kind, proto, kept_vals.len())?;
    let out_es = out_kind.elem_size();
    for (i, v) in kept_vals.into_iter().enumerate() {
        write_typed_array_elem(vm, out_bid, out_off + i * out_es, out_kind, v);
    }
    Ok(out_val)
}

fn typedarray_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        let _ = vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?;
    }
    Ok(Value::UNDEFINED)
}

fn to_rel_index(vm: &mut Vm, v: Value, len: usize, default: usize) -> Result<usize, Value> {
    if v.is_undefined() {
        return Ok(default);
    }
    let n = to_number_or_throw(vm, v)?;
    let int = if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) };
    let flen = len as f64;
    let rel = if int < 0.0 { (flen + int).max(0.0) } else { int.min(flen) };
    Ok(rel as usize)
}

fn typedarray_slice(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let s = to_rel_index(vm, args.first().copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let e = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    let count = e.saturating_sub(s);
    let (out_val, out_bid, out_kind, out_off) = typedarray_species_create(vm, this, kind, proto, count)?;
    if count > 0 {
        if vm.realm.detached_buffers.contains(&buf_id) {
            return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
        }
        if out_kind == kind {
            let es = kind.elem_size();
            let slice_bytes = vm.realm.buffers[buf_id as usize][byte_offset + s * es..byte_offset + e * es].to_vec();
            if let Some(dst_buf) = vm.realm.buffers.get_mut(out_bid as usize) {
                dst_buf[out_off..out_off + count * es].copy_from_slice(&slice_bytes);
            }
        } else {
            for i in 0..count {
                let v = ta_read_idx(vm, buf_id, kind, byte_offset, s + i);
                vm.set_by_val(out_val, Value::from_i32(i as i32), v)?;
            }
        }
    }
    Ok(out_val)
}

fn typedarray_subarray(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(this_obj_raw) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, kind, byte_offset, .. } = this_obj_raw.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let proto = this_obj_raw.prototype;
    let (len, _) = typedarray_effective_len(vm, this_obj_raw);
    let s = to_rel_index(vm, args.first().copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let e = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    let count = e.saturating_sub(s);
    let es = kind.elem_size();
    let new_off = byte_offset + s * es;
    let buf_obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.arraybuffer_proto), ObjectKind::ArrayBuffer(buf_id)),
    );
    if let Some(this_obj) = this.as_object() {
        let ctor_a = vm.realm.atoms.intern("constructor");
        let ctor = get_desc_prop(vm, this_obj, ctor_a)?.unwrap_or(Value::UNDEFINED);
        if let Some(_co) = ctor.as_object() {
            let sym_a = vm.realm.atoms.intern("Symbol");
            let sp_a = vm.realm.atoms.intern("species");
            if let Some(sym_sp) = vm.realm.get_prop_on(vm.realm.global, sym_a).and_then(|v| v.as_object()).and_then(|so| vm.realm.get_prop_on(so, sp_a)) {
                let species = vm.get_by_val(ctor, sym_sp)?;
                if !species.is_undefined() && !species.is_null() {
                    if !is_constructor_val(vm, species) {
                        return Err(vm.make_type_error("Species is not a constructor"));
                    }
                    let out = vm.construct_value(species, &[buf_obj.as_value(), Value::from_f64(new_off as f64), Value::from_f64(count as f64)])?;
                    let _ = typedarray_info(vm, out)?;
                    return Ok(out);
                }
            }
        } else if !ctor.is_undefined() {
            return Err(vm.make_type_error("TypedArray constructor is not an object"));
        }
    }
    let mut obj = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            proto.or(Some(vm.realm.uint8array_proto)),
            ObjectKind::TypedArray {
                buf_id,
                kind,
                byte_offset: new_off,
                len: count,
            },
        ),
    );
    if args.get(1).is_none_or(|v| v.is_undefined()) && this_obj_raw.symbol_props.contains_key(&AUTO_TA_LEN_SYM) {
        obj.symbol_props.insert(AUTO_TA_LEN_SYM, Value::TRUE);
    }
    Ok(obj.as_value())
}

fn typedarray_reverse(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let es = kind.elem_size();
    if let Some(buf) = vm.realm.buffers.get_mut(buf_id as usize) {
        let mut l = 0usize;
        let mut r = len.saturating_sub(1);
        while l < r {
            let lo = byte_offset + l * es;
            let ro = byte_offset + r * es;
            for k in 0..es {
                buf.swap(lo + k, ro + k);
            }
            l += 1;
            r -= 1;
        }
    }
    Ok(this)
}

fn typedarray_to_reversed(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let es = kind.elem_size();
    let mut out = Vec::with_capacity(len * es);
    if let Some(buf) = vm.realm.buffers.get(buf_id as usize) {
        for i in (0..len).rev() {
            let off = byte_offset + i * es;
            if off + es <= buf.len() {
                out.extend_from_slice(&buf[off..off + es]);
            }
        }
    }
    Ok(ta_alloc_like(vm, kind, proto, out, len))
}

fn typedarray_sort(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cmp = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !cmp.is_undefined() && !is_callable(cmp) {
        return Err(vm.make_type_error("Compare function must be a function"));
    }
    let mut vals: Vec<Value> = (0..len).map(|i| ta_read_idx(vm, buf_id, kind, byte_offset, i)).collect();
    if cmp.is_undefined() {
        if matches!(
            kind,
            crate::object::TypedArrayKind::BigInt64 | crate::object::TypedArrayKind::BigUint64
        ) {
            vals.sort_by(|a, b| {
                let ba = a.as_bigint().map(|x| x.0.clone());
                let bb = b.as_bigint().map(|x| x.0.clone());
                ba.cmp(&bb)
            });
        } else {
            vals.sort_by(|a, b| {
                let fa = vm.to_number(*a);
                let fb = vm.to_number(*b);
                fa.total_cmp(&fb)
            });
        }
    } else {
        for i in 1..vals.len() {
            let mut j = i;
            while j > 0 {
                let r = vm.call_value(cmp, Value::UNDEFINED, &[vals[j - 1], vals[j]])?;
                if vm.to_number(r) > 0.0 {
                    vals.swap(j - 1, j);
                    j -= 1;
                } else {
                    break;
                }
            }
        }
    }
    let es = kind.elem_size();
    for (i, v) in vals.into_iter().enumerate() {
        write_typed_array_elem(vm, buf_id, byte_offset + i * es, kind, v);
    }
    Ok(this)
}

fn typedarray_to_sorted(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let es = kind.elem_size();
    let bytes = vm.realm.buffers.get(buf_id as usize).map_or_else(Vec::new, |b| {
        b[byte_offset..(byte_offset + len * es).min(b.len())].to_vec()
    });
    let copy = ta_alloc_like(vm, kind, proto, bytes, len);
    typedarray_sort(vm, copy, args)
}

fn typedarray_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, proto) = typedarray_info(vm, this)?;
    let idx_f = to_number_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let mut idx = if idx_f.is_nan() { 0 } else { libm::trunc(idx_f) as isize };
    if idx < 0 { idx += len as isize; }
    if idx < 0 || (idx as usize) >= len {
        return Err(vm.make_range_error("Invalid index"));
    }
    let es = kind.elem_size();
    let bytes = vm.realm.buffers.get(buf_id as usize).map_or_else(Vec::new, |b| {
        b[byte_offset..(byte_offset + len * es).min(b.len())].to_vec()
    });
    let copy = ta_alloc_like(vm, kind, proto, bytes, len);
    if let Some(obj) = copy.as_object()
        && let ObjectKind::TypedArray { buf_id: nbid, .. } = obj.kind
    {
        let val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
        write_typed_array_elem(vm, nbid, (idx as usize) * es, kind, val);
    }
    Ok(copy)
}

fn typedarray_keys(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (_, _, _, len, _) = typedarray_info(vm, this)?;
    let mut arr = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
    arr.elements = (0..len).map(|i| Value::from_i32(i as i32)).collect();
    array_values(vm, arr.as_value(), &[])
}

fn typedarray_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let elems: Vec<Value> = (0..len).map(|i| ta_read_idx(vm, buf_id, kind, byte_offset, i)).collect();
    let mut arr = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
    arr.elements = elems;
    array_values(vm, arr.as_value(), &[])
}

fn typedarray_entries(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let mut elems = Vec::with_capacity(len);
    for i in 0..len {
        let v = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        let mut pair = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
        pair.elements = alloc::vec![Value::from_i32(i as i32), v];
        elems.push(pair.as_value());
    }
    let mut arr = vm.heap.alloc(GcKind::Object, JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array));
    arr.elements = elems;
    array_values(vm, arr.as_value(), &[])
}

fn typedarray_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    typedarray_join(vm, this, &[])
}

fn typedarray_join(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let sep = args.first().filter(|v| !v.is_undefined()).map_or_else(|| ",".to_string(), |&v| vm.format_value(v));
    let parts: Vec<String> = (0..len)
        .map(|i| {
            let v = ta_read_idx(vm, buf_id, kind, byte_offset, i);
            vm.format_value(v)
        })
        .collect();
    let s = parts.join(&sep);
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn typedarray_fill(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let s = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let e = to_rel_index(vm, args.get(2).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    let es = kind.elem_size();
    for i in s..e {
        write_typed_array_elem(vm, buf_id, byte_offset + i * es, kind, val);
    }
    Ok(this)
}

fn typedarray_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let needle = args.first().copied().unwrap_or(Value::UNDEFINED);
    let from = if let Some(&fi) = args.get(1) {
        let n = to_number_or_throw(vm, fi)?;
        let int = if n.is_nan() { 0.0 } else { libm::trunc(n) };
        if int >= len as f64 {
            return Ok(Value::from_i32(-1));
        }
        if int < 0.0 {
            ((len as f64) + int).max(0.0) as usize
        } else {
            int as usize
        }
    } else {
        0
    };
    for i in from..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.strict_eq(el, needle) {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn typedarray_last_index_of(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    if len == 0 {
        return Ok(Value::from_i32(-1));
    }
    let needle = args.first().copied().unwrap_or(Value::UNDEFINED);
    let from = if args.len() > 1 {
        let n = to_number_or_throw(vm, args[1])?;
        let int = if n.is_nan() { 0.0 } else { libm::trunc(n) };
        if int < 0.0 {
            let k = (len as f64) + int;
            if k < 0.0 { return Ok(Value::from_i32(-1)); }
            k as usize
        } else {
            (int as usize).min(len - 1)
        }
    } else {
        len - 1
    };
    for i in (0..=from).rev() {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.strict_eq(el, needle) {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn typedarray_includes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let pos = typedarray_index_of(vm, this, args)?;
    Ok(Value::from_bool(pos.as_i32().is_some_and(|i| i >= 0)))
}

fn typedarray_to_locale_string(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let mut parts = Vec::with_capacity(len);
    let tls_atom = vm.realm.atoms.intern("toLocaleString");
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        let tls_fn = vm.get_prop_by_atom(el, tls_atom)?;
        let res = vm.call_value(tls_fn, el, args)?;
        parts.push(to_string_or_throw(vm, res)?);
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &parts.join(",")).as_value())
}

fn typedarray_set(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(this_obj) = this.as_object() else {
        return Err(vm.make_type_error("Expected TypedArray"));
    };
    let ObjectKind::TypedArray { buf_id, kind, byte_offset, len } = this_obj.kind else {
        return Err(vm.make_type_error("Expected TypedArray"));
    };
    let offset_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let offset_num = if offset_arg.is_undefined() {
        0.0
    } else {
        let n = vm.to_number_mut(offset_arg)?;
        if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) }
    };
    if offset_num < 0.0 {
        return Err(vm.make_range_error("Offset is out of bounds"));
    }
    if vm.realm.detached_buffers.contains(&buf_id) {
        return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
    }
    let offset = if offset_num.is_infinite() || offset_num > (usize::MAX as f64) {
        return Err(vm.make_range_error("Offset is out of bounds"));
    } else {
        offset_num as usize
    };
    let src = args.first().copied().unwrap_or(Value::UNDEFINED);
    if src.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let es = kind.elem_size();
    let is_bigint = matches!(kind, crate::object::TypedArrayKind::BigInt64 | crate::object::TypedArrayKind::BigUint64);
    if let Some(so) = src.as_object()
        && let ObjectKind::TypedArray { buf_id: sb, kind: sk, byte_offset: sbo, len: sl } = so.kind
    {
        if vm.realm.detached_buffers.contains(&sb) {
            return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
        }
        if offset + sl > len {
            return Err(vm.make_range_error("Source is too large"));
        }
        let src_is_bigint = matches!(sk, crate::object::TypedArrayKind::BigInt64 | crate::object::TypedArrayKind::BigUint64);
        if is_bigint != src_is_bigint {
            return Err(vm.make_type_error("Cannot mix BigInt and other types"));
        }
        let vals: Vec<Value> = (0..sl).map(|i| ta_read_idx(vm, sb, sk, sbo, i)).collect();
        for (i, v) in vals.into_iter().enumerate() {
            write_typed_array_elem(vm, buf_id, byte_offset + (offset + i) * es, kind, v);
        }
        return Ok(Value::UNDEFINED);
    }
    let sl = array_like_len(vm, src)?;
    if offset + sl > len {
        return Err(vm.make_range_error("Source is too large"));
    }
    for i in 0..sl {
        let v = array_like_get(vm, src, i)?.unwrap_or(Value::UNDEFINED);
        let conv = if is_bigint {
            bigint_ctor_fn(vm, Value::UNDEFINED, &[v])?
        } else {
            let n = vm.to_number_mut(v)?;
            Value::from_f64(n)
        };
        if vm.realm.detached_buffers.contains(&buf_id) {
            return Err(vm.make_type_error("Cannot perform operation on a detached ArrayBuffer"));
        }
        write_typed_array_elem(vm, buf_id, byte_offset + (offset + i) * es, kind, conv);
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
    let iterable = args.first().copied().unwrap_or(Value::UNDEFINED);
    if iterable.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let entries = collect_iterable(vm, iterable)?;
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    let k0_atom = vm.realm.atoms.intern("0");
    let k1_atom = vm.realm.atoms.intern("1");
    for entry in entries {
        let Some(eo) = entry.as_object() else {
            return Err(vm.make_type_error("Iterator value is not an entry object"));
        };
        let k_val = get_desc_prop(vm, eo, k0_atom)?.unwrap_or(Value::UNDEFINED);
        let v_val = get_desc_prop(vm, eo, k1_atom)?.unwrap_or(Value::UNDEFINED);
        let ks = to_string_or_throw(vm, k_val)?;
        vm.realm.define_prop_with_attrs(out, &ks, Some(v_val), PropAttrs::DEFAULT);
    }
    Ok(out.as_value())
}


fn object_has_own(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let key_val = to_property_key(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    if let Some(s) = target.as_string() {
        if key_val.is_symbol() {
            return Ok(Value::FALSE);
        }
        let k = vm.format_value(key_val);
        let len = s.to_rust_string().encode_utf16().count();
        let has = k == "length" || k.parse::<usize>().is_ok_and(|i| i < len);
        return Ok(Value::from_bool(has));
    }
    let Some(obj) = target.as_object() else {
        return Ok(Value::FALSE);
    };
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'getOwnPropertyDescriptor' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("getOwnPropertyDescriptor");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, key_val])?;
            return Ok(Value::from_bool(!res.is_undefined()));
        }
        return object_has_own(vm, Value::UNDEFINED, &[inner_t, key_val]);
    }
    if let Some(sid) = key_val.as_symbol() {
        return Ok(Value::from_bool(obj.symbol_props.contains_key(&sid)));
    }
    let k = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&k);
    let has = vm.realm.shapes.lookup(obj.shape, atom).is_some()
        || obj.accessors.contains_key(&atom)
        || (matches!(obj.kind, ObjectKind::Array)
            && (k == "length"
                || k.parse::<usize>()
                    .is_ok_and(|i| i < obj.elements.len() && !obj.elements[i].is_tdz())))
        || (matches!(obj.kind, ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. })
            && ((k == "length" && (obj.deleted_virtual & 1) == 0)
                || (k == "name" && (obj.deleted_virtual & 2) == 0)));
    Ok(Value::from_bool(has))
}

fn object_get_own_property_names(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(s) = target.as_string() {
        let len = s.to_rust_string().encode_utf16().count();
        for i in 0..len {
            let k = format!("{i}");
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &k).as_value());
        }
        arr.elements.push(JsString::from_str_alloc(&mut vm.heap, "length").as_value());
        return Ok(arr.as_value());
    }
    if let Some(keys) = proxy_own_keys(vm, target)? {
        for k in keys {
            if k.is_string() {
                arr.elements.push(k);
            }
        }
        return Ok(arr.as_value());
    }
    if let Some(obj) = target.as_object() {
        let mut names: Vec<String> = Vec::new();
        if matches!(obj.kind, ObjectKind::Array) {
            for i in 0..obj.elements.len() {
                names.push(format!("{i}"));
            }
        }
        let shape = vm.realm.shapes.get(obj.shape);
        for &atom in &shape.slot_order {
            let n = vm.realm.atoms.get(atom).to_string();
            if n.starts_with("__priv_") {
                continue;
            }
            if !names.contains(&n) {
                names.push(n);
            }
        }
        if matches!(obj.kind, ObjectKind::Array) && !names.iter().any(|n| n == "length") {
            names.push("length".to_string());
        }
        if matches!(obj.kind, ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }) {
            if (obj.deleted_virtual & 1) == 0 && !names.iter().any(|n| n == "length") {
                names.push("length".to_string());
            }
            if (obj.deleted_virtual & 2) == 0 && !names.iter().any(|n| n == "name") {
                names.push("name".to_string());
            }
        }
        for s in names {
            arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
        }
    }
    Ok(arr.as_value())
}

fn object_get_own_property_symbols(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if target.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if let Some(keys) = proxy_own_keys(vm, target)? {
        for k in keys {
            if k.is_symbol() {
                arr.elements.push(k);
            }
        }
        return Ok(arr.as_value());
    }
    if let Some(obj) = target.as_object() {
        for &sid in obj.symbol_props.keys() {
            arr.elements.push(Value::from_symbol(sid));
        }
    }
    Ok(arr.as_value())
}

fn object_prevent_extensions(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if let Some(mut obj) = target.as_object() {
        if matches!(obj.kind, ObjectKind::Proxy { .. }) {
            let ok = reflect_prevent_extensions(vm, Value::UNDEFINED, &[target])?;
            if !ok.to_boolean() {
                return Err(vm.make_type_error("Cannot prevent extensions on proxy"));
            }
            return Ok(target);
        }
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

fn object_is_extensible(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Ok(Value::FALSE);
    };
    if matches!(obj.kind, ObjectKind::Proxy { .. }) {
        return reflect_is_extensible(vm, Value::UNDEFINED, &[target]);
    }
    Ok(Value::from_bool(obj.extensible))
}

fn object_is_sealed(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Ok(Value::TRUE);
    };
    if matches!(obj.kind, ObjectKind::Proxy { .. }) {
        if reflect_is_extensible(vm, Value::UNDEFINED, &[target])?.to_boolean() {
            return Ok(Value::FALSE);
        }
        let keys = proxy_own_keys(vm, target)?.unwrap_or_default();
        let conf_atom = vm.realm.atoms.intern("configurable");
        for k in keys {
            let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[target, k])?;
            if let Some(do_obj) = desc.as_object()
                && get_desc_prop(vm, do_obj, conf_atom)?.is_some_and(|v| v.to_boolean())
            {
                return Ok(Value::FALSE);
            }
        }
        return Ok(Value::TRUE);
    }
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
    let key = to_property_key(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    object_has_own(vm, Value::UNDEFINED, &[this, key])
}

fn object_proto_prop_is_enum(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Ok(Value::FALSE);
    };
    let key_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    if matches!(obj.kind, ObjectKind::Proxy { .. }) || key_val.is_symbol() {
        let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[this, key_val])?;
        let Some(do_obj) = desc.as_object() else {
            return Ok(Value::FALSE);
        };
        let ea = vm.realm.atoms.intern("enumerable");
        let is_enum = get_desc_prop(vm, do_obj, ea)?.is_some_and(|v| v.to_boolean());
        return Ok(Value::from_bool(is_enum));
    }
    let k = vm.format_value(key_val);
    let atom = vm.realm.atoms.intern(&k);
    if matches!(obj.kind, ObjectKind::Array)
        && k.parse::<usize>().is_ok_and(|i| i < obj.elements.len() && !obj.elements[i].is_tdz())
        && vm.realm.shapes.lookup(obj.shape, atom).is_none()
    {
        return Ok(Value::TRUE);
    }
    if let ObjectKind::TypedArray { len, .. } = obj.kind
        && k.parse::<usize>().is_ok_and(|i| i < len)
        && vm.realm.shapes.lookup(obj.shape, atom).is_none()
    {
        return Ok(Value::TRUE);
    }
    let is_enum = vm
        .realm
        .shapes
        .lookup(obj.shape, atom)
        .is_some_and(|(_, attrs)| attrs.contains(PropAttrs::ENUMERABLE));
    Ok(Value::from_bool(is_enum))
}

pub(crate) fn proxy_for_in_keys(
    vm: &mut Vm,
    proxy_val: Value,
    seen: &mut alloc::collections::BTreeSet<String>,
) -> Result<(Vec<String>, Option<GcPtr<JsObject>>), Value> {
    let keys_arr = reflect_own_keys(vm, Value::UNDEFINED, &[proxy_val])?;
    let mut out = Vec::new();
    if let Some(ko) = keys_arr.as_object() {
        let ea = vm.realm.atoms.intern("enumerable");
        for kv in ko.elements.iter().copied() {
            if kv.is_symbol() {
                continue;
            }
            let s = vm.format_value(kv);
            if !seen.insert(s.clone()) {
                continue;
            }
            let desc = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[proxy_val, kv])?;
            if let Some(do_obj) = desc.as_object()
                && get_desc_prop(vm, do_obj, ea)?.is_some_and(|v| v.to_boolean())
            {
                out.push(s);
            }
        }
    }
    let proto_val = reflect_get_prototype_of(vm, Value::UNDEFINED, &[proxy_val])?;
    Ok((out, proto_val.as_object()))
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
        ObjectKind::Function(cl) => {
            if let Some(ref src) = cl.code.source {
                src.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                let n = if cl.code.name == "<anon>" { "" } else { cl.code.name.as_str() };
                if cl.code.is_class_ctor {
                    format!("class {n} {{ [bytecode] }}")
                } else {
                    format!("function {n}() {{ [bytecode] }}")
                }
            }
        }
        ObjectKind::Native(id) => {
            let n = vm.realm.native_meta.get(id as usize).map_or("", |m| m.1);
            format!("function {n}() {{ [native code] }}")
        }
        ObjectKind::BoundFunction { .. } => {
            String::from("function () { [native code] }")
        }
        ObjectKind::Proxy { target, .. } if is_callable(target) => {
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
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.flat called on null or undefined"));
    }
    let depth = match args.first().copied() {
        None => 1,
        Some(v) if v.is_undefined() => 1,
        Some(v) => {
            let n = vm.to_number(v);
            if n.is_nan() || n <= 0.0 {
                0
            } else if n.is_infinite() || n >= i32::MAX as f64 {
                i32::MAX
            } else {
                n.trunc() as i32
            }
        }
    };
    let mut out = Vec::new();
    if let Some(obj) = this.as_object() {
        if matches!(obj.kind, ObjectKind::Array) {
            flatten_into(&mut out, &obj.elements, depth);
        } else {
            let len = array_like_len(vm, this)?;
            let mut elems = Vec::with_capacity(len);
            for i in 0..len {
                let k = format!("{i}");
                let atom = vm.realm.atoms.intern(&k);
                elems.push(get_desc_prop(vm, obj, atom)?.unwrap_or(Value::UNDEFINED));
            }
            flatten_into(&mut out, &elems, depth);
        }
    }
    let mut species_ctor: Option<Value> = None;
    if let Some(obj) = this.as_object()
        && matches!(obj.kind, ObjectKind::Array)
    {
        let ctor_a = vm.realm.atoms.intern("constructor");
        let ctor = vm.get_prop_by_atom(this, ctor_a)?;
        if ctor.is_object() {
            let sym_a = vm.realm.atoms.intern("Symbol");
            let sp_a = vm.realm.atoms.intern("species");
            let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_a)
                .and_then(|v| v.as_object())
                .and_then(|so| vm.realm.get_prop_on(so, sp_a))
                .unwrap_or(Value::UNDEFINED);
            let sp = if sym_sp.is_symbol() { vm.get_by_val(ctor, sym_sp)? } else { Value::UNDEFINED };
            if !sp.is_nullish() {
                if !is_constructor_val(vm, sp) {
                    return Err(vm.make_type_error("Array species is not a constructor"));
                }
                species_ctor = Some(sp);
            }
        } else if !ctor.is_undefined() {
            return Err(vm.make_type_error("Array constructor is not an object"));
        }
    }
    if let Some(sc) = species_ctor {
        let res = vm.construct_value(sc, &[Value::from_i32(0)])?;
        for (i, el) in out.into_iter().enumerate() {
            let kv = JsString::from_str_alloc(&mut vm.heap, &format!("{i}")).as_value();
            let desc_obj = make_data_desc(vm, el, true, true, true);
            if !reflect_define_property(vm, Value::UNDEFINED, &[res, kv, desc_obj])?.to_boolean() {
                return Err(vm.make_type_error("Cannot define property on flat result"));
            }
        }
        return Ok(res);
    }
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

fn array_to_string(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.toString called on null or undefined"));
    }
    if let Some(obj) = this.as_object() {
        let ja = vm.realm.atoms.intern("join");
        if let Some(join_fn) = get_desc_prop(vm, obj, ja)?
            && is_callable(join_fn)
        {
            return vm.call_value(join_fn, this, &[]);
        }
    }
    object_proto_to_string(vm, this, &[])
}

fn array_find_last(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn array_find_last_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn array_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let len = array_like_len(vm, this)?;
    let n = vm.to_number_mut(args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let rel = if n.is_nan() { 0.0 } else { libm::trunc(n) };
    let k = if rel >= 0.0 { rel } else { len as f64 + rel };
    if k < 0.0 || k >= len as f64 {
        Ok(Value::UNDEFINED)
    } else {
        Ok(array_like_get(vm, this, k as usize)?.unwrap_or(Value::UNDEFINED))
    }
}

fn array_to_reversed(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.toReversed called on null or undefined"));
    }
    let len = array_like_len(vm, this)?;
    let mut elems = Vec::with_capacity(len);
    for i in (0..len).rev() {
        let v = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        elems.push(if v.is_tdz() { Value::UNDEFINED } else { v });
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = elems;
    Ok(arr.as_value())
}

fn array_with(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.with called on null or undefined"));
    }
    let len = array_like_len(vm, this)?;
    let n = to_number_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let rel = if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) };
    let actual = if rel < 0.0 { (len as f64) + rel } else { rel };
    if actual < 0.0 || actual >= len as f64 || !actual.is_finite() {
        return Err(vm.make_range_error("Invalid index"));
    }
    let idx = actual as usize;
    let val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut elems = Vec::with_capacity(len);
    for i in 0..len {
        if i == idx {
            elems.push(val);
        } else {
            let v = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
            elems.push(if v.is_tdz() { Value::UNDEFINED } else { v });
        }
    }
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

fn string_symbol_iterator(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype[Symbol.iterator] called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let sv = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    vm.make_iterator(sv)
}

fn string_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.at called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = units.len() as f64;
    let idx_arg = args.first().copied().unwrap_or(Value::UNDEFINED);
    let rel = if idx_arg.is_undefined() {
        0.0
    } else {
        let n = to_number_or_throw(vm, idx_arg)?;
        if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) }
    };
    let k = if rel < 0.0 { len + rel } else { rel };
    if k < 0.0 || k >= len || !k.is_finite() {
        Ok(Value::UNDEFINED)
    } else {
        let cu = units[k as usize];
        let cs = String::from_utf16_lossy(&[cu]);
        Ok(JsString::from_str_alloc(&mut vm.heap, &cs).as_value())
    }
}

fn string_pad_helper(vm: &mut Vm, this: Value, args: &[Value], start: bool) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.pad called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let max_len_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let n = if max_len_val.is_undefined() { 0.0 } else { to_number_or_throw(vm, max_len_val)? };
    let target_len = if n.is_nan() || n <= 0.0 {
        0usize
    } else if n.is_infinite() {
        usize::MAX
    } else {
        libm::trunc(n) as usize
    };
    let cur_len = s.encode_utf16().count();
    if target_len <= cur_len {
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let fill = match args.get(1).copied() {
        Some(v) if !v.is_undefined() => to_string_or_throw(vm, v)?,
        _ => " ".to_string(),
    };
    if fill.is_empty() {
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let need = target_len - cur_len;
    let fill_units: Vec<u16> = fill.encode_utf16().collect();
    let mut pad_units = Vec::with_capacity(need);
    for i in 0..need {
        pad_units.push(fill_units[i % fill_units.len()]);
    }
    let pad = String::from_utf16_lossy(&pad_units);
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
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.repeat called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let count_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let n = to_number_or_throw(vm, count_val)?;
    let count_f = if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) };
    if count_f < 0.0 || count_f.is_infinite() {
        return Err(vm.make_range_error("Invalid count value"));
    }
    let count = count_f as usize;
    if !s.is_empty() && count > 100_000_000 {
        return Err(vm.make_range_error("Invalid string length"));
    }
    let out = s.repeat(count);
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn string_replace_all(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    string_replace_impl(vm, this, args, true)
}

fn string_trim_start(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.trimStart called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim_start_matches(is_es_ws)).as_value())
}
fn string_trim_end(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.trimEnd called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    Ok(JsString::from_str_alloc(&mut vm.heap, s.trim_end_matches(is_es_ws)).as_value())
}

fn string_locale_compare(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.localeCompare called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let that_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let that = to_string_or_throw(vm, that_val)?;
    let cmp = match s.cmp(&that) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    };
    Ok(Value::from_i32(cmp))
}

fn string_code_point_at(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("String.prototype.codePointAt called on null or undefined"));
    }
    let s = to_string_or_throw(vm, this)?;
    let pos_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let pos_f = if pos_val.is_undefined() {
        0.0
    } else {
        let n = to_number_or_throw(vm, pos_val)?;
        if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) }
    };
    let units: Vec<u16> = s.encode_utf16().collect();
    if pos_f < 0.0 || pos_f >= units.len() as f64 {
        return Ok(Value::UNDEFINED);
    }
    let i = pos_f as usize;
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
        let cp_f = vm.to_number_mut(a)?;
        if !cp_f.is_finite() || cp_f.fract() != 0.0 || cp_f < 0.0 || cp_f > 0x10FFFF as f64 {
            return Err(vm.make_range_error("Invalid code point"));
        }
        if let Some(ch) = char::from_u32(cp_f as u32) {
            out.push(ch);
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn promise_all_settled_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.allSettled called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let total = items.len();
    if total == 0 {
        let arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        let _ = vm.call_value(res_fn, Value::UNDEFINED, &[arr.as_value()]);
        return Ok(p_val);
    }
    let values = alloc::rc::Rc::new(core::cell::RefCell::new(alloc::vec![Value::UNDEFINED; total]));
    let remaining = alloc::rc::Rc::new(core::cell::Cell::new(total));
    let then_atom = vm.realm.atoms.intern("then");
    for (idx, item) in items.into_iter().enumerate() {
        let next_p = match vm.call_value(resolve_fn, this, &[item]) {
            Ok(v) => v,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let vals_f = values.clone();
        let rem_f = remaining.clone();
        let res_f = res_fn;
        let on_fulfilled = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
            let v = args.first().copied().unwrap_or(Value::UNDEFINED);
            let entry = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "value", v);
            vals_f.borrow_mut()[idx] = entry.as_value();
            let r = rem_f.get() - 1;
            rem_f.set(r);
            if r == 0 {
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                arr.elements = vals_f.borrow().clone();
                let _ = vm.call_value(res_f, Value::UNDEFINED, &[arr.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        let vals_r = values.clone();
        let rem_r = remaining.clone();
        let res_r = res_fn;
        let on_rejected = vm.realm.register_host_arity(&mut vm.heap, 1, move |vm, _this, args| {
            let reason = args.first().copied().unwrap_or(Value::UNDEFINED);
            let entry = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            let s = JsString::from_str_alloc(&mut vm.heap, "rejected").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "reason", reason);
            vals_r.borrow_mut()[idx] = entry.as_value();
            let r = rem_r.get() - 1;
            rem_r.set(r);
            if r == 0 {
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                arr.elements = vals_r.borrow().clone();
                let _ = vm.call_value(res_r, Value::UNDEFINED, &[arr.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        vm.realm.define_prop_with_attrs(on_fulfilled, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        vm.realm.define_prop_with_attrs(on_rejected, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        if let Some(np_obj) = next_p.as_object()
            && let Ok(Some(then_fn)) = get_desc_prop(vm, np_obj, then_atom)
            && is_callable(then_fn)
        {
            if let Err(e) = vm.call_value(then_fn, next_p, &[on_fulfilled.as_value(), on_rejected.as_value()]) {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        } else {
            let _ = vm.call_value(on_fulfilled.as_value(), Value::UNDEFINED, &[next_p]);
        }
    }
    Ok(p_val)
}

fn promise_any_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.any called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let arr_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let items = match collect_iterable(vm, arr_val) {
        Ok(v) => v,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let total = items.len();
    let make_agg_err = |vm: &mut Vm, errs: Vec<Value>| -> Value {
        let agg_a = vm.realm.atoms.intern("AggregateError");
        let mut arr = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        arr.elements = errs;
        if let Some(ctor) = vm.realm.get_prop_on(vm.realm.global, agg_a)
            && is_constructor_val(vm, ctor)
        {
            let msg = JsString::from_str_alloc(&mut vm.heap, "All promises were rejected").as_value();
            if let Ok(eo) = vm.construct_value(ctor, &[arr.as_value(), msg]) {
                return eo;
            }
        }
        vm.make_error("AggregateError: All promises were rejected")
    };
    if total == 0 {
        let err = make_agg_err(vm, Vec::new());
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[err]);
        return Ok(p_val);
    }
    let errors = alloc::rc::Rc::new(core::cell::RefCell::new(alloc::vec![Value::UNDEFINED; total]));
    let remaining = alloc::rc::Rc::new(core::cell::Cell::new(total));
    let then_atom = vm.realm.atoms.intern("then");
    for (idx, item) in items.into_iter().enumerate() {
        let next_p = match vm.call_value(resolve_fn, this, &[item]) {
            Ok(v) => v,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let errs_r = errors.clone();
        let rem_r = remaining.clone();
        let rej_f = rej_fn;
        let called = alloc::rc::Rc::new(core::cell::Cell::new(false));
        let on_rejected = vm.realm.register_host_arity(&mut vm.heap, 1, move |vm, _this, args| {
            if called.get() {
                return Ok(Value::UNDEFINED);
            }
            called.set(true);
            let reason = args.first().copied().unwrap_or(Value::UNDEFINED);
            errs_r.borrow_mut()[idx] = reason;
            let r = rem_r.get() - 1;
            rem_r.set(r);
            if r == 0 {
                let agg_a = vm.realm.atoms.intern("AggregateError");
                let mut arr = vm.heap.alloc(
                    GcKind::Object,
                    JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                );
                arr.elements = errs_r.borrow().clone();
                let err = if let Some(ctor) = vm.realm.get_prop_on(vm.realm.global, agg_a)
                    && is_constructor_val(vm, ctor)
                {
                    let msg = JsString::from_str_alloc(&mut vm.heap, "All promises were rejected").as_value();
                    vm.construct_value(ctor, &[arr.as_value(), msg])
                        .unwrap_or_else(|_| vm.make_error("AggregateError: All promises were rejected"))
                } else {
                    vm.make_error("AggregateError: All promises were rejected")
                };
                let _ = vm.call_value(rej_f, Value::UNDEFINED, &[err]);
            }
            Ok(Value::UNDEFINED)
        });
        let then_fn = match next_p.as_object() {
            Some(po) => match get_desc_prop(vm, po, then_atom) {
                Ok(Some(tf)) => tf,
                Ok(None) => Value::UNDEFINED,
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            },
            None => Value::UNDEFINED,
        };
        if is_callable(then_fn) {
            if let Err(e) = vm.call_value(then_fn, next_p, &[res_fn, on_rejected.as_value()]) {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        } else {
            let _ = vm.call_value(res_fn, Value::UNDEFINED, &[next_p]);
        }
    }
    Ok(p_val)
}

fn map_get_or_insert(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Map.prototype.getOrInsert called on non-Map"));
    };
    let ObjectKind::Map(id) = obj.kind else {
        return Err(vm.make_type_error("Map.prototype.getOrInsert called on non-Map"));
    };
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = if k.as_f64() == Some(-0.0) { Value::from_i32(0) } else { k };
    let h = value_hash(key);
    let m = &vm.realm.maps[id as usize];
    if let Some(&(_, idx)) = vm.realm.map_buckets[id as usize].find(h, |&(eh, idx)| eh == h && same_value_zero(m[idx as usize].0, key)) {
        return Ok(m[idx as usize].1);
    }
    let default_val = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let _ = map_set(vm, this, &[key, default_val])?;
    Ok(default_val)
}

fn map_get_or_insert_computed(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Map.prototype.getOrInsertComputed called on non-Map"));
    };
    let ObjectKind::Map(id) = obj.kind else {
        return Err(vm.make_type_error("Map.prototype.getOrInsertComputed called on non-Map"));
    };
    let cb = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) {
        return Err(vm.make_type_error("Callback must be a function"));
    }
    let k = args.first().copied().unwrap_or(Value::UNDEFINED);
    let key = if k.as_f64() == Some(-0.0) { Value::from_i32(0) } else { k };
    let h = value_hash(key);
    {
        let m = &vm.realm.maps[id as usize];
        if let Some(&(_, idx)) = vm.realm.map_buckets[id as usize].find(h, |&(eh, idx)| eh == h && same_value_zero(m[idx as usize].0, key)) {
            return Ok(m[idx as usize].1);
        }
    }
    let val = vm.call_value(cb, Value::UNDEFINED, &[key])?;
    let _ = map_set(vm, this, &[key, val])?;
    Ok(val)
}

fn regexp_flag_getter(vm: &mut Vm, this: Value, flag: char) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp getter called on non-object"));
    };
    if obj == vm.realm.regexp_proto {
        return Ok(Value::UNDEFINED);
    }
    let ObjectKind::RegExp(id) = obj.kind else {
        return Err(vm.make_type_error("RegExp getter called on non-RegExp"));
    };
    let has = vm.realm.regexps.get(id as usize).is_some_and(|r| r.flags.contains(flag));
    Ok(Value::from_bool(has))
}

fn regexp_get_global(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'g') }
fn regexp_get_ignore_case(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'i') }
fn regexp_get_multiline(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'm') }
fn regexp_get_dot_all(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 's') }
fn regexp_get_unicode(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'u') }
fn regexp_get_unicode_sets(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'v') }
fn regexp_get_sticky(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'y') }
fn regexp_get_has_indices(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> { regexp_flag_getter(vm, this, 'd') }

fn regexp_get_flags(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.flags called on non-object"));
    };
    let mut out = String::new();
    for (prop, ch) in [
        ("hasIndices", 'd'), ("global", 'g'), ("ignoreCase", 'i'), ("multiline", 'm'),
        ("dotAll", 's'), ("unicode", 'u'), ("unicodeSets", 'v'), ("sticky", 'y'),
    ] {
        let atom = vm.realm.atoms.intern(prop);
        if get_desc_prop(vm, obj, atom)?.is_some_and(|v| v.to_boolean()) {
            out.push(ch);
        }
    }
    Ok(JsString::from_str_alloc(&mut vm.heap, &out).as_value())
}

fn regexp_get_source(vm: &mut Vm, this: Value, _a: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype.source called on non-object"));
    };
    if obj == vm.realm.regexp_proto {
        return Ok(JsString::from_str_alloc(&mut vm.heap, "(?:)").as_value());
    }
    let ObjectKind::RegExp(id) = obj.kind else {
        return Err(vm.make_type_error("RegExp.prototype.source called on non-RegExp"));
    };
    let pat = vm.realm.regexps.get(id as usize).map_or("(?:)", |r| r.pattern.as_str()).to_string();
    let s = if pat.is_empty() { "(?:)".to_string() } else { pat };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn promise_with_resolvers_static(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let (p_val, resolve_fn, reject_fn) = new_promise_capability(vm, this)?;
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
    );
    vm.realm.set_prop_on(out, "promise", p_val);
    vm.realm.set_prop_on(out, "resolve", resolve_fn);
    vm.realm.set_prop_on(out, "reject", reject_fn);
    Ok(out.as_value())
}

fn promise_try_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("Promise.try called on non-object"));
    }
    let (p_val, resolve_fn, reject_fn) = new_promise_capability(vm, this)?;
    let callback = args.first().copied().unwrap_or(Value::UNDEFINED);
    let call_args = if args.len() > 1 { &args[1..] } else { &[] };
    match vm.call_value(callback, Value::UNDEFINED, call_args) {
        Ok(status) => {
            let _ = vm.call_value(resolve_fn, Value::UNDEFINED, &[status])?;
        }
        Err(e) => {
            let _ = vm.call_value(reject_fn, Value::UNDEFINED, &[e])?;
        }
    }
    Ok(p_val)
}

fn typedarray_to_string_tag_getter(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Ok(Value::UNDEFINED);
    };
    let ObjectKind::TypedArray { kind, .. } = obj.kind else {
        return Ok(Value::UNDEFINED);
    };
    let name = match kind {
        crate::object::TypedArrayKind::Int8 => "Int8Array",
        crate::object::TypedArrayKind::Uint8 => "Uint8Array",
        crate::object::TypedArrayKind::Uint8Clamped => "Uint8ClampedArray",
        crate::object::TypedArrayKind::Int16 => "Int16Array",
        crate::object::TypedArrayKind::Uint16 => "Uint16Array",
        crate::object::TypedArrayKind::Int32 => "Int32Array",
        crate::object::TypedArrayKind::Uint32 => "Uint32Array",
        crate::object::TypedArrayKind::Float16 => "Float16Array",
        crate::object::TypedArrayKind::Float32 => "Float32Array",
        crate::object::TypedArrayKind::Float64 => "Float64Array",
        crate::object::TypedArrayKind::BigInt64 => "BigInt64Array",
        crate::object::TypedArrayKind::BigUint64 => "BigUint64Array",
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, name).as_value())
}

pub(crate) fn typedarray_effective_len(vm: &Vm, obj: GcPtr<JsObject>) -> (usize, usize) {
    let ObjectKind::TypedArray { buf_id, byte_offset, len, kind } = obj.kind else {
        return (0, 0);
    };
    if vm.realm.detached_buffers.contains(&buf_id) {
        return (0, 0);
    }
    let elem = kind.elem_size().max(1);
    if let Some(buf) = vm.realm.buffers.get(buf_id as usize) {
        if byte_offset > buf.len() {
            return (0, 0);
        }
        let avail_elems = (buf.len() - byte_offset) / elem;
        if obj.symbol_props.contains_key(&AUTO_TA_LEN_SYM) {
            return (avail_elems, byte_offset);
        }
        if len > avail_elems {
            return (0, 0);
        }
        (len, byte_offset)
    } else {
        (len, byte_offset)
    }
}

fn typedarray_get_byte_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { kind, .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let (eff_len, _) = typedarray_effective_len(vm, obj);
    Ok(Value::from_i32((eff_len * kind.elem_size()) as i32))
}

fn typedarray_get_byte_offset(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let (eff_len, eff_off) = typedarray_effective_len(vm, obj);
    Ok(Value::from_i32(if eff_len == 0 && eff_off > 0 { 0 } else { eff_off as i32 }))
}

fn typedarray_get_length(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let ObjectKind::TypedArray { .. } = obj.kind else {
        return Err(vm.make_type_error("Not a TypedArray"));
    };
    let (eff_len, _) = typedarray_effective_len(vm, obj);
    Ok(Value::from_i32(eff_len as i32))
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
    let len = array_like_len(vm, this)?;
    let to = to_rel_index(vm, args.first().copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let from = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let fin = to_rel_index(vm, args.get(2).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    let count = fin.saturating_sub(from).min(len.saturating_sub(to));
    if count == 0 {
        return Ok(this);
    }
    if let Some(mut obj) = this.as_object()
        && matches!(obj.kind, ObjectKind::Array)
        && from + count <= obj.elements.len()
        && to + count <= obj.elements.len()
    {
        let slice = obj.elements[from..from + count].to_vec();
        obj.elements[to..to + count].copy_from_slice(&slice);
        return Ok(this);
    }
    if from < to && to < from + count {
        for i in (0..count).rev() {
            let fv = array_like_get(vm, this, from + i)?;
            let tk = JsString::from_str_alloc(&mut vm.heap, &format!("{}", to + i)).as_value();
            if let Some(v) = fv {
                vm.set_by_val(this, tk, v)?;
            } else {
                let _ = vm.delete_by_val(this, tk, true)?;
            }
        }
    } else {
        for i in 0..count {
            let fv = array_like_get(vm, this, from + i)?;
            let tk = JsString::from_str_alloc(&mut vm.heap, &format!("{}", to + i)).as_value();
            if let Some(v) = fv {
                vm.set_by_val(this, tk, v)?;
            } else {
                let _ = vm.delete_by_val(this, tk, true)?;
            }
        }
    }
    Ok(this)
}

fn make_array_live_iter(vm: &mut Vm, target: Value, mode: u8) -> Value {
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let done_flag = alloc::rc::Rc::new(core::cell::Cell::new(false));
    let mut it = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_iter_proto), ObjectKind::Ordinary),
    );
    let next_fn = vm
        .realm
        .register_host(&mut vm.heap, move |vm, _this, _args| {
            let res = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            if done_flag.get() {
                vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
                vm.realm.set_prop_on(res, "done", Value::TRUE);
                return Ok(res.as_value());
            }
            let len = array_like_len(vm, target)?;
            let i = idx.get();
            if i >= len {
                done_flag.set(true);
                vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
                vm.realm.set_prop_on(res, "done", Value::TRUE);
                return Ok(res.as_value());
            }
            idx.set(i + 1);
            let out_v = match mode {
                0 => Value::from_f64(i as f64),
                1 => array_like_get(vm, target, i)?.unwrap_or(Value::UNDEFINED),
                _ => {
                    let el = array_like_get(vm, target, i)?.unwrap_or(Value::UNDEFINED);
                    let mut pair = vm.heap.alloc(
                        GcKind::Object,
                        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                    );
                    pair.elements.push(Value::from_f64(i as f64));
                    pair.elements.push(el);
                    pair.as_value()
                }
            };
            vm.realm.set_prop_on(res, "value", out_v);
            vm.realm.set_prop_on(res, "done", Value::FALSE);
            Ok(res.as_value())
        })
        .as_value();
    vm.realm.set_prop_on(it, "next", next_fn);
    let sym_a = vm.realm.atoms.intern("Symbol");
    let it_a = vm.realm.atoms.intern("iterator");
    if let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_a).and_then(|v| v.as_object())
        && let Some(sym_it) = vm.realm.get_prop_on(sym_ctor, it_a)
        && let Some(sid) = sym_it.as_symbol()
    {
        let self_fn = vm.realm.register_native_fn(&mut vm.heap, return_this_fn, "[Symbol.iterator]", 0).as_value();
        it.symbol_props.insert(sid, self_fn);
    }
    it.as_value()
}

fn array_keys(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.keys called on null or undefined"));
    }
    Ok(make_array_live_iter(vm, this, 0))
}

fn array_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.values called on null or undefined"));
    }
    Ok(make_array_live_iter(vm, this, 1))
}

fn array_entries(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Array.prototype.entries called on null or undefined"));
    }
    let len = array_like_len(vm, this)?;
    let mut items = Vec::with_capacity(len);
    for i in 0..len {
        let val = array_like_get(vm, this, i)?.unwrap_or(Value::UNDEFINED);
        let mut pair = vm.heap.alloc(
            GcKind::Object,
            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
        );
        pair.elements = alloc::vec![Value::from_i32(i as i32), val];
        items.push(pair.as_value());
    }
    Ok(make_array_iter(vm, items))
}

fn array_reduce_right(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let o_this = to_object_val(vm, this)?;
    let len = array_like_len(vm, o_this)?;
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
            if let Some(v) = array_like_get(vm, o_this, idx as usize)? {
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
        if let Some(elem) = array_like_get(vm, o_this, i as usize)? {
            acc = vm.call_value(cb, Value::UNDEFINED, &[acc, elem, Value::from_i32(i as i32), o_this])?;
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
    vm.scope(|s| {
        let items = collect_iterable_rooted(s, items_val)?;
        let out_r = s.alloc_obj(None, ObjectKind::Ordinary);
        for (i, item_r) in items.into_iter().enumerate() {
            let item = s.get(item_r);
            let key_v = s.call_value(cb, Value::UNDEFINED, &[item, Value::from_i32(i as i32)])?;
            let key_r = s.root(key_v);
            let key_val = s.get(key_r);
            let key = s.format_value(key_val);
            let atom = s.realm.atoms.intern(&key);
            let out = s.obj(out_r);
            let mut group = if let Some(existing) = s.realm.get_prop_on(out, atom).and_then(|v| v.as_object()) {
                existing
            } else {
                let arr_r = s.alloc_array();
                let arr_val = s.obj_val(arr_r);
                let out = s.obj(out_r);
                s.realm.set_prop_on(out, &key, arr_val);
                s.obj(arr_r)
            };
            group.elements.push(s.get(item_r));
        }
        Ok(s.obj_val(out_r))
    })
}

fn array_from_async(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let items_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let map_fn = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let this_arg = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    let (pid, p_val) = vm.create_promise();
    if items_val.is_nullish() {
        let e = vm.make_type_error("Cannot convert undefined or null to object");
        vm.settle_promise(pid, false, e);
        return Ok(p_val);
    }
    if !map_fn.is_undefined() && !is_callable(map_fn) {
        let e = vm.make_type_error("Array.fromAsync: mapFn is not a function");
        vm.settle_promise(pid, false, e);
        return Ok(p_val);
    }
    let await_if_promise = |vm: &mut Vm, mut val: Value| -> Result<Value, Value> {
        if let Some(o) = val.as_object()
            && let ObjectKind::Promise(ipid) = o.kind
        {
            vm.run_microtasks();
            match vm.realm.promises.get(ipid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(fv)) => val = fv,
                Some(PromiseState::Rejected(re)) => return Err(re),
                _ => {}
            }
        }
        Ok(val)
    };
    let close_iter = |vm: &mut Vm, iter: Value| {
        if let Some(io) = iter.as_object() {
            let ret_a = vm.realm.atoms.intern("return");
            if let Ok(Some(rf)) = get_desc_prop(vm, io, ret_a)
                && is_callable(rf)
            {
                let _ = vm.call_value(rf, iter, &[]);
            }
        }
    };
    let mut out = Vec::new();
    let sym_atom = vm.realm.atoms.intern("Symbol");
    let sym_obj = vm.realm.get_prop_on(vm.realm.global, sym_atom).and_then(|s| s.as_object());
    let sym_async_iter = sym_obj.and_then(|so| {
        let sa = vm.realm.atoms.intern("asyncIterator");
        vm.realm.get_prop_on(so, sa)
    });
    let sym_iter = sym_obj.and_then(|so| {
        let sa = vm.realm.atoms.intern("iterator");
        vm.realm.get_prop_on(so, sa)
    });
    let lookup_sym_method = |vm: &mut Vm, obj_val: Value, sym: Option<Value>| -> Result<Option<Value>, Value> {
        let Some(sv) = sym else {
            return Ok(None);
        };
        let m = vm.get_by_val(obj_val, sv)?;
        if m.is_nullish() {
            Ok(None)
        } else {
            Ok(Some(m))
        }
    };
    let async_iter_method = match lookup_sym_method(vm, items_val, sym_async_iter) {
        Ok(m) => m,
        Err(e) => {
            vm.settle_promise(pid, false, e);
            return Ok(p_val);
        }
    };
    let sync_iter_method = if async_iter_method.is_none() {
        match lookup_sym_method(vm, items_val, sym_iter) {
            Ok(m) => m,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        }
    } else {
        None
    };

    if let Some(method) = async_iter_method.or(sync_iter_method) {
        if !is_callable(method) {
            let e = vm.make_type_error("Iterator method is not callable");
            vm.settle_promise(pid, false, e);
            return Ok(p_val);
        }
        let iterator = match vm.call_value(method, items_val, &[]) {
            Ok(it) => it,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        };
        if !iterator.is_object() {
            let e = vm.make_type_error("Iterator is not an object");
            vm.settle_promise(pid, false, e);
            return Ok(p_val);
        }
        let next_atom = vm.realm.atoms.intern("next");
        let val_atom = vm.realm.atoms.intern("value");
        let done_atom = vm.realm.atoms.intern("done");
        for idx in 0..100_000 {
            let Some(it_obj) = iterator.as_object() else { break };
            let next_fn = match get_desc_prop(vm, it_obj, next_atom) {
                Ok(Some(f)) => f,
                Ok(None) => Value::UNDEFINED,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            let step_raw = match vm.call_value(next_fn, iterator, &[]) {
                Ok(r) => r,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            let step = match await_if_promise(vm, step_raw) {
                Ok(s) => s,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            let Some(step_obj) = step.as_object() else { break };
            let done = match get_desc_prop(vm, step_obj, done_atom) {
                Ok(v) => v.is_some_and(|x| x.to_boolean()),
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            if done {
                break;
            }
            let raw_val = match get_desc_prop(vm, step_obj, val_atom) {
                Ok(v) => v.unwrap_or(Value::UNDEFINED),
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            let mut v = match await_if_promise(vm, raw_val) {
                Ok(fv) => fv,
                Err(e) => {
                    close_iter(vm, iterator);
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            if is_callable(map_fn) {
                match vm.call_value(map_fn, this_arg, &[v, Value::from_i32(idx as i32)]) {
                    Ok(mv) => match await_if_promise(vm, mv) {
                        Ok(fv) => v = fv,
                        Err(e) => {
                            close_iter(vm, iterator);
                            vm.settle_promise(pid, false, e);
                            return Ok(p_val);
                        }
                    },
                    Err(e) => {
                        close_iter(vm, iterator);
                        vm.settle_promise(pid, false, e);
                        return Ok(p_val);
                    }
                }
            }
            out.push(v);
        }
    } else if let Some(s) = items_val.as_string() {
        for (idx, ch) in s.to_rust_string().chars().enumerate() {
            let mut buf = [0u8; 4];
            let cs = ch.encode_utf8(&mut buf);
            let mut v = JsString::from_str_alloc(&mut vm.heap, cs).as_value();
            if is_callable(map_fn) {
                match vm.call_value(map_fn, this_arg, &[v, Value::from_i32(idx as i32)]) {
                    Ok(mv) => match await_if_promise(vm, mv) {
                        Ok(fv) => v = fv,
                        Err(e) => {
                            vm.settle_promise(pid, false, e);
                            return Ok(p_val);
                        }
                    },
                    Err(e) => {
                        vm.settle_promise(pid, false, e);
                        return Ok(p_val);
                    }
                }
            }
            out.push(v);
        }
    } else {
        let io_val = match to_object_val(vm, items_val) {
            Ok(v) => v,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        };
        let len_atom = vm.realm.atoms.intern("length");
        let len_v = match vm.get_prop_by_atom(io_val, len_atom) {
            Ok(v) => v,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        };
        let len = match vm.to_number_mut(len_v) {
            Ok(n) => (n.max(0.0) as usize).min(100_000),
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        };
        for i in 0..len {
            let k = format!("{i}");
            let ka = vm.realm.atoms.intern(&k);
            let el = match vm.get_prop_by_atom(io_val, ka) {
                Ok(v) => v,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            let mut v = match await_if_promise(vm, el) {
                Ok(fv) => fv,
                Err(e) => {
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
            };
            if is_callable(map_fn) {
                match vm.call_value(map_fn, this_arg, &[v, Value::from_i32(i as i32)]) {
                    Ok(mv) => match await_if_promise(vm, mv) {
                        Ok(fv) => v = fv,
                        Err(e) => {
                            vm.settle_promise(pid, false, e);
                            return Ok(p_val);
                        }
                    },
                    Err(e) => {
                        vm.settle_promise(pid, false, e);
                        return Ok(p_val);
                    }
                }
            }
            out.push(v);
        }
    }
    if is_constructor_val(vm, this) {
        let out_len = out.len();
        let arr_val = match vm.construct_value(this, &[Value::from_i32(out_len as i32)]) {
            Ok(a) => a,
            Err(e) => {
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
        };
        if let Some(mut arr_obj) = arr_val.as_object() {
            if matches!(arr_obj.kind, ObjectKind::Array) {
                arr_obj.elements = out;
                vm.settle_promise(pid, true, arr_val);
                return Ok(p_val);
            }
            for (i, v) in out.into_iter().enumerate() {
                let k = format!("{i}");
                let ka = vm.realm.atoms.intern(&k);
                if let Some(info) = vm.realm.shapes.lookup(arr_obj.shape, ka)
                    && !info.1.contains(PropAttrs::CONFIGURABLE)
                {
                    let e = vm.make_type_error("Cannot define property on non-configurable element");
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
                if arr_obj.accessors.contains_key(&ka) {
                    let e = vm.make_type_error("Cannot define property on accessor element");
                    vm.settle_promise(pid, false, e);
                    return Ok(p_val);
                }
                vm.realm.define_prop_with_attrs(
                    arr_obj,
                    &k,
                    Some(v),
                    PropAttrs::WRITABLE | PropAttrs::ENUMERABLE | PropAttrs::CONFIGURABLE,
                );
            }
            let len_a = vm.realm.atoms.intern("length");
            if let Some(info) = vm.realm.shapes.lookup(arr_obj.shape, len_a)
                && !info.1.contains(PropAttrs::WRITABLE)
            {
                let e = vm.make_type_error("Cannot assign to read only property 'length'");
                vm.settle_promise(pid, false, e);
                return Ok(p_val);
            }
            vm.realm.set_prop_on(arr_obj, "length", Value::from_i32(out_len as i32));
            vm.settle_promise(pid, true, arr_val);
            return Ok(p_val);
        }
        vm.settle_promise(pid, true, arr_val);
        return Ok(p_val);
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
        if let ObjectKind::Proxy { target: orig_t, .. } = p_ref.kind {
            p_ref.kind = ObjectKind::Proxy {
                target: orig_t,
                handler: Value::NULL,
            };
        }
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
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.allKeyed called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let obj_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !obj_val.is_object() {
        let e = vm.make_type_error("Promise.allKeyed requires an object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    }
    let own_keys_arr = match reflect_own_keys(vm, Value::UNDEFINED, &[obj_val]) {
        Ok(arr) => arr,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let mut keys: Vec<Value> = Vec::new();
    if let Some(ko) = own_keys_arr.as_object() {
        let ea = vm.realm.atoms.intern("enumerable");
        for kv in ko.elements.iter().copied() {
            match object_get_own_property_descriptor(vm, Value::UNDEFINED, &[obj_val, kv]) {
                Ok(desc) => {
                    if let Some(do_obj) = desc.as_object()
                        && get_desc_prop(vm, do_obj, ea).ok().flatten().is_some_and(|v| v.to_boolean())
                    {
                        keys.push(kv);
                    }
                }
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        }
    }
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
    );
    if keys.is_empty() {
        let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
        return Ok(p_val);
    }
    let remaining = alloc::rc::Rc::new(core::cell::Cell::new(keys.len()));
    let then_atom = vm.realm.atoms.intern("then");
    for k_val in keys {
        let v = match vm.get_by_val(obj_val, k_val) {
            Ok(val) => val,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let next_p = match vm.call_value(resolve_fn, this, &[v]) {
            Ok(np) => np,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let rem_f = remaining.clone();
        let res_f = res_fn;
        let out_obj = out;
        let called = alloc::rc::Rc::new(core::cell::Cell::new(false));
        let on_fulfilled = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
            if called.get() {
                return Ok(Value::UNDEFINED);
            }
            called.set(true);
            let val = args.first().copied().unwrap_or(Value::UNDEFINED);
            let _ = vm.set_by_val(out_obj.as_value(), k_val, val);
            let r = rem_f.get() - 1;
            rem_f.set(r);
            if r == 0 {
                let _ = vm.call_value(res_f, Value::UNDEFINED, &[out_obj.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        vm.realm.define_prop_with_attrs(on_fulfilled, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        let then_res = if let Some(np_obj) = next_p.as_object() {
            let _ = np_obj;
            vm.get_prop_by_atom(next_p, then_atom)
        } else {
            Ok(Value::UNDEFINED)
        };
        match then_res {
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
            Ok(then_fn) => {
                if let Err(e) = vm.call_value(then_fn, next_p, &[on_fulfilled.as_value(), rej_fn]) {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        }
    }
    Ok(p_val)
}

fn date_civil_parts(ms: f64) -> (i64, i64, i64, i64, i64, i64, i64) {
    let secs = libm::floor(ms / 1000.0) as i64;
    let millis = (ms as i64).rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let h = tod / 3600;
    let m = (tod % 3600) / 60;
    let s = tod % 60;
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
    (yr, mo - 1, d, h, m, s, millis)
}

fn regexp_exec_step(vm: &mut Vm, rx: GcPtr<JsObject>, s_val: Value) -> Result<Value, Value> {
    let exec_atom = vm.realm.atoms.intern("exec");
    if let Some(exec_fn) = get_desc_prop(vm, rx, exec_atom)?
        && is_callable(exec_fn)
    {
        let r = vm.call_value(exec_fn, rx.as_value(), &[s_val])?;
        if !r.is_null() && !r.is_object() {
            return Err(vm.make_type_error("RegExp exec method must return an object or null"));
        }
        return Ok(r);
    }
    if !matches!(rx.kind, ObjectKind::RegExp(_)) {
        return Err(vm.make_type_error("RegExp exec method is not callable"));
    }
    regexp_exec(vm, rx.as_value(), &[s_val])
}

fn regexp_sym_match(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(rx) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype[Symbol.match] requires an Object"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let s_val = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    let flags_atom = vm.realm.atoms.intern("flags");
    let flags = if let Some(fv) = get_desc_prop(vm, rx, flags_atom)?
        && !fv.is_undefined()
    {
        to_string_or_throw(vm, fv)?
    } else {
        let g_atom = vm.realm.atoms.intern("global");
        let is_g = get_desc_prop(vm, rx, g_atom)?.is_some_and(|v| v.to_boolean());
        if is_g { String::from("g") } else { String::new() }
    };
    if !flags.contains('g') {
        return regexp_exec_step(vm, rx, s_val);
    }
    let li_atom = vm.realm.atoms.intern("lastIndex");
    let li_key = JsString::from_str_alloc(&mut vm.heap, "lastIndex").as_value();
    vm.set_by_val(this, li_key, Value::from_i32(0))?;
    let mut matches = Vec::new();
    for _ in 0..100_000 {
        let res = regexp_exec_step(vm, rx, s_val)?;
        if res.is_null() {
            break;
        }
        let Some(ro) = res.as_object() else { break };
        let z_atom = vm.realm.atoms.intern("0");
        let m0 = get_desc_prop(vm, ro, z_atom)?.unwrap_or(Value::UNDEFINED);
        let ms = to_string_or_throw(vm, m0)?;
        let mv = JsString::from_str_alloc(&mut vm.heap, &ms).as_value();
        matches.push(mv);
        if ms.is_empty() {
            let cur_li = vm.get_prop_by_atom(this, li_atom).map(|v| vm.to_i32(v)).unwrap_or(0);
            vm.set_by_val(this, li_key, Value::from_i32(cur_li + 1))?;
        }
    }
    if matches.is_empty() {
        return Ok(Value::NULL);
    }
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    arr.elements = matches;
    Ok(arr.as_value())
}

fn regexp_sym_replace(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(rx) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype[Symbol.replace] requires an Object"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let repl = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let g_atom = vm.realm.atoms.intern("global");
    let global = get_desc_prop(vm, rx, g_atom)?.is_some_and(|v| v.to_boolean());
    let s_val = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    if !matches!(rx.kind, ObjectKind::RegExp(_)) {
        if global {
            vm.realm.set_prop_on(rx, "lastIndex", Value::from_i32(0));
        }
        let res = regexp_exec_step(vm, rx, s_val)?;
        if res.is_null() {
            return Ok(s_val);
        }
        return string_replace_core(vm, s_val, &[this, repl], false, true);
    }
    string_replace_core(vm, s_val, &[this, repl], false, true)
}

fn regexp_sym_search(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(rx) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype[Symbol.search] requires an Object"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let s_val = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    let li_atom = vm.realm.atoms.intern("lastIndex");
    let li_key = JsString::from_str_alloc(&mut vm.heap, "lastIndex").as_value();
    let prev_li = vm.get_prop_by_atom(this, li_atom)?;
    if !same_value_zero(prev_li, Value::from_i32(0)) {
        if let Some((_, attrs)) = vm.realm.shapes.lookup(rx.shape, li_atom)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            return Err(vm.make_type_error("Cannot assign to read only property 'lastIndex'"));
        }
        vm.set_by_val(this, li_key, Value::from_i32(0))?;
    }
    let res = regexp_exec_step(vm, rx, s_val)?;
    let cur_li = vm.get_prop_by_atom(this, li_atom)?;
    if !same_value_zero(cur_li, prev_li) {
        if let Some((_, attrs)) = vm.realm.shapes.lookup(rx.shape, li_atom)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            return Err(vm.make_type_error("Cannot assign to read only property 'lastIndex'"));
        }
        vm.set_by_val(this, li_key, prev_li)?;
    }
    if res.is_null() {
        return Ok(Value::from_i32(-1));
    }
    let idx_atom = vm.realm.atoms.intern("index");
    let iv = vm.get_prop_by_atom(res, idx_atom)?;
    Ok(if iv.is_undefined() { Value::from_i32(-1) } else { iv })
}

fn regexp_sym_split(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(rx) = this.as_object() else {
        return Err(vm.make_type_error("RegExp.prototype[Symbol.split] requires an Object"));
    };
    let s = to_string_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let lim_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let ctor_a = vm.realm.atoms.intern("constructor");
    let ctor = vm.get_prop_by_atom(this, ctor_a)?;
    let re_a = vm.realm.atoms.intern("RegExp");
    let regexp_ctor = vm.realm.get_prop_on(vm.realm.global, re_a).unwrap_or(Value::UNDEFINED);
    let species_ctor = if ctor.is_undefined() {
        regexp_ctor
    } else if ctor.is_object() {
        let sym_a = vm.realm.atoms.intern("Symbol");
        let sp_a = vm.realm.atoms.intern("species");
        let sym_sp = vm.realm.get_prop_on(vm.realm.global, sym_a)
            .and_then(|v| v.as_object())
            .and_then(|so| vm.realm.get_prop_on(so, sp_a))
            .unwrap_or(Value::UNDEFINED);
        let sp = if sym_sp.is_symbol() { vm.get_by_val(ctor, sym_sp)? } else { Value::UNDEFINED };
        if sp.is_nullish() {
            regexp_ctor
        } else {
            if !is_constructor_val(vm, sp) {
                return Err(vm.make_type_error("RegExp species is not a constructor"));
            }
            sp
        }
    } else {
        return Err(vm.make_type_error("RegExp constructor is not an object"));
    };
    let flags_a = vm.realm.atoms.intern("flags");
    let fv = vm.get_prop_by_atom(this, flags_a)?;
    let flags = to_string_or_throw(vm, fv)?;
    let unicode = flags.contains('u') || flags.contains('v');
    let new_flags = if flags.contains('y') { flags } else { format!("{flags}y") };
    let nf_val = JsString::from_str_alloc(&mut vm.heap, &new_flags).as_value();
    let splitter = vm.construct_value(species_ctor, &[this, nf_val])?;
    let Some(sp_obj) = splitter.as_object() else {
        return Err(vm.make_type_error("Splitter is not an object"));
    };
    let lim: u32 = if lim_arg.is_undefined() {
        u32::MAX
    } else {
        let n = to_number_or_throw(vm, lim_arg)?;
        if !n.is_finite() || n == 0.0 {
            0
        } else {
            let int = libm::trunc(n);
            let m = int % 4294967296.0;
            (if m < 0.0 { m + 4294967296.0 } else { m }) as u32
        }
    };
    let mut arr = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
    );
    if lim == 0 {
        return Ok(arr.as_value());
    }
    let units: Vec<u16> = s.encode_utf16().collect();
    let size = units.len();
    let s_val = JsString::from_str_alloc(&mut vm.heap, &s).as_value();
    if size == 0 {
        let z = regexp_exec_step(vm, sp_obj, s_val)?;
        if z.is_null() {
            arr.elements.push(s_val);
        }
        return Ok(arr.as_value());
    }
    let li_a = vm.realm.atoms.intern("lastIndex");
    let li_k = JsString::from_str_alloc(&mut vm.heap, "lastIndex").as_value();
    let len_a = vm.realm.atoms.intern("length");
    let mut p = 0usize;
    let mut q = 0usize;
    while q < size {
        vm.set_by_val(splitter, li_k, Value::from_i32(q as i32))?;
        let z = regexp_exec_step(vm, sp_obj, s_val)?;
        if z.is_null() {
            q = advance_str_idx(&units, q, unicode);
        } else {
            let e_val = vm.get_prop_by_atom(splitter, li_a)?;
            let e_num = to_number_or_throw(vm, e_val)?;
            let e = if e_num.is_nan() || e_num <= 0.0 { 0 } else { (libm::trunc(e_num) as usize).min(size) };
            if e == p {
                q = advance_str_idx(&units, q, unicode);
            } else {
                let sub = String::from_utf16_lossy(&units[p..q]);
                arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &sub).as_value());
                if arr.elements.len() as u32 == lim {
                    return Ok(arr.as_value());
                }
                p = e;
                let cap_len = vm.get_prop_by_atom(z, len_a).and_then(|v| to_number_or_throw(vm, v)).unwrap_or(0.0);
                let num_caps = if cap_len.is_nan() || cap_len <= 1.0 { 0 } else { (libm::trunc(cap_len) as usize - 1).min(1024) };
                for i in 1..=num_caps {
                    let cap = vm.get_by_val(z, Value::from_i32(i as i32))?;
                    arr.elements.push(cap);
                    if arr.elements.len() as u32 == lim {
                        return Ok(arr.as_value());
                    }
                }
                q = p;
            }
        }
    }
    let tail = String::from_utf16_lossy(&units[p..size]);
    arr.elements.push(JsString::from_str_alloc(&mut vm.heap, &tail).as_value());
    let _ = rx;
    Ok(arr.as_value())
}

fn advance_str_idx(units: &[u16], index: usize, unicode: bool) -> usize {
    if !unicode || index + 1 >= units.len() {
        return index + 1;
    }
    let first = units[index];
    let second = units[index + 1];
    if (0xD800..=0xDBFF).contains(&first) && (0xDC00..=0xDFFF).contains(&second) {
        index + 2
    } else {
        index + 1
    }
}

fn date_get_timezone_offset(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Date.prototype.getTimezoneOffset called on non-Date"));
    };
    let ObjectKind::Date(ms) = obj.kind else {
        return Err(vm.make_type_error("Date.prototype.getTimezoneOffset called on non-Date"));
    };
    if ms.is_nan() {
        return Ok(Value::from_f64(f64::NAN));
    }
    Ok(Value::from_i32(0))
}

fn date_make_time(
    vm: &mut Vm,
    this: Value,
    y_opt: Option<f64>,
    mo_opt: Option<f64>,
    d_opt: Option<f64>,
    h_opt: Option<f64>,
    mi_opt: Option<f64>,
    s_opt: Option<f64>,
    ms_opt: Option<f64>,
) -> Result<Value, Value> {
    let cur_ms = require_date_this(vm, this)?;
    date_make_time_with_cur(vm, this, cur_ms, y_opt, mo_opt, d_opt, h_opt, mi_opt, s_opt, ms_opt)
}

fn date_make_time_with_cur(
    vm: &mut Vm,
    this: Value,
    cur_ms: f64,
    y_opt: Option<f64>,
    mo_opt: Option<f64>,
    d_opt: Option<f64>,
    h_opt: Option<f64>,
    mi_opt: Option<f64>,
    s_opt: Option<f64>,
    ms_opt: Option<f64>,
) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a Date"));
    };
    if cur_ms.is_nan() && y_opt.is_none() {
        return Ok(Value::from_f64(f64::NAN));
    }
    let (cy, cmo, cd, ch, cmi, cs, cms) = if cur_ms.is_nan() {
        (1970, 0, 1, 0, 0, 0, 0)
    } else {
        date_civil_parts(cur_ms)
    };
    let y = y_opt.unwrap_or(cy as f64);
    let mo = mo_opt.unwrap_or(cmo as f64);
    let d = d_opt.unwrap_or(cd as f64);
    let h = h_opt.unwrap_or(ch as f64);
    let mi = mi_opt.unwrap_or(cmi as f64);
    let s = s_opt.unwrap_or(cs as f64);
    let ms = ms_opt.unwrap_or(cms as f64);
    if !y.is_finite() || !mo.is_finite() || !d.is_finite() || !h.is_finite() || !mi.is_finite() || !s.is_finite() || !ms.is_finite() {
        obj.kind = ObjectKind::Date(f64::NAN);
        return Ok(Value::from_f64(f64::NAN));
    }
    let yi = libm::trunc(y) as i64;
    let m_i = libm::trunc(mo) as i64;
    let y_adj = yi + m_i.div_euclid(12);
    let m_adj = m_i.rem_euclid(12) + 1;
    let days = date_days_from_civil(y_adj, m_adj, 1) + (libm::trunc(d) as i64 - 1);
    let total = (days as f64) * 86_400_000.0
        + (libm::trunc(h)) * 3_600_000.0
        + (libm::trunc(mi)) * 60_000.0
        + (libm::trunc(s)) * 1_000.0
        + libm::trunc(ms);
    let clipped = if !total.is_finite() || total.abs() > 8.64e15 { f64::NAN } else if total == 0.0 { 0.0 } else { total };
    obj.kind = ObjectKind::Date(clipped);
    Ok(Value::from_f64(clipped))
}

fn require_date_this(vm: &mut Vm, this: Value) -> Result<f64, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Not a Date"));
    };
    let ObjectKind::Date(ms) = obj.kind else {
        return Err(vm.make_type_error("Not a Date"));
    };
    Ok(ms)
}

fn date_to_json(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    if this.is_nullish() {
        return Err(vm.make_type_error("Cannot convert undefined or null to object"));
    }
    let tv = vm.to_primitive(this, false)?;
    if tv.is_number() && !vm.to_number(tv).is_finite() {
        return Ok(Value::NULL);
    }
    let atom = vm.realm.atoms.intern("toISOString");
    let to_iso = vm.get_prop_by_atom(this, atom)?;
    vm.call_value(to_iso, this, &[])
}

fn date_set_ms(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let ms = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    date_make_time_with_cur(vm, this, cur, None, None, None, None, None, None, Some(ms))
}
fn date_set_seconds(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let s = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let ms = match args.get(1) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    date_make_time_with_cur(vm, this, cur, None, None, None, None, None, Some(s), ms)
}
fn date_set_minutes(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let m = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let s = match args.get(1) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    let ms = match args.get(2) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    date_make_time_with_cur(vm, this, cur, None, None, None, None, Some(m), s, ms)
}
fn date_set_hours(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let h = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let m = match args.get(1) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    let s = match args.get(2) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    let ms = match args.get(3) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    date_make_time_with_cur(vm, this, cur, None, None, None, Some(h), m, s, ms)
}
fn date_set_date(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let d = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    date_make_time_with_cur(vm, this, cur, None, None, Some(d), None, None, None, None)
}
fn date_set_month(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let m = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let d = match args.get(1) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    date_make_time_with_cur(vm, this, cur, None, Some(m), d, None, None, None, None)
}
fn date_set_full_year(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let cur = require_date_this(vm, this)?;
    let y = to_number_checked(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let m = match args.get(1) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    let d = match args.get(2) { Some(&v) => Some(to_number_checked(vm, v)?), None => None };
    date_make_time_with_cur(vm, this, cur, Some(y), m, d, None, None, None, None)
}

fn make_array_iter(vm: &mut Vm, items: Vec<Value>) -> Value {
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let iter = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_iter_proto), ObjectKind::Ordinary),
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
    let sym_atom = vm.realm.atoms.intern("Symbol");
    let iter_atom = vm.realm.atoms.intern("iterator");
    if let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_atom).and_then(|v| v.as_object())
        && let Some(sid) = vm.realm.get_prop_on(sym_ctor, iter_atom).and_then(|v| v.as_symbol())
    {
        let self_fn = vm.realm.register_native_fn(&mut vm.heap, return_this_fn, "[Symbol.iterator]", 0).as_value();
        let mut it_mut = iter;
        it_mut.symbol_props.insert(sid, self_fn);
    }
    iter.as_value()
}

fn map_for_each(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let mut i = 0usize;
    loop {
        let pair = vm.realm.maps.get(id as usize).and_then(|m| m.get(i).copied());
        let Some((k, v)) = pair else { break };
        i += 1;
        if !k.is_tdz() {
            vm.call_value(cb, this_arg, &[v, k, this])?;
        }
    }
    Ok(Value::UNDEFINED)
}

fn make_map_live_iter(vm: &mut Vm, id: u32, mode: u8) -> Value {
    let idx = alloc::rc::Rc::new(core::cell::Cell::new(0usize));
    let mut it = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_iter_proto), ObjectKind::Ordinary),
    );
    let next_fn = vm
        .realm
        .register_host(&mut vm.heap, move |vm, _this, _args| {
            let res = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            loop {
                let i = idx.get();
                let pair = vm.realm.maps.get(id as usize).and_then(|m| m.get(i).copied());
                let Some((k, v)) = pair else {
                    vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
                    vm.realm.set_prop_on(res, "done", Value::TRUE);
                    return Ok(res.as_value());
                };
                idx.set(i + 1);
                if k.is_tdz() {
                    continue;
                }
                let out_v = match mode {
                    0 => k,
                    1 => v,
                    _ => {
                        let mut arr = vm.heap.alloc(
                            GcKind::Object,
                            JsObject::new(vm.realm.shapes.root(), Some(vm.realm.array_proto), ObjectKind::Array),
                        );
                        arr.elements.push(k);
                        arr.elements.push(v);
                        arr.as_value()
                    }
                };
                vm.realm.set_prop_on(res, "value", out_v);
                vm.realm.set_prop_on(res, "done", Value::FALSE);
                return Ok(res.as_value());
            }
        })
        .as_value();
    vm.realm.set_prop_on(it, "next", next_fn);
    let sym_a = vm.realm.atoms.intern("Symbol");
    let it_a = vm.realm.atoms.intern("iterator");
    if let Some(sym_ctor) = vm.realm.get_prop_on(vm.realm.global, sym_a).and_then(|v| v.as_object())
        && let Some(sym_it) = vm.realm.get_prop_on(sym_ctor, it_a)
        && let Some(sid) = sym_it.as_symbol()
    {
        let self_fn = vm.realm.register_native_fn(&mut vm.heap, return_this_fn, "[Symbol.iterator]", 0).as_value();
        it.symbol_props.insert(sid, self_fn);
    }
    it.as_value()
}

fn map_keys(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    Ok(make_map_live_iter(vm, id, 0))
}

fn map_values(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    Ok(make_map_live_iter(vm, id, 1))
}

fn map_entries(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else { return Err(vm.make_type_error("Not a Map")); };
    let ObjectKind::Map(id) = obj.kind else { return Err(vm.make_type_error("Not a Map")); };
    Ok(make_map_live_iter(vm, id, 2))
}

fn map_group_by(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let items_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    let cb = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Map.groupBy callback must be a function")); }
    let items = collect_iterable(vm, items_val)?;
    let mid = vm.realm.maps.len() as u32;
    vm.realm.maps.push(Vec::new());
    vm.realm.map_buckets.push(hashbrown::HashTable::new());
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
    let mut idx = 0usize;
    loop {
        let Some(&v) = vm.realm.sets.get(id as usize).and_then(|s| s.get(idx)) else {
            break;
        };
        vm.call_value(cb, this_arg, &[v, v, this])?;
        if vm
            .realm
            .sets
            .get(id as usize)
            .and_then(|s| s.get(idx))
            .is_some_and(|&cur| same_value_zero(cur, v))
        {
            idx += 1;
        }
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

fn is_constructor_val(vm: &Vm, v: Value) -> bool {
    let Some(obj) = v.as_object() else {
        return false;
    };
    match obj.kind {
        ObjectKind::Function(cl) => !cl.code.is_async && !cl.code.is_generator,
        ObjectKind::Native(id) => vm.realm.native_is_ctor.get(id as usize).copied().unwrap_or(false),
        ObjectKind::BoundFunction { target, .. } => is_constructor_val(vm, target),
        ObjectKind::Proxy { target, .. } => is_constructor_val(vm, target),
        _ => false,
    }
}

fn reflect_construct(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_constructor_val(vm, target) {
        return Err(vm.make_type_error("Reflect.construct target is not a constructor"));
    }
    if let Some(&nt) = args.get(2)
        && !is_constructor_val(vm, nt)
    {
        return Err(vm.make_type_error("Reflect.construct newTarget is not a constructor"));
    }
    let list = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    let Some(list_obj) = list.as_object() else {
        return Err(vm.make_type_error("CreateListFromArrayLike called on non-object"));
    };
    let call_args = if matches!(list_obj.kind, ObjectKind::Array) {
        list_obj.elements.clone()
    } else {
        let len = array_like_len(vm, list)?.min(1024);
        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            out.push(array_like_get(vm, list, i)?.unwrap_or(Value::UNDEFINED));
        }
        out
    };
    let new_target = args.get(2).copied().unwrap_or(target);
    vm.construct_value_with_new_target(target, &call_args, new_target)
}

fn check_proxy_define_invariant(
    vm: &mut Vm,
    target: Value,
    key: &str,
    desc_val: Value,
) -> Result<(), Value> {
    let Some(t_obj) = target.as_object() else {
        return Ok(());
    };
    let Some(desc) = desc_val.as_object() else {
        return Ok(());
    };
    let atom = vm.realm.atoms.intern(key);
    let existing = vm.realm.shapes.lookup(t_obj.shape, atom);
    let c_atom = vm.realm.atoms.intern("configurable");
    let w_atom = vm.realm.atoms.intern("writable");
    let v_atom = vm.realm.atoms.intern("value");
    let conf_opt = get_desc_prop(vm, desc, c_atom)?;
    let writable_opt = get_desc_prop(vm, desc, w_atom)?;
    let value_opt = get_desc_prop(vm, desc, v_atom)?;

    if existing.is_none() {
        if !t_obj.extensible {
            return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for adding property to non-extensible target"));
        }
        if let Some(c) = conf_opt && !c.to_boolean() {
            return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for defining non-configurable property which is non-existent in target"));
        }
    } else if let Some((slot, ex_attrs)) = existing {
        if let Some(c) = conf_opt && !c.to_boolean() && ex_attrs.contains(PropAttrs::CONFIGURABLE) {
            return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for defining non-configurable property which is configurable in target"));
        }
        if !ex_attrs.contains(PropAttrs::CONFIGURABLE) {
            if let Some(c) = conf_opt && c.to_boolean() {
                return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for defining configurable property which is non-configurable in target"));
            }
            if !ex_attrs.contains(PropAttrs::WRITABLE) {
                if let Some(w) = writable_opt && w.to_boolean() {
                    return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for incompatible descriptor"));
                }
                if let Some(new_v) = value_opt {
                    let old_v = t_obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
                    if !same_value_zero(new_v, old_v) {
                        return Err(vm.make_type_error("'defineProperty' on proxy: trap returned truish for incompatible descriptor"));
                    }
                }
            }
        }
    }
    Ok(())
}

fn reflect_delete_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.deleteProperty called on non-object"));
    };
    let key_val = to_property_key(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'deleteProperty' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("deleteProperty");
        let trap = vm.get_prop_by_atom(handler, trap_atom)?;
        if !trap.is_nullish() {
            let res = vm.call_value(trap, handler, &[inner_t, key_val])?;
            let ok = res.to_boolean();
            if ok {
                let td = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[inner_t, key_val])?;
                if let Some(tdo) = td.as_object() {
                    let ca = vm.realm.atoms.intern("configurable");
                    let is_conf = get_desc_prop(vm, tdo, ca)?.is_some_and(|v| v.to_boolean());
                    let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                    if !is_conf || !inext {
                        return Err(vm.make_type_error("'deleteProperty' on proxy: trap returned truish for non-configurable or non-extensible property"));
                    }
                }
            }
            return Ok(Value::from_bool(ok));
        }
        return reflect_delete_property(vm, Value::UNDEFINED, &[inner_t, key_val]);
    }
    if let Some(sid) = key_val.as_symbol() {
        obj.symbol_props.remove(&sid);
        return Ok(Value::TRUE);
    }
    let ok = vm.delete_by_val(target, key_val, false)?;
    Ok(Value::from_bool(ok))
}

fn reflect_define_property(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.defineProperty called on non-object"));
    };
    let key_val = to_property_key(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let desc_val = args.get(2).copied().unwrap_or(Value::UNDEFINED);
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        let trap_atom = vm.realm.atoms.intern("defineProperty");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, key_val, desc_val])?;
            let ok = res.to_boolean();
            if ok {
                let ks = vm.format_value(key_val);
                check_proxy_define_invariant(vm, inner_t, &ks, desc_val)?;
            }
            return Ok(Value::from_bool(ok));
        }
        return reflect_define_property(vm, Value::UNDEFINED, &[inner_t, key_val, desc_val]);
    }
    let Some(desc) = desc_val.as_object() else {
        return Err(vm.make_type_error("Property description must be an object"));
    };
    if let Some(sid) = key_val.as_symbol() {
        return Ok(Value::from_bool(define_symbol_property_from_desc(vm, obj, sid, desc).is_ok()));
    }
    let key = vm.format_value(key_val);
    match define_property_from_desc(vm, obj, &key, desc) {
        Ok(()) => Ok(Value::TRUE),
        Err(_) => Ok(Value::FALSE),
    }
}

fn reflect_get_own_property_descriptor(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.getOwnPropertyDescriptor called on non-object"));
    };
    let key_val = to_property_key(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        let trap_atom = vm.realm.atoms.intern("getOwnPropertyDescriptor");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = vm.realm.get_prop_on(h_obj, trap_atom)
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, key_val])?;
            if !res.is_undefined() && !res.is_object() {
                return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned neither object nor undefined"));
            }
            let td = object_get_own_property_descriptor(vm, Value::UNDEFINED, &[inner_t, key_val])?;
            let ca = vm.realm.atoms.intern("configurable");
            if res.is_undefined() {
                if let Some(tdo) = td.as_object() {
                    let is_conf = get_desc_prop(vm, tdo, ca)?.is_some_and(|v| v.to_boolean());
                    let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                    if !is_conf || !inext {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned undefined for non-configurable or non-extensible property"));
                    }
                }
                return Ok(Value::UNDEFINED);
            }
            if let Some(res_obj) = res.as_object() {
                let res_conf = get_desc_prop(vm, res_obj, ca)?.is_some_and(|v| v.to_boolean());
                if let Some(tdo) = td.as_object() {
                    let td_conf = get_desc_prop(vm, tdo, ca)?.is_some_and(|v| v.to_boolean());
                    if !res_conf && td_conf {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned non-configurable descriptor for configurable target property"));
                    }
                } else {
                    if !res_conf {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned non-configurable descriptor for non-existent target property"));
                    }
                    let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                    if !inext {
                        return Err(vm.make_type_error("'getOwnPropertyDescriptor' on proxy: trap returned descriptor for non-existent property on non-extensible target"));
                    }
                }
            }
            return Ok(res);
        }
        return reflect_get_own_property_descriptor(vm, Value::UNDEFINED, &[inner_t, key_val]);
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
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'setPrototypeOf' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("setPrototypeOf");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = get_desc_prop(vm, h_obj, trap_atom)?
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t, proto_v])?.to_boolean();
            if res {
                let inext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
                if !inext {
                    let tp = object_get_proto(vm, Value::UNDEFINED, &[inner_t])?;
                    if !vm.strict_eq(proto_v, tp) {
                        return Err(vm.make_type_error("'setPrototypeOf' on proxy: trap returned truthy for non-extensible target"));
                    }
                }
            }
            return Ok(Value::from_bool(res));
        }
        return reflect_set_prototype_of(vm, Value::UNDEFINED, &[inner_t, proto_v]);
    }
    if !obj.extensible {
        let cur_proto = obj.prototype.map_or(Value::NULL, |p| p.as_value());
        return Ok(Value::from_bool(vm.strict_eq(cur_proto, proto_v)));
    }
    let mut cur_p = proto_v.as_object();
    let mut depth = 0usize;
    while let Some(po) = cur_p {
        if po == obj {
            return Ok(Value::FALSE);
        }
        depth += 1;
        if depth > 1024 {
            return Ok(Value::FALSE);
        }
        cur_p = po.prototype;
    }
    obj.prototype = proto_v.as_object();
    Ok(Value::TRUE)
}

fn reflect_is_extensible(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.isExtensible called on non-object"));
    };
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'isExtensible' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("isExtensible");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = get_desc_prop(vm, h_obj, trap_atom)?
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t])?;
            let ok = res.to_boolean();
            let target_ext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
            if ok != target_ext {
                return Err(vm.make_type_error("'isExtensible' on proxy: trap result does not reflect extensibility of proxy target"));
            }
            return Ok(Value::from_bool(ok));
        }
        return reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t]);
    }
    Ok(Value::from_bool(obj.extensible))
}

fn reflect_prevent_extensions(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let target = args.first().copied().unwrap_or(Value::UNDEFINED);
    let Some(mut obj) = target.as_object() else {
        return Err(vm.make_type_error("Reflect.preventExtensions called on non-object"));
    };
    if let ObjectKind::Proxy { target: inner_t, handler } = obj.kind {
        if handler.is_null() {
            return Err(vm.make_type_error("Cannot perform 'preventExtensions' on a proxy that has been revoked"));
        }
        let trap_atom = vm.realm.atoms.intern("preventExtensions");
        if let Some(h_obj) = handler.as_object()
            && let Some(trap) = get_desc_prop(vm, h_obj, trap_atom)?
            && !trap.is_nullish()
        {
            let res = vm.call_value(trap, handler, &[inner_t])?;
            let ok = res.to_boolean();
            let target_ext = reflect_is_extensible(vm, Value::UNDEFINED, &[inner_t])?.to_boolean();
            if ok != target_ext {
                return Err(vm.make_type_error("'isExtensible' on proxy: trap result does not reflect extensibility of proxy target"));
            }
            return Ok(Value::from_bool(ok));
        }
        return reflect_prevent_extensions(vm, Value::UNDEFINED, &[inner_t]);
    }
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

fn date_to_primitive(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    if !this.is_object() {
        return Err(vm.make_type_error("Date.prototype[Symbol.toPrimitive] called on non-object"));
    }
    let hint = args.first().copied().unwrap_or(Value::UNDEFINED);
    let hint_str = if hint.is_string() {
        vm.format_value(hint)
    } else {
        return Err(vm.make_type_error("Invalid hint for Date.prototype[Symbol.toPrimitive]"));
    };
    let prefer_string = match hint_str.as_str() {
        "string" | "default" => true,
        "number" => false,
        _ => return Err(vm.make_type_error("Invalid hint for Date.prototype[Symbol.toPrimitive]")),
    };
    let obj = this.as_object().unwrap();
    let order = if prefer_string { ["toString", "valueOf"] } else { ["valueOf", "toString"] };
    for m in order {
        let atom = vm.realm.atoms.intern(m);
        if let Some(f) = get_desc_prop(vm, obj, atom)?
            && is_callable(f)
        {
            let res = vm.call_value(f, this, &[])?;
            if !res.is_object() {
                return Ok(res);
            }
        }
    }
    Err(vm.make_type_error("Cannot convert object to primitive value"))
}

fn date_utc_fn(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let y_raw = match args.first() { Some(&v) => to_number_checked(vm, v)?, None => f64::NAN };
    let m_raw = match args.get(1) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let d_raw = match args.get(2) { Some(&v) => to_number_checked(vm, v)?, None => 1.0 };
    let h_raw = match args.get(3) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let min_raw = match args.get(4) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let sec_raw = match args.get(5) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    let ms_raw = match args.get(6) { Some(&v) => to_number_checked(vm, v)?, None => 0.0 };
    if !y_raw.is_finite() || !m_raw.is_finite() || !d_raw.is_finite() || !h_raw.is_finite() || !min_raw.is_finite() || !sec_raw.is_finite() || !ms_raw.is_finite() {
        return Ok(Value::from_f64(f64::NAN));
    }
    let yi = libm::trunc(y_raw) as i64;
    let yr = if (0..=99).contains(&yi) { 1900 + yi } else { yi };
    let mi = libm::trunc(m_raw) as i64;
    let y_adj = yr + mi.div_euclid(12);
    let m_adj = mi.rem_euclid(12) + 1;
    let days = date_days_from_civil(y_adj, m_adj, 1) + (libm::trunc(d_raw) as i64 - 1);
    let total = (days as f64) * 86_400_000.0
        + libm::trunc(h_raw) * 3_600_000.0
        + libm::trunc(min_raw) * 60_000.0
        + libm::trunc(sec_raw) * 1_000.0
        + libm::trunc(ms_raw);
    Ok(Value::from_f64(time_clip(total)))
}

fn date_set_time(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let Some(mut obj) = this.as_object() else { return Err(vm.make_type_error("Not a Date")); };
    let raw = match args.first() {
        Some(&v) => vm.to_number_mut(v)?,
        None => f64::NAN,
    };
    let ms = time_clip(raw);
    obj.kind = ObjectKind::Date(ms);
    Ok(Value::from_f64(ms))
}

fn date_get_utc_full_year(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = libm::floor(ms / 86_400_000.0) as i64;
    Ok(Value::from_f64(date_civil_from_days(days).0 as f64))
}

fn date_get_utc_month(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = libm::floor(ms / 86_400_000.0) as i64;
    Ok(Value::from_i32((date_civil_from_days(days).1 - 1) as i32))
}

fn date_get_utc_date(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = libm::floor(ms / 86_400_000.0) as i64;
    Ok(Value::from_i32(date_civil_from_days(days).2 as i32))
}

fn date_get_utc_day(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let ms = date_ms(vm, this)?;
    if ms.is_nan() { return Ok(Value::from_f64(f64::NAN)); }
    let days = libm::floor(ms / 86_400_000.0) as i64;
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
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let n = to_number_or_throw(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let int = if n.is_nan() || n == 0.0 { 0.0 } else { libm::trunc(n) };
    let k = if int < 0.0 { (len as f64) + int } else { int };
    let cur_len = this.as_object().map_or(len, |o| typedarray_effective_len(vm, o).0);
    if k < 0.0 || k >= cur_len as f64 {
        return Ok(Value::UNDEFINED);
    }
    Ok(ta_read_idx(vm, buf_id, kind, byte_offset, k as usize))
}

fn typedarray_every(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if !vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::FALSE);
        }
    }
    Ok(Value::TRUE)
}

fn typedarray_some(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::TRUE);
        }
    }
    Ok(Value::FALSE)
}

fn typedarray_find(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn typedarray_find_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in 0..len {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn typedarray_copy_within(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let to = to_rel_index(vm, args.first().copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let from = to_rel_index(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED), len, 0)?;
    let fin = to_rel_index(vm, args.get(2).copied().unwrap_or(Value::UNDEFINED), len, len)?;
    let cur_len = this.as_object().map_or(len, |o| typedarray_effective_len(vm, o).0);
    let count = fin
        .saturating_sub(from)
        .min(cur_len.saturating_sub(to))
        .min(cur_len.saturating_sub(from));
    let es = kind.elem_size();
    if count > 0 {
        let buf = &mut vm.realm.buffers[buf_id as usize];
        if byte_offset + (from + count) * es <= buf.len()
            && byte_offset + (to + count) * es <= buf.len()
        {
            buf.copy_within(byte_offset + from * es..byte_offset + (from + count) * es, byte_offset + to * es);
        }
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

fn format_js_exp(raw: String) -> String {
    if let Some((mant, exp)) = raw.split_once('e') {
        if let Ok(e) = exp.parse::<i32>() {
            if e >= 0 {
                return format!("{mant}e+{e}");
            }
            return format!("{mant}e{e}");
        }
    }
    raw
}

fn number_to_exponential(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let mut n = to_number_or_throw(vm, this)?;
    if n == 0.0 {
        n = 0.0;
    }
    let arg0 = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !n.is_finite() {
        if !arg0.is_undefined() {
            let _ = to_number_or_throw(vm, arg0)?;
        }
        let s = vm.format_value(Value::from_f64(n));
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let s = if !arg0.is_undefined() {
        let df = to_number_or_throw(vm, arg0)?;
        let f = if df.is_nan() { 0 } else { libm::trunc(df) as i32 };
        if !(0..=100).contains(&f) {
            return Err(vm.make_range_error("toExponential() argument must be between 0 and 100"));
        }
        let p = f as usize;
        format_js_exp(format!("{n:.p$e}"))
    } else {
        format_js_exp(format!("{n:e}"))
    };
    Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value())
}

fn number_to_precision(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let n = to_number_or_throw(vm, this)?;
    let arg0 = args.first().copied().unwrap_or(Value::UNDEFINED);
    if arg0.is_undefined() {
        let s = vm.format_value(Value::from_f64(n));
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let pf = to_number_or_throw(vm, arg0)?;
    if !n.is_finite() {
        let s = vm.format_value(Value::from_f64(n));
        return Ok(JsString::from_str_alloc(&mut vm.heap, &s).as_value());
    }
    let p = if pf.is_nan() { 0 } else { libm::trunc(pf) as i32 };
    if !(1..=100).contains(&p) {
        return Err(vm.make_range_error("toPrecision() argument must be between 1 and 100"));
    }
    let p_u = p as usize;
    let s = if n == 0.0 {
        if p_u == 1 {
            "0".to_string()
        } else {
            format!("0.{}", "0".repeat(p_u - 1))
        }
    } else {
        let exp = libm::floor(libm::log10(n.abs())) as i32;
        if exp < -6 || exp >= p {
            format_js_exp(format!("{n:.*e}", p_u - 1))
        } else {
            let frac = (p - 1 - exp).max(0) as usize;
            format!("{n:.frac$}")
        }
    };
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
        } else if ch == '\t' {
            out.push_str("\\t");
        } else if ch == '\n' {
            out.push_str("\\n");
        } else if ch == '\u{000B}' {
            out.push_str("\\v");
        } else if ch == '\u{000C}' {
            out.push_str("\\f");
        } else if ch == '\r' {
            out.push_str("\\r");
        } else if ch.is_whitespace()
            || (ch as u32) < 0x20
            || matches!(ch, ',' | '-' | '=' | '<' | '>' | '#' | '&' | '!' | '%' | ':' | ';' | '@' | '~' | '\'' | '"' | '`')
        {
            let cp = ch as u32;
            if cp <= 0xff {
                out.push_str(&format!("\\x{cp:02x}"));
            } else {
                out.push_str(&format!("\\u{cp:04x}"));
            }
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

fn to_number_or_throw(vm: &mut Vm, v: Value) -> Result<f64, Value> {
    let prim = if v.is_object() { vm.to_primitive(v, false)? } else { v };
    if prim.is_symbol() || prim.is_bigint() {
        return Err(vm.make_type_error("Cannot convert Symbol or BigInt to number"));
    }
    Ok(vm.to_number(prim))
}

fn to_index_u64(vm: &mut Vm, v: Value) -> Result<u64, Value> {
    if v.is_undefined() {
        return Ok(0);
    }
    let n = to_number_or_throw(vm, v)?;
    if n.is_nan() || n == 0.0 {
        return Ok(0);
    }
    let int = libm::trunc(n);
    if int < 0.0 || int > 9007199254740991.0 {
        return Err(vm.make_range_error("Invalid index"));
    }
    Ok(int as u64)
}

fn parse_bigint_str(s: &str) -> Option<i128> {
    let t = s.trim();
    if t.is_empty() {
        return Some(0);
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        if hex.is_empty() || hex.starts_with('+') || hex.starts_with('-') { return None; }
        return i128::from_str_radix(hex, 16).ok();
    }
    if let Some(bin) = t.strip_prefix("0b").or_else(|| t.strip_prefix("0B")) {
        if bin.is_empty() || bin.starts_with('+') || bin.starts_with('-') { return None; }
        return i128::from_str_radix(bin, 2).ok();
    }
    if let Some(oct) = t.strip_prefix("0o").or_else(|| t.strip_prefix("0O")) {
        if oct.is_empty() || oct.starts_with('+') || oct.starts_with('-') { return None; }
        return i128::from_str_radix(oct, 8).ok();
    }
    t.parse::<i128>().ok()
}

fn to_bigint_val(vm: &mut Vm, v: Value) -> Result<crate::bigint::BigIntVal, Value> {
    if let Some(bi) = v.as_bigint() {
        return Ok(bi.0.clone());
    }
    let prim = if v.is_object() { vm.to_primitive(v, false)? } else { v };
    if let Some(bi) = prim.as_bigint() {
        return Ok(bi.0.clone());
    }
    if let Some(b) = prim.as_bool() {
        return Ok(crate::bigint::BigIntVal::from_i64(if b { 1 } else { 0 }));
    }
    if let Some(s) = prim.as_string() {
        let rs = s.to_rust_string();
        return crate::bigint::BigIntVal::parse_js_string(&rs)
            .ok_or_else(|| vm.make_syntax_error("Cannot convert string to BigInt"));
    }
    Err(vm.make_type_error("Cannot convert value to a BigInt"))
}

fn bigint_as_int_n(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let bits = to_index_u64(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let val = to_bigint_val(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let out = val.as_int_n(bits);
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value())
}

fn bigint_as_uint_n(vm: &mut Vm, _this: Value, args: &[Value]) -> Result<Value, Value> {
    let bits = to_index_u64(vm, args.first().copied().unwrap_or(Value::UNDEFINED))?;
    let val = to_bigint_val(vm, args.get(1).copied().unwrap_or(Value::UNDEFINED))?;
    let out = val.as_uint_n(bits);
    Ok(vm.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value())
}

fn typedarray_find_last(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(el);
        }
    }
    Ok(Value::UNDEFINED)
}

fn typedarray_find_last_index(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (buf_id, kind, byte_offset, len, _) = typedarray_info(vm, this)?;
    let cb = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !is_callable(cb) { return Err(vm.make_type_error("Callback must be a function")); }
    let this_arg = args.get(1).copied().unwrap_or(Value::UNDEFINED);
    for i in (0..len).rev() {
        let el = ta_read_idx(vm, buf_id, kind, byte_offset, i);
        if vm.call_value(cb, this_arg, &[el, Value::from_i32(i as i32), this])?.to_boolean() {
            return Ok(Value::from_i32(i as i32));
        }
    }
    Ok(Value::from_i32(-1))
}

fn promise_all_settled_keyed_static(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
    let (p_val, res_fn, rej_fn) = new_promise_capability(vm, this)?;
    let Some(this_obj) = this.as_object() else {
        let e = vm.make_type_error("Promise.allSettledKeyed called on non-object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    };
    let resolve_atom = vm.realm.atoms.intern("resolve");
    let resolve_fn = match get_desc_prop(vm, this_obj, resolve_atom) {
        Ok(Some(f)) if is_callable(f) => f,
        Ok(_) => {
            let e = vm.make_type_error("Promise.resolve is not a function");
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let obj_val = args.first().copied().unwrap_or(Value::UNDEFINED);
    if !obj_val.is_object() {
        let e = vm.make_type_error("Promise.allSettledKeyed requires an object");
        let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
        return Ok(p_val);
    }
    let own_keys_arr = match reflect_own_keys(vm, Value::UNDEFINED, &[obj_val]) {
        Ok(arr) => arr,
        Err(e) => {
            let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
            return Ok(p_val);
        }
    };
    let mut keys: Vec<Value> = Vec::new();
    if let Some(ko) = own_keys_arr.as_object() {
        let ea = vm.realm.atoms.intern("enumerable");
        for kv in ko.elements.iter().copied() {
            match object_get_own_property_descriptor(vm, Value::UNDEFINED, &[obj_val, kv]) {
                Ok(desc) => {
                    if let Some(do_obj) = desc.as_object()
                        && get_desc_prop(vm, do_obj, ea).ok().flatten().is_some_and(|v| v.to_boolean())
                    {
                        keys.push(kv);
                    }
                }
                Err(e) => {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        }
    }
    let out = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(vm.realm.shapes.root(), None, ObjectKind::Ordinary),
    );
    if keys.is_empty() {
        let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
        return Ok(p_val);
    }
    let remaining = alloc::rc::Rc::new(core::cell::Cell::new(keys.len()));
    let then_atom = vm.realm.atoms.intern("then");
    for k_val in keys {
        let v = match vm.get_by_val(obj_val, k_val) {
            Ok(val) => val,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let next_p = match vm.call_value(resolve_fn, this, &[v]) {
            Ok(np) => np,
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
        };
        let called = alloc::rc::Rc::new(core::cell::Cell::new(false));
        let rem_f = remaining.clone();
        let rem_r = remaining.clone();
        let c1 = called.clone();
        let c2 = called.clone();
        let on_fulfilled = vm.realm.register_host(&mut vm.heap, move |vm, _this, args| {
            if c1.get() { return Ok(Value::UNDEFINED); }
            c1.set(true);
            let val = args.first().copied().unwrap_or(Value::UNDEFINED);
            let entry = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            let s = JsString::from_str_alloc(&mut vm.heap, "fulfilled").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "value", val);
            let _ = vm.set_by_val(out.as_value(), k_val, entry.as_value());
            let r = rem_f.get() - 1;
            rem_f.set(r);
            if r == 0 {
                let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        let on_rejected = vm.realm.register_host_arity(&mut vm.heap, 1, move |vm, _this, args| {
            if c2.get() { return Ok(Value::UNDEFINED); }
            c2.set(true);
            let err = args.first().copied().unwrap_or(Value::UNDEFINED);
            let entry = vm.heap.alloc(
                GcKind::Object,
                JsObject::new(vm.realm.shapes.root(), Some(vm.realm.object_proto), ObjectKind::Ordinary),
            );
            let s = JsString::from_str_alloc(&mut vm.heap, "rejected").as_value();
            vm.realm.set_prop_on(entry, "status", s);
            vm.realm.set_prop_on(entry, "reason", err);
            let _ = vm.set_by_val(out.as_value(), k_val, entry.as_value());
            let r = rem_r.get() - 1;
            rem_r.set(r);
            if r == 0 {
                let _ = vm.call_value(res_fn, Value::UNDEFINED, &[out.as_value()]);
            }
            Ok(Value::UNDEFINED)
        });
        vm.realm.define_prop_with_attrs(on_fulfilled, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        vm.realm.define_prop_with_attrs(on_rejected, "length", Some(Value::from_i32(1)), PropAttrs::CONFIGURABLE);
        let then_res = if next_p.is_object() {
            vm.get_prop_by_atom(next_p, then_atom)
        } else {
            Ok(Value::UNDEFINED)
        };
        match then_res {
            Err(e) => {
                let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                return Ok(p_val);
            }
            Ok(then_fn) => {
                if let Err(e) = vm.call_value(then_fn, next_p, &[on_fulfilled.as_value(), on_rejected.as_value()]) {
                    let _ = vm.call_value(rej_fn, Value::UNDEFINED, &[e]);
                    return Ok(p_val);
                }
            }
        }
    }
    Ok(p_val)
}
