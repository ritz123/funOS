# Low-level codebase reference

This document describes the x86_64 bare-metal kernel workspace as it exists today: every major file, the machine state at each stage, register and memory layout assumptions, and how Rust and assembly interact. It is meant to be read alongside the source.

---

## 1. Repository map

| Path | Role |
|------|------|
| [`README.md`](../README.md) | Quickstart: build, tests, QEMU, links to **PLAN** and this reference. |
| [`PLAN.md`](../PLAN.md) | Roadmap, phase status, testing table. |
| [`docs/README.md`](README.md) | Index of documentation files. |
| `Cargo.toml` | Workspace: members `kernel`, `abi`; `panic = abort` for dev/release. |
| `rust-toolchain.toml` | Nightly toolchain; `rust-src` component listed (useful if you later use `build-std`). |
| `.cargo/config.toml` | No default `build.target` (so host `cargo test -p abi` works). For `x86_64-unknown-none`, `-C relocation-model=static`. |
| `abi/` | `#![no_std]` shared constants and `Message` layout for kernel and future user code. |
| `kernel/` | The OS proper: Multiboot2 boot, traps, drivers, memory, tasks, IPC, syscalls. |
| `kernel/build.rs` | Passes the linker script: `rustc-link-arg=-T{CARGO_MANIFEST_DIR}/linker.ld`. |
| `kernel/linker.ld` | ELF layout: load address `0x100000`, boot page tables and stack in BSS. |
| `kernel/src/arch/x86_64/boot.S` | Real entry: Multiboot2 header, protected mode setup, paging, long mode, calls `kernel_main`. |
| `kernel/src/main.rs` | `global_asm!` includes `boot.S` (ATT syntax); defines `kernel_main`, tasks, panic/alloc handlers. |
| `scripts/phase1-test.sh` | CI-style checks: build kernel, test `abi`, verify `.multiboot_header` and magic bytes. |
| `scripts/phase2-test.sh` | Phase 1 checks plus **`nm`** for linker symbol **`kernel_image_end`**. |
| `scripts/ci.sh` | Runs **`phase2-test.sh`**, optional short QEMU run. |
| `scripts/run-qemu.sh` | Launches QEMU with `-kernel` pointing at the ELF. |

---

## 2. Execution environment (what the code assumes)

- **CPU mode:** x86_64 long mode, **identity-mapped** virtual addresses equal to physical addresses for the regions the boot page tables cover (see §5).
- **Boot protocol:** A Multiboot2-compliant loader leaves the CPU in **32-bit protected mode**, with **EAX = magic `0x36D76289`** and **EBX = physical address** of the Multiboot2 information structure. The assembly entry saves these and later passes them to Rust as the first two arguments of `kernel_main` (see §6).
- **Target triple:** `x86_64-unknown-none` for the kernel binary (no OS libc; freestanding).
- **Floating point / SIMD:** Not initialized; the demo avoids relying on SSE state across context switches.

---

## 3. Linker script (`kernel/linker.ld`) in detail

```
OUTPUT_FORMAT(elf64-x86-64)
ENTRY(_start)
```

- **`. = 0x100000`:** The whole linked image is placed at **1 MiB**, a conventional load address for kernels and Multiboot2.

**Sections (in order):**

1. **`.multiboot_header`** — Only the assembly object’s `.multiboot_header` input section; `KEEP` prevents GC of the header.
2. **`.text.boot`** — The 32→64 transition code (`_start` … `long_mode_start`); also `KEEP` so it is not dropped.
3. **`.text`** — `.text.user` first (so `user_entry` from `user.rs` groups with code), then all other `.text*`.
4. **`.rodata`**, **`.data`**, **`.bss`** — Standard ELF segments.

**Boot-time page table storage (BSS-backed, identity-mapped by the same tables once active):**

```text
boot_pml4 = .; . += 4096;
boot_pdpt = .; . += 4096;
boot_pd   = .; . += 4096;
```

Three consecutive 4 KiB pages, zero-filled in BSS. The assembly clears **12 KiB** starting at `boot_pml4` before filling entries.

**Stack:**

