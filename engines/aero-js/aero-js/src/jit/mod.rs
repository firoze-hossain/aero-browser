//! Multi-Tier Baseline & Optimizing JIT Backend (Tier 1 Baseline + Tier 2 Optimizing IR).
//! Per §1.5: `#[allow(unsafe_code)]` is permitted only on `heap`, `jit`, and `value`.
//! Compiles hot integer-arithmetic functions (including loops and recursive functions)
//! directly into executable x86_64 or ARM64 (aarch64) machine code on Linux (`std` feature).

pub mod value_jit;
pub use value_jit::{try_compile_value_tier, CompiledValueJit, JitRuntimeCtx, JitValueVtable};

use crate::bytecode::CodeBlock;
#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
use crate::bytecode::Op;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitTier {
    Baseline = 1,
    Optimizing = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitBailout {
    StackOverflow = 1,
    Deopt = 2,
}

pub struct JitConfig {
    pub baseline_threshold: u32,
    pub optimizing_threshold: u32,
}

impl Default for JitConfig {
    fn default() -> Self {
        Self {
            baseline_threshold: 8,
            optimizing_threshold: 64,
        }
    }
}

#[derive(Clone, Copy)]
pub struct CompiledJit {
    pub ptr: *const u8,
    pub len: usize,
    pub tier: JitTier,
}

impl CompiledJit {
    /// Invoke compiled `i32` native function with 0..=4 arguments.
    /// # Safety
    /// `self.ptr` must point to valid executable machine code following the platform C ABI.
    #[cfg(all(
        feature = "jit",
        feature = "std",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    ))]
    pub unsafe fn call_i32_args(&self, args: &[i32]) -> Result<i32, JitBailout> {
        let mut bailout = 0u8;
        let f: extern "C" fn(i32, i32, i32, i32, i32, *mut u8) -> i32 =
            unsafe { core::mem::transmute(self.ptr) };
        let a0 = args.first().copied().unwrap_or(0);
        let a1 = args.get(1).copied().unwrap_or(0);
        let a2 = args.get(2).copied().unwrap_or(0);
        let a3 = args.get(3).copied().unwrap_or(0);
        let res = f(a0, a1, a2, a3, 0, &mut bailout as *mut u8);
        match bailout {
            0 => Ok(res),
            1 => Err(JitBailout::StackOverflow),
            _ => Err(JitBailout::Deopt),
        }
    }

    #[cfg(not(all(
        feature = "jit",
        feature = "std",
        any(target_arch = "x86_64", target_arch = "aarch64"),
        target_os = "linux"
    )))]
    pub unsafe fn call_i32_args(&self, _args: &[i32]) -> Result<i32, JitBailout> {
        Ok(0)
    }

    /// Invoke compiled unary `i32 -> i32` native function.
    /// # Safety
    /// `self.ptr` must point to valid executable machine code following the platform C ABI.
    pub unsafe fn call_i32(&self, arg0: i32) -> Result<i32, JitBailout> {
        unsafe { self.call_i32_args(&[arg0]) }
    }
}

/// Checks whether a `CodeBlock` is eligible for JIT compilation and returns its ops.
#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
fn check_jit_eligible(code: &CodeBlock, max_regs_limit: u16) -> bool {
    if code.arity > 4
        || code.is_async
        || code.is_generator
        || !code.upvalues.is_empty()
        || code.max_regs > max_regs_limit
    {
        return false;
    }
    let mut self_global = None;
    let mut bool_regs = alloc::vec![false; max_regs_limit as usize];
    for (idx, op) in code.ops.iter().enumerate() {
        match *op {
            Op::Lt { dst, .. }
            | Op::LtImm { dst, .. }
            | Op::Le { dst, .. }
            | Op::Gt { dst, .. }
            | Op::Ge { dst, .. }
            | Op::Not { dst, .. } => {
                if (dst as usize) < bool_regs.len() {
                    bool_regs[dst as usize] = true;
                }
            }
            Op::LoadI32 { dst, .. }
            | Op::LoadUndef { dst }
            | Op::Add { dst, .. }
            | Op::AddImm { dst, .. }
            | Op::Sub { dst, .. }
            | Op::SubImm { dst, .. }
            | Op::Mul { dst, .. }
            | Op::Mod { dst, .. }
            | Op::BitAnd { dst, .. }
            | Op::BitOr { dst, .. }
            | Op::BitXor { dst, .. }
            | Op::Shl { dst, .. }
            | Op::Shr { dst, .. }
            | Op::UShr { dst, .. }
            | Op::Neg { dst, .. }
            | Op::Call { dst, .. } => {
                if (dst as usize) < bool_regs.len() {
                    bool_regs[dst as usize] = false;
                }
            }
            Op::Move { dst, src } => {
                if (dst as usize) < bool_regs.len() && (src as usize) < bool_regs.len() {
                    bool_regs[dst as usize] = bool_regs[src as usize];
                }
            }
            Op::Ret { src } => {
                if (src as usize) < bool_regs.len() && bool_regs[src as usize] {
                    return false;
                }
            }
            _ => {}
        }
        match *op {
            Op::LoadI32 { .. }
            | Op::Move { .. }
            | Op::Add { .. }
            | Op::AddImm { .. }
            | Op::UpdateLocal { .. }
            | Op::Sub { .. }
            | Op::SubImm { .. }
            | Op::Mul { .. }
            | Op::Mod { .. }
            | Op::BitAnd { .. }
            | Op::BitOr { .. }
            | Op::BitXor { .. }
            | Op::Shl { .. }
            | Op::Shr { .. }
            | Op::UShr { .. }
            | Op::Neg { .. }
            | Op::Lt { .. }
            | Op::LtImm { .. }
            | Op::Le { .. }
            | Op::Gt { .. }
            | Op::Ge { .. }
            | Op::Jump { .. }
            | Op::JumpIfFalse { .. }
            | Op::JumpIfTrue { .. }
            | Op::LtImmJumpFalse { .. }
            | Op::Ret { .. } => {}
            Op::LoadUndef { dst }
                if !code
                    .ops
                    .iter()
                    .any(|o| matches!(*o, Op::Ret { src } if src == dst))
                    || (idx >= 1
                        && idx + 2 == code.ops.len()
                        && matches!(code.ops[idx - 1], Op::Ret { .. } | Op::Jump { .. })
                        && matches!(code.ops[idx + 1], Op::Ret { src } if src == dst)) => {}
            Op::GetGlobal { dst, name, .. } => {
                // Only treat GetGlobal as a self-recursive callee if it is not returned directly
                // and is actually invoked by an Op::Call in this function.
                let is_called = code.ops[idx + 1..]
                    .iter()
                    .any(|o| matches!(*o, Op::Call { callee, .. } if callee == dst));
                if !is_called {
                    return false;
                }
                if self_global.is_none() {
                    self_global = Some(name);
                } else if self_global != Some(name) {
                    return false;
                }
            }
            Op::CloseUpval { .. } if code.nested_fns.is_empty() => {}
            Op::Call { argc, .. } if argc <= 4 => {}
            _ => return false,
        }
    }
    true
}

