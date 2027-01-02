//! Register Bytecode VM Interpreter:
//! - Explicit VM call-frame stack (`Vec<CallFrame>`) and register file (`Vec<Value>`),
//!   with zero native Rust recursion per JS call.
//! - Monomorphic inline caches (`FeedbackSlot`) for property loads/stores.
//! - Interrupt flag polling, stack/heap limits, and exception unwinding across frames.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

use crate::bytecode::{CodeBlock, FeedbackSlot, Op};
use crate::heap::{GcHeap, GcKind, GcPtr};
use crate::job::Job;
use crate::object::{Closure, JsObject, ObjectKind, PropAttrs, Upvalue};
use crate::realm::{NativeCallable, PromiseReaction, PromiseRecord, PromiseState, Realm, RuntimeLimits};
use crate::regexp::CompiledRegExp;
use crate::string::JsString;
use crate::value::{JsBigInt, Value};

#[derive(Clone, Copy)]
struct TryHandler {
    catch_pc: u32,
    err_reg: u16,
}

#[derive(Clone, Copy)]
pub(crate) struct CallFrame {
    closure: GcPtr<Closure>,
    callee_obj: Option<GcPtr<JsObject>>,
    code: GcPtr<CodeBlock>,
    pc: usize,
    base: usize,
    ret_dst: u16,
    is_ctor: bool,
    ctor_obj: Option<GcPtr<JsObject>>,
    argc: u16,
}

pub struct Vm {
    pub heap: GcHeap,
    pub realm: Realm,
    pub limits: RuntimeLimits,
    pub code_cache: hashbrown::HashMap<u64, GcPtr<CodeBlock>>,
    pub(crate) regs: Vec<Value>,
    pub(crate) reg_top: usize,
    pub(crate) frames: Vec<CallFrame>,
    try_handlers: Vec<(usize, TryHandler)>,
    args_spill: Vec<(usize, Vec<Value>)>,
    open_upvalues: Vec<GcPtr<Upvalue>>,
    with_stack: Vec<(usize, GcPtr<JsObject>)>,
    reentry_depth: u16,
    pub(crate) steps: u64,
    yielded: Option<(Value, u16)>,
    awaited: Option<(Value, u16)>,
    pub last_source: Option<String>,
    pub jit_enabled: bool,
    pub(crate) jit_depth: usize,
    pub(crate) jit_reg_bases: Vec<usize>,
    pub(crate) jit_closures: Vec<GcPtr<Closure>>,
    pub(crate) jit_try_stack: Vec<(u32, u16)>,
    pub native_construct_active: bool,
    pub pending_rejections: Vec<(u32, Value)>,
    pub unhandled_rejections: Vec<String>,
    pub(crate) temp_roots: Vec<Value>,
    #[cfg(feature = "std")]
    eval_start: Option<std::time::Instant>,
    mat_us: u64,
    mat_count: u64,
    #[cfg(feature = "std")]
    pub(crate) prof_enabled: bool,
    #[cfg(feature = "std")]
    pub(crate) native_prof: Vec<(u64, u64)>,
    #[cfg(feature = "std")]
    pub(crate) total_ops: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Rooted(usize);

#[derive(Clone, Copy, Debug)]
pub struct RootedObj(usize);

pub struct RootScope<'a> {
    vm: &'a mut Vm,
    base_len: usize,
}

impl<'a> RootScope<'a> {
    #[inline]
    pub fn root(&mut self, val: Value) -> Rooted {
        let idx = self.vm.temp_roots.len();
        self.vm.temp_roots.push(val);
        Rooted(idx)
    }

    #[inline]
    pub fn get(&self, r: Rooted) -> Value {
        self.vm.temp_roots[r.0]
    }

    #[inline]
    pub fn set(&mut self, r: Rooted, val: Value) {
        self.vm.temp_roots[r.0] = val;
    }

    #[inline]
    pub fn root_obj(&mut self, obj: GcPtr<JsObject>) -> RootedObj {
        let idx = self.vm.temp_roots.len();
        self.vm.temp_roots.push(obj.as_value());
        RootedObj(idx)
    }

    #[inline]
    pub fn obj(&self, r: RootedObj) -> GcPtr<JsObject> {
        self.vm.temp_roots[r.0]
            .as_object()
            .expect("RootedObj must be object")
    }

    #[inline]
    pub fn obj_val(&self, r: RootedObj) -> Value {
        self.vm.temp_roots[r.0]
    }

    #[inline]
    pub fn alloc_obj(
        &mut self,
        proto: Option<GcPtr<JsObject>>,
        kind: ObjectKind,
    ) -> RootedObj {
        let shape = self.vm.realm.shapes.root();
        let obj = self
            .vm
            .heap
            .alloc(GcKind::Object, JsObject::new(shape, proto, kind));
        self.root_obj(obj)
    }

    #[inline]
    pub fn alloc_array(&mut self) -> RootedObj {
        let proto = Some(self.vm.realm.array_proto);
        self.alloc_obj(proto, ObjectKind::Array)
    }
}

impl core::ops::Deref for RootScope<'_> {
    type Target = Vm;
    #[inline]
    fn deref(&self) -> &Vm {
        self.vm
    }
}

impl core::ops::DerefMut for RootScope<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Vm {
        self.vm
    }
}

impl Drop for RootScope<'_> {
    #[inline]
    fn drop(&mut self) {
        self.vm.temp_roots.truncate(self.base_len);
    }
}

