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
    "busybox_sh_cmd_unknown:",
    ".ascii \"sh: command not found\\n\"",
    "busybox_sh_cmd_unknown_end:",
    "busybox_sh_ls_out:",
    ".ascii \"bin dev etc proc\\n\"",
    "busybox_sh_ls_out_end:",
    "busybox_sh_ps_out:",
    ".ascii \"PID TTY CMD\\n1 ttyS0 sh\\n\"",
    "busybox_sh_ps_out_end:",
    "busybox_sh_help_out:",
    ".ascii \"commands: help ls ps echo motd\\n\"",
    "busybox_sh_help_out_end:",
    "busybox_sh_motd_path:",
    ".ascii \"/etc/motd\\0\"",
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
    "mov rbx, rax",
    // Tiny built-in command parser: help, ls, ps.
    "lea rsi, [rip + busybox_sh_buf]",
    // ls
    "cmp byte ptr [rsi + 0], 0x6c",
    "jne 6f",
    "cmp byte ptr [rsi + 1], 0x73",
    "jne 6f",
    "mov al, byte ptr [rsi + 2]",
    "cmp al, 0x0a",
    "je 7f",
    "test al, al",
    "je 7f",
    "6:",
    // ps
    "cmp byte ptr [rsi + 0], 0x70",
    "jne 8f",
    "cmp byte ptr [rsi + 1], 0x73",
    "jne 8f",
    "mov al, byte ptr [rsi + 2]",
    "cmp al, 0x0a",
    "je 9f",
    "test al, al",
    "je 9f",
    "8:",
    // help
    "cmp byte ptr [rsi + 0], 0x68", // h
    "jne 10f",
    "cmp byte ptr [rsi + 1], 0x65", // e
    "jne 10f",
    "cmp byte ptr [rsi + 2], 0x6c", // l
    "jne 10f",
    "cmp byte ptr [rsi + 3], 0x70", // p
    "jne 10f",
    "mov al, byte ptr [rsi + 4]",
    "cmp al, 0x0a",
    "je 11f",
    "test al, al",
    "je 11f",
    "10:",
    // echo [text]
    "cmp byte ptr [rsi + 0], 0x65", // e
    "jne 12f",
    "cmp byte ptr [rsi + 1], 0x63", // c
    "jne 12f",
    "cmp byte ptr [rsi + 2], 0x68", // h
    "jne 12f",
    "cmp byte ptr [rsi + 3], 0x6f", // o
    "jne 12f",
    "mov al, byte ptr [rsi + 4]",
    "cmp al, 0x0a",
    "je 13f",
    "test al, al",
    "je 13f",
    "cmp al, 0x20",
    "jne 12f",
    // Write rest of the line after 'echo '.
    "mov rdx, rbx",
    "sub rdx, 5",
    "jle 13f",
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_buf + 5]",
    "int 0x80",
    "jmp 5b",
    "13:",
    // echo with no args -> newline
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_prompt_end]", // points to '\n' from prompt? no -> safer literal below
    "mov byte ptr [rip + busybox_sh_buf], 0x0a",
    "lea rsi, [rip + busybox_sh_buf]",
    "mov rdx, 1",
    "int 0x80",
    "jmp 5b",
    "12:",
    // motd
    "cmp byte ptr [rsi + 0], 0x6d", // m
    "jne 14f",
    "cmp byte ptr [rsi + 1], 0x6f", // o
    "jne 14f",
    "cmp byte ptr [rsi + 2], 0x74", // t
    "jne 14f",
    "cmp byte ptr [rsi + 3], 0x64", // d
    "jne 14f",
    "mov al, byte ptr [rsi + 4]",
    "cmp al, 0x0a",
    "je 15f",
    "test al, al",
    "je 15f",
    "14:",
    // Unknown
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_cmd_unknown]",
    "lea rdx, [rip + busybox_sh_cmd_unknown_end]",
    "sub rdx, rsi",
    "int 0x80",
    "jmp 5b",
    "7:",
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_ls_out]",
    "lea rdx, [rip + busybox_sh_ls_out_end]",
    "sub rdx, rsi",
    "int 0x80",
    "jmp 5b",
    "9:",
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_ps_out]",
    "lea rdx, [rip + busybox_sh_ps_out_end]",
    "sub rdx, rsi",
    "int 0x80",
    "jmp 5b",
    "11:",
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_help_out]",
    "lea rdx, [rip + busybox_sh_help_out_end]",
    "sub rdx, rsi",
    "int 0x80",
    "jmp 5b",
    "15:",
    // fd = openat(AT_FDCWD, \"/etc/motd\", 0, 0)
    "mov rax, 257",
    "mov rdi, -100",
    "lea rsi, [rip + busybox_sh_motd_path]",
    "xor rdx, rdx",
    "xor r10, r10",
    "int 0x80",
    "cmp rax, 0",
    "jl 5b",
    "mov r12, rax",
    // n = read(fd, buf, 255)
    "mov rax, 0",
    "mov rdi, r12",
    "lea rsi, [rip + busybox_sh_buf]",
    "mov rdx, 255",
    "int 0x80",
    "cmp rax, 0",
    "jle 16f",
    "mov r13, rax",
    // write(1, buf, n)
    "mov rax, 1",
    "mov rdi, 1",
    "lea rsi, [rip + busybox_sh_buf]",
    "mov rdx, r13",
    "int 0x80",
    "16:",
    // close(fd)
    "mov rax, 3",
    "mov rdi, r12",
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