/// Tier-2 Optimizing IR passes:
/// 1. Local constant propagation & folding (including constant branch folding).
/// 2. Algebraic simplification & strength reduction (`* 2^k -> << k`, `+ 0 -> Move`, `x ^ x -> 0`).
/// 3. Copy propagation & intra-block dead-code elimination (DCE).
/// 4. Jump target remapping.
#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
pub fn optimize_ops_tier2(ops: &[Op], max_regs: u16) -> alloc::vec::Vec<Op> {
    let n = ops.len();
    let num_regs = (max_regs as usize).min(64).max(1);
    let mut is_label = alloc::vec![false; n + 1];
    for &op in ops {
        match op {
            Op::Jump { target }
            | Op::JumpIfFalse { target, .. }
            | Op::JumpIfTrue { target, .. }
            | Op::LtImmJumpFalse { target, .. } => {
                if (target as usize) <= n {
                    is_label[target as usize] = true;
                }
            }
            _ => {}
        }
    }

    let mut cur: alloc::vec::Vec<Option<Op>> = ops.iter().copied().map(Some).collect();
    let mut consts: alloc::vec::Vec<Option<i32>> = alloc::vec![None; num_regs];
    let mut copy_of: alloc::vec::Vec<Option<u16>> = alloc::vec![None; num_regs];

    let invalidate_reg = |r: u16, consts: &mut [Option<i32>], copy_of: &mut [Option<u16>]| {
        let ru = r as usize;
        if ru < consts.len() {
            consts[ru] = None;
            copy_of[ru] = None;
        }
        for slot in copy_of.iter_mut() {
            if *slot == Some(r) {
                *slot = None;
            }
        }
    };

    let resolve_copy = |r: u16, copy_of: &[Option<u16>]| -> u16 {
        let mut cur_r = r;
        for _ in 0..4 {
            if let Some(Some(prev)) = copy_of.get(cur_r as usize) {
                cur_r = *prev;
            } else {
                break;
            }
        }
        cur_r
    };

    // Pass 1 + 2: Constant propagation/folding, strength reduction, copy propagation.
    for pc in 0..n {
        if is_label[pc] {
            consts.fill(None);
            copy_of.fill(None);
        }
        let Some(op) = cur[pc] else { continue };
        let cval = |r: u16, consts: &[Option<i32>]| -> Option<i32> {
            consts.get(r as usize).copied().flatten()
        };

        let new_op = match op {
            Op::LoadI32 { dst, val } => {
                invalidate_reg(dst, &mut consts, &mut copy_of);
                if (dst as usize) < num_regs {
                    consts[dst as usize] = Some(val);
                }
                Some(Op::LoadI32 { dst, val })
            }
            Op::LoadUndef { dst } | Op::LoadNull { dst } => {
                invalidate_reg(dst, &mut consts, &mut copy_of);
                if (dst as usize) < num_regs {
                    consts[dst as usize] = Some(0);
                }
                Some(op)
            }
            Op::LoadBool { dst, val } => {
                invalidate_reg(dst, &mut consts, &mut copy_of);
                if (dst as usize) < num_regs {
                    consts[dst as usize] = Some(i32::from(val));
                }
                Some(op)
            }
            Op::Move { dst, src } => {
                let src = resolve_copy(src, &copy_of);
                if dst == src {
                    None
                } else if let Some(v) = cval(src, &consts) {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs {
                        consts[dst as usize] = Some(v);
                    }
                    Some(Op::LoadI32 { dst, val: v })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs {
                        copy_of[dst as usize] = Some(src);
                    }
                    Some(Op::Move { dst, src })
                }
            }
            Op::Add { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va.wrapping_add(vb);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                    }
                    (Some(0), _) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == b { None } else { Some(Op::Move { dst, src: b }) }
                    }
                    (_, Some(vb)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::AddImm { dst, a, imm: vb })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Add { dst, a, b })
                    }
                }
            }
            Op::AddImm { dst, a, imm } => {
                let a = resolve_copy(a, &copy_of);
                if let Some(va) = cval(a, &consts) {
                    let v = va.wrapping_add(imm);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                    Some(Op::LoadI32 { dst, val: v })
                } else if imm == 0 {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::AddImm { dst, a, imm })
                }
            }
            Op::Sub { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va.wrapping_sub(vb);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    _ if a == b => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(0); }
                        Some(Op::LoadI32 { dst, val: 0 })
                    }
                    (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                    }
                    (_, Some(vb)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::SubImm { dst, a, imm: vb })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Sub { dst, a, b })
                    }
                }
            }
            Op::SubImm { dst, a, imm } => {
                let a = resolve_copy(a, &copy_of);
                if let Some(va) = cval(a, &consts) {
                    let v = va.wrapping_sub(imm);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                    Some(Op::LoadI32 { dst, val: v })
                } else if imm == 0 {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::SubImm { dst, a, imm })
                }
            }
            Op::Mul { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va.wrapping_mul(vb);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    (Some(0), _) | (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(0); }
                        Some(Op::LoadI32 { dst, val: 0 })
                    }
                    (_, Some(1)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                    }
                    (Some(1), _) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == b { None } else { Some(Op::Move { dst, src: b }) }
                    }
                    (_, Some(2)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Add { dst, a, b: a })
                    }
                    (Some(2), _) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Add { dst, a: b, b })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Mul { dst, a, b })
                    }
                }
            }
            Op::BitAnd { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va & vb;
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    (Some(0), _) | (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(0); }
                        Some(Op::LoadI32 { dst, val: 0 })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::BitAnd { dst, a, b })
                    }
                }
            }
            Op::BitOr { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va | vb;
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                    }
                    (Some(0), _) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == b { None } else { Some(Op::Move { dst, src: b }) }
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::BitOr { dst, a, b })
                    }
                }
            }
            Op::BitXor { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va ^ vb;
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    _ if a == b => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(0); }
                        Some(Op::LoadI32 { dst, val: 0 })
                    }
                    (_, Some(0)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if dst == a { None } else { Some(Op::Move { dst, src: a }) }
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::BitXor { dst, a, b })
                    }
                }
            }
            Op::Shl { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va.wrapping_shl((vb as u32) & 31);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Shl { dst, a, b })
                    }
                }
            }
            Op::Shr { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = va.wrapping_shr((vb as u32) & 31);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Shr { dst, a, b })
                    }
                }
            }
            Op::UShr { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let v = ((va as u32).wrapping_shr((vb as u32) & 31)) as i32;
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(v); }
                        Some(Op::LoadI32 { dst, val: v })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::UShr { dst, a, b })
                    }
                }
            }
            Op::Neg { dst, src } => {
                let src = resolve_copy(src, &copy_of);
                if let Some(v) = cval(src, &consts) {
                    let res = v.wrapping_neg();
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Neg { dst, src })
                }
            }
            Op::Not { dst, src } => {
                let src = resolve_copy(src, &copy_of);
                if let Some(v) = cval(src, &consts) {
                    let res = i32::from(v == 0);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Not { dst, src })
                }
            }
            Op::Lt { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                match (cval(a, &consts), cval(b, &consts)) {
                    (Some(va), Some(vb)) => {
                        let res = i32::from(va < vb);
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                        Some(Op::LoadI32 { dst, val: res })
                    }
                    (_, Some(vb)) => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::LtImm { dst, a, imm: vb })
                    }
                    _ => {
                        invalidate_reg(dst, &mut consts, &mut copy_of);
                        Some(Op::Lt { dst, a, b })
                    }
                }
            }
            Op::LtImm { dst, a, imm } => {
                let a = resolve_copy(a, &copy_of);
                if let Some(va) = cval(a, &consts) {
                    let res = i32::from(va < imm);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::LtImm { dst, a, imm })
                }
            }
            Op::Le { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                if let (Some(va), Some(vb)) = (cval(a, &consts), cval(b, &consts)) {
                    let res = i32::from(va <= vb);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Le { dst, a, b })
                }
            }
            Op::Gt { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                if let (Some(va), Some(vb)) = (cval(a, &consts), cval(b, &consts)) {
                    let res = i32::from(va > vb);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Gt { dst, a, b })
                }
            }
            Op::Ge { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                if let (Some(va), Some(vb)) = (cval(a, &consts), cval(b, &consts)) {
                    let res = i32::from(va >= vb);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Ge { dst, a, b })
                }
            }
            Op::Eq { dst, a, b } | Op::StrictEq { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                if let (Some(va), Some(vb)) = (cval(a, &consts), cval(b, &consts)) {
                    let res = i32::from(va == vb);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: res })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Eq { dst, a, b })
                }
            }
            Op::Ne { dst, a, b } | Op::StrictNe { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                if let (Some(va), Some(vb)) = (cval(a, &consts), cval(b, &consts)) {
                    let res = i32::from(va != vb);
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    if (dst as usize) < num_regs { consts[dst as usize] = Some(res); }
                    Some(Op::LoadI32 { dst, val: v_or(res) })
                } else {
                    invalidate_reg(dst, &mut consts, &mut copy_of);
                    Some(Op::Ne { dst, a, b })
                }
            }
            Op::Div { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                invalidate_reg(dst, &mut consts, &mut copy_of);
                Some(Op::Div { dst, a, b })
            }
            Op::Mod { dst, a, b } => {
                let a = resolve_copy(a, &copy_of);
                let b = resolve_copy(b, &copy_of);
                invalidate_reg(dst, &mut consts, &mut copy_of);
                Some(Op::Mod { dst, a, b })
            }
            Op::JumpIfFalse { cond, target } => {
                let cond = resolve_copy(cond, &copy_of);
                let out = match cval(cond, &consts) {
                    Some(0) => Some(Op::Jump { target }),
                    Some(_) => None,
                    None => Some(Op::JumpIfFalse { cond, target }),
                };
                consts.fill(None);
                copy_of.fill(None);
                out
            }
            Op::JumpIfTrue { cond, target } => {
                let cond = resolve_copy(cond, &copy_of);
                let out = match cval(cond, &consts) {
                    Some(0) => None,
                    Some(_) => Some(Op::Jump { target }),
                    None => Some(Op::JumpIfTrue { cond, target }),
                };
                consts.fill(None);
                copy_of.fill(None);
                out
            }
            Op::Jump { target } => {
                consts.fill(None);
                copy_of.fill(None);
                Some(Op::Jump { target })
            }
            Op::LtImmJumpFalse { a, imm, target } => {
                let a = resolve_copy(a, &copy_of);
                let out = match cval(a, &consts) {
                    Some(va) if va < imm => None,
                    Some(_) => Some(Op::Jump { target }),
                    None => Some(Op::LtImmJumpFalse { a, imm, target }),
                };
                consts.fill(None);
                copy_of.fill(None);
                out
            }
            Op::Call {
                dst,
                callee,
                this_reg,
                arg_start,
                argc,
            } => {
                invalidate_reg(dst, &mut consts, &mut copy_of);
                Some(Op::Call {
                    dst,
                    callee,
                    this_reg,
                    arg_start,
                    argc,
                })
            }
            Op::GetGlobal { dst, name, ic } => {
                invalidate_reg(dst, &mut consts, &mut copy_of);
                Some(Op::GetGlobal { dst, name, ic })
            }
            Op::UpdateLocal {
                dst,
                reg,
                delta,
                is_prefix,
            } => {
                invalidate_reg(reg, &mut consts, &mut copy_of);
                invalidate_reg(dst, &mut consts, &mut copy_of);
                Some(Op::UpdateLocal {
                    dst,
                    reg,
                    delta,
                    is_prefix,
                })
            }
            Op::Ret { src } => {
                let src = resolve_copy(src, &copy_of);
                consts.fill(None);
                copy_of.fill(None);
                Some(Op::Ret { src })
            }
            other => Some(other),
        };
        cur[pc] = new_op;
    }

    // Pass 3: Intra-block backward Dead-Code Elimination (DCE).
    let mut live: alloc::vec::Vec<bool> = alloc::vec![true; num_regs];
    for pc in (0..n).rev() {
        let Some(op) = cur[pc] else { continue };
        match op {
            Op::Jump { .. }
            | Op::JumpIfFalse { .. }
            | Op::JumpIfTrue { .. }
            | Op::LtImmJumpFalse { .. }
            | Op::Call { .. } => {
                live.fill(true);
            }
            Op::Ret { src } => {
                live.fill(false);
                if (src as usize) < num_regs {
                    live[src as usize] = true;
                }
            }
            Op::LoadI32 { dst, .. }
            | Op::LoadUndef { dst }
            | Op::LoadNull { dst }
            | Op::LoadBool { dst, .. } => {
                if (dst as usize) < num_regs && !live[dst as usize] {
                    cur[pc] = None;
                } else if (dst as usize) < num_regs {
                    live[dst as usize] = false;
                }
            }
            Op::Move { dst, src } | Op::Neg { dst, src } | Op::Not { dst, src } => {
                if (dst as usize) < num_regs && !live[dst as usize] {
                    cur[pc] = None;
                } else {
                    if (dst as usize) < num_regs { live[dst as usize] = false; }
                    if (src as usize) < num_regs { live[src as usize] = true; }
                }
            }
            Op::AddImm { dst, a, .. }
            | Op::SubImm { dst, a, .. }
            | Op::LtImm { dst, a, .. } => {
                if (dst as usize) < num_regs && !live[dst as usize] {
                    cur[pc] = None;
                } else {
                    if (dst as usize) < num_regs { live[dst as usize] = false; }
                    if (a as usize) < num_regs { live[a as usize] = true; }
                }
            }
            Op::Add { dst, a, b }
            | Op::Sub { dst, a, b }
            | Op::Mul { dst, a, b }
            | Op::BitAnd { dst, a, b }
            | Op::BitOr { dst, a, b }
            | Op::BitXor { dst, a, b }
            | Op::Shl { dst, a, b }
            | Op::Shr { dst, a, b }
            | Op::UShr { dst, a, b }
            | Op::Eq { dst, a, b }
            | Op::StrictEq { dst, a, b }
            | Op::Ne { dst, a, b }
            | Op::StrictNe { dst, a, b }
            | Op::Lt { dst, a, b }
            | Op::Le { dst, a, b }
            | Op::Gt { dst, a, b }
            | Op::Ge { dst, a, b } => {
                if (dst as usize) < num_regs && !live[dst as usize] {
                    cur[pc] = None;
                } else {
                    if (dst as usize) < num_regs { live[dst as usize] = false; }
                    if (a as usize) < num_regs { live[a as usize] = true; }
                    if (b as usize) < num_regs { live[b as usize] = true; }
                }
            }
            Op::Div { dst, a, b } | Op::Mod { dst, a, b } => {
                // Div/Mod have a side effect (potential deopt on div-by-zero), so never drop.
                if (dst as usize) < num_regs { live[dst as usize] = false; }
                if (a as usize) < num_regs { live[a as usize] = true; }
                if (b as usize) < num_regs { live[b as usize] = true; }
            }
            Op::GetGlobal { .. } => {}
            Op::UpdateLocal { dst, reg, .. } => {
                if (dst as usize) < num_regs { live[dst as usize] = false; }
                if (reg as usize) < num_regs { live[reg as usize] = true; }
            }
            _ => {
                live.fill(true);
            }
        }
        if is_label[pc] {
            live.fill(true);
        }
    }

    // Pass 4: Compact & remap jump targets.
    let mut old_to_new = alloc::vec![0u32; n + 1];
    let mut out = alloc::vec::Vec::with_capacity(n);
    for pc in 0..n {
        old_to_new[pc] = out.len() as u32;
        if let Some(op) = cur[pc] {
            out.push(op);
        }
    }
    old_to_new[n] = out.len() as u32;
    for op in &mut out {
        match op {
            Op::Jump { target }
            | Op::JumpIfFalse { target, .. }
            | Op::JumpIfTrue { target, .. }
            | Op::LtImmJumpFalse { target, .. } => {
                if let Some(&mapped) = old_to_new.get(*target as usize) {
                    *target = mapped;
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
))]
#[inline]
const fn v_or(x: i32) -> i32 {
    x
}

/// Compile a hot `CodeBlock` at the requested tier (`Baseline` or `Optimizing`).
#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "x86_64",
    target_os = "linux"
))]
pub fn try_compile_tier(code: &CodeBlock, tier: JitTier) -> Option<CompiledJit> {
    if !check_jit_eligible(code, 64) {
        return None;
    }
    let optimized_ops;
    let ops: &[Op] = match tier {
        JitTier::Baseline => &code.ops,
        JitTier::Optimizing => {
            optimized_ops = optimize_ops_tier2(&code.ops, code.max_regs);
            &optimized_ops
        }
    };
    compile_x86_64(ops, code.arity, tier)
}