```text
. = ALIGN(16);
. += 65536;
stack_top = .;
PROVIDE(kernel_image_end = .);
```

A **64 KiB** region reserved upward from the previous location; `stack_top` is the **exclusive** end (the assembly sets ESP/RSP to this value and aligns down). **`kernel_image_end`** is a linker-defined address equal to **`stack_top`** (end of the loaded image: headers, code, BSS, boot tables, stack). Rust uses **`addr_of!(kernel_image_end)`** only for its **value** (not to read memory there) when calling **`reserve_physical_range`** so the frame allocator does not reuse pages that overlap the kernel.

**Symbols:** `boot_pml4`, `boot_pdpt`, `boot_pd`, `stack_top`, **`kernel_image_end`**, and **`_start`** (entry).

---

## 4. Multiboot2 header (`.multiboot_header` in `boot.S`)

The bootloader scans the first 32 KiB of the loaded image for this structure.

**Fixed header (first 16 bytes, little-endian):**

| Offset | Size | Value / meaning |
|--------|------|-----------------|
| 0 | 4 | Magic **`0xE85250D6`** — “Multiboot2 header”. |
| 4 | 4 | Architecture **0** (i386 protected mode header format; still used for x86 chain-load). |
| 8 | 4 | Header length in bytes. |
| 12 | 4 | **Checksum:** `-(magic + arch + length)` mod 2³². |

**Address tag (type 3):** `.word 3, 0` (type, flags), `.long 12` (size), `.long _start` — asks the loader to jump to **`_start`**, which must be a valid 32-bit entry point.

**Terminator tag (type 0):** type 0, flags 0, size 8.

**Phase 1 / 2 scripts:** `objdump` of `.multiboot_header` must contain the bytes **`d6 50 52 e8`** (LE `0xE85250D6`). Phase 2 additionally requires **`nm`** to list **`kernel_image_end`**.

**Important distinction (also in `abi`):**

- **`MULTIBOOT2_HEADER_MAGIC` (`0xE85250D6`):** First field of the **ELF-embedded header** the loader finds.
- **`MULTIBOOT2_MAGIC` (`0x36D76289`):** Value in **EAX** at entry — magic for the **Multiboot2 information structure** passed in EBX. Rust compares `kernel_main`’s first argument to this constant (and logs if mismatched).

---

## 5. Boot assembly (`boot.S`) — control flow

All of the following is in **ATT syntax**; `main.rs` uses `global_asm!(..., options(att_syntax))`.

### 5.1 BSS slots for Multiboot2 state

```asm
.global multiboot_magic
.global multiboot_info_ptr
```

Two **32-bit** words, initially zero, filled from EAX/EBX at `_start`.

### 5.2 Temporary 64-bit GDT in `.rodata.boot`

Three descriptors + 6-byte pseudo-descriptor `gdt64_ptr`:

- Null, **64-bit code** (`0x00a09a000000ffff`), **64-bit data** (`0x00c092000000ffff`).

Used only for the **`ljmp $8, $long_mode_start`** far jump into 64-bit code.

### 5.3 `_start` (32-bit, `.text.boot`)

1. **`cli`** — No interrupts until IDT exists (Rust sets that up much later).
2. **Stack:** `movl $stack_top, %esp` then align ESP to 16 bytes (`andl $0xfffffff0, %esp`).
3. **Save boot state:** `[multiboot_magic] = eax`, `[multiboot_info_ptr] = ebx`.
4. **`cld`** — String ops forward (for `rep stosb`).
5. **Zero 12 KiB** from `boot_pml4` (PML4 + PDPT + PD).
6. **PML4[0]** → `boot_pdpt` | **0x3** (P, R/W, U/S — **present, writable, user**).
7. **PDPT[0]** → `boot_pd` | **0x3**.
8. **PD loop:** For `ecx = 0 .. 511`, set each PD entry to **`ecx << 21 | 0x87`**:
   - Bits **0,1** = present + writable.
   - Bit **2** = **user** (so ring-3 can access these mappings — intentional for the user demo, **not** a security model).
   - Bit **7** = **PS** — in **long mode** this is a **2 MiB** “large page” PDE (not a page table pointer).

   There is a single PDPT entry pointing at this PD, so **512 × 2 MiB = 1 GiB** of physical address space is identity-mapped (linear `0` … `0x40000000`−1). Higher PDPT indices stay zero (unmap everything above 1 GiB unless you extend the loop or add tables).

