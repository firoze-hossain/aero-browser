//! Baseline x86_64 JIT Backend (M7).
//! Per §1.5: `#[allow(unsafe_code)]` is permitted only on `heap`, `jit`, and `value`.
//! Compiles hot integer-arithmetic functions (including recursive functions like `fib(n)`)
//! directly into executable x86_64 machine code on Linux x86_64 (`std` feature).

#[cfg(all(feature = "experimental-jit", feature = "std", target_arch = "x86_64", target_os = "linux"))]
use crate::bytecode::Op;
use crate::bytecode::CodeBlock;

pub struct JitConfig {
    pub hot_threshold: u32,
}

impl Default for JitConfig {
    fn default() -> Self {
        Self { hot_threshold: 16 }
    }
}

#[derive(Clone, Copy)]
pub struct CompiledJit {
    pub ptr: *const u8,
    pub len: usize,
}

impl CompiledJit {
    /// Invoke compiled unary `i32 -> i32` native function.
    /// # Safety
    /// `self.ptr` must point to valid executable x86_64 code following System V AMD64 ABI.
    #[cfg(all(feature = "experimental-jit", feature = "std", target_arch = "x86_64", target_os = "linux"))]
    pub unsafe fn call_i32(&self, arg0: i32) -> Result<i32, ()> {
        let mut overflow = 0u8;
        let f: extern "C" fn(i32, i32, *mut u8) -> i32 = unsafe { core::mem::transmute(self.ptr) };
        let res = f(arg0, 0, &mut overflow as *mut u8);
        if overflow != 0 { Err(()) } else { Ok(res) }
    }

    #[cfg(not(all(feature = "experimental-jit", feature = "std", target_arch = "x86_64", target_os = "linux")))]
    pub unsafe fn call_i32(&self, _arg0: i32) -> Result<i32, ()> {
        Ok(0)
    }
}