#[inline]
fn fmt_i32_ascii(n: i32, buf: &mut [u8; 16]) -> &[u8] {
    if n == 0 {
        buf[0] = b'0';
        return &buf[..1];
    }
    let neg = n < 0;
    let mut v = n.unsigned_abs();
    let mut pos = 16;
    while v > 0 {
        pos -= 1;
        buf[pos] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    if neg {
        pos -= 1;
        buf[pos] = b'-';
    }
    &buf[pos..]
}

impl Vm {
    pub fn new() -> Self {
        let mut heap = GcHeap::new();
        let realm = Realm::new(&mut heap);
        let mut vm = Self {
            heap,
            realm,
            limits: RuntimeLimits::default(),
            code_cache: hashbrown::HashMap::new(),
            regs: vec![Value::UNDEFINED; 65536],
            reg_top: 0,
            frames: Vec::with_capacity(64),
            try_handlers: Vec::new(),
            args_spill: Vec::new(),
            open_upvalues: Vec::new(),
            with_stack: Vec::new(),
            reentry_depth: 0,
            steps: 0,
            yielded: None,
            awaited: None,
            last_source: None,
            jit_enabled: cfg!(all(
                feature = "jit",
                feature = "std",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )),
            jit_depth: 0,
            jit_reg_bases: Vec::new(),
            jit_closures: Vec::new(),
            jit_try_stack: Vec::with_capacity(16),
            native_construct_active: false,
            pending_rejections: Vec::new(),
            unhandled_rejections: Vec::new(),
            temp_roots: Vec::new(),
            #[cfg(feature = "std")]
            eval_start: None,
            mat_us: 0,
            mat_count: 0,
            #[cfg(feature = "std")]
            prof_enabled: std::env::var_os("AERO_DEBUG_TRACE").is_some(),
            #[cfg(feature = "std")]
            native_prof: Vec::new(),
            #[cfg(feature = "std")]
            total_ops: 0,
        };
        #[cfg(feature = "std")]
        if std::env::var_os("AERO_GC_STRESS").is_some_and(|v| v != "0") {
            vm.heap.stress_mode = true;
        }
        crate::builtins::install_iterator_helpers(&mut vm);
        vm
    }

    pub fn eval_code(&mut self, code: GcPtr<CodeBlock>) -> Result<Value, String> {
        if self.frames.is_empty() {
            self.steps = 0;
            #[cfg(feature = "std")]
            {
                self.eval_start = Some(std::time::Instant::now());
            }
        }
        let closure = self.heap.alloc(
            GcKind::Closure,
            Closure {
                code,
                upvalues: Vec::new(),
            },
        );
        let res = self
            .call_closure(closure, self.realm.global.as_value(), &[], false)
            .map_err(|e| self.format_value(e))?;
        self.run_microtasks();
        Ok(res)
    }

    pub fn call_value(
        &mut self,
        callee: Value,
        this_arg: Value,
        args: &[Value],
    ) -> Result<Value, Value> {
        let Some(obj) = callee.as_object() else {
            let hint = self.frames.last().map(|f| {
                let n = &f.closure.code.name;
                format!(" in '{n}' pc={}", f.pc)
            }).unwrap_or_default();
            let msg = format!("value is not a function{hint}");
            return Err(self.make_type_error(&msg));
        };
        match obj.kind {
            ObjectKind::Function(cl) => self.call_closure(cl, this_arg, args, false),
            ObjectKind::Native(id) => self.call_native(id, this_arg, args),
            ObjectKind::BoundFunction {
                target,
                this_arg: bound_this,
            } => {
                if obj.elements.is_empty() {
                    self.call_value(target, bound_this, args)
                } else {
                    let mut combined = obj.elements.clone();
                    combined.extend_from_slice(args);
                    self.call_value(target, bound_this, &combined)
                }
            }
            ObjectKind::Proxy { target, handler } => {
                let apply_atom = self.realm.atoms.intern("apply");
                if let Some(h_obj) = handler.as_object()
                    && let Some(trap) = self.realm.get_prop_on(h_obj, apply_atom)
                    && !trap.is_nullish()
                {
                    let mut arg_arr = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.array_proto),
                            ObjectKind::Array,
                        ),
                    );
                    arg_arr.elements = args.to_vec();
                    return self.call_value(trap, handler, &[target, this_arg, arg_arr.as_value()]);
                }
                self.call_value(target, this_arg, args)
            }
            _ => {
                let hint = self.frames.last().map(|f| {
                    let n = &f.closure.code.name;
                    format!(" in '{n}' pc={}", f.pc)
                }).unwrap_or_default();
                let msg = format!("value is not a function{hint}");
                Err(self.make_type_error(&msg))
            }
        }
    }

    pub fn construct_value(&mut self, ctor: Value, args: &[Value]) -> Result<Value, Value> {
        self.construct_value_with_new_target(ctor, args, ctor)
    }

    pub fn construct_value_with_new_target(
        &mut self,
        ctor: Value,
        args: &[Value],
        new_target: Value,
    ) -> Result<Value, Value> {
        let Some(obj) = ctor.as_object() else {
            return Err(self.make_type_error("value is not a constructor"));
        };
        let nt_obj = new_target.as_object().unwrap_or(obj);
        match obj.kind {
            ObjectKind::Function(cl) => {
                let proto_atom = self.realm.atoms.intern("prototype");
                let proto_val = self.realm.get_prop_on(nt_obj, proto_atom).unwrap_or(Value::UNDEFINED);
                let res = self.push_frame(cl, Some(nt_obj), proto_val, args, 0, true);
                match res {
                    Ok(()) => self.run_until_depth(self.frames.len() - 1),
                    Err(e) => Err(e),
                }
            }
            ObjectKind::Native(id) => {
                if !self.realm.native_is_ctor.get(id as usize).copied().unwrap_or(false) {
                    return Err(self.make_type_error("value is not a constructor"));
                }
                let proto_atom = self.realm.atoms.intern("prototype");
                let nt_proto = self
                    .realm
                    .get_prop_on(nt_obj, proto_atom)
                    .and_then(|v| v.as_object())
                    .or_else(|| self.realm.get_prop_on(obj, proto_atom).and_then(|v| v.as_object()))
                    .unwrap_or(self.realm.object_proto);
                let new_obj = self.heap.alloc(
                    GcKind::Object,
                    JsObject::new(self.realm.shapes.root(), Some(nt_proto), ObjectKind::Ordinary),
                );
                let prev_nc = self.native_construct_active;
                self.native_construct_active = true;
                let v = self.call_native(id, new_obj.as_value(), args);
                self.native_construct_active = prev_nc;
                let v = v?;
                if let Some(mut v_obj) = v.as_object() {
                    if new_target != ctor
                        && let Some(p) = self.realm.get_prop_on(nt_obj, proto_atom).and_then(|x| x.as_object())
                    {
                        v_obj.prototype = Some(p);
                    }
                    Ok(v)
                } else {
                    Ok(new_obj.as_value())
                }
            }
            ObjectKind::BoundFunction { target, .. } => {
                let forwarded_nt = if new_target == ctor { target } else { new_target };
                if obj.elements.is_empty() {
                    self.construct_value_with_new_target(target, args, forwarded_nt)
                } else {
                    let mut combined = obj.elements.clone();
                    combined.extend_from_slice(args);
                    self.construct_value_with_new_target(target, &combined, forwarded_nt)
                }
            }
            ObjectKind::Proxy { target, handler } => {
                if handler.is_null() {
                    return Err(self.make_type_error("Cannot perform 'construct' on a proxy that has been revoked"));
                }
                let ctor_atom = self.realm.atoms.intern("construct");
                if let Some(h_obj) = handler.as_object()
                    && let Some(trap) = self.realm.get_prop_on(h_obj, ctor_atom)
                    && !trap.is_nullish()
                {
                    let mut arg_arr = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.array_proto),
                            ObjectKind::Array,
                        ),
                    );
                    arg_arr.elements = args.to_vec();
                    let res = self.call_value(trap, handler, &[target, arg_arr.as_value(), new_target])?;
                    if !res.is_object() {
                        return Err(self.make_type_error("'construct' on proxy: trap returned non-object"));
                    }
                    return Ok(res);
                }
                let forwarded_nt = if new_target == ctor { target } else { new_target };
                self.construct_value_with_new_target(target, args, forwarded_nt)
            }
            _ => Err(self.make_type_error("value is not a constructor")),
        }
    }

    pub(crate) fn call_native(
        &mut self,
        id: u32,
        this_arg: Value,
        args: &[Value],
    ) -> Result<Value, Value> {
        let idx = id as usize;
        #[cfg(feature = "std")]
        let prof_t0 = if self.prof_enabled {
            Some(std::time::Instant::now())
        } else {
            None
        };
        if let Some(NativeCallable::StaticLeaf(f)) = self.realm.natives.get(idx) {
            let func = *f;
            let out = func(self, this_arg, args);
            #[cfg(feature = "std")]
            if let Some(t0) = prof_t0 {
                if self.native_prof.len() <= idx {
                    self.native_prof.resize(idx + 1, (0, 0));
                }
                self.native_prof[idx].0 = self.native_prof[idx].0.saturating_add(t0.elapsed().as_micros() as u64);
                self.native_prof[idx].1 += 1;
            }
            return out;
        }
        // Root `this_arg` and `args` across the native call so any GC triggered inside
        // callbacks/getters cannot sweep incoming arguments.
        let base_roots = self.temp_roots.len();
        self.temp_roots.push(this_arg);
        self.temp_roots.extend_from_slice(args);
        // Temporarily swap out Host closure if needed to avoid double &mut self borrow.
        let out = match self.realm.natives.get(idx) {
            Some(NativeCallable::Static(f)) | Some(NativeCallable::StaticLeaf(f)) => {
                let func = *f;
                func(self, this_arg, args)
            }
            Some(NativeCallable::Host(_)) => {
                // Replace with dummy static temporarily
                let mut slot = NativeCallable::Static(|_, _, _| Ok(Value::UNDEFINED));
                core::mem::swap(&mut self.realm.natives[idx], &mut slot);
                let res = match &mut slot {
                    NativeCallable::Host(h) => h(self, this_arg, args),
                    NativeCallable::Static(_) | NativeCallable::StaticLeaf(_) => Ok(Value::UNDEFINED),
                };
                core::mem::swap(&mut self.realm.natives[idx], &mut slot);
                res
            }
            None => Err(self.make_type_error("invalid native function")),
        };
        self.temp_roots.truncate(base_roots);
        #[cfg(feature = "std")]
        if let Some(t0) = prof_t0 {
            if self.native_prof.len() <= idx {
                self.native_prof.resize(idx + 1, (0, 0));
            }
            self.native_prof[idx].0 = self.native_prof[idx].0.saturating_add(t0.elapsed().as_micros() as u64);
            self.native_prof[idx].1 += 1;
        }
        out
    }

    pub(crate) fn call_super_closure(
        &mut self,
        closure: GcPtr<Closure>,
        this_arg: Value,
        args: &[Value],
    ) -> Result<Value, Value> {
        self.push_frame(closure, None, this_arg, args, 0, false)?;
        if let Some(f) = self.frames.last_mut() {
            f.is_ctor = true;
            f.ctor_obj = this_arg.as_object();
        }
        let res = self.run_until_depth(self.frames.len() - 1)?;
        Ok(if res.as_object().is_some() { res } else { this_arg })
    }

    pub fn call_closure(
        &mut self,
        closure: GcPtr<Closure>,
        this_arg: Value,
        args: &[Value],
        is_ctor: bool,
    ) -> Result<Value, Value> {
        let mut code = closure.code;
        if code.lazy {
            self.materialize_lazy_code(code)?;
        }
        if !is_ctor && code.is_class_ctor {
            return Err(self.make_type_error("Class constructor cannot be invoked without 'new'"));
        }
        #[cfg(feature = "jit")]
        if self.jit_enabled && !is_ctor && args.len() <= 4 && args.len() >= code.arity as usize {
            let mut i32_args = [0i32; 4];
            let mut all_i32 = true;
            for (i, a) in args.iter().enumerate() {
                if let Some(iv) = a.as_i32() {
                    i32_args[i] = iv;
                } else {
                    all_i32 = false;
                    break;
                }
            }
            if all_i32 {
                code.hot_count = code.hot_count.saturating_add(1);
                let has_back_jump = code.ops.iter().enumerate().any(|(pc, op)| {
                    matches!(*op, Op::Jump { target } if (target as usize) <= pc)
                });
                if !code.jit_attempted && code.jit_code.is_none() && (code.hot_count >= 8 || has_back_jump) {
                    code.jit_attempted = true;
                    code.jit_code = crate::jit::try_compile_tier_checked(
                        &code,
                        crate::jit::JitTier::Baseline,
                        &self.realm.atoms,
                    );
                } else if matches!(code.jit_code, Some(j) if j.tier == crate::jit::JitTier::Baseline)
                    && code.hot_count >= 64
                {
                    if let Some(opt_jit) = crate::jit::try_compile_tier_checked(
                        &code,
                        crate::jit::JitTier::Optimizing,
                        &self.realm.atoms,
                    ) {
                        code.jit_code = Some(opt_jit);
                    }
                }
                if let Some(jit) = code.jit_code {
                    match crate::jit::invoke_jit_i32_args(jit, &i32_args[..args.len()]) {
                        Ok(v) => return Ok(Value::from_i32(v)),
                        Err(crate::jit::JitBailout::StackOverflow) => {
                            return Err(self.make_range_error("Maximum call stack size exceeded"));
                        }
                        Err(crate::jit::JitBailout::Deopt) => {
                            // Fall back to bytecode interpreter on deopt (e.g. div-by-zero).
                        }
                    }
                }
            }
        }
        #[cfg(feature = "jit")]
        if self.jit_enabled
            && !is_ctor
            && !code.is_async
            && !code.is_generator
        {
            code.hot_count = code.hot_count.saturating_add(1);
            if !code.value_jit_attempted && code.value_jit_code.is_none() && code.hot_count >= 64 {
                code.value_jit_attempted = true;
                code.value_jit_code =
                    crate::jit::try_compile_value_tier(&code, crate::jit::JitTier::Baseline);
            }
            if let Some(vjit) = code.value_jit_code {
                if self.jit_depth >= 128
                    || self.frames.len() + self.jit_depth >= self.limits.max_frames
                {
                    return Err(self.make_range_error("Maximum call stack size exceeded"));
                }
                let needed = (code.max_regs as usize).max(args.len() + 2);
                let base = self.reg_top;
                if self.regs.len() < base + needed {
                    self.regs.resize(base + needed, Value::UNDEFINED);
                }
                for slot in &mut self.regs[base..base + needed] {
                    *slot = Value::UNDEFINED;
                }
                self.regs[base] = self.coerce_this_sloppy(this_arg, code.is_strict);
                for (i, &a) in args.iter().enumerate() {
                    if i + 1 < needed {
                        self.regs[base + 1 + i] = a;
                    }
                }
                return crate::jit::value_jit::invoke_value_jit_safe(
                    self,
                    vjit,
                    code,
                    Some(closure),
                    base,
                    needed,
                    0,
                );
            }
        }
        let is_async = code.is_async;
        if code.is_generator && !is_ctor {
            let needed = (code.max_regs as usize).max(args.len() + 2);
            let mut gen_regs = vec![Value::UNDEFINED; needed];
            gen_regs[0] = this_arg;
            for (i, &a) in args.iter().enumerate() {
                if i + 1 < needed {
                    gen_regs[1 + i] = a;
                }
            }
            let gid = self.realm.generators.len() as u32;
            self.realm.generators.push(crate::realm::GeneratorState {
                closure,
                regs: gen_regs,
                pc: 0,
                resume_dst: None,
                upvalues: Vec::new(),
                done: false,
            });
            let gen_obj = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.generator_proto),
                    ObjectKind::Generator(gid),
                ),
            );
            // Synchronously evaluate parameter destructuring/defaults before returning generator
            let _ = self.resume_generator(gid, Value::UNDEFINED)?;
            return Ok(gen_obj.as_value());
        }
        let entry_depth = self.frames.len();
        self.push_frame(closure, None, this_arg, args, 0, is_ctor)?;
        if is_async && !is_ctor {
            let (pid, p_val) = self.create_promise();
            // The result-promise object lives only in this Rust local while the async
            // body runs; a GC inside the body would free it (returning a recycled slot to
            // the caller). Keep it rooted until we hand it back.
            self.push_gc_root(p_val);
            self.awaited = None;
            let res = self.run_until_depth(entry_depth);
            if let Some((awaited_val, resume_dst)) = self.awaited.take() {
                let aid = self.suspend_async_frame(None, pid, resume_dst);
                self.schedule_async_resume(aid, awaited_val);
                self.pop_gc_root();
                return Ok(p_val);
            }
            match res {
                Ok(v) => {
                    self.push_gc_root(v);
                    self.settle_promise(pid, true, v);
                    self.pop_gc_root();
                }
                Err(e) => {
                    self.push_gc_root(e);
                    self.settle_promise(pid, false, e);
                    self.pop_gc_root();
                }
            }
            self.pop_gc_root();
            return Ok(p_val);
        }
        self.run_until_depth(entry_depth)
    }

    fn coerce_this_sloppy(&mut self, this_arg: Value, is_strict_or_ctor: bool) -> Value {
        if is_strict_or_ctor || this_arg.is_object() {
            return this_arg;
        }
        if this_arg.is_nullish() {
            return self.realm.global.as_value();
        }
        let proto = if this_arg.as_bool().is_some() {
            self.realm.boolean_proto
        } else if this_arg.is_number() {
            self.realm.number_proto
        } else if this_arg.as_string().is_some() {
            self.realm.string_proto
        } else if this_arg.is_symbol() {
            self.realm.symbol_proto
        } else if this_arg.as_bigint().is_some() {
            self.realm.bigint_proto
        } else {
            self.realm.object_proto
        };
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(self.realm.shapes.root(), Some(proto), ObjectKind::Ordinary),
        );
        self.realm.set_prop_on(obj, "__prim__", this_arg);
        obj.as_value()
    }

    fn push_frame(
        &mut self,
        closure: GcPtr<Closure>,
        callee_obj: Option<GcPtr<JsObject>>,
        this_arg: Value,
        args: &[Value],
        ret_dst: u16,
        is_ctor: bool,
    ) -> Result<(), Value> {
        if self.frames.len() >= self.limits.max_frames {
            #[cfg(feature = "std")]
            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                let top: Vec<String> = self.frames.iter().rev().take(10).map(|f| {
                    let pc = f.pc.saturating_sub(1);
                    let ln = f.closure.code.line_table.get(pc).copied().unwrap_or(0);
                    let sn: String = f.closure.code.source.as_deref().unwrap_or("").chars().take(60).collect();
                    format!("{}:{}:{}({sn:?})", f.closure.code.name, ln, pc)
                }).collect();
                std::eprintln!("[STACK_ERR_490] top10={top:?}");
            }
            return Err(self.make_range_error("Maximum call stack size exceeded"));
        }
        if closure.code.lazy {
            self.materialize_lazy_code(closure.code)?;
        }
        let code = closure.code;
        let base = self.reg_top;
        let needed = (code.max_regs as usize).max(args.len() + 2);
        if base + needed > self.limits.max_regs {
            return Err(self.make_range_error("Maximum register stack size exceeded"));
        }
        if base + needed > self.regs.len() {
            self.regs.resize((base + needed).max(self.regs.len() * 2), Value::UNDEFINED);
        }
        self.reg_top = base + needed;
        let copy_n = args.len().min(needed.saturating_sub(1));
        if 1 + copy_n < needed {
            self.regs[base + 1 + copy_n..base + needed].fill(Value::UNDEFINED);
        }

        let mut actual_this = self.coerce_this_sloppy(this_arg, code.is_strict || is_ctor);
        let mut ctor_obj = None;
        if is_ctor {
            let proto = this_arg.as_object().or(Some(self.realm.object_proto));
            let new_obj = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    proto,
                    ObjectKind::Ordinary,
                ),
            );
            actual_this = new_obj.as_value();
            ctor_obj = Some(new_obj);
        }

        // Reg 0 = this, Regs 1..=argc = args
        self.regs[base] = actual_this;
        for (i, &a) in args.iter().enumerate() {
            if i + 1 < needed {
                self.regs[base + 1 + i] = a;
            }
        }

        let frame_idx = self.frames.len();
        self.frames.push(CallFrame {
            closure,
            callee_obj,
            code,
            pc: 0,
            base,
            ret_dst,
            is_ctor,
            ctor_obj,
            argc: args.len() as u16,
        });
        self.args_spill.push((frame_idx, args.to_vec()));
        Ok(())
    }

    fn run_until_depth(&mut self, target_depth: usize) -> Result<Value, Value> {
        if self.reentry_depth >= 128 {
            #[cfg(feature = "std")]
            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                let top: Vec<String> = self.frames.iter().rev().take(12).map(|f| {
                    let fpc = f.pc.saturating_sub(1);
                    let ln = f.closure.code.line_table.get(fpc).copied().unwrap_or(0);
                    let sn: String = f.closure.code.source.as_deref().unwrap_or("").chars().take(50).collect();
                    format!("{}:{}:{}({sn:?})", f.closure.code.name, ln, fpc)
                }).collect();
                std::eprintln!("[STACK_ERR_REENTRY] depth={} frames={} top12={top:?}", self.reentry_depth, self.frames.len());
            }
            return Err(self.make_range_error("Maximum call stack size exceeded"));
        }
        self.reentry_depth += 1;
        let res = self.run_until_depth_inner(target_depth);
        self.reentry_depth -= 1;
        res
    }

    fn run_until_depth_inner(&mut self, target_depth: usize) -> Result<Value, Value> {
        let mut frame_idx = self.frames.len() - 1;
        let mut pc = self.frames[frame_idx].pc;
        let mut code = self.frames[frame_idx].code;
        let mut base = self.frames[frame_idx].base;

        macro_rules! reload_frame {
            () => {{
                frame_idx = self.frames.len() - 1;
                let f = self.frames[frame_idx];
                pc = f.pc;
                code = f.code;
                base = f.base;
            }};
        }

        macro_rules! check_steps {
            () => {{
                self.steps = self.steps.wrapping_add(1);
                if (self.limits.max_steps > 0 && self.steps >= self.limits.max_steps)
                    || (self.steps & 0x3FFF) == 0
                {
                    if let Err(err) = self.check_limits_and_gc() {
                        self.frames[frame_idx].pc = pc;
                        return Err(err);
                    }
                }
            }};
        }

        loop {
            if pc >= code.ops.len() {
                let ret_val = Value::UNDEFINED;
                if let Some(done) = self.pop_frame(ret_val, target_depth) {
                    return Ok(done);
                }
                reload_frame!();
                continue;
            }

            let op = code.ops[pc];
            pc += 1;
            #[cfg(feature = "std")]
            if self.prof_enabled {
                self.total_ops = self.total_ops.wrapping_add(1);
            }

            macro_rules! try_op {
                ($e:expr) => {{
                    self.frames[frame_idx].pc = pc;
                    match $e {
                        Ok(v) => v,
                        Err(e) => {
                            if !self.unwind_exception(e, target_depth) {
                                return Err(e);
                            }
                            reload_frame!();
                            continue;
                        }
                    }
                }};
            }

            let step_res: Result<(), Value> = match op {
                Op::LoadK { dst, k } => {
                    self.regs[base + dst as usize] = code.consts[k as usize];
                    continue;
                }
                Op::LoadUndef { dst } => {
                    self.regs[base + dst as usize] = Value::UNDEFINED;
                    continue;
                }
                Op::LoadNull { dst } => {
                    self.regs[base + dst as usize] = Value::NULL;
                    continue;
                }
                Op::LoadBool { dst, val } => {
                    self.regs[base + dst as usize] = Value::from_bool(val);
                    continue;
                }
                Op::LoadI32 { dst, val } => {
                    self.regs[base + dst as usize] = Value::from_i32(val);
                    continue;
                }
                Op::Move { dst, src } => {
                    self.regs[base + dst as usize] = self.regs[base + src as usize];
                    continue;
                }
                Op::GetGlobal { dst, name, ic } => {
                    if self.with_stack.is_empty() && self.realm.global.accessors.is_empty() {
                        let g = self.realm.global;
                        let ic_idx = ic as usize;
                        if ic_idx < code.feedback.len()
                            && let FeedbackSlot::Monomorphic { shape, slot } = code.feedback[ic_idx]
                            && g.shape == shape
                        {
                            let val = *g.slots.get(slot as usize).unwrap_or(&Value::UNDEFINED);
                            if !val.is_tdz() {
                                self.regs[base + dst as usize] = val;
                                continue;
                            }
                        }
                    }
                    let val = try_op!(self.op_get_global_slow(frame_idx, code, name, ic));
                    self.regs[base + dst as usize] = val;
                    continue;
                }
                Op::TypeOfGlobal { dst, name } => {
                    let g = self.realm.global;
                    let s = if let Some((getter, _setter)) = g.accessors.get(&name).copied() {
                        let val = if !getter.is_undefined() {
                            try_op!(self.call_value(getter, g.as_value(), &[]))
                        } else {
                            Value::UNDEFINED
                        };
                        self.typeof_str(val)
                    } else {
                        match self.realm.get_prop_on(g, name) {
                            None => "undefined",
                            Some(val) => {
                                if val.is_tdz() {
                                    let err = self.make_reference_error("Cannot access variable before initialization");
                                    self.frames[frame_idx].pc = pc;
                                    if !self.unwind_exception(err, target_depth) {
                                        return Err(err);
                                    }
                                    reload_frame!();
                                    continue;
                                }
                                self.typeof_str(val)
                            }
                        }
                    };
                    let js_s = JsString::from_str_alloc(&mut self.heap, s).as_value();
                    self.regs[base + dst as usize] = js_s;
                    Ok(())
                }
                Op::SetGlobal { src, name, ic } => {
                    let v = self.regs[base + src as usize];
                    let mut with_target = None;
                    for i in (0..self.with_stack.len()).rev() {
                        if self.with_stack[i].0 != frame_idx {
                            continue;
                        }
                        let wobj = self.with_stack[i].1;
                        let ks = self.realm.atoms.get(name).to_string();
                        let kv = JsString::from_str_alloc(&mut self.heap, &ks).as_value();
                        if try_op!(self.has_prop_val(wobj, kv)) {
                            with_target = Some(wobj);
                            break;
                        }
                    }
                    if let Some(wobj) = with_target {
                        try_op!(self.set_prop_by_atom(wobj, name, v, None, None));
                        continue;
                    }
                    let g = self.realm.global;
                    if ic == u16::MAX
                        && self.frames[frame_idx].closure.code.is_strict
                        && self.realm.shapes.lookup(g.shape, name).is_none()
                        && !g.accessors.contains_key(&name)
                    {
                        let vname = self.realm.atoms.get(name).to_string();
                        let fn_name = &self.frames[frame_idx].closure.code.name;
                        return Err(self.make_reference_error(&format!(
                            "Assignment to undeclared variable '{vname}' in strict mode in '{fn_name}'"
                        )));
                    }
                    try_op!(self.set_prop_by_atom(g, name, v, None, None));
                    Ok(())
                }
                Op::GetUpval { dst, uv } => {
                    let uv_ptr = self.frames[frame_idx].closure.upvalues[uv as usize];
                    let val = match uv_ptr.location {
                        Some(slot) => self.regs[slot],
                        None => uv_ptr.closed,
                    };
                    if val.is_tdz() {
                        return Err(self.make_reference_error("Cannot access variable before initialization"));
                    }
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetUpval { src, uv } => {
                    let val = self.regs[base + src as usize];
                    let mut uv_ptr = self.frames[frame_idx].closure.upvalues[uv as usize];
                    match uv_ptr.location {
                        Some(slot) => self.regs[slot] = val,
                        None => uv_ptr.closed = val,
                    }
                    Ok(())
                }
                Op::UpdateLocal { dst, reg, delta, is_prefix } => {
                    let v = self.regs[base + reg as usize];
                    if let Some(i) = v.as_i32()
                        && let Some(next) = i.checked_add(delta as i32)
                    {
                        let nv = Value::from_i32(next);
                        self.regs[base + reg as usize] = nv;
                        self.regs[base + dst as usize] = if is_prefix { nv } else { v };
                        continue;
                    }
                    let val = try_op!(self.op_update_local_slow(base, reg, delta, is_prefix));
                    self.regs[base + dst as usize] = val;
                    continue;
                }
                Op::Add { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        let val = match ia.checked_add(ib) {
                            Some(sum) => Value::from_i32(sum),
                            None => Value::from_f64(ia as f64 + ib as f64),
                        };
                        self.regs[base + dst as usize] = val;
                        continue;
                    }
                    let val = try_op!(self.op_add_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    continue;
                }
                Op::AddImm { dst, a, imm } => {
                    let mut va = self.regs[base + a as usize];
                    if let Some(ia) = va.as_i32()
                        && let Some(sum) = ia.checked_add(imm)
                    {
                        self.regs[base + dst as usize] = Value::from_i32(sum);
                        continue;
                    }
                    if va.is_object() {
                        let pref_str = va.as_object().is_some_and(|o| matches!(o.kind, ObjectKind::Date(_)));
                        va = try_op!(self.to_primitive(va, pref_str));
                    }
                    if va.is_string() {
                        let sa = self.to_js_string(va);
                        let sb = JsString::from_str_alloc(&mut self.heap, &format!("{imm}"));
                        self.regs[base + dst as usize] = JsString::concat_rope(&mut self.heap, sa, sb).as_value();
                    } else if va.is_symbol() {
                        return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
                    } else {
                        let fa = self.to_number(va);
                        self.regs[base + dst as usize] = Value::from_f64(fa + imm as f64);
                    }
                    Ok(())
                }
                Op::SubImm { dst, a, imm } => {
                    let mut va = self.regs[base + a as usize];
                    if let Some(ia) = va.as_i32()
                        && let Some(d) = ia.checked_sub(imm)
                    {
                        self.regs[base + dst as usize] = Value::from_i32(d);
                        continue;
                    }
                    if va.is_object() {
                        va = try_op!(self.to_primitive(va, false));
                    }
                    let fa = self.to_number(va);
                    self.regs[base + dst as usize] = Value::from_f64(fa - imm as f64);
                    Ok(())
                }
                Op::LtImm { dst, a, imm } => {
                    let mut va = self.regs[base + a as usize];
                    if let Some(ia) = va.as_i32() {
                        self.regs[base + dst as usize] = Value::from_bool(ia < imm);
                        continue;
                    }
                    if va.is_object() {
                        va = try_op!(self.to_primitive(va, false));
                    }
                    let res = if let Some(ba) = va.as_bigint() {
                        ba.0.cmp_f64(imm as f64) == Some(core::cmp::Ordering::Less)
                    } else {
                        self.to_number(va) < imm as f64
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Sub { dst, a, b } => {
                    let mut va = self.regs[base + a as usize];
                    let mut vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && let Some(d) = ia.checked_sub(ib) {
                            self.regs[base + dst as usize] = Value::from_i32(d);
                            continue;
                        }
                    if va.is_object() { va = try_op!(self.to_primitive(va, false)); }
                    if va.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if vb.is_object() { vb = try_op!(self.to_primitive(vb, false)); }
                    if vb.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
                        let out = ba.0.sub(&bb.0);
                        let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(out));
                        self.regs[base + dst as usize] = bi.as_value();
                    } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
                        try_op!(Err(self.make_type_error("Cannot mix BigInt and other types")));
                    } else {
                        let res = self.to_number(va) - self.to_number(vb);
                        self.regs[base + dst as usize] = Value::from_f64(res);
                    }
                    Ok(())
                }
                Op::Mul { dst, a, b } => {
                    let mut va = self.regs[base + a as usize];
                    let mut vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && let Some(p) = ia.checked_mul(ib) {
                            self.regs[base + dst as usize] = Value::from_i32(p);
                            continue;
                        }
                    if va.is_object() { va = try_op!(self.to_primitive(va, false)); }
                    if va.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if vb.is_object() { vb = try_op!(self.to_primitive(vb, false)); }
                    if vb.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
                        let out = ba.0.mul(&bb.0);
                        let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(out));
                        self.regs[base + dst as usize] = bi.as_value();
                    } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
                        try_op!(Err(self.make_type_error("Cannot mix BigInt and other types")));
                    } else {
                        let res = self.to_number(va) * self.to_number(vb);
                        self.regs[base + dst as usize] = Value::from_f64(res);
                    }
                    Ok(())
                }
                Op::Div { dst, a, b } => {
                    let mut va = self.regs[base + a as usize];
                    let mut vb = self.regs[base + b as usize];
                    if va.is_object() { va = try_op!(self.to_primitive(va, false)); }
                    if va.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if vb.is_object() { vb = try_op!(self.to_primitive(vb, false)); }
                    if vb.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
                        let Some((q, _)) = ba.0.div_rem(&bb.0) else {
                            let err = self.make_range_error("Division by zero");
                            if !self.unwind_exception(err, target_depth) {
                                return Err(err);
                            }
                            continue;
                        };
                        let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(q));
                        self.regs[base + dst as usize] = bi.as_value();
                    } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
                        try_op!(Err(self.make_type_error("Cannot mix BigInt and other types")));
                    } else {
                        let res = self.to_number(va) / self.to_number(vb);
                        self.regs[base + dst as usize] = Value::from_f64(res);
                    }
                    Ok(())
                }
                Op::Mod { dst, a, b } => {
                    let mut va = self.regs[base + a as usize];
                    let mut vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && ib != 0
                            && let Some(r) = ia.checked_rem(ib) {
                                self.regs[base + dst as usize] = Value::from_i32(r);
                                continue;
                            }
                    if va.is_object() { va = try_op!(self.to_primitive(va, false)); }
                    if va.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if vb.is_object() { vb = try_op!(self.to_primitive(vb, false)); }
                    if vb.is_symbol() {
                        try_op!(Err(self.make_type_error("Cannot convert a Symbol value to a number")));
                    }
                    if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
                        let Some((_, r)) = ba.0.div_rem(&bb.0) else {
                            let err = self.make_range_error("Division by zero");
                            if !self.unwind_exception(err, target_depth) {
                                return Err(err);
                            }
                            continue;
                        };
                        let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(r));
                        self.regs[base + dst as usize] = bi.as_value();
                    } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
                        try_op!(Err(self.make_type_error("Cannot mix BigInt and other types")));
                    } else {
                        let res = self.to_number(va) % self.to_number(vb);
                        self.regs[base + dst as usize] = Value::from_f64(res);
                    }
                    Ok(())
                }
                Op::Pow { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
                        match ba.0.pow(&bb.0) {
                            Ok(out) => {
                                let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(out));
                                self.regs[base + dst as usize] = bi.as_value();
                            }
                            Err(msg) => {
                                let err = self.make_range_error(msg);
                                if !self.unwind_exception(err, target_depth) {
                                    return Err(err);
                                }
                            }
                        }
                        continue;
                    } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
                        try_op!(Err(self.make_type_error("Cannot mix BigInt and other types")));
                    }
                    let fa = self.to_number(va);
                    let fb = self.to_number(vb);
                    self.regs[base + dst as usize] = Value::from_f64(libm::pow(fa, fb));
                    Ok(())
                }
                Op::Neg { dst, src } => {
                    let mut v = self.regs[base + src as usize];
                    if v.is_object() {
                        v = try_op!(self.to_primitive(v, false));
                    }
                    if let Some(i) = v.as_i32()
                        && i != i32::MIN
                    {
                        if i == 0 {
                            self.regs[base + dst as usize] = Value::from_f64(-0.0);
                        } else {
                            self.regs[base + dst as usize] = Value::from_i32(-i);
                        }
                        continue;
                    }
                    if let Some(bi) = v.as_bigint() {
                        let nb = self.heap.alloc(GcKind::BigInt, JsBigInt(bi.0.negate()));
                        self.regs[base + dst as usize] = nb.as_value();
                        continue;
                    }
                    self.regs[base + dst as usize] = Value::from_f64(-self.to_number(v));
                    Ok(())
                }
                Op::Not { dst, src } => {
                    let b = self.regs[base + src as usize].to_boolean();
                    self.regs[base + dst as usize] = Value::from_bool(!b);
                    Ok(())
                }
                Op::BitNot { dst, src } => {
                    let v = self.regs[base + src as usize];
                    let val = try_op!(self.op_bitnot_slow(v));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::TypeOf { dst, src } => {
                    let s = self.typeof_str(self.regs[base + src as usize]);
                    let js = JsString::from_str_alloc(&mut self.heap, s);
                    self.regs[base + dst as usize] = js.as_value();
                    Ok(())
                }
                Op::Shl { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let val = try_op!(self.op_shl_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::Shr { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let val = try_op!(self.op_shr_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::UShr { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let val = try_op!(self.op_ushr_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::BitAnd { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        self.regs[base + dst as usize] = Value::from_i32(ia & ib);
                        continue;
                    }
                    let val = try_op!(self.op_bitand_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::BitOr { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        self.regs[base + dst as usize] = Value::from_i32(ia | ib);
                        continue;
                    }
                    let val = try_op!(self.op_bitor_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    continue;
                }
                Op::BitXor { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        self.regs[base + dst as usize] = Value::from_i32(ia ^ ib);
                        continue;
                    }
                    let val = try_op!(self.op_bitxor_slow(va, vb));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::Lt { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        self.regs[base + dst as usize] = Value::from_bool(ia < ib);
                        continue;
                    }
                    let res = try_op!(self.rel_cmp(va, vb)) == Some(core::cmp::Ordering::Less);
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Le { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        self.regs[base + dst as usize] = Value::from_bool(ia <= ib);
                        continue;
                    }
                    let res = matches!(try_op!(self.rel_cmp(va, vb)), Some(core::cmp::Ordering::Less | core::cmp::Ordering::Equal));
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Gt { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        ia > ib
                    } else {
                        try_op!(self.rel_cmp(va, vb)) == Some(core::cmp::Ordering::Greater)
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Ge { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        ia >= ib
                    } else {
                        matches!(try_op!(self.rel_cmp(va, vb)), Some(core::cmp::Ordering::Greater | core::cmp::Ordering::Equal))
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Eq { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.abstract_eq(va, vb)?;
                    self.regs[base + dst as usize] = Value::from_bool(eq);
                    Ok(())
                }
                Op::Ne { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.abstract_eq(va, vb)?;
                    self.regs[base + dst as usize] = Value::from_bool(!eq);
                    Ok(())
                }
                Op::StrictEq { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.strict_eq(va, vb);
                    self.regs[base + dst as usize] = Value::from_bool(eq);
                    Ok(())
                }
                Op::StrictNe { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.strict_eq(va, vb);
                    self.regs[base + dst as usize] = Value::from_bool(!eq);
                    Ok(())
                }
                Op::Jump { target } => {
                    check_steps!();
                    #[cfg(feature = "jit")]
                    if (target as usize) < pc
                        && self.jit_enabled
                        && self.try_handlers.is_empty()
                        && self.open_upvalues.is_empty()
                        && self.with_stack.is_empty()
                        && !self.frames[frame_idx].is_ctor
                    {
                        code.hot_count = code.hot_count.saturating_add(1);
                        if !code.value_jit_attempted && code.value_jit_code.is_none() && code.hot_count >= 64 {
                            code.value_jit_attempted = true;
                            code.value_jit_code = crate::jit::try_compile_value_tier(
                                &code,
                                crate::jit::JitTier::Baseline,
                            );
                        }
                        if let Some(vjit) = code.value_jit_code {
                            let needed = (code.max_regs as usize).max(2);
                            let jit_cl = self.frames[frame_idx].closure;
                            match crate::jit::value_jit::invoke_value_jit_safe(
                                self,
                                vjit,
                                code,
                                Some(jit_cl),
                                base,
                                needed,
                                target,
                            ) {
                                Ok(ret_val) => {
                                    if let Some(done) = self.pop_frame(ret_val, target_depth) {
                                        return Ok(done);
                                    }
                                    reload_frame!();
                                    continue;
                                }
                                Err(err) => {
                                    if !self.unwind_exception(err, target_depth) {
                                        return Err(err);
                                    }
                                    reload_frame!();
                                    continue;
                                }
                            }
                        }
                    }
                    pc = target as usize;
                    continue;
                }
                Op::JumpIfFalse { cond, target } => {
                    check_steps!();
                    if !self.regs[base + cond as usize].to_boolean() {
                        pc = target as usize;
                    }
                    continue;
                }
                Op::JumpIfTrue { cond, target } => {
                    check_steps!();
                    if self.regs[base + cond as usize].to_boolean() {
                        pc = target as usize;
                    }
                    continue;
                }
                Op::JumpIfNullish { cond, target } => {
                    if self.regs[base + cond as usize].is_nullish() {
                        pc = target as usize;
                    }
                    continue;
                }
                Op::LtImmJumpFalse { a, imm, target } => {
                    check_steps!();
                    let va = self.regs[base + a as usize];
                    let cond = if let Some(ia) = va.as_i32() {
                        ia < imm
                    } else {
                        let p = if va.is_object() {
                            try_op!(self.to_primitive(va, false))
                        } else {
                            va
                        };
                        if let Some(ba) = p.as_bigint() {
                            ba.0.cmp_f64(imm as f64) == Some(core::cmp::Ordering::Less)
                        } else {
                            self.to_number(p) < imm as f64
                        }
                    };
                    if !cond {
                        pc = target as usize;
                    }
                    continue;
                }
                Op::NewObj { dst } => {
                    let obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.object_proto),
                            ObjectKind::Ordinary,
                        ),
                    );
                    self.regs[base + dst as usize] = obj.as_value();
                    Ok(())
                }
                Op::NewArr { dst, start, count } => {
                    let mut obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.array_proto),
                            ObjectKind::Array,
                        ),
                    );
                    obj.elements.reserve(count as usize);
                    for i in 0..count as usize {
                        obj.elements.push(self.regs[base + start as usize + i]);
                    }
                    self.regs[base + dst as usize] = obj.as_value();
                    Ok(())
                }
                Op::GetById { dst, obj, name, ic } => {
                    let recv = self.regs[base + obj as usize];
                    if let Some(o) = recv.as_object()
                        && matches!(o.kind, ObjectKind::Ordinary | ObjectKind::Function(_))
                        && o.accessors.is_empty()
                        && (ic as usize) < code.feedback.len()
                        && let FeedbackSlot::Monomorphic { shape, slot } = code.feedback[ic as usize]
                        && o.shape == shape
                    {
                        let val = o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
                        if !val.is_tdz() {
                            self.regs[base + dst as usize] = val;
                            continue;
                        }
                    }
                    let val = try_op!(self.get_prop_with_ic(recv, name, Some(code), ic));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetById { obj, name, val, ic } => {
                    let recv = self.regs[base + obj as usize];
                    let v = self.regs[base + val as usize];
                    if let Some(mut o) = recv.as_object() {
                        try_op!(self.set_prop_by_atom(o, name, v, Some(code), Some(ic)));
                        let _ = &mut o;
                    } else if recv.is_nullish() {
                        let err = self.make_type_error("Cannot set properties of null or undefined");
                        if !self.unwind_exception(err, target_depth) {
                            return Err(err);
                        }
                        reload_frame!();
                        continue;
                    } else if code.is_strict {
                        let err = self.make_type_error("Cannot create property on primitive");
                        if !self.unwind_exception(err, target_depth) {
                            return Err(err);
                        }
                        reload_frame!();
                        continue;
                    }
                    Ok(())
                }
                Op::GetByVal { dst, obj, key } => {
                    let recv = self.regs[base + obj as usize];
                    let kv = self.regs[base + key as usize];
                    let val = try_op!(self.get_by_val(recv, kv));
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetByVal { obj, key, val } => {
                    let recv = self.regs[base + obj as usize];
                    let kv = self.regs[base + key as usize];
                    let v = self.regs[base + val as usize];
                    try_op!(self.set_by_val(recv, kv, v));
                    Ok(())
                }
                Op::DeleteById { dst, obj, name } => {
                    let recv = self.regs[base + obj as usize];
                    let is_strict = self.frames[frame_idx].closure.code.is_strict;
                    let ok = try_op!(self.delete_by_id(recv, name, is_strict));
                    self.regs[base + dst as usize] = Value::from_bool(ok);
                    Ok(())
                }
                Op::DeleteGlobal { dst, name } => {
                    let is_strict = self.frames[frame_idx].closure.code.is_strict;
                    let mut target_obj = self.realm.global.as_value();
                    if !self.with_stack.is_empty() {
                        let ks = self.realm.atoms.get(name).to_string();
                        let kv = JsString::from_str_alloc(&mut self.heap, &ks).as_value();
                        for i in (0..self.with_stack.len()).rev() {
                            if self.with_stack[i].0 != frame_idx {
                                continue;
                            }
                            let wobj = self.with_stack[i].1;
                            if try_op!(self.has_prop_val(wobj, kv)) {
                                target_obj = wobj.as_value();
                                break;
                            }
                        }
                    }
                    let ok = try_op!(self.delete_by_id(target_obj, name, is_strict));
                    self.regs[base + dst as usize] = Value::from_bool(ok);
                    Ok(())
                }
                Op::DeleteByVal { dst, obj, key } => {
                    let recv = self.regs[base + obj as usize];
                    let kv = self.regs[base + key as usize];
                    let is_strict = self.frames[frame_idx].closure.code.is_strict;
                    let ok = try_op!(self.delete_by_val(recv, kv, is_strict));
                    self.regs[base + dst as usize] = Value::from_bool(ok);
                    Ok(())
                }
                Op::Closure { dst, fn_idx } => {
                    let tmpl = &code.nested_fns[fn_idx as usize];
                    let fn_code = self.heap.alloc(
                        GcKind::CodeBlock,
                        CodeBlock {
                            name: tmpl.name.clone(),
                            arity: tmpl.arity,
                            fn_length: tmpl.fn_length,
                            max_regs: tmpl.max_regs,
                            is_async: tmpl.is_async,
                            is_generator: tmpl.is_generator,
                            is_strict: tmpl.is_strict,
                            is_class_ctor: tmpl.is_class_ctor,
                            lazy: tmpl.lazy,
                            ops: tmpl.ops.clone(),
                            consts: tmpl.consts.clone(),
                            upvalues: tmpl.upvalues.clone(),
                            nested_fns: tmpl.nested_fns.clone(),
                            feedback: vec![FeedbackSlot::Uninitialized; tmpl.ic_count as usize],
                            line_table: tmpl.line_table.clone(),
                            col_table: tmpl.col_table.clone(),
                            hot_count: 0,
                            jit_attempted: false,
                            value_jit_attempted: false,
                            jit_code: None,
                            value_jit_code: None,
                            source: tmpl.source.clone(),
                            module_url: tmpl.module_url.clone(),
                        },
                    );
                    let mut uvs = Vec::with_capacity(tmpl.upvalues.len());
                    for desc in &tmpl.upvalues {
                        if desc.is_local {
                            uvs.push(self.capture_upvalue(base + desc.index as usize));
                        } else {
                            uvs.push(self.frames[frame_idx].closure.upvalues[desc.index as usize]);
                        }
                    }
                    let cl = self.heap.alloc(
                        GcKind::Closure,
                        Closure {
                            code: fn_code,
                            upvalues: uvs,
                        },
                    );
                    let fn_proto = if cl.code.is_async && !cl.code.is_generator {
                        self.realm.async_fn_proto
                    } else {
                        self.realm.function_proto
                    };
                    let fn_obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(fn_proto),
                            ObjectKind::Function(cl),
                        ),
                    );
                    let proto_obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.object_proto),
                            ObjectKind::Ordinary,
                        ),
                    );
                    self.realm.define_prop_with_attrs(
                        fn_obj,
                        "prototype",
                        Some(proto_obj.as_value()),
                        PropAttrs::WRITABLE,
                    );
                    self.realm.define_prop_with_attrs(
                        proto_obj,
                        "constructor",
                        Some(fn_obj.as_value()),
                        PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE,
                    );
                    self.regs[base + dst as usize] = fn_obj.as_value();
                    Ok(())
                }
                Op::Call {
                    dst,
                    callee,
                    this_reg,
                    arg_start,
                    argc,
                } => {
                    let callee_val = self.regs[base + callee as usize];
                    let this_val = self.regs[base + this_reg as usize];
                    let src_start = base + arg_start as usize;
                    let argc_usize = argc as usize;
                    match callee_val.as_object() {
                        Some(obj) => match obj.kind {
                            ObjectKind::Function(cl)
                                if !cl.code.is_async
                                    && !cl.code.is_generator
                                    && !cl.code.is_class_ctor =>
                            {
                                if cl.code.lazy {
                                    if let Err(err) = self.materialize_lazy_code(cl.code) {
                                        self.frames[frame_idx].pc = pc;
                                        if !self.unwind_exception(err, target_depth) {
                                            return Err(err);
                                        }
                                        reload_frame!();
                                        continue;
                                    }
                                }
                                #[cfg(feature = "jit")]
                                if self.jit_enabled {
                                    let mut cl_code = cl.code;
                                    if argc_usize <= 4 && argc_usize >= cl_code.arity as usize {
                                        let mut i32_args = [0i32; 4];
                                        let mut all_i32 = true;
                                        for (i, slot) in i32_args.iter_mut().enumerate().take(argc_usize) {
                                            if let Some(iv) = self.regs[src_start + i].as_i32() {
                                                *slot = iv;
                                            } else {
                                                all_i32 = false;
                                                break;
                                            }
                                        }
                                        if all_i32 {
                                            cl_code.hot_count = cl_code.hot_count.saturating_add(1);
                                            let has_back_jump = cl_code.ops.iter().enumerate().any(|(pc, op)| {
                                                matches!(*op, Op::Jump { target } if (target as usize) <= pc)
                                            });
                                            if !cl_code.jit_attempted && cl_code.jit_code.is_none() && (cl_code.hot_count >= 8 || has_back_jump) {
                                                cl_code.jit_attempted = true;
                                                cl_code.jit_code = crate::jit::try_compile_tier_checked(
                                                    &cl_code,
                                                    crate::jit::JitTier::Baseline,
                                                    &self.realm.atoms,
                                                );
                                            } else if matches!(
                                                cl_code.jit_code,
                                                Some(j) if j.tier == crate::jit::JitTier::Baseline
                                            ) && cl_code.hot_count >= 64
                                            {
                                                if let Some(opt_jit) = crate::jit::try_compile_tier_checked(
                                                    &cl_code,
                                                    crate::jit::JitTier::Optimizing,
                                                    &self.realm.atoms,
                                                ) {
                                                    cl_code.jit_code = Some(opt_jit);
                                                }
                                            }
                                            if let Some(jit) = cl_code.jit_code {
                                                match crate::jit::invoke_jit_i32_args(
                                                    jit,
                                                    &i32_args[..argc_usize],
                                                ) {
                                                    Ok(v) => {
                                                        self.regs[base + dst as usize] =
                                                            Value::from_i32(v);
                                                        continue;
                                                    }
                                                    Err(crate::jit::JitBailout::StackOverflow) => {
                                                        return Err(self.make_range_error(
                                                            "Maximum call stack size exceeded",
                                                        ));
                                                    }
                                                    Err(crate::jit::JitBailout::Deopt) => {
                                                        // Fall back to bytecode interpreter.
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                check_steps!();
                                self.frames[frame_idx].pc = pc;
                                if self.frames.len() >= self.limits.max_frames {
                                    #[cfg(feature = "std")]
                                    if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                                        let top: Vec<String> = self.frames.iter().rev().take(10).map(|f| {
                                            let fpc = f.pc.saturating_sub(1);
                                            let ln = f.closure.code.line_table.get(fpc).copied().unwrap_or(0);
                                            let sn: String = f.closure.code.source.as_deref().unwrap_or("").chars().take(60).collect();
                                            format!("{}:{}:{}({sn:?})", f.closure.code.name, ln, fpc)
                                        }).collect();
                                        std::eprintln!("[STACK_ERR_1567] top10={top:?}");
                                    }
                                    let err = self.make_range_error("Maximum call stack size exceeded");
                                    if !self.unwind_exception(err, target_depth) {
                                        return Err(err);
                                    }
                                    reload_frame!();
                                    continue;
                                }
                                let new_code = cl.code;
                                let new_base = self.reg_top;
                                let needed = (new_code.max_regs as usize).max(argc_usize + 2);
                                if new_base + needed > self.limits.max_regs {
                                    let err = self.make_range_error("Maximum register stack size exceeded");
                                    if !self.unwind_exception(err, target_depth) {
                                        return Err(err);
                                    }
                                    reload_frame!();
                                    continue;
                                }
                                if new_base + needed > self.regs.len() {
                                    self.regs.resize((new_base + needed).max(self.regs.len() * 2), Value::UNDEFINED);
                                }
                                self.reg_top = new_base + needed;
                                self.regs[new_base] = if new_code.is_strict || this_val.is_object() {
                                    this_val
                                } else if this_val.is_nullish() {
                                    self.realm.global.as_value()
                                } else {
                                    self.coerce_this_sloppy(this_val, false)
                                };
                                if argc_usize == 1 && needed > 1 {
                                    self.regs[new_base + 1] = self.regs[src_start];
                                    if 2 < needed {
                                        self.regs[new_base + 2..new_base + needed].fill(Value::UNDEFINED);
                                    }
                                } else {
                                    let copy_n = argc_usize.min(needed.saturating_sub(1));
                                    if copy_n > 0 {
                                        self.regs.copy_within(src_start..src_start + copy_n, new_base + 1);
                                    }
                                    if 1 + copy_n < needed {
                                        self.regs[new_base + 1 + copy_n..new_base + needed].fill(Value::UNDEFINED);
                                    }
                                }
                                self.frames.push(CallFrame {
                                    closure: cl,
                                    callee_obj: Some(obj),
                                    code: new_code,
                                    pc: 0,
                                    base: new_base,
                                    ret_dst: dst,
                                    is_ctor: false,
                                    ctor_obj: None,
                                    argc: argc,
                                });
                                frame_idx = self.frames.len() - 1;
                                pc = 0;
                                code = new_code;
                                base = new_base;
                                continue;
                            }
                            ObjectKind::Function(cl) => {
                                self.frames[frame_idx].pc = pc;
                                let mut stack_buf = [Value::UNDEFINED; 8];
                                let res = if argc_usize <= 8 {
                                    stack_buf[..argc_usize].copy_from_slice(&self.regs[src_start..src_start + argc_usize]);
                                    self.call_closure(cl, this_val, &stack_buf[..argc_usize], false)
                                } else {
                                    let args: Vec<Value> = (0..argc_usize).map(|i| self.regs[src_start + i]).collect();
                                    self.call_closure(cl, this_val, &args, false)
                                };
                                match res {
                                    Ok(v) => {
                                        self.regs[base + dst as usize] = v;
                                        Ok(())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            ObjectKind::Native(id) => {
                                self.frames[frame_idx].pc = pc;
                                let mut stack_buf = [Value::UNDEFINED; 8];
                                let res = if argc_usize <= 8 {
                                    stack_buf[..argc_usize].copy_from_slice(&self.regs[src_start..src_start + argc_usize]);
                                    self.call_native(id, this_val, &stack_buf[..argc_usize])
                                } else {
                                    let args: Vec<Value> = (0..argc_usize).map(|i| self.regs[src_start + i]).collect();
                                    self.call_native(id, this_val, &args)
                                };
                                match res {
                                    Ok(v) => {
                                        self.regs[base + dst as usize] = v;
                                        Ok(())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            ObjectKind::BoundFunction {
                                target,
                                this_arg: bound_this,
                            } => {
                                let mut combined = obj.elements.clone();
                                for i in 0..argc_usize {
                                    combined.push(self.regs[src_start + i]);
                                }
                                match self.call_value(target, bound_this, &combined) {
                                    Ok(v) => {
                                        self.regs[base + dst as usize] = v;
                                        Ok(())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            ObjectKind::Proxy { .. } => {
                                let args: Vec<Value> = (0..argc_usize).map(|i| self.regs[src_start + i]).collect();
                                match self.call_value(callee_val, this_val, &args) {
                                    Ok(v) => {
                                        self.regs[base + dst as usize] = v;
                                        Ok(())
                                    }
                                    Err(e) => Err(e),
                                }
                            }
                            _ => {
                                let hint = code.ops[..pc.saturating_sub(1)]
                                    .iter()
                                    .rev()
                                    .take(12)
                                    .find_map(|op| match op {
                                        Op::GetById { dst, name, .. } | Op::GetGlobal { dst, name, .. } if *dst == callee => {
                                            Some(self.realm.atoms.get(*name).to_string())
                                        }
                                        _ => None,
                                    });
                                let msg = match hint {
                                    Some(h) => format!("'{h}' is not a function in '{}'", code.name),
                                    None => format!("value is not a function in '{}' pc={}", code.name, pc),
                                };
                                Err(self.make_type_error(&msg))
                            }
                        },
                        None => {
                            let hint = code.ops[..pc.saturating_sub(1)]
                                .iter()
                                .rev()
                                .take(12)
                                .find_map(|op| match op {
                                    Op::GetById { dst, name, .. } | Op::GetGlobal { dst, name, .. } if *dst == callee => {
                                        Some(self.realm.atoms.get(*name).to_string())
                                    }
                                    Op::GetUpval { dst, uv } if *dst == callee => {
                                        Some(format!("upval[{uv}]"))
                                    }
                                    _ => None,
                                });
                            let msg = match hint {
                                Some(h) => format!("'{h}' is not a function in '{}' pc={} line={}", code.name, pc, code.line_table.get(pc.saturating_sub(1)).copied().unwrap_or(0)),
                                None => format!("value is not a function in '{}' pc={} line={}", code.name, pc, code.line_table.get(pc.saturating_sub(1)).copied().unwrap_or(0)),
                            };
                            #[cfg(feature = "std")]
                            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                                let stack: Vec<String> = self.frames.iter().map(|f| format!("{}:{}", f.closure.code.name, f.closure.code.line_table.get(f.pc.saturating_sub(1)).copied().unwrap_or(0))).collect();
                                let src_snip: String = code.source.as_deref().unwrap_or("").chars().take(160).collect();
                                let this_v = self.regs.get(base + this_reg as usize).copied().unwrap_or(Value::UNDEFINED);
                                let this_desc = if let Some(o) = this_v.as_object() {
                                    let tag_str = self.realm.atoms.intern("tagName");
                                    let keys: Vec<&str> = self.realm.shapes.get(o.shape).slot_order.iter().take(10).map(|&a| self.realm.atoms.get(a)).collect();
                                    let tag_dbg = self.realm.shapes.lookup(o.shape, tag_str)
                                        .and_then(|slot| o.slots.get(slot.0 as usize))
                                        .and_then(|v| v.as_string())
                                        .map(|s| s.to_rust_string())
                                        .unwrap_or_default();
                                    format!("is_promise={} has_proto={} tag={tag_dbg:?} keys={keys:?}", matches!(o.kind, ObjectKind::Promise(_)), o.prototype.is_some())
                                } else {
                                    format!("{:?}", this_v)
                                };
                                let op_slice = &code.ops[pc.saturating_sub(6)..pc.min(code.ops.len())];
                                std::eprintln!("[CALL_ERR] {msg} | callee={:?} | this=({this_desc}) | ops={op_slice:?} | src={src_snip:?} | stack={stack:?}", callee_val);
                            }
                            Err(self.make_type_error(&msg))
                        }
                    }
                }
                Op::CallSpread {
                    dst,
                    callee,
                    this_reg,
                    args_arr,
                } => {
                    let callee_val = self.regs[base + callee as usize];
                    let this_val = self.regs[base + this_reg as usize];
                    let args: Vec<Value> = self.regs[base + args_arr as usize]
                        .as_object()
                        .map(|o| o.elements.clone())
                        .unwrap_or_default();
                    let v = try_op!(self.call_value(callee_val, this_val, &args));
                    self.regs[base + dst as usize] = v;
                    Ok(())
                }
                Op::New {
                    dst,
                    ctor,
                    arg_start,
                    argc,
                } => {
                    let ctor_val = self.regs[base + ctor as usize];
                    let args: Vec<Value> = (0..argc as usize)
                        .map(|i| self.regs[base + arg_start as usize + i])
                        .collect();
                    match ctor_val.as_object() {
                        Some(obj) => match obj.kind {
                            ObjectKind::Function(cl) => {
                                self.frames[frame_idx].pc = pc;
                                let proto_atom = self.realm.atoms.intern("prototype");
                                let proto_val = self
                                    .realm
                                    .get_prop_on(obj, proto_atom)
                                    .unwrap_or(Value::UNDEFINED);
                                try_op!(self.push_frame(cl, Some(obj), proto_val, &args, dst, true));
                                reload_frame!();
                                continue;
                            }
                            ObjectKind::Native(id) => {
                                if !self.realm.native_is_ctor.get(id as usize).copied().unwrap_or(false) {
                                    Err(self.make_type_error("value is not a constructor"))
                                } else {
                                    let proto_atom = self.realm.atoms.intern("prototype");
                                    let ctor_proto = self
                                        .realm
                                        .get_prop_on(obj, proto_atom)
                                        .and_then(|v| v.as_object())
                                        .unwrap_or(self.realm.object_proto);
                                    let new_obj = self.heap.alloc(
                                        GcKind::Object,
                                        JsObject::new(
                                            self.realm.shapes.root(),
                                            Some(ctor_proto),
                                            ObjectKind::Ordinary,
                                        ),
                                    );
                                    let prev_nc = self.native_construct_active;
                                    self.native_construct_active = true;
                                    let nc_res = self.call_native(id, new_obj.as_value(), &args);
                                    self.native_construct_active = prev_nc;
                                    match nc_res {
                                        Ok(v) => {
                                            self.regs[base + dst as usize] = if v.is_object() {
                                                v
                                            } else {
                                                new_obj.as_value()
                                            };
                                            Ok(())
                                        }
                                        Err(e) => Err(e),
                                    }
                                }
                            }
                            ObjectKind::BoundFunction { .. } => {
                                let v = try_op!(self.construct_value(ctor_val, &args));
                                self.regs[base + dst as usize] = v;
                                Ok(())
                            }
                            ObjectKind::Proxy { .. } => {
                                let v = try_op!(self.construct_value(ctor_val, &args));
                                self.regs[base + dst as usize] = v;
                                Ok(())
                            }
                            _ => Err(self.make_type_error("value is not a constructor")),
                        },
                        None => Err(self.make_type_error("value is not a constructor")),
                    }
                }
                Op::NewSpread {
                    dst,
                    ctor,
                    args_arr,
                } => {
                    let ctor_val = self.regs[base + ctor as usize];
                    let args: Vec<Value> = self.regs[base + args_arr as usize]
                        .as_object()
                        .map(|o| o.elements.clone())
                        .unwrap_or_default();
                    let v = try_op!(self.construct_value(ctor_val, &args));
                    self.regs[base + dst as usize] = v;
                    Ok(())
                }
                Op::Ret { src } => {
                    let ret_val = self.regs[base + src as usize];
                    if frame_idx > target_depth
                        && self
                            .open_upvalues
                            .last()
                            .is_none_or(|uv| uv.location.is_none_or(|s| s < base))
                        && self.try_handlers.is_empty()
                        && self.args_spill.is_empty()
                        && !self.frames[frame_idx].is_ctor
                    {
                        let ret_dst = self.frames[frame_idx].ret_dst as usize;
                        self.reg_top = base;
                        self.frames.pop();
                        frame_idx -= 1;
                        let caller = self.frames[frame_idx];
                        pc = caller.pc;
                        code = caller.code;
                        base = caller.base;
                        self.regs[base + ret_dst] = ret_val;
                        continue;
                    }
                    if let Some(done) = self.pop_frame(ret_val, target_depth) {
                        return Ok(done);
                    }
                    reload_frame!();
                    continue;
                }
                Op::PushTry { catch_pc, err_reg } => {
                    self.try_handlers.push((frame_idx, TryHandler { catch_pc, err_reg }));
                    continue;
                }
                Op::PopTry => {
                    if let Some(&(fi, _)) = self.try_handlers.last()
                        && fi == frame_idx
                    {
                        self.try_handlers.pop();
                    }
                    continue;
                }
                Op::Throw { src } => {
                    let err_val = self.regs[base + src as usize];
                    #[cfg(feature = "std")]
                    if std::env::var_os("AERO_TRACE_THROWS").is_some() {
                        let msg = self.format_value(err_val);
                        std::eprintln!("[JS_THROW] fn={} pc={} err={msg}", code.name, pc);
                    }
                    Err(err_val)
                }
                Op::Await { dst, src } => {
                    let val = self.regs[base + src as usize];
                    if code.is_async && !code.is_generator {
                        self.frames[frame_idx].pc = pc;
                        self.awaited = Some((val, dst));
                        return Ok(val);
                    }
                    self.run_microtasks();
                    if let Some(obj) = val.as_object()
                        && let ObjectKind::Promise(pid) = obj.kind
                    {
                        match self.realm.promises.get(pid as usize).map(|p| p.state.clone()) {
                            Some(PromiseState::Fulfilled(res)) => {
                                self.regs[base + dst as usize] = res;
                                Ok(())
                            }
                            Some(PromiseState::Rejected(err)) => Err(err),
                            _ => {
                                self.regs[base + dst as usize] = Value::UNDEFINED;
                                Ok(())
                            }
                        }
                    } else {
                        self.regs[base + dst as usize] = val;
                        Ok(())
                    }
                }
                Op::NewRegExp { dst, pat, flags } => {
                    let obj = try_op!(self.new_regexp_from_consts(code, pat, flags));
                    self.regs[base + dst as usize] = obj;
                    Ok(())
                }
                Op::InstanceOf { dst, obj, ctor } => {
                    let ov = self.regs[base + obj as usize];
                    let cv = self.regs[base + ctor as usize];
                    let mut handled = false;
                    let mut is_inst = false;
                    let sym_atom = self.realm.atoms.intern("Symbol");
                    let hi_atom = self.realm.atoms.intern("hasInstance");
                    if let Some(sym_hi) = self
                        .realm
                        .get_prop_on(self.realm.global, sym_atom)
                        .and_then(|v| v.as_object())
                        .and_then(|so| self.realm.get_prop_on(so, hi_atom))
                        && cv.is_object()
                    {
                        let hi_fn = try_op!(self.get_by_val(cv, sym_hi));
                        if crate::builtins::is_callable(hi_fn) {
                            let r = try_op!(self.call_value(hi_fn, cv, &[ov]));
                            is_inst = r.to_boolean();
                            handled = true;
                        } else if !hi_fn.is_undefined() && !hi_fn.is_null() {
                            try_op!(Err(self.make_type_error("Symbol.hasInstance is not a function")));
                        }
                    }
                    if !handled {
                        let Some(c) = cv.as_object() else {
                            try_op!(Err(self.make_type_error("Right-hand side of 'instanceof' is not an object")));
                            unreachable!();
                        };
                        let _ = c;
                        let proto_atom = self.realm.atoms.intern("prototype");
                        let tp_val = try_op!(self.get_prop_by_atom(cv, proto_atom));
                        let Some(target_proto) = tp_val.as_object() else {
                            try_op!(Err(self.make_type_error("Function has non-object prototype in instanceof check")));
                            unreachable!();
                        };
                        if ov.is_object() {
                            let mut cur = ov;
                            for _ in 0..256 {
                                let p_val = try_op!(crate::builtins::object_get_proto(self, Value::UNDEFINED, &[cur]));
                                let Some(p_obj) = p_val.as_object() else {
                                    break;
                                };
                                if p_obj == target_proto {
                                    is_inst = true;
                                    break;
                                }
                                cur = p_val;
                            }
                        }
                    }
                    self.regs[base + dst as usize] = Value::from_bool(is_inst);
                    Ok(())
                }
                Op::HasProp { dst, key, obj } => {
                    let kv = self.regs[base + key as usize];
                    let ov = self.regs[base + obj as usize];
                    let Some(o) = ov.as_object() else {
                        try_op!(Err(self.make_type_error("Cannot use 'in' operator to search for property in non-object")));
                        unreachable!();
                    };
                    let has = try_op!(self.has_prop_val(o, kv));
                    self.regs[base + dst as usize] = Value::from_bool(has);
                    Ok(())
                }
                Op::Yield { dst, src } => {
                    self.frames[frame_idx].pc = pc;
                    let val = self.regs[base + src as usize];
                    self.yielded = Some((val, dst));
                    return Ok(val);
                }
                Op::GetIter { dst, src } => {
                    let sv = self.regs[base + src as usize];
                    let iter_obj = try_op!(self.make_iterator(sv));
                    self.regs[base + dst as usize] = iter_obj;
                    Ok(())
                }
                Op::ForInKeys { dst, obj } => {
                    let v = self.regs[base + obj as usize];
                    let arr_val = try_op!(self.for_in_keys_val(v));
                    self.regs[base + dst as usize] = arr_val;
                    Ok(())
                }
                Op::IterNext {
                    dst_val,
                    dst_done,
                    iter,
                } => {
                    let iv = self.regs[base + iter as usize];
                    let next_atom = self.realm.atoms.intern("next");
                    let next_fn = if let Some(io) = iv.as_object() {
                        self.realm.get_prop_on(io, next_atom).unwrap_or(Value::UNDEFINED)
                    } else {
                        Value::UNDEFINED
                    };
                    let res = try_op!(self.call_value(next_fn, iv, &[]));
                    let val_atom = self.realm.atoms.intern("value");
                    let done_atom = self.realm.atoms.intern("done");
                    let (v, d) = if res.is_object() {
                        let vv = try_op!(self.get_prop_by_atom(res, val_atom));
                        let dv = try_op!(self.get_prop_by_atom(res, done_atom));
                        (vv, dv.to_boolean())
                    } else {
                        (Value::UNDEFINED, true)
                    };
                    self.regs[base + dst_val as usize] = v;
                    self.regs[base + dst_done as usize] = Value::from_bool(d);
                    Ok(())
                }
                Op::IterClose { iter } => {
                    let iv = self.regs[base + iter as usize];
                    if let Some(io) = iv.as_object() {
                        let ret_atom = self.realm.atoms.intern("return");
                        let ret_fn = try_op!(self.get_prop_by_atom(iv, ret_atom));
                        let _ = io;
                        if !ret_fn.is_nullish() {
                            if !crate::builtins::is_callable(ret_fn) {
                                try_op!(Err(self.make_type_error("Iterator return is not a function")));
                            }
                            let res = try_op!(self.call_value(ret_fn, iv, &[]));
                            if !res.is_object() {
                                try_op!(Err(self.make_type_error("Iterator result is not an object")));
                            }
                        }
                    }
                    Ok(())
                }
                Op::ToPropKey { dst, src } => {
                    let v = self.regs[base + src as usize];
                    let pk = if v.is_symbol() {
                        v
                    } else if v.is_object() {
                        let prim = try_op!(self.to_primitive_hint(v, "string"));
                        if prim.is_symbol() {
                            prim
                        } else {
                            let s = self.format_value(prim);
                            JsString::from_str_alloc(&mut self.heap, &s).as_value()
                        }
                    } else {
                        v
                    };
                    self.regs[base + dst as usize] = pk;
                    Ok(())
                }
                Op::CloseUpval { reg } => {
                    let slot = base + reg as usize;
                    if let Ok(idx) = self
                        .open_upvalues
                        .binary_search_by_key(&slot, |uv| uv.location.unwrap_or(usize::MAX))
                    {
                        let mut uv = self.open_upvalues.remove(idx);
                        uv.closed = self.regs[slot];
                        uv.location = None;
                    }
                    Ok(())
                }
                Op::LoadArguments { dst } => {
                    let args_vec = if let Some((_, sa)) = self.args_spill.iter().rev().find(|(fi, _)| *fi == frame_idx) {
                        sa.clone()
                    } else {
                        let ac = self.frames[frame_idx].argc as usize;
                        let avail = self.reg_top.saturating_sub(base + 1);
                        let n = ac.min(avail);
                        self.regs[base + 1..base + 1 + n].to_vec()
                    };
                    let mut obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.object_proto),
                            ObjectKind::Ordinary,
                        ),
                    );
                    for (idx, v) in args_vec.iter().enumerate() {
                        let k = alloc::format!("{idx}");
                        self.realm.set_prop_on(obj, &k, *v);
                    }
                    self.realm.set_prop_on(obj, "length", Value::from_i32(args_vec.len() as i32));
                    self.realm.define_prop_with_attrs(
                        obj,
                        "__is_arguments__",
                        Some(Value::TRUE),
                        crate::object::PropAttrs::empty(),
                    );
                    let sym_a = self.realm.atoms.intern("Symbol");
                    let iter_a = self.realm.atoms.intern("iterator");
                    if let Some(sym_ctor) = self.realm.get_prop_on(self.realm.global, sym_a).and_then(|v| v.as_object())
                        && let Some(sid) = self.realm.get_prop_on(sym_ctor, iter_a).and_then(|v| v.as_symbol())
                    {
                        let val_a = self.realm.atoms.intern("values");
                        if let Some(av) = self.realm.get_prop_on(self.realm.array_proto, val_a) {
                            obj.symbol_props.insert(sid, av);
                        }
                    }
                    self.regs[base + dst as usize] = obj.as_value();
                    Ok(())
                }
                Op::LoadTdz { dst } => {
                    self.regs[base + dst as usize] = Value::TDZ;
                    Ok(())
                }
                Op::CheckTdz { reg } => {
                    if self.regs[base + reg as usize].is_tdz() {
                        Err(self.make_reference_error("Cannot access variable before initialization"))
                    } else {
                        Ok(())
                    }
                }
                Op::ArrPush { arr, val } => {
                    let av = self.regs[base + arr as usize];
                    let vv = self.regs[base + val as usize];
                    if let Some(mut ao) = av.as_object() {
                        ao.elements.push(vv);
                    }
                    Ok(())
                }
                Op::LoadSelf { dst } => {
                    if let Some(callee_obj) = self.frames[frame_idx].callee_obj {
                        self.regs[base + dst as usize] = callee_obj.as_value();
                        Ok(())
                    } else {
                        let cl = self.frames[frame_idx].closure;
                        let fn_proto = if cl.code.is_async && !cl.code.is_generator {
                            self.realm.async_fn_proto
                        } else {
                            self.realm.function_proto
                        };
                        let fn_obj = self.heap.alloc(
                            GcKind::Object,
                            JsObject::new(
                                self.realm.shapes.root(),
                                Some(fn_proto),
                                ObjectKind::Function(cl),
                            ),
                        );
                        self.regs[base + dst as usize] = fn_obj.as_value();
                        Ok(())
                    }
                }
                Op::LoadNewTarget { dst } => {
                    let nt = if self.frames[frame_idx].is_ctor {
                        self.frames[frame_idx]
                            .callee_obj
                            .map(|o| o.as_value())
                            .unwrap_or(Value::UNDEFINED)
                    } else {
                        Value::UNDEFINED
                    };
                    self.regs[base + dst as usize] = nt;
                    Ok(())
                }
                Op::RequireObj { src } => {
                    if self.regs[base + src as usize].is_nullish() {
                        Err(self.make_type_error("Cannot destructure 'undefined' or 'null'."))
                    } else {
                        Ok(())
                    }
                }
                Op::TailCall {
                    callee,
                    this_reg,
                    arg_start,
                    argc,
                } => {
                    let callee_val = self.regs[base + callee as usize];
                    let this_val = self.regs[base + this_reg as usize];
                    let args: Vec<Value> = (0..argc as usize)
                        .map(|i| self.regs[base + arg_start as usize + i])
                        .collect();
                    if let Some(obj) = callee_val.as_object()
                        && let ObjectKind::Function(cl) = obj.kind
                        && !cl.code.is_async
                        && !cl.code.is_generator
                        && !cl.code.is_class_ctor
                    {
                        self.close_upvalues_from(base);
                        let new_code = cl.code;
                        let needed = (new_code.max_regs as usize).max(args.len() + 2);
                        if base + needed > self.limits.max_regs {
                            return Err(self.make_range_error("Maximum register stack size exceeded"));
                        }
                        if base + needed > self.regs.len() {
                            self.regs.resize((base + needed).max(self.regs.len() * 2), Value::UNDEFINED);
                        }
                        self.reg_top = base + needed;
                        for slot in &mut self.regs[base..base + needed] {
                            *slot = Value::UNDEFINED;
                        }
                        self.regs[base] = self.coerce_this_sloppy(this_val, new_code.is_strict);
                        for (i, &a) in args.iter().enumerate() {
                            if i + 1 < needed {
                                self.regs[base + 1 + i] = a;
                            }
                        }
                        let f = &mut self.frames[frame_idx];
                        f.closure = cl;
                        f.callee_obj = Some(obj);
                        f.code = new_code;
                        f.pc = 0;
                        f.is_ctor = false;
                        f.ctor_obj = None;
                        f.argc = args.len() as u16;
                        while self.try_handlers.last().is_some_and(|(fi, _)| *fi == frame_idx) {
                            self.try_handlers.pop();
                        }
                        if let Some((_, sa)) = self.args_spill.iter_mut().rev().find(|(fi, _)| *fi == frame_idx) {
                            *sa = args;
                        } else {
                            self.args_spill.push((frame_idx, args));
                        }
                        reload_frame!();
                        continue;
                    }
                    self.frames[frame_idx].pc = pc;
                    match self.call_value(callee_val, this_val, &args) {
                        Ok(ret_val) => {
                            if let Some(done) = self.pop_frame(ret_val, target_depth) {
                                return Ok(done);
                            }
                            reload_frame!();
                            continue;
                        }
                        Err(e) => Err(e),
                    }
                }
                Op::PushWith { obj } => {
                    let v = self.regs[base + obj as usize];
                    if v.is_nullish() {
                        try_op!(Err(self.make_type_error("Cannot convert undefined or null to object")));
                    }
                    let o = if let Some(obj_ptr) = v.as_object() {
                        obj_ptr
                    } else {
                        self.heap.alloc(
                            GcKind::Object,
                            JsObject::new(self.realm.shapes.root(), Some(self.realm.object_proto), ObjectKind::Ordinary),
                        )
                    };
                    self.with_stack.push((frame_idx, o));
                    Ok(())
                }
                Op::PopWith => {
                    if self.with_stack.last().is_some_and(|&(fi, _)| fi == frame_idx) {
                        self.with_stack.pop();
                    }
                    Ok(())
                }
                Op::LoadRest { dst, start } => {
                    let args_vec = if let Some((_, sa)) = self.args_spill.iter().rev().find(|(fi, _)| *fi == frame_idx) {
                        sa.clone()
                    } else {
                        let ac = self.frames[frame_idx].argc as usize;
                        let avail = self.reg_top.saturating_sub(base + 1);
                        let n = ac.min(avail);
                        self.regs[base + 1..base + 1 + n].to_vec()
                    };
                    let mut arr = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.array_proto),
                            ObjectKind::Array,
                        ),
                    );
                    let s = start as usize;
                    if s < args_vec.len() {
                        arr.elements = args_vec[s..].to_vec();
                    }
                    self.regs[base + dst as usize] = arr.as_value();
                    Ok(())
                }
            };

            if let Err(err_val) = step_res {
                self.frames[frame_idx].pc = pc;
                if !self.unwind_exception(err_val, target_depth) {
                    return Err(err_val);
                }
                reload_frame!();
            }
        }
    }

    #[inline(always)]
    fn pop_frame(&mut self, mut ret_val: Value, target_depth: usize) -> Option<Value> {
        let f_idx = self.frames.len() - 1;
        let frame = self.frames.pop().expect("pop_frame on empty stack");
        if !self.open_upvalues.is_empty() {
            self.close_upvalues_from(frame.base);
        }
        if !self.try_handlers.is_empty() {
            while self.try_handlers.last().is_some_and(|(fi, _)| *fi >= f_idx) {
                self.try_handlers.pop();
            }
        }
        if !self.args_spill.is_empty() {
            while self.args_spill.last().is_some_and(|(fi, _)| *fi >= f_idx) {
                self.args_spill.pop();
            }
        }
        self.reg_top = frame.base;

        if frame.is_ctor && !ret_val.is_object() {
            if self.regs[frame.base].is_object() {
                ret_val = self.regs[frame.base];
            } else if let Some(obj) = frame.ctor_obj {
                ret_val = obj.as_value();
            }
        }

        if self.frames.len() == target_depth {
            Some(ret_val)
        } else {
            let caller = self.frames.last().unwrap();
            self.regs[caller.base + frame.ret_dst as usize] = ret_val;
            None
        }
    }

    fn unwind_exception(&mut self, err_val: Value, target_depth: usize) -> bool {
        while self.frames.len() > target_depth {
            let f_idx = self.frames.len() - 1;
            if let Some(&(fi, handler)) = self.try_handlers.last()
                && fi == f_idx
            {
                self.try_handlers.pop();
                let top = &mut self.frames[f_idx];
                let base = top.base;
                top.pc = handler.catch_pc as usize;
                self.regs[base + handler.err_reg as usize] = err_val;
                return true;
            }
            let frame = self.frames.pop().unwrap();
            while self.args_spill.last().is_some_and(|(fi, _)| *fi >= f_idx) {
                self.args_spill.pop();
            }
            self.close_upvalues_from(frame.base);
            self.reg_top = frame.base;
        }
        false
    }

    fn capture_upvalue(&mut self, slot: usize) -> GcPtr<Upvalue> {
        match self
            .open_upvalues
            .binary_search_by_key(&slot, |uv| uv.location.unwrap_or(usize::MAX))
        {
            Ok(idx) => self.open_upvalues[idx],
            Err(idx) => {
                let uv = self.heap.alloc(
                    GcKind::Upvalue,
                    Upvalue {
                        location: Some(slot),
                        closed: Value::UNDEFINED,
                    },
                );
                self.open_upvalues.insert(idx, uv);
                uv
            }
        }
    }

    fn insert_open_upvalue(&mut self, uv: GcPtr<Upvalue>, slot: usize) {
        if let Err(idx) = self
            .open_upvalues
            .binary_search_by_key(&slot, |u| u.location.unwrap_or(usize::MAX))
        {
            self.open_upvalues.insert(idx, uv);
        }
    }

    pub(crate) fn close_upvalues_from(&mut self, base: usize) {
        while let Some(&uv) = self.open_upvalues.last() {
            let Some(slot) = uv.location else {
                self.open_upvalues.pop();
                continue;
            };
            if slot < base {
                break;
            }
            let mut uv = uv;
            uv.closed = self.regs[slot];
            uv.location = None;
            self.open_upvalues.pop();
        }
    }

    pub(crate) fn delete_by_id(&mut self, recv: Value, name: crate::string::AtomId, is_strict: bool) -> Result<bool, Value> {
        let mut cur_recv = recv;
        while let Some(mut o) = cur_recv.as_object() {
            if let ObjectKind::Proxy { target, handler } = o.kind {
                if handler.is_null() {
                    return Err(self.make_type_error("Cannot perform 'deleteProperty' on a proxy that has been revoked"));
                }
                let del_atom = self.realm.atoms.intern("deleteProperty");
                let trap = self.get_prop_by_atom(handler, del_atom)?;
                if !trap.is_nullish() {
                    let ks = self.realm.atoms.get(name).to_string();
                    let kv = JsString::from_str_alloc(&mut self.heap, &ks).as_value();
                    let res = self.call_value(trap, handler, &[target, kv])?;
                    let ok = res.to_boolean();
                    if ok
                        && let Some(t_obj) = target.as_object()
                        && let Some((_, attrs)) = self.realm.shapes.lookup(t_obj.shape, name)
                        && (!attrs.contains(PropAttrs::CONFIGURABLE) || !t_obj.extensible)
                    {
                        return Err(self.make_type_error("'deleteProperty' on proxy: trap returned truish for non-configurable or non-extensible property"));
                    }
                    if !ok && is_strict {
                        return Err(self.make_type_error("Cannot delete property"));
                    }
                    return Ok(ok);
                }
                cur_recv = target;
                continue;
            }
            if let Some((_, attrs)) = self.realm.shapes.lookup(o.shape, name) {
                if attrs.contains(PropAttrs::CONFIGURABLE) {
                    if let Some((new_shape, slot)) = self.realm.shapes.remove_prop(o.shape, name) {
                        o.shape = new_shape;
                        if slot < o.slots.len() {
                            o.slots.remove(slot);
                        }
                    }
                    o.accessors.remove(&name);
                    if matches!(
                        o.kind,
                        ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                    ) {
                        let ns = self.realm.atoms.get(name).to_string();
                        if ns == "length" {
                            o.deleted_virtual |= 1;
                        } else if ns == "name" {
                            o.deleted_virtual |= 2;
                        }
                    }
                    return Ok(true);
                } else {
                    if is_strict {
                        return Err(self.make_type_error("Cannot delete non-configurable property"));
                    }
                    return Ok(false);
                }
            } else if o.accessors.contains_key(&name) {
                o.accessors.remove(&name);
                return Ok(true);
            } else {
                let ns = self.realm.atoms.get(name).to_string();
                if matches!(o.kind, ObjectKind::RegExp(_)) && ns == "lastIndex" {
                    if is_strict {
                        return Err(self.make_type_error("Cannot delete non-configurable property 'lastIndex'"));
                    }
                    return Ok(false);
                }
                if o.prototype == Some(self.realm.string_proto) {
                    let pa = self.realm.atoms.intern("__prim__");
                    if let Some(pv) = self.realm.get_prop_on(o, pa)
                        && let Some(ps) = pv.as_string()
                    {
                        let len = ps.len_utf16();
                        if ns == "length" || ns.parse::<usize>().is_ok_and(|i| i < len) {
                            if is_strict {
                                return Err(self.make_type_error("Cannot delete non-configurable property"));
                            }
                            return Ok(false);
                        }
                    }
                }
                if matches!(
                    o.kind,
                    ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                ) {
                    if ns == "length" {
                        o.deleted_virtual |= 1;
                    } else if ns == "name" {
                        o.deleted_virtual |= 2;
                    }
                }
                return Ok(true);
            }
        }
        Ok(true)
    }

    pub(crate) fn delete_by_val(&mut self, recv: Value, kv: Value, is_strict: bool) -> Result<bool, Value> {
        let mut cur_recv = recv;
        while let Some(mut o) = cur_recv.as_object() {
            if let ObjectKind::Proxy { target, handler } = o.kind {
                if handler.is_null() {
                    return Err(self.make_type_error("Cannot perform 'deleteProperty' on a proxy that has been revoked"));
                }
                let del_atom = self.realm.atoms.intern("deleteProperty");
                let trap = self.get_prop_by_atom(handler, del_atom)?;
                if !trap.is_nullish() {
                    let key_v = if kv.is_symbol() || kv.is_string() {
                        kv
                    } else {
                        let ks = self.format_value(kv);
                        JsString::from_str_alloc(&mut self.heap, &ks).as_value()
                    };
                    let res = self.call_value(trap, handler, &[target, key_v])?;
                    let ok = res.to_boolean();
                    if ok
                        && let Some(t_obj) = target.as_object()
                        && !kv.is_symbol()
                    {
                        let ks = self.format_value(kv);
                        let ka = self.realm.atoms.intern(&ks);
                        if let Some((_, attrs)) = self.realm.shapes.lookup(t_obj.shape, ka)
                            && (!attrs.contains(PropAttrs::CONFIGURABLE) || !t_obj.extensible)
                        {
                            return Err(self.make_type_error("'deleteProperty' on proxy: trap returned truish for non-configurable or non-extensible property"));
                        }
                    }
                    if !ok && is_strict {
                        return Err(self.make_type_error("Cannot delete property"));
                    }
                    return Ok(ok);
                }
                cur_recv = target;
                continue;
            }
            if let Some(sid) = kv.as_symbol() {
                if o == self.realm.function_proto
                    && self.realm.symbol_descriptions.get(&sid).is_some_and(|d| d == "Symbol.hasInstance")
                {
                    if is_strict {
                        return Err(self.make_type_error("Cannot delete property 'Symbol(Symbol.hasInstance)'"));
                    }
                    return Ok(false);
                }
                o.symbol_props.remove(&sid);
                return Ok(true);
            }
            let ks = self.format_value(kv);
            if matches!(o.kind, ObjectKind::RegExp(_)) && ks == "lastIndex" {
                if is_strict {
                    return Err(self.make_type_error("Cannot delete non-configurable property 'lastIndex'"));
                }
                return Ok(false);
            }
            if o.prototype == Some(self.realm.string_proto) {
                let pa = self.realm.atoms.intern("__prim__");
                if let Some(pv) = self.realm.get_prop_on(o, pa)
                    && let Some(ps) = pv.as_string()
                {
                    let len = ps.len_utf16();
                    if ks == "length" || ks.parse::<usize>().is_ok_and(|i| i < len) {
                        if is_strict {
                            return Err(self.make_type_error("Cannot delete non-configurable property"));
                        }
                        return Ok(false);
                    }
                }
            }
            if matches!(o.kind, ObjectKind::Array) && ks == "length" {
                if is_strict {
                    return Err(self.make_type_error("Cannot delete property 'length' of Array"));
                }
                return Ok(false);
            }
            if matches!(o.kind, ObjectKind::Array)
                && let Ok(idx) = ks.parse::<usize>()
                && idx < o.elements.len()
            {
                let name = self.realm.atoms.intern(&ks);
                if let Some((_, attrs)) = self.realm.shapes.lookup(o.shape, name) {
                    if !attrs.contains(PropAttrs::CONFIGURABLE) {
                        if is_strict {
                            return Err(self.make_type_error("Cannot delete non-configurable property"));
                        }
                        return Ok(false);
                    }
                    if let Some((ns, slot)) = self.realm.shapes.remove_prop(o.shape, name) {
                        o.shape = ns;
                        if slot < o.slots.len() {
                            o.slots.remove(slot);
                        }
                    }
                }
                o.accessors.remove(&name);
                o.elements[idx] = Value::TDZ;
                return Ok(true);
            }
            let name = self.realm.atoms.intern(&ks);
            if let Some((_, attrs)) = self.realm.shapes.lookup(o.shape, name) {
                if attrs.contains(PropAttrs::CONFIGURABLE) {
                    if let Some((new_shape, slot)) = self.realm.shapes.remove_prop(o.shape, name) {
                        o.shape = new_shape;
                        if slot < o.slots.len() {
                            o.slots.remove(slot);
                        }
                    }
                    o.accessors.remove(&name);
                    if matches!(
                        o.kind,
                        ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                    ) {
                        if ks == "length" {
                            o.deleted_virtual |= 1;
                        } else if ks == "name" {
                            o.deleted_virtual |= 2;
                        }
                    }
                    return Ok(true);
                } else {
                    if is_strict {
                        return Err(self.make_type_error("Cannot delete non-configurable property"));
                    }
                    return Ok(false);
                }
            } else {
                if matches!(
                    o.kind,
                    ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                ) {
                    if ks == "length" {
                        o.deleted_virtual |= 1;
                    } else if ks == "name" {
                        o.deleted_virtual |= 2;
                    }
                }
                o.accessors.remove(&name);
                return Ok(true);
            }
        }
        Ok(true)
    }

    pub(crate) fn get_prop_by_atom(&mut self, recv: Value, name: crate::string::AtomId) -> Result<Value, Value> {
        let code = self.frames.last().map(|f| f.closure.code);
        self.get_prop_with_ic(recv, name, code, u16::MAX)
    }

    fn get_prop_on_proto_with_recv(
        &mut self,
        start_proto: GcPtr<JsObject>,
        recv: Value,
        name: crate::string::AtomId,
    ) -> Result<Value, Value> {
        let mut cur = Some(start_proto);
        while let Some(o) = cur {
            if let Some(&(getter, _)) = o.accessors.get(&name) {
                if getter.is_undefined() {
                    return Ok(Value::UNDEFINED);
                }
                return self.call_value(getter, recv, &[]);
            }
            if let Some((slot, _)) = self.realm.shapes.lookup(o.shape, name) {
                return Ok(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
            }
            cur = o.prototype;
        }
        Ok(Value::UNDEFINED)
    }

    pub(crate) fn get_prop_with_ic(
        &mut self,
        recv: Value,
        name: crate::string::AtomId,
        code: Option<GcPtr<CodeBlock>>,
        ic: u16,
    ) -> Result<Value, Value> {
        if let Some(obj) = recv.as_object()
            && let Some(cb) = code
            && let Some(&FeedbackSlot::Monomorphic { shape, slot }) = cb.feedback.get(ic as usize)
            && obj.shape == shape
            && obj.accessors.is_empty()
            && !matches!(obj.kind, ObjectKind::Proxy { .. })
            && let Some(&val) = obj.slots.get(slot as usize)
            && !val.is_tdz()
        {
            return Ok(val);
        }
        if recv.is_nullish() {
            let prop_name = self.realm.atoms.get(name);
            let recv_kind = if recv.is_null() { "null" } else { "undefined" };
            let on_hint = self
                .frames
                .last()
                .and_then(|f| {
                    let ops = &f.closure.code.ops;
                    ops.get(f.pc.saturating_sub(2)).or_else(|| ops.get(f.pc.saturating_sub(1)))
                })
                .and_then(|op| match op {
                    Op::GetById { name: n, .. } | Op::GetGlobal { name: n, .. } => {
                        Some(self.realm.atoms.get(*n))
                    }
                    _ => None,
                });
            let msg = match on_hint {
                Some(h) => format!("Cannot read properties of {recv_kind} (reading '{prop_name}' on '{h}')"),
                None => format!("Cannot read properties of {recv_kind} (reading '{prop_name}')"),
            };
            #[cfg(feature = "std")]
            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                let stack: Vec<String> = self.frames.iter().map(|f| format!("{}:{}", f.closure.code.name, f.closure.code.line_table.get(f.pc.saturating_sub(1)).copied().unwrap_or(0))).collect();
                let src_snip: String = self.frames.last().and_then(|f| f.closure.code.source.as_deref()).unwrap_or("").chars().take(200).collect();
                std::eprintln!("[GET_NULL_ERR] {msg} | src={src_snip:?} | stack={stack:?}");
            }
            return Err(self.make_type_error(&msg));
        }
        if let Some(s) = recv.as_string() {
            if self.realm.atoms.get(name) == "length" {
                return Ok(Value::from_i32(s.len_utf16() as i32));
            }
            return self.get_prop_on_proto_with_recv(self.realm.string_proto, recv, name);
        }
        if recv.as_i32().is_some() || recv.as_f64().is_some() {
            return self.get_prop_on_proto_with_recv(self.realm.number_proto, recv, name);
        }
        if recv.as_bool().is_some() {
            return self.get_prop_on_proto_with_recv(self.realm.boolean_proto, recv, name);
        }
        if recv.is_symbol() {
            return self.get_prop_on_proto_with_recv(self.realm.symbol_proto, recv, name);
        }
        if recv.as_bigint().is_some() {
            return Ok(self
                .realm
                .get_prop_on(self.realm.bigint_proto, name)
                .unwrap_or(Value::UNDEFINED));
        }
        let Some(obj) = recv.as_object() else {
            return Ok(Value::UNDEFINED);
        };
        if let ObjectKind::Array = obj.kind {
            let ks = self.realm.atoms.get(name);
            if ks == "length" {
                return Ok(Value::from_i32(obj.elements.len() as i32));
            }
            if let Ok(idx) = ks.parse::<usize>()
                && idx < obj.elements.len()
                && !obj.elements[idx].is_tdz()
            {
                return Ok(obj.elements[idx]);
            }
        }
        if let ObjectKind::ArrayBuffer(bid) = obj.kind
            && self.realm.atoms.get(name) == "byteLength"
        {
            let len = if self.realm.detached_buffers.contains(&bid) {
                0
            } else {
                self.realm.buffers.get(bid as usize).map_or(0, Vec::len)
            };
            return Ok(Value::from_i32(len as i32));
        }
        if let ObjectKind::TypedArray { kind, .. } = obj.kind {
            match self.realm.atoms.get(name) {
                "length" => {
                    let (eff_len, _) = crate::builtins::typedarray_effective_len(self, obj);
                    return Ok(Value::from_i32(eff_len as i32));
                }
                "byteLength" => {
                    let (eff_len, _) = crate::builtins::typedarray_effective_len(self, obj);
                    return Ok(Value::from_i32((eff_len * kind.elem_size()) as i32));
                }
                "byteOffset" => {
                    let (eff_len, eff_off) = crate::builtins::typedarray_effective_len(self, obj);
                    return Ok(Value::from_i32(if eff_len == 0 && eff_off > 0 { 0 } else { eff_off as i32 }));
                }
                _ => {}
            }
        }
        if let Some(&(getter, _)) = obj.accessors.get(&name) {
            if getter.is_undefined() {
                return Ok(Value::UNDEFINED);
            }
            return self.call_value(getter, recv, &[]);
        }
        if let ObjectKind::Map(id) = obj.kind
            && self.realm.atoms.get(name) == "size"
        {
            let len = self.realm.maps.get(id as usize).map_or(0, |m| m.iter().filter(|(k, _)| !k.is_tdz()).count());
            return Ok(Value::from_i32(len as i32));
        }
        if let ObjectKind::Set(id) = obj.kind
            && self.realm.atoms.get(name) == "size"
        {
            let len = self.realm.sets.get(id as usize).map_or(0, Vec::len);
            return Ok(Value::from_i32(len as i32));
        }
        if let ObjectKind::RegExp(id) = obj.kind
            && let Some(re) = self.realm.regexps.get(id as usize)
        {
            let prop_name = self.realm.atoms.get(name);
            match prop_name {
                "source" => {
                    let s = re.pattern.clone();
                    return Ok(JsString::from_str_alloc(&mut self.heap, &s).as_value());
                }
                "flags" => {
                    let s = re.flags.clone();
                    return Ok(JsString::from_str_alloc(&mut self.heap, &s).as_value());
                }
                "global" => return Ok(Value::from_bool(re.global)),
                "ignoreCase" => return Ok(Value::from_bool(re.ignore_case)),
                "multiline" => return Ok(Value::from_bool(re.multiline)),
                "lastIndex" => return Ok(Value::from_i32(re.last_index as i32)),
                _ => {}
            }
        }
        if let ObjectKind::Proxy { target, handler } = obj.kind {
            if handler.is_null() {
                return Err(self.make_type_error("Cannot perform 'get' on a proxy that has been revoked"));
            }
            let get_atom = self.realm.atoms.intern("get");
            if let Some(h_obj) = handler.as_object()
                && let Some(trap) = self.realm.get_prop_on(h_obj, get_atom)
                && !trap.is_nullish()
            {
                let key_s = self.realm.atoms.get(name).to_string();
                let key_v = JsString::from_str_alloc(&mut self.heap, &key_s).as_value();
                let res = self.call_value(trap, handler, &[target, key_v, recv])?;
                self.check_proxy_get_invariant(target, name, res)?;
                return Ok(res);
            }
            return self.get_prop_with_ic(target, name, code, ic);
        }

        let ic_idx = ic as usize;
        if let Some(code) = code
            && ic_idx < code.feedback.len()
        {
            match code.feedback[ic_idx] {
                FeedbackSlot::Monomorphic { shape, slot } if obj.shape == shape => {
                    return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
                }
                FeedbackSlot::Polymorphic { entries, len } => {
                    for &(shape, slot) in &entries[..len as usize] {
                        if obj.shape == shape {
                            return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
                        }
                    }
                }
                _ => {}
            }
        }

        // Slow path: lookup on own shape then prototype chain.
        if let Some((slot, _)) = self.realm.shapes.lookup(obj.shape, name) {
            if let Some(mut code) = code
                && ic_idx < code.feedback.len()
            {
                match code.feedback[ic_idx] {
                    FeedbackSlot::Uninitialized => {
                        code.feedback[ic_idx] = FeedbackSlot::Monomorphic {
                            shape: obj.shape,
                            slot,
                        };
                    }
                    FeedbackSlot::Monomorphic { shape: s0, slot: sl0 } if s0 != obj.shape => {
                        let mut entries = [(s0, sl0); 4];
                        entries[1] = (obj.shape, slot);
                        code.feedback[ic_idx] = FeedbackSlot::Polymorphic { entries, len: 2 };
                    }
                    FeedbackSlot::Polymorphic { mut entries, len } => {
                        if !entries[..len as usize].iter().any(|&(s, _)| s == obj.shape) {
                            if (len as usize) < 4 {
                                entries[len as usize] = (obj.shape, slot);
                                code.feedback[ic_idx] = FeedbackSlot::Polymorphic {
                                    entries,
                                    len: len + 1,
                                };
                            } else {
                                code.feedback[ic_idx] = FeedbackSlot::Megamorphic;
                            }
                        }
                    }
                    _ => {}
                }
            }
            return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
        }
        match obj.kind {
            ObjectKind::Function(cl) => match self.realm.atoms.get(name) {
                "length" if (obj.deleted_virtual & 1) == 0 => {
                    return Ok(Value::from_i32(cl.code.fn_length as i32));
                }
                "name" if (obj.deleted_virtual & 2) == 0 => {
                    let n = if cl.code.name == "<anon>" { "" } else { cl.code.name.as_str() };
                    return Ok(JsString::from_str_alloc(&mut self.heap, n).as_value());
                }
                _ => {}
            },
            ObjectKind::Native(id) => match self.realm.atoms.get(name) {
                "length" if (obj.deleted_virtual & 1) == 0 => {
                    let arity = self.realm.native_meta.get(id as usize).map_or(0, |m| m.0);
                    return Ok(Value::from_i32(arity as i32));
                }
                "name" if (obj.deleted_virtual & 2) == 0 => {
                    let n = self.realm.native_meta.get(id as usize).map_or("", |m| m.1);
                    return Ok(JsString::from_str_alloc(&mut self.heap, n).as_value());
                }
                _ => {}
            },
            _ => {}
        }
        let mut cur = obj.prototype;
        while let Some(p) = cur {
            if matches!(p.kind, ObjectKind::Proxy { .. } | ObjectKind::RegExp(_)) {
                return self.get_prop_with_ic(p.as_value(), name, code, u16::MAX);
            }
            if let Some(&(getter, _)) = p.accessors.get(&name) {
                if getter.is_undefined() {
                    return Ok(Value::UNDEFINED);
                }
                return self.call_value(getter, recv, &[]);
            }
            if let Some((slot, _)) = self.realm.shapes.lookup(p.shape, name) {
                return Ok(p.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
            }
            cur = p.prototype;
        }
        Ok(Value::UNDEFINED)
    }

    fn check_proxy_set_invariant(
        &mut self,
        target: Value,
        atom: crate::string::AtomId,
        val: Value,
    ) -> Result<(), Value> {
        let Some(t_obj) = target.as_object() else {
            return Ok(());
        };
        if let Some(&(_, setter)) = t_obj.accessors.get(&atom) {
            let configurable = self
                .realm
                .shapes
                .lookup(t_obj.shape, atom)
                .is_none_or(|(_, a)| a.contains(PropAttrs::CONFIGURABLE));
            if !configurable && setter.is_undefined() {
                return Err(self.make_type_error(
                    "'set' on proxy: trap returned truish for setting a non-configurable accessor property without a setter",
                ));
            }
        } else if let Some((slot, attrs)) = self.realm.shapes.lookup(t_obj.shape, atom)
            && !attrs.contains(PropAttrs::CONFIGURABLE)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            let target_val = t_obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
            let same = if target_val.raw_bits() == val.raw_bits() {
                true
            } else if target_val.as_f64().is_some_and(f64::is_nan) && val.as_f64().is_some_and(f64::is_nan) {
                true
            } else if target_val.is_string() && val.is_string() {
                self.format_value(target_val) == self.format_value(val)
            } else {
                false
            };
            if !same {
                return Err(self.make_type_error(
                    "'set' on proxy: trap returned truish for property which exists in the proxy target as a non-configurable and non-writable data property with a different value",
                ));
            }
        }
        Ok(())
    }

    pub fn set_prop_by_atom_pub(
        &mut self,
        obj: GcPtr<JsObject>,
        name: crate::string::AtomId,
        val: Value,
    ) -> Result<(), Value> {
        self.set_prop_by_atom(obj, name, val, None, None)
    }

    fn set_prop_by_atom(
        &mut self,
        obj: GcPtr<JsObject>,
        name: crate::string::AtomId,
        val: Value,
        code: Option<GcPtr<CodeBlock>>,
        ic: Option<u16>,
    ) -> Result<(), Value> {
        self.set_prop_with_receiver(obj, name, val, code, ic, obj.as_value())
    }

    fn set_prop_with_receiver(
        &mut self,
        mut obj: GcPtr<JsObject>,
        name: crate::string::AtomId,
        val: Value,
        code: Option<GcPtr<CodeBlock>>,
        ic: Option<u16>,
        receiver: Value,
    ) -> Result<(), Value> {
        if let ObjectKind::Proxy { target, handler } = obj.kind {
            if handler.is_null() {
                return Err(self.make_type_error("Cannot perform 'set' on a proxy that has been revoked"));
            }
            let set_atom = self.realm.atoms.intern("set");
            let trap = self.get_prop_by_atom(handler, set_atom)?;
            if !trap.is_nullish() {
                let key_s = self.realm.atoms.get(name).to_string();
                let key_v = JsString::from_str_alloc(&mut self.heap, &key_s).as_value();
                let ok = self.call_value(trap, handler, &[target, key_v, val, receiver])?.to_boolean();
                if ok {
                    self.check_proxy_set_invariant(target, name, val)?;
                } else if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                    return Err(self.make_type_error("'set' on proxy: trap returned falsish"));
                }
                return Ok(());
            }
            if let Some(t_obj) = target.as_object() {
                return self.set_prop_with_receiver(t_obj, name, val, None, None, receiver);
            }
            return Ok(());
        }
        if let ObjectKind::RegExp(id) = obj.kind
            && self.realm.atoms.get(name) == "lastIndex"
        {
            if let Some((_, attrs)) = self.realm.shapes.lookup(obj.shape, name)
                && !attrs.contains(PropAttrs::WRITABLE)
            {
                if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                    return Err(self.make_type_error("Cannot assign to read only property 'lastIndex'"));
                }
                return Ok(());
            }
            let n = self.to_number_mut(val)?;
            let li = if n.is_nan() || n <= 0.0 {
                0
            } else if !n.is_finite() {
                usize::MAX
            } else {
                n as usize
            };
            if let Some(re) = self.realm.regexps.get_mut(id as usize) {
                re.last_index = li;
            }
            return Ok(());
        }
        if matches!(obj.kind, ObjectKind::Array) && self.realm.atoms.get(name) == "length" {
            if let Some((_, attrs)) = self.realm.shapes.lookup(obj.shape, name)
                && !attrs.contains(PropAttrs::WRITABLE)
            {
                if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                    return Err(self.make_type_error("Cannot assign to read only property 'length'"));
                }
                return Ok(());
            }
            let n = self.to_number_mut(val)?;
            if !n.is_finite() || n.fract() != 0.0 || n < 0.0 || n > (u32::MAX as f64) {
                return Err(self.make_range_error("Invalid array length"));
            }
            let new_len = n as usize;
            if new_len < obj.elements.len() {
                obj.elements.truncate(new_len);
            } else if new_len <= 1_000_000 {
                obj.elements.resize(new_len, Value::TDZ);
            }
            return Ok(());
        }
        if let (Some(mut cb), Some(ic_id)) = (code, ic) {
            let ic_idx = ic_id as usize;
            if ic_idx < cb.feedback.len() {
                match cb.feedback[ic_idx] {
                    FeedbackSlot::Monomorphic { shape, slot }
                        if obj.shape == shape && (slot as usize) < obj.slots.len() =>
                    {
                        obj.slots[slot as usize] = val;
                        return Ok(());
                    }
                    FeedbackSlot::Polymorphic { entries, len } => {
                        for &(sh, slot) in entries.iter().take(len as usize) {
                            if obj.shape == sh && (slot as usize) < obj.slots.len() {
                                obj.slots[slot as usize] = val;
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                }
            }
            let _ = &mut cb;
        }

        if let Some(&(_, setter)) = obj.accessors.get(&name) {
            if !setter.is_undefined() {
                self.call_value(setter, obj.as_value(), &[val])?;
            } else if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                let pname = self.realm.atoms.get(name).to_string();
                return Err(self.make_type_error(&alloc::format!(
                    "Cannot set property '{}' which has only a getter",
                    pname
                )));
            }
            return Ok(());
        }
        if let Some((slot, attrs)) = self.realm.shapes.lookup(obj.shape, name) {
            if attrs.contains(PropAttrs::WRITABLE) {
                let idx = slot as usize;
                if idx >= obj.slots.len() {
                    obj.slots.resize(idx + 1, Value::UNDEFINED);
                }
                obj.slots[idx] = val;
            } else if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                return Err(self.make_type_error("Cannot assign to read only property"));
            }
            return Ok(());
        }
        if matches!(
            obj.kind,
            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
        ) {
            let ns = self.realm.atoms.get(name);
            if ns == "name" || ns == "length" {
                return Ok(());
            }
        }
        if self.realm.shapes.lookup(obj.shape, name).is_none() && !obj.accessors.contains_key(&name) {
            let mut cur = obj.prototype;
            while let Some(o) = cur {
                if matches!(o.kind, ObjectKind::Proxy { .. }) {
                    return self.set_prop_with_receiver(o, name, val, None, None, receiver);
                }
                if let Some(&(_, setter)) = o.accessors.get(&name) {
                    if !setter.is_undefined() {
                        self.call_value(setter, receiver, &[val])?;
                    } else if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                        let pname = self.realm.atoms.get(name).to_string();
                        return Err(self.make_type_error(&alloc::format!(
                            "Cannot set property '{}' which has only a getter",
                            pname
                        )));
                    }
                    return Ok(());
                }
                if let Some((_, attrs)) = self.realm.shapes.lookup(o.shape, name) {
                    if !attrs.contains(PropAttrs::WRITABLE) {
                        if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                            return Err(self.make_type_error("Cannot assign to read only property"));
                        }
                        return Ok(());
                    }
                    break;
                }
                cur = o.prototype;
            }
        }
        if !obj.extensible {
            if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                return Err(self.make_type_error("Cannot add property, object is not extensible"));
            }
            return Ok(());
        }

        let (new_shape, slot) = self
            .realm
            .shapes
            .transition_add(obj.shape, name, PropAttrs::DEFAULT);
        obj.shape = new_shape;
        let idx = slot as usize;
        if idx >= obj.slots.len() {
            obj.slots.resize(idx + 1, Value::UNDEFINED);
        }
        obj.slots[idx] = val;

        if let (Some(mut cb), Some(ic_id)) = (code, ic) {
            let ic_idx = ic_id as usize;
            if ic_idx < cb.feedback.len() {
                match cb.feedback[ic_idx] {
                    FeedbackSlot::Uninitialized => {
                        cb.feedback[ic_idx] = FeedbackSlot::Monomorphic {
                            shape: new_shape,
                            slot,
                        };
                    }
                    FeedbackSlot::Monomorphic { shape: s0, slot: sl0 } if s0 != new_shape => {
                        let mut entries = [(s0, sl0); 4];
                        entries[1] = (new_shape, slot);
                        cb.feedback[ic_idx] = FeedbackSlot::Polymorphic { entries, len: 2 };
                    }
                    FeedbackSlot::Polymorphic { mut entries, len } => {
                        let n = len as usize;
                        if !entries[..n].iter().any(|&(sh, _)| sh == new_shape) {
                            if n < 4 {
                                entries[n] = (new_shape, slot);
                                cb.feedback[ic_idx] = FeedbackSlot::Polymorphic {
                                    entries,
                                    len: len + 1,
                                };
                            } else {
                                cb.feedback[ic_idx] = FeedbackSlot::Megamorphic;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn check_proxy_get_invariant(&mut self, target: Value, atom: crate::string::AtomId, res: Value) -> Result<(), Value> {
        let Some(t_obj) = target.as_object() else {
            return Ok(());
        };
        if let Some(&(getter, _)) = t_obj.accessors.get(&atom) {
            let configurable = self
                .realm
                .shapes
                .lookup(t_obj.shape, atom)
                .is_none_or(|(_, a)| a.contains(PropAttrs::CONFIGURABLE));
            if !configurable && getter.is_undefined() && !res.is_undefined() {
                return Err(self.make_type_error(
                    "'get' on proxy: property is a read-only and non-configurable accessor without a getter",
                ));
            }
        } else if let Some((slot, attrs)) = self.realm.shapes.lookup(t_obj.shape, atom)
            && !attrs.contains(PropAttrs::CONFIGURABLE)
            && !attrs.contains(PropAttrs::WRITABLE)
        {
            let target_val = t_obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
            let same = if target_val.raw_bits() == res.raw_bits() {
                true
            } else if target_val.as_f64().is_some_and(f64::is_nan) && res.as_f64().is_some_and(f64::is_nan) {
                true
            } else if target_val.is_string() && res.is_string() {
                self.format_value(target_val) == self.format_value(res)
            } else {
                false
            };
            if !same {
                return Err(self.make_type_error(
                    "'get' on proxy: property is a read-only and non-configurable data property on the proxy target but the proxy did not return its actual value",
                ));
            }
        }
        Ok(())
    }

    pub fn get_prop_by_val_pub(&mut self, recv: Value, key: Value) -> Result<Value, Value> {
        self.get_by_val(recv, key)
    }

    pub(crate) fn get_by_val(&mut self, recv: Value, key: Value) -> Result<Value, Value> {
        if recv.is_nullish() {
            let recv_kind = if recv.is_null() { "null" } else { "undefined" };
            let msg = if let Some(s) = key.as_string() {
                format!("Cannot read properties of {recv_kind} (reading '{}')", s.to_rust_string())
            } else if let Some(i) = key.as_i32() {
                format!("Cannot read properties of {recv_kind} (reading '{i}')")
            } else {
                format!("Cannot read properties of {recv_kind}")
            };
            return Err(self.make_type_error(&msg));
        }
        let key = if key.is_object() {
            self.to_primitive(key, true)?
        } else {
            key
        };
        if let Some(sid) = key.as_symbol()
            && let Some(obj) = recv.as_object()
        {
            if let ObjectKind::Proxy { target, handler } = obj.kind {
                if handler.is_null() {
                    return Err(self.make_type_error("Cannot perform 'get' on a proxy that has been revoked"));
                }
                let get_atom = self.realm.atoms.intern("get");
                let trap = self.get_prop_by_atom(handler, get_atom)?;
                if !trap.is_nullish() {
                    return self.call_value(trap, handler, &[target, key, recv]);
                }
                return self.get_by_val(target, key);
            }
            let acc_atom = self
                .realm
                .symbol_descriptions
                .get(&sid)
                .map(|d| self.realm.atoms.intern(&alloc::format!("Symbol({d})")));
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if let Some(aa) = acc_atom
                    && let Some(&(getter, _)) = o.accessors.get(&aa)
                {
                    if getter.as_object().is_some_and(|g| {
                        matches!(
                            g.kind,
                            ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                        )
                    }) {
                        return self.call_value(getter, recv, &[]);
                    }
                    return Ok(Value::UNDEFINED);
                }
                if let Some(&v) = o.symbol_props.get(&sid) {
                    return Ok(v);
                }
                cur = o.prototype;
            }
            return Ok(Value::UNDEFINED);
        }
        if let Some(idx) = key.as_i32().or_else(|| {
            key.as_string().and_then(|s| s.to_rust_string().parse::<i32>().ok())
        })
            && idx >= 0 {
                if let Some(obj) = recv.as_object() {
                    if matches!(obj.kind, ObjectKind::Array) {
                        if let Some(&el) = obj.elements.get(idx as usize)
                            && !el.is_tdz()
                        {
                            return Ok(el);
                        }
                        let ks = alloc::format!("{idx}");
                        let ka = self.realm.atoms.intern(&ks);
                        return self.get_prop_by_atom(recv, ka);
                    }
                    if let ObjectKind::TypedArray { buf_id, byte_offset, len, kind } = obj.kind {
                        let u = idx as usize;
                        let es = kind.elem_size();
                        let off = byte_offset + u * es;
                        if u < len
                            && let Some(buf) = self.realm.buffers.get(buf_id as usize)
                            && off + es <= buf.len()
                        {
                            return Ok(crate::builtins::read_typed_array_elem(kind, &buf[off..off + es], &mut self.heap));
                        }
                        return Ok(Value::UNDEFINED);
                    }
                } else if let Some(s) = recv.as_string() {
                    let units: Vec<u16> = s.to_rust_string().encode_utf16().collect();
                    if let Some(&u) = units.get(idx as usize) {
                        let ch = String::from_utf16_lossy(&[u]);
                        return Ok(JsString::from_str_alloc(&mut self.heap, &ch).as_value());
                    }
                    return Ok(Value::UNDEFINED);
                }
            }
        let name_str = self.format_value(key);
        let atom = self.realm.atoms.intern(&name_str);
        if let Some(obj) = recv.as_object() {
            if let ObjectKind::Proxy { target, handler } = obj.kind {
                if handler.is_null() {
                    return Err(self.make_type_error("Cannot perform 'get' on a proxy that has been revoked"));
                }
                let get_atom = self.realm.atoms.intern("get");
                if let Some(h_obj) = handler.as_object()
                    && let Some(trap) = self.realm.get_prop_on(h_obj, get_atom)
                    && !trap.is_nullish()
                {
                    let key_v = JsString::from_str_alloc(&mut self.heap, &name_str).as_value();
                    let res = self.call_value(trap, handler, &[target, key_v, recv])?;
                    self.check_proxy_get_invariant(target, atom, res)?;
                    return Ok(res);
                }
                return self.get_by_val(target, key);
            }
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if let Some(&(getter, _)) = o.accessors.get(&atom) {
                    if getter.is_undefined() {
                        return Ok(Value::UNDEFINED);
                    }
                    return self.call_value(getter, recv, &[]);
                }
                cur = o.prototype;
            }
            if let Some((slot, _)) = self.realm.shapes.lookup(obj.shape, atom) {
                return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
            }
            match obj.kind {
                ObjectKind::Function(cl) => match name_str.as_str() {
                    "length" if (obj.deleted_virtual & 1) == 0 => {
                        return Ok(Value::from_i32(cl.code.fn_length as i32));
                    }
                    "name" if (obj.deleted_virtual & 2) == 0 => {
                        let n = if cl.code.name == "<anon>" { "" } else { cl.code.name.as_str() };
                        return Ok(JsString::from_str_alloc(&mut self.heap, n).as_value());
                    }
                    _ => {}
                },
                ObjectKind::Native(id) => match name_str.as_str() {
                    "length" if (obj.deleted_virtual & 1) == 0 => {
                        let arity = self.realm.native_meta.get(id as usize).map_or(0, |m| m.0);
                        return Ok(Value::from_i32(arity as i32));
                    }
                    "name" if (obj.deleted_virtual & 2) == 0 => {
                        let n = self.realm.native_meta.get(id as usize).map_or("", |m| m.1);
                        return Ok(JsString::from_str_alloc(&mut self.heap, n).as_value());
                    }
                    _ => {}
                },
                _ => {}
            }
            Ok(self
                .realm
                .get_prop_on(obj, atom)
                .unwrap_or(Value::UNDEFINED))
        } else if recv.is_symbol() {
            if let Some(sid) = key.as_symbol()
                && let Some(&v) = self.realm.symbol_proto.symbol_props.get(&sid)
            {
                return Ok(v);
            }
            if let Some(&(getter, _)) = self.realm.symbol_proto.accessors.get(&atom)
                && !getter.is_undefined()
            {
                return self.call_value(getter, recv, &[]);
            }
            return Ok(self
                .realm
                .get_prop_on(self.realm.symbol_proto, atom)
                .unwrap_or(Value::UNDEFINED));
        } else {
            self.get_prop_by_atom(recv, atom)
        }
    }

    pub(crate) fn set_by_val(&mut self, recv: Value, key: Value, val: Value) -> Result<(), Value> {
        let key = if key.is_object() {
            self.to_primitive(key, true)?
        } else {
            key
        };
        self.set_by_val_with_receiver(recv, key, val, recv)
    }

    fn set_by_val_with_receiver(&mut self, recv: Value, key: Value, val: Value, orig_recv: Value) -> Result<(), Value> {
        let Some(mut obj) = recv.as_object() else {
            if recv.is_nullish() {
                return Err(self.make_type_error("Cannot set properties of null or undefined"));
            }
            if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                return Err(self.make_type_error("Cannot create property on primitive"));
            }
            return Ok(());
        };
        if let ObjectKind::Proxy { target, handler } = obj.kind {
            if handler.is_null() {
                return Err(self.make_type_error("Cannot perform 'set' on a proxy that has been revoked"));
            }
            let set_atom = self.realm.atoms.intern("set");
            let trap = self.get_prop_by_atom(handler, set_atom)?;
            if !trap.is_nullish() {
                let key_v = if key.is_symbol() {
                    key
                } else {
                    let ks = self.format_value(key);
                    JsString::from_str_alloc(&mut self.heap, &ks).as_value()
                };
                let ok = self.call_value(trap, handler, &[target, key_v, val, orig_recv])?.to_boolean();
                if ok && !key.is_symbol() {
                    let ks = self.format_value(key_v);
                    let atom = self.realm.atoms.intern(&ks);
                    self.check_proxy_set_invariant(target, atom, val)?;
                } else if !ok && self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                    return Err(self.make_type_error("'set' on proxy: trap returned falsish"));
                }
                return Ok(());
            }
            return self.set_by_val_with_receiver(target, key, val, orig_recv);
        }
        if let Some(sid) = key.as_symbol() {
            let sym_desc = self.realm.symbol_descriptions.get(&sid).map(String::as_str);
            let is_readonly_sym = match sym_desc {
                Some("Symbol.toStringTag") => {
                    obj.symbol_props.get(&sid).is_some_and(|v| {
                        v.as_string().is_some_and(|s| {
                            let st = s.to_rust_string();
                            matches!(st.as_str(), "JSON" | "Math" | "Reflect" | "Intl" | "Atomics")
                                || st.starts_with("Intl.")
                        })
                    })
                        || obj == self.realm.array_proto
                        || obj == self.realm.promise_proto
                        || obj == self.realm.map_proto
                        || obj == self.realm.set_proto
                        || obj == self.realm.function_proto
                        || obj == self.realm.regexp_proto
                        || obj == self.realm.symbol_proto
                        || obj == self.realm.bigint_proto
                }
                Some("Symbol.toPrimitive") => {
                    obj == self.realm.symbol_proto || obj == self.realm.date_proto
                }
                Some("Symbol.hasInstance") => obj == self.realm.function_proto,
                _ => false,
            };
            if is_readonly_sym {
                if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                    return Err(self.make_type_error("Cannot assign to read only property"));
                }
                return Ok(());
            }
            obj.symbol_props.insert(sid, val);
            return Ok(());
        }
        if let Some(idx) = key.as_i32().or_else(|| {
            key.as_string().and_then(|s| s.to_rust_string().parse::<i32>().ok())
        })
            && idx >= 0
        {
            if matches!(obj.kind, ObjectKind::Array) {
                let u = idx as usize;
                let ks = format!("{u}");
                let ka = self.realm.atoms.intern(&ks);
                if let Some(&(getter, setter)) = obj.accessors.get(&ka) {
                    let _ = getter;
                    if !setter.is_undefined() {
                        self.call_value(setter, recv, &[val])?;
                    }
                    return Ok(());
                }
                if let Some((slot, attrs)) = self.realm.shapes.lookup(obj.shape, ka) {
                    if !attrs.contains(PropAttrs::WRITABLE) {
                        if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                            return Err(self.make_type_error("Cannot assign to read only property"));
                        }
                        return Ok(());
                    }
                    if (slot as usize) < obj.slots.len() {
                        obj.slots[slot as usize] = val;
                    }
                }
                if u >= obj.elements.len() {
                    if !obj.extensible {
                        if self.frames.last().is_some_and(|f| f.closure.code.is_strict) {
                            return Err(self.make_type_error("Cannot add property, object is not extensible"));
                        }
                        return Ok(());
                    }
                    obj.elements.resize(u + 1, Value::UNDEFINED);
                }
                obj.elements[u] = val;
                return Ok(());
            }
            if let ObjectKind::TypedArray { buf_id, byte_offset, len, kind } = obj.kind {
                let u = idx as usize;
                let es = kind.elem_size();
                let off = byte_offset + u * es;
                if u < len
                    && off + es <= self.realm.buffers.get(buf_id as usize).map_or(0, Vec::len)
                {
                    crate::builtins::write_typed_array_elem(self, buf_id, off, kind, val);
                }
                return Ok(());
            }
        }
        let name_str = self.format_value(key);
        let atom = self.realm.atoms.intern(&name_str);
        self.set_prop_with_receiver(obj, atom, val, None, None, orig_recv)
    }

    pub fn create_promise(&mut self) -> (u32, Value) {
        let pid = self.realm.promises.len() as u32;
        self.realm.promises.push(PromiseRecord {
            state: PromiseState::Pending,
            reactions: Vec::new(),
        });
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.promise_proto),
                ObjectKind::Promise(pid),
            ),
        );
        (pid, obj.as_value())
    }

    pub fn settle_promise(&mut self, pid: u32, fulfilled: bool, val: Value) {
        if !self
            .realm
            .promises
            .get(pid as usize)
            .is_some_and(|rec| matches!(rec.state, PromiseState::Pending))
        {
            return;
        }
        if fulfilled
            && let Some(p_obj) = val.as_object()
            && let ObjectKind::Promise(inner_pid) = p_obj.kind
        {
            if inner_pid == pid {
                let err = self.make_type_error("Chaining cycle detected for promise");
                self.settle_promise(pid, false, err);
                return;
            }
            match self.realm.promises.get(inner_pid as usize).map(|p| p.state.clone()) {
                Some(PromiseState::Fulfilled(iv)) => {
                    self.settle_promise(pid, true, iv);
                    return;
                }
                Some(PromiseState::Rejected(ie)) => {
                    self.settle_promise(pid, false, ie);
                    return;
                }
                Some(PromiseState::Pending) => {
                    self.realm.promises[inner_pid as usize].reactions.push(PromiseReaction {
                        on_fulfilled: Value::UNDEFINED,
                        on_rejected: Value::UNDEFINED,
                        child_promise: pid,
                    });
                    return;
                }
                None => {}
            }
        }
        let Some(rec) = self.realm.promises.get_mut(pid as usize) else {
            return;
        };
        if !matches!(rec.state, PromiseState::Pending) {
            return;
        }
        rec.state = if fulfilled {
            PromiseState::Fulfilled(val)
        } else {
            PromiseState::Rejected(val)
        };
        let reactions = core::mem::take(&mut rec.reactions);
        if !fulfilled && reactions.is_empty() {
            self.pending_rejections.push((pid, val));
        }
        for r in reactions {
            let cb = if fulfilled { r.on_fulfilled } else { r.on_rejected };
            if cb.is_nullish() {
                self.settle_promise(r.child_promise, fulfilled, val);
            } else {
                self.realm.jobs.enqueue(Job {
                    callback: cb,
                    this_arg: Value::UNDEFINED,
                    args: vec![val],
                    resolve_promise: Some(r.child_promise),
                });
            }
        }
    }

    pub fn run_microtasks(&mut self) {
        if !self.realm.jobs.is_empty() {
            self.reset_step_budget_if_idle();
        }
        while let Some(job) = self.realm.jobs.pop() {
            let res = self.call_value(job.callback, job.this_arg, &job.args);
            if let Some(child_pid) = job.resolve_promise {
                match res {
                    Ok(v) => {
                        if let Some(p_obj) = v.as_object() {
                            if let ObjectKind::Promise(inner_pid) = p_obj.kind {
                                if inner_pid == child_pid {
                                    let err = self.make_type_error("Chaining cycle detected for promise");
                                    self.settle_promise(child_pid, false, err);
                                    continue;
                                }
                                match self.realm.promises.get(inner_pid as usize).map(|p| p.state.clone()) {
                                    Some(PromiseState::Fulfilled(iv)) => self.settle_promise(child_pid, true, iv),
                                    Some(PromiseState::Rejected(ie)) => self.settle_promise(child_pid, false, ie),
                                    Some(PromiseState::Pending) => {
                                        self.realm.promises[inner_pid as usize].reactions.push(PromiseReaction {
                                            on_fulfilled: Value::UNDEFINED,
                                            on_rejected: Value::UNDEFINED,
                                            child_promise: child_pid,
                                        });
                                    }
                                    None => {}
                                }
                            } else {
                                let then_atom = self.realm.atoms.intern("then");
                                match self.get_prop_by_atom(v, then_atom) {
                                    Ok(then_fn) if crate::builtins::is_callable(then_fn) => {
                                        let ar = alloc::rc::Rc::new(core::cell::Cell::new(false));
                                        let ar1 = ar.clone();
                                        let ar2 = ar.clone();
                                        let r_fn = self.realm.register_host_arity(&mut self.heap, 1, move |vm, _t, aa| {
                                            if ar1.get() { return Ok(Value::UNDEFINED); }
                                            ar1.set(true);
                                            vm.settle_promise(child_pid, true, aa.first().copied().unwrap_or(Value::UNDEFINED));
                                            Ok(Value::UNDEFINED)
                                        });
                                        let j_fn = self.realm.register_host_arity(&mut self.heap, 1, move |vm, _t, aa| {
                                            if ar2.get() { return Ok(Value::UNDEFINED); }
                                            ar2.set(true);
                                            vm.settle_promise(child_pid, false, aa.first().copied().unwrap_or(Value::UNDEFINED));
                                            Ok(Value::UNDEFINED)
                                        });
                                        if let Err(e) = self.call_value(then_fn, v, &[r_fn.as_value(), j_fn.as_value()])
                                            && !ar.get()
                                        {
                                            ar.set(true);
                                            self.settle_promise(child_pid, false, e);
                                        }
                                    }
                                    Ok(_) => self.settle_promise(child_pid, true, v),
                                    Err(e) => self.settle_promise(child_pid, false, e),
                                }
                            }
                        } else {
                            self.settle_promise(child_pid, true, v);
                        }
                    }
                    Err(e) => self.settle_promise(child_pid, false, e),
                }
            }
        }
        let pending = core::mem::take(&mut self.pending_rejections);
        for (_pid, reason) in pending {
            let msg = self.format_value(reason);
            #[cfg(feature = "std")]
            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                let stack_atom = self.realm.atoms.intern("stack");
                let stk = self
                    .get_prop_by_atom(reason, stack_atom)
                    .ok()
                    .map(|v| self.format_value(v))
                    .unwrap_or_default();
                std::eprintln!("[UNHANDLED_REJ] {msg} | stack={stk}");
            }
            self.unhandled_rejections.push(msg);
        }
    }

    pub fn has_prop_val(&mut self, obj: GcPtr<JsObject>, key: Value) -> Result<bool, Value> {
        if let ObjectKind::Proxy { target, handler } = obj.kind {
            if handler.is_null() {
                return Err(self.make_type_error("Cannot perform 'has' on a proxy that has been revoked"));
            }
            let has_atom = self.realm.atoms.intern("has");
            let trap = self.get_prop_by_atom(handler, has_atom)?;
            if !trap.is_nullish() {
                let kv = if key.is_symbol() {
                    key
                } else {
                    let ks = self.format_value(key);
                    JsString::from_str_alloc(&mut self.heap, &ks).as_value()
                };
                let res = self.call_value(trap, handler, &[target, kv])?.to_boolean();
                if !res
                    && let Some(t_obj) = target.as_object()
                {
                    let key_s = self.format_value(kv);
                    let atom = self.realm.atoms.intern(&key_s);
                    let is_own_non_conf = self
                        .realm
                        .shapes
                        .lookup(t_obj.shape, atom)
                        .is_some_and(|(_, attrs)| !attrs.contains(PropAttrs::CONFIGURABLE));
                    if is_own_non_conf || (!t_obj.extensible && self.has_prop_val(t_obj, kv)?) {
                        return Err(self.make_type_error("'has' on proxy: trap returned falsish for non-configurable or non-extensible property"));
                    }
                }
                return Ok(res);
            }
            if let Some(t_obj) = target.as_object() {
                return self.has_prop_val(t_obj, key);
            }
            return Ok(false);
        }
        if let Some(sid) = key.as_symbol() {
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if matches!(o.kind, ObjectKind::Proxy { .. }) {
                    return self.has_prop_val(o, key);
                }
                if o.symbol_props.contains_key(&sid) {
                    return Ok(true);
                }
                cur = o.prototype;
            }
            return Ok(false);
        }
        let key_s = self.format_value(key);
        let atom = self.realm.atoms.intern(&key_s);
        let mut cur = Some(obj);
        while let Some(o) = cur {
            if matches!(o.kind, ObjectKind::Proxy { .. }) {
                return self.has_prop_val(o, key);
            }
            if matches!(o.kind, ObjectKind::Array)
                && (key_s == "length"
                    || key_s
                        .parse::<usize>()
                        .is_ok_and(|i| i < o.elements.len() && !o.elements[i].is_tdz()))
            {
                return Ok(true);
            }
            if matches!(o.kind, ObjectKind::RegExp(_)) && key_s == "lastIndex" {
                return Ok(true);
            }
            if let ObjectKind::TypedArray { len, .. } = o.kind
                && key_s.parse::<usize>().is_ok_and(|i| i < len)
            {
                return Ok(true);
            }
            if matches!(o.kind, ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. })
                && ((key_s == "length" && (o.deleted_virtual & 1) == 0)
                    || (key_s == "name" && (o.deleted_virtual & 2) == 0))
            {
                return Ok(true);
            }
            if self.realm.shapes.lookup(o.shape, atom).is_some() || o.accessors.contains_key(&atom) {
                return Ok(true);
            }
            cur = o.prototype;
        }
        Ok(false)
    }

    pub fn make_iterator(&mut self, src: Value) -> Result<Value, Value> {
        // 1. Check [Symbol.iterator]() on object/primitive prototype chain
        let prim_proto = if src.as_bool().is_some() {
            Some(self.realm.boolean_proto)
        } else if src.is_number() {
            Some(self.realm.number_proto)
        } else if src.is_symbol() {
            Some(self.realm.symbol_proto)
        } else {
            None
        };
        if let Some(obj) = src.as_object().or(prim_proto) {
            let sym_atom = self.realm.atoms.intern("Symbol");
            let is_async_fn = self.frames.last().is_some_and(|f| f.closure.code.is_async);
            let iter_names: &[&str] = if is_async_fn {
                &["asyncIterator", "iterator"]
            } else {
                &["iterator"]
            };
            if let Some(sym_ctor) = self.realm.get_prop_on(self.realm.global, sym_atom).and_then(|v| v.as_object()) {
                for iname in iter_names {
                    let iter_atom = self.realm.atoms.intern(iname);
                    if let Some(sym_iter_val) = self.realm.get_prop_on(sym_ctor, iter_atom)
                        && let Some(sym_iter) = sym_iter_val.as_symbol()
                    {
                        if matches!(obj.kind, ObjectKind::Proxy { .. }) {
                            let iter_fn = self.get_by_val(src, sym_iter_val)?;
                            if !iter_fn.is_nullish() {
                                return self.call_value(iter_fn, src, &[]);
                            }
                        }
                        let acc_atom = self.realm.symbol_descriptions.get(&sym_iter)
                            .map(|d| self.realm.atoms.intern(&alloc::format!("Symbol({d})")));
                        let mut cur = Some(obj);
                        while let Some(o) = cur {
                            if let Some(aa) = acc_atom
                                && let Some(&(getter, _)) = o.accessors.get(&aa)
                                && !getter.is_undefined()
                            {
                                let iter_fn = self.call_value(getter, src, &[])?;
                                if !iter_fn.is_nullish() {
                                    return self.call_value(iter_fn, src, &[]);
                                }
                                break;
                            }
                            if let Some(&iter_fn) = o.symbol_props.get(&sym_iter)
                                && !iter_fn.is_nullish()
                            {
                                return self.call_value(iter_fn, src, &[]);
                            }
                            cur = o.prototype;
                        }
                    }
                }
            }
        }

        // 2. Built-in iterable extraction (Array, String, Set, Map, TypedArray)
        let items: Vec<Value> = if let Some(s) = src.as_string() {
            s.to_rust_string()
                .chars()
                .map(|c| {
                    let mut buf = [0u8; 4];
                    let cs = c.encode_utf8(&mut buf);
                    JsString::from_str_alloc(&mut self.heap, cs).as_value()
                })
                .collect()
        } else if let Some(obj) = src.as_object() {
            match obj.kind {
                ObjectKind::Generator(gid) => {
                    let mut out = Vec::new();
                    loop {
                        let step = self.resume_generator(gid, Value::UNDEFINED)?;
                        let done_atom = self.realm.atoms.intern("done");
                        let val_atom = self.realm.atoms.intern("value");
                        if let Some(so) = step.as_object() {
                            let done = self
                                .realm
                                .get_prop_on(so, done_atom)
                                .is_some_and(|v| v.to_boolean());
                            if done {
                                break;
                            }
                            let v = self
                                .realm
                                .get_prop_on(so, val_atom)
                                .unwrap_or(Value::UNDEFINED);
                            out.push(v);
                        } else {
                            break;
                        }
                    }
                    out
                }
                ObjectKind::Set(id) => self.realm.sets.get(id as usize).cloned().unwrap_or_default(),
                ObjectKind::Map(id) => {
                    let pairs = self.realm.maps.get(id as usize).cloned().unwrap_or_default();
                    pairs
                        .into_iter()
                        .map(|(k, v)| {
                            let mut pair = self.heap.alloc(
                                GcKind::Object,
                                JsObject::new(
                                    self.realm.shapes.root(),
                                    Some(self.realm.array_proto),
                                    ObjectKind::Array,
                                ),
                            );
                            pair.elements.push(k);
                            pair.elements.push(v);
                            pair.as_value()
                        })
                        .collect()
                }
                ObjectKind::TypedArray {
                    buf_id,
                    kind,
                    byte_offset,
                    len,
                } => {
                    let mut out = Vec::with_capacity(len);
                    let es = kind.elem_size();
                    for i in 0..len {
                        let off = byte_offset + i * es;
                        let v = if let Some(buf) = self.realm.buffers.get(buf_id as usize)
                            && off + es <= buf.len()
                        {
                            crate::builtins::read_typed_array_elem(kind, &buf[off..off + es], &mut self.heap)
                        } else {
                            Value::UNDEFINED
                        };
                        out.push(v);
                    }
                    out
                }
                _ => return Err(self.make_type_error("value is not iterable")),
            }
        } else {
            return Err(self.make_type_error("value is not iterable"));
        };

        let mut iter_obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.object_proto),
                ObjectKind::Ordinary,
            ),
        );
        iter_obj.elements = items;
        self.realm.set_prop_on(iter_obj, "__idx", Value::from_i32(0));
        let next_fn = self.realm.register_native(&mut self.heap, builtin_iter_next).as_value();
        self.realm.set_prop_on(iter_obj, "next", next_fn);
        Ok(iter_obj.as_value())
    }

    pub fn resume_generator(&mut self, gid: u32, sent: Value) -> Result<Value, Value> {
        self.resume_generator_with_mode(gid, sent, 0)
    }

    pub fn resume_generator_with_mode(
        &mut self,
        gid: u32,
        sent: Value,
        mode: u8,
    ) -> Result<Value, Value> {
        let Some(g) = self.realm.generators.get(gid as usize) else {
            return Err(self.make_type_error("invalid generator"));
        };
        if mode == 1 {
            if let Some(gs) = self.realm.generators.get_mut(gid as usize) {
                gs.done = true;
            }
            let res = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            );
            self.realm.set_prop_on(res, "value", sent);
            self.realm.set_prop_on(res, "done", Value::TRUE);
            return Ok(res.as_value());
        }
        if g.done || (mode == 2 && g.pc == 0) {
            if mode == 2 {
                if let Some(gs) = self.realm.generators.get_mut(gid as usize) {
                    gs.done = true;
                }
                return Err(sent);
            }
            let res = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            );
            self.realm.set_prop_on(res, "value", Value::UNDEFINED);
            self.realm.set_prop_on(res, "done", Value::TRUE);
            return Ok(res.as_value());
        }
        let closure = g.closure;
        let saved_regs = g.regs.clone();
        let saved_pc = g.pc;
        let resume_dst = g.resume_dst;
        let saved_upvals = g.upvalues.clone();

        let entry_depth = self.frames.len();
        let base = self.reg_top;
        if base + saved_regs.len() > self.regs.len() {
            self.regs.resize((base + saved_regs.len()).max(self.regs.len() * 2), Value::UNDEFINED);
        }
        self.regs[base..base + saved_regs.len()].copy_from_slice(&saved_regs);
        self.reg_top = base + saved_regs.len();
        for (rel, mut uv) in saved_upvals {
            let abs = base + rel as usize;
            if uv.location.is_none() {
                self.regs[abs] = uv.closed;
            }
            uv.location = Some(abs);
            self.insert_open_upvalue(uv, abs);
        }
        if mode == 0 && let Some(dst) = resume_dst {
            self.regs[base + dst as usize] = sent;
        }
        self.frames.push(CallFrame {
            closure,
            callee_obj: None,
            code: closure.code,
            pc: saved_pc,
            base,
            ret_dst: 0,
            is_ctor: false,
            ctor_obj: None,
            argc: 0,
        });
        if mode == 2 && !self.unwind_exception(sent, entry_depth) {
            if let Some(gs) = self.realm.generators.get_mut(gid as usize) {
                gs.done = true;
            }
            return Err(sent);
        }
        self.yielded = None;
        let run_res = self.run_until_depth(entry_depth);
        if let Some((yval, ydst)) = self.yielded.take() {
            let frame = self.frames.pop().unwrap();
            let new_pc = frame.pc;
            let new_regs = self.regs[frame.base..self.reg_top].to_vec();
            let gen_upvals: Vec<(u16, GcPtr<Upvalue>)> = self
                .open_upvalues
                .iter()
                .filter_map(|&uv| {
                    uv.location.and_then(|loc| {
                        if loc >= frame.base {
                            Some(((loc - frame.base) as u16, uv))
                        } else {
                            None
                        }
                    })
                })
                .collect();
            self.close_upvalues_from(frame.base);
            self.reg_top = frame.base;
            if let Some(gs) = self.realm.generators.get_mut(gid as usize) {
                gs.pc = new_pc;
                gs.regs = new_regs;
                gs.resume_dst = Some(ydst);
                gs.upvalues = gen_upvals;
            }
            let res = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            );
            self.realm.set_prop_on(res, "value", yval);
            self.realm.set_prop_on(res, "done", Value::FALSE);
            Ok(res.as_value())
        } else {
            if let Some(gs) = self.realm.generators.get_mut(gid as usize) {
                gs.done = true;
            }
            let ret_val = run_res?;
            let res = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            );
            self.realm.set_prop_on(res, "value", ret_val);
            self.realm.set_prop_on(res, "done", Value::TRUE);
            Ok(res.as_value())
        }
    }

    fn suspend_async_frame(
        &mut self,
        reuse_aid: Option<u32>,
        result_promise: u32,
        resume_dst: u16,
    ) -> u32 {
        let f_idx = self.frames.len() - 1;
        let frame = self.frames.pop().unwrap();
        let saved_regs = self.regs[frame.base..self.reg_top].to_vec();
        let async_upvals: Vec<(u16, GcPtr<Upvalue>)> = self
            .open_upvalues
            .iter()
            .filter_map(|&uv| {
                uv.location.and_then(|loc| {
                    if loc >= frame.base {
                        Some(((loc - frame.base) as u16, uv))
                    } else {
                        None
                    }
                })
            })
            .collect();
        self.close_upvalues_from(frame.base);
        self.reg_top = frame.base;
        let mut frame_tries = Vec::new();
        let mut i = 0;
        while i < self.try_handlers.len() {
            if self.try_handlers[i].0 == f_idx {
                let (_, h) = self.try_handlers.remove(i);
                frame_tries.push((h.catch_pc, h.err_reg));
            } else {
                i += 1;
            }
        }
        while self.args_spill.last().is_some_and(|(fi, _)| *fi >= f_idx) {
            self.args_spill.pop();
        }
        let state = crate::realm::AsyncState {
            closure: frame.closure,
            regs: saved_regs,
            pc: frame.pc,
            resume_dst,
            try_handlers: frame_tries,
            upvalues: async_upvals,
            result_promise,
            done: false,
        };
        if let Some(aid) = reuse_aid
            && let Some(slot) = self.realm.async_frames.get_mut(aid as usize)
        {
            *slot = state;
            return aid;
        }
        let aid = self.realm.async_frames.len() as u32;
        self.realm.async_frames.push(state);
        aid
    }

    fn make_async_bound_cb(&mut self, aid: u32, ok: bool) -> Value {
        let raw = if ok {
            self.realm.register_native(&mut self.heap, Self::async_resume_ok_cb)
        } else {
            self.realm.register_native(&mut self.heap, Self::async_resume_err_cb)
        };
        let bound = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.function_proto),
                ObjectKind::BoundFunction {
                    target: raw.as_value(),
                    this_arg: Value::from_i32(aid as i32),
                },
            ),
        );
        bound.as_value()
    }

    fn schedule_async_resume(&mut self, aid: u32, awaited_val: Value) {
        let ok_cb = self.make_async_bound_cb(aid, true);
        let err_cb = self.make_async_bound_cb(aid, false);
        if let Some(obj) = awaited_val.as_object() {
            if let ObjectKind::Promise(pid) = obj.kind {
                let state = self.realm.promises.get(pid as usize).map(|p| p.state.clone());
                match state {
                    Some(PromiseState::Fulfilled(v)) => {
                        self.realm.jobs.enqueue(Job {
                            callback: ok_cb,
                            this_arg: Value::UNDEFINED,
                            args: vec![v],
                            resolve_promise: None,
                        });
                    }
                    Some(PromiseState::Rejected(e)) => {
                        self.pending_rejections.retain(|(p, _)| *p != pid);
                        self.realm.jobs.enqueue(Job {
                            callback: err_cb,
                            this_arg: Value::UNDEFINED,
                            args: vec![e],
                            resolve_promise: None,
                        });
                    }
                    Some(PromiseState::Pending) => {
                        self.realm.promises[pid as usize].reactions.push(PromiseReaction {
                            on_fulfilled: ok_cb,
                            on_rejected: err_cb,
                            child_promise: u32::MAX,
                        });
                    }
                    None => {}
                }
                return;
            }
            let then_atom = self.realm.atoms.intern("then");
            if let Some(then_fn) = self.realm.get_prop_on(obj, then_atom)
                && then_fn.as_object().is_some_and(|o| {
                    matches!(
                        o.kind,
                        ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. }
                    )
                })
            {
                let _ = self.call_value(then_fn, awaited_val, &[ok_cb, err_cb]);
                return;
            }
        }
        self.realm.jobs.enqueue(Job {
            callback: ok_cb,
            this_arg: Value::UNDEFINED,
            args: vec![awaited_val],
            resolve_promise: None,
        });
    }

    fn async_resume_ok_cb(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
        let aid = this.as_i32().unwrap_or(0) as u32;
        let val = args.first().copied().unwrap_or(Value::UNDEFINED);
        vm.resume_async_frame(aid, true, val);
        Ok(Value::UNDEFINED)
    }

    fn async_resume_err_cb(vm: &mut Vm, this: Value, args: &[Value]) -> Result<Value, Value> {
        let aid = this.as_i32().unwrap_or(0) as u32;
        let err = args.first().copied().unwrap_or(Value::UNDEFINED);
        vm.resume_async_frame(aid, false, err);
        Ok(Value::UNDEFINED)
    }

    fn resume_async_frame(&mut self, aid: u32, ok: bool, val: Value) {
        let Some(af) = self.realm.async_frames.get_mut(aid as usize) else {
            return;
        };
        if af.done {
            return;
        }
        let closure = af.closure;
        let saved_regs = core::mem::take(&mut af.regs);
        let saved_pc = af.pc;
        let resume_dst = af.resume_dst;
        let saved_tries = core::mem::take(&mut af.try_handlers);
        let saved_upvals = core::mem::take(&mut af.upvalues);
        let result_promise = af.result_promise;
        af.done = true;

        let entry_depth = self.frames.len();
        let base = self.reg_top;
        if base + saved_regs.len() > self.regs.len() {
            self.regs.resize((base + saved_regs.len()).max(self.regs.len() * 2), Value::UNDEFINED);
        }
        self.regs[base..base + saved_regs.len()].copy_from_slice(&saved_regs);
        self.reg_top = base + saved_regs.len();
        for (rel, mut uv) in saved_upvals {
            let abs = base + rel as usize;
            if uv.location.is_none() {
                self.regs[abs] = uv.closed;
            }
            uv.location = Some(abs);
            self.insert_open_upvalue(uv, abs);
        }
        self.frames.push(CallFrame {
            closure,
            callee_obj: None,
            code: closure.code,
            pc: saved_pc,
            base,
            ret_dst: 0,
            is_ctor: false,
            ctor_obj: None,
            argc: 0,
        });
        for (catch_pc, err_reg) in saved_tries {
            self.try_handlers.push((entry_depth, TryHandler { catch_pc, err_reg }));
        }
        if ok {
            self.regs[base + resume_dst as usize] = val;
        } else if !self.unwind_exception(val, entry_depth) {
            self.settle_promise(result_promise, false, val);
            return;
        }
        self.awaited = None;
        let run_res = self.run_until_depth(entry_depth);
        if let Some((next_awaited, next_dst)) = self.awaited.take() {
            self.suspend_async_frame(Some(aid), result_promise, next_dst);
            self.schedule_async_resume(aid, next_awaited);
            return;
        }
        match run_res {
            Ok(v) => self.settle_promise(result_promise, true, v),
            Err(e) => self.settle_promise(result_promise, false, e),
        }
    }

    pub fn collect_gc(&mut self) -> usize {
        let mut roots: Vec<Value> = Vec::with_capacity(self.reg_top + self.frames.len() * 2 + 64);
        roots.extend_from_slice(&self.regs[..self.reg_top]);
        for f in &self.frames {
            roots.push(f.closure.as_value());
            roots.push(f.code.as_value());
            if let Some(c) = f.callee_obj {
                roots.push(c.as_value());
            }
            if let Some(c) = f.ctor_obj {
                roots.push(c.as_value());
            }
        }
        for (_, spill) in &self.args_spill {
            for &v in spill {
                roots.push(v);
            }
        }
        for &(_, obj) in &self.with_stack {
            roots.push(obj.as_value());
        }
        if let Some((v, _)) = self.yielded {
            roots.push(v);
        }
        if let Some((v, _)) = self.awaited {
            roots.push(v);
        }
        for &uv in &self.open_upvalues {
            roots.push(uv.as_value());
        }
        for af in &self.realm.async_frames {
            if !af.done {
                roots.push(af.closure.as_value());
                roots.extend_from_slice(&af.regs);
                for &(_, uv) in &af.upvalues {
                    roots.push(uv.as_value());
                }
            }
        }
        roots.push(self.realm.global.as_value());
        roots.push(self.realm.object_proto.as_value());
        roots.push(self.realm.array_proto.as_value());
        roots.push(self.realm.function_proto.as_value());
        roots.push(self.realm.async_fn_proto.as_value());
        roots.push(self.realm.string_proto.as_value());
        roots.push(self.realm.number_proto.as_value());
        roots.push(self.realm.boolean_proto.as_value());
        roots.push(self.realm.bigint_proto.as_value());
        roots.push(self.realm.symbol_proto.as_value());
        roots.push(self.realm.error_proto.as_value());
        roots.push(self.realm.type_error_proto.as_value());
        roots.push(self.realm.range_error_proto.as_value());
        roots.push(self.realm.reference_error_proto.as_value());
        roots.push(self.realm.syntax_error_proto.as_value());
        roots.push(self.realm.eval_error_proto.as_value());
        roots.push(self.realm.uri_error_proto.as_value());
        roots.push(self.realm.promise_proto.as_value());
        roots.push(self.realm.map_proto.as_value());
        roots.push(self.realm.set_proto.as_value());
        roots.push(self.realm.weakmap_proto.as_value());
        roots.push(self.realm.weakset_proto.as_value());
        roots.push(self.realm.regexp_proto.as_value());
        roots.push(self.realm.date_proto.as_value());
        roots.push(self.realm.arraybuffer_proto.as_value());
        roots.push(self.realm.typedarray_proto.as_value());
        roots.push(self.realm.uint8array_proto.as_value());
        roots.push(self.realm.generator_proto.as_value());
        roots.push(self.realm.array_iter_proto.as_value());
        roots.push(self.realm.weakref_proto.as_value());
        roots.push(self.realm.sym_to_primitive);
        for g in &self.realm.generators {
            roots.push(g.closure.as_value());
            for &r in &g.regs {
                roots.push(r);
            }
            for &(_, uv) in &g.upvalues {
                roots.push(uv.as_value());
            }
        }
        for af in &self.realm.async_frames {
            if !af.done {
                roots.push(af.closure.as_value());
                for &r in &af.regs {
                    roots.push(r);
                }
            }
        }
        for &cb in self.code_cache.values() {
            roots.push(cb.as_value());
        }
        for &v in &self.temp_roots {
            roots.push(v);
        }
        for p in &self.realm.promises {
            if let PromiseState::Fulfilled(v) | PromiseState::Rejected(v) = p.state {
                roots.push(v);
            }
            for r in &p.reactions {
                roots.push(r.on_fulfilled);
                roots.push(r.on_rejected);
            }
        }
        for m in &self.realm.maps {
            for &(k, v) in m {
                roots.push(k);
                roots.push(v);
            }
        }
        for s in &self.realm.sets {
            for &v in s {
                roots.push(v);
            }
        }
        for wm in &self.realm.weak_maps {
            for (_, &v) in wm {
                roots.push(v);
            }
        }
        for job in self.realm.jobs.iter() {
            roots.push(job.callback);
            roots.push(job.this_arg);
            for &a in &job.args {
                roots.push(a);
            }
        }
        for ns in self.realm.modules.list_namespaces() {
            roots.push(ns.as_value());
        }
        for &cl in &self.jit_closures {
            roots.push(cl.as_value());
        }
        let freed = self.heap.collect(&roots);
        // Prune dead ephemeron keys from WeakMap and WeakSet in O(Heap + WeakKeys)
        let has_weak = self.realm.weak_maps.iter().any(|m| !m.is_empty())
            || self.realm.weak_sets.iter().any(|s| !s.is_empty());
        if has_weak {
            let live_ptrs = self.heap.live_ptr_set();
            for wm in &mut self.realm.weak_maps {
                wm.retain(|bits, _| {
                    Value::from_raw_bits(*bits)
                        .as_gc_ptr()
                        .is_some_and(|p| live_ptrs.contains(&(p.as_ptr() as usize)))
                });
            }
            for ws in &mut self.realm.weak_sets {
                ws.retain(|bits| {
                    Value::from_raw_bits(*bits)
                        .as_gc_ptr()
                        .is_some_and(|p| live_ptrs.contains(&(p.as_ptr() as usize)))
                });
            }
        }
        freed
    }

    fn make_named_error(&mut self, name: &str, msg: &str, proto: GcPtr<JsObject>) -> Value {
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(self.realm.shapes.root(), Some(proto), ObjectKind::Error),
        );
        let s = JsString::from_str_alloc(&mut self.heap, msg).as_value();
        self.realm.define_prop_with_attrs(obj, "message", Some(s), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
        let n = JsString::from_str_alloc(&mut self.heap, name).as_value();
        self.realm.define_prop_with_attrs(obj, "name", Some(n), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);

        // Build V8-format Error.stack
        let mut stack = if msg.is_empty() {
            name.to_string()
        } else {
            format!("{name}: {msg}")
        };
        if self.frames.is_empty() {
            stack.push_str("\n    at <main> (eval:1:1)");
        } else {
            for frame in self.frames.iter().rev().take(20) {
                let fn_name = if frame.code.name.is_empty() {
                    "<anonymous>"
                } else {
                    frame.code.name.as_str()
                };
                let line = frame
                    .code
                    .line_table
                    .get(frame.pc.saturating_sub(1))
                    .copied()
                    .unwrap_or(1);
                let col = frame
                    .code
                    .col_table
                    .get(frame.pc.saturating_sub(1))
                    .copied()
                    .unwrap_or(1);
                stack.push_str(&format!("\n    at {fn_name} (eval:{line}:{col})"));
            }
        }
        let stack_v = JsString::from_str_alloc(&mut self.heap, &stack).as_value();
        self.realm.define_prop_with_attrs(obj, "stack", Some(stack_v), PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE);
        obj.as_value()
    }

    pub fn make_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.error_proto;
        self.make_named_error("Error", msg, proto)
    }

    pub fn reset_step_budget_if_idle(&mut self) {
        if self.frames.is_empty() {
            self.steps = 0;
            #[cfg(feature = "std")]
            {
                self.eval_start = Some(std::time::Instant::now());
            }
        }
    }

    pub(crate) fn new_regexp_from_consts(
        &mut self,
        code: GcPtr<CodeBlock>,
        pat: u16,
        flags: u16,
    ) -> Result<Value, Value> {
        let pat_s = code.consts[pat as usize]
            .as_string()
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        let flags_s = code.consts[flags as usize]
            .as_string()
            .map(|s| s.to_rust_string())
            .unwrap_or_default();
        match CompiledRegExp::compile(&pat_s, &flags_s) {
            Ok(re) => {
                let id = self.realm.regexps.len() as u32;
                self.realm.regexps.push(re);
                let obj = self.heap.alloc(
                    GcKind::Object,
                    JsObject::new(
                        self.realm.shapes.root(),
                        Some(self.realm.regexp_proto),
                        ObjectKind::RegExp(id),
                    ),
                );
                Ok(obj.as_value())
            }
            Err(e) => Err(self.make_syntax_error(&e)),
        }
    }

    pub(crate) fn for_in_keys_val(&mut self, v: Value) -> Result<Value, Value> {
        let mut arr = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.array_proto),
                ObjectKind::Array,
            ),
        );
        if !v.is_nullish() {
            if let Some(js_str) = v.as_string() {
                let len = js_str.len_utf16();
                for i in 0..len {
                    let s = format!("{i}");
                    arr.elements.push(
                        JsString::from_str_alloc(&mut self.heap, &s).as_value(),
                    );
                }
            } else if let Some(start_obj) = v.as_object() {
                let mut seen = alloc::collections::BTreeSet::<String>::new();
                let mut cur = Some(start_obj);
                let mut depth = 0usize;
                while let Some(co) = cur {
                    if depth > 256 {
                        break;
                    }
                    depth += 1;
                    if matches!(co.kind, ObjectKind::Proxy { .. }) {
                        let (pkeys, next_proto) =
                            crate::builtins::proxy_for_in_keys(self, co.as_value(), &mut seen)?;
                        for s in pkeys {
                            arr.elements.push(
                                JsString::from_str_alloc(&mut self.heap, &s).as_value(),
                            );
                        }
                        cur = next_proto;
                        continue;
                    }
                    let mut indices: Vec<(u32, String)> = Vec::new();
                    if matches!(co.kind, ObjectKind::Array) {
                        for i in 0..co.elements.len() {
                            let s = format!("{i}");
                            if seen.insert(s.clone()) {
                                indices.push((i as u32, s));
                            }
                        }
                    } else if let ObjectKind::TypedArray { len, .. } = co.kind {
                        for i in 0..len {
                            let s = format!("{i}");
                            if seen.insert(s.clone()) {
                                indices.push((i as u32, s));
                            }
                        }
                    }
                    let shape = self.realm.shapes.get(co.shape);
                    let mut strings: Vec<String> = Vec::new();
                    for &atom in &shape.slot_order {
                        let s = self.realm.atoms.get(atom).to_string();
                        if !seen.insert(s.clone()) {
                            continue;
                        }
                        if let Some((_, attrs)) = shape.slots.get(&atom)
                            && !attrs.contains(PropAttrs::ENUMERABLE)
                        {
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
                    for (_, s) in indices.into_iter().chain(strings.into_iter().map(|s| (0, s))) {
                        arr.elements.push(
                            JsString::from_str_alloc(&mut self.heap, &s).as_value(),
                        );
                    }
                    cur = co.prototype;
                }
            }
        }
        Ok(arr.as_value())
    }

    pub fn dump_native_prof(&self) -> (u64, u64, alloc::vec::Vec<(alloc::string::String, u64, u64)>) {
        #[cfg(feature = "std")]
        {
            let mut top: alloc::vec::Vec<(alloc::string::String, u64, u64)> = self
                .native_prof
                .iter()
                .enumerate()
                .filter(|(_, (us, cnt))| *cnt > 0 && *us > 1000)
                .map(|(idx, (us, cnt))| {
                    let name = self.realm.native_meta.get(idx).map(|m| m.1).unwrap_or("");
                    let label = if name.is_empty() {
                        alloc::format!("host#{idx}")
                    } else {
                        alloc::string::String::from(name)
                    };
                    (label, *us, *cnt)
                })
                .collect();
            top.sort_by(|a, b| b.1.cmp(&a.1));
            top.truncate(20);
            (self.total_ops, self.steps, top)
        }
        #[cfg(not(feature = "std"))]
        (0, self.steps, alloc::vec::Vec::new())
    }

    pub fn make_type_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.type_error_proto;
        self.make_named_error("TypeError", msg, proto)
    }

    pub fn make_range_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.range_error_proto;
        self.make_named_error("RangeError", msg, proto)
    }

    pub fn make_reference_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.reference_error_proto;
        self.make_named_error("ReferenceError", msg, proto)
    }

    pub fn make_syntax_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.syntax_error_proto;
        self.make_named_error("SyntaxError", msg, proto)
    }

    pub fn make_uri_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.uri_error_proto;
        self.make_named_error("URIError", msg, proto)
    }

    pub fn make_eval_error(&mut self, msg: &str) -> Value {
        let proto = self.realm.eval_error_proto;
        self.make_named_error("EvalError", msg, proto)
    }

    fn rel_cmp(&mut self, va: Value, vb: Value) -> Result<Option<core::cmp::Ordering>, Value> {
        let pa = if va.is_object() { self.to_primitive(va, false)? } else { va };
        let pb = if vb.is_object() { self.to_primitive(vb, false)? } else { vb };
        if let (Some(sa), Some(sb)) = (pa.as_string(), pb.as_string()) {
            return Ok(Some(sa.to_rust_string().encode_utf16().cmp(sb.to_rust_string().encode_utf16())));
        }
        if let (Some(ba), Some(bb)) = (pa.as_bigint(), pb.as_bigint()) {
            return Ok(Some(ba.0.cmp(&bb.0)));
        }
        if let Some(ba) = pa.as_bigint() {
            if let Some(sb) = pb.as_string() {
                let s = sb.to_rust_string();
                let Some(bb) = crate::bigint::BigIntVal::parse_js_string(&s) else {
                    return Ok(None);
                };
                return Ok(Some(ba.0.cmp(&bb)));
            }
            if pb.is_symbol() {
                return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
            }
            let nb = self.to_number(pb);
            return Ok(ba.0.cmp_f64(nb));
        }
        if let Some(bb) = pb.as_bigint() {
            if let Some(sa) = pa.as_string() {
                let s = sa.to_rust_string();
                let Some(ba) = crate::bigint::BigIntVal::parse_js_string(&s) else {
                    return Ok(None);
                };
                return Ok(Some(ba.cmp(&bb.0)));
            }
            if pa.is_symbol() {
                return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
            }
            let na = self.to_number(pa);
            return Ok(bb.0.cmp_f64(na).map(|o| o.reverse()));
        }
        if pa.is_symbol() || pb.is_symbol() {
            return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
        }
        let na = self.to_number(pa);
        let nb = self.to_number(pb);
        if na.is_nan() || nb.is_nan() {
            return Ok(None);
        }
        Ok(na.partial_cmp(&nb))
    }

    pub fn to_primitive(&mut self, v: Value, prefer_string: bool) -> Result<Value, Value> {
        self.to_primitive_hint(v, if prefer_string { "string" } else { "number" })
    }

    pub fn to_primitive_hint(&mut self, v: Value, hint: &str) -> Result<Value, Value> {
        let Some(obj) = v.as_object() else {
            return Ok(v);
        };
        if matches!(obj.kind, ObjectKind::Proxy { .. }) {
            let exotic = self.get_by_val(v, self.realm.sym_to_primitive)?;
            if !exotic.is_nullish() {
                let hint_v = JsString::from_str_alloc(&mut self.heap, hint).as_value();
                let res = self.call_value(exotic, v, &[hint_v])?;
                if res.is_object() {
                    return Err(self.make_type_error("Cannot convert object to primitive value"));
                }
                return Ok(res);
            }
        } else if let Some(sid) = self.realm.sym_to_primitive.as_symbol() {
            let acc_atom = self
                .realm
                .symbol_descriptions
                .get(&sid)
                .map(|d| self.realm.atoms.intern(&alloc::format!("Symbol({d})")));
            let mut cur = Some(obj);
            while let Some(o) = cur {
                if let Some(aa) = acc_atom
                    && let Some(&(getter, _)) = o.accessors.get(&aa)
                {
                    if !getter.is_undefined() {
                        let exotic = self.call_value(getter, v, &[])?;
                        if !exotic.is_nullish() {
                            let hint_v = JsString::from_str_alloc(&mut self.heap, hint).as_value();
                            let res = self.call_value(exotic, v, &[hint_v])?;
                            if res.is_object() {
                                return Err(self.make_type_error("Cannot convert object to primitive value"));
                            }
                            return Ok(res);
                        }
                    }
                    break;
                }
                if let Some(&exotic) = o.symbol_props.get(&sid) {
                    if !exotic.is_nullish() {
                        let hint_v = JsString::from_str_alloc(&mut self.heap, hint).as_value();
                        let res = self.call_value(exotic, v, &[hint_v])?;
                        if res.is_object() {
                            return Err(self.make_type_error("Cannot convert object to primitive value"));
                        }
                        return Ok(res);
                    }
                    break;
                }
                cur = o.prototype;
            }
        }
        let order = if hint == "string" {
            ["toString", "valueOf"]
        } else {
            ["valueOf", "toString"]
        };
        for m in order {
            let atom = self.realm.atoms.intern(m);
            let f_opt = if matches!(obj.kind, ObjectKind::Proxy { .. }) {
                Some(self.get_prop_by_atom(v, atom)?)
            } else {
                let mut found = None;
                let mut cur = Some(obj);
                while let Some(o) = cur {
                    if let Some(&(getter, _)) = o.accessors.get(&atom) {
                        if !getter.is_undefined() {
                            found = Some(self.call_value(getter, v, &[])?);
                        }
                        break;
                    }
                    if let Some((slot, _)) = self.realm.shapes.lookup(o.shape, atom) {
                        found = Some(o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
                        break;
                    }
                    cur = o.prototype;
                }
                found
            };
            if let Some(f) = f_opt
                && crate::builtins::is_callable(f)
            {
                let res = self.call_value(f, v, &[])?;
                if !res.is_object() {
                    return Ok(res);
                }
            }
        }
        Err(self.make_type_error("Cannot convert object to primitive value"))
    }

    pub fn to_number(&self, v: Value) -> f64 {
        if let Some(n) = v.as_f64() {
            return n;
        }
        if v.is_null() || v.as_bool() == Some(false) {
            return 0.0;
        }
        if v.as_bool() == Some(true) {
            return 1.0;
        }
        if let Some(s) = v.as_string() {
            let rust = s.to_rust_string();
            let trimmed = rust.trim();
            if trimmed.is_empty() {
                return 0.0;
            }
            if trimmed == "Infinity" || trimmed == "+Infinity" {
                return f64::INFINITY;
            }
            if trimmed == "-Infinity" {
                return f64::NEG_INFINITY;
            }
            if trimmed.eq_ignore_ascii_case("inf") || trimmed.eq_ignore_ascii_case("infinity") || trimmed.eq_ignore_ascii_case("+inf") || trimmed.eq_ignore_ascii_case("-inf") {
                return f64::NAN;
            }
            if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
                if hex.is_empty() { return f64::NAN; }
                return u128::from_str_radix(hex, 16).map_or(f64::NAN, |n| n as f64);
            }
            if let Some(bin) = trimmed.strip_prefix("0b").or_else(|| trimmed.strip_prefix("0B")) {
                if bin.is_empty() { return f64::NAN; }
                return u128::from_str_radix(bin, 2).map_or(f64::NAN, |n| n as f64);
            }
            if let Some(oct) = trimmed.strip_prefix("0o").or_else(|| trimmed.strip_prefix("0O")) {
                if oct.is_empty() { return f64::NAN; }
                return u128::from_str_radix(oct, 8).map_or(f64::NAN, |n| n as f64);
            }
            return trimmed.parse::<f64>().unwrap_or(f64::NAN);
        }
        f64::NAN
    }

    pub fn to_i32(&self, v: Value) -> i32 {
        if let Some(i) = v.as_i32() {
            return i;
        }
        let n = self.to_number(v);
        if !n.is_finite() || n == 0.0 {
            return 0;
        }
        (libm::trunc(n) as i64) as i32
    }

    pub fn to_number_mut(&mut self, v: Value) -> Result<f64, Value> {
        if v.as_symbol().is_some() {
            return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
        }
        if v.is_bigint() {
            return Err(self.make_type_error("Cannot convert a BigInt value to a number"));
        }
        if v.is_object() {
            let prim = self.to_primitive(v, false)?;
            if prim.as_symbol().is_some() {
                return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
            }
            if prim.is_bigint() {
                return Err(self.make_type_error("Cannot convert a BigInt value to a number"));
            }
            return Ok(self.to_number(prim));
        }
        Ok(self.to_number(v))
    }

    pub fn to_i32_mut(&mut self, v: Value) -> Result<i32, Value> {
        if let Some(i) = v.as_i32() {
            return Ok(i);
        }
        let n = self.to_number_mut(v)?;
        if !n.is_finite() || n == 0.0 {
            return Ok(0);
        }
        let int = libm::trunc(n);
        let m = int % 4294967296.0;
        let u = if m < 0.0 { m + 4294967296.0 } else { m };
        Ok((u as u32) as i32)
    }

    pub fn to_js_string(&mut self, v: Value) -> GcPtr<JsString> {
        if let Some(s) = v.as_string() {
            return s;
        }
        if let Some(i) = v.as_i32() {
            let mut buf = [0u8; 16];
            let s = fmt_i32_ascii(i, &mut buf);
            return self.heap.alloc(
                GcKind::String,
                JsString::new(crate::string::JsStringData::Latin1(s.to_vec())),
            );
        }
        if let Some(bi) = v.as_bigint() {
            let s = bi.0.to_str_radix(10);
            return JsString::from_str_alloc(&mut self.heap, &s);
        }
        let formatted = self.format_value(v);
        JsString::from_str_alloc(&mut self.heap, &formatted)
    }

    pub fn format_value(&self, v: Value) -> String {
        if v.is_undefined() {
            return "undefined".to_string();
        }
        if v.is_null() {
            return "null".to_string();
        }
        if let Some(b) = v.as_bool() {
            return if b { "true" } else { "false" }.to_string();
        }
        if let Some(i) = v.as_i32() {
            return format!("{i}");
        }
        if let Some(f) = v.as_f64() {
            if f.is_nan() {
                return "NaN".to_string();
            }
            if f.is_infinite() {
                return if f.is_sign_positive() {
                    "Infinity"
                } else {
                    "-Infinity"
                }
                .to_string();
            }
            if f == 0.0 {
                return "0".to_string();
            }
            let abs = f.abs();
            if abs < 1e-6 || abs >= 1e21 {
                let s = format!("{f:e}");
                if let Some(pos) = s.find('e') {
                    let (mant, exp) = s.split_at(pos + 1);
                    if !exp.starts_with('-') && !exp.starts_with('+') {
                        return format!("{mant}+{exp}");
                    }
                }
                return s;
            }
            return format!("{f}");
        }
        if let Some(s) = v.as_string() {
            return s.to_rust_string();
        }
        if let Some(bi) = v.as_bigint() {
            return format!("{}n", bi.0.to_str_radix(10));
        }
        if let Some(sid) = v.as_symbol() {
            let desc = self
                .realm
                .symbol_descriptions
                .get(&sid)
                .map(String::as_str)
                .unwrap_or("");
            return format!("Symbol({desc})");
        }
        if let Some(obj) = v.as_object() {
            match obj.kind {
                ObjectKind::Array => {
                    let parts: Vec<String> = obj
                        .elements
                        .iter()
                        .map(|&e| {
                            if e.is_nullish() {
                                String::new()
                            } else {
                                self.format_value(e)
                            }
                        })
                        .collect();
                    return parts.join(",");
                }
                ObjectKind::Function(_) | ObjectKind::Native(_) | ObjectKind::BoundFunction { .. } => {
                    return "[Function]".to_string();
                }
                ObjectKind::Error => {
                    let name_id = self.realm.atoms.get_id("name");
                    let msg_id = self.realm.atoms.get_id("message");
                    let name = name_id
                        .and_then(|id| self.realm.get_prop_on(obj, id))
                        .map(|val| self.format_value(val))
                        .unwrap_or_else(|| "Error".to_string());
                    let msg = msg_id
                        .and_then(|id| self.realm.get_prop_on(obj, id))
                        .map(|val| self.format_value(val))
                        .unwrap_or_default();
                    if msg.is_empty() {
                        return name;
                    }
                    return format!("{name}: {msg}");
                }
                ObjectKind::Promise(_) => return "[object Promise]".to_string(),
                ObjectKind::Map(_) => return "[object Map]".to_string(),
                ObjectKind::Set(_) => return "[object Set]".to_string(),
                ObjectKind::WeakMap(_) => return "[object WeakMap]".to_string(),
                ObjectKind::WeakSet(_) => return "[object WeakSet]".to_string(),
                ObjectKind::RegExp(id) => {
                    if let Some(re) = self.realm.regexps.get(id as usize) {
                        return format!("/{}/{}", re.pattern, re.flags);
                    }
                    return "/(?:)/".to_string();
                }
                ObjectKind::Date(ms) => return format!("Date({ms})"),
                ObjectKind::Proxy { target, .. } => return self.format_value(target),
                ObjectKind::ArrayBuffer(_) => return "[object ArrayBuffer]".to_string(),
                ObjectKind::DataView { .. } => return "[object DataView]".to_string(),
                ObjectKind::TypedArray { kind, .. } => return format!("[object {}]", kind.name()),
                ObjectKind::HostData(_) => return "[object HostData]".to_string(),
                ObjectKind::WeakRef(_) => return "[object WeakRef]".to_string(),
                ObjectKind::Generator(_) => return "[object Generator]".to_string(),
                ObjectKind::Ordinary => return "[object Object]".to_string(),
            }
        }
        "undefined".to_string()
    }

    pub(crate) fn typeof_str(&self, v: Value) -> &'static str {
        if v.is_undefined() {
            "undefined"
        } else if v.is_null() {
            "object"
        } else if v.as_bool().is_some() {
            "boolean"
        } else if v.is_number() {
            "number"
        } else if v.is_string() {
            "string"
        } else if v.is_bigint() {
            "bigint"
        } else if v.as_symbol().is_some() {
            "symbol"
        } else if let Some(obj) = v.as_object() {
            match obj.kind {
                ObjectKind::Function(_)
                | ObjectKind::Native(_)
                | ObjectKind::BoundFunction { .. } => "function",
                ObjectKind::Proxy { target, .. } => {
                    return self.typeof_str(target);
                }
                _ => "object",
            }
        } else {
            "undefined"
        }
    }

    pub fn strict_eq(&self, a: Value, b: Value) -> bool {
        if a.raw_bits() == b.raw_bits() {
            if let Some(f) = a.as_f64() {
                return !f.is_nan();
            }
            return true;
        }
        if let (Some(na), Some(nb)) = (a.as_f64(), b.as_f64()) {
            return na == nb;
        }
        if let (Some(sa), Some(sb)) = (a.as_string(), b.as_string()) {
            return sa.to_rust_string() == sb.to_rust_string();
        }
        if let (Some(ba), Some(bb)) = (a.as_bigint(), b.as_bigint()) {
            return ba.0 == bb.0;
        }
        false
    }

    fn abstract_eq(&mut self, mut a: Value, mut b: Value) -> Result<bool, Value> {
        loop {
            if a.is_nullish() && b.is_nullish() {
                return Ok(true);
            }
            if a.is_nullish() || b.is_nullish() {
                return Ok(false);
            }
            if (a.is_number() && b.is_number())
                || (a.is_string() && b.is_string())
                || (a.is_bool() && b.is_bool())
                || (a.is_bigint() && b.is_bigint())
                || (a.as_symbol().is_some() && b.as_symbol().is_some())
                || (a.is_object() && b.is_object())
            {
                return Ok(self.strict_eq(a, b));
            }
            if a.is_number() && b.is_string() {
                return Ok(self.to_number(a) == self.to_number(b));
            }
            if a.is_string() && b.is_number() {
                return Ok(self.to_number(a) == self.to_number(b));
            }
            if let (Some(ba), Some(sb)) = (a.as_bigint(), b.as_string()) {
                let s = sb.to_rust_string();
                return Ok(crate::bigint::BigIntVal::parse_js_string(&s).is_some_and(|n| n == ba.0));
            }
            if let (Some(sa), Some(bb)) = (a.as_string(), b.as_bigint()) {
                let s = sa.to_rust_string();
                return Ok(crate::bigint::BigIntVal::parse_js_string(&s).is_some_and(|n| n == bb.0));
            }
            if let Some(ab) = a.as_bool() {
                a = Value::from_f64(if ab { 1.0 } else { 0.0 });
                continue;
            }
            if let Some(bb) = b.as_bool() {
                b = Value::from_f64(if bb { 1.0 } else { 0.0 });
                continue;
            }
            if (a.is_string() || a.is_number() || a.is_bigint() || a.as_symbol().is_some())
                && b.is_object()
            {
                b = self.to_primitive(b, false)?;
                continue;
            }
            if a.is_object()
                && (b.is_string() || b.is_number() || b.is_bigint() || b.as_symbol().is_some())
            {
                a = self.to_primitive(a, false)?;
                continue;
            }
            if let (Some(ba), Some(fb)) = (a.as_bigint(), b.as_f64().or_else(|| b.as_i32().map(|i| i as f64))) {
                return Ok(ba.0.cmp_f64(fb) == Some(core::cmp::Ordering::Equal));
            }
            if let (Some(fa), Some(bb)) = (a.as_f64().or_else(|| a.as_i32().map(|i| i as f64)), b.as_bigint()) {
                return Ok(bb.0.cmp_f64(fa) == Some(core::cmp::Ordering::Equal));
            }
            return Ok(false);
        }
    }
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}

