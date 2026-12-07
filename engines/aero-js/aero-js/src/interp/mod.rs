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
use crate::object::{Closure, JsObject, ObjectKind, PropAttrs, Upvalue};
use crate::realm::{NativeCallable, Realm, RuntimeLimits};
use crate::string::JsString;
use crate::value::Value;

#[derive(Clone, Copy)]
struct TryHandler {
    catch_pc: u32,
    err_reg: u16,
}

struct CallFrame {
    closure: GcPtr<Closure>,
    code: GcPtr<CodeBlock>,
    pc: usize,
    base: usize,
    ret_dst: u16,
    is_ctor: bool,
    ctor_obj: Option<GcPtr<JsObject>>,
    try_stack: Vec<TryHandler>,
}

pub struct Vm {
    pub heap: GcHeap,
    pub realm: Realm,
    pub limits: RuntimeLimits,
    regs: Vec<Value>,
    frames: Vec<CallFrame>,
    open_upvalues: Vec<GcPtr<Upvalue>>,
    steps: u64,
}

impl Vm {
    pub fn new() -> Self {
        let mut heap = GcHeap::new();
        let realm = Realm::new(&mut heap);
        Self {
            heap,
            realm,
            limits: RuntimeLimits::default(),
            regs: Vec::with_capacity(4096),
            frames: Vec::with_capacity(64),
            open_upvalues: Vec::new(),
            steps: 0,
        }
    }

    pub fn eval_code(&mut self, code: GcPtr<CodeBlock>) -> Result<Value, String> {
        let closure = self.heap.alloc(
            GcKind::Closure,
            Closure {
                code,
                upvalues: Vec::new(),
            },
        );
        self.call_closure(closure, self.realm.global.as_value(), &[], false)
            .map_err(|e| self.format_value(e))
    }

    pub fn call_value(
        &mut self,
        callee: Value,
        this_arg: Value,
        args: &[Value],
    ) -> Result<Value, Value> {
        let Some(obj) = callee.as_object() else {
            return Err(self.make_type_error("value is not a function"));
        };
        match obj.kind {
            ObjectKind::Function(cl) => self.call_closure(cl, this_arg, args, false),
            ObjectKind::Native(id) => self.call_native(id, this_arg, args),
            ObjectKind::BoundFunction {
                target,
                this_arg: bound_this,
            } => self.call_value(target, bound_this, args),
            _ => Err(self.make_type_error("value is not a function")),
        }
    }

    fn call_native(
        &mut self,
        id: u32,
        this_arg: Value,
        args: &[Value],
    ) -> Result<Value, Value> {
        let idx = id as usize;
        // Temporarily swap out Host closure if needed to avoid double &mut self borrow.
        match self.realm.natives.get(idx) {
            Some(NativeCallable::Static(f)) => {
                let func = *f;
                func(self, this_arg, args)
            }
            Some(NativeCallable::Host(_)) => {
                // Replace with dummy static temporarily
                let mut slot = NativeCallable::Static(|_, _, _| Ok(Value::UNDEFINED));
                core::mem::swap(&mut self.realm.natives[idx], &mut slot);
                let res = match &mut slot {
                    NativeCallable::Host(h) => h(self, this_arg, args),
                    NativeCallable::Static(_) => Ok(Value::UNDEFINED),
                };
                core::mem::swap(&mut self.realm.natives[idx], &mut slot);
                res
            }
            None => Err(self.make_type_error("invalid native function")),
        }
    }

    pub fn call_closure(
        &mut self,
        closure: GcPtr<Closure>,
        this_arg: Value,
        args: &[Value],
        is_ctor: bool,
    ) -> Result<Value, Value> {
        let entry_depth = self.frames.len();
        self.push_frame(closure, this_arg, args, 0, is_ctor)?;
        self.run_until_depth(entry_depth)
    }

