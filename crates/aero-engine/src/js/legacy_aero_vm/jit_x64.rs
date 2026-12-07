//! Native x86_64 baseline JIT compiler for numeric AeroJS bytecode functions.
//!
//! Compiles eligible integer-arithmetic bytecode functions directly into
//! executable x86_64 machine code in `mmap` memory (`PROT_READ | PROT_EXEC`)
//! using the System V AMD64 ABI (`rdi`, `rsi`, `rdx`, `rcx` -> `rax`).

#[cfg(all(feature = "std", target_arch = "x86_64", target_os = "linux"))]
mod imp {
    use super::super::Op;
    use std::vec::Vec;

    /// Executable native machine-code buffer backed by `mmap`.
    pub struct JitCode {
        ptr: *mut u8,
        len: usize,
    }

    impl JitCode {
        /// Calls the JIT-compiled function with up to 4 `i64` arguments.
        ///
        /// # Safety
        /// `self.ptr` must point to valid SysV AMD64 machine code produced by `compile_i64_fn`.
        pub unsafe fn call4(&self, a0: i64, a1: i64, a2: i64, a3: i64) -> i64 {
            let f: extern "C" fn(i64, i64, i64, i64) -> i64 = core::mem::transmute(self.ptr);
            f(a0, a1, a2, a3)
        }
    }

    impl Drop for JitCode {
        fn drop(&mut self) {
            if !self.ptr.is_null() && self.len > 0 {
                unsafe {
                    libc::munmap(self.ptr.cast(), self.len);
                }
            }
        }
    }