9. **`mov cr3, boot_pml4`** — Install page tables.
10. **Enable PAE:** `CR4 |= 0x20`.
11. **Enable long mode (EFER.LME):** MSR `0xC0000080`, set bit 8 (`0x100`).
12. **Enable paging:** `CR0 |= 0x80000000` (PG).
13. **`lgdt (gdt64_ptr)`** then **`ljmp $8, $long_mode_start`** — Enter 64-bit mode in a known code segment.

### 5.4 `long_mode_start` (64-bit)

1. Load data segments with selector **0x10** (data from `gdt64`).
2. **RSP = `stack_top`**, 16-byte aligned.
3. **RBP = 0** (frame pointer convention for Rust unwinding / debugging).
4. **`edi = [multiboot_magic]`**, **`esi = [multiboot_info_ptr]`** — System V AMD64 ABI: first two integer arguments in **RDI, RSI** (after zero-extension of the 32-bit values).
5. **`call kernel_main`** — Never returns in normal operation.
6. **`halt_loop`:** `hlt; jmp halt_loop` — Fallback if `kernel_main` returned.

---

## 6. Rust entry: `kernel_main` (`main.rs`)

```rust
pub extern "C" fn kernel_main(multiboot_magic: u32, multiboot_info: u32) -> !
```

- **Calling convention:** `extern "C"` matches the assembly’s `call` with RDI/RSI set.
- **multiboot_info:** Physical address of the Multiboot2 info; cast to `*const BootInformationHeader` for `multiboot2` crate’s `BootInformation::load`.

**Crate attributes:**

- `#![no_std]`, `#![no_main]` — No Rust runtime or `main`.
- `#![feature(abi_x86_interrupt)]` — `extern "x86-interrupt"` IDT handlers.
- `#![feature(alloc_error_handler)]` — Custom OOM behavior.
- `#![feature(sync_unsafe_cell)]` — `SyncUnsafeCell` for globals (nightly on this toolchain).
- `extern crate alloc` — Heap-backed `Vec`/`Box` in the scheduler.

**Handlers:**

- **`alloc_error_handler`:** Infinite `hlt` loop.
- **`panic_handler`:** Logs over serial, then `hlt` loop.

**Boot sequence (high level):**

1. **Serial init** (COM1) → first line to the log.
2. Optional warning if `multiboot_magic != MULTIBOOT2_MAGIC`.
3. **`BitmapFrameAllocator::init_for_boot`**, **`reserve_physical_range(0x100000, kernel_image_end)`**, store in **`FRAMES`** (no MBI tag walk; see §13).
4. **`init_heap`** — 512 KiB static buffer + `linked_list_allocator::LockedHeap` as `#[global_allocator]`.
5. **`map_probe_page` + `probe_mapped_page`** — extend page tables at **`0x4000_0000`**, assert read/write.
6. **`gdt::init`** then **`idt::init`** (unsafe).
7. **PIC remap** to vectors **0x20–0x2F**; unmask only **IRQ0** (timer); **PIT** programmed for ~100 Hz.
8. **STI**, spin ~500k NOPs, read **timer ticks**, **CLI**, print delta (sanity check that IRQ0 fires).
9. If **`RUN_USER_DEMO`**: `user_demo()` (ring 3); else **IPC seed** + **cooperative scheduler** with two tasks.

---

## 7. Serial (`arch/x86_64/serial.rs`)

- **Hardware:** **16550 UART** at I/O port **`0x3F8`** (COM1), initialized via `uart_16550::SerialPort`.
- **Concurrency:** `spin::Mutex<Option<SerialPort>>`; **`print`** runs under `interrupts::without_interrupts` to avoid deadlock if an IRQ tried to log.
- **Macros:** `serial_print!` / `serial_println!` exported from the kernel crate root for use across modules.

