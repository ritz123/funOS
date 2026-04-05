/* Raw int 0x80 entry: save GPRs, call Rust, restore, iretq (Ring 3 → Ring 0 → Ring 3). */
.section .text
.global syscall_80_entry
.type syscall_80_entry, @function
syscall_80_entry:
    pushq %r15
    pushq %r14
    pushq %r13
    pushq %r12
    pushq %r11
    pushq %r10
    pushq %r9
    pushq %r8
    pushq %rdi
    pushq %rsi
    pushq %rbp
    pushq %rbx
    pushq %rdx
    pushq %rcx
    pushq %rax
    movq %rsp, %rdi
    callq handle_syscall_from_asm
    popq %rax
    popq %rcx
    popq %rdx
    popq %rbx
    popq %rbp
    popq %rsi
    popq %rdi
    popq %r8
    popq %r9
    popq %r10
    popq %r11
    popq %r12
    popq %r13
    popq %r14
    popq %r15
    iretq
.size syscall_80_entry, . - syscall_80_entry
