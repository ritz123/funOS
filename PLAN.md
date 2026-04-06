---
name: x86 Microkernel QEMU OS
overview: "Roadmap + status: x86_64 Rust (no_std) microkernel-style kernel: Multiboot2, serial, GDT/IDT/TSS, heap, bitmap frames + kernel image reservation, Phase 2 paging probe at 0x40000000, cooperative tasks + IPC, int 0x80 ring-3 + two user tasks (Phase 3), Phase 4 timer IRQ→IPC + preemptive kernel RR + timer server task. Virtio/FS remain optional stretch."
todos:
  - id: phase-1-boot-traps
    content: "Phase 1: Multiboot2 + serial + GDT/IDT/TSS + traps/syscall path"
    status: completed
  - id: phase-2-mm-tasks
    content: "Phase 2: Frames, paging, kernel heap, Task + cooperative context switch"
    status: completed
  - id: phase-3-user-ipc
    content: "Phase 3: User mode, syscall ABI, IPC/caps, init + ping-pong servers"
    status: completed
  - id: phase-4-time-irq-io
    content: "Phase 4: Timer preemption, IRQ→IPC to drivers; optional virtio/FS/docs"
    status: completed
isProject: false
---

# x86 microkernel OS for QEMU — implementation plan

## Scope and defaults

- **Target**: **x86_64** in QEMU (recommended). 32-bit (i686) is possible but adds different paging and ABI details; stick to one ISA until the first milestone works.
- **Boot**: **Multiboot2** — current tree boots as a raw **ELF** with a Multiboot2 header and is loaded with **`qemu -kernel`** (no GRUB ISO yet). A pre-built bootloader (GRUB / Limine) remains an optional packaging step.
- **“Micro-system” architecture**: Treat this as a **microkernel**: a tiny privileged core (scheduling, address spaces, IPC, minimal device glue) with **drivers and policy in separate user-mode servers** communicating via messages and capabilities.
- **Implementation language**: **Rust by default** — kernel, user-mode servers, shared ABI types, and host-side build/utility code should be Rust unless a hard constraint forces otherwise.

## Language stack (Rust-first)

| Area | Use Rust for | Exceptions (avoid unless necessary) |
|------|----------------|--------------------------------------|
| Kernel | Entire `no_std` kernel: boot entry (via `#[no_mangle]` / `naked` or tiny asm shims), GDT/IDT, MM, IPC, scheduler | **Thin `global_asm!` or `.S` stubs** only where the stable Rust story for your target is still awkward (e.g. some multiboot handoff layouts); keep them minimal and call into Rust immediately. |
| Servers / `user_lib` | All user tasks and syscall wrappers; shared `#[repr(C)]` types for ABI | None expected for the planned scope. |
| Build & images | **`cargo` workspace**, `kernel/build.rs` (linker script), **[`.cargo/config.toml`](.cargo/config.toml)** (`relocation-model=static` for `x86_64-unknown-none`; **no** workspace default `target` so host **`cargo test -p abi`** works) | Kernel: **`cargo build -p kernel --target x86_64-unknown-none`** (install target with **`rustup target add`**). **[`scripts/run-qemu.sh`](scripts/run-qemu.sh)** defaults to **`/usr/bin/qemu`** (override **`QEMU=…`**). ISO/GRUB still optional. |

**OOP in Rust**: use **structs + traits** (`Scheduler`, `PhysicalFrameAllocator`, `IpcEndpoint`, `BlockDevice` in user space), **`enum` state machines** where they fit, and **trait objects** sparingly (they allocate unless you use fixed vtables). Prefer **composition** and **generic type parameters** over deep hierarchies. Keep **`unsafe`** localized and documented (MMIO, context switch, raw table pointers).

**Why not C/C++ here**: a single language reduces ABI drift and lets `user_lib` and kernel share crates (e.g. `abi-types` with `no_std` + re-exports). C++ is out of scope unless you later add a deliberate foreign server.