fn builtin_iter_next(vm: &mut Vm, this: Value, _args: &[Value]) -> Result<Value, Value> {
    let Some(obj) = this.as_object() else {
        return Err(vm.make_type_error("Iterator.next called on non-object"));
    };
    let idx_atom = vm.realm.atoms.intern("__idx");
    let idx = vm
        .realm
        .get_prop_on(obj, idx_atom)
        .and_then(|v| v.as_i32())
        .unwrap_or(0) as usize;
    let res = vm.heap.alloc(
        GcKind::Object,
        JsObject::new(
            vm.realm.shapes.root(),
            Some(vm.realm.object_proto),
            ObjectKind::Ordinary,
        ),
    );
    if idx < obj.elements.len() {
        let val = obj.elements[idx];
        vm.realm.set_prop_on(obj, "__idx", Value::from_i32((idx + 1) as i32));
        vm.realm.set_prop_on(res, "value", val);
        vm.realm.set_prop_on(res, "done", Value::FALSE);
    } else {
        vm.realm.set_prop_on(res, "value", Value::UNDEFINED);
        vm.realm.set_prop_on(res, "done", Value::TRUE);
    }
    Ok(res.as_value())
}

impl Vm {
    #[inline]
    pub fn scope<R>(&mut self, f: impl FnOnce(&mut RootScope<'_>) -> R) -> R {
        let base_len = self.temp_roots.len();
        let mut s = RootScope { vm: self, base_len };
        f(&mut s)
    }

    pub(crate) fn push_gc_root(&mut self, v: Value) {
        self.temp_roots.push(v);
    }

    pub(crate) fn pop_gc_root(&mut self) {
        self.temp_roots.pop();
    }

    pub(crate) fn current_module_url(&self) -> Option<String> {
        self.jit_closures
            .iter()
            .rev()
            .find_map(|c| c.code.module_url.clone())
            .or_else(|| {
                self.frames
                    .iter()
                    .rev()
                    .find_map(|f| f.closure.code.module_url.clone())
            })
    }

    #[inline(never)]
    #[cold]
    fn op_get_global_slow(
        &mut self,
        frame_idx: usize,
        mut code_mut: GcPtr<CodeBlock>,
        name: crate::string::AtomId,
        ic: u16,
    ) -> Result<Value, Value> {
        if !self.with_stack.is_empty() {
            for i in (0..self.with_stack.len()).rev() {
                if self.with_stack[i].0 != frame_idx {
                    continue;
                }
                let wobj = self.with_stack[i].1;
                let ks = self.realm.atoms.get(name).to_string();
                let kv = JsString::from_str_alloc(&mut self.heap, &ks).as_value();
                if self.has_prop_val(wobj, kv)? {
                    return self.get_prop_by_atom(wobj.as_value(), name);
                }
            }
        }
        let g = self.realm.global;
        if !g.accessors.is_empty()
            && let Some((getter, _setter)) = g.accessors.get(&name).copied()
        {
            return if !getter.is_undefined() {
                self.call_value(getter, g.as_value(), &[])
            } else {
                Ok(Value::UNDEFINED)
            };
        }
        let ic_idx = ic as usize;
        if ic_idx < code_mut.feedback.len()
            && let FeedbackSlot::Monomorphic { shape, slot } = code_mut.feedback[ic_idx]
            && g.shape == shape
        {
            let val = g.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
            if !val.is_tdz() {
                return Ok(val);
            }
        }
        let val = if let Some((slot, _)) = self.realm.shapes.lookup(g.shape, name) {
            if ic_idx < code_mut.feedback.len() {
                code_mut.feedback[ic_idx] = FeedbackSlot::Monomorphic {
                    shape: g.shape,
                    slot,
                };
            }
            g.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED)
        } else if let Some(v) = self.realm.get_prop_on(g, name) {
            v
        } else {
            let n = self.realm.atoms.get(name).to_string();
            return Err(self.make_reference_error(&format!("{n} is not defined")));
        };
        if val.is_tdz() {
            return Err(self.make_reference_error("Cannot access variable before initialization"));
        }
        Ok(val)
    }

