//! Full NaN-boxed `Value` Multi-Arch JIT (x86_64 & aarch64) with OSR and Cross-OS W^X.
//! Supports floats, strings, objects/arrays with ICs, closures, arbitrary arity,
//! exceptions, and On-Stack Replacement (OSR) for hot loops.

use crate::bytecode::{CodeBlock, Op};
use crate::jit::JitTier;

const TAG_INT_U64: u64 = 0x7ffc_0000_0000_0000;
const VAL_UNDEFINED_U64: u64 = 0x7ffd_0000_0000_0001;
const VAL_NULL_U64: u64 = 0x7ffd_0000_0000_0002;
const VAL_FALSE_U64: u64 = 0x7ffd_0000_0000_0003;
const VAL_TRUE_U64: u64 = 0x7ffd_0000_0000_0004;

/// Host runtime function table passed to Value-JIT compiled code.
#[repr(C)]
pub struct JitValueVtable {
    pub load_k: extern "C" fn(*mut JitRuntimeCtx, u16) -> u64,
    pub get_global: extern "C" fn(*mut JitRuntimeCtx, u32, u16) -> u64,
    pub set_global: extern "C" fn(*mut JitRuntimeCtx, u64, u32, u16),
    pub add: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub sub: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub mul: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub div: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub mod_op: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub lt: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub le: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub gt: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub ge: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub eq: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub strict_eq: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub neg: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub not: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub is_truthy: extern "C" fn(u64) -> u32,
    pub new_obj: extern "C" fn(*mut JitRuntimeCtx) -> u64,
    pub new_arr: extern "C" fn(*mut JitRuntimeCtx, *const u64, u16, u16) -> u64,
    pub get_by_id: extern "C" fn(*mut JitRuntimeCtx, u64, u32, u16) -> u64,
    pub set_by_id: extern "C" fn(*mut JitRuntimeCtx, u64, u32, u64, u16),
    pub get_by_val: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub set_by_val: extern "C" fn(*mut JitRuntimeCtx, u64, u64, u64),
    pub closure: extern "C" fn(*mut JitRuntimeCtx, u16) -> u64,
    pub call: extern "C" fn(*mut JitRuntimeCtx, u64, u64, *const u64, u16) -> u64,
    pub throw_val: extern "C" fn(*mut JitRuntimeCtx, u64),
    pub check_interrupt: extern "C" fn(*mut JitRuntimeCtx),
    pub bitor: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub get_upval: extern "C" fn(*mut JitRuntimeCtx, u16) -> u64,
    pub set_upval: extern "C" fn(*mut JitRuntimeCtx, u16, u64),
    pub type_of: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub bit_and: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub new_op: extern "C" fn(*mut JitRuntimeCtx, u64, *const u64, u16) -> u64,
    pub instance_of: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub has_prop: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub type_of_global: extern "C" fn(*mut JitRuntimeCtx, u32) -> u64,
    pub bit_xor: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub shl: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub shr: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub ushr: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub bit_not: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub arr_push: extern "C" fn(*mut JitRuntimeCtx, u64, u64),
    pub push_try: extern "C" fn(*mut JitRuntimeCtx, u32, u16),
    pub pop_try: extern "C" fn(*mut JitRuntimeCtx),
    pub pop_try_on_throw: extern "C" fn(*mut JitRuntimeCtx, *mut u64) -> u32,
    pub close_upval: extern "C" fn(*mut JitRuntimeCtx, u16),
    pub delete_by_id: extern "C" fn(*mut JitRuntimeCtx, u64, u32) -> u64,
    pub delete_by_val: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub call_spread: extern "C" fn(*mut JitRuntimeCtx, u64, u64, u64) -> u64,
    pub new_spread: extern "C" fn(*mut JitRuntimeCtx, u64, u64) -> u64,
    pub new_regexp: extern "C" fn(*mut JitRuntimeCtx, u16, u16) -> u64,
    pub get_iter: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub for_in_keys: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub iter_next: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
    pub iter_close: extern "C" fn(*mut JitRuntimeCtx, u64) -> u64,
}

/// Execution context passed to Value-JIT compiled functions.
#[repr(C)]
pub struct JitRuntimeCtx {
    pub vm: *mut core::ffi::c_void,
    pub code: *const core::ffi::c_void,
    pub vtable: *const JitValueVtable,
    pub bailout: u8,
    pub deopt_pc: u32,
    pub exception: u64,
    pub closure: *const core::ffi::c_void,
    pub try_stack_base: usize,
    pub reg_base: usize,
    pub regs_ptr: *mut u64,
    pub scratch_u64: u64,
}

#[derive(Clone, Copy)]
pub struct CompiledValueJit {
    pub ptr: *const u8,
    pub len: usize,
    pub tier: JitTier,
}

impl CompiledValueJit {
    /// Invokes a compiled Value-JIT function starting at `start_pc` (0 = normal entry, >0 = OSR).
    /// # Safety
    /// `self.ptr` must point to valid W^X executable machine code and `regs` must hold at least `code.max_regs` entries.
    #[cfg(all(
        feature = "jit",
        feature = "std",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    pub unsafe fn call_value(
        &self,
        ctx: *mut JitRuntimeCtx,
        regs: *mut u64,
        start_pc: u32,
    ) -> u64 {
        let f: extern "C" fn(*mut JitRuntimeCtx, *mut u64, u32) -> u64 =
            unsafe { core::mem::transmute(self.ptr) };
        f(ctx, regs, start_pc)
    }

    #[cfg(not(all(
        feature = "jit",
        feature = "std",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    pub unsafe fn call_value(
        &self,
        _ctx: *mut JitRuntimeCtx,
        _regs: *mut u64,
        _start_pc: u32,
    ) -> u64 {
        VAL_UNDEFINED_U64
    }
}

/// Allocates W^X executable memory across Linux, macOS (MAP_JIT + pthread_jit_write_protect_np),
/// and Windows (VirtualAlloc PAGE_READWRITE -> VirtualProtect PAGE_EXECUTE_READ).
#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) fn alloc_wx_executable(code: &[u8]) -> Option<(*const u8, usize)> {
    let page_len = (code.len().max(1) + 4095) & !4095;

    #[cfg(target_os = "linux")]
    unsafe {
        unsafe extern "C" {
            fn mmap(
                addr: *mut core::ffi::c_void,
                len: usize,
                prot: i32,
                flags: i32,
                fd: i32,
                offset: i64,
            ) -> *mut core::ffi::c_void;
            fn mprotect(addr: *mut core::ffi::c_void, len: usize, prot: i32) -> i32;
        }
        const PROT_READ: i32 = 1;
        const PROT_WRITE: i32 = 2;
        const PROT_EXEC: i32 = 4;
        const MAP_PRIVATE: i32 = 0x02;
        const MAP_ANONYMOUS: i32 = 0x20;
        let ptr = mmap(
            core::ptr::null_mut(),
            page_len,
            PROT_READ | PROT_WRITE,
            MAP_PRIVATE | MAP_ANONYMOUS,
            -1,
            0,
        );
        if ptr.is_null() || ptr as isize == -1 {
            return None;
        }
        core::ptr::copy_nonoverlapping(code.as_ptr(), ptr as *mut u8, code.len());
        if mprotect(ptr, page_len, PROT_READ | PROT_EXEC) != 0 {
            return None;
        }
        #[cfg(target_arch = "aarch64")]
        {
            let start = ptr as usize;
            let end = start + code.len();
            let mut addr = start & !63;
            while addr < end {
                core::arch::asm!("dc cvau, {0}", in(reg) addr);
                addr += 64;
            }
            core::arch::asm!("dsb ish");
            addr = start & !63;
            while addr < end {
                core::arch::asm!("ic ivau, {0}", in(reg) addr);
                addr += 64;
            }
            core::arch::asm!("dsb ish", "isb");
        }
        Some((ptr as *const u8, page_len))
    }

    #[cfg(target_os = "macos")]
    unsafe {
        unsafe extern "C" {
            fn mmap(
                addr: *mut core::ffi::c_void,
                len: usize,
                prot: i32,
                flags: i32,
                fd: i32,
                offset: i64,
            ) -> *mut core::ffi::c_void;
            fn pthread_jit_write_protect_np(enabled: i32);
            fn sys_icache_invalidate(start: *mut core::ffi::c_void, len: usize);
        }
        const PROT_READ: i32 = 1;
        const PROT_WRITE: i32 = 2;
        const PROT_EXEC: i32 = 4;
        const MAP_PRIVATE: i32 = 0x0002;
        const MAP_ANONYMOUS: i32 = 0x1000;
        const MAP_JIT: i32 = 0x0800;
        let ptr = mmap(
            core::ptr::null_mut(),
            page_len,
            PROT_READ | PROT_WRITE | PROT_EXEC,
            MAP_PRIVATE | MAP_ANONYMOUS | MAP_JIT,
            -1,
            0,
        );
        if ptr.is_null() || ptr as isize == -1 {
            return None;
        }
        pthread_jit_write_protect_np(0);
        core::ptr::copy_nonoverlapping(code.as_ptr(), ptr as *mut u8, code.len());
        pthread_jit_write_protect_np(1);
        sys_icache_invalidate(ptr, code.len());
        Some((ptr as *const u8, page_len))
    }

    #[cfg(target_os = "windows")]
    unsafe {
        unsafe extern "system" {
            fn VirtualAlloc(
                lp_address: *mut core::ffi::c_void,
                dw_size: usize,
                fl_allocation_type: u32,
                fl_protect: u32,
            ) -> *mut core::ffi::c_void;
            fn VirtualProtect(
                lp_address: *mut core::ffi::c_void,
                dw_size: usize,
                fl_new_protect: u32,
                lpfl_old_protect: *mut u32,
            ) -> i32;
            fn FlushInstructionCache(
                h_process: *mut core::ffi::c_void,
                lp_base_address: *const core::ffi::c_void,
                dw_size: usize,
            ) -> i32;
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
        }
        const MEM_COMMIT_RESERVE: u32 = 0x3000;
        const PAGE_READWRITE: u32 = 0x04;
        const PAGE_EXECUTE_READ: u32 = 0x20;
        let ptr = VirtualAlloc(
            core::ptr::null_mut(),
            page_len,
            MEM_COMMIT_RESERVE,
            PAGE_READWRITE,
        );
        if ptr.is_null() {
            return None;
        }
        core::ptr::copy_nonoverlapping(code.as_ptr(), ptr as *mut u8, code.len());
        let mut old_prot: u32 = 0;
        if VirtualProtect(ptr, page_len, PAGE_EXECUTE_READ, &mut old_prot) == 0 {
            return None;
        }
        FlushInstructionCache(GetCurrentProcess(), ptr, code.len());
        Some((ptr as *const u8, page_len))
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn is_value_jit_eligible(code: &CodeBlock) -> bool {
    if code.is_async
        || code.is_generator
        || (cfg!(not(target_arch = "x86_64"))
            && code
                .nested_fns
                .iter()
                .any(|f| f.upvalues.iter().any(|u| u.is_local)))
        || code.max_regs > 256
        || code.ops.is_empty()
    {
        return false;
    }
    for op in code.ops.iter() {
        match *op {
            Op::LoadK { .. }
            | Op::LoadUndef { .. }
            | Op::LoadNull { .. }
            | Op::LoadBool { .. }
            | Op::LoadI32 { .. }
            | Op::Move { .. }
            | Op::GetGlobal { .. }
            | Op::SetGlobal { .. }
            | Op::Add { .. }
            | Op::AddImm { .. }
            | Op::UpdateLocal { .. }
            | Op::BitOr { .. }
            | Op::Sub { .. }
            | Op::SubImm { .. }
            | Op::Mul { .. }
            | Op::Div { .. }
            | Op::Mod { .. }
            | Op::Neg { .. }
            | Op::Not { .. }
            | Op::Lt { .. }
            | Op::LtImm { .. }
            | Op::Le { .. }
            | Op::Gt { .. }
            | Op::Ge { .. }
            | Op::Eq { .. }
            | Op::StrictEq { .. }
            | Op::Ne { .. }
            | Op::StrictNe { .. }
            | Op::Jump { .. }
            | Op::JumpIfFalse { .. }
            | Op::JumpIfTrue { .. }
            | Op::LtImmJumpFalse { .. }
            | Op::NewObj { .. }
            | Op::NewArr { .. }
            | Op::GetById { .. }
            | Op::SetById { .. }
            | Op::GetByVal { .. }
            | Op::SetByVal { .. }
            | Op::Closure { .. }
            | Op::Call { .. }
            | Op::Throw { .. }
            | Op::Ret { .. } => {}
            #[cfg(target_arch = "x86_64")]
            Op::GetUpval { .. }
            | Op::SetUpval { .. }
            | Op::JumpIfNullish { .. }
            | Op::TypeOf { .. }
            | Op::BitAnd { .. }
            | Op::New { .. }
            | Op::InstanceOf { .. }
            | Op::HasProp { .. }
            | Op::TypeOfGlobal { .. }
            | Op::BitXor { .. }
            | Op::Shl { .. }
            | Op::Shr { .. }
            | Op::UShr { .. }
            | Op::BitNot { .. }
            | Op::ArrPush { .. }
            | Op::PushTry { .. }
            | Op::PopTry
            | Op::CloseUpval { .. }
            | Op::DeleteById { .. }
            | Op::DeleteByVal { .. }
            | Op::CallSpread { .. }
            | Op::NewSpread { .. }
            | Op::NewRegExp { .. }
            | Op::GetIter { .. }
            | Op::ForInKeys { .. }
            | Op::IterNext { .. }
            | Op::IterClose { .. } => {}
            _ => return false,
        }
    }
    true
}

#[cfg(all(feature = "jit", feature = "std", target_arch = "x86_64"))]
pub fn try_compile_value_tier(code: &CodeBlock, tier: JitTier) -> Option<CompiledValueJit> {
    if !is_value_jit_eligible(code) {
        return None;
    }
    compile_value_x86_64(&code.ops, &code.feedback, tier)
}

#[cfg(all(feature = "jit", feature = "std", target_arch = "aarch64"))]
pub fn try_compile_value_tier(code: &CodeBlock, tier: JitTier) -> Option<CompiledValueJit> {
    if !is_value_jit_eligible(code) {
        return None;
    }
    compile_value_aarch64(&code.ops, tier)
}

#[cfg(not(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
)))]
pub fn try_compile_value_tier(_code: &CodeBlock, _tier: JitTier) -> Option<CompiledValueJit> {
    None
}