---

## 8. GDT and TSS (`arch/x86_64/gdt.rs`)

- Builds a **`GlobalDescriptorTable<16>`** in **`MaybeUninit` static storage**, written via **`addr_of_mut!`** to avoid invalid references to `static mut`.
- **Descriptors appended (typical order):** kernel code, kernel data, user code, user data, **TSS**.
- **`TaskStateSegment`:** **`privilege_stack_table[0]`** points to the top of a **20 KiB** `static mut IST_STACK` inside `init()` (per-CPU stack for ring 0 on privilege changes — here used as a simple IST slot).
- **`load_tss(tss_selector)`** after GDT load.
- **`CS/DS/.../SS`** loaded with kernel selectors from the freshly built GDT (the temporary `gdt64` in `boot.S` is superseded).
- **`user_code_selector()` / `user_data_selector()`:** Read back the stored user segment selectors for `iretq` in `syscall::enter_user_mode`.

---

## 9. IDT (`arch/x86_64/idt.rs`)

Single static **`InterruptDescriptorTable`**, initialized through **`addr_of_mut!(IDT)`**.

| Vector | Handler | Behavior |
|--------|---------|----------|
| `#DE` | `divide_error` | Log frame, hang. |
| `#GP` | `general_protection_fault` | Log error code + frame, hang. |
| `#PF` | `page_fault` | Log **CR2**, error code, frame, hang. |
| `#DF` | `double_fault` | Log, hang. |
| `#BP` | `breakpoint` | Log, return (continuable). |
| **0x20** | `timer_irq_handler` | **`TIMER_TICKS` atomic += 1**; **`pic::end_of_interrupt(0)`**. |
| **0x80** | `syscall_int_handler` | **`syscall::dispatch()`**. |

**IRQ0 path:** PIC was remapped so **master IRQ line 0** → vector **0x20**. The PIT fires IRQ0; the handler must **EOI** the PIC or interrupts stall.

---

## 10. PIC (`arch/x86_64/pic.rs`) — 8259 cascade

- **Ports:** Master **0x20/0x21**, slave **0xA0/0xA1**.
- **`init(offset1, offset2)`:** Standard **ICW1–ICW4** sequence; saves/restores masks read before init.
- **`mask_line(line, masked)`:** Per-IRQ mask on master or slave data port.
- **`end_of_interrupt(irq)`:** If `irq >= 8`, EOI slave (**0xA0**); always EOI master (**0x20**).

---

## 11. PIT (`arch/x86_64/pit.rs`)

- **Channel 0** port **0x40**, control **0x43**.
- **Command `0x36`:** channel 0, lobyte/hibyte, mode 3 (square wave), binary.
- **Divisor:** `1193182 / hz` (approximate **1193182 Hz** PIT base), clamped to at least 1.

---

## 12. Timer module (`timer.rs`) and IRQ → IPC (`irq.rs`)

- **`ticks()`:** Reads **`idt::TIMER_TICKS`** with `Ordering::Relaxed` (IRQ handler is the only writer; reader does not need synchronization with other atomics).
- **[`irq.rs`](../kernel/src/irq.rs):** **`deliver_timer_tick_ipc`** — **`ipc::send`** on **`abi::IPC_PORT_TIMER`** so kernel (or user) waiters can **`recv`** timer notifications. **`KERNEL_PREEMPT_SCHED_ACTIVE`** gates timer **preemption** so it only runs while the cooperative scheduler demo is live (not during early boot or ring-3-only runs).

---

## 13. Physical memory — frame bitmap (`mm/frame.rs`)

