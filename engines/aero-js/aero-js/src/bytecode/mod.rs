//! Register Bytecode, Feedback/IC Slots, Disassembler, and Serializer.

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::heap::{Trace, Tracer};
use crate::object::ShapeId;
use crate::scope::UpvalueDesc;
use crate::string::AtomId;
use crate::value::Value;

pub mod codec;

pub type Reg = u16;

#[derive(Debug, Clone, Copy)]
pub enum Op {
    LoadK { dst: Reg, k: u16 },
    LoadUndef { dst: Reg },
    LoadNull { dst: Reg },
    LoadBool { dst: Reg, val: bool },
    LoadI32 { dst: Reg, val: i32 },
    Move { dst: Reg, src: Reg },

    GetGlobal { dst: Reg, name: AtomId, ic: u16 },
    SetGlobal { src: Reg, name: AtomId, ic: u16 },
    GetUpval { dst: Reg, uv: u16 },
    SetUpval { src: Reg, uv: u16 },

    Add { dst: Reg, a: Reg, b: Reg },
    AddImm { dst: Reg, a: Reg, imm: i32 },
    UpdateLocal { dst: Reg, reg: Reg, delta: i8, is_prefix: bool },
    Sub { dst: Reg, a: Reg, b: Reg },
    SubImm { dst: Reg, a: Reg, imm: i32 },
    LtImm { dst: Reg, a: Reg, imm: i32 },
    Mul { dst: Reg, a: Reg, b: Reg },
    Div { dst: Reg, a: Reg, b: Reg },
    Mod { dst: Reg, a: Reg, b: Reg },
    Pow { dst: Reg, a: Reg, b: Reg },
    Neg { dst: Reg, src: Reg },
    Not { dst: Reg, src: Reg },
    BitNot { dst: Reg, src: Reg },
    TypeOf { dst: Reg, src: Reg },

    Shl { dst: Reg, a: Reg, b: Reg },
    Shr { dst: Reg, a: Reg, b: Reg },
    UShr { dst: Reg, a: Reg, b: Reg },
    BitAnd { dst: Reg, a: Reg, b: Reg },
    BitOr { dst: Reg, a: Reg, b: Reg },
    BitXor { dst: Reg, a: Reg, b: Reg },

    Lt { dst: Reg, a: Reg, b: Reg },
    Le { dst: Reg, a: Reg, b: Reg },
    Gt { dst: Reg, a: Reg, b: Reg },
    Ge { dst: Reg, a: Reg, b: Reg },
    Eq { dst: Reg, a: Reg, b: Reg },
    Ne { dst: Reg, a: Reg, b: Reg },
    StrictEq { dst: Reg, a: Reg, b: Reg },
    StrictNe { dst: Reg, a: Reg, b: Reg },

    Jump { target: u32 },
    JumpIfFalse { cond: Reg, target: u32 },
    JumpIfTrue { cond: Reg, target: u32 },
    JumpIfNullish { cond: Reg, target: u32 },
    LtImmJumpFalse { a: Reg, imm: i32, target: u32 },

    NewObj { dst: Reg },
    NewArr { dst: Reg, start: Reg, count: u16 },
    GetById { dst: Reg, obj: Reg, name: AtomId, ic: u16 },
    SetById { obj: Reg, name: AtomId, val: Reg, ic: u16 },
    GetByVal { dst: Reg, obj: Reg, key: Reg },
    SetByVal { obj: Reg, key: Reg, val: Reg },
    DeleteById { dst: Reg, obj: Reg, name: AtomId },
    DeleteByVal { dst: Reg, obj: Reg, key: Reg },

    Closure { dst: Reg, fn_idx: u16 },
    Call { dst: Reg, callee: Reg, this_reg: Reg, arg_start: Reg, argc: u16 },
    CallSpread { dst: Reg, callee: Reg, this_reg: Reg, args_arr: Reg },
    New { dst: Reg, ctor: Reg, arg_start: Reg, argc: u16 },
    NewSpread { dst: Reg, ctor: Reg, args_arr: Reg },
    Ret { src: Reg },

    PushTry { catch_pc: u32, err_reg: Reg },
    PopTry,
    Throw { src: Reg },

