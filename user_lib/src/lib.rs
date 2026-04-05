//! Minimal ring-3 helpers for `int 0x80` (same ABI as the kernel Phase 3 demo).
#![no_std]

pub use abi::*;

/// `rax` = syscall number; `rdi`, `rsi`, `rdx` = args. Returns `rax` after the interrupt.
///
/// Clobbers per kernel convention: treat `rcx`, `r11`, and others as volatile across this boundary.
#[inline]
pub unsafe fn syscall3(mut nr: u64, a: u64, b: u64, c: u64) -> u64 {
    core::arch::asm!(
        "int 0x80",
        inout("rax") nr,
        in("rdi") a,
        in("rsi") b,
        in("rdx") c,
    );
    nr
}

#[inline]
pub unsafe fn syscall1(nr: u64, a: u64) -> u64 {
    syscall3(nr, a, 0, 0)
}

#[inline]
pub unsafe fn syscall0(nr: u64) -> u64 {
    syscall3(nr, 0, 0, 0)
}