- **`BitmapFrameAllocator`:** **`FRAME_BYTES = 131072/8`** bytes → **131072 bits** → **512 MiB** of 4 KiB frames tracked.
- **Initial state in `new()`:** All bits **1** (reserved).
- **`init_for_boot`:** Clears to all reserved, then frees a conservative **16 MiB … 512 MiB** window (avoids `multiboot2`’s MBI **`TagIter` alignment `assert!`** on some GRUB builds). The boot stack in [`linker.ld`](../kernel/linker.ld) is **256 KiB** so `kernel_main` can hold the **~16 KiB** `BitmapFrameAllocator` on the stack safely (a **64 KiB** stack overflowed silently after the first `serial_println!`). **Legacy:** walking **`memory_map_tag()`** from GRUB was flaky for ISO boot.
- **`allocate_frame`:** First free bit, mark used, return **`PhysFrame<Size4KiB>`**.
- **`reserve_physical_range(start, end)`:** Marks every 4 KiB frame overlapping **`[start, end)`** as used. **`main`** calls this for **`0x100000` … `kernel_image_end`** (linker symbol after stack in [`linker.ld`](../kernel/linker.ld)) so the allocator will not hand out frames that overlap the loaded kernel image.
- **`unsafe impl FrameAllocator<Size4KiB>`:** For interoperability with `x86_64` paging APIs.
- **`FRAMES` global:** Filled at boot; **`map_probe_page`** consumes frames from it during paging setup.

---

## 14. Kernel heap (`mm/heap.rs`)

- **`.bss` buffer:** **`HEAP_SIZE = 512 * 1024`** bytes as **`MaybeUninit<u8>`** array.
- **`#[global_allocator]`:** **`linked_list_allocator::LockedHeap`**, initialized with the **physical/linear base** of that buffer (valid because of identity map).
- **`init_heap`:** `addr_of_mut!(HEAP_STORAGE) as *mut u8` passed to **`LockedHeap::init`**.

---

## 15. Paging (`mm/paging.rs`)

- **`active_level_4_table`:** Reads **CR3**, treats the physical address of PML4 as a **mutable `PageTable` pointer** (identity map assumption).
- **`init_mapper`:** Returns **`OffsetPageTable::new(l4, VirtAddr::new(0))`** — reserved for higher-level mapping helpers (not required for the manual walk below).
- **`PROBE_VIRT`:** **`0x4000_0000`** — first page of the 1–2 GiB window under **PML4[0]** / **PDPT[1]**; unmapped by boot’s first **PDPT[0]** PD alone.
- **`map_probe_page(frames)`:** Allocates **PD**, **PT**, and **data** frames; sets **PDPT[1] → PD**, **PD[0] → PT**, **PT[0] → data** with **PRESENT | WRITABLE** (and **GLOBAL** on the leaf); **`tlb::flush(PROBE_VIRT)`**.
- **`probe_mapped_page`:** Writes and reads a **`u64`** at **`PROBE_VIRT`**; **`kernel_main`** asserts readback matches (Phase 2 exit check).

---

## 16. IPC (`ipc/mod.rs`)

- **Eight mailboxes** (`PORTS = 8`): **`Mutex<[Option<Message>; PORTS]>`**.
- **`recv_try(port)`:** Non-blocking **`take()`** if a message is present.
- **`send`:** If port in range, stores **`Some(msg)`** (overwrites previous), then **`syscall::notify_after_send(port)`** so a ring-3 task blocked in **`SYSCALL_RECV`** can be woken (see §17).
- **`recv`:** Spins: if empty, **`task::yield_coop()`**; else **`take()`** the message (kernel-thread path).

No capability model yet; all tasks share the same mailboxes.

---

## 17. Syscalls (`syscall/mod.rs`, `syscall/raw.rs`, `syscall_asm.S`)

**Invocation convention (software interrupt):**

- **`int 0x80`** → IDT vector **0x80**, **DPL = Ring 3** so user code may invoke it.
- Entry in **`syscall_asm.S`**: saves **15 GPRs** + **`rip`/`cs`/`rflags`/`rsp`/`ss`** into a **`SyscallFullFrame`**, calls **`handle_syscall_from_asm`**, restores, **`iretq`**.

