# Multiboot2 header + 32-bit entry, switch to long mode, call kernel_main.
.section .multiboot_header, "a"
.align 8
multiboot_header:
    .long 0xe85250d6
    .long 0
    .long (multiboot_header_end - multiboot_header)
    .long -(0xe85250d6 + 0 + (multiboot_header_end - multiboot_header))
    .align 8
    .word 3
    .word 0
    .long 12
    .long _start
    .align 8
    .word 0
    .word 0
    .long 8
multiboot_header_end:

.section .bss
.align 4
.global multiboot_magic
multiboot_magic:
    .long 0
.global multiboot_info_ptr
multiboot_info_ptr:
    .long 0

.section .rodata.boot, "a"
.align 8
gdt64:
    .quad 0x0000000000000000
    .quad 0x00a09a000000ffff
    .quad 0x00c092000000ffff
gdt64_ptr:
    .word gdt64_end - gdt64 - 1
    .long gdt64

.align 8
gdt64_end:

.section .text.boot, "ax"
.code32
.global _start
.type _start, @function
_start:
    cli
    movl $stack_top, %esp
    andl $0xfffffff0, %esp

    movl %eax, (multiboot_magic)
    movl %ebx, (multiboot_info_ptr)

    cld
    movl $boot_pml4, %edi
    # Clear PML4 + PDPT + PD (3 * 4096 bytes)
    movl $12288, %ecx
    xorl %eax, %eax
    rep stosb

    movl $boot_pml4, %edi
    movl $(boot_pdpt + 0x3), %eax
    movl %eax, (%edi)

    movl $boot_pdpt, %edi
    movl $(boot_pd + 0x3), %eax
    movl %eax, (%edi)

    movl $boot_pd, %edi
    xorl %ecx, %ecx
1:
    movl %ecx, %eax
    shll $21, %eax
    orl $0x87, %eax
    movl %eax, (%edi)
    addl $8, %edi
    incl %ecx
    cmpl $512, %ecx
    jne 1b

    movl $boot_pml4, %eax
    movl %eax, %cr3

    movl %cr4, %eax
    orl $0x20, %eax
    movl %eax, %cr4

    movl $0xc0000080, %ecx
    rdmsr
    orl $0x100, %eax
    wrmsr

    movl %cr0, %eax
    orl $0x80000000, %eax
    movl %eax, %cr0

    lgdt (gdt64_ptr)

    ljmp $8, $long_mode_start

.code64
long_mode_start:
    movw $0x10, %ax
    movw %ax, %ds
    movw %ax, %es
    movw %ax, %fs
    movw %ax, %gs
    movw %ax, %ss

    movabs $stack_top, %rsp
    andq $0xfffffffffffffff0, %rsp

    xorq %rbp, %rbp
    movl (multiboot_magic), %edi
    movl (multiboot_info_ptr), %esi
    call kernel_main

halt_loop:
    hlt
    jmp halt_loop

.size _start, . - _start
