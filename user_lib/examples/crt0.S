/* Example crt0: stack is provided by the kernel or loader; adjust to your bring-up. */
.section .text._start
.global _start
_start:
    xor %ebp, %ebp
    call main
    mov $4, %eax
    int $0x80
1:  hlt
    jmp 1b