#[cfg(all(feature = "jit", feature = "std"))]
fn reads_r0_before_write(ops: &[Op]) -> bool {
    let mut r0_written = false;
    for &op in ops {
        let reads_r0 = match op {
            Op::Move { src, .. }
            | Op::Neg { src, .. }
            | Op::Not { src, .. }
            | Op::BitNot { src, .. }
            | Op::Ret { src } => src == 0,
            Op::AddImm { a, .. }
            | Op::SubImm { a, .. }
            | Op::LtImm { a, .. }
            | Op::LtImmJumpFalse { a, .. }
            | Op::JumpIfFalse { cond: a, .. }
            | Op::JumpIfTrue { cond: a, .. } => a == 0,
            Op::Add { a, b, .. }
            | Op::Sub { a, b, .. }
            | Op::Mul { a, b, .. }
            | Op::Div { a, b, .. }
            | Op::Mod { a, b, .. }
            | Op::Lt { a, b, .. }
            | Op::Le { a, b, .. }
            | Op::Gt { a, b, .. }
            | Op::Ge { a, b, .. }
            | Op::Eq { a, b, .. }
            | Op::StrictEq { a, b, .. }
            | Op::Ne { a, b, .. }
            | Op::StrictNe { a, b, .. }
            | Op::BitAnd { a, b, .. }
            | Op::BitOr { a, b, .. }
            | Op::BitXor { a, b, .. }
            | Op::Shl { a, b, .. }
            | Op::Shr { a, b, .. }
            | Op::UShr { a, b, .. } => a == 0 || b == 0,
            Op::UpdateLocal { reg, .. } => reg == 0,
            Op::Call { callee, arg_start, argc, .. } => {
                callee == 0 || (argc > 0 && arg_start == 0)
            }
            _ => false,
        };
        if reads_r0 && !r0_written {
            return true;
        }
        let writes_r0 = match op {
            Op::LoadI32 { dst, .. }
            | Op::LoadBool { dst, .. }
            | Op::LoadUndef { dst }
            | Op::LoadNull { dst }
            | Op::Move { dst, .. }
            | Op::Add { dst, .. }
            | Op::AddImm { dst, .. }
            | Op::Sub { dst, .. }
            | Op::SubImm { dst, .. }
            | Op::Mul { dst, .. }
            | Op::Div { dst, .. }
            | Op::Mod { dst, .. }
            | Op::Neg { dst, .. }
            | Op::Not { dst, .. }
            | Op::BitNot { dst, .. }
            | Op::Lt { dst, .. }
            | Op::LtImm { dst, .. }
            | Op::Le { dst, .. }
            | Op::Gt { dst, .. }
            | Op::Ge { dst, .. }
            | Op::Eq { dst, .. }
            | Op::StrictEq { dst, .. }
            | Op::Ne { dst, .. }
            | Op::StrictNe { dst, .. }
            | Op::BitAnd { dst, .. }
            | Op::BitOr { dst, .. }
            | Op::BitXor { dst, .. }
            | Op::Shl { dst, .. }
            | Op::Shr { dst, .. }
            | Op::UShr { dst, .. }
            | Op::GetGlobal { dst, .. }
            | Op::Call { dst, .. } => dst == 0,
            Op::UpdateLocal { dst, reg, .. } => dst == 0 || reg == 0,
            _ => false,
        };
        if writes_r0 {
            r0_written = true;
        }
    }
    false
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "x86_64",
    target_os = "linux"
))]
pub fn try_compile_tier_checked(
    code: &CodeBlock,
    tier: JitTier,
    atoms: &crate::string::AtomTable,
) -> Option<CompiledJit> {
    if reads_r0_before_write(&code.ops) {
        return None;
    }
    if code.ops.iter().any(|o| match *o {
        Op::GetGlobal { name, .. } => {
            code.name.is_empty() || code.name == "<anon>" || atoms.get(name) != code.name
        }
        _ => false,
    }) {
        return None;
    }
    try_compile_tier(code, tier)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "x86_64",
    target_os = "linux"
))]
fn compile_x86_64(ops: &[Op], arity: u16, tier: JitTier) -> Option<CompiledJit> {
    // Emit System V AMD64 ABI function:
    // `extern "C" fn(edi: a0, esi: a1, edx: a2, ecx: a3, r8d: depth, r9: *mut u8) -> eax: i32`
    // Stack frame: 544 bytes:
    //   `[rbp - 8*(r+1)]` holds 32-bit register `r` for `r in 0..64` (down to `[rbp - 512]`).
    //   `[rbp - 520]` holds recursion `depth`.
    //   `[rbp - 528]` holds `bailout_ptr`.
    let mut max_reg: u16 = arity;
    for &op in ops {
        let m = match op {
            Op::LoadI32 { dst, .. }
            | Op::LoadUndef { dst }
            | Op::LoadNull { dst }
            | Op::LoadBool { dst, .. } => dst,
            Op::Move { dst, src } | Op::Neg { dst, src } | Op::Not { dst, src } | Op::BitNot { dst, src } => dst.max(src),
            Op::AddImm { dst, a, .. } | Op::SubImm { dst, a, .. } | Op::LtImm { dst, a, .. } => dst.max(a),
            Op::UpdateLocal { dst, reg, .. } => dst.max(reg),
            Op::Add { dst, a, b }
            | Op::Sub { dst, a, b }
            | Op::Mul { dst, a, b }
            | Op::Div { dst, a, b }
            | Op::Mod { dst, a, b }
            | Op::BitAnd { dst, a, b }
            | Op::BitOr { dst, a, b }
            | Op::BitXor { dst, a, b }
            | Op::Shl { dst, a, b }
            | Op::Shr { dst, a, b }
            | Op::UShr { dst, a, b }
            | Op::Eq { dst, a, b }
            | Op::StrictEq { dst, a, b }
            | Op::Ne { dst, a, b }
            | Op::StrictNe { dst, a, b }
            | Op::Lt { dst, a, b }
            | Op::Le { dst, a, b }
            | Op::Gt { dst, a, b }
            | Op::Ge { dst, a, b } => dst.max(a).max(b),
            Op::JumpIfFalse { cond, .. } | Op::JumpIfTrue { cond, .. } | Op::LtImmJumpFalse { a: cond, .. } => cond,
            Op::Call { dst, arg_start, argc, .. } => dst.max(if argc > 0 { arg_start + argc - 1 } else { 0 }),
            Op::Ret { src } => src,
            _ => 0,
        };
        if m > max_reg {
            max_reg = m;
        }
    }
    let frame_bytes: i32 = (((max_reg as i32) + 3) * 8 + 15) & !15;
    let depth_disp: i32 = -(frame_bytes - 8);
    let bail_disp: i32 = -frame_bytes;
    let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::with_capacity(256);
    // push rbp; mov rbp, rsp; sub rsp, frame_bytes
    buf.extend_from_slice(&[0x55, 0x48, 0x89, 0xE5, 0x48, 0x81, 0xEC]);
    buf.extend_from_slice(&frame_bytes.to_le_bytes());
    // cmp r8d, 1024; jl +8; mov byte ptr [r9], 1; xor eax, eax; leave; ret
    buf.extend_from_slice(&[
        0x41, 0x81, 0xF8, 0x00, 0x04, 0x00, 0x00,
        0x7C, 0x08,
        0x41, 0xC6, 0x01, 0x01,
        0x31, 0xC0,
        0xC9, 0xC3,
    ]);
    // Store args 0..arity into reg 1..=arity (`[rbp - 16], [rbp - 24], [rbp - 32], [rbp - 40]`):
    if arity >= 1 { buf.extend_from_slice(&[0x89, 0x7D, 0xF0]); }
    if arity >= 2 { buf.extend_from_slice(&[0x89, 0x75, 0xE8]); }
    if arity >= 3 { buf.extend_from_slice(&[0x89, 0x55, 0xE0]); }
    if arity >= 4 { buf.extend_from_slice(&[0x89, 0x4D, 0xD8]); }
    // mov [rbp + depth_disp], r8d (depth); mov [rbp + bail_disp], r9 (bailout_ptr)
    buf.extend_from_slice(&[0x44, 0x89, 0x85]);
    buf.extend_from_slice(&depth_disp.to_le_bytes());
    buf.extend_from_slice(&[0x4C, 0x89, 0x8D]);
    buf.extend_from_slice(&bail_disp.to_le_bytes());

    let emit_rm_rbp = |buf: &mut alloc::vec::Vec<u8>, opcode: &[u8], mod_reg_bits: u8, r: u16| {
        buf.extend_from_slice(opcode);
        let disp = -(((r as i32) + 1) * 8);
        if (-128..=127).contains(&disp) {
            buf.push(0x45 | (mod_reg_bits << 3));
            buf.push(disp as i8 as u8);
        } else {
            buf.push(0x85 | (mod_reg_bits << 3));
            buf.extend_from_slice(&disp.to_le_bytes());
        }
    };

    let mut op_offsets = alloc::vec![0usize; ops.len() + 1];
    let mut fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut deopt_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();

    for (pc, &op) in ops.iter().enumerate() {
        op_offsets[pc] = buf.len();
        match op {
            Op::LoadI32 { dst, val } => {
                emit_rm_rbp(&mut buf, &[0xC7], 0, dst);
                buf.extend_from_slice(&val.to_le_bytes());
            }
            Op::LoadUndef { dst } | Op::LoadNull { dst } => {
                emit_rm_rbp(&mut buf, &[0xC7], 0, dst);
                buf.extend_from_slice(&0i32.to_le_bytes());
            }
            Op::LoadBool { dst, val } => {
                emit_rm_rbp(&mut buf, &[0xC7], 0, dst);
                buf.extend_from_slice(&i32::from(val).to_le_bytes());
            }
            Op::Move { dst, src } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, src); // mov eax, [rbp+src]
                emit_rm_rbp(&mut buf, &[0x89], 0, dst); // mov [rbp+dst], eax
            }
            Op::Add { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x03], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::AddImm { dst, a, imm } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                buf.push(0x05);
                buf.extend_from_slice(&imm.to_le_bytes());
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Sub { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x2B], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::SubImm { dst, a, imm } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                buf.push(0x2D);
                buf.extend_from_slice(&imm.to_le_bytes());
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Mul { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x0F, 0xAF], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Div { dst, a, b } | Op::Mod { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a); // eax = a
                emit_rm_rbp(&mut buf, &[0x8B], 1, b); // ecx = b
                // test ecx, ecx; jz deopt
                buf.extend_from_slice(&[0x85, 0xC9, 0x0F, 0x84]);
                deopt_fixups.push(buf.len());
                buf.extend_from_slice(&[0, 0, 0, 0]);
                // Check INT32_MIN / -1 overflow: cmp eax, 0x80000000; jne +9; cmp ecx, -1; je deopt
                buf.extend_from_slice(&[0x3D, 0x00, 0x00, 0x00, 0x80, 0x75, 0x09, 0x83, 0xF9, 0xFF, 0x0F, 0x84]);
                deopt_fixups.push(buf.len());
                buf.extend_from_slice(&[0, 0, 0, 0]);
                // cdq; idiv ecx
                buf.extend_from_slice(&[0x99, 0xF7, 0xF9]);
                if matches!(op, Op::Div { .. }) {
                    emit_rm_rbp(&mut buf, &[0x89], 0, dst); // eax -> dst
                } else {
                    emit_rm_rbp(&mut buf, &[0x89], 2, dst); // edx -> dst
                }
            }
            Op::BitAnd { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x23], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::BitOr { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x0B], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::BitXor { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x33], 0, b);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Shl { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x8B], 1, b);
                buf.extend_from_slice(&[0x83, 0xE1, 0x1F, 0xD3, 0xE0]); // and ecx, 31; shl eax, cl
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Shr { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x8B], 1, b);
                buf.extend_from_slice(&[0x83, 0xE1, 0x1F, 0xD3, 0xF8]); // and ecx, 31; sar eax, cl
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::UShr { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x8B], 1, b);
                buf.extend_from_slice(&[0x83, 0xE1, 0x1F, 0xD3, 0xE8]); // and ecx, 31; shr eax, cl
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Eq { dst, a, b } | Op::StrictEq { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Ne { dst, a, b } | Op::StrictNe { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x95, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Neg { dst, src } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, src);
                buf.extend_from_slice(&[0xF7, 0xD8]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Not { dst, src } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, src);
                buf.extend_from_slice(&[0x85, 0xC0, 0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Lt { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x9C, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::LtImm { dst, a, imm } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                buf.push(0x3D);
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x0F, 0x9C, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Le { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x9E, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Gt { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x9F, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Ge { dst, a, b } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                emit_rm_rbp(&mut buf, &[0x3B], 0, b);
                buf.extend_from_slice(&[0x0F, 0x9D, 0xC0, 0x0F, 0xB6, 0xC0]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Jump { target } => {
                buf.push(0xE9);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::JumpIfFalse { cond, target } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, cond);
                buf.extend_from_slice(&[0x85, 0xC0, 0x0F, 0x84]);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::JumpIfTrue { cond, target } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, cond);
                buf.extend_from_slice(&[0x85, 0xC0, 0x0F, 0x85]);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::LtImmJumpFalse { a, imm, target } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, a);
                buf.push(0x3D);
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x0F, 0x8D]);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::GetGlobal { .. } | Op::CloseUpval { .. } => {}
            Op::UpdateLocal {
                dst,
                reg,
                delta,
                is_prefix,
            } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, reg); // mov eax, [rbp+reg]
                if is_prefix {
                    buf.extend_from_slice(&[0x83, 0xC0, delta as u8]); // add eax, imm8
                    emit_rm_rbp(&mut buf, &[0x89], 0, reg);
                    if dst != reg {
                        emit_rm_rbp(&mut buf, &[0x89], 0, dst);
                    }
                } else {
                    buf.extend_from_slice(&[0x89, 0xC1, 0x83, 0xC1, delta as u8]); // mov ecx, eax; add ecx, imm8
                    emit_rm_rbp(&mut buf, &[0x89], 1, reg); // mov [rbp+reg], ecx
                    emit_rm_rbp(&mut buf, &[0x89], 0, dst); // mov [rbp+dst], eax
                }
            }
            Op::Call { dst, arg_start, argc, .. } => {
                if argc >= 1 { emit_rm_rbp(&mut buf, &[0x8B], 7, arg_start); }     // edi
                if argc >= 2 { emit_rm_rbp(&mut buf, &[0x8B], 6, arg_start + 1); } // esi
                if argc >= 3 { emit_rm_rbp(&mut buf, &[0x8B], 2, arg_start + 2); } // edx
                if argc >= 4 { emit_rm_rbp(&mut buf, &[0x8B], 1, arg_start + 3); } // ecx
                // mov r8d, [rbp + depth_disp]; inc r8d; mov r9, [rbp + bail_disp]
                buf.extend_from_slice(&[0x44, 0x8B, 0x85]);
                buf.extend_from_slice(&depth_disp.to_le_bytes());
                buf.extend_from_slice(&[0x41, 0xFF, 0xC0]);
                buf.extend_from_slice(&[0x4C, 0x8B, 0x8D]);
                buf.extend_from_slice(&bail_disp.to_le_bytes());
                buf.push(0xE8);
                let next_ip = (buf.len() + 4) as i32;
                let rel = -next_ip;
                buf.extend_from_slice(&rel.to_le_bytes());
                // mov r9, [rbp + bail_disp]; cmp byte ptr [r9], 0; je +2; leave; ret
                buf.extend_from_slice(&[0x4C, 0x8B, 0x8D]);
                buf.extend_from_slice(&bail_disp.to_le_bytes());
                buf.extend_from_slice(&[0x41, 0x80, 0x39, 0x00, 0x74, 0x02, 0xC9, 0xC3]);
                emit_rm_rbp(&mut buf, &[0x89], 0, dst);
            }
            Op::Ret { src } => {
                emit_rm_rbp(&mut buf, &[0x8B], 0, src);
                buf.extend_from_slice(&[0xC9, 0xC3]);
            }
            _ => return None,
        }
    }
    op_offsets[ops.len()] = buf.len();

    if !deopt_fixups.is_empty() {
        let deopt_off = buf.len();
        // mov r9, [rbp + bail_disp]; mov byte ptr [r9], 2; xor eax, eax; leave; ret
        buf.extend_from_slice(&[0x4C, 0x8B, 0x8D]);
        buf.extend_from_slice(&bail_disp.to_le_bytes());
        buf.extend_from_slice(&[0x41, 0xC6, 0x01, 0x02, 0x31, 0xC0, 0xC9, 0xC3]);
        for patch_at in deopt_fixups {
            let rel = (deopt_off as i32) - ((patch_at + 4) as i32);
            buf[patch_at..patch_at + 4].copy_from_slice(&rel.to_le_bytes());
        }
    }

    for (patch_at, target_pc) in fixups {
        let target_off = *op_offsets.get(target_pc)?;
        let rel = (target_off as i32) - ((patch_at + 4) as i32);
        buf[patch_at..patch_at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    let page_len = (buf.len() + 4095) & !4095;
    let ptr = unsafe {
        let addr: usize;
        core::arch::asm!(
            "syscall",
            in("rax") 9usize, // sys_mmap
            in("rdi") 0usize,
            in("rsi") page_len,
            in("rdx") 7usize,
            in("r10") 0x22usize,
            in("r8") -1isize as usize,
            in("r9") 0usize,
            lateout("rax") addr,
            out("rcx") _,
            out("r11") _,
        );
        if (addr as isize) < 0 {
            return None;
        }
        let dst_ptr = addr as *mut u8;
        core::ptr::copy_nonoverlapping(buf.as_ptr(), dst_ptr, buf.len());
        dst_ptr as *const u8
    };
    Some(CompiledJit {
        ptr,
        len: page_len,
        tier,
    })
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "aarch64",
    target_os = "linux"
))]
pub fn try_compile_tier(code: &CodeBlock, tier: JitTier) -> Option<CompiledJit> {
    if !check_jit_eligible(code, 56) {
        return None;
    }
    let optimized_ops;
    let ops: &[Op] = match tier {
        JitTier::Baseline => &code.ops,
        JitTier::Optimizing => {
            optimized_ops = optimize_ops_tier2(&code.ops, code.max_regs);
            &optimized_ops
        }
    };
    compile_aarch64(ops, code.arity, tier)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "aarch64",
    target_os = "linux"
))]
pub fn try_compile_tier_checked(
    code: &CodeBlock,
    tier: JitTier,
    atoms: &crate::string::AtomTable,
) -> Option<CompiledJit> {
    if reads_r0_before_write(&code.ops) {
        return None;
    }
    if code.ops.iter().any(|o| match *o {
        Op::GetGlobal { name, .. } => {
            code.name.is_empty() || code.name == "<anon>" || atoms.get(name) != code.name
        }
        _ => false,
    }) {
        return None;
    }
    try_compile_tier(code, tier)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    target_arch = "aarch64",
    target_os = "linux"
))]
fn compile_aarch64(ops: &[Op], arity: u16, tier: JitTier) -> Option<CompiledJit> {
    // ARM64 AAPCS64 emitter:
    // `extern "C" fn(w0: a0, w1: a1, w2: a2, w3: a3, w4: depth, x5: *mut u8) -> w0: i32`
    // Frame size: 512 bytes (`stp x29, x30, [sp, #-512]!`).
    //   `[x29, #16 + 8*r]` holds reg `r` (`r in 0..56`, up to `#456`).
    //   `[x29, #472]` holds `depth`.
    //   `[x29, #480]` holds `bailout_ptr`.
    let mut words: alloc::vec::Vec<u32> = alloc::vec::Vec::with_capacity(160);
    let emit = |buf: &mut alloc::vec::Vec<u32>, insn: u32| buf.push(insn);
    // stp x29, x30, [sp, #-512]! (imm7 = -64 = 0x40 in 7-bit signed: 0x40 => 0xA9A07BFD)
    emit(&mut words, 0xA9A07BFD);
    emit(&mut words, 0x910003FD); // mov x29, sp
    // cmp w4, #1024 ; b.lt +5 insns ; mov w9, #1 ; strb w9, [x5] ; mov w0, #0 ; ldp x29, x30, [sp], #512 ; ret
    emit(&mut words, 0x7110009F); // cmp w4, #1024
    emit(&mut words, 0x540000A4); // b.lt +5 insns
    emit(&mut words, 0x52800029); // mov w9, #1
    emit(&mut words, 0x390000A9); // strb w9, [x5]
    emit(&mut words, 0x52800000); // mov w0, #0
    emit(&mut words, 0xA8E07BFD); // ldp x29, x30, [sp], #512
    emit(&mut words, 0xD65F03C0); // ret
    // str w0..w3 into reg1..=4 ([x29, #24], #32, #40, #48); str w4, [x29, #472]; str x5, [x29, #480]
    if arity >= 1 { emit(&mut words, 0xB9001BA0); }
    if arity >= 2 { emit(&mut words, 0xB90023A1); }
    if arity >= 3 { emit(&mut words, 0xB9002BA2); }
    if arity >= 4 { emit(&mut words, 0xB90033A3); }
    emit(&mut words, 0xB901DBA4); // str w4, [x29, #472] (472/4 = 118 = 0x76 => 0x001D800 + ...)
    emit(&mut words, 0xF900F3A5); // str x5, [x29, #480] (480/8 = 60 = 0x3C)

    let reg_off = |r: u16| -> u32 { ((r as u32) + 2) * 8 };
    let mut op_offsets = alloc::vec![0usize; ops.len() + 1];
    let mut fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut deopt_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();

    for (pc, &op) in ops.iter().enumerate() {
        op_offsets[pc] = words.len();
        match op {
            Op::LoadI32 { dst, val } => {
                let imm16 = (val as u32) & 0xFFFF;
                emit(&mut words, 0x52800009 | (imm16 << 5));
                if (val as u32) >> 16 != 0 {
                    let hi16 = ((val as u32) >> 16) & 0xFFFF;
                    emit(&mut words, 0x72A00009 | (hi16 << 5));
                }
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::LoadUndef { dst } | Op::LoadNull { dst } => {
                emit(&mut words, 0x52800009);
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::LoadBool { dst, val } => {
                emit(&mut words, if val { 0x52800029 } else { 0x52800009 });
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Move { dst, src } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(src) / 4) << 10));
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Add { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x0B0A0129); // add w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Sub { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x4B0A0129); // sub w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Mul { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x1B0A7D29); // mul w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Div { dst, a, b } | Op::Mod { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10)); // w9 = a
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10)); // w10 = b
                deopt_fixups.push(words.len());
                emit(&mut words, 0x3400000A); // cbz w10, deopt
                emit(&mut words, 0x1AC9092B); // sdiv w11, w9, w10
                if matches!(op, Op::Div { .. }) {
                    emit(&mut words, 0xB90003AB | ((reg_off(dst) / 4) << 10));
                } else {
                    emit(&mut words, 0x1B0A8569); // msub w9, w11, w10, w9
                    emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
                }
            }
            Op::BitAnd { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x0A0A0129); // and w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::BitOr { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x2A0A0129); // orr w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::BitXor { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x4A0A0129); // eor w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Shl { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x1ACA2129); // lslv w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Shr { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x1ACA2929); // asrv w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::UShr { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x1ACA2529); // lsrv w9, w9, w10
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Neg { dst, src } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(src) / 4) << 10));
                emit(&mut words, 0x4B0903E9); // neg w9, w9
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Not { dst, src } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(src) / 4) << 10));
                emit(&mut words, 0x7100013F); // cmp w9, #0
                emit(&mut words, 0x1A9F17E9); // cset w9, eq
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::AddImm { dst, a, imm } if (0..=4095).contains(&imm) => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0x11000129 | ((imm as u32) << 10));
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::SubImm { dst, a, imm } if (0..=4095).contains(&imm) => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0x51000129 | ((imm as u32) << 10));
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Lt { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F); // cmp w9, w10
                emit(&mut words, 0x1A9FA7E9); // cset w9, lt
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Le { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F);
                emit(&mut words, 0x1A9FC7E9); // cset w9, le
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Gt { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F);
                emit(&mut words, 0x1A9FD7E9); // cset w9, gt
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Ge { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F);
                emit(&mut words, 0x1A9FB7E9); // cset w9, ge
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Eq { dst, a, b } | Op::StrictEq { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F);
                emit(&mut words, 0x1A9F17E9); // cset w9, eq
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Ne { dst, a, b } | Op::StrictNe { dst, a, b } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0xB94003AA | ((reg_off(b) / 4) << 10));
                emit(&mut words, 0x6B0A013F);
                emit(&mut words, 0x1A9F07E9); // cset w9, ne
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::LtImm { dst, a, imm } if (0..=4095).contains(&imm) => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0x7100013F | ((imm as u32) << 10));
                emit(&mut words, 0x1A9FA7E9);
                emit(&mut words, 0xB90003A9 | ((reg_off(dst) / 4) << 10));
            }
            Op::Jump { target } => {
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x14000000);
            }
            Op::JumpIfFalse { cond, target } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(cond) / 4) << 10));
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x34000009);
            }
            Op::JumpIfTrue { cond, target } => {
                emit(&mut words, 0xB94003A9 | ((reg_off(cond) / 4) << 10));
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x35000009);
            }
            Op::LtImmJumpFalse { a, imm, target } if (0..=4095).contains(&imm) => {
                emit(&mut words, 0xB94003A9 | ((reg_off(a) / 4) << 10));
                emit(&mut words, 0x7100013F | ((imm as u32) << 10));
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x5400000A);
            }
            Op::GetGlobal { .. } => {}
            _ => return None,
            Op::Call { dst, arg_start, argc, .. } => {
                if argc >= 1 { emit(&mut words, 0xB94003A0 | ((reg_off(arg_start) / 4) << 10)); }
                if argc >= 2 { emit(&mut words, 0xB94003A1 | ((reg_off(arg_start + 1) / 4) << 10)); }
                if argc >= 3 { emit(&mut words, 0xB94003A2 | ((reg_off(arg_start + 2) / 4) << 10)); }
                if argc >= 4 { emit(&mut words, 0xB94003A3 | ((reg_off(arg_start + 3) / 4) << 10)); }
                emit(&mut words, 0xB941DBA4); // ldr w4, [x29, #472]
                emit(&mut words, 0x11000484); // add w4, w4, #1
                emit(&mut words, 0xF940F3A5); // ldr x5, [x29, #480]
                let bl_off = -(words.len() as i32);
                emit(&mut words, 0x94000000 | ((bl_off as u32) & 0x03FF_FFFF));
                emit(&mut words, 0xF940F3A5); // ldr x5, [x29, #480]
                emit(&mut words, 0x394000A9); // ldrb w9, [x5]
                emit(&mut words, 0x34000069); // cbz w9, +3 insns
                emit(&mut words, 0xA8E07BFD); // ldp x29, x30, [sp], #512
                emit(&mut words, 0xD65F03C0); // ret
                emit(&mut words, 0xB90003A0 | ((reg_off(dst) / 4) << 10));
            }
            Op::Ret { src } => {
                emit(&mut words, 0xB94003A0 | ((reg_off(src) / 4) << 10));
                emit(&mut words, 0xA8E07BFD);
                emit(&mut words, 0xD65F03C0);
            }
            _ => return None,
        }
    }
    op_offsets[ops.len()] = words.len();

    if !deopt_fixups.is_empty() {
        let deopt_w = words.len();
        emit(&mut words, 0xF940F3A5); // ldr x5, [x29, #480]
        emit(&mut words, 0x52800049); // mov w9, #2
        emit(&mut words, 0x390000A9); // strb w9, [x5]
        emit(&mut words, 0x52800000); // mov w0, #0
        emit(&mut words, 0xA8E07BFD); // ldp x29, x30, [sp], #512
        emit(&mut words, 0xD65F03C0); // ret
        for patch_at in deopt_fixups {
            let delta = (deopt_w as i32) - (patch_at as i32);
            let insn = words[patch_at];
            words[patch_at] = (insn & 0xFF00_001F) | (((delta as u32) & 0x7FFFF) << 5);
        }
    }

    for (patch_at, target_pc) in fixups {
        let target_w = *op_offsets.get(target_pc)?;
        let delta = (target_w as i32) - (patch_at as i32);
        let insn = words[patch_at];
        if (insn & 0xFC00_0000) == 0x1400_0000 {
            words[patch_at] = 0x1400_0000 | ((delta as u32) & 0x03FF_FFFF);
        } else {
            words[patch_at] = (insn & 0xFF00_001F) | (((delta as u32) & 0x7FFFF) << 5);
        }
    }
    let byte_len = words.len() * 4;
    let page_len = (byte_len + 4095) & !4095;
    let ptr = unsafe {
        let addr: usize;
        core::arch::asm!(
            "svc #0",
            in("x8") 222usize, // __NR_mmap on aarch64
            in("x0") 0usize,
            in("x1") page_len,
            in("x2") 7usize,
            in("x3") 0x22usize,
            in("x4") -1isize as usize,
            in("x5") 0usize,
            lateout("x0") addr,
        );
        if (addr as isize) < 0 {
            return None;
        }
        let dst_ptr = addr as *mut u8;
        core::ptr::copy_nonoverlapping(words.as_ptr() as *const u8, dst_ptr, byte_len);
        dst_ptr as *const u8
    };
    Some(CompiledJit {
        ptr,
        len: page_len,
        tier,
    })
}

#[cfg(not(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_os = "linux"
)))]
pub fn try_compile_tier(_code: &CodeBlock, _tier: JitTier) -> Option<CompiledJit> {
    None
}

pub fn try_compile_i32(code: &CodeBlock) -> Option<CompiledJit> {
    try_compile_tier(code, JitTier::Baseline)
}

pub fn invoke_jit_i32_args(jit: CompiledJit, args: &[i32]) -> Result<i32, JitBailout> {
    // SAFETY: `jit` was produced by `try_compile_tier` and follows the platform C ABI.
    unsafe { jit.call_i32_args(args) }
}

pub fn invoke_jit_i32(jit: CompiledJit, arg0: i32) -> Result<i32, JitBailout> {
    // SAFETY: `jit` was produced by `try_compile_tier` and follows the platform C ABI.
    unsafe { jit.call_i32(arg0) }
}