    #[inline(never)]
    fn op_update_local_slow(
        &mut self,
        base: usize,
        reg: u16,
        delta: i8,
        is_prefix: bool,
    ) -> Result<Value, Value> {
        let cur = self.regs[base + reg as usize];
        let p = if cur.is_object() {
            self.to_primitive(cur, false)?
        } else {
            cur
        };
        if p.is_symbol() {
            return Err(self.make_type_error("Cannot convert a Symbol value to a number"));
        }
        if let Some(bi) = p.as_bigint() {
            let next_val = bi.0.add(&crate::bigint::BigIntVal::from_i64(delta as i64));
            let next_bi = self
                .heap
                .alloc(GcKind::BigInt, JsBigInt(next_val))
                .as_value();
            self.regs[base + reg as usize] = next_bi;
            return Ok(if is_prefix { next_bi } else { p });
        }
        let n = self.to_number(p);
        let old_num = Value::from_f64(n);
        let next_num = Value::from_f64(n + delta as f64);
        self.regs[base + reg as usize] = next_num;
        Ok(if is_prefix { next_num } else { old_num })
    }

    #[inline(never)]
    fn op_add_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if let Some(sa) = va.as_string()
            && let Some(ib) = vb.as_i32()
            && let Some(ab) = sa.as_latin1()
        {
            let mut buf = [0u8; 16];
            let ib_bytes = fmt_i32_ascii(ib, &mut buf);
            let mut out = Vec::with_capacity(ab.len() + ib_bytes.len());
            out.extend_from_slice(ab);
            out.extend_from_slice(ib_bytes);
            return Ok(self
                .heap
                .alloc(
                    GcKind::String,
                    JsString::new(crate::string::JsStringData::Latin1(out)),
                )
                .as_value());
        }
        if let (Some(fa), Some(fb)) = (va.as_f64(), vb.as_f64()) {
            return Ok(Value::from_f64(fa + fb));
        }
        if let (Some(fa), Some(ib)) = (va.as_f64(), vb.as_i32()) {
            return Ok(Value::from_f64(fa + ib as f64));
        }
        if let (Some(ia), Some(fb)) = (va.as_i32(), vb.as_f64()) {
            return Ok(Value::from_f64(ia as f64 + fb));
        }
        if va.is_object() {
            let pref_str = va.as_object().is_some_and(|o| matches!(o.kind, ObjectKind::Date(_)));
            va = self.to_primitive(va, pref_str)?;
        }
        if vb.is_object() {
            let pref_str = vb.as_object().is_some_and(|o| matches!(o.kind, ObjectKind::Date(_)));
            vb = self.to_primitive(vb, pref_str)?;
        }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let bi = self.heap.alloc(GcKind::BigInt, JsBigInt(ba.0.add(&bb.0)));
            Ok(bi.as_value())
        } else if va.is_string() || vb.is_string() {
            if va.is_symbol() || vb.is_symbol() {
                return Err(self.make_type_error("Cannot convert a Symbol value to a string"));
            }
            let sa = self.to_js_string(va);
            let sb = self.to_js_string(vb);
            Ok(JsString::concat_rope(&mut self.heap, sa, sb).as_value())
        } else if va.is_symbol() || vb.is_symbol() {
            Err(self.make_type_error("Cannot convert a Symbol value to a number"))
        } else if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            Err(self.make_type_error("Cannot mix BigInt and other types"))
        } else {
            let fa = self.to_number(va);
            let fb = self.to_number(vb);
            Ok(Value::from_f64(fa + fb))
        }
    }

    #[inline(never)]
    pub(crate) fn op_bitor_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let out = ba.0.bitor(&bb.0);
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("Cannot mix BigInt and other types"));
        }
        if let (Some(fa), Some(ib)) = (va.as_f64(), vb.as_i32())
            && fa.is_finite()
            && fa.abs() < 9_007_199_254_740_992.0
        {
            return Ok(Value::from_i32(((fa as i64) as i32) | ib));
        }
        let lhs = self.to_i32_mut(va)?;
        let rhs = self.to_i32_mut(vb)?;
        Ok(Value::from_i32(lhs | rhs))
    }

    #[inline(never)]
    pub(crate) fn op_bitand_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let out = ba.0.bitand(&bb.0);
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("Cannot mix BigInt and other types"));
        }
        let lhs = self.to_i32_mut(va)?;
        let rhs = self.to_i32_mut(vb)?;
        Ok(Value::from_i32(lhs & rhs))
    }

    #[inline(never)]
    pub(crate) fn op_bitxor_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let out = ba.0.bitxor(&bb.0);
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("Cannot mix BigInt and other types"));
        }
        let lhs = self.to_i32_mut(va)?;
        let rhs = self.to_i32_mut(vb)?;
        Ok(Value::from_i32(lhs ^ rhs))
    }

    #[inline(never)]
    pub(crate) fn op_shl_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let out = ba.0.shl(&bb.0).map_err(|m| self.make_range_error(m))?;
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("Cannot mix BigInt and other types"));
        }
        let lhs = self.to_i32_mut(va)?;
        let rhs = (self.to_i32_mut(vb)? as u32) & 0x1F;
        Ok(Value::from_i32(lhs.wrapping_shl(rhs)))
    }

    #[inline(never)]
    pub(crate) fn op_shr_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if let (Some(ba), Some(bb)) = (va.as_bigint(), vb.as_bigint()) {
            let out = ba.0.shr(&bb.0).map_err(|m| self.make_range_error(m))?;
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("Cannot mix BigInt and other types"));
        }
        let lhs = self.to_i32_mut(va)?;
        let rhs = (self.to_i32_mut(vb)? as u32) & 0x1F;
        Ok(Value::from_i32(lhs.wrapping_shr(rhs)))
    }

    #[inline(never)]
    pub(crate) fn op_ushr_slow(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() { va = self.to_primitive(va, false)?; }
        if vb.is_object() { vb = self.to_primitive(vb, false)?; }
        if va.as_bigint().is_some() || vb.as_bigint().is_some() {
            return Err(self.make_type_error("BigInts have no unsigned right shift, use >> instead"));
        }
        let lhs = self.to_i32_mut(va)? as u32;
        let rhs = (self.to_i32_mut(vb)? as u32) & 0x1F;
        let res = lhs.wrapping_shr(rhs);
        if res <= i32::MAX as u32 {
            Ok(Value::from_i32(res as i32))
        } else {
            Ok(Value::from_f64(res as f64))
        }
    }

    #[inline(never)]
    pub(crate) fn op_bitnot_slow(&mut self, mut v: Value) -> Result<Value, Value> {
        if v.is_object() { v = self.to_primitive(v, false)?; }
        if let Some(bi) = v.as_bigint() {
            let out = bi.0.bitnot();
            return Ok(self.heap.alloc(GcKind::BigInt, JsBigInt(out)).as_value());
        }
        let i = self.to_i32_mut(v)?;
        Ok(Value::from_i32(!i))
    }

    pub(crate) fn check_limits_and_gc(&mut self) -> Result<(), Value> {
        if self.limits.max_steps > 0 && self.steps >= self.limits.max_steps {
            return Err(self.make_range_error("Execution step limit exceeded"));
        }
        if self.limits.interrupt.load(Ordering::Relaxed) {
            return Err(self.make_error("Execution interrupted"));
        }
        #[cfg(feature = "std")]
        if self.limits.max_wall_ms > 0
            && (self.steps & 16383) == 0
            && let Some(t0) = self.eval_start
            && (t0.elapsed().as_millis() as u64) >= self.limits.max_wall_ms
        {
            let loc = self.frames.last().map(|f| {
                let pc = f.pc.saturating_sub(1);
                let ln = f.closure.code.line_table.get(pc).copied().unwrap_or(0);
                format!(" in '{}' pc={} line={}", f.closure.code.name, pc, ln)
            }).unwrap_or_default();
            #[cfg(feature = "std")]
            if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                let stack: Vec<String> = self.frames.iter().rev().take(8).map(|f| {
                    let fpc = f.pc.saturating_sub(1);
                    let fln = f.closure.code.line_table.get(fpc).copied().unwrap_or(0);
                    let sn: String = f.closure.code.source.as_deref().unwrap_or("").chars().take(80).collect();
                    format!("{}:{}:{}({sn:?})", f.closure.code.name, fln, fpc)
                }).collect();
                let (_, p50, p95, max) = self.heap.pause_histogram();
                std::eprintln!("[WALL_LIMIT] steps={} gc={} (p50={}us p95={}us max={}us) mat={} ({}ms) live={} stack={stack:?}", self.steps, self.heap.collections(), p50, p95, max, self.mat_count, self.mat_us / 1000, self.heap.live_count());
            }
            return Err(self.make_range_error(&format!("Execution time limit exceeded{loc}")));
        }
        if self.heap.should_collect() {
            self.collect_gc();
        }
        if self.limits.max_heap_bytes > 0 && self.heap.approx_bytes > self.limits.max_heap_bytes {
            self.collect_gc();
            if self.heap.approx_bytes > self.limits.max_heap_bytes {
                #[cfg(feature = "std")]
                if std::env::var_os("AERO_DEBUG_TRACE").is_some() {
                    let stack: Vec<String> = self.frames.iter().rev().take(12).map(|f| {
                        let fpc = f.pc.saturating_sub(1);
                        let fln = f.closure.code.line_table.get(fpc).copied().unwrap_or(0);
                        let sn: String = f.closure.code.source.as_deref().unwrap_or("").chars().take(80).collect();
                        format!("{}:{}:{}({sn:?})", f.closure.code.name, fln, fpc)
                    }).collect();
                    std::eprintln!(
                        "[OOM_TRACE] approx_bytes={} live={} roots={} gc={} stack={stack:?}",
                        self.heap.approx_bytes,
                        self.heap.live_count(),
                        self.heap.roots.len(),
                        self.heap.collections()
                    );
                }
                return Err(self.make_range_error("Out of memory: heap limit exceeded"));
            }
        }
        Ok(())
    }

    pub(crate) fn materialize_lazy_code(&mut self, mut code: GcPtr<CodeBlock>) -> Result<(), Value> {
        if !code.lazy {
            return Ok(());
        }
        #[cfg(feature = "std")]
        let mat_t0 = std::time::Instant::now();
        let raw_src = code.source.as_deref().unwrap_or("");
        let full_src;
        let src = if code.is_strict {
            full_src = format!("\"use strict\";\n{raw_src}");
            full_src.as_str()
        } else {
            raw_src
        };
        let ast = crate::parser::parse_program(src)
            .map_err(|e| self.make_syntax_error(&e))?;
        let program_cb = {
            let mut ctx = crate::compiler::CompileCtx {
                heap: &mut self.heap,
                atoms: &mut self.realm.atoms,
            };
            crate::compiler::compile_program(&ast, &mut ctx)
                .map_err(|e| self.make_syntax_error(&e))?
        };
        if let Some(tmpl) = program_cb.nested_fns.first() {
            code.arity = tmpl.arity;
            code.max_regs = tmpl.max_regs;
            code.ops = tmpl.ops.clone();
            code.consts = tmpl.consts.clone();
            code.upvalues = tmpl.upvalues.clone();
            code.nested_fns = tmpl.nested_fns.clone();
            code.feedback = vec![FeedbackSlot::Uninitialized; tmpl.ic_count as usize];
            code.line_table = tmpl.line_table.clone();
            code.col_table = tmpl.col_table.clone();
        }
        code.lazy = false;
        #[cfg(feature = "std")]
        {
            self.mat_us = self.mat_us.saturating_add(mat_t0.elapsed().as_micros() as u64);
            self.mat_count += 1;
        }
        Ok(())
    }
}

