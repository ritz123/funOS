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

global_asm!(
    ".section .rodata.user, \"a\"",
    "linux_compat_msg:",
    ".ascii \"linux-compat user: write(1,...) via int 0x80 + linux numbers\\n\"",
    "linux_compat_msg_end:",
    ".section .text.user, \"ax\"",
    ".global linux_compat_entry",
    "linux_compat_entry:",
    // write(1, linux_compat_msg, len)
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + linux_compat_msg]",
    "lea rdx, [rip + linux_compat_msg_end]",
    "sub rdx, rsi",
    "int 0x80",
    // getpid()
    "mov rax, 39",
    "int 0x80",
    // exit_group(0)
    "xor rdi, rdi",
    "mov rax, 231",
    "int 0x80",
    "3:",
    "hlt",
    "jmp 3b",
);

global_asm!(
    ".section .rodata.user, \"a\"",
    "linux_execve_path:",
    ".ascii \"/bin/busybox\\0\"",
    ".section .text.user, \"ax\"",
    ".global linux_compat_execve_entry",
    "linux_compat_execve_entry:",
    // execve(\"/bin/busybox\", NULL, NULL)
    "mov rax, 59",
    "lea rdi, [rip + linux_execve_path]",
    "xor rsi, rsi",
    "xor rdx, rdx",
    "int 0x80",
    // If we ever get here, execve failed; exit_group(1).
    "mov rdi, 1",
    "mov rax, 231",
    "int 0x80",
    "4:",
    "hlt",
    "jmp 4b",
);

global_asm!(
    ".section .rodata.user, \"a\"",
    "busybox_sh_banner:",
    ".ascii \"BusyBox v1.36.0 (compat) built-in shell\\n\"",
    "busybox_sh_banner_end:",
    "busybox_sh_prompt:",
    ".ascii \"busybox sh> \"",
    "busybox_sh_prompt_end:",
    ".section .bss.user, \"aw\", @nobits",
    ".balign 16",
    "busybox_sh_buf:",
    ".skip 256",
    ".section .text.user, \"ax\"",
    ".global linux_busybox_sh_entry",
    "linux_busybox_sh_entry:",
    // Print startup banner once.
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_banner]",
    "lea rdx, [rip + busybox_sh_banner_end]",
    "sub rdx, rsi",
    "int 0x80",
    "5:",
    // Prompt
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_prompt]",
    "lea rdx, [rip + busybox_sh_prompt_end]",
    "sub rdx, rsi",
    "int 0x80",
    // Read one line/chunk from stdin.
    "mov rax, 0",
    "mov rdi, 0",
    "lea rsi, [rip + busybox_sh_buf]",
    "mov rdx, 255",
    "int 0x80",
    "cmp rax, 0",
    "jle 5b",
    // Echo input back to stdout.
    "mov rbx, rax",
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_buf]",
    "mov rdx, rbx",
    "int 0x80",
    "jmp 5b",
);

extern "C" {
    pub fn user_entry() -> !;
    #[allow(dead_code)]
    pub fn linux_compat_entry() -> !;
    #[allow(dead_code)]
    pub fn linux_compat_execve_entry() -> !;
    #[allow(dead_code)]
    pub fn linux_busybox_sh_entry() -> !;
}
