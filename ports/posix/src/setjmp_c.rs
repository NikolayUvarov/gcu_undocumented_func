//! ABI-exact `<setjmp.h>` (`setjmp`, `longjmp`, `_setjmp`, `_longjmp`, `sigsetjmp`, `siglongjmp`) for `x86_64` (System V
//! AMD64) and `aarch64` (AAPCS64, including `d8`–`d15` SIMD/FP callee-saved registers) (650-DEV-0005).
//!
//! `jmp_buf` / `sigjmp_buf` layout (`[u64; 24]` = 192 bytes on both architectures):
//! - `x86_64`: `[0..6]` = `rbx, rbp, r12..r15`, `[6]` = caller `rsp`, `[7]` = caller `rip`;
//! - `aarch64`: `[0..12]` = `x19..x30`, `[12]` = caller `sp`, `[13..21]` = `d8..d15`;
//! - `[22]` = saved `sigset_t`, `[23]` = `1` when signal mask was saved (`sigsetjmp(env, savesigs != 0)`), else `0`.

use core::ffi::c_int;
use crate::signal_c::{current_sigmask, set_sigmask};

#[cfg(all(target_os = "none", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[no_mangle]
pub unsafe extern "C" fn __mind_sigsetjmp_save_mask(env: *mut u64) -> c_int {
    *env.add(22) = current_sigmask();
    *env.add(23) = 1;
    0
}

#[cfg(all(target_os = "none", target_arch = "x86_64"))]
core::arch::global_asm!(
    ".hidden __mind_sigsetjmp_save_mask",
    ".section .text.setjmp,\"ax\",@progbits",
    ".globl setjmp",
    ".type setjmp, @function",
    ".globl _setjmp",
    ".type _setjmp, @function",
    "setjmp:",
    "_setjmp:",
    "mov [rdi + 0], rbx",
    "mov [rdi + 8], rbp",
    "mov [rdi + 16], r12",
    "mov [rdi + 24], r13",
    "mov [rdi + 32], r14",
    "mov [rdi + 40], r15",
    "lea rax, [rsp + 8]",
    "mov [rdi + 48], rax",
    "mov rax, [rsp]",
    "mov [rdi + 56], rax",
    "mov qword ptr [rdi + 184], 0",
    "xor eax, eax",
    "ret",
    ".size setjmp, . - setjmp",

    ".section .text.sigsetjmp,\"ax\",@progbits",
    ".globl sigsetjmp",
    ".type sigsetjmp, @function",
    "sigsetjmp:",
    "mov [rdi + 0], rbx",
    "mov [rdi + 8], rbp",
    "mov [rdi + 16], r12",
    "mov [rdi + 24], r13",
    "mov [rdi + 32], r14",
    "mov [rdi + 40], r15",
    "lea rax, [rsp + 8]",
    "mov [rdi + 48], rax",
    "mov rax, [rsp]",
    "mov [rdi + 56], rax",
    "test esi, esi",
    "jnz __mind_sigsetjmp_save_mask",
    "mov qword ptr [rdi + 184], 0",
    "xor eax, eax",
    "ret",
    ".size sigsetjmp, . - sigsetjmp",

    ".section .text.longjmp,\"ax\",@progbits",
    ".globl longjmp",
    ".type longjmp, @function",
    ".globl _longjmp",
    ".type _longjmp, @function",
    "longjmp:",
    "_longjmp:",
    "mov eax, esi",
    "test eax, eax",
    "mov ecx, 1",
    "cmove eax, ecx",
    "mov rbx, [rdi + 0]",
    "mov rbp, [rdi + 8]",
    "mov r12, [rdi + 16]",
    "mov r13, [rdi + 24]",
    "mov r14, [rdi + 32]",
    "mov r15, [rdi + 40]",
    "mov rsp, [rdi + 48]",
    "jmp qword ptr [rdi + 56]",
    ".size longjmp, . - longjmp",
);

#[cfg(all(target_os = "none", target_arch = "aarch64"))]
core::arch::global_asm!(
    ".hidden __mind_sigsetjmp_save_mask",
    ".section .text.setjmp,\"ax\",@progbits",
    ".globl setjmp",
    ".type setjmp, %function",
    ".globl _setjmp",
    ".type _setjmp, %function",
    "setjmp:",
    "_setjmp:",
    "stp x19, x20, [x0, #0]",
    "stp x21, x22, [x0, #16]",
    "stp x23, x24, [x0, #32]",
    "stp x25, x26, [x0, #48]",
    "stp x27, x28, [x0, #64]",
    "stp x29, x30, [x0, #80]",
    "mov x2, sp",
    "str x2, [x0, #96]",
    "stp d8,  d9,  [x0, #104]",
    "stp d10, d11, [x0, #120]",
    "stp d12, d13, [x0, #136]",
    "stp d14, d15, [x0, #152]",
    "str xzr, [x0, #184]",
    "mov w0, #0",
    "ret",
    ".size setjmp, . - setjmp",

    ".section .text.sigsetjmp,\"ax\",@progbits",
    ".globl sigsetjmp",
    ".type sigsetjmp, %function",
    "sigsetjmp:",
    "stp x19, x20, [x0, #0]",
    "stp x21, x22, [x0, #16]",
    "stp x23, x24, [x0, #32]",
    "stp x25, x26, [x0, #48]",
    "stp x27, x28, [x0, #64]",
    "stp x29, x30, [x0, #80]",
    "mov x2, sp",
    "str x2, [x0, #96]",
    "stp d8,  d9,  [x0, #104]",
    "stp d10, d11, [x0, #120]",
    "stp d12, d13, [x0, #136]",
    "stp d14, d15, [x0, #152]",
    "cbz w1, 1f",
    "b __mind_sigsetjmp_save_mask",
    "1:",
    "str xzr, [x0, #184]",
    "mov w0, #0",
    "ret",
    ".size sigsetjmp, . - sigsetjmp",

    ".section .text.longjmp,\"ax\",@progbits",
    ".globl longjmp",
    ".type longjmp, %function",
    ".globl _longjmp",
    ".type _longjmp, %function",
    "longjmp:",
    "_longjmp:",
    "ldp x19, x20, [x0, #0]",
    "ldp x21, x22, [x0, #16]",
    "ldp x23, x24, [x0, #32]",
    "ldp x25, x26, [x0, #48]",
    "ldp x27, x28, [x0, #64]",
    "ldp x29, x30, [x0, #80]",
    "ldr x2, [x0, #96]",
    "mov sp, x2",
    "ldp d8,  d9,  [x0, #104]",
    "ldp d10, d11, [x0, #120]",
    "ldp d12, d13, [x0, #136]",
    "ldp d14, d15, [x0, #152]",
    "cmp w1, #0",
    "csinc w0, w1, wzr, ne",
    "ret",
    ".size longjmp, . - longjmp",
);

#[cfg(all(target_os = "none", any(target_arch = "x86_64", target_arch = "aarch64")))]
extern "C" {
    fn longjmp(env: *mut u64, val: c_int) -> !;
}

#[cfg(all(target_os = "none", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[no_mangle]
pub unsafe extern "C" fn siglongjmp(env: *mut u64, val: c_int) -> ! {
    if *env.add(23) != 0 {
        set_sigmask(*env.add(22));
    }
    longjmp(env, val)
}
