//! Full binary bytecode codec (`AEROBC01`) for `CodeBlock` & `FnTemplate` trees.
//! Enables zero-parse, zero-compile disk bytecode caching and startup snapshots.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::bytecode::{CodeBlock, FeedbackSlot, FnTemplate, Op, UpvalueDesc};
use crate::heap::{GcHeap, GcKind, GcPtr};
use crate::string::{AtomTable, JsString};
use crate::value::Value;

const MAGIC: &[u8; 8] = b"AEROBC01";

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(512),
        }
    }

    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }

    fn str(&mut self, s: &str) {
        self.u32(s.len() as u32);
        self.buf.extend_from_slice(s.as_bytes());
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).ok_or_else(|| String::from("Bytecode EOF"))?;
        if end > self.data.len() {
            return Err(String::from("Bytecode truncated"));
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    fn str(&mut self) -> Result<String, String> {
        let len = self.u32()? as usize;
        let b = self.take(len)?;
        core::str::from_utf8(b)
            .map(String::from)
            .map_err(|_| String::from("Invalid UTF-8 in bytecode"))
    }
}

fn write_op(w: &mut Writer, op: &Op, atoms: &AtomTable) {
    match *op {
        Op::LoadK { dst, k } => { w.u8(0); w.u16(dst); w.u16(k); }
        Op::LoadUndef { dst } => { w.u8(1); w.u16(dst); }
        Op::LoadNull { dst } => { w.u8(2); w.u16(dst); }
        Op::LoadBool { dst, val } => { w.u8(3); w.u16(dst); w.u8(u8::from(val)); }
        Op::LoadI32 { dst, val } => { w.u8(4); w.u16(dst); w.i32(val); }
        Op::Move { dst, src } => { w.u8(5); w.u16(dst); w.u16(src); }
        Op::GetGlobal { dst, name, ic } => { w.u8(6); w.u16(dst); w.str(atoms.get(name)); w.u16(ic); }
        Op::SetGlobal { src, name, ic } => { w.u8(7); w.u16(src); w.str(atoms.get(name)); w.u16(ic); }
        Op::GetUpval { dst, uv } => { w.u8(8); w.u16(dst); w.u16(uv); }
        Op::SetUpval { src, uv } => { w.u8(9); w.u16(src); w.u16(uv); }
        Op::Add { dst, a, b } => { w.u8(10); w.u16(dst); w.u16(a); w.u16(b); }
        Op::AddImm { dst, a, imm } => { w.u8(11); w.u16(dst); w.u16(a); w.i32(imm); }
        Op::Sub { dst, a, b } => { w.u8(12); w.u16(dst); w.u16(a); w.u16(b); }
        Op::SubImm { dst, a, imm } => { w.u8(13); w.u16(dst); w.u16(a); w.i32(imm); }
        Op::LtImm { dst, a, imm } => { w.u8(14); w.u16(dst); w.u16(a); w.i32(imm); }
        Op::Mul { dst, a, b } => { w.u8(15); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Div { dst, a, b } => { w.u8(16); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Mod { dst, a, b } => { w.u8(17); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Pow { dst, a, b } => { w.u8(18); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Neg { dst, src } => { w.u8(19); w.u16(dst); w.u16(src); }
        Op::Not { dst, src } => { w.u8(20); w.u16(dst); w.u16(src); }
        Op::BitNot { dst, src } => { w.u8(21); w.u16(dst); w.u16(src); }
        Op::TypeOf { dst, src } => { w.u8(22); w.u16(dst); w.u16(src); }
        Op::Shl { dst, a, b } => { w.u8(23); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Shr { dst, a, b } => { w.u8(24); w.u16(dst); w.u16(a); w.u16(b); }
        Op::UShr { dst, a, b } => { w.u8(25); w.u16(dst); w.u16(a); w.u16(b); }
        Op::BitAnd { dst, a, b } => { w.u8(26); w.u16(dst); w.u16(a); w.u16(b); }
        Op::BitOr { dst, a, b } => { w.u8(27); w.u16(dst); w.u16(a); w.u16(b); }
        Op::BitXor { dst, a, b } => { w.u8(28); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Lt { dst, a, b } => { w.u8(29); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Le { dst, a, b } => { w.u8(30); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Gt { dst, a, b } => { w.u8(31); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Ge { dst, a, b } => { w.u8(32); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Eq { dst, a, b } => { w.u8(33); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Ne { dst, a, b } => { w.u8(34); w.u16(dst); w.u16(a); w.u16(b); }
        Op::StrictEq { dst, a, b } => { w.u8(35); w.u16(dst); w.u16(a); w.u16(b); }
        Op::StrictNe { dst, a, b } => { w.u8(36); w.u16(dst); w.u16(a); w.u16(b); }
        Op::Jump { target } => { w.u8(37); w.u32(target); }
        Op::JumpIfFalse { cond, target } => { w.u8(38); w.u16(cond); w.u32(target); }
        Op::JumpIfTrue { cond, target } => { w.u8(39); w.u16(cond); w.u32(target); }
        Op::JumpIfNullish { cond, target } => { w.u8(40); w.u16(cond); w.u32(target); }
        Op::LtImmJumpFalse { a, imm, target } => { w.u8(41); w.u16(a); w.i32(imm); w.u32(target); }
        Op::NewObj { dst } => { w.u8(42); w.u16(dst); }
        Op::NewArr { dst, start, count } => { w.u8(43); w.u16(dst); w.u16(start); w.u16(count); }
        Op::GetById { dst, obj, name, ic } => { w.u8(44); w.u16(dst); w.u16(obj); w.str(atoms.get(name)); w.u16(ic); }
        Op::SetById { obj, name, val, ic } => { w.u8(45); w.u16(obj); w.str(atoms.get(name)); w.u16(val); w.u16(ic); }
        Op::GetByVal { dst, obj, key } => { w.u8(46); w.u16(dst); w.u16(obj); w.u16(key); }
        Op::SetByVal { obj, key, val } => { w.u8(47); w.u16(obj); w.u16(key); w.u16(val); }
        Op::DeleteById { dst, obj, name } => { w.u8(48); w.u16(dst); w.u16(obj); w.str(atoms.get(name)); }
        Op::DeleteByVal { dst, obj, key } => { w.u8(49); w.u16(dst); w.u16(obj); w.u16(key); }
        Op::Closure { dst, fn_idx } => { w.u8(50); w.u16(dst); w.u16(fn_idx); }
        Op::Call { dst, callee, this_reg, arg_start, argc } => { w.u8(51); w.u16(dst); w.u16(callee); w.u16(this_reg); w.u16(arg_start); w.u16(argc); }
        Op::CallSpread { dst, callee, this_reg, args_arr } => { w.u8(52); w.u16(dst); w.u16(callee); w.u16(this_reg); w.u16(args_arr); }
        Op::New { dst, ctor, arg_start, argc } => { w.u8(53); w.u16(dst); w.u16(ctor); w.u16(arg_start); w.u16(argc); }
        Op::NewSpread { dst, ctor, args_arr } => { w.u8(54); w.u16(dst); w.u16(ctor); w.u16(args_arr); }
        Op::Ret { src } => { w.u8(55); w.u16(src); }
        Op::PushTry { catch_pc, err_reg } => { w.u8(56); w.u32(catch_pc); w.u16(err_reg); }
        Op::PopTry => { w.u8(57); }
        Op::Throw { src } => { w.u8(58); w.u16(src); }
        Op::Await { dst, src } => { w.u8(59); w.u16(dst); w.u16(src); }
        Op::NewRegExp { dst, pat, flags } => { w.u8(60); w.u16(dst); w.u16(pat); w.u16(flags); }
        Op::ForInKeys { dst, obj } => { w.u8(61); w.u16(dst); w.u16(obj); }
        Op::InstanceOf { dst, obj, ctor } => { w.u8(62); w.u16(dst); w.u16(obj); w.u16(ctor); }
        Op::HasProp { dst, key, obj } => { w.u8(63); w.u16(dst); w.u16(key); w.u16(obj); }
        Op::Yield { dst, src } => { w.u8(64); w.u16(dst); w.u16(src); }
        Op::GetIter { dst, src } => { w.u8(65); w.u16(dst); w.u16(src); }
        Op::IterNext { dst_val, dst_done, iter } => { w.u8(66); w.u16(dst_val); w.u16(dst_done); w.u16(iter); }
        Op::IterClose { iter } => { w.u8(67); w.u16(iter); }
        Op::ToPropKey { dst, src } => { w.u8(68); w.u16(dst); w.u16(src); }
        Op::CloseUpval { reg } => { w.u8(69); w.u16(reg); }
        Op::LoadArguments { dst } => { w.u8(70); w.u16(dst); }
        Op::LoadTdz { dst } => { w.u8(71); w.u16(dst); }
        Op::CheckTdz { reg } => { w.u8(72); w.u16(reg); }
        Op::TypeOfGlobal { dst, name } => { w.u8(73); w.u16(dst); w.str(atoms.get(name)); }
        Op::ArrPush { arr, val } => { w.u8(74); w.u16(arr); w.u16(val); }
        Op::LoadSelf { dst } => { w.u8(75); w.u16(dst); }
        Op::LoadNewTarget { dst } => { w.u8(76); w.u16(dst); }
        Op::RequireObj { src } => { w.u8(77); w.u16(src); }
        Op::TailCall { callee, this_reg, arg_start, argc } => { w.u8(78); w.u16(callee); w.u16(this_reg); w.u16(arg_start); w.u16(argc); }
        Op::PushWith { obj } => { w.u8(79); w.u16(obj); }
        Op::PopWith => { w.u8(80); }
        Op::LoadRest { dst, start } => { w.u8(81); w.u16(dst); w.u16(start); }
        Op::DeleteGlobal { dst, name } => { w.u8(82); w.u16(dst); w.str(atoms.get(name)); }
        Op::UpdateLocal { dst, reg, delta, is_prefix } => { w.u8(83); w.u16(dst); w.u16(reg); w.u8(delta as u8); w.u8(u8::from(is_prefix)); }
    }
}

fn read_op(r: &mut Reader<'_>, atoms: &mut AtomTable) -> Result<Op, String> {
    let tag = r.u8()?;
    Ok(match tag {
        0 => Op::LoadK { dst: r.u16()?, k: r.u16()? },
        1 => Op::LoadUndef { dst: r.u16()? },
        2 => Op::LoadNull { dst: r.u16()? },
        3 => Op::LoadBool { dst: r.u16()?, val: r.u8()? != 0 },
        4 => Op::LoadI32 { dst: r.u16()?, val: r.i32()? },
        5 => Op::Move { dst: r.u16()?, src: r.u16()? },
        6 => { let dst = r.u16()?; let s = r.str()?; let ic = r.u16()?; Op::GetGlobal { dst, name: atoms.intern(&s), ic } }
        7 => { let src = r.u16()?; let s = r.str()?; let ic = r.u16()?; Op::SetGlobal { src, name: atoms.intern(&s), ic } }
        8 => Op::GetUpval { dst: r.u16()?, uv: r.u16()? },
        9 => Op::SetUpval { src: r.u16()?, uv: r.u16()? },
        10 => Op::Add { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        11 => Op::AddImm { dst: r.u16()?, a: r.u16()?, imm: r.i32()? },
        12 => Op::Sub { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        13 => Op::SubImm { dst: r.u16()?, a: r.u16()?, imm: r.i32()? },
        14 => Op::LtImm { dst: r.u16()?, a: r.u16()?, imm: r.i32()? },
        15 => Op::Mul { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        16 => Op::Div { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        17 => Op::Mod { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        18 => Op::Pow { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        19 => Op::Neg { dst: r.u16()?, src: r.u16()? },
        20 => Op::Not { dst: r.u16()?, src: r.u16()? },
        21 => Op::BitNot { dst: r.u16()?, src: r.u16()? },
        22 => Op::TypeOf { dst: r.u16()?, src: r.u16()? },
        23 => Op::Shl { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        24 => Op::Shr { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        25 => Op::UShr { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        26 => Op::BitAnd { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        27 => Op::BitOr { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        28 => Op::BitXor { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        29 => Op::Lt { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        30 => Op::Le { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        31 => Op::Gt { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        32 => Op::Ge { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        33 => Op::Eq { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        34 => Op::Ne { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        35 => Op::StrictEq { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        36 => Op::StrictNe { dst: r.u16()?, a: r.u16()?, b: r.u16()? },
        37 => Op::Jump { target: r.u32()? },
        38 => Op::JumpIfFalse { cond: r.u16()?, target: r.u32()? },
        39 => Op::JumpIfTrue { cond: r.u16()?, target: r.u32()? },
        40 => Op::JumpIfNullish { cond: r.u16()?, target: r.u32()? },
        41 => Op::LtImmJumpFalse { a: r.u16()?, imm: r.i32()?, target: r.u32()? },
        42 => Op::NewObj { dst: r.u16()? },
        43 => Op::NewArr { dst: r.u16()?, start: r.u16()?, count: r.u16()? },
        44 => { let dst = r.u16()?; let obj = r.u16()?; let s = r.str()?; let ic = r.u16()?; Op::GetById { dst, obj, name: atoms.intern(&s), ic } }
        45 => { let obj = r.u16()?; let s = r.str()?; let val = r.u16()?; let ic = r.u16()?; Op::SetById { obj, name: atoms.intern(&s), val, ic } }
        46 => Op::GetByVal { dst: r.u16()?, obj: r.u16()?, key: r.u16()? },
        47 => Op::SetByVal { obj: r.u16()?, key: r.u16()?, val: r.u16()? },
        48 => { let dst = r.u16()?; let obj = r.u16()?; let s = r.str()?; Op::DeleteById { dst, obj, name: atoms.intern(&s) } }
        49 => Op::DeleteByVal { dst: r.u16()?, obj: r.u16()?, key: r.u16()? },
        50 => Op::Closure { dst: r.u16()?, fn_idx: r.u16()? },
        51 => Op::Call { dst: r.u16()?, callee: r.u16()?, this_reg: r.u16()?, arg_start: r.u16()?, argc: r.u16()? },
        52 => Op::CallSpread { dst: r.u16()?, callee: r.u16()?, this_reg: r.u16()?, args_arr: r.u16()? },
        53 => Op::New { dst: r.u16()?, ctor: r.u16()?, arg_start: r.u16()?, argc: r.u16()? },
        54 => Op::NewSpread { dst: r.u16()?, ctor: r.u16()?, args_arr: r.u16()? },
        55 => Op::Ret { src: r.u16()? },
        56 => Op::PushTry { catch_pc: r.u32()?, err_reg: r.u16()? },
        57 => Op::PopTry,
        58 => Op::Throw { src: r.u16()? },
        59 => Op::Await { dst: r.u16()?, src: r.u16()? },
        60 => Op::NewRegExp { dst: r.u16()?, pat: r.u16()?, flags: r.u16()? },
        61 => Op::ForInKeys { dst: r.u16()?, obj: r.u16()? },
        62 => Op::InstanceOf { dst: r.u16()?, obj: r.u16()?, ctor: r.u16()? },
        63 => Op::HasProp { dst: r.u16()?, key: r.u16()?, obj: r.u16()? },
        64 => Op::Yield { dst: r.u16()?, src: r.u16()? },
        65 => Op::GetIter { dst: r.u16()?, src: r.u16()? },
        66 => Op::IterNext { dst_val: r.u16()?, dst_done: r.u16()?, iter: r.u16()? },
        67 => Op::IterClose { iter: r.u16()? },
        68 => Op::ToPropKey { dst: r.u16()?, src: r.u16()? },
        69 => Op::CloseUpval { reg: r.u16()? },
        70 => Op::LoadArguments { dst: r.u16()? },
        71 => Op::LoadTdz { dst: r.u16()? },
        72 => Op::CheckTdz { reg: r.u16()? },
        73 => { let dst = r.u16()?; let s = r.str()?; Op::TypeOfGlobal { dst, name: atoms.intern(&s) } }
        74 => Op::ArrPush { arr: r.u16()?, val: r.u16()? },
        75 => Op::LoadSelf { dst: r.u16()? },
        76 => Op::LoadNewTarget { dst: r.u16()? },
        77 => Op::RequireObj { src: r.u16()? },
        78 => Op::TailCall { callee: r.u16()?, this_reg: r.u16()?, arg_start: r.u16()?, argc: r.u16()? },
        79 => Op::PushWith { obj: r.u16()? },
        80 => Op::PopWith,
        81 => Op::LoadRest { dst: r.u16()?, start: r.u16()? },
        82 => { let dst = r.u16()?; let s = r.str()?; Op::DeleteGlobal { dst, name: atoms.intern(&s) } }
        83 => Op::UpdateLocal { dst: r.u16()?, reg: r.u16()?, delta: r.u8()? as i8, is_prefix: r.u8()? != 0 },
        _ => return Err(String::from("Unknown bytecode op tag")),
    })
}

fn write_const(w: &mut Writer, v: Value) {
    if v.is_undefined() {
        w.u8(0);
    } else if v.is_null() {
        w.u8(1);
    } else if let Some(b) = v.as_bool() {
        w.u8(2);
        w.u8(u8::from(b));
    } else if let Some(i) = v.as_i32() {
        w.u8(3);
        w.i32(i);
    } else if let Some(f) = v.as_f64() {
        w.u8(4);
        w.u64(f.to_bits());
    } else if let Some(s) = v.as_string() {
        w.u8(5);
        w.str(&s.to_rust_string());
    } else {
        w.u8(0);
    }
}

fn read_const(r: &mut Reader<'_>, heap: &mut GcHeap) -> Result<Value, String> {
    Ok(match r.u8()? {
        0 => Value::UNDEFINED,
        1 => Value::NULL,
        2 => Value::from_bool(r.u8()? != 0),
        3 => Value::from_i32(r.i32()?),
        4 => Value::from_f64(f64::from_bits(r.u64()?)),
        5 => {
            let s = r.str()?;
            JsString::from_str_alloc(heap, &s).as_value()
        }
        _ => return Err(String::from("Invalid constant tag")),
    })
}

fn write_fn_template(w: &mut Writer, t: &FnTemplate, atoms: &AtomTable) {
    w.str(&t.name);
    w.u16(t.arity);
    w.u16(t.fn_length);
    w.u16(t.max_regs);
    let flags = u8::from(t.is_async)
        | (u8::from(t.is_generator) << 1)
        | (u8::from(t.is_strict) << 2)
        | (u8::from(t.is_class_ctor) << 3)
        | (u8::from(t.lazy) << 4);
    w.u8(flags);
    w.u16(t.ic_count);
    w.u32(t.ops.len() as u32);
    for op in t.ops.iter() {
        write_op(w, op, atoms);
    }
    w.u32(t.consts.len() as u32);
    for &c in t.consts.iter() {
        write_const(w, c);
    }
    w.u32(t.upvalues.len() as u32);
    for uv in &t.upvalues {
        w.u8(u8::from(uv.is_local));
        w.u16(uv.index);
    }
    w.u32(t.nested_fns.len() as u32);
    for nf in t.nested_fns.iter() {
        write_fn_template(w, nf, atoms);
    }
    if t.lazy {
        w.str(t.source.as_deref().unwrap_or(""));
    }
}

fn read_fn_template(
    r: &mut Reader<'_>,
    heap: &mut GcHeap,
    atoms: &mut AtomTable,
) -> Result<FnTemplate, String> {
    let name = r.str()?;
    let arity = r.u16()?;
    let fn_length = r.u16()?;
    let max_regs = r.u16()?;
    let flags = r.u8()?;
    let ic_count = r.u16()?;
    let ops_len = r.u32()? as usize;
    if ops_len > r.remaining() {
        return Err(String::from("Bytecode ops_len exceeds remaining bytes"));
    }
    let mut ops = Vec::with_capacity(ops_len.min(4096));
    for _ in 0..ops_len {
        ops.push(read_op(r, atoms)?);
    }
    let consts_len = r.u32()? as usize;
    if consts_len > r.remaining() {
        return Err(String::from("Bytecode consts_len exceeds remaining bytes"));
    }
    let mut consts = Vec::with_capacity(consts_len.min(4096));
    for _ in 0..consts_len {
        consts.push(read_const(r, heap)?);
    }
    let uvs_len = r.u32()? as usize;
    if uvs_len > r.remaining() {
        return Err(String::from("Bytecode uvs_len exceeds remaining bytes"));
    }
    let mut upvalues = Vec::with_capacity(uvs_len.min(1024));
    for _ in 0..uvs_len {
        upvalues.push(UpvalueDesc {
            is_local: r.u8()? != 0,
            index: r.u16()?,
        });
    }
    let nf_len = r.u32()? as usize;
    if nf_len > r.remaining() {
        return Err(String::from("Bytecode nf_len exceeds remaining bytes"));
    }
    let mut nested_fns = Vec::with_capacity(nf_len.min(1024));
    for _ in 0..nf_len {
        nested_fns.push(read_fn_template(r, heap, atoms)?);
    }
    let lazy = (flags & 16) != 0;
    let source = if lazy { Some(r.str()?) } else { None };
    Ok(FnTemplate {
        name,
        arity,
        fn_length,
        max_regs,
        is_async: (flags & 1) != 0,
        is_generator: (flags & 2) != 0,
        is_strict: (flags & 4) != 0,
        is_class_ctor: (flags & 8) != 0,
        lazy,
        ops: alloc::sync::Arc::new(ops),
        consts: alloc::sync::Arc::new(consts),
        upvalues,
        nested_fns: alloc::sync::Arc::new(nested_fns),
        ic_count,
        line_table: alloc::sync::Arc::new(Vec::new()),
        col_table: alloc::sync::Arc::new(Vec::new()),
        source,
        module_url: None,
    })
}

/// Serializes a full `CodeBlock` (ops, constants, atoms, upvalues, nested functions).
pub fn encode_code_block(cb: &CodeBlock, atoms: &AtomTable) -> Vec<u8> {
    let mut w = Writer::new();
    w.buf.extend_from_slice(MAGIC);
    w.str(&cb.name);
    w.u16(cb.arity);
    w.u16(cb.fn_length);
    w.u16(cb.max_regs);
    let flags = u8::from(cb.is_async)
        | (u8::from(cb.is_generator) << 1)
        | (u8::from(cb.is_strict) << 2)
        | (u8::from(cb.is_class_ctor) << 3)
        | (u8::from(cb.lazy) << 4);
    w.u8(flags);
    w.u16(cb.feedback.len() as u16);
    w.u32(cb.ops.len() as u32);
    for op in cb.ops.iter() {
        write_op(&mut w, op, atoms);
    }
    w.u32(cb.consts.len() as u32);
    for &c in cb.consts.iter() {
        write_const(&mut w, c);
    }
    w.u32(cb.upvalues.len() as u32);
    for uv in &cb.upvalues {
        w.u8(u8::from(uv.is_local));
        w.u16(uv.index);
    }
    w.u32(cb.nested_fns.len() as u32);
    for nf in cb.nested_fns.iter() {
        write_fn_template(&mut w, nf, atoms);
    }
    w.buf
}

/// Deserializes a full `CodeBlock` into `heap` without re-parsing or re-compiling JS source.
pub fn decode_code_block(
    bytes: &[u8],
    heap: &mut GcHeap,
    atoms: &mut AtomTable,
) -> Result<GcPtr<CodeBlock>, String> {
    let mut r = Reader::new(bytes);
    if r.take(8)? != MAGIC {
        return Err(String::from("Invalid AeroJS bytecode magic"));
    }
    let name = r.str()?;
    let arity = r.u16()?;
    let fn_length = r.u16()?;
    let max_regs = r.u16()?;
    let flags = r.u8()?;
    let ic_count = r.u16()? as usize;
    let ops_len = r.u32()? as usize;
    if ops_len > r.remaining() {
        return Err(String::from("Bytecode ops_len exceeds remaining bytes"));
    }
    let mut ops = Vec::with_capacity(ops_len.min(4096));
    for _ in 0..ops_len {
        ops.push(read_op(&mut r, atoms)?);
    }
    let consts_len = r.u32()? as usize;
    if consts_len > r.remaining() {
        return Err(String::from("Bytecode consts_len exceeds remaining bytes"));
    }
    let mut consts = Vec::with_capacity(consts_len.min(4096));
    for _ in 0..consts_len {
        consts.push(read_const(&mut r, heap)?);
    }
    let uvs_len = r.u32()? as usize;
    if uvs_len > r.remaining() {
        return Err(String::from("Bytecode uvs_len exceeds remaining bytes"));
    }
    let mut upvalues = Vec::with_capacity(uvs_len.min(1024));
    for _ in 0..uvs_len {
        upvalues.push(UpvalueDesc {
            is_local: r.u8()? != 0,
            index: r.u16()?,
        });
    }
    let nf_len = r.u32()? as usize;
    if nf_len > r.remaining() {
        return Err(String::from("Bytecode nf_len exceeds remaining bytes"));
    }
    let mut nested_fns = Vec::with_capacity(nf_len.min(1024));
    for _ in 0..nf_len {
        nested_fns.push(read_fn_template(&mut r, heap, atoms)?);
    }
    Ok(heap.alloc(
        GcKind::CodeBlock,
        CodeBlock {
            name,
            arity,
            fn_length,
            max_regs,
            is_async: (flags & 1) != 0,
            is_generator: (flags & 2) != 0,
            is_strict: (flags & 4) != 0,
            is_class_ctor: (flags & 8) != 0,
            lazy: (flags & 16) != 0,
            ops: alloc::sync::Arc::new(ops),
            consts: alloc::sync::Arc::new(consts),
            upvalues,
            nested_fns: alloc::sync::Arc::new(nested_fns),
            feedback: vec![FeedbackSlot::Uninitialized; ic_count],
            line_table: alloc::sync::Arc::new(Vec::new()),
            col_table: alloc::sync::Arc::new(Vec::new()),
            hot_count: 0,
            jit_attempted: false,
            value_jit_attempted: false,
            jit_code: None,
            value_jit_code: None,
            source: None,
            module_url: None,
        },
    ))
}
