/* Raw x86_64 SYSCALL entry for Linux-compat dispatch.
 * Minimal bring-up path: runs on current stack, calls Rust, returns with SYSRETQ.
 */
.section .text
.global syscall_linux_entry
.type syscall_linux_entry, @function
syscall_linux_entry:
    /* Save user context we need for Rust dispatch + SYSRETQ */
    pushq %rsp      /* user_rsp */
    pushq %r11      /* user_rflags */
    pushq %rcx      /* user_rip */
    pushq %r9
    pushq %r8
    pushq %r10
    pushq %rdx
    pushq %rsi
    pushq %rdi
    pushq %rax      /* syscall nr */

    movq %rsp, %rdi
    callq handle_linux_syscall_from_syscall

    /* Load return registers from frame (possibly edited by Rust handler). */
    movq 0(%rsp), %rax
    movq 56(%rsp), %rcx
    movq 64(%rsp), %r11
    movq 72(%rsp), %rsp
    sysretq
.size syscall_linux_entry, . - syscall_linux_entry