#[cfg(feature = "jit")]
impl Vm {
    pub(crate) fn jit_get_global(&mut self, name_id: u32) -> Result<Value, Value> {
        let name = crate::string::AtomId(name_id);
        let mut cur = Some(self.realm.global);
        while let Some(o) = cur {
            if let Some(&(getter, _)) = o.accessors.get(&name) {
                if getter.is_undefined() {
                    return Ok(Value::UNDEFINED);
                }
                return self.call_value(getter, self.realm.global.as_value(), &[]);
            }
            if let Some((slot, _)) = self.realm.shapes.lookup(o.shape, name) {
                let v = o.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED);
                if v.is_tdz() {
                    return Err(self.make_reference_error("Cannot access variable before initialization"));
                }
                return Ok(v);
            }
            cur = o.prototype;
        }
        let msg = format!("{} is not defined", self.realm.atoms.get(name));
        Err(self.make_reference_error(&msg))
    }

    pub(crate) fn jit_set_global(
        &mut self,
        val: Value,
        name_id: u32,
        is_strict: bool,
    ) -> Result<(), Value> {
        let name = crate::string::AtomId(name_id);
        if is_strict && self.realm.get_prop_on(self.realm.global, name).is_none() {
            let msg = format!("{} is not defined", self.realm.atoms.get(name));
            return Err(self.make_reference_error(&msg));
        }
        self.set_prop_by_atom(self.realm.global, name, val, None, None)
    }

    pub(crate) fn jit_add(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
            && let Some(sum) = ia.checked_add(ib)
        {
            return Ok(Value::from_i32(sum));
        }
        if va.is_object() {
            let pref = va
                .as_object()
                .is_some_and(|o| matches!(o.kind, ObjectKind::Date(_)));
            va = self.to_primitive(va, pref)?;
        }
        if vb.is_object() {
            let pref = vb
                .as_object()
                .is_some_and(|o| matches!(o.kind, ObjectKind::Date(_)));
            vb = self.to_primitive(vb, pref)?;
        }
        if va.is_string() || vb.is_string() {
            if va.is_symbol() || vb.is_symbol() {
                return Err(self.make_type_error("Cannot convert a Symbol value to a string"));
            }
            let sa = self.to_js_string(va);
            let sb = self.to_js_string(vb);
            return Ok(JsString::concat_rope(&mut self.heap, sa, sb).as_value());
        }
        Ok(Value::from_f64(self.to_number(va) + self.to_number(vb)))
    }

    pub(crate) fn jit_sub(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
            && let Some(d) = ia.checked_sub(ib)
        {
            return Ok(Value::from_i32(d));
        }
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        if vb.is_object() {
            vb = self.to_primitive_hint(vb, "number")?;
        }
        Ok(Value::from_f64(self.to_number(va) - self.to_number(vb)))
    }

    pub(crate) fn jit_mul(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
            && (ia != 0 && ib != 0)
            && let Some(p) = ia.checked_mul(ib)
        {
            return Ok(Value::from_i32(p));
        }
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        if vb.is_object() {
            vb = self.to_primitive_hint(vb, "number")?;
        }
        Ok(Value::from_f64(self.to_number(va) * self.to_number(vb)))
    }

    pub(crate) fn jit_div(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        if vb.is_object() {
            vb = self.to_primitive_hint(vb, "number")?;
        }
        Ok(Value::from_f64(self.to_number(va) / self.to_number(vb)))
    }

    pub(crate) fn jit_mod(&mut self, mut va: Value, mut vb: Value) -> Result<Value, Value> {
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        if vb.is_object() {
            vb = self.to_primitive_hint(vb, "number")?;
        }
        Ok(Value::from_f64(self.to_number(va) % self.to_number(vb)))
    }

    pub(crate) fn jit_cmp_num(&mut self, mut va: Value, mut vb: Value, op: u8) -> Result<Value, Value> {
        if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
            let b = match op {
                0 => ia < ib,
                1 => ia <= ib,
                2 => ia > ib,
                _ => ia >= ib,
            };
            return Ok(Value::from_bool(b));
        }
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        if vb.is_object() {
            vb = self.to_primitive_hint(vb, "number")?;
        }
        let na = self.to_number(va);
        let nb = self.to_number(vb);
        let b = match op {
            0 => na < nb,
            1 => na <= nb,
            2 => na > nb,
            _ => na >= nb,
        };
        Ok(Value::from_bool(b))
    }

    pub(crate) fn jit_eq(&mut self, va: Value, vb: Value) -> Result<Value, Value> {
        Ok(Value::from_bool(self.abstract_eq(va, vb)?))
    }

    pub(crate) fn jit_neg(&mut self, mut va: Value) -> Result<Value, Value> {
        if let Some(ia) = va.as_i32()
            && ia != 0
            && let Some(n) = ia.checked_neg()
        {
            return Ok(Value::from_i32(n));
        }
        if va.is_object() {
            va = self.to_primitive_hint(va, "number")?;
        }
        Ok(Value::from_f64(-self.to_number(va)))
    }

    pub(crate) fn jit_new_obj(&mut self) -> Value {
        self.heap
            .alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
                    ObjectKind::Ordinary,
                ),
            )
            .as_value()
    }

    pub(crate) fn jit_new_arr(&mut self, elems: &[Value]) -> Value {
        let mut obj = JsObject::new(
            self.realm.shapes.root(),
            Some(self.realm.array_proto),
            ObjectKind::Array,
        );
        obj.elements = elems.to_vec();
        self.heap.alloc(GcKind::Object, obj).as_value()
    }

    pub(crate) fn jit_set_by_id(
        &mut self,
        obj: Value,
        name_id: u32,
        val: Value,
        code: GcPtr<CodeBlock>,
        ic: u16,
    ) -> Result<(), Value> {
        let Some(obj_ptr) = obj.as_object() else {
            return Err(self.make_type_error("Cannot set property on non-object"));
        };
        self.set_prop_by_atom(obj_ptr, crate::string::AtomId(name_id), val, Some(code), Some(ic))
    }

    pub(crate) fn jit_closure(&mut self, code: GcPtr<CodeBlock>, fn_idx: u16) -> Value {
        let tmpl = &code.nested_fns[fn_idx as usize];
        let fn_code = self.heap.alloc(
            GcKind::CodeBlock,
            CodeBlock {
                name: tmpl.name.clone(),
                arity: tmpl.arity,
                fn_length: tmpl.fn_length,
                max_regs: tmpl.max_regs,
                is_async: tmpl.is_async,
                is_generator: tmpl.is_generator,
                is_strict: tmpl.is_strict,
                is_class_ctor: tmpl.is_class_ctor,
                lazy: tmpl.lazy,
                ops: tmpl.ops.clone(),
                consts: tmpl.consts.clone(),
                upvalues: tmpl.upvalues.clone(),
                nested_fns: tmpl.nested_fns.clone(),
                feedback: vec![FeedbackSlot::Uninitialized; tmpl.ic_count as usize],
                line_table: tmpl.line_table.clone(),
                col_table: tmpl.col_table.clone(),
                hot_count: 0,
                jit_attempted: false,
                value_jit_attempted: false,
                jit_code: None,
                value_jit_code: None,
                source: tmpl.source.clone(),
                module_url: tmpl.module_url.clone(),
            },
        );
        let mut uvs = Vec::with_capacity(tmpl.upvalues.len());
        if !tmpl.upvalues.is_empty() {
            let base = self.jit_reg_bases.last().copied().unwrap_or(0);
            let parent_cl = self.jit_closures.last().copied();
            for desc in &tmpl.upvalues {
                if desc.is_local {
                    let uv = self.capture_upvalue(base + desc.index as usize);
                    uvs.push(uv);
                } else if let Some(pcl) = parent_cl
                    && let Some(&uv) = pcl.upvalues.get(desc.index as usize)
                {
                    uvs.push(uv);
                }
            }
        }
        let cl = self.heap.alloc(
            GcKind::Closure,
            Closure {
                code: fn_code,
                upvalues: uvs,
            },
        );
        let fn_proto = if fn_code.is_async && !fn_code.is_generator {
            self.realm.async_fn_proto
        } else {
            self.realm.function_proto
        };
        let fn_obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(fn_proto),
                ObjectKind::Function(cl),
            ),
        );
        let proto_obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.object_proto),
                ObjectKind::Ordinary,
            ),
        );
        self.realm.define_prop_with_attrs(
            fn_obj,
            "prototype",
            Some(proto_obj.as_value()),
            PropAttrs::WRITABLE,
        );
        self.realm.define_prop_with_attrs(
            proto_obj,
            "constructor",
            Some(fn_obj.as_value()),
            PropAttrs::WRITABLE | PropAttrs::CONFIGURABLE,
        );
        fn_obj.as_value()
    }

    pub(crate) fn jit_instance_of(&mut self, ov: Value, cv: Value) -> Result<Value, Value> {
        let mut is_inst = false;
        let sym_atom = self.realm.atoms.intern("Symbol");
        let hi_atom = self.realm.atoms.intern("hasInstance");
        if let Some(sym_hi) = self
            .realm
            .get_prop_on(self.realm.global, sym_atom)
            .and_then(|v| v.as_object())
            .and_then(|so| self.realm.get_prop_on(so, hi_atom))
            && cv.is_object()
        {
            let hi_fn = self.get_by_val(cv, sym_hi)?;
            if crate::builtins::is_callable(hi_fn) {
                let r = self.call_value(hi_fn, cv, &[ov])?;
                return Ok(Value::from_bool(r.to_boolean()));
            } else if !hi_fn.is_undefined() && !hi_fn.is_null() {
                return Err(self.make_type_error("Symbol.hasInstance is not a function"));
            }
        }
        let Some(_c) = cv.as_object() else {
            return Err(self.make_type_error("Right-hand side of 'instanceof' is not an object"));
        };
        let proto_atom = self.realm.atoms.intern("prototype");
        let tp_val = self.get_prop_by_atom(cv, proto_atom)?;
        let Some(target_proto) = tp_val.as_object() else {
            return Err(self.make_type_error("Function has non-object prototype in instanceof check"));
        };
        if ov.is_object() {
            let mut cur = ov;
            for _ in 0..256 {
                let p_val = crate::builtins::object_get_proto(self, Value::UNDEFINED, &[cur])?;
                let Some(p_obj) = p_val.as_object() else {
                    break;
                };
                if p_obj == target_proto {
                    is_inst = true;
                    break;
                }
                cur = p_val;
            }
        }
        Ok(Value::from_bool(is_inst))
    }

    pub(crate) fn jit_has_prop(&mut self, kv: Value, ov: Value) -> Result<Value, Value> {
        let Some(o) = ov.as_object() else {
            return Err(self.make_type_error("Cannot use 'in' operator to search for property in non-object"));
        };
        let has = self.has_prop_val(o, kv)?;
        Ok(Value::from_bool(has))
    }

    pub(crate) fn jit_typeof_global(&mut self, name_id: u32) -> Result<Value, Value> {
        let name = crate::string::AtomId(name_id);
        let g = self.realm.global;
        let s = if let Some((getter, _setter)) = g.accessors.get(&name).copied() {
            let val = if !getter.is_undefined() {
                self.call_value(getter, g.as_value(), &[])?
            } else {
                Value::UNDEFINED
            };
            self.typeof_str(val)
        } else {
            match self.realm.get_prop_on(g, name) {
                None => "undefined",
                Some(val) => {
                    if val.is_tdz() {
                        return Err(self.make_reference_error("Cannot access variable before initialization"));
                    }
                    self.typeof_str(val)
                }
            }
        };
        Ok(crate::string::JsString::from_str_alloc(&mut self.heap, s).as_value())
    }

    pub(crate) fn jit_arr_push(&mut self, av: Value, vv: Value) {
        if let Some(mut ao) = av.as_object() {
            ao.elements.push(vv);
        }
    }
}