    Await { dst: Reg, src: Reg },
    NewRegExp { dst: Reg, pat: u16, flags: u16 },
    ForInKeys { dst: Reg, obj: Reg },
    InstanceOf { dst: Reg, obj: Reg, ctor: Reg },
    HasProp { dst: Reg, key: Reg, obj: Reg },
    Yield { dst: Reg, src: Reg },
    GetIter { dst: Reg, src: Reg },
    IterNext { dst_val: Reg, dst_done: Reg, iter: Reg },
    IterClose { iter: Reg },
    ToPropKey { dst: Reg, src: Reg },
    CloseUpval { reg: Reg },
    LoadArguments { dst: Reg },
    LoadTdz { dst: Reg },
    CheckTdz { reg: Reg },
    TypeOfGlobal { dst: Reg, name: AtomId },
    ArrPush { arr: Reg, val: Reg },
    LoadSelf { dst: Reg },
    LoadNewTarget { dst: Reg },
    RequireObj { src: Reg },
    TailCall { callee: Reg, this_reg: Reg, arg_start: Reg, argc: u16 },
    PushWith { obj: Reg },
    PopWith,
    LoadRest { dst: Reg, start: u16 },
    DeleteGlobal { dst: Reg, name: AtomId },
}

#[derive(Debug, Clone, Copy, Default)]
pub enum FeedbackSlot {
    #[default]
    Uninitialized,
    Monomorphic {
        shape: ShapeId,
        slot: u32,
    },
    Polymorphic {
        entries: [(ShapeId, u32); 4],
        len: u8,
    },
    Megamorphic,
}

#[derive(Clone)]
pub struct FnTemplate {
    pub name: String,
    pub arity: u16,
    pub fn_length: u16,
    pub max_regs: u16,
    pub is_async: bool,
    pub is_generator: bool,
    pub is_strict: bool,
    pub is_class_ctor: bool,
    pub lazy: bool,
    pub ops: Arc<Vec<Op>>,
    pub consts: Arc<Vec<Value>>,
    pub upvalues: Vec<UpvalueDesc>,
    pub nested_fns: Arc<Vec<FnTemplate>>,
    pub ic_count: u16,
    pub line_table: Arc<Vec<u32>>,
    pub col_table: Arc<Vec<u32>>,
    pub source: Option<String>,
    pub module_url: Option<String>,
}

pub struct CodeBlock {
    pub name: String,
    pub arity: u16,
    pub fn_length: u16,
    pub max_regs: u16,
    pub is_async: bool,
    pub is_generator: bool,
    pub is_strict: bool,
    pub is_class_ctor: bool,
    pub lazy: bool,
    pub ops: Arc<Vec<Op>>,
    pub consts: Arc<Vec<Value>>,
    pub upvalues: Vec<UpvalueDesc>,
    pub nested_fns: Arc<Vec<FnTemplate>>,
    pub feedback: Vec<FeedbackSlot>,
    pub line_table: Arc<Vec<u32>>,
    pub col_table: Arc<Vec<u32>>,
    pub hot_count: u32,
    pub jit_attempted: bool,
    pub value_jit_attempted: bool,
    pub jit_code: Option<crate::jit::CompiledJit>,
    pub value_jit_code: Option<crate::jit::CompiledValueJit>,
    pub source: Option<String>,
    pub module_url: Option<String>,
}

impl Trace for FnTemplate {
    fn trace(&self, tracer: &mut Tracer) {
        for &c in self.consts.iter() {
            tracer.mark_value(c);
        }
        for nf in self.nested_fns.iter() {
            nf.trace(tracer);
        }
    }
}

impl Trace for CodeBlock {
    fn trace(&self, tracer: &mut Tracer) {
        for &c in self.consts.iter() {
            tracer.mark_value(c);
        }
        for nf in self.nested_fns.iter() {
            nf.trace(tracer);
        }
    }
}

impl CodeBlock {
    pub fn disassemble(&self) -> String {
        let mut out = format!(
            "CodeBlock <{}> arity={} regs={} ops={}\n",
            self.name,
            self.arity,
            self.max_regs,
            self.ops.len()
        );
        for (pc, op) in self.ops.iter().enumerate() {
            out.push_str(&format!("  {pc:04}: {op:?}\n"));
        }
        out
    }

    pub fn serialize_header(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(16 + self.name.len());
        buf.extend_from_slice(b"AEROJSBC");
        buf.extend_from_slice(&self.arity.to_le_bytes());
        buf.extend_from_slice(&self.max_regs.to_le_bytes());
        buf.extend_from_slice(&(self.ops.len() as u32).to_le_bytes());
        buf.extend_from_slice(self.name.as_bytes());
        buf
    }

    pub fn hash_source(src: &str) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in src.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h
    }

    /// Snapshot/serialize bytecode metadata + op count + constants count for disk cache verification.
    pub fn serialize_snapshot(&self) -> Vec<u8> {
        let mut out = self.serialize_header();
        out.push(u8::from(self.is_async));
        out.extend_from_slice(&(self.consts.len() as u32).to_le_bytes());
        out.extend_from_slice(&(self.nested_fns.len() as u32).to_le_bytes());
        out
    }
}