| `abi` constant | Number | Effect (summary) |
|----------------|--------|------------------|
| `SYSCALL_WRITE` | 0 | Print **one** `char` from RDI (as byte). |
| `SYSCALL_YIELD` | 1 | Cooperative yield via **`scheduler_mut().yield_coop()`** (kernel threads). |
| `SYSCALL_SEND` | 2 | `ipc::send(port, Message{a:rsi,b:rdx,...})`. |
| `SYSCALL_RECV` | 3 | **RDI** = port, **RSI** = pointer to user **`Message`** buffer (must be **`user_ipc_scratch`** or **`+4096`** for the current peer). Returns **`rax = 1`** on success; if empty, records **`RECV_WAIT`**, **`swap_peers`** to the other user, **`iretq`** into peer. **`send`** may complete **`recv_try`** and set **`PENDING_RUN`**; next **`SYSCALL_YIELD_PEER`** resumes the waiter with **`rax = 1`**. |
| `SYSCALL_EXIT` | 4 | Log and **`hlt`** loop. |
| `SYSCALL_IRQ_ACK` | 5 | Stub **`rax = 0`**. |
| `SYSCALL_YIELD_PEER` | 6 | If a peer was woken by IPC, **`apply_pending_user`**; else **`swap_peers`** (cooperative handoff between the two ring-3 tasks). |

**Phase 3:** **`start_phase3_multitask`** seeds **`USER_SAVE[0/1]`** with synthetic frames for **`user_phase3_init`** / **`user_phase3_ping`** ([`user_phase3.S`](../kernel/src/arch/x86_64/user_phase3.S)), seeds port **0**, then **`iretq`** into init. Toggle **`RUN_PHASE3_USERS`** in **`main.rs`**.

**`enter_user_mode(rip, rsp)`** ([`syscall/mod.rs`](../kernel/src/syscall/mod.rs)):

Builds an **`iretq` frame** on the current kernel stack: **SS, RSP, RFLAGS, CS, RIP** (legacy single-user demo in **`user.rs`**).

---

## 18. Tasks, cooperative switch, timer preemption (`task/mod.rs`)

**`Task`:**

- **`cr3`:** **`0`** = shared kernel page tables; future per-task address spaces would store each task’s **CR3** here and load it on switch.
- **4 KiB** on-stack array; **`rsp`** holds the **saved stack pointer** for the synthetic “first run”.
- **`saved_irq`:** **`Option<SavedIrqFrame>`** — filled when the task is preempted by **IRQ0**; used to restore **`InterruptStackFrame`** on return from the timer handler (**`iretq`**).
- **`Task::new`:** From the **high end** of the stack, writes a **fake return frame** for **`switch_inner`**: pushed **`entry`** as if **`call`**ed, then **six** `u64` zero words (callee-saved slots that **`switch_inner`** will **pop**). So the first **`ret`** in **`run_first`** jumps to **`entry`**.

**`Scheduler`:**

- **`Vec<Box<Task>>`**, **`current`** index, **`preempt_enabled`** (set from **`RUN_KERNEL_PREEMPT_DEMO`** in **`main`**).
- **`run_first(index)`:** Sets **`current`**, loads **`tasks[index].rsp`** into **RSP**, **`ret`** (noreturn asm).
- **`yield_coop`:** With **interrupts disabled** (`without_interrupts`), round-robin **`(current + 1) % len`**; **`switch_inner`** saves callee-saved regs, swaps **RSP**, **`ret`** into the other task. **IF off** prevents IRQ0 from firing mid-switch.

**`timer_tick_preempt`:** Called from **`timer_irq_handler`** with **`&mut InterruptStackFrame`**. If **`KERNEL_PREEMPT_SCHED_ACTIVE`** and **`preempt_enabled`**, every **4th** tick saves the current frame into **`tasks[current].saved_irq`**, advances **`current`**, and overwrites the handler’s stack frame (via **`InterruptStackFrame::as_mut`** + volatile write) from the next task’s **`saved_irq`** or a **fabricated** frame (**`kernel_code`/`kernel_data`** + **`task.rsp`** + **`task.entry`**) for first dispatch. Handler return performs **`iretq`** into the next task.

**`SCHEDULER`:** **`SyncUnsafeCell<Option<Scheduler>>`** — single global; **`scheduler_mut`** unwraps after init.

---

## 19. User snippets (`user.rs`, `user_phase3.S`)