## Microkernel architecture (conceptual)

```mermaid
flowchart TB
  subgraph user [User space]
    FS[FsServer]
    DRV[DriverServers]
    INIT[InitOrRootTask]
  end
  subgraph kernel [Kernel space]
    MM[MemoryManager]
    IPC[IpcAndCapabilities]
    SCH[Scheduler]
    IRQ[IrqMinimalGlue]
  end
  INIT --> IPC
  FS --> IPC
  DRV --> IPC
  IRQ --> SCH
  SCH --> user
  MM --> user
```



**Kernel responsibilities (minimal)**:

- **Boot handoff**: parse Multiboot2 info (memory map, framebuffer optional), set up early serial for logs.
- **CPU setup**: GDT/TSS, IDT, syscall or interrupt-based system call path, user/kernel privilege separation (Ring 0 / Ring 3).
- **Memory**: physical frame allocator, kernel page tables, map/create user address spaces.
- **IPC**: synchronous messages (ports/endpoints), capability tables per task, transfer of page rights in messages (advanced milestone).
- **Scheduling**: cooperative first, then preemptive with timer interrupt (APIC or PIT depending on depth).
- **Interrupts**: only what the kernel must acknowledge; delegate device handling to user drivers via IRQ → IPC notification pattern.

**Not** in the kernel (by design): file systems, network stack, most drivers (disk, NIC, keyboard) — these are **servers** with well-defined interfaces.

## Object-oriented structure (how to apply it)

Think in terms of **interfaces + implementations**, not deep inheritance trees.

- **Traits** for swappable policy: e.g. `PhysicalFrameAllocator`, `Scheduler`, `IpcEndpoint`; user drivers implement `BlockDevice` or similar.
- **Types**: `Task`, `AddressSpace`, `Capability`, `Endpoint` as structs with methods; use **`PhantomData`** and **`UnsafeCell`** only where the model requires it.
- **Cross-cutting rule**: keep **dynamic dispatch** out of interrupt handlers’ hot paths where possible; **static dispatch** or **function tables** filled at boot.

Suggested **Cargo workspace** layout:

- `kernel/` — crate `kernel`: Multiboot2 entry, arch (`x86_64/`), `mm`, `ipc`, `task`, `syscall`
- `abi/` or `kernel-user-shared/` — `no_std` types + constants for syscall numbers and message layouts (used by kernel and `user_lib`)
- `user_lib/` — **`no_std`** syscall helpers for future freestanding user ELFs; example **[`user_lib/linker_user.ld`](user_lib/linker_user.ld)** + **[`user_lib/examples/crt0.S`](user_lib/examples/crt0.S)**. The **Phase 3** ping-pong demo is **in-kernel** assembly ([`kernel/src/arch/x86_64/user_phase3.S`](kernel/src/arch/x86_64/user_phase3.S)) started by **`RUN_PHASE3_USERS`** + [`syscall::start_phase3_multitask`](kernel/src/syscall/raw.rs) in [`main.rs`](kernel/src/main.rs). Legacy single-user snippet: [`kernel/src/user.rs`](kernel/src/user.rs) + **`RUN_USER_DEMO`**.
- `xtask/` (optional) — host `std` tool to build GRUB/Limine images and run QEMU
- `linker.ld`, image recipes — live next to kernel or under `tools/` and are referenced from `build.rs` / `xtask`

## Toolchain and QEMU

- **Rust**: `rustup` + **`x86_64-unknown-none`** (or a small **custom target JSON** if you need fine-grained linker flags); **`rust-src`** component for `-Z build-std` if you go that route; **`bootimage`**, **`limine`/`grub-mkrescue`** via distro packages or `xtask` invoking them.
- **Assembler**: prefer **`global_asm!`** in the kernel crate; add **`nasm`** / **`.S`** only for boot glue if you prefer.
- **QEMU**: [`scripts/run-qemu.sh`](scripts/run-qemu.sh) uses **`/usr/bin/qemu`** by default, **`-display none`**, **`-serial stdio`**, **`-kernel`**; later add **`-drive`** / **`-device virtio-*`** for I/O milestones.
- **Debugging**: `rust-gdb` / `gdb` with `-s -S`; **`bootloader` / custom GDB scripts** optional for pretty trap output.

