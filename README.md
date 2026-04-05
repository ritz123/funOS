# x86_64 microkernel demo (QEMU)

Experimental **Rust** (`#![no_std]`) kernel: **Multiboot2** entry, **COM1** serial, **GDT/IDT/TSS**, **bitmap** physical allocator with **kernel image reservation**, **4 KiB paging probe** at `0x4000_0000`, **heap**, **cooperative** kernel tasks + **IPC**, **`int 0x80`** syscalls, **PIC/PIT** timer IRQ.

## Requirements

- **Rust nightly** (see [`rust-toolchain.toml`](rust-toolchain.toml))
- **`rustup target add x86_64-unknown-none`**

## Build

```bash
cargo build -p kernel --target x86_64-unknown-none
```

Output: `target/x86_64-unknown-none/debug/kernel` (ELF with Multiboot2 header).

## Tests (recommended)

```bash
./scripts/phase2-test.sh   # kernel build + abi tests + ELF + kernel_image_end symbol
./scripts/phase3-test.sh   # phase2 + user_lib for x86_64-unknown-none
cargo test -p abi          # host-only ABI invariants
./scripts/ci.sh            # phase3-test + optional short QEMU run
```

## Run under QEMU

```bash
./scripts/run-qemu.sh
# or: QEMU=/path/to/qemu-system-x86_64 ./scripts/run-qemu.sh
```

Uses **`-serial stdio`** and **`-kernel`**. Whether the guest runs depends on QEMU’s Multiboot2/ELF support; see [docs/CODEBASE_LOW_LEVEL.md](docs/CODEBASE_LOW_LEVEL.md) §22.

## Documentation

- **[PLAN.md](PLAN.md)** — phases, roadmap, status table  
- **[docs/CODEBASE_LOW_LEVEL.md](docs/CODEBASE_LOW_LEVEL.md)** — detailed implementation reference  
- **[docs/README.md](docs/README.md)** — doc index

## Layout

| Path | Role |
|------|------|
| `kernel/` | Kernel crate (boot, `mm`, `task`, `ipc`, `syscall`, …) |
| `abi/` | Shared `no_std` syscall constants and `Message` |
| `user_lib/` | Minimal ring-3 `int 0x80` helpers; example linker + crt0 |
| `scripts/` | `phase1-test.sh`, `phase2-test.sh`, `phase3-test.sh`, `ci.sh`, `run-qemu.sh` |
