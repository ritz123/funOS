# Chapter 1: Power-up control flow

This chapter tells the startup story as a sequence of control transfers.

## 1) Bootloader handoff (Multiboot2)

The machine firmware loads the bootloader; the bootloader loads the kernel ELF and jumps to `_start` in `kernel/src/arch/x86_64/boot.S`.

At handoff:

- CPU is in 32-bit protected mode.
- `EAX` carries Multiboot2 info magic.
- `EBX` points to Multiboot2 data.

## 2) Early assembly setup (`boot.S`)

`_start` performs foundational machine setup:

1. Disable interrupts (`cli`).
2. Set a temporary stack (`stack_top` from linker script).
3. Save Multiboot values to static memory.
4. Build and zero early page tables.
5. Enable PAE and long mode.
6. Turn on paging (`CR0.PG`).
7. Load temporary GDT.
8. Far jump into 64-bit mode (`long_mode_start`).

Then `long_mode_start`:

- loads data segments,
- resets/aligns stack,
- places Multiboot values in ABI argument registers,
- calls Rust entry `kernel_main`.

## 3) Rust kernel bring-up (`kernel_main`)

`kernel/src/main.rs::kernel_main()` is the high-level orchestrator:

1. Initialize serial port (`COM1`) for logs.
2. Initialize frame allocator and reserve kernel image physical range.
3. Initialize kernel heap (`linked_list_allocator`).
4. Verify Phase-2 paging probe mapping at `0x4000_0000`.
5. Initialize GDT/TSS and IDT.
6. Initialize PIC/PIT for timer IRQ0.
7. Measure timer tick delta as sanity check.
8. Initialize bootstrap FD/process state and mount initramfs overrides (if present as Multiboot module).
9. Run Linux-compat syscall selftest.
10. Enter BusyBox-compatible userspace shell mode (default), or optional legacy shell/demo paths.

With current defaults, BusyBox-compatible userspace shell mode runs before scheduler demo startup.

## 4) BusyBox-compatible shell takeover

`kernel/src/main.rs::busybox_compat_shell()` performs the userspace handoff:

- enables the Linux-compat syscall path,
- jumps to ring-3 userspace shell entry,
- exposes an interactive prompt: `busybox sh>`.

The shell path currently supports a compact built-in command set for teaching and smoke tests:

- `help`
- `ls`
- `ps`
- `echo`
- `motd`

So the final "you can talk to the system" state is:

- serial prompt active (`busybox sh>`),
- PIT ticks still incrementing in background,
- interrupt subsystem live,
- kernel loop waiting for your commands.

## 5) Visual timeline

```text
Firmware -> Bootloader -> _start (32-bit) -> long_mode_start (64-bit)
       -> kernel_main -> arch/mm/irq/initramfs/linux-compat init
       -> busybox_compat_shell -> ring-3 prompt -> user commands
```

## 6) Why this flow is educationally strong

- It separates architecture-dependent mechanics (`boot.S`) from Rust logic (`kernel_main`).
- It shows exactly where machine state changes happen.
- It gives students a tangible endpoint: a shell prompt they can interact with.

## 7) Cross references

- Existing deep implementation notes: `../CODEBASE_LOW_LEVEL.md`
- Linker control: `../../kernel/linker.ld`
- Boot assembly: `../../kernel/src/arch/x86_64/boot.S`
- Entrypoint orchestration: `../../kernel/src/main.rs`
