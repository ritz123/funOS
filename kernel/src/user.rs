//! Ring-3 entry (`user_entry`) in `.text.user`.
use core::arch::global_asm;

global_asm!(
    ".section .text.user, \"ax\"",
    ".global user_entry",
    "user_entry:",
    "mov rdi, 85",
    "xor rax, rax",
    "int 0x80",
    "2:",
    "pause",
    "jmp 2b",
);

extern "C" {
    pub fn user_entry() -> !;
}