**`user.rs`:** **`global_asm!`** — **`user_entry`**: syscall **write** **`'U'`**, then **`pause`** loop. **`user_demo`** in **`main.rs`** + **`RUN_USER_DEMO`**.

**`user_phase3.S`:** Two ring-3 entry points — **init** prints **`I`**, **ping** prints **`P`**, IPC ping-pong on ports **0/1** with **`SYSCALL_YIELD_PEER`** between peers. Linked via **`global_asm!`** in **`syscall/raw.rs`**.

---

## 20. `abi` crate (`abi/src/lib.rs`)

- **`#![no_std]`** — usable from kernel and future userland.
- **Constants:** `MULTIBOOT2_MAGIC`, `MULTIBOOT2_HEADER_MAGIC`, syscall numbers, `MSG_CAP`.
- **`#[repr(C)] struct Message`** — four **`u64`** fields; **`EMPTY`** all zero.
- **`#[cfg(test)]`:** Host-side unit tests (run with **`cargo test -p abi`** on the default host triple).

---

## 21. Build and test commands

```bash
# Kernel (requires rustup target x86_64-unknown-none)
cargo build -p kernel --target x86_64-unknown-none

# Host tests for shared ABI
cargo test -p abi

# Scripted phase-1 checks (build + abi tests + readelf/objdump)
./scripts/phase1-test.sh

# Phase 2: above + nm kernel_image_end
./scripts/phase2-test.sh

# Phase 3: phase 2 + build user_lib for x86_64-unknown-none
./scripts/phase3-test.sh

# Phase 4: same static checks as phase 3 (timer + preempt are guest-only)
./scripts/phase4-test.sh
```

---

## 22. QEMU script and boot caveats

**Problem:** Many QEMU releases (e.g. **6.x**) **reject Multiboot2 loads of ELF64** for **`-kernel`**, so the firmware falls through to **“Booting from ROM”** and the guest never runs ([QEMU issue #243](https://gitlab.com/qemu-project/qemu/-/issues/243)).

**Default fix in-tree:** **`scripts/run-qemu.sh`** builds **`target/os-boot.iso`** with **`grub2-mkrescue`** or **`grub-mkrescue`** (needs **xorriso**), using **[`boot/grub/grub.cfg`](../boot/grub/grub.cfg)** (`multiboot2 /boot/kernel`), then runs:

`qemu-system-x86_64 -display none -machine pc -cdrom target/os-boot.iso -boot order=d -serial stdio -no-reboot -no-shutdown`

The ISO is rebuilt when the kernel ELF or **`grub.cfg`** is newer than **`os-boot.iso`**. **`./scripts/mk-boot-iso.sh`** only builds the image.

**Overrides:** **`OS_QEMU_BOOT=kernel`** forces **`-kernel <ELF>`** (for QEMU versions that accept ELF64 Multiboot). **`QEMU=/path/to/qemu-system-x86_64`** selects the binary.

**CI / headless hosts** without GRUB still pass **phase N** scripts on the **ELF** alone; guest serial may be empty if neither ISO nor a fixed QEMU is available.

---

## 23. Data flow diagram (conceptual)

```text
[Multiboot2 loader]
       │ EAX=magic, EBX=info phys
       ▼
   boot.S: paging + long mode
       │ RDI, RSI
       ▼
   kernel_main
       ├── serial
       ├── multiboot2 → frame bitmap → reserve kernel_image_end → FRAMES
       ├── heap init (LockedHeap)
       ├── map_probe_page @ 0x40000000 (PDPT[1] chain)
       ├── GDT/TSS → selectors for user/iretq
       ├── IDT → exceptions, 0x20 timer, 0x80 syscall
       ├── PIC + PIT → IRQ0 → TIMER_TICKS
       └── tasks ↔ ipc ↔ yield; IRQ0 → TIMER_TICKS + ipc(IPC_PORT_TIMER) + optional preempt; Phase 3: ring-3 peers → int 0x80
```

---

This document matches the tree at the time it was written. When you add preemptive scheduling, proper user return paths, or a different page-table policy, update the relevant sections and the linker/boot assumptions together.