#[cfg(all(feature = "jit", feature = "std", target_arch = "x86_64"))]
fn compile_value_x86_64(
    ops: &[Op],
    feedback: &[crate::bytecode::FeedbackSlot],
    tier: JitTier,
) -> Option<CompiledValueJit> {
    let kind_off = core::mem::offset_of!(crate::heap::GcCell<crate::object::JsObject>, header)
        + core::mem::offset_of!(crate::heap::GcHeader, kind);
    let data_off = core::mem::offset_of!(crate::heap::GcCell<crate::object::JsObject>, data);
    let shape_off = data_off + core::mem::offset_of!(crate::object::JsObject, shape);
    let has_acc_off = data_off + core::mem::offset_of!(crate::object::JsObject, has_accessors);
    let slots_off = data_off + core::mem::offset_of!(crate::object::JsObject, slots);
    let (vec_ptr_off, vec_len_off) = {
        let mut v: alloc::vec::Vec<crate::value::Value> = alloc::vec::Vec::with_capacity(5);
        v.push(crate::value::Value::UNDEFINED);
        v.push(crate::value::Value::UNDEFINED);
        let ptr_val = v.as_ptr() as usize;
        let len_val = v.len();
        let raw = (&v as *const alloc::vec::Vec<crate::value::Value>) as *const usize;
        let words = unsafe { [*raw, *raw.add(1), *raw.add(2)] };
        drop(v);
        let p_idx = words.iter().position(|&w| w == ptr_val)?;
        let l_idx = words.iter().position(|&w| w == len_val)?;
        (p_idx * 8, l_idx * 8)
    };
    let slots_ptr_off = slots_off + vec_ptr_off;
    let slots_len_off = slots_off + vec_len_off;
    // ABI: extern "C" fn(ctx: *mut JitRuntimeCtx, regs: *mut u64, start_pc: u32) -> u64
    // SysV: rdi=ctx, rsi=regs, edx=start_pc
    // Win64: rcx=ctx, rdx=regs, r8d=start_pc
    // Callee-saved: r12=ctx, r13=regs, r14=vtable, r15d=start_pc
    let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::with_capacity(ops.len() * 32 + 128);
    // Prologue: push rbp; mov rbp, rsp; push r12; push r13; push r14; push r15
    // 5 pushes (40 bytes) + ret addr (8) = 48 bytes => 16-byte aligned!
    buf.extend_from_slice(&[
        0x55, 0x48, 0x89, 0xE5, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x41, 0x57,
    ]);
    #[cfg(target_os = "windows")]
    {
        // mov r12, rcx; mov r13, rdx; mov r15d, r8d
        buf.extend_from_slice(&[0x49, 0x89, 0xCC, 0x49, 0x89, 0xD5, 0x45, 0x89, 0xC7]);
    }
    #[cfg(not(target_os = "windows"))]
    {
        // mov r12, rdi; mov r13, rsi; mov r15d, edx
        buf.extend_from_slice(&[0x49, 0x89, 0xFC, 0x49, 0x89, 0xF5, 0x41, 0x89, 0xD7]);
    }
    // mov r14, [r12 + 16] (vtable)
    buf.extend_from_slice(&[0x4D, 0x8B, 0x74, 0x24, 0x10]);

    let emit_load_reg = |buf: &mut alloc::vec::Vec<u8>, reg_code: u8, r: u16| {
        // REX.W + REX.B (r13 base); if reg_code >= 8 use REX.R
        let rex = 0x49 | if reg_code >= 8 { 0x04 } else { 0x00 };
        let mod_reg = reg_code & 7;
        let disp = (r as i32) * 8;
        buf.extend_from_slice(&[rex, 0x8B]);
        if disp <= 127 {
            buf.push(0x45 | (mod_reg << 3));
            buf.push(disp as u8);
        } else {
            buf.push(0x85 | (mod_reg << 3));
            buf.extend_from_slice(&disp.to_le_bytes());
        }
    };
    let emit_store_reg = |buf: &mut alloc::vec::Vec<u8>, reg_code: u8, r: u16| {
        let rex = 0x49 | if reg_code >= 8 { 0x04 } else { 0x00 };
        let mod_reg = reg_code & 7;
        let disp = (r as i32) * 8;
        buf.extend_from_slice(&[rex, 0x89]);
        if disp <= 127 {
            buf.push(0x45 | (mod_reg << 3));
            buf.push(disp as u8);
        } else {
            buf.push(0x85 | (mod_reg << 3));
            buf.extend_from_slice(&disp.to_le_bytes());
        }
    };
    let emit_mov_imm64_rax = |buf: &mut alloc::vec::Vec<u8>, imm: u64| {
        buf.extend_from_slice(&[0x48, 0xB8]);
        buf.extend_from_slice(&imm.to_le_bytes());
    };
    let emit_call_vtable = |buf: &mut alloc::vec::Vec<u8>, slot: usize| {
        let disp = (slot * 8) as i32;
        if disp <= 127 {
            buf.extend_from_slice(&[0x41, 0xFF, 0x56, disp as u8]);
        } else {
            buf.extend_from_slice(&[0x41, 0xFF, 0x96]);
            buf.extend_from_slice(&disp.to_le_bytes());
        }
        // Reload r13 from ctx.regs_ptr (offset 64) in case vm.regs reallocated.
        buf.extend_from_slice(&[0x4D, 0x8B, 0x6C, 0x24, 0x40]);
    };
    let emit_epilogue = |buf: &mut alloc::vec::Vec<u8>| {
        // pop r15; pop r14; pop r13; pop r12; pop rbp; ret
        buf.extend_from_slice(&[
            0x41, 0x5F, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5D, 0xC3,
        ]);
    };

    // Collect jump targets for OSR dispatch
    let mut is_osr_target = alloc::vec![false; ops.len()];
    for &op in ops {
        match op {
            Op::Jump { target }
            | Op::JumpIfFalse { target, .. }
            | Op::JumpIfTrue { target, .. }
            | Op::JumpIfNullish { target, .. }
            | Op::LtImmJumpFalse { target, .. } => {
                if (target as usize) < ops.len() {
                    is_osr_target[target as usize] = true;
                }
            }
            _ => {}
        }
    }

    // OSR dispatch header: test r15d, r15d; jz pc_0
    let mut osr_fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut osr_zero_fixup = None;
    if is_osr_target.iter().any(|&b| b) {
        // test r15d, r15d
        buf.extend_from_slice(&[0x45, 0x85, 0xFF]);
        // jz rel32 (patch to pc 0)
        buf.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
        osr_zero_fixup = Some(buf.len() - 4);
        for (pc, &is_t) in is_osr_target.iter().enumerate() {
            if is_t {
                // cmp r15d, pc
                buf.extend_from_slice(&[0x41, 0x81, 0xFF]);
                buf.extend_from_slice(&(pc as u32).to_le_bytes());
                // je rel32
                buf.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]);
                osr_fixups.push((buf.len() - 4, pc));
            }
        }
    }

    let mut op_offsets = alloc::vec![0usize; ops.len() + 1];
    let mut fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut bailout_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();

    if let Some(pos) = osr_zero_fixup {
        let rel = (buf.len() as i32) - ((pos + 4) as i32);
        buf[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
    }

    let mut catch_pcs: alloc::vec::Vec<u32> = alloc::vec::Vec::new();
    for op in ops.iter() {
        if let Op::PushTry { catch_pc, .. } = *op {
            if !catch_pcs.contains(&catch_pc) {
                catch_pcs.push(catch_pc);
            }
        }
    }

    let emit_check_bailout =
        |buf: &mut alloc::vec::Vec<u8>, bailout_fixups: &mut alloc::vec::Vec<usize>| {
            // cmp byte ptr [r12 + 24], 0; jne bailout_ret
            buf.extend_from_slice(&[0x41, 0x80, 0x7C, 0x24, 0x18, 0x00, 0x0F, 0x85, 0, 0, 0, 0]);
            bailout_fixups.push(buf.len() - 4);
        };

    for (pc, &op) in ops.iter().enumerate() {
        op_offsets[pc] = buf.len();
        match op {
            Op::LoadUndef { dst } => {
                emit_mov_imm64_rax(&mut buf, VAL_UNDEFINED_U64);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::LoadNull { dst } => {
                emit_mov_imm64_rax(&mut buf, VAL_NULL_U64);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::LoadBool { dst, val } => {
                emit_mov_imm64_rax(&mut buf, if val { VAL_TRUE_U64 } else { VAL_FALSE_U64 });
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::LoadI32 { dst, val } => {
                emit_mov_imm64_rax(&mut buf, TAG_INT_U64 | ((val as u32) as u64));
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Move { dst, src } => {
                emit_load_reg(&mut buf, 0, src);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::GetUpval { dst, uv } => {
                // mov rdi, r12; mov esi, uv; call [r14 + 28*8]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(uv as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 28);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::SetUpval { src, uv } => {
                // mov rdi, r12; mov esi, uv; mov rdx, [r13+src*8]; call [r14 + 29*8]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(uv as u32).to_le_bytes());
                emit_load_reg(&mut buf, 2, src);
                emit_call_vtable(&mut buf, 29);
            }
            Op::LoadK { dst, k } => {
                // mov rdi, r12; movzx esi, k; call [r14 + 0]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(k as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 0);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::GetGlobal { dst, name, ic } => {
                // mov rdi, r12; mov esi, name; mov edx, ic; call [r14 + 8]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&name.0.to_le_bytes());
                buf.push(0xBA);
                buf.extend_from_slice(&(ic as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 1);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::SetGlobal { src, name, ic } => {
                // mov rdi, r12; mov rsi, [r13+src*8]; mov edx, name; mov ecx, ic; call [r14+16]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src); // rsi
                buf.push(0xBA);
                buf.extend_from_slice(&name.0.to_le_bytes());
                buf.push(0xB9);
                buf.extend_from_slice(&(ic as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 2);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
            }
            Op::Add { dst, a, b } => {
                // Fast-path i32 + i32 with TAG_INT check + jo fallback
                emit_load_reg(&mut buf, 0, a); // rax
                emit_load_reg(&mut buf, 2, b); // rdx
                // mov rcx, rax; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j1 = buf.len() - 4;
                // mov rcx, rdx; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xD1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j2 = buf.len() - 4;
                // mov ecx, eax; add ecx, edx; jo overflow_i32
                buf.extend_from_slice(&[0x89, 0xC1, 0x01, 0xD1, 0x0F, 0x80, 0, 0, 0, 0]);
                let j3 = buf.len() - 4;
                // mov eax, ecx; mov rcx, TAG_INT_U64; or rax, rcx; jmp done
                buf.extend_from_slice(&[0x89, 0xC8, 0x48, 0xB9]);
                buf.extend_from_slice(&TAG_INT_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x09, 0xC8, 0xE9, 0, 0, 0, 0]);
                let j_done = buf.len() - 4;

                // overflow_i32: cvtsi2sd xmm0, eax; cvtsi2sd xmm1, edx; addsd xmm0, xmm1; movq rax, xmm0; jmp done
                let ovf_off = buf.len() as i32;
                let rel_ovf = ovf_off - ((j3 + 4) as i32);
                buf[j3..j3 + 4].copy_from_slice(&rel_ovf.to_le_bytes());
                buf.extend_from_slice(&[
                    0xF2, 0x0F, 0x2A, 0xC0, // cvtsi2sd xmm0, eax
                    0xF2, 0x0F, 0x2A, 0xCA, // cvtsi2sd xmm1, edx
                    0xF2, 0x0F, 0x58, 0xC1, // addsd xmm0, xmm1
                    0x66, 0x48, 0x0F, 0x7E, 0xC0, // movq rax, xmm0
                    0xE9, 0, 0, 0, 0,
                ]);
                let j_done2 = buf.len() - 4;

                // slow: mov rdi, r12; mov rsi, rax; call [r14 + 24] (rdx already b)
                let slow_off = buf.len() as i32;
                for jp in [j1, j2] {
                    let rel = slow_off - ((jp + 4) as i32);
                    buf[jp..jp + 4].copy_from_slice(&rel.to_le_bytes());
                }
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0x48, 0x89, 0xC6]);
                emit_call_vtable(&mut buf, 3);
                emit_check_bailout(&mut buf, &mut bailout_fixups);

                let done_off = buf.len() as i32;
                for jp in [j_done, j_done2] {
                    let rel_done = done_off - ((jp + 4) as i32);
                    buf[jp..jp + 4].copy_from_slice(&rel_done.to_le_bytes());
                }
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::BitOr { dst, a, b } => {
                emit_load_reg(&mut buf, 0, a); // rax
                emit_load_reg(&mut buf, 2, b); // rdx
                // mov rcx, rdx; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xD1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j_b_not_int = buf.len() - 4;
                // mov rcx, rax; shr rcx, 48; cmp ecx, 0x7ffc; jne check_a_f64
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j_a_not_int = buf.len() - 4;
                // mov ecx, eax; or ecx, edx; mov eax, ecx; mov rcx, TAG_INT_U64; or rax, rcx; jmp done
                buf.extend_from_slice(&[0x89, 0xC1, 0x09, 0xD1, 0x89, 0xC8, 0x48, 0xB9]);
                buf.extend_from_slice(&TAG_INT_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x09, 0xC8, 0xE9, 0, 0, 0, 0]);
                let j_done = buf.len() - 4;

                // check_a_f64: if ((rax >> 52) & 0x7FF) < 0x433 -> cvttsd2si rcx, xmm0
                let f64_off = buf.len() as i32;
                let rel_f64 = f64_off - ((j_a_not_int + 4) as i32);
                buf[j_a_not_int..j_a_not_int + 4].copy_from_slice(&rel_f64.to_le_bytes());
                // mov rcx, rax; shr rcx, 52; and ecx, 0x7FF; cmp ecx, 0x433; jae slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x34, 0x81, 0xE1, 0xFF, 0x07, 0x00, 0x00,
                    0x81, 0xF9, 0x33, 0x04, 0x00, 0x00, 0x0F, 0x83, 0, 0, 0, 0,
                ]);
                let j_not_small_f64 = buf.len() - 4;
                // movq xmm0, rax; cvttsd2si rcx, xmm0; or ecx, edx; mov eax, ecx; mov rcx, TAG_INT_U64; or rax, rcx; jmp done
                buf.extend_from_slice(&[
                    0x66, 0x48, 0x0F, 0x6E, 0xC0, // movq xmm0, rax
                    0xF2, 0x48, 0x0F, 0x2C, 0xC8, // cvttsd2si rcx, xmm0
                    0x09, 0xD1,                   // or ecx, edx
                    0x89, 0xC8,                   // mov eax, ecx
                    0x48, 0xB9,
                ]);
                buf.extend_from_slice(&TAG_INT_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x09, 0xC8, 0xE9, 0, 0, 0, 0]);
                let j_done2 = buf.len() - 4;

                let slow_off = buf.len() as i32;
                for jp in [j_b_not_int, j_not_small_f64] {
                    let rel = slow_off - ((jp + 4) as i32);
                    buf[jp..jp + 4].copy_from_slice(&rel.to_le_bytes());
                }
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0x48, 0x89, 0xC6]);
                emit_call_vtable(&mut buf, 27);
                emit_check_bailout(&mut buf, &mut bailout_fixups);

                let done_off = buf.len() as i32;
                for jp in [j_done, j_done2] {
                    let rel_done = done_off - ((jp + 4) as i32);
                    buf[jp..jp + 4].copy_from_slice(&rel_done.to_le_bytes());
                }
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::UpdateLocal { dst, reg, delta, is_prefix } => {
                emit_load_reg(&mut buf, 0, reg); // rax (old value)
                // mov rcx, rax; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j1 = buf.len() - 4;
                // mov ecx, eax; add ecx, imm8; jo slow
                buf.extend_from_slice(&[0x89, 0xC1, 0x83, 0xC1, delta as u8, 0x0F, 0x80, 0, 0, 0, 0]);
                let j2 = buf.len() - 4;
                // mov rdx, rax (old); mov eax, ecx; mov rcx, TAG_INT_U64; or rax, rcx
                buf.extend_from_slice(&[0x48, 0x89, 0xC2, 0x89, 0xC8, 0x48, 0xB9]);
                buf.extend_from_slice(&TAG_INT_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x09, 0xC8]);
                emit_store_reg(&mut buf, 0, reg);
                emit_store_reg(&mut buf, if is_prefix { 0 } else { 2 }, dst);
                buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
                let j_done = buf.len() - 4;

                let slow_off = buf.len() as i32;
                for jp in [j1, j2] {
                    let rel = slow_off - ((jp + 4) as i32);
                    buf[jp..jp + 4].copy_from_slice(&rel.to_le_bytes());
                }
                // Fall back cleanly via deopt bailout for non-i32 / overflow UpdateLocal
                buf.extend_from_slice(&[0x41, 0xC6, 0x44, 0x24, 24, 1]); // ctx.bailout = 1
                buf.extend_from_slice(&[0x41, 0xC7, 0x44, 0x24, 28]);
                buf.extend_from_slice(&(pc as u32).to_le_bytes());
                buf.push(0xE9);
                bailout_fixups.push(buf.len());
                buf.extend_from_slice(&[0, 0, 0, 0]);

                let done_off = buf.len() as i32;
                let rel_done = done_off - ((j_done + 4) as i32);
                buf[j_done..j_done + 4].copy_from_slice(&rel_done.to_le_bytes());
            }
            Op::AddImm { dst, a, imm } => {
                emit_load_reg(&mut buf, 6, a); // rsi
                emit_mov_imm64_rax(&mut buf, TAG_INT_U64 | ((imm as u32) as u64));
                buf.extend_from_slice(&[0x48, 0x89, 0xC2, 0x4C, 0x89, 0xE7]); // rdx=imm, rdi=ctx
                emit_call_vtable(&mut buf, 3);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Sub { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 4);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::SubImm { dst, a, imm } => {
                emit_load_reg(&mut buf, 6, a);
                emit_mov_imm64_rax(&mut buf, TAG_INT_U64 | ((imm as u32) as u64));
                buf.extend_from_slice(&[0x48, 0x89, 0xC2, 0x4C, 0x89, 0xE7]);
                emit_call_vtable(&mut buf, 4);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Mul { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 5);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Div { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 6);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Mod { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 7);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Lt { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 8);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::LtImm { dst, a, imm } => {
                emit_load_reg(&mut buf, 6, a);
                emit_mov_imm64_rax(&mut buf, TAG_INT_U64 | ((imm as u32) as u64));
                buf.extend_from_slice(&[0x48, 0x89, 0xC2, 0x4C, 0x89, 0xE7]);
                emit_call_vtable(&mut buf, 8);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Le { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 9);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Gt { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 10);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Ge { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 11);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Eq { dst, a, b } | Op::Ne { dst, a, b } => {
                let is_ne = matches!(op, Op::Ne { .. });
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 12);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                if is_ne {
                    // flip bit 0 between VAL_FALSE (..3) and VAL_TRUE (..4):
                    // cmp al, 4; sete cl; add cl, 3 -> no, xor with 7 if 3/4! (3^7=4, 4^7=3)
                    buf.extend_from_slice(&[0x48, 0x83, 0xF0, 0x07]);
                }
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::StrictEq { dst, a, b } | Op::StrictNe { dst, a, b } => {
                let is_ne = matches!(op, Op::StrictNe { .. });
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 13);
                if is_ne {
                    buf.extend_from_slice(&[0x48, 0x83, 0xF0, 0x07]);
                }
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Neg { dst, src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 14);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Not { dst, src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 15);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::TypeOf { dst, src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 30);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::BitAnd { dst, a, b } => {
                emit_load_reg(&mut buf, 0, a); // rax
                emit_load_reg(&mut buf, 2, b); // rdx
                // mov rcx, rdx; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xD1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j_b_not_int = buf.len() - 4;
                // mov rcx, rax; shr rcx, 48; cmp ecx, 0x7ffc; jne slow
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j_a_not_int = buf.len() - 4;
                // and eax, edx; mov rcx, TAG_INT_U64; or rax, rcx; jmp done
                buf.extend_from_slice(&[0x21, 0xD0, 0x48, 0xB9]);
                buf.extend_from_slice(&TAG_INT_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x09, 0xC8, 0xE9, 0, 0, 0, 0]);
                let j_done = buf.len() - 4;

                let slow_off = buf.len() as i32;
                for p in [j_b_not_int, j_a_not_int] {
                    let rel = slow_off - ((p + 4) as i32);
                    buf[p..p + 4].copy_from_slice(&rel.to_le_bytes());
                }
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 31);
                emit_check_bailout(&mut buf, &mut bailout_fixups);

                let done_off = buf.len() as i32;
                let rel_done = done_off - ((j_done + 4) as i32);
                buf[j_done..j_done + 4].copy_from_slice(&rel_done.to_le_bytes());
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Jump { target } => {
                if (target as usize) <= pc {
                    // inc r15d; test r15d, 0xFFF; jnz skip
                    buf.extend_from_slice(&[0x41, 0xFF, 0xC7, 0x41, 0xF7, 0xC7, 0xFF, 0x0F, 0x00, 0x00, 0x75, 0x00]);
                    let j_skip = buf.len() - 1;
                    buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                    emit_call_vtable(&mut buf, 26);
                    emit_check_bailout(&mut buf, &mut bailout_fixups);
                    buf[j_skip] = (buf.len() - (j_skip + 1)) as u8;
                }
                buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
                fixups.push((buf.len() - 4, target as usize));
            }
            Op::JumpIfFalse { cond, target } | Op::JumpIfTrue { cond, target } => {
                if (target as usize) <= pc {
                    buf.extend_from_slice(&[0x41, 0xFF, 0xC7, 0x41, 0xF7, 0xC7, 0xFF, 0x0F, 0x00, 0x00, 0x75, 0x00]);
                    let j_skip = buf.len() - 1;
                    buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                    emit_call_vtable(&mut buf, 26);
                    emit_check_bailout(&mut buf, &mut bailout_fixups);
                    buf[j_skip] = (buf.len() - (j_skip + 1)) as u8;
                }
                let is_true = matches!(op, Op::JumpIfTrue { .. });
                emit_load_reg(&mut buf, 7, cond); // rdi
                emit_call_vtable(&mut buf, 16); // is_truthy -> eax (0 or 1)
                buf.extend_from_slice(&[0x85, 0xC0]); // test eax, eax
                buf.extend_from_slice(if is_true {
                    &[0x0F, 0x85, 0, 0, 0, 0] // jne
                } else {
                    &[0x0F, 0x84, 0, 0, 0, 0] // je
                });
                fixups.push((buf.len() - 4, target as usize));
            }
            Op::JumpIfNullish { cond, target } => {
                if (target as usize) <= pc {
                    buf.extend_from_slice(&[0x41, 0xFF, 0xC7, 0x41, 0xF7, 0xC7, 0xFF, 0x0F, 0x00, 0x00, 0x75, 0x00]);
                    let j_skip = buf.len() - 1;
                    buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                    emit_call_vtable(&mut buf, 26);
                    emit_check_bailout(&mut buf, &mut bailout_fixups);
                    buf[j_skip] = (buf.len() - (j_skip + 1)) as u8;
                }
                emit_load_reg(&mut buf, 0, cond); // rax
                buf.extend_from_slice(&[0x48, 0xB9]);
                buf.extend_from_slice(&VAL_UNDEFINED_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x39, 0xC8, 0x0F, 0x84, 0, 0, 0, 0]);
                fixups.push((buf.len() - 4, target as usize));
                buf.extend_from_slice(&[0x48, 0xB9]);
                buf.extend_from_slice(&VAL_NULL_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x39, 0xC8, 0x0F, 0x84, 0, 0, 0, 0]);
                fixups.push((buf.len() - 4, target as usize));
            }
            Op::LtImmJumpFalse { a, imm, target } => {
                if (target as usize) <= pc {
                    buf.extend_from_slice(&[0x41, 0xFF, 0xC7, 0x41, 0xF7, 0xC7, 0xFF, 0x0F, 0x00, 0x00, 0x75, 0x00]);
                    let j_skip = buf.len() - 1;
                    buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                    emit_call_vtable(&mut buf, 26);
                    emit_check_bailout(&mut buf, &mut bailout_fixups);
                    buf[j_skip] = (buf.len() - (j_skip + 1)) as u8;
                }
                // Fast-path TAG_INT check + cmp eax, imm; jge target
                emit_load_reg(&mut buf, 0, a);
                buf.extend_from_slice(&[
                    0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFC, 0x7F, 0x00, 0x00,
                    0x0F, 0x85, 0, 0, 0, 0,
                ]);
                let j_slow = buf.len() - 4;
                buf.push(0x3D); // cmp eax, imm32
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x0F, 0x8D, 0, 0, 0, 0]); // jge target
                fixups.push((buf.len() - 4, target as usize));
                buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]); // jmp next
                let j_next = buf.len() - 4;

                let slow_off = buf.len() as i32;
                let rel_slow = slow_off - ((j_slow + 4) as i32);
                buf[j_slow..j_slow + 4].copy_from_slice(&rel_slow.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x89, 0xC6]); // rsi = a
                emit_mov_imm64_rax(&mut buf, TAG_INT_U64 | ((imm as u32) as u64));
                buf.extend_from_slice(&[0x48, 0x89, 0xC2, 0x4C, 0x89, 0xE7]);
                emit_call_vtable(&mut buf, 8); // lt
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                // Check if result is VAL_FALSE (..3)
                emit_mov_imm64_rax(&mut buf, VAL_FALSE_U64); // wait: rax was lt result! compare with rcx!
                // Oops: don't clobber rax! Reload VAL_FALSE into rcx and cmp rax, rcx:
                buf.truncate(buf.len() - 10);
                buf.extend_from_slice(&[0x48, 0xB9]); // mov rcx, VAL_FALSE_U64
                buf.extend_from_slice(&VAL_FALSE_U64.to_le_bytes());
                buf.extend_from_slice(&[0x48, 0x39, 0xC8, 0x0F, 0x84, 0, 0, 0, 0]); // je target
                fixups.push((buf.len() - 4, target as usize));

                let next_off = buf.len() as i32;
                let rel_next = next_off - ((j_next + 4) as i32);
                buf[j_next..j_next + 4].copy_from_slice(&rel_next.to_le_bytes());
            }
            Op::NewObj { dst } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_call_vtable(&mut buf, 17);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::NewArr { dst, start, count } => {
                // mov rdi, r12; mov rsi, r13; mov edx, start; mov ecx, count; call [r14+18*8]
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0x4C, 0x89, 0xEE, 0xBA]);
                buf.extend_from_slice(&(start as u32).to_le_bytes());
                buf.push(0xB9);
                buf.extend_from_slice(&(count as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 18);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::GetById { dst, obj, name, ic } => {
                let poly_entries: [(u32, u32); 4];
                let poly_len: usize = match feedback.get(ic as usize) {
                    Some(&crate::bytecode::FeedbackSlot::Monomorphic { shape, slot })
                        if slot <= 0x0fff_ffff =>
                    {
                        poly_entries = [(shape.0, slot), (0, 0), (0, 0), (0, 0)];
                        1
                    }
                    Some(&crate::bytecode::FeedbackSlot::Polymorphic { entries, len })
                        if len > 0 =>
                    {
                        let n = (len as usize).min(4);
                        let mut arr = [(0u32, 0u32); 4];
                        let mut valid = 0usize;
                        for &(sh, sl) in &entries[..n] {
                            if sl <= 0x0fff_ffff {
                                arr[valid] = (sh.0, sl);
                                valid += 1;
                            }
                        }
                        poly_entries = arr;
                        valid
                    }
                    _ => {
                        poly_entries = [(0, 0); 4];
                        0
                    }
                };
                let mut slow_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
                let mut done_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
                let has_fast = poly_len > 0;
                if has_fast {
                    emit_load_reg(&mut buf, 0, obj);
                    // Check TAG_PTR (0x7ffe)
                    buf.extend_from_slice(&[
                        0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFE, 0x7F, 0x00,
                        0x00, 0x0F, 0x85, 0, 0, 0, 0,
                    ]);
                    slow_fixups.push(buf.len() - 4);
                    // rcx = rax & 0x0000_FFFF_FFFF_FFFF
                    buf.extend_from_slice(&[
                        0x48, 0xB9, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x48, 0x21,
                        0xC1,
                    ]);
                    // cmp byte ptr [rcx + kind_off], 2 (GcKind::Object)
                    buf.extend_from_slice(&[0x80, 0xB9]);
                    buf.extend_from_slice(&(kind_off as i32).to_le_bytes());
                    buf.extend_from_slice(&[0x02, 0x0F, 0x85, 0, 0, 0, 0]);
                    slow_fixups.push(buf.len() - 4);
                    // cmp byte ptr [rcx + has_acc_off], 0
                    buf.extend_from_slice(&[0x80, 0xB9]);
                    buf.extend_from_slice(&(has_acc_off as i32).to_le_bytes());
                    buf.extend_from_slice(&[0x00, 0x0F, 0x85, 0, 0, 0, 0]);
                    slow_fixups.push(buf.len() - 4);

                    for &(shape_id, slot) in &poly_entries[..poly_len] {
                        // cmp dword ptr [rcx + shape_off], shape_id
                        buf.extend_from_slice(&[0x81, 0xB9]);
                        buf.extend_from_slice(&(shape_off as i32).to_le_bytes());
                        buf.extend_from_slice(&shape_id.to_le_bytes());
                        buf.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
                        let j_next_shape = buf.len() - 4;
                        // cmp qword ptr [rcx + slots_len_off], slot; jbe slow
                        buf.extend_from_slice(&[0x48, 0x81, 0xB9]);
                        buf.extend_from_slice(&(slots_len_off as i32).to_le_bytes());
                        buf.extend_from_slice(&(slot as i32).to_le_bytes());
                        buf.extend_from_slice(&[0x0F, 0x86, 0, 0, 0, 0]);
                        slow_fixups.push(buf.len() - 4);
                        // mov rdx, [rcx + slots_ptr_off]; mov rax, [rdx + slot*8]
                        buf.extend_from_slice(&[0x48, 0x8B, 0x91]);
                        buf.extend_from_slice(&(slots_ptr_off as i32).to_le_bytes());
                        buf.extend_from_slice(&[0x48, 0x8B, 0x82]);
                        buf.extend_from_slice(&((slot as i32) * 8).to_le_bytes());
                        // Check !TDZ (0x7ffd_0000_0000_0005)
                        buf.extend_from_slice(&[0x48, 0xBA]);
                        buf.extend_from_slice(&0x7ffd_0000_0000_0005u64.to_le_bytes());
                        buf.extend_from_slice(&[0x48, 0x39, 0xD0, 0x0F, 0x84, 0, 0, 0, 0]);
                        slow_fixups.push(buf.len() - 4);
                        // jmp done
                        buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
                        done_fixups.push(buf.len() - 4);

                        let next_off = buf.len() as i32;
                        let rel = next_off - ((j_next_shape + 4) as i32);
                        buf[j_next_shape..j_next_shape + 4].copy_from_slice(&rel.to_le_bytes());
                    }

                    let slow_off = buf.len() as i32;
                    for &pos in &slow_fixups {
                        let rel = slow_off - ((pos + 4) as i32);
                        buf[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
                    }
                }
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                buf.push(0xBA);
                buf.extend_from_slice(&name.0.to_le_bytes());
                buf.push(0xB9);
                buf.extend_from_slice(&(ic as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 19);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                if has_fast {
                    let done_off = buf.len() as i32;
                    for &j_done in &done_fixups {
                        let rel = done_off - ((j_done + 4) as i32);
                        buf[j_done..j_done + 4].copy_from_slice(&rel.to_le_bytes());
                    }
                }
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::SetById { obj, name, val, ic } => {
                let poly_entries: [(u32, u32); 4];
                let poly_len: usize = match feedback.get(ic as usize) {
                    Some(&crate::bytecode::FeedbackSlot::Monomorphic { shape, slot })
                        if slot <= 0x0fff_ffff =>
                    {
                        poly_entries = [(shape.0, slot), (0, 0), (0, 0), (0, 0)];
                        1
                    }
                    Some(&crate::bytecode::FeedbackSlot::Polymorphic { entries, len })
                        if len > 0 =>
                    {
                        let n = (len as usize).min(4);
                        let mut arr = [(0u32, 0u32); 4];
                        let mut valid = 0usize;
                        for &(sh, sl) in &entries[..n] {
                            if sl <= 0x0fff_ffff {
                                arr[valid] = (sh.0, sl);
                                valid += 1;
                            }
                        }
                        poly_entries = arr;
                        valid
                    }
                    _ => {
                        poly_entries = [(0, 0); 4];
                        0
                    }
                };
                let mut slow_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
                let mut done_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();
                let has_fast = poly_len > 0;
                if has_fast {
                    emit_load_reg(&mut buf, 0, obj);
                    buf.extend_from_slice(&[
                        0x48, 0x89, 0xC1, 0x48, 0xC1, 0xE9, 0x30, 0x81, 0xF9, 0xFE, 0x7F, 0x00,
                        0x00, 0x0F, 0x85, 0, 0, 0, 0,
                    ]);
                    slow_fixups.push(buf.len() - 4);
                    buf.extend_from_slice(&[
                        0x48, 0xB9, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x48, 0x21,
                        0xC1,
                    ]);
                    buf.extend_from_slice(&[0x80, 0xB9]);
                    buf.extend_from_slice(&(kind_off as i32).to_le_bytes());
                    buf.extend_from_slice(&[0x02, 0x0F, 0x85, 0, 0, 0, 0]);
                    slow_fixups.push(buf.len() - 4);
                    buf.extend_from_slice(&[0x80, 0xB9]);
                    buf.extend_from_slice(&(has_acc_off as i32).to_le_bytes());
                    buf.extend_from_slice(&[0x00, 0x0F, 0x85, 0, 0, 0, 0]);
                    slow_fixups.push(buf.len() - 4);

                    for &(shape_id, slot) in &poly_entries[..poly_len] {
                        buf.extend_from_slice(&[0x81, 0xB9]);
                        buf.extend_from_slice(&(shape_off as i32).to_le_bytes());
                        buf.extend_from_slice(&shape_id.to_le_bytes());
                        buf.extend_from_slice(&[0x0F, 0x85, 0, 0, 0, 0]);
                        let j_next_shape = buf.len() - 4;
                        buf.extend_from_slice(&[0x48, 0x81, 0xB9]);
                        buf.extend_from_slice(&(slots_len_off as i32).to_le_bytes());
                        buf.extend_from_slice(&(slot as i32).to_le_bytes());
                        buf.extend_from_slice(&[0x0F, 0x86, 0, 0, 0, 0]);
                        slow_fixups.push(buf.len() - 4);

                        emit_load_reg(&mut buf, 0, val);
                        buf.extend_from_slice(&[0x48, 0x8B, 0x91]);
                        buf.extend_from_slice(&(slots_ptr_off as i32).to_le_bytes());
                        buf.extend_from_slice(&[0x48, 0x89, 0x82]);
                        buf.extend_from_slice(&((slot as i32) * 8).to_le_bytes());
                        buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
                        done_fixups.push(buf.len() - 4);

                        let next_off = buf.len() as i32;
                        let rel = next_off - ((j_next_shape + 4) as i32);
                        buf[j_next_shape..j_next_shape + 4].copy_from_slice(&rel.to_le_bytes());
                    }

                    let slow_off = buf.len() as i32;
                    for &pos in &slow_fixups {
                        let rel = slow_off - ((pos + 4) as i32);
                        buf[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
                    }
                }
                // (ctx, obj, name, val, ic) -> 5th arg in r8d (SysV) or [rsp+32] (Win64)
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                buf.push(0xBA);
                buf.extend_from_slice(&name.0.to_le_bytes());
                emit_load_reg(&mut buf, 1, val); // rcx
                buf.extend_from_slice(&[0x41, 0xB8]); // mov r8d, ic
                buf.extend_from_slice(&(ic as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 20);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                if has_fast {
                    let done_off = buf.len() as i32;
                    for &j_done in &done_fixups {
                        let rel = done_off - ((j_done + 4) as i32);
                        buf[j_done..j_done + 4].copy_from_slice(&rel.to_le_bytes());
                    }
                }
            }
            Op::GetByVal { dst, obj, key } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                emit_load_reg(&mut buf, 2, key);
                emit_call_vtable(&mut buf, 21);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::SetByVal { obj, key, val } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                emit_load_reg(&mut buf, 2, key);
                emit_load_reg(&mut buf, 1, val);
                emit_call_vtable(&mut buf, 22);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
            }
            Op::Closure { dst, fn_idx } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(fn_idx as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 23);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Call {
                dst,
                callee,
                this_reg,
                arg_start,
                argc,
            } => {
                // call(ctx, callee, this_val, &regs[arg_start], argc) -> 5th arg in r8d
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, callee);
                emit_load_reg(&mut buf, 2, this_reg);
                // lea rcx, [r13 + arg_start * 8]
                let disp = (arg_start as i32) * 8;
                buf.extend_from_slice(&[0x49, 0x8D, 0x8D]);
                buf.extend_from_slice(&disp.to_le_bytes());
                buf.extend_from_slice(&[0x41, 0xB8]); // mov r8d, argc
                buf.extend_from_slice(&(argc as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 24);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::New {
                dst,
                ctor,
                arg_start,
                argc,
            } => {
                // new_op(ctx, ctor, &regs[arg_start], argc)
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, ctor);
                let disp = (arg_start as i32) * 8;
                buf.extend_from_slice(&[0x49, 0x8D, 0x95]); // lea rdx, [r13 + disp]
                buf.extend_from_slice(&disp.to_le_bytes());
                buf.push(0xB9); // mov ecx, argc
                buf.extend_from_slice(&(argc as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 32);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::InstanceOf { dst, obj, ctor } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                emit_load_reg(&mut buf, 2, ctor);
                emit_call_vtable(&mut buf, 33);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::HasProp { dst, key, obj } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, key);
                emit_load_reg(&mut buf, 2, obj);
                emit_call_vtable(&mut buf, 34);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::TypeOfGlobal { dst, name } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&name.0.to_le_bytes());
                emit_call_vtable(&mut buf, 35);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::BitXor { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 36);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Shl { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 37);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::Shr { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 38);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::UShr { dst, a, b } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, a);
                emit_load_reg(&mut buf, 2, b);
                emit_call_vtable(&mut buf, 39);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::BitNot { dst, src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 40);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::ArrPush { arr, val } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, arr);
                emit_load_reg(&mut buf, 2, val);
                emit_call_vtable(&mut buf, 41);
            }
            Op::PushTry { catch_pc, err_reg } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&catch_pc.to_le_bytes());
                buf.push(0xBA);
                buf.extend_from_slice(&(err_reg as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 42);
            }
            Op::PopTry => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_call_vtable(&mut buf, 43);
            }
            Op::CloseUpval { reg } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(reg as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 45);
            }
            Op::DeleteById { dst, obj, name } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                buf.push(0xBA);
                buf.extend_from_slice(&name.0.to_le_bytes());
                emit_call_vtable(&mut buf, 46);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::DeleteByVal { dst, obj, key } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                emit_load_reg(&mut buf, 2, key);
                emit_call_vtable(&mut buf, 47);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::CallSpread {
                dst,
                callee,
                this_reg,
                args_arr,
            } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, callee);
                emit_load_reg(&mut buf, 2, this_reg);
                emit_load_reg(&mut buf, 1, args_arr);
                emit_call_vtable(&mut buf, 48);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::NewSpread {
                dst,
                ctor,
                args_arr,
            } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, ctor);
                emit_load_reg(&mut buf, 2, args_arr);
                emit_call_vtable(&mut buf, 49);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::NewRegExp { dst, pat, flags } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0xBE]);
                buf.extend_from_slice(&(pat as u32).to_le_bytes());
                buf.push(0xBA);
                buf.extend_from_slice(&(flags as u32).to_le_bytes());
                emit_call_vtable(&mut buf, 50);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::GetIter { dst, src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 51);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::ForInKeys { dst, obj } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, obj);
                emit_call_vtable(&mut buf, 52);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst);
            }
            Op::IterNext {
                dst_val,
                dst_done,
                iter,
            } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, iter);
                emit_call_vtable(&mut buf, 53);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
                emit_store_reg(&mut buf, 0, dst_val);
                let off = core::mem::offset_of!(JitRuntimeCtx, scratch_u64) as u32;
                buf.extend_from_slice(&[0x49, 0x8B, 0x84, 0x24]);
                buf.extend_from_slice(&off.to_le_bytes());
                emit_store_reg(&mut buf, 0, dst_done);
            }
            Op::IterClose { iter } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, iter);
                emit_call_vtable(&mut buf, 54);
                emit_check_bailout(&mut buf, &mut bailout_fixups);
            }
            Op::Throw { src } => {
                buf.extend_from_slice(&[0x4C, 0x89, 0xE7]);
                emit_load_reg(&mut buf, 6, src);
                emit_call_vtable(&mut buf, 25);
                // unconditional jump to bailout epilogue
                buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
                bailout_fixups.push(buf.len() - 4);
            }
            Op::Ret { src } => {
                emit_load_reg(&mut buf, 0, src);
                emit_epilogue(&mut buf);
            }
            _ => return None,
        }
    }
    op_offsets[ops.len()] = buf.len();

    // Default fallthrough return undefined
    emit_mov_imm64_rax(&mut buf, VAL_UNDEFINED_U64);
    emit_epilogue(&mut buf);

    if !bailout_fixups.is_empty() {
        let bail_off = buf.len() as i32;
        if !catch_pcs.is_empty() {
            // pop_try_on_throw(ctx, regs_ptr) -> catch_pc or u32::MAX
            buf.extend_from_slice(&[0x4C, 0x89, 0xE7, 0x4C, 0x89, 0xEE]);
            emit_call_vtable(&mut buf, 44);
            for &cp in &catch_pcs {
                buf.push(0x3D); // cmp eax, cp
                buf.extend_from_slice(&cp.to_le_bytes());
                buf.extend_from_slice(&[0x0F, 0x84, 0, 0, 0, 0]); // je catch_pc
                fixups.push((buf.len() - 4, cp as usize));
            }
        }
        emit_mov_imm64_rax(&mut buf, VAL_UNDEFINED_U64);
        emit_epilogue(&mut buf);
        for pos in bailout_fixups {
            let rel = bail_off - ((pos + 4) as i32);
            buf[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
        }
    }

    for (pos, target_pc) in fixups.into_iter().chain(osr_fixups.into_iter()) {
        let target_off = *op_offsets.get(target_pc)? as i32;
        let rel = target_off - ((pos + 4) as i32);
        buf[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
    }

    let (ptr, len) = alloc_wx_executable(&buf)?;
    Some(CompiledValueJit { ptr, len, tier })
}

#[cfg(all(feature = "jit", feature = "std", target_arch = "aarch64"))]
fn compile_value_aarch64(ops: &[Op], tier: JitTier) -> Option<CompiledValueJit> {
    // ABI: extern "C" fn(x0: ctx, x1: regs, w2: start_pc) -> x0: u64
    // Callee-saved: x19=ctx, x20=regs, x21=vtable, w22=start_pc
    let mut words: alloc::vec::Vec<u32> = alloc::vec::Vec::with_capacity(ops.len() * 8 + 32);
    let emit = |w: &mut alloc::vec::Vec<u32>, insn: u32| w.push(insn);

    // stp x29, x30, [sp, #-48]!; mov x29, sp; stp x19, x20, [sp, #16]; stp x21, x22, [sp, #32]
    emit(&mut words, 0xA9BD_7BFD);
    emit(&mut words, 0x9100_03FD);
    emit(&mut words, 0xA901_53F3);
    emit(&mut words, 0xA902_5BF5);
    // mov x19, x0; mov x20, x1; mov w22, w2; ldr x21, [x19, #16]
    emit(&mut words, 0xAA00_03F3);
    emit(&mut words, 0xAA01_03F4);
    emit(&mut words, 0x2A02_03F6);
    emit(&mut words, 0xF940_0A75);

    let emit_mov_imm64 = |w: &mut alloc::vec::Vec<u32>, rd: u32, val: u64| {
        w.push(0xD280_0000 | (((val as u32) & 0xFFFF) << 5) | rd);
        w.push(0xF2A0_0000 | ((((val >> 16) as u32) & 0xFFFF) << 5) | rd);
        w.push(0xF2C0_0000 | ((((val >> 32) as u32) & 0xFFFF) << 5) | rd);
        w.push(0xF2E0_0000 | ((((val >> 48) as u32) & 0xFFFF) << 5) | rd);
    };
    let emit_ldr_reg = |w: &mut alloc::vec::Vec<u32>, rt: u32, r: u16| {
        w.push(0xF940_0280 | ((r as u32) << 10) | rt);
    };
    let emit_str_reg = |w: &mut alloc::vec::Vec<u32>, rt: u32, r: u16| {
        w.push(0xF900_0280 | ((r as u32) << 10) | rt);
    };
    let emit_call_slot = |w: &mut alloc::vec::Vec<u32>, slot: usize| {
        // ldr x9, [x21, #(slot*8)]; blr x9
        w.push(0xF940_02A9 | ((slot as u32) << 10));
        w.push(0xD63F_0120);
    };
    let emit_epilogue = |w: &mut alloc::vec::Vec<u32>| {
        w.push(0xA942_5BF5); // ldp x21, x22, [sp, #32]
        w.push(0xA941_53F3); // ldp x19, x20, [sp, #16]
        w.push(0xA8C3_7BFD); // ldp x29, x30, [sp], #48
        w.push(0xD65F_03C0); // ret
    };

    let mut is_osr_target = alloc::vec![false; ops.len()];
    for &op in ops {
        match op {
            Op::Jump { target }
            | Op::JumpIfFalse { target, .. }
            | Op::JumpIfTrue { target, .. }
            | Op::JumpIfNullish { target, .. }
            | Op::LtImmJumpFalse { target, .. } => {
                if (target as usize) < ops.len() {
                    is_osr_target[target as usize] = true;
                }
            }
            _ => {}
        }
    }

    let mut osr_fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut osr_zero_fixup = None;
    if is_osr_target.iter().any(|&b| b) {
        osr_zero_fixup = Some(words.len());
        emit(&mut words, 0x3400_0016); // cbz w22, pc_0
        for (pc, &is_t) in is_osr_target.iter().enumerate() {
            if is_t && pc <= 4095 {
                // cmp w22, #pc; b.eq target
                emit(&mut words, 0x7100_02DF | ((pc as u32) << 10));
                osr_fixups.push((words.len(), pc));
                emit(&mut words, 0x5400_0000); // b.eq
            }
        }
    }

    let mut op_offsets = alloc::vec![0usize; ops.len() + 1];
    let mut fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new();
    let mut bailout_fixups: alloc::vec::Vec<usize> = alloc::vec::Vec::new();

    if let Some(pos) = osr_zero_fixup {
        let delta = (words.len() as i32) - (pos as i32);
        words[pos] = 0x3400_0016 | (((delta as u32) & 0x7FFFF) << 5);
    }

    let emit_check_bailout = |w: &mut alloc::vec::Vec<u32>, bf: &mut alloc::vec::Vec<usize>| {
        // ldrb w9, [x19, #24]; cbnz w9, bailout
        w.push(0x3940_6269);
        bf.push(w.len());
        w.push(0x3500_0009);
    };

    for (pc, &op) in ops.iter().enumerate() {
        op_offsets[pc] = words.len();
        match op {
            Op::LoadUndef { dst } => {
                emit_mov_imm64(&mut words, 0, VAL_UNDEFINED_U64);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::LoadNull { dst } => {
                emit_mov_imm64(&mut words, 0, VAL_NULL_U64);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::LoadBool { dst, val } => {
                emit_mov_imm64(&mut words, 0, if val { VAL_TRUE_U64 } else { VAL_FALSE_U64 });
                emit_str_reg(&mut words, 0, dst);
            }
            Op::LoadI32 { dst, val } => {
                emit_mov_imm64(&mut words, 0, TAG_INT_U64 | ((val as u32) as u64));
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Move { dst, src } => {
                emit_ldr_reg(&mut words, 0, src);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::LoadK { dst, k } => {
                emit(&mut words, 0xAA13_03E0); // mov x0, x19
                emit(&mut words, 0x5280_0001 | ((k as u32) << 5)); // mov w1, #k
                emit_call_slot(&mut words, 0);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::GetGlobal { dst, name, ic } => {
                emit(&mut words, 0xAA13_03E0);
                emit_mov_imm64(&mut words, 1, name.0 as u64);
                emit(&mut words, 0x5280_0002 | ((ic as u32) << 5));
                emit_call_slot(&mut words, 1);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::SetGlobal { src, name, ic } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, src);
                emit_mov_imm64(&mut words, 2, name.0 as u64);
                emit(&mut words, 0x5280_0003 | ((ic as u32) << 5));
                emit_call_slot(&mut words, 2);
                emit_check_bailout(&mut words, &mut bailout_fixups);
            }
            Op::Add { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 3);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::BitOr { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 27);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::UpdateLocal { .. } => return None,
            Op::AddImm { dst, a, imm } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_mov_imm64(&mut words, 2, TAG_INT_U64 | ((imm as u32) as u64));
                emit_call_slot(&mut words, 3);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Sub { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 4);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::SubImm { dst, a, imm } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_mov_imm64(&mut words, 2, TAG_INT_U64 | ((imm as u32) as u64));
                emit_call_slot(&mut words, 4);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Mul { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 5);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Div { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 6);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Mod { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 7);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Lt { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 8);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::LtImm { dst, a, imm } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_mov_imm64(&mut words, 2, TAG_INT_U64 | ((imm as u32) as u64));
                emit_call_slot(&mut words, 8);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Le { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 9);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Gt { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 10);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Ge { dst, a, b } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 11);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Eq { dst, a, b } | Op::Ne { dst, a, b } => {
                let is_ne = matches!(op, Op::Ne { .. });
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 12);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                if is_ne {
                    emit_mov_imm64(&mut words, 9, 7);
                    emit(&mut words, 0xCA09_0000); // eor x0, x0, x9
                }
                emit_str_reg(&mut words, 0, dst);
            }
            Op::StrictEq { dst, a, b } | Op::StrictNe { dst, a, b } => {
                let is_ne = matches!(op, Op::StrictNe { .. });
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_ldr_reg(&mut words, 2, b);
                emit_call_slot(&mut words, 13);
                if is_ne {
                    emit_mov_imm64(&mut words, 9, 7);
                    emit(&mut words, 0xCA09_0000);
                }
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Neg { dst, src } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, src);
                emit_call_slot(&mut words, 14);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Not { dst, src } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, src);
                emit_call_slot(&mut words, 15);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Jump { target } => {
                if (target as usize) <= pc {
                    emit(&mut words, 0xAA13_03E0);
                    emit_call_slot(&mut words, 26);
                    emit_check_bailout(&mut words, &mut bailout_fixups);
                }
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x1400_0000);
            }
            Op::JumpIfFalse { cond, target } | Op::JumpIfTrue { cond, target } => {
                if (target as usize) <= pc {
                    emit(&mut words, 0xAA13_03E0);
                    emit_call_slot(&mut words, 26);
                    emit_check_bailout(&mut words, &mut bailout_fixups);
                }
                let is_true = matches!(op, Op::JumpIfTrue { .. });
                emit_ldr_reg(&mut words, 0, cond);
                emit_call_slot(&mut words, 16);
                fixups.push((words.len(), target as usize));
                emit(&mut words, if is_true { 0x3500_0000 } else { 0x3400_0000 });
            }
            Op::LtImmJumpFalse { a, imm, target } => {
                if (target as usize) <= pc {
                    emit(&mut words, 0xAA13_03E0);
                    emit_call_slot(&mut words, 26);
                    emit_check_bailout(&mut words, &mut bailout_fixups);
                }
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, a);
                emit_mov_imm64(&mut words, 2, TAG_INT_U64 | ((imm as u32) as u64));
                emit_call_slot(&mut words, 8);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_mov_imm64(&mut words, 9, VAL_FALSE_U64);
                emit(&mut words, 0xEB09_001F); // cmp x0, x9
                fixups.push((words.len(), target as usize));
                emit(&mut words, 0x5400_0000); // b.eq
            }
            Op::NewObj { dst } => {
                emit(&mut words, 0xAA13_03E0);
                emit_call_slot(&mut words, 17);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::NewArr { dst, start, count } => {
                emit(&mut words, 0xAA13_03E0);
                emit(&mut words, 0xAA14_03E1);
                emit(&mut words, 0x5280_0002 | ((start as u32) << 5));
                emit(&mut words, 0x5280_0003 | ((count as u32) << 5));
                emit_call_slot(&mut words, 18);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::GetById { dst, obj, name, ic } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, obj);
                emit_mov_imm64(&mut words, 2, name.0 as u64);
                emit(&mut words, 0x5280_0003 | ((ic as u32) << 5));
                emit_call_slot(&mut words, 19);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::SetById { obj, name, val, ic } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, obj);
                emit_mov_imm64(&mut words, 2, name.0 as u64);
                emit_ldr_reg(&mut words, 3, val);
                emit(&mut words, 0x5280_0004 | ((ic as u32) << 5));
                emit_call_slot(&mut words, 20);
                emit_check_bailout(&mut words, &mut bailout_fixups);
            }
            Op::GetByVal { dst, obj, key } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, obj);
                emit_ldr_reg(&mut words, 2, key);
                emit_call_slot(&mut words, 21);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::SetByVal { obj, key, val } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, obj);
                emit_ldr_reg(&mut words, 2, key);
                emit_ldr_reg(&mut words, 3, val);
                emit_call_slot(&mut words, 22);
                emit_check_bailout(&mut words, &mut bailout_fixups);
            }
            Op::Closure { dst, fn_idx } => {
                emit(&mut words, 0xAA13_03E0);
                emit(&mut words, 0x5280_0001 | ((fn_idx as u32) << 5));
                emit_call_slot(&mut words, 23);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Call {
                dst,
                callee,
                this_reg,
                arg_start,
                argc,
            } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, callee);
                emit_ldr_reg(&mut words, 2, this_reg);
                emit_mov_imm64(&mut words, 9, (arg_start as u64) * 8);
                emit(&mut words, 0x8B09_0283); // add x3, x20, x9
                emit(&mut words, 0x5280_0004 | ((argc as u32) << 5));
                emit_call_slot(&mut words, 24);
                emit_check_bailout(&mut words, &mut bailout_fixups);
                emit_str_reg(&mut words, 0, dst);
            }
            Op::Throw { src } => {
                emit(&mut words, 0xAA13_03E0);
                emit_ldr_reg(&mut words, 1, src);
                emit_call_slot(&mut words, 25);
                bailout_fixups.push(words.len());
                emit(&mut words, 0x1400_0000);
            }
            Op::Ret { src } => {
                emit_ldr_reg(&mut words, 0, src);
                emit_epilogue(&mut words);
            }
            _ => return None,
        }
    }
    op_offsets[ops.len()] = words.len();

    emit_mov_imm64(&mut words, 0, VAL_UNDEFINED_U64);
    emit_epilogue(&mut words);

    if !bailout_fixups.is_empty() {
        let bail_w = words.len();
        emit_mov_imm64(&mut words, 0, VAL_UNDEFINED_U64);
        emit_epilogue(&mut words);
        for patch_at in bailout_fixups {
            let delta = (bail_w as i32) - (patch_at as i32);
            let insn = words[patch_at];
            if (insn & 0xFC00_0000) == 0x1400_0000 {
                words[patch_at] = 0x1400_0000 | ((delta as u32) & 0x03FF_FFFF);
            } else {
                words[patch_at] = (insn & 0xFF00_001F) | (((delta as u32) & 0x7FFFF) << 5);
            }
        }
    }

    for (patch_at, target_pc) in fixups.into_iter().chain(osr_fixups.into_iter()) {
        let target_w = *op_offsets.get(target_pc)?;
        let delta = (target_w as i32) - (patch_at as i32);
        let insn = words[patch_at];
        if (insn & 0xFC00_0000) == 0x1400_0000 {
            words[patch_at] = 0x1400_0000 | ((delta as u32) & 0x03FF_FFFF);
        } else {
            words[patch_at] = (insn & 0xFF00_001F) | (((delta as u32) & 0x7FFFF) << 5);
        }
    }

    let bytes: alloc::vec::Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let (ptr, len) = alloc_wx_executable(&bytes)?;
    Some(CompiledValueJit { ptr, len, tier })
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) fn invoke_value_jit_safe(
    vm: &mut crate::interp::Vm,
    jit: CompiledValueJit,
    code: crate::heap::GcPtr<crate::bytecode::CodeBlock>,
    closure: Option<crate::heap::GcPtr<crate::object::Closure>>,
    base: usize,
    needed: usize,
    start_pc: u32,
) -> Result<crate::value::Value, crate::value::Value> {
    let vtable = JitValueVtable {
        load_k: tramp_load_k,
        get_global: tramp_get_global,
        set_global: tramp_set_global,
        add: tramp_add,
        sub: tramp_sub,
        mul: tramp_mul,
        div: tramp_div,
        mod_op: tramp_mod,
        lt: tramp_lt,
        le: tramp_le,
        gt: tramp_gt,
        ge: tramp_ge,
        eq: tramp_eq,
        strict_eq: tramp_strict_eq,
        neg: tramp_neg,
        not: tramp_not,
        is_truthy: tramp_is_truthy,
        new_obj: tramp_new_obj,
        new_arr: tramp_new_arr,
        get_by_id: tramp_get_by_id,
        set_by_id: tramp_set_by_id,
        get_by_val: tramp_get_by_val,
        set_by_val: tramp_set_by_val,
        closure: tramp_closure,
        call: tramp_call,
        throw_val: tramp_throw_val,
        check_interrupt: tramp_check_interrupt,
        bitor: tramp_bitor,
        get_upval: tramp_get_upval,
        set_upval: tramp_set_upval,
        type_of: tramp_type_of,
        bit_and: tramp_bit_and,
        new_op: tramp_new_op,
        instance_of: tramp_instance_of,
        has_prop: tramp_has_prop,
        type_of_global: tramp_type_of_global,
        bit_xor: tramp_bit_xor,
        shl: tramp_shl,
        shr: tramp_shr,
        ushr: tramp_ushr,
        bit_not: tramp_bit_not,
        arr_push: tramp_arr_push,
        push_try: tramp_push_try,
        pop_try: tramp_pop_try,
        pop_try_on_throw: tramp_pop_try_on_throw,
        close_upval: tramp_close_upval,
        delete_by_id: tramp_delete_by_id,
        delete_by_val: tramp_delete_by_val,
        call_spread: tramp_call_spread,
        new_spread: tramp_new_spread,
        new_regexp: tramp_new_regexp,
        get_iter: tramp_get_iter,
        for_in_keys: tramp_for_in_keys,
        iter_next: tramp_iter_next,
        iter_close: tramp_iter_close,
    };
    if vm.jit_depth >= 128
        || vm.frames.len() + vm.jit_depth >= vm.limits.max_frames
    {
        return Err(vm.make_range_error("Maximum call stack size exceeded"));
    }
    if vm.regs.len() < base + needed {
        vm.regs.resize(base + needed, crate::value::Value::UNDEFINED);
    }
    let old_top = vm.reg_top;
    vm.reg_top = base + needed;
    vm.jit_depth += 1;
    vm.jit_reg_bases.push(base);
    if let Some(cl) = closure {
        vm.jit_closures.push(cl);
    }
    let regs_ptr = unsafe { vm.regs.as_mut_ptr().add(base) as *mut u64 };
    let old_try_len = vm.jit_try_stack.len();
    let mut ctx = JitRuntimeCtx {
        vm: (vm as *mut crate::interp::Vm) as *mut core::ffi::c_void,
        code: code.as_header().as_ptr() as *const core::ffi::c_void,
        vtable: &vtable as *const JitValueVtable,
        bailout: 0,
        deopt_pc: 0,
        exception: crate::value::Value::UNDEFINED.raw_bits(),
        closure: closure
            .map(|c| c.as_header().as_ptr() as *const core::ffi::c_void)
            .unwrap_or(core::ptr::null()),
        try_stack_base: old_try_len,
        reg_base: base,
        regs_ptr,
        scratch_u64: 0,
    };
    let raw = unsafe { jit.call_value(&mut ctx, regs_ptr, start_pc) };
    vm.jit_try_stack.truncate(old_try_len);
    vm.close_upvalues_from(base);
    vm.reg_top = old_top;
    vm.jit_depth -= 1;
    vm.jit_reg_bases.pop();
    if closure.is_some() {
        vm.jit_closures.pop();
    }
    if ctx.bailout != 0 {
        Err(crate::value::Value::from_raw_bits(ctx.exception))
    } else {
        Ok(crate::value::Value::from_raw_bits(raw))
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[inline(always)]
unsafe fn unpack_ctx<'a>(
    ctx: *mut JitRuntimeCtx,
) -> (&'a mut crate::interp::Vm, crate::heap::GcPtr<CodeBlock>) {
    let vm = unsafe { &mut *((*ctx).vm as *mut crate::interp::Vm) };
    let code = unsafe {
        crate::heap::GcPtr::from_header(core::ptr::NonNull::new_unchecked(
            (*ctx).code as *mut crate::heap::GcHeader,
        ))
    };
    (vm, code)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[inline(always)]
fn finish_res(ctx: *mut JitRuntimeCtx, res: Result<crate::value::Value, crate::value::Value>) -> u64 {
    unsafe {
        let vm = &*((*ctx).vm as *const crate::interp::Vm);
        (*ctx).regs_ptr = vm.regs.as_ptr().add((*ctx).reg_base) as *mut u64;
    }
    match res {
        Ok(v) => v.raw_bits(),
        Err(e) => unsafe {
            (*ctx).bailout = 1;
            (*ctx).exception = e.raw_bits();
            crate::value::Value::UNDEFINED.raw_bits()
        },
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_load_k(ctx: *mut JitRuntimeCtx, k: u16) -> u64 {
    let (_, code) = unsafe { unpack_ctx(ctx) };
    code.consts
        .get(k as usize)
        .copied()
        .unwrap_or(crate::value::Value::UNDEFINED)
        .raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_get_global(ctx: *mut JitRuntimeCtx, name_id: u32, _ic: u16) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(ctx, vm.jit_get_global(name_id))
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_set_global(ctx: *mut JitRuntimeCtx, val: u64, name_id: u32, _ic: u16) {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    let _ = finish_res(
        ctx,
        vm.jit_set_global(crate::value::Value::from_raw_bits(val), name_id, code.is_strict)
            .map(|_| crate::value::Value::UNDEFINED),
    );
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_bitor(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_bitor_slow(crate::value::Value::from_raw_bits(a), crate::value::Value::from_raw_bits(b));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_add(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_add(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_sub(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_sub(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_mul(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_mul(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_div(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_div(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_mod(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_mod(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_lt(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_cmp_num(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
            0,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_le(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_cmp_num(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
            1,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_gt(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_cmp_num(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
            2,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_ge(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_cmp_num(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
            3,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_eq(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_eq(
            crate::value::Value::from_raw_bits(a),
            crate::value::Value::from_raw_bits(b),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_strict_eq(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    crate::value::Value::from_bool(vm.strict_eq(
        crate::value::Value::from_raw_bits(a),
        crate::value::Value::from_raw_bits(b),
    ))
    .raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_neg(ctx: *mut JitRuntimeCtx, a: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(ctx, vm.jit_neg(crate::value::Value::from_raw_bits(a)))
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_not(_ctx: *mut JitRuntimeCtx, a: u64) -> u64 {
    crate::value::Value::from_bool(!crate::value::Value::from_raw_bits(a).to_boolean()).raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_is_truthy(val: u64) -> u32 {
    u32::from(crate::value::Value::from_raw_bits(val).to_boolean())
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_new_obj(ctx: *mut JitRuntimeCtx) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    vm.jit_new_obj().raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_new_arr(
    ctx: *mut JitRuntimeCtx,
    regs: *const u64,
    start: u16,
    count: u16,
) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let slice = unsafe {
        core::slice::from_raw_parts(
            regs.add(start as usize) as *const crate::value::Value,
            count as usize,
        )
    };
    vm.jit_new_arr(slice).raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_get_by_id(ctx: *mut JitRuntimeCtx, obj: u64, name_id: u32, ic: u16) -> u64 {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.get_prop_with_ic(
            crate::value::Value::from_raw_bits(obj),
            crate::string::AtomId(name_id),
            Some(code),
            ic,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_set_by_id(
    ctx: *mut JitRuntimeCtx,
    obj: u64,
    name_id: u32,
    val: u64,
    ic: u16,
) {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    let _ = finish_res(
        ctx,
        vm.jit_set_by_id(
            crate::value::Value::from_raw_bits(obj),
            name_id,
            crate::value::Value::from_raw_bits(val),
            code,
            ic,
        )
        .map(|_| crate::value::Value::UNDEFINED),
    );
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_get_by_val(ctx: *mut JitRuntimeCtx, obj: u64, key: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.get_prop_by_val_pub(
            crate::value::Value::from_raw_bits(obj),
            crate::value::Value::from_raw_bits(key),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_set_by_val(ctx: *mut JitRuntimeCtx, obj: u64, key: u64, val: u64) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let _ = finish_res(
        ctx,
        vm.set_by_val(
            crate::value::Value::from_raw_bits(obj),
            crate::value::Value::from_raw_bits(key),
            crate::value::Value::from_raw_bits(val),
        )
        .map(|_| crate::value::Value::UNDEFINED),
    );
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_closure(ctx: *mut JitRuntimeCtx, fn_idx: u16) -> u64 {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    vm.jit_closure(code, fn_idx).raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_call(
    ctx: *mut JitRuntimeCtx,
    callee: u64,
    this_val: u64,
    arg_base: *const u64,
    argc: u16,
) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let args = unsafe {
        core::slice::from_raw_parts(arg_base as *const crate::value::Value, argc as usize)
    };
    finish_res(
        ctx,
        vm.call_value(
            crate::value::Value::from_raw_bits(callee),
            crate::value::Value::from_raw_bits(this_val),
            args,
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_throw_val(ctx: *mut JitRuntimeCtx, val: u64) {
    let _ = finish_res(ctx, Err(crate::value::Value::from_raw_bits(val)));
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_check_interrupt(ctx: *mut JitRuntimeCtx) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    #[cfg(target_arch = "x86_64")]
    {
        // Round to 4096-step boundary so `(vm.steps & 16383) == 0` in `check_limits_and_gc`
        // fires reliably every 4th call (16,384 iterations) regardless of initial `vm.steps`.
        vm.steps = (vm.steps.wrapping_add(4096)) & !0xFFF;
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        vm.steps = vm.steps.wrapping_add(1);
    }
    if let Err(err) = vm.check_limits_and_gc() {
        let _ = finish_res(ctx, Err(err));
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_get_upval(ctx: *mut JitRuntimeCtx, uv: u16) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let cl_ptr = unsafe { (*ctx).closure };
    if cl_ptr.is_null() {
        return crate::value::Value::UNDEFINED.raw_bits();
    }
    let closure = unsafe {
        crate::heap::GcPtr::<crate::object::Closure>::from_header(
            core::ptr::NonNull::new_unchecked(cl_ptr as *mut crate::heap::GcHeader),
        )
    };
    if let Some(&uv_ptr) = closure.upvalues.get(uv as usize) {
        let val = match uv_ptr.location {
            Some(slot) => vm.regs[slot],
            None => uv_ptr.closed,
        };
        if val.is_tdz() {
            let err = vm.make_reference_error("Cannot access variable before initialization");
            return finish_res(ctx, Err(err));
        }
        return val.raw_bits();
    }
    crate::value::Value::UNDEFINED.raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_set_upval(ctx: *mut JitRuntimeCtx, uv: u16, val_bits: u64) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let cl_ptr = unsafe { (*ctx).closure };
    if cl_ptr.is_null() {
        return;
    }
    let closure = unsafe {
        crate::heap::GcPtr::<crate::object::Closure>::from_header(
            core::ptr::NonNull::new_unchecked(cl_ptr as *mut crate::heap::GcHeader),
        )
    };
    let val = crate::value::Value::from_raw_bits(val_bits);
    if let Some(&uv_ptr) = closure.upvalues.get(uv as usize) {
        let mut uv_mut = uv_ptr;
        match uv_mut.location {
            Some(slot) => vm.regs[slot] = val,
            None => uv_mut.closed = val,
        }
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_type_of(ctx: *mut JitRuntimeCtx, val_bits: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let val = crate::value::Value::from_raw_bits(val_bits);
    let s = vm.typeof_str(val);
    crate::string::JsString::from_str_alloc(&mut vm.heap, s)
        .as_value()
        .raw_bits()
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_bit_and(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let va = crate::value::Value::from_raw_bits(a);
    let vb = crate::value::Value::from_raw_bits(b);
    let res = vm.op_bitand_slow(va, vb);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_new_op(
    ctx: *mut JitRuntimeCtx,
    ctor: u64,
    arg_base: *const u64,
    argc: u16,
) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let args = unsafe {
        core::slice::from_raw_parts(arg_base as *const crate::value::Value, argc as usize)
    };
    finish_res(
        ctx,
        vm.construct_value(crate::value::Value::from_raw_bits(ctor), args),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_instance_of(ctx: *mut JitRuntimeCtx, obj: u64, ctor: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_instance_of(
            crate::value::Value::from_raw_bits(obj),
            crate::value::Value::from_raw_bits(ctor),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_has_prop(ctx: *mut JitRuntimeCtx, key: u64, obj: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(
        ctx,
        vm.jit_has_prop(
            crate::value::Value::from_raw_bits(key),
            crate::value::Value::from_raw_bits(obj),
        ),
    )
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_type_of_global(ctx: *mut JitRuntimeCtx, name_id: u32) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    finish_res(ctx, vm.jit_typeof_global(name_id))
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_bit_xor(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_bitxor_slow(crate::value::Value::from_raw_bits(a), crate::value::Value::from_raw_bits(b));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_shl(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_shl_slow(crate::value::Value::from_raw_bits(a), crate::value::Value::from_raw_bits(b));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_shr(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_shr_slow(crate::value::Value::from_raw_bits(a), crate::value::Value::from_raw_bits(b));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_ushr(ctx: *mut JitRuntimeCtx, a: u64, b: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_ushr_slow(crate::value::Value::from_raw_bits(a), crate::value::Value::from_raw_bits(b));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_bit_not(ctx: *mut JitRuntimeCtx, a: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let res = vm.op_bitnot_slow(crate::value::Value::from_raw_bits(a));
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_arr_push(ctx: *mut JitRuntimeCtx, arr: u64, val: u64) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    vm.jit_arr_push(
        crate::value::Value::from_raw_bits(arr),
        crate::value::Value::from_raw_bits(val),
    );
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_push_try(ctx: *mut JitRuntimeCtx, catch_pc: u32, err_reg: u16) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    vm.jit_try_stack.push((catch_pc, err_reg));
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_pop_try(ctx: *mut JitRuntimeCtx) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let base = unsafe { (*ctx).try_stack_base };
    if vm.jit_try_stack.len() > base {
        vm.jit_try_stack.pop();
    }
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_pop_try_on_throw(ctx: *mut JitRuntimeCtx, regs_ptr: *mut u64) -> u32 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let base = unsafe { (*ctx).try_stack_base };
    if vm.jit_try_stack.len() > base
        && let Some((catch_pc, err_reg)) = vm.jit_try_stack.pop()
    {
        unsafe {
            *regs_ptr.add(err_reg as usize) = (*ctx).exception;
            (*ctx).bailout = 0;
            (*ctx).exception = VAL_UNDEFINED_U64;
        }
        return catch_pc;
    }
    u32::MAX
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_close_upval(ctx: *mut JitRuntimeCtx, reg: u16) {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let base = unsafe { (*ctx).reg_base };
    vm.close_upvalues_from(base + reg as usize);
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_delete_by_id(ctx: *mut JitRuntimeCtx, obj: u64, name_id: u32) -> u64 {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    let recv = crate::value::Value::from_raw_bits(obj);
    let atom = crate::string::AtomId(name_id);
    let res = vm.delete_by_id(recv, atom, code.is_strict).map(crate::value::Value::from_bool);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_delete_by_val(ctx: *mut JitRuntimeCtx, obj: u64, key: u64) -> u64 {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    let recv = crate::value::Value::from_raw_bits(obj);
    let kv = crate::value::Value::from_raw_bits(key);
    let res = vm.delete_by_val(recv, kv, code.is_strict).map(crate::value::Value::from_bool);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_call_spread(ctx: *mut JitRuntimeCtx, callee: u64, this_v: u64, args_arr: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let c = crate::value::Value::from_raw_bits(callee);
    let t = crate::value::Value::from_raw_bits(this_v);
    let a = crate::value::Value::from_raw_bits(args_arr);
    let args: alloc::vec::Vec<crate::value::Value> = a
        .as_object()
        .map(|o| o.elements.clone())
        .unwrap_or_default();
    let res = vm.call_value(c, t, &args);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_new_spread(ctx: *mut JitRuntimeCtx, ctor: u64, args_arr: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let c = crate::value::Value::from_raw_bits(ctor);
    let a = crate::value::Value::from_raw_bits(args_arr);
    let args: alloc::vec::Vec<crate::value::Value> = a
        .as_object()
        .map(|o| o.elements.clone())
        .unwrap_or_default();
    let res = vm.construct_value(c, &args);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_new_regexp(ctx: *mut JitRuntimeCtx, pat: u16, flags: u16) -> u64 {
    let (vm, code) = unsafe { unpack_ctx(ctx) };
    let res = vm.new_regexp_from_consts(code, pat, flags);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_get_iter(ctx: *mut JitRuntimeCtx, src: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let sv = crate::value::Value::from_raw_bits(src);
    let res = vm.make_iterator(sv);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_for_in_keys(ctx: *mut JitRuntimeCtx, obj: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let v = crate::value::Value::from_raw_bits(obj);
    let res = vm.for_in_keys_val(v);
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_iter_next(ctx: *mut JitRuntimeCtx, iter: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let iv = crate::value::Value::from_raw_bits(iter);
    let next_atom = vm.realm.atoms.intern("next");
    let next_fn = if let Some(io) = iv.as_object() {
        vm.realm.get_prop_on(io, next_atom).unwrap_or(crate::value::Value::UNDEFINED)
    } else {
        crate::value::Value::UNDEFINED
    };
    let res = match vm.call_value(next_fn, iv, &[]) {
        Ok(r) => {
            if r.is_object() {
                let val_atom = vm.realm.atoms.intern("value");
                let done_atom = vm.realm.atoms.intern("done");
                match vm.get_prop_by_atom(r, val_atom) {
                    Ok(vv) => match vm.get_prop_by_atom(r, done_atom) {
                        Ok(dv) => {
                            unsafe {
                                (*ctx).scratch_u64 =
                                    crate::value::Value::from_bool(dv.to_boolean()).raw_bits();
                            }
                            Ok(vv)
                        }
                        Err(e) => Err(e),
                    },
                    Err(e) => Err(e),
                }
            } else {
                unsafe {
                    (*ctx).scratch_u64 = crate::value::Value::from_bool(true).raw_bits();
                }
                Ok(crate::value::Value::UNDEFINED)
            }
        }
        Err(e) => Err(e),
    };
    finish_res(ctx, res)
}

#[cfg(all(
    feature = "jit",
    feature = "std",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
extern "C" fn tramp_iter_close(ctx: *mut JitRuntimeCtx, iter: u64) -> u64 {
    let (vm, _) = unsafe { unpack_ctx(ctx) };
    let iv = crate::value::Value::from_raw_bits(iter);
    let res = if iv.as_object().is_some() {
        let ret_atom = vm.realm.atoms.intern("return");
        match vm.get_prop_by_atom(iv, ret_atom) {
            Ok(ret_fn) => {
                if !ret_fn.is_nullish() {
                    if !crate::builtins::is_callable(ret_fn) {
                        Err(vm.make_type_error("Iterator return is not a function"))
                    } else {
                        match vm.call_value(ret_fn, iv, &[]) {
                            Ok(r) if !r.is_object() => {
                                Err(vm.make_type_error("Iterator result is not an object"))
                            }
                            Ok(_) => Ok(crate::value::Value::UNDEFINED),
                            Err(e) => Err(e),
                        }
                    }
                } else {
                    Ok(crate::value::Value::UNDEFINED)
                }
            }
            Err(e) => Err(e),
        }
    } else {
        Ok(crate::value::Value::UNDEFINED)
    };
    finish_res(ctx, res)
}
