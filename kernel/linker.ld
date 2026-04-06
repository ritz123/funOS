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

    /* Boot stack: must fit `BitmapFrameAllocator` (~16 KiB) on stack in `kernel_main` plus Rust frames. */
    . = ALIGN(16);
    . += 262144;
    stack_top = .;

    /* Two 4 KiB pages: user recv scratch for init (base) and ping (base+0x1000). */
    . = ALIGN(4096);
    PROVIDE(user_ipc_scratch = .);
    . += 8192;

    /* End of loaded image; used to reserve physical frames. */
    PROVIDE(kernel_image_end = .);
}