## Implementation progress (as of last update)

Workspace layout: **`abi/`** (syscall constants + `Message` + `IPC_PORT_TIMER`), **`user_lib/`** (ring-3 `syscall0/1/3` wrappers + example linker/crt0), **`kernel/`** (binary crate + [`irq.rs`](kernel/src/irq.rs)), **[`rust-toolchain.toml`](rust-toolchain.toml)** (nightly + `rust-src`), **[`scripts/run-qemu.sh`](scripts/run-qemu.sh)**, **[`scripts/phase2-test.sh`](scripts/phase2-test.sh)** … **[`scripts/phase4-test.sh`](scripts/phase4-test.sh)**, **[`scripts/ci.sh`](scripts/ci.sh)**. Long-form reference: **[`docs/CODEBASE_LOW_LEVEL.md`](docs/CODEBASE_LOW_LEVEL.md)**; doc index: **[`docs/README.md`](docs/README.md)**.

| Phase | Status | What exists | Gaps / next steps |
|-------|--------|-------------|-------------------|
| **1** | **Done** | [`kernel/src/arch/x86_64/boot.S`](kernel/src/arch/x86_64/boot.S) (32→64 + identity map), [`linker.ld`](kernel/linker.ld), COM1 [`serial.rs`](kernel/src/arch/x86_64/serial.rs), [`gdt.rs`](kernel/src/arch/x86_64/gdt.rs), [`idt.rs`](kernel/src/arch/x86_64/idt.rs) (#DE, #GP, #PF, #DF, #BP, **`int 0x80`**, IRQ **0x20**), Multiboot2 parse in [`main.rs`](kernel/src/main.rs) | Optional: GRUB/Limine image; `SYSCALL/SYSRET` MSRs instead of `int 0x80` |
| **2** | **Done** | Bitmap allocator + [`reserve_physical_range`](kernel/src/mm/frame.rs) using linker [`kernel_image_end`](kernel/linker.ld); **4-level paging extension** [`mm/paging.rs`](kernel/src/mm/paging.rs): PDPT[1]→PD→PT→4 KiB page at **`0x4000_0000`**, runtime read/write probe in [`main.rs`](kernel/src/main.rs); heap [`mm/heap.rs`](kernel/src/mm/heap.rs); **`Task.cr3`** stub + cooperative switch [`task/mod.rs`](kernel/src/task/mod.rs); **[`scripts/phase2-test.sh`](scripts/phase2-test.sh)** | **Per-task** page tables (switch CR3 on context switch); split boot **2 MiB** mappings to 4 KiB for finer kernel layout; optional **Mapper::map_to**-style API |
| **3** | **Done** (exit criteria) | **IPC** [`ipc/mod.rs`](kernel/src/ipc/mod.rs) + wake on **`send`**; **syscalls** [`syscall/mod.rs`](kernel/src/syscall/mod.rs) + raw path [`syscall/raw.rs`](kernel/src/syscall/raw.rs) + asm [`syscall_asm.S`](kernel/src/arch/x86_64/syscall_asm.S); IDT **`0x80`** Ring 3; **`SYSCALL_YIELD_PEER`** in [`abi`](abi/src/lib.rs); **two ring-3 tasks** in [`user_phase3.S`](kernel/src/arch/x86_64/user_phase3.S) (serial **I** / **P**); scratch in [`linker.ld`](kernel/linker.ld) `user_ipc_scratch`; **`user_lib`** builds for `x86_64-unknown-none` | **Capabilities** not enforced; **no loader** for a separate user ELF yet (demos are linked into the kernel image); preemptive user scheduling not in Phase 3 |
| **4** | **Done** (core) | **IRQ0** [`idt.rs`](kernel/src/arch/x86_64/idt.rs): bump ticks, **EOI**, **`ipc::send(IPC_PORT_TIMER, …)`** ([`irq.rs`](kernel/src/irq.rs)) — IRQ→IPC; **timer preempt**: [`timer_tick_preempt`](kernel/src/task/mod.rs) saves/restores **`InterruptStackFrame`** per task, round-robin via **`iretq`**; **IF off** inside [`yield_coop`](kernel/src/task/mod.rs) during `switch_inner`; **task `T`** in `main` consumes timer port; toggles **`RUN_KERNEL_PREEMPT_DEMO`** / **`RUN_PHASE3_USERS`** | **Virtio-blk / FS / user-space timer driver** still optional stretch; **per-task CR3** still Phase 2 follow-up |

**Build / tests:** **`cargo build -p kernel --target x86_64-unknown-none`**; **`./scripts/phase2-test.sh`** … **`./scripts/phase4-test.sh`** (phase 3 + note); **`./scripts/ci.sh`** runs phase 4 script + optional QEMU.

---

## Phased roadmap

Four milestones instead of many thin slices: each phase still has **internal** steps (bring-up before traps, allocator before paging, etc.), but you track progress by **one exit test per phase**.

### Phase 1 — Boot, serial, and CPU traps

- **Boot**: Multiboot2 entry, stack, **linker script**, reproducible build (kernel + GRUB ISO or Limine) and **one command** to run QEMU.
- **Visibility**: **COM1 serial** logging from the kernel (hello / panic path).
- **CPU**: **GDT** (user/kernel segments or correct 64-bit flat setup), **TSS** if needed for syscall/IST, **IDT** for faults (e.g. divide, #PF, #GP) and a **syscall** path (`SYSCALL/SYSRET` or a fixed interrupt vector for simplicity).
- **Exit criteria**: Deterministic serial output on boot; provoking a fault prints useful diagnostics (vector, fault address where applicable).

### Phase 2 — Memory, paging, and kernel tasks

- **Physical memory**: parse Multiboot2 **memory map**; **bitmap or buddy** frame allocator.
- **Virtual memory**: **4-level paging**, kernel mapped; duplicate or fork page tables when you add per-task spaces.
- **Kernel heap**: slab, bump+free list, or similar — enough to allocate `Task`, IPC objects, etc.
- **Scheduling (cooperative)**: `Task` objects (kernel stack, saved state, address-space pointer, empty or stub capability table); **context switch** between at least **two** runnable contexts (still all in Ring 0 is OK until Phase 3).
- **Exit criteria**: Allocate frames, map a page, read/write from kernel; two tasks alternate under a **voluntary** `yield`-style path with distinct stack evidence (e.g. canaries or serial tags). **Automated:** [`scripts/phase2-test.sh`](scripts/phase2-test.sh) (ELF + `kernel_image_end`); the **TLB/map probe** runs in-guest when the kernel boots.

### Phase 3 — User mode, syscalls, and IPC

- **User mode**: **IRET** or **SYSCALL/SYSRET** trampoline into **Ring 3**; **user linker script** + minimal **crt0** for servers.
- **Syscall ABI**: small stable set, e.g. `send`, `recv`, `yield`, `exit`, plus whatever you need for early debug (e.g. serial write).
- **Microkernel core**: **endpoints** (ports), **send/recv**, **capabilities** as opaque handles the kernel checks; **init** as first user task; second task for **ping-pong** messages.
- **Exit criteria**: User task logs via syscall; two user tasks exchange messages through the kernel.

### Phase 4 — Time, interrupts, and I/O (plus optional stretch)

- **Preemption**: **timer** (PIT first, LAPIC later) drives **preemptive** round-robin; two busy loops **interleave** on serial.
- **Device model**: kernel **ACKs** PIC/IOAPIC; **IRQ → IPC** to a registered server (bind IRQ *N* to endpoint *X*).
- **Stretch (same phase, optional)**: **Virtio-blk** (or similar) in user space, trivial **ramdisk/raw image**, minimal read-only FS or single-file demo; **ABI version**, boot args, and **debugging** notes in-repo.
- **Exit criteria**: Preemption visibly fair; at least **one** IRQ path handled end-to-end in a **user** driver; stretch goals are optional polish.

## Testing strategy

| Script | What it checks |
|--------|----------------|
| [`scripts/phase1-test.sh`](scripts/phase1-test.sh) | Kernel build (`x86_64-unknown-none`), **`cargo test -p abi`**, ELF has **`.multiboot_header`** and magic **`0xE85250D6`**. |
| [`scripts/phase2-test.sh`](scripts/phase2-test.sh) | Everything in phase 1, plus linker symbol **`kernel_image_end`** (via **`nm`**) for frame reservation. |
| [`scripts/phase3-test.sh`](scripts/phase3-test.sh) | Everything in phase 2, plus **`user_lib`** cross-compiles for **`x86_64-unknown-none`**. |
| [`scripts/phase4-test.sh`](scripts/phase4-test.sh) | Same static checks as phase 3; Phase 4 behavior is guest-tested under QEMU. |
| [`scripts/ci.sh`](scripts/ci.sh) | Runs **`phase4-test.sh`**, then optional **5s** QEMU smoke (`timeout`); non-fatal if QEMU missing. |

- **Host unit tests:** [`abi`](abi/src/lib.rs) (`cargo test -p abi` on the default host triple); kernel MM is not unit-tested on the host.
- **Guest runtime:** The Phase 2 **paging read/write probe** at **`0x4000_0000`** runs only when the kernel actually boots (e.g. under a compatible **`qemu -kernel`** or Multiboot2 loader). CI scripts intentionally validate the **ELF** even when serial/QEMU are unreliable.
- **QEMU boot:** **`run-qemu.sh`** defaults to a **GRUB Multiboot2 ISO** so **ELF64** loads on common QEMU 6.x builds; **`OS_QEMU_BOOT=kernel`** is for newer QEMU or experimentation.

## Risks and mitigations

- **Complexity creep**: enforce “no driver in kernel” except bootstrap serial; everything else is a server.
- **ABI churn**: version syscalls early; keep a single **`abi` crate** consumed by kernel and `user_lib`.
- **Unsafe Rust**: centralize **MMIO** behind `read_volatile` / `write_volatile` or a small `Mmio<T>` wrapper; prove **`Send`/`Sync`** and **lifetime** story for shared kernel data; avoid **undefined behavior** in assembly boundaries (align stack, clobber lists, syscall ABI).

## Deliverables summary

1. **Phase 1**: Bootable **Multiboot2** x86_64 **ELF** under **`qemu -kernel`**; **serial** + **traps** + **`int 0x80`** — **delivered**.
2. **Phase 2**: **Frame** bitmap + **kernel image reserve** + **heap** + **cooperative** tasks + **wired 4 KiB map probe** — **delivered**; **per-task address spaces** (CR3) still **TODO**.
3. **Phase 3**: **Syscall ABI** + **kernel IPC** + **two ring-3 tasks** (in-image asm) + **`user_lib`** crate — **delivered** for the phase exit criteria; **separate user ELF load** + **capabilities** — **TODO** / stretch.
4. **Phase 4**: **Timer IRQ** + **IRQ→IPC** (`IPC_PORT_TIMER`) + **preemptive** kernel round-robin — **delivered**; **virtio** / **FS** / dedicated **user timer server** — **optional** stretch.

This sequence keeps the microkernel boundary clear and maps cleanly onto a **Rust** codebase (traits + composition + minimal `unsafe`) without requiring a monolithic “everything in one `main`” design.