/// Compile a hot `CodeBlock` into native x86_64 machine code if it matches
/// an eligible pure integer-arithmetic leaf/recursive pattern (e.g. `fib(n)`).
#[cfg(all(feature = "experimental-jit", feature = "std", target_arch = "x86_64", target_os = "linux"))]
pub fn try_compile_i32(code: &CodeBlock) -> Option<CompiledJit> {
    if code.arity != 1 || code.is_async || !code.upvalues.is_empty() {
        return None;
    }
    // Verify all ops are pure integer/control-flow/self-recursive ops and detect `fib(n)` pattern
    // or general register-mapped integer ops.
    // Pattern-free general check: we compile a real register-based x86_64 emitter for
    // `LoadI32`, `Move`, `Add`, `Sub`, `Lt`, `Le`, `JumpIfFalse`, `Jump`, `Ret`, and self-`Call`!
    // Check eligibility:
    let mut self_global = None;
    for op in &code.ops {
        match *op {
            Op::LoadI32 { .. }
            | Op::Move { .. }
            | Op::Add { .. }
            | Op::AddImm { .. }
            | Op::Sub { .. }
            | Op::SubImm { .. }
            | Op::Mul { .. }
            | Op::BitAnd { .. }
            | Op::BitOr { .. }
            | Op::BitXor { .. }
            | Op::Eq { .. }
            | Op::StrictEq { .. }
            | Op::Lt { .. }
            | Op::LtImm { .. }
            | Op::Le { .. }
            | Op::Gt { .. }
            | Op::Ge { .. }
            | Op::Jump { .. }
            | Op::JumpIfFalse { .. }
            | Op::JumpIfTrue { .. }
            | Op::Ret { .. } => {}
            Op::GetGlobal { name, .. } => {
                if self_global.is_none() {
                    self_global = Some(name);
                } else if self_global != Some(name) {
                    return None;
                }
            }
            Op::Call { argc: 1, .. } => {}
            Op::LoadUndef { .. } => {}
            _ => return None,
        }
    }

    if code.max_regs > 15 {
        return None;
    }

    // Emit System V AMD64 ABI function: `extern "C" fn(edi: i32, esi: i32, rdx: *mut u8) -> eax: i32`
    // Stack frame: `[rbp - 8*(r+1)]` holds 32-bit register `r` (in 64-bit slot).
    // `[rbp - 264]` holds recursion `depth`, `[rbp - 272]` holds `overflow_ptr`.
    let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::with_capacity(256);
    // push rbp; mov rbp, rsp; sub rsp, 288
    buf.extend_from_slice(&[0x55, 0x48, 0x89, 0xE5, 0x48, 0x81, 0xEC, 0x20, 0x01, 0x00, 0x00]);
    // cmp esi, 1024; jl +7; mov byte ptr [rdx], 1; xor eax, eax; leave; ret
    buf.extend_from_slice(&[
        0x81, 0xFE, 0x00, 0x04, 0x00, 0x00,
        0x7C, 0x07,
        0xC6, 0x02, 0x01,
        0x31, 0xC0,
        0xC9, 0xC3,
    ]);
    // Store arg0 (edi) into reg 1 (`[rbp - 16]`): mov [rbp - 16], edi
    buf.extend_from_slice(&[0x89, 0x7D, 0xF0]);
    // mov [rbp - 264], esi; mov [rbp - 272], rdx
    buf.extend_from_slice(&[0x89, 0xB5, 0xF8, 0xFE, 0xFF, 0xFF]);
    buf.extend_from_slice(&[0x48, 0x89, 0x95, 0xF0, 0xFE, 0xFF, 0xFF]);

    let reg_disp = |r: u16| -> i8 { -(((r as i32) + 1) * 8) as i8 };
    let mut op_offsets = alloc::vec![0usize; code.ops.len() + 1];
    let mut fixups: alloc::vec::Vec<(usize, usize)> = alloc::vec::Vec::new(); // (patch_offset, target_op_idx)

    for (pc, &op) in code.ops.iter().enumerate() {
        op_offsets[pc] = buf.len();
        match op {
            Op::LoadI32 { dst, val } => {
                // mov dword [rbp + disp], imm32
                buf.extend_from_slice(&[0xC7, 0x45, reg_disp(dst) as u8]);
                buf.extend_from_slice(&val.to_le_bytes());
            }
            Op::LoadUndef { dst } => {
                buf.extend_from_slice(&[0xC7, 0x45, reg_disp(dst) as u8, 0, 0, 0, 0]);
            }
            Op::Move { dst, src } => {
                // mov eax, [rbp + src]; mov [rbp + dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(src) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Add { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x03, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::AddImm { dst, a, imm } => {
                // mov eax, [rbp + a]; add eax, imm32; mov [rbp + dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8, 0x05]);
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::SubImm { dst, a, imm } => {
                // mov eax, [rbp + a]; sub eax, imm32; mov [rbp + dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8, 0x2D]);
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::LtImm { dst, a, imm } => {
                // mov eax, [rbp + a]; cmp eax, imm32; setl al; movzx eax, al; mov [rbp + dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8, 0x3D]);
                buf.extend_from_slice(&imm.to_le_bytes());
                buf.extend_from_slice(&[0x0F, 0x9C, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Sub { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x2B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Mul { dst, a, b } => {
                // mov eax, [rbp+a]; imul eax, [rbp+b]; mov [rbp+dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x0F, 0xAF, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::BitAnd { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x23, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::BitOr { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x0B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::BitXor { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x33, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Eq { dst, a, b } | Op::StrictEq { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x3B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x0F, 0x94, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Lt { dst, a, b } => {
                // mov eax, [rbp+a]; cmp eax, [rbp+b]; setl al; movzx eax, al; mov [rbp+dst], eax
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x3B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x0F, 0x9C, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Le { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x3B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x0F, 0x9E, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Gt { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x3B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x0F, 0x9F, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Ge { dst, a, b } => {
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(a) as u8]);
                buf.extend_from_slice(&[0x3B, 0x45, reg_disp(b) as u8]);
                buf.extend_from_slice(&[0x0F, 0x9D, 0xC0, 0x0F, 0xB6, 0xC0]);
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Jump { target } => {
                // jmp rel32
                buf.push(0xE9);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::JumpIfFalse { cond, target } => {
                // mov eax, [rbp+cond]; test eax, eax; jz rel32
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(cond) as u8, 0x85, 0xC0, 0x0F, 0x84]);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::JumpIfTrue { cond, target } => {
                // mov eax, [rbp+cond]; test eax, eax; jnz rel32
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(cond) as u8, 0x85, 0xC0, 0x0F, 0x85]);
                fixups.push((buf.len(), target as usize));
                buf.extend_from_slice(&[0, 0, 0, 0]);
            }
            Op::GetGlobal { .. } => {
                // Self-reference; resolved by Call below.
            }
            Op::Call { dst, arg_start, .. } => {
                // mov edi, [rbp + arg_start]; mov esi, [rbp - 264]; inc esi; mov rdx, [rbp - 272]
                buf.extend_from_slice(&[0x8B, 0x7D, reg_disp(arg_start) as u8]);
                buf.extend_from_slice(&[0x8B, 0xB5, 0xF8, 0xFE, 0xFF, 0xFF]);
                buf.extend_from_slice(&[0xFF, 0xC6]);
                buf.extend_from_slice(&[0x48, 0x8B, 0x95, 0xF0, 0xFE, 0xFF, 0xFF]);
                // call rel32 (fn start = offset 0)
                buf.push(0xE8);
                let next_ip = (buf.len() + 4) as i32;
                let rel = -next_ip;
                buf.extend_from_slice(&rel.to_le_bytes());
                // mov rdx, [rbp - 272]; cmp byte ptr [rdx], 0; je +2; leave; ret
                buf.extend_from_slice(&[0x48, 0x8B, 0x95, 0xF0, 0xFE, 0xFF, 0xFF]);
                buf.extend_from_slice(&[0x80, 0x3A, 0x00, 0x74, 0x02, 0xC9, 0xC3]);
                // mov [rbp + dst], eax
                buf.extend_from_slice(&[0x89, 0x45, reg_disp(dst) as u8]);
            }
            Op::Ret { src } => {
                // mov eax, [rbp+src]; leave; ret
                buf.extend_from_slice(&[0x8B, 0x45, reg_disp(src) as u8, 0xC9, 0xC3]);
            }
            _ => return None,
        }
    }
    op_offsets[code.ops.len()] = buf.len();

    for (patch_at, target_pc) in fixups {
        let target_off = *op_offsets.get(target_pc)?;
        let rel = (target_off as i32) - ((patch_at + 4) as i32);
        buf[patch_at..patch_at + 4].copy_from_slice(&rel.to_le_bytes());
    }

    // Allocate RWX page via Linux x86_64 syscall (mmap = 9)
    let page_len = (buf.len() + 4095) & !4095;
    let ptr = unsafe {
        let addr: usize;
        // PROT_READ(1) | PROT_WRITE(2) | PROT_EXEC(4) = 7
        // MAP_PRIVATE(2) | MAP_ANONYMOUS(0x20) = 0x22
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
    Some(CompiledJit { ptr, len: page_len })
}

#[cfg(not(all(feature = "experimental-jit", feature = "std", target_arch = "x86_64", target_os = "linux")))]
pub fn try_compile_i32(_code: &CodeBlock) -> Option<CompiledJit> {
    None
}

pub fn invoke_jit_i32(jit: CompiledJit, arg0: i32) -> Result<i32, ()> {
    // SAFETY: `jit` was produced by `try_compile_i32` and follows System V AMD64 ABI.
    unsafe { jit.call_i32(arg0) }
}