    /// Emits x86_64 machine code for a self-contained integer bytecode function.
    /// Returns `None` if the function uses opcodes outside the integer JIT subset.
    pub fn compile_i64_fn(
        ops: &[Op],
        consts_i64: &[Option<i64>],
        arity: usize,
        locals: usize,
    ) -> Option<JitCode> {
        if arity > 4 || locals > 64 || ops.is_empty() {
            return None;
        }
        // Quick eligibility scan
        for op in ops {
            match op {
                Op::LoadConst(idx) => {
                    consts_i64.get(*idx).copied().flatten()?;
                }
                Op::LoadLocal(_)
                | Op::StoreLocal(_)
                | Op::Add
                | Op::Sub
                | Op::Mul
                | Op::Div
                | Op::Mod
                | Op::Lt
                | Op::Le
                | Op::Gt
                | Op::Ge
                | Op::Eq
                | Op::StrictEq
                | Op::Not
                | Op::Neg
                | Op::Pop
                | Op::Dup
                | Op::Jump(_)
                | Op::JumpIfFalse(_)
                | Op::Ret => {}
                _ => return None,
            }
        }

        let mut code: Vec<u8> = Vec::with_capacity(ops.len() * 12 + 64);
        let frame_bytes = (((locals.max(4) + 1) * 8 + 15) & !15) as i32;

        // Prologue: push rbp; mov rbp, rsp; sub rsp, frame_bytes
        code.push(0x55);
        code.extend_from_slice(&[0x48, 0x89, 0xE5]);
        code.extend_from_slice(&[0x48, 0x81, 0xEC]);
        code.extend_from_slice(&frame_bytes.to_le_bytes());

        // Spill SysV args rdi, rsi, rdx, rcx into [rbp - 8*(i+1)]
        let arg_regs: [u8; 4] = [0x7D, 0x75, 0x55, 0x4D]; // mov [rbp+disp8], rdi/rsi/rdx/rcx
        for (i, &modrm) in arg_regs.iter().enumerate().take(arity) {
            let disp = -((i as i8 + 1) * 8);
            code.extend_from_slice(&[0x48, 0x89, modrm, disp as u8]);
        }

        let mut op_offsets: Vec<usize> = Vec::with_capacity(ops.len() + 1);
        let mut jump_patches: Vec<(usize, usize)> = Vec::new(); // (patch_offset, target_op_idx)

        let emit_store_local = |buf: &mut Vec<u8>, slot: usize| {
            let disp = -(((slot + 1) as i32) * 8);
            if (-128..=127).contains(&disp) {
                buf.extend_from_slice(&[0x48, 0x89, 0x45, disp as i8 as u8]); // mov [rbp+disp8], rax
            } else {
                buf.extend_from_slice(&[0x48, 0x89, 0x85]); // mov [rbp+disp32], rax
                buf.extend_from_slice(&disp.to_le_bytes());
            }
        };
        let emit_load_local = |buf: &mut Vec<u8>, slot: usize| {
            let disp = -(((slot + 1) as i32) * 8);
            if (-128..=127).contains(&disp) {
                buf.extend_from_slice(&[0x48, 0x8B, 0x45, disp as i8 as u8]); // mov rax, [rbp+disp8]
            } else {
                buf.extend_from_slice(&[0x48, 0x8B, 0x85]); // mov rax, [rbp+disp32]
                buf.extend_from_slice(&disp.to_le_bytes());
            }
        };

        for op in ops {
            op_offsets.push(code.len());
            match *op {
                Op::LoadConst(idx) => {
                    let val = consts_i64[idx]?;
                    // movabs rax, imm64; push rax
                    code.extend_from_slice(&[0x48, 0xB8]);
                    code.extend_from_slice(&val.to_le_bytes());
                    code.push(0x50);
                }
                Op::LoadLocal(slot) => {
                    emit_load_local(&mut code, slot);
                    code.push(0x50); // push rax
                }
                Op::StoreLocal(slot) => {
                    // pop rax; store; keep value on stack? StoreLocal peeks/stores or pops:
                    // In our VM, StoreLocal pops top of stack.
                    code.push(0x58); // pop rax
                    emit_store_local(&mut code, slot);
                }
                Op::Pop => {
                    code.push(0x58); // pop rax
                }
                Op::Dup => {
                    // mov rax, [rsp]; push rax
                    code.extend_from_slice(&[0x48, 0x8B, 0x04, 0x24, 0x50]);
                }
                Op::Neg => {
                    code.push(0x58); // pop rax
                    code.extend_from_slice(&[0x48, 0xF7, 0xD8]); // neg rax
                    code.push(0x50); // push rax
                }
                Op::Not => {
                    code.push(0x58); // pop rax
                    code.extend_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
                    code.extend_from_slice(&[0x0F, 0x94, 0xC0]); // sete al
                    code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]); // movzx rax, al
                    code.push(0x50);
                }
                Op::Add => {
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x01, 0xC8]); // add rax, rcx
                    code.push(0x50);
                }
                Op::Sub => {
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x29, 0xC8]); // sub rax, rcx
                    code.push(0x50);
                }
                Op::Mul => {
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x0F, 0xAF, 0xC1]); // imul rax, rcx
                    code.push(0x50);
                }
                Op::Div => {
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                    code.extend_from_slice(&[0x75, 0x04]); // jnz +4
                    code.extend_from_slice(&[0x31, 0xC0, 0xEB, 0x05]); // xor eax, eax; jmp +5
                    code.extend_from_slice(&[0x48, 0x99]); // cqo
                    code.extend_from_slice(&[0x48, 0xF7, 0xF9]); // idiv rcx
                    code.push(0x50);
                }
                Op::Mod => {
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x85, 0xC9]); // test rcx, rcx
                    code.extend_from_slice(&[0x75, 0x04]); // jnz +4
                    code.extend_from_slice(&[0x31, 0xD2, 0xEB, 0x05]); // xor edx, edx; jmp +5
                    code.extend_from_slice(&[0x48, 0x99]); // cqo
                    code.extend_from_slice(&[0x48, 0xF7, 0xF9]); // idiv rcx
                    code.push(0x52); // push rdx
                }
                Op::Lt | Op::Le | Op::Gt | Op::Ge | Op::Eq | Op::StrictEq => {
                    let setcc = match *op {
                        Op::Lt => 0x9C, // setl
                        Op::Le => 0x9E, // setle
                        Op::Gt => 0x9F, // setg
                        Op::Ge => 0x9D, // setge
                        _ => 0x94,      // sete
                    };
                    code.extend_from_slice(&[0x59, 0x58]); // pop rcx; pop rax
                    code.extend_from_slice(&[0x48, 0x39, 0xC8]); // cmp rax, rcx
                    code.extend_from_slice(&[0x0F, setcc, 0xC0]); // setcc al
                    code.extend_from_slice(&[0x48, 0x0F, 0xB6, 0xC0]); // movzx rax, al
                    code.push(0x50);
                }
                Op::Jump(target) => {
                    code.push(0xE9); // jmp rel32
                    jump_patches.push((code.len(), target));
                    code.extend_from_slice(&0i32.to_le_bytes());
                }
                Op::JumpIfFalse(target) => {
                    code.push(0x58); // pop rax
                    code.extend_from_slice(&[0x48, 0x85, 0xC0]); // test rax, rax
                    code.extend_from_slice(&[0x0F, 0x84]); // jz rel32
                    jump_patches.push((code.len(), target));
                    code.extend_from_slice(&0i32.to_le_bytes());
                }
                Op::Ret => {
                    code.push(0x58); // pop rax
                    code.extend_from_slice(&[0x48, 0x89, 0xEC]); // mov rsp, rbp
                    code.push(0x5D); // pop rbp
                    code.push(0xC3); // ret
                }
                _ => return None,
            }
        }
        op_offsets.push(code.len());

        // Epilogue fallback (return 0 if function fell off the end)
        code.extend_from_slice(&[0x31, 0xC0]); // xor eax, eax
        code.extend_from_slice(&[0x48, 0x89, 0xEC]); // mov rsp, rbp
        code.push(0x5D); // pop rbp
        code.push(0xC3); // ret

        // Patch relative 32-bit jump targets
        for (patch_at, target_op) in jump_patches {
            let target_off = *op_offsets.get(target_op)? as isize;
            let next_ip = (patch_at + 4) as isize;
            let rel = i32::try_from(target_off - next_ip).ok()?;
            code[patch_at..patch_at + 4].copy_from_slice(&rel.to_le_bytes());
        }

        let page_size = 4096usize;
        let map_len = (code.len() + page_size - 1) & !(page_size - 1);
        unsafe {
            let ptr = libc::mmap(
                core::ptr::null_mut(),
                map_len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
                -1,
                0,
            );
            if ptr == libc::MAP_FAILED {
                return None;
            }
            core::ptr::copy_nonoverlapping(code.as_ptr(), ptr.cast::<u8>(), code.len());
            if libc::mprotect(ptr, map_len, libc::PROT_READ | libc::PROT_EXEC) != 0 {
                libc::munmap(ptr, map_len);
                return None;
            }
            Some(JitCode {
                ptr: ptr.cast::<u8>(),
                len: map_len,
            })
        }
    }
}

#[cfg(all(feature = "std", target_arch = "x86_64", target_os = "linux"))]
pub use imp::{compile_i64_fn, JitCode};

#[cfg(not(all(feature = "std", target_arch = "x86_64", target_os = "linux")))]
pub struct JitCode;

#[cfg(not(all(feature = "std", target_arch = "x86_64", target_os = "linux")))]
impl JitCode {
    pub unsafe fn call4(&self, _a0: i64, _a1: i64, _a2: i64, _a3: i64) -> i64 {
        0
    }
}

#[cfg(not(all(feature = "std", target_arch = "x86_64", target_os = "linux")))]
pub fn compile_i64_fn(
    _ops: &[super::Op],
    _consts_i64: &[Option<i64>],
    _arity: usize,
    _locals: usize,
) -> Option<JitCode> {
    None
}
