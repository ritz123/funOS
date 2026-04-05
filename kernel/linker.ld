OUTPUT_FORMAT(elf64-x86-64)
ENTRY(_start)

SECTIONS
{
    . = 0x100000;

    .multiboot_header : ALIGN(8) {
        KEEP(*(.multiboot_header))
    }

    .text.boot : {
        KEEP(*(.text.boot))
    }

    .text : {
        *(.text.user)
        *(.text .text.*)
    }

    .rodata : {
        *(.rodata .rodata.*)
    }

    .data : {
        *(.data .data.*)
    }

    .bss : {
        *(.bss .bss.*)
        *(COMMON)
    }

    . = ALIGN(4096);
    boot_pml4 = .; . += 4096;
    boot_pdpt = .; . += 4096;
    boot_pd = .; . += 4096;

    . = ALIGN(16);
    . += 65536;
    stack_top = .;

    /* End of loaded image (BSS + boot page tables + stack); used to reserve physical frames. */
    PROVIDE(kernel_image_end = .);
}
