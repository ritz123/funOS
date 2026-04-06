# x86_64 microkernel demo (QEMU)

Experimental **Rust** (`#![no_std]`) kernel: **Multiboot2** entry, **COM1** serial, **GDT/IDT/TSS**, **bitmap** physical allocator with **kernel image reservation**, **4 KiB paging probe** at `0x4000_0000`, **heap**, **IPC**, **PIC/PIT** IRQ0 with **IRQ→mailbox** (`IPC_PORT_TIMER`), Linux-compat syscall scaffolding, initramfs-backed file overrides, and boot into a **BusyBox-compatible** userspace shell prompt (`busybox sh>`).

## Requirements

- **Rust nightly** (see [`rust-toolchain.toml`](rust-toolchain.toml))
- **`rustup target add x86_64-unknown-none`**
- **QEMU** with **`qemu-system-x86_64`**
- **GRUB + xorriso** for the default run script (e.g. **Rocky/RHEL**: `sudo dnf install grub2-pc xorriso`; **Debian/Ubuntu**: `sudo apt install grub-common xorriso`). Upstream QEMU before roughly v8 often **refuses `-kernel` with Multiboot2 + ELF64**; the repo boots via a small **GRUB ISO** instead.

## Build

```bash
cargo build -p kernel --target x86_64-unknown-none
```

Output: `target/x86_64-unknown-none/debug/kernel` (ELF with Multiboot2 header).

**Current default boot mode** (see constants in [`kernel/src/main.rs`](kernel/src/main.rs)): Linux-compat bring-up + BusyBox-style userspace shell (`busybox sh>`). Legacy Phase 3/4 demos remain in-tree for teaching and experimentation.

## Tests (recommended)

```bash
./scripts/phase2-test.sh   # kernel build + abi tests + ELF + kernel_image_end symbol
./scripts/phase3-test.sh   # phase2 + user_lib for x86_64-unknown-none
./scripts/phase4-test.sh   # same static checks as phase3 (Phase 4 is guest-tested)
cargo test -p abi          # host-only ABI invariants
./scripts/ci.sh            # phase4-test + optional short QEMU run
```

## Run under QEMU

```bash
./scripts/run-qemu.sh
# or: QEMU=/path/to/qemu-system-x86_64 ./scripts/run-qemu.sh
```

Builds **`target/os-boot.iso`** (GRUB + Multiboot2) when **`grub2-mkrescue`**/**`grub-mkrescue`** and **xorriso** are installed, then runs **`qemu-system-x86_64 -cdrom … -boot order=d -serial stdio`**. To force the old path: **`OS_QEMU_BOOT=kernel ./scripts/run-qemu.sh`** (works only on QEMU builds that accept ELF64 Multiboot). To build the ISO only: **`./scripts/mk-boot-iso.sh`**. Details: [docs/CODEBASE_LOW_LEVEL.md](docs/CODEBASE_LOW_LEVEL.md) §22.

Expected serial endpoint after boot:

- `BusyBox v1.36.0 (compat) built-in shell`
- prompt: `busybox sh>`

Supported built-ins in this compatibility shell currently include `help`, `ls`, `ps`, `echo`, and `motd`.

> Note: this is a BusyBox-compatible shell path for kernel bring-up, not full parity with unmodified upstream BusyBox behavior yet.

## Documentation

- **[PLAN.md](PLAN.md)** — phases, roadmap, status table  
- **[docs/CODEBASE_LOW_LEVEL.md](docs/CODEBASE_LOW_LEVEL.md)** — detailed implementation reference  
- **[docs/book/README.md](docs/book/README.md)** — book-style teaching guide (control-flow narrative + function atlas + labs)
- **[docs/README.md](docs/README.md)** — doc index

## Layout

| Path | Role |
|------|------|
| `kernel/` | Kernel crate (boot, `mm`, `task`, `ipc`, `syscall`, …) |
| `abi/` | Shared `no_std` syscall constants and `Message` |
| `user_lib/` | Minimal ring-3 `int 0x80` helpers; example linker + crt0 |
| `boot/grub/` | GRUB config for the QEMU ISO (`multiboot2 /boot/kernel`) |
| `scripts/` | `phase1-test.sh` … `phase4-test.sh`, `ci.sh`, `run-qemu.sh`, `mk-boot-iso.sh` |