    fn push_frame(
        &mut self,
        closure: GcPtr<Closure>,
        this_arg: Value,
        args: &[Value],
        ret_dst: u16,
        is_ctor: bool,
    ) -> Result<(), Value> {
        if self.frames.len() >= self.limits.max_frames {
            return Err(self.make_range_error("Maximum call stack size exceeded"));
        }
        let code = closure.code;
        let base = self.regs.len();
        let needed = (code.max_regs as usize).max(args.len() + 2);
        if base + needed > self.limits.max_regs {
            return Err(self.make_range_error("Maximum register stack size exceeded"));
        }
        self.regs.resize(base + needed, Value::UNDEFINED);

        let mut actual_this = this_arg;
        let mut ctor_obj = None;
        if is_ctor {
            let new_obj = self.heap.alloc(
                GcKind::Object,
                JsObject::new(
                    self.realm.shapes.root(),
                    Some(self.realm.object_proto),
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

        self.frames.push(CallFrame {
            closure,
            code,
            pc: 0,
            base,
            ret_dst,
            is_ctor,
            ctor_obj,
            try_stack: Vec::new(),
        });
        Ok(())
    }

    fn run_until_depth(&mut self, target_depth: usize) -> Result<Value, Value> {
        loop {
            self.steps = self.steps.wrapping_add(1);
            if (self.steps & 0x3FF) == 0 {
                if self.limits.interrupt.load(Ordering::Relaxed) {
                    return Err(self.make_error("Execution interrupted"));
                }
                if self.heap.should_collect() {
                    self.collect_gc();
                }
            }

            let frame_idx = self.frames.len() - 1;
            let pc = self.frames[frame_idx].pc;
            let code = self.frames[frame_idx].code;
            if pc >= code.ops.len() {
                let ret_val = Value::UNDEFINED;
                if let Some(done) = self.pop_frame(ret_val, target_depth) {
                    return Ok(done);
                }
                continue;
            }

            let op = code.ops[pc];
            self.frames[frame_idx].pc = pc + 1;
            let base = self.frames[frame_idx].base;

            let step_res: Result<(), Value> = match op {
                Op::LoadK { dst, k } => {
                    self.regs[base + dst as usize] = code.consts[k as usize];
                    Ok(())
                }
                Op::LoadUndef { dst } => {
                    self.regs[base + dst as usize] = Value::UNDEFINED;
                    Ok(())
                }
                Op::LoadNull { dst } => {
                    self.regs[base + dst as usize] = Value::NULL;
                    Ok(())
                }
                Op::LoadBool { dst, val } => {
                    self.regs[base + dst as usize] = Value::from_bool(val);
                    Ok(())
                }
                Op::LoadI32 { dst, val } => {
                    self.regs[base + dst as usize] = Value::from_i32(val);
                    Ok(())
                }
                Op::Move { dst, src } => {
                    self.regs[base + dst as usize] = self.regs[base + src as usize];
                    Ok(())
                }
                Op::GetGlobal { dst, name, .. } => {
                    let val = self
                        .realm
                        .get_prop_on(self.realm.global, name)
                        .unwrap_or(Value::UNDEFINED);
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetGlobal { src, name, .. } => {
                    let v = self.regs[base + src as usize];
                    let g = self.realm.global;
                    self.set_prop_by_atom(g, name, v, None, None);
                    Ok(())
                }
                Op::GetUpval { dst, uv } => {
                    let uv_ptr = self.frames[frame_idx].closure.upvalues[uv as usize];
                    let val = match uv_ptr.location {
                        Some(slot) => self.regs[slot],
                        None => uv_ptr.closed,
                    };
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
                Op::Add { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && let Some(sum) = ia.checked_add(ib) {
                            self.regs[base + dst as usize] = Value::from_i32(sum);
                            continue;
                        }
                    if va.is_string() || vb.is_string() {
                        let sa = self.to_js_string(va);
                        let sb = self.to_js_string(vb);
                        let rope = JsString::concat_rope(&mut self.heap, sa, sb);
                        self.regs[base + dst as usize] = rope.as_value();
                    } else {
                        let fa = self.to_number(va);
                        let fb = self.to_number(vb);
                        self.regs[base + dst as usize] = Value::from_f64(fa + fb);
                    }
                    Ok(())
                }
                Op::Sub { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && let Some(d) = ia.checked_sub(ib) {
                            self.regs[base + dst as usize] = Value::from_i32(d);
                            continue;
                        }
                    let res = self.to_number(va) - self.to_number(vb);
                    self.regs[base + dst as usize] = Value::from_f64(res);
                    Ok(())
                }
                Op::Mul { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && let Some(p) = ia.checked_mul(ib) {
                            self.regs[base + dst as usize] = Value::from_i32(p);
                            continue;
                        }
                    let res = self.to_number(va) * self.to_number(vb);
                    self.regs[base + dst as usize] = Value::from_f64(res);
                    Ok(())
                }
                Op::Div { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = self.to_number(va) / self.to_number(vb);
                    self.regs[base + dst as usize] = Value::from_f64(res);
                    Ok(())
                }
                Op::Mod { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32())
                        && ib != 0
                            && let Some(r) = ia.checked_rem(ib) {
                                self.regs[base + dst as usize] = Value::from_i32(r);
                                continue;
                            }
                    let res = self.to_number(va) % self.to_number(vb);
                    self.regs[base + dst as usize] = Value::from_f64(res);
                    Ok(())
                }
                Op::Pow { dst, a, b } => {
                    let fa = self.to_number(self.regs[base + a as usize]);
                    let fb = self.to_number(self.regs[base + b as usize]);
                    self.regs[base + dst as usize] = Value::from_f64(libm::pow(fa, fb));
                    Ok(())
                }
                Op::Neg { dst, src } => {
                    let v = self.regs[base + src as usize];
                    if let Some(i) = v.as_i32()
                        && i != 0 && i != i32::MIN {
                            self.regs[base + dst as usize] = Value::from_i32(-i);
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
                    let i = self.to_i32(self.regs[base + src as usize]);
                    self.regs[base + dst as usize] = Value::from_i32(!i);
                    Ok(())
                }
                Op::TypeOf { dst, src } => {
                    let s = self.typeof_str(self.regs[base + src as usize]);
                    let js = JsString::from_str_alloc(&mut self.heap, s);
                    self.regs[base + dst as usize] = js.as_value();
                    Ok(())
                }
                Op::Shl { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]);
                    let rhs = (self.to_i32(self.regs[base + b as usize]) as u32) & 0x1F;
                    self.regs[base + dst as usize] = Value::from_i32(lhs.wrapping_shl(rhs));
                    Ok(())
                }
                Op::Shr { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]);
                    let rhs = (self.to_i32(self.regs[base + b as usize]) as u32) & 0x1F;
                    self.regs[base + dst as usize] = Value::from_i32(lhs.wrapping_shr(rhs));
                    Ok(())
                }
                Op::UShr { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]) as u32;
                    let rhs = (self.to_i32(self.regs[base + b as usize]) as u32) & 0x1F;
                    let res = lhs.wrapping_shr(rhs);
                    if res <= i32::MAX as u32 {
                        self.regs[base + dst as usize] = Value::from_i32(res as i32);
                    } else {
                        self.regs[base + dst as usize] = Value::from_f64(res as f64);
                    }
                    Ok(())
                }
                Op::BitAnd { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]);
                    let rhs = self.to_i32(self.regs[base + b as usize]);
                    self.regs[base + dst as usize] = Value::from_i32(lhs & rhs);
                    Ok(())
                }
                Op::BitOr { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]);
                    let rhs = self.to_i32(self.regs[base + b as usize]);
                    self.regs[base + dst as usize] = Value::from_i32(lhs | rhs);
                    Ok(())
                }
                Op::BitXor { dst, a, b } => {
                    let lhs = self.to_i32(self.regs[base + a as usize]);
                    let rhs = self.to_i32(self.regs[base + b as usize]);
                    self.regs[base + dst as usize] = Value::from_i32(lhs ^ rhs);
                    Ok(())
                }
                Op::Lt { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        ia < ib
                    } else {
                        self.to_number(va) < self.to_number(vb)
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Le { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        ia <= ib
                    } else {
                        self.to_number(va) <= self.to_number(vb)
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Gt { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let res = if let (Some(ia), Some(ib)) = (va.as_i32(), vb.as_i32()) {
                        ia > ib
                    } else {
                        self.to_number(va) > self.to_number(vb)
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
                        self.to_number(va) >= self.to_number(vb)
                    };
                    self.regs[base + dst as usize] = Value::from_bool(res);
                    Ok(())
                }
                Op::Eq { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.abstract_eq(va, vb);
                    self.regs[base + dst as usize] = Value::from_bool(eq);
                    Ok(())
                }
                Op::Ne { dst, a, b } => {
                    let va = self.regs[base + a as usize];
                    let vb = self.regs[base + b as usize];
                    let eq = self.abstract_eq(va, vb);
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
                    self.frames[frame_idx].pc = target as usize;
                    Ok(())
                }
                Op::JumpIfFalse { cond, target } => {
                    if !self.regs[base + cond as usize].to_boolean() {
                        self.frames[frame_idx].pc = target as usize;
                    }
                    Ok(())
                }
                Op::JumpIfTrue { cond, target } => {
                    if self.regs[base + cond as usize].to_boolean() {
                        self.frames[frame_idx].pc = target as usize;
                    }
                    Ok(())
                }
                Op::JumpIfNullish { cond, target } => {
                    if self.regs[base + cond as usize].is_nullish() {
                        self.frames[frame_idx].pc = target as usize;
                    }
                    Ok(())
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
                    let val = self.get_prop_with_ic(recv, name, code, ic)?;
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetById { obj, name, val, ic } => {
                    let recv = self.regs[base + obj as usize];
                    let v = self.regs[base + val as usize];
                    if let Some(mut o) = recv.as_object() {
                        self.set_prop_by_atom(o, name, v, Some(code), Some(ic));
                        let _ = &mut o;
                    }
                    Ok(())
                }
                Op::GetByVal { dst, obj, key } => {
                    let recv = self.regs[base + obj as usize];
                    let kv = self.regs[base + key as usize];
                    let val = self.get_by_val(recv, kv)?;
                    self.regs[base + dst as usize] = val;
                    Ok(())
                }
                Op::SetByVal { obj, key, val } => {
                    let recv = self.regs[base + obj as usize];
                    let kv = self.regs[base + key as usize];
                    let v = self.regs[base + val as usize];
                    self.set_by_val(recv, kv, v);
                    Ok(())
                }
                Op::DeleteById { dst, obj, name } => {
                    let recv = self.regs[base + obj as usize];
                    if let Some(mut o) = recv.as_object() {
                        if let Some((slot, attrs)) = self.realm.shapes.lookup(o.shape, name) {
                            if attrs.contains(PropAttrs::CONFIGURABLE) {
                                o.slots[slot as usize] = Value::UNDEFINED;
                                self.regs[base + dst as usize] = Value::TRUE;
                            } else {
                                self.regs[base + dst as usize] = Value::FALSE;
                            }
                        } else {
                            self.regs[base + dst as usize] = Value::TRUE;
                        }
                    } else {
                        self.regs[base + dst as usize] = Value::TRUE;
                    }
                    Ok(())
                }
                Op::Closure { dst, fn_idx } => {
                    let tmpl = &code.nested_fns[fn_idx as usize];
                    let fn_code = self.heap.alloc(
                        GcKind::CodeBlock,
                        CodeBlock {
                            name: tmpl.name.clone(),
                            arity: tmpl.arity,
                            max_regs: tmpl.max_regs,
                            ops: tmpl.ops.clone(),
                            consts: tmpl.consts.clone(),
                            upvalues: tmpl.upvalues.clone(),
                            nested_fns: tmpl.nested_fns.clone(),
                            feedback: vec![FeedbackSlot::Uninitialized; tmpl.ic_count as usize],
                            line_table: Vec::new(),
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
                    let fn_obj = self.heap.alloc(
                        GcKind::Object,
                        JsObject::new(
                            self.realm.shapes.root(),
                            Some(self.realm.function_proto),
                            ObjectKind::Function(cl),
                        ),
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
                    let args: Vec<Value> = (0..argc as usize)
                        .map(|i| self.regs[base + arg_start as usize + i])
                        .collect();
                    match callee_val.as_object() {
                        Some(obj) => match obj.kind {
                            ObjectKind::Function(cl) => {
                                self.push_frame(cl, this_val, &args, dst, false)
                            }
                            ObjectKind::Native(id) => match self.call_native(id, this_val, &args) {
                                Ok(v) => {
                                    self.regs[base + dst as usize] = v;
                                    Ok(())
                                }
                                Err(e) => Err(e),
                            },
                            ObjectKind::BoundFunction {
                                target,
                                this_arg: bound_this,
                            } => match self.call_value(target, bound_this, &args) {
                                Ok(v) => {
                                    self.regs[base + dst as usize] = v;
                                    Ok(())
                                }
                                Err(e) => Err(e),
                            },
                            _ => Err(self.make_type_error("value is not a function")),
                        },
                        None => Err(self.make_type_error("value is not a function")),
                    }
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
                                self.push_frame(cl, Value::UNDEFINED, &args, dst, true)
                            }
                            ObjectKind::Native(id) => {
                                let new_obj = self.heap.alloc(
                                    GcKind::Object,
                                    JsObject::new(
                                        self.realm.shapes.root(),
                                        Some(self.realm.object_proto),
                                        ObjectKind::Ordinary,
                                    ),
                                );
                                match self.call_native(id, new_obj.as_value(), &args) {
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
                            _ => Err(self.make_type_error("value is not a constructor")),
                        },
                        None => Err(self.make_type_error("value is not a constructor")),
                    }
                }
                Op::Ret { src } => {
                    let ret_val = self.regs[base + src as usize];
                    if let Some(done) = self.pop_frame(ret_val, target_depth) {
                        return Ok(done);
                    }
                    continue;
                }
                Op::PushTry { catch_pc, err_reg } => {
                    self.frames[frame_idx]
                        .try_stack
                        .push(TryHandler { catch_pc, err_reg });
                    Ok(())
                }
                Op::PopTry => {
                    self.frames[frame_idx].try_stack.pop();
                    Ok(())
                }
                Op::Throw { src } => {
                    let err_val = self.regs[base + src as usize];
                    Err(err_val)
                }
            };

            if let Err(err_val) = step_res
                && !self.unwind_exception(err_val, target_depth) {
                    return Err(err_val);
                }
        }
    }

    fn pop_frame(&mut self, mut ret_val: Value, target_depth: usize) -> Option<Value> {
        let frame = self.frames.pop().expect("pop_frame on empty stack");
        self.close_upvalues_from(frame.base);
        self.regs.truncate(frame.base);

        if frame.is_ctor && !ret_val.is_object()
            && let Some(obj) = frame.ctor_obj {
                ret_val = obj.as_value();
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
            let top = self.frames.last_mut().unwrap();
            if let Some(handler) = top.try_stack.pop() {
                let base = top.base;
                top.pc = handler.catch_pc as usize;
                self.regs[base + handler.err_reg as usize] = err_val;
                return true;
            }
            let frame = self.frames.pop().unwrap();
            self.close_upvalues_from(frame.base);
            self.regs.truncate(frame.base);
        }
        false
    }

    fn capture_upvalue(&mut self, slot: usize) -> GcPtr<Upvalue> {
        for &uv in &self.open_upvalues {
            if uv.location == Some(slot) {
                return uv;
            }
        }
        let uv = self.heap.alloc(
            GcKind::Upvalue,
            Upvalue {
                location: Some(slot),
                closed: Value::UNDEFINED,
            },
        );
        self.open_upvalues.push(uv);
        uv
    }

    fn close_upvalues_from(&mut self, base: usize) {
        let mut i = 0;
        while i < self.open_upvalues.len() {
            let mut uv = self.open_upvalues[i];
            if let Some(slot) = uv.location
                && slot >= base {
                    uv.closed = self.regs[slot];
                    uv.location = None;
                    self.open_upvalues.swap_remove(i);
                    continue;
                }
            i += 1;
        }
    }

    fn get_prop_with_ic(
        &mut self,
        recv: Value,
        name: crate::string::AtomId,
        mut code: GcPtr<CodeBlock>,
        ic: u16,
    ) -> Result<Value, Value> {
        if recv.is_nullish() {
            return Err(self.make_type_error("Cannot read properties of null or undefined"));
        }
        if let Some(s) = recv.as_string() {
            if self.realm.atoms.get(name) == "length" {
                return Ok(Value::from_i32(s.len_utf16() as i32));
            }
            return Ok(self
                .realm
                .get_prop_on(self.realm.string_proto, name)
                .unwrap_or(Value::UNDEFINED));
        }
        let Some(obj) = recv.as_object() else {
            return Ok(Value::UNDEFINED);
        };
        if let ObjectKind::Array = obj.kind
            && self.realm.atoms.get(name) == "length" {
                return Ok(Value::from_i32(obj.elements.len() as i32));
            }

        let ic_idx = ic as usize;
        if ic_idx < code.feedback.len()
            && let FeedbackSlot::Monomorphic { shape, slot } = code.feedback[ic_idx]
                && obj.shape == shape {
                    return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
                }

        // Slow path: lookup on own shape then prototype chain.
        if let Some((slot, _)) = self.realm.shapes.lookup(obj.shape, name) {
            if ic_idx < code.feedback.len() {
                match code.feedback[ic_idx] {
                    FeedbackSlot::Uninitialized => {
                        code.feedback[ic_idx] = FeedbackSlot::Monomorphic {
                            shape: obj.shape,
                            slot,
                        };
                    }
                    FeedbackSlot::Monomorphic { shape, .. } if shape != obj.shape => {
                        code.feedback[ic_idx] = FeedbackSlot::Megamorphic;
                    }
                    _ => {}
                }
            }
            return Ok(obj.slots.get(slot as usize).copied().unwrap_or(Value::UNDEFINED));
        }
        Ok(self
            .realm
            .get_prop_on(obj, name)
            .unwrap_or(Value::UNDEFINED))
    }

    fn set_prop_by_atom(
        &mut self,
        mut obj: GcPtr<JsObject>,
        name: crate::string::AtomId,
        val: Value,
        code: Option<GcPtr<CodeBlock>>,
        ic: Option<u16>,
    ) {
        if let (Some(mut cb), Some(ic_id)) = (code, ic) {
            let ic_idx = ic_id as usize;
            if ic_idx < cb.feedback.len()
                && let FeedbackSlot::Monomorphic { shape, slot } = cb.feedback[ic_idx]
                    && obj.shape == shape && (slot as usize) < obj.slots.len() {
                        obj.slots[slot as usize] = val;
                        return;
                    }
            let _ = &mut cb;
        }

        if let Some((slot, attrs)) = self.realm.shapes.lookup(obj.shape, name) {
            if attrs.contains(PropAttrs::WRITABLE) {
                let idx = slot as usize;
                if idx >= obj.slots.len() {
                    obj.slots.resize(idx + 1, Value::UNDEFINED);
                }
                obj.slots[idx] = val;
            }
            return;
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
            if ic_idx < cb.feedback.len()
                && let FeedbackSlot::Uninitialized = cb.feedback[ic_idx] {
                    cb.feedback[ic_idx] = FeedbackSlot::Monomorphic {
                        shape: new_shape,
                        slot,
                    };
                }
        }
    }

    fn get_by_val(&mut self, recv: Value, key: Value) -> Result<Value, Value> {
        if recv.is_nullish() {
            return Err(self.make_type_error("Cannot read properties of null or undefined"));
        }
        if let Some(idx) = key.as_i32()
            && idx >= 0 {
                if let Some(obj) = recv.as_object() {
                    if matches!(obj.kind, ObjectKind::Array) {
                        return Ok(obj
                            .elements
                            .get(idx as usize)
                            .copied()
                            .unwrap_or(Value::UNDEFINED));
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
            Ok(self
                .realm
                .get_prop_on(obj, atom)
                .unwrap_or(Value::UNDEFINED))
        } else {
            Ok(Value::UNDEFINED)
        }
    }

    fn set_by_val(&mut self, recv: Value, key: Value, val: Value) {
        let Some(mut obj) = recv.as_object() else {
            return;
        };
        if let Some(idx) = key.as_i32()
            && idx >= 0 && matches!(obj.kind, ObjectKind::Array) {
                let u = idx as usize;
                if u >= obj.elements.len() {
                    obj.elements.resize(u + 1, Value::UNDEFINED);
                }
                obj.elements[u] = val;
                return;
            }
        let name_str = self.format_value(key);
        let atom = self.realm.atoms.intern(&name_str);
        self.set_prop_by_atom(obj, atom, val, None, None);
    }

    fn collect_gc(&mut self) {
        let mut roots: Vec<Value> = Vec::with_capacity(self.regs.len() + self.frames.len() * 2 + 16);
        roots.extend_from_slice(&self.regs);
        for f in &self.frames {
            roots.push(f.closure.as_value());
            roots.push(f.code.as_value());
            if let Some(c) = f.ctor_obj {
                roots.push(c.as_value());
            }
        }
        for &uv in &self.open_upvalues {
            roots.push(uv.as_value());
        }
        roots.push(self.realm.global.as_value());
        roots.push(self.realm.object_proto.as_value());
        roots.push(self.realm.array_proto.as_value());
        roots.push(self.realm.function_proto.as_value());
        roots.push(self.realm.string_proto.as_value());
        roots.push(self.realm.error_proto.as_value());
        self.heap.collect(&roots);
    }

    pub fn make_error(&mut self, msg: &str) -> Value {
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.error_proto),
                ObjectKind::Error,
            ),
        );
        let s = JsString::from_str_alloc(&mut self.heap, msg).as_value();
        self.realm.set_prop_on(obj, "message", s);
        let n = JsString::from_str_alloc(&mut self.heap, "Error").as_value();
        self.realm.set_prop_on(obj, "name", n);
        obj.as_value()
    }

    pub fn make_type_error(&mut self, msg: &str) -> Value {
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.error_proto),
                ObjectKind::Error,
            ),
        );
        let s = JsString::from_str_alloc(&mut self.heap, msg).as_value();
        self.realm.set_prop_on(obj, "message", s);
        let n = JsString::from_str_alloc(&mut self.heap, "TypeError").as_value();
        self.realm.set_prop_on(obj, "name", n);
        obj.as_value()
    }

    pub fn make_range_error(&mut self, msg: &str) -> Value {
        let obj = self.heap.alloc(
            GcKind::Object,
            JsObject::new(
                self.realm.shapes.root(),
                Some(self.realm.error_proto),
                ObjectKind::Error,
            ),
        );
        let s = JsString::from_str_alloc(&mut self.heap, msg).as_value();
        self.realm.set_prop_on(obj, "message", s);
        let n = JsString::from_str_alloc(&mut self.heap, "RangeError").as_value();
        self.realm.set_prop_on(obj, "name", n);
        obj.as_value()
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

    pub fn to_js_string(&mut self, v: Value) -> GcPtr<JsString> {
        if let Some(s) = v.as_string() {
            return s;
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
            return format!("{f}");
        }
        if let Some(s) = v.as_string() {
            return s.to_rust_string();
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
                ObjectKind::Ordinary => return "[object Object]".to_string(),
            }
        }
        "undefined".to_string()
    }

    fn typeof_str(&self, v: Value) -> &'static str {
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
        } else if v.as_symbol().is_some() {
            "symbol"
        } else if let Some(obj) = v.as_object() {
            match obj.kind {
                ObjectKind::Function(_)
                | ObjectKind::Native(_)
                | ObjectKind::BoundFunction { .. } => "function",
                _ => "object",
            }
        } else {
            "undefined"
        }
    }

    fn strict_eq(&self, a: Value, b: Value) -> bool {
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
        false
    }

    fn abstract_eq(&self, a: Value, b: Value) -> bool {
        if (a.is_nullish() && b.is_nullish()) || self.strict_eq(a, b) {
            return true;
        }
        if a.is_number() && b.is_string() {
            return self.to_number(a) == self.to_number(b);
        }
        if a.is_string() && b.is_number() {
            return self.to_number(a) == self.to_number(b);
        }
        false
    }
}

impl Default for Vm {
    fn default() -> Self {
        Self::new()
    }
}
