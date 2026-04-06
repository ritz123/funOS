# Chapter 2: Function atlas (deep reference with code)

This chapter is a **code-reading guide**, not just a symbol list.  
For each subsystem, we include:

- reference code snippets,
- function-by-function behavior,
- why the function is written this way,
- what assumptions/invariants students should watch for.

If you are teaching from this chapter, do not rush it. Read one module at a time and run QEMU between sections.

---

## 2.1 Boot orchestrator: `kernel/src/main.rs`

The kernel entry flow is intentionally explicit and easy to narrate in class.

### Reference code

```rust
#[no_mangle]
pub extern "C" fn kernel_main(multiboot_magic: u32, _multiboot_info: u32) -> ! {
    arch::x86_64::serial::init();
    serial_println!("microkernel demo: boot (Multiboot2 handoff)");

    let mut frames = mm::BitmapFrameAllocator::new();
    frames.init_for_boot();
    unsafe {
        extern "C" { static kernel_image_end: u8; }
        let k_end = core::ptr::addr_of!(kernel_image_end) as u64;
        frames.reserve_physical_range(0x100000, k_end);
        *mm::FRAMES.get() = Some(frames);
    }
    mm::init_heap();

    arch::x86_64::gdt::init();
    unsafe { arch::x86_64::idt::init(); }
    // ... PIC/PIT setup and timer sanity check ...
    if RUN_INTERACTIVE_SHELL {
        interrupts::enable();
        shell::run();
    }
}
```

### Functions

#### `alloc_error(_layout) -> !`

This is the global allocator failure sink for `no_std`. There is no process to kill and no stderr to print to by default, so the safest behavior is to halt forever (`hlt` loop). In a teaching context, this is a good moment to explain that kernel OOM policy is a design choice; this one is "fail-stop."

#### `panic(info) -> !`

The panic handler logs panic metadata over serial and then halts forever. The important teaching point is that panic reporting itself must remain robust during low-level faults, so the output path is very small and has minimal dependencies.

#### `kernel_main(multiboot_magic, _multiboot_info) -> !`

This function is the central conductor. It does not hide sequencing inside abstractions, which is good for students. It performs:

1. serial bring-up,
2. physical allocator initialization and kernel image reservation,
3. heap initialization,
4. paging probe mapping and assertion,
5. GDT and IDT install,
6. PIC/PIT timer path setup,
7. optional interactive shell handoff.

Important invariant: every step assumes the previous one succeeded and established machine state. For example, calling allocator-backed code before `init_heap()` would be undefined behavior in practice.

#### `task_a()`, `task_b()`, `task_timer()`

These are pedagogical tasks for the scheduler/IPC demo. They are infinite loops by design; each demonstrates one aspect:

- `task_a`: recv -> print `A` -> send -> yield
- `task_b`: recv -> print `B` -> send -> yield
- `task_timer`: recv timer tick messages -> print heartbeat dot

In class, these are useful for discussing "behavior under cooperative scheduling" versus preemption.

#### `user_demo() -> !`

This legacy path sets up a ring-3 stack and calls `enter_user_mode`. It is disabled by default, but it is still useful as a minimal example of constructing a user entry transition in a tiny kernel.

---

## 2.2 Interactive shell: `kernel/src/shell.rs`

This is not a full Unix shell; it is a tiny kernel monitor with command parsing and byte-by-byte serial input.

### Reference code

```rust
pub fn run() -> ! {
    vga::clear();
    vga::write_str("FunOS kernel booted.\n");
    serial_println!("Welcome to FunOS.");
    serial_println!("Type 'help' for commands.");
    print_prompt();

    let mut line = [0u8; MAX_LINE];
    let mut len = 0usize;

    loop {
        if let Some(b) = serial::try_read_byte() {
            match b {
                b'\r' | b'\n' => { /* parse and execute */ }
                8 | 127 => { /* backspace */ }
                b if (0x20..=0x7e).contains(&b) => { /* append */ }
                _ => {}
            }
        } else {
            x86_64::instructions::hlt();
        }
    }
}
```

### Functions

#### `print_prompt()`

A tiny helper that centralizes prompt formatting (`os> `). This is intentionally simple but valuable: changing shell prompt behavior in one place reduces accidental inconsistencies during student labs.

#### `execute_command(line: &str)`

Parses a command token and dispatches built-ins:

- `help`: show available commands
- `echo`: print trailing text verbatim
- `ticks`: inspect timer count
- `clear`: clear VGA text screen
- `halt`: stop CPU
- `reboot`: trigger keyboard-controller reset pulse

Teaching insight: command dispatch is string-based and intentionally direct (`match cmd`) so students can add commands quickly without parser machinery.

#### `run() -> !`

This is the live shell loop. Design choices worth highlighting:

- Non-blocking input poll (`try_read_byte`), then `hlt` when idle.
- Backspace handling for basic line editing.
- ASCII-only acceptance for deterministic behavior.
- Fixed-size line buffer to avoid dynamic allocations.

This combination is excellent for early kernels: predictable, low-risk, and easy to reason about under interrupts.

---

## 2.3 Serial driver: `kernel/src/arch/x86_64/serial.rs`

### Reference code

```rust
pub fn print(args: core::fmt::Arguments) {
    use core::fmt::Write;
    interrupts::without_interrupts(|| {
        if let Some(s) = SERIAL.lock().as_mut() {
            let _ = s.write_fmt(args);
        }
    });
}

pub fn try_read_byte() -> Option<u8> {
    interrupts::without_interrupts(|| unsafe {
        let mut lsr: Port<u8> = Port::new(0x3F8 + 5);
        if (lsr.read() & 0x01) == 0 {
            return None;
        }
        let mut data: Port<u8> = Port::new(0x3F8);
        Some(data.read())
    })
}
```

### Functions

#### `init()`

Creates a 16550 UART instance at COM1 (`0x3F8`), calls device initialization, and stores it in a mutex-protected global. The mutex gives safe interior mutability for shared print access.

#### `print(args)`

Prints formatted output with interrupts temporarily disabled. Why? If an interrupt handler also logs while a lock is held, you can deadlock. `without_interrupts` plus short critical sections avoids this in a single-core early kernel.

#### `_print(args)`

Macro backend hook (`serial_print!`, `serial_println!`). Keeping this function separate lets macros stay clean and centralized.

#### `try_read_byte() -> Option<u8>`

Reads COM1 line-status register (LSR) first; only reads data port if byte-ready bit is set. This avoids blocking behavior and is ideal for shell loops.

Reference: [OSDev Serial Ports](https://wiki.osdev.org/Serial_Ports)

---

## 2.4 VGA text output: `kernel/src/arch/x86_64/vga.rs`

### Reference code

```rust
fn put_byte(byte: u8) {
    let mut row = ROW.load(Ordering::Relaxed);
    let mut col = COL.load(Ordering::Relaxed);
    // newline, carriage return, printable byte ...
    if col >= WIDTH { col = 0; row += 1; }
    if row >= HEIGHT { scroll_up(); row = HEIGHT - 1; }
    ROW.store(row, Ordering::Relaxed);
    COL.store(col, Ordering::Relaxed);
}
```

### Functions

#### `cell_ptr(row, col) -> *mut u8`

Computes the VGA memory cell pointer at `0xb8000 + 2*(row*80+col)`. Each text cell occupies two bytes: character and attribute.

#### `scroll_up()`

Moves rows 1..24 to rows 0..23 and clears last row with blank cells. All writes use volatile operations because memory-mapped I/O should not be optimized away.

#### `put_byte(byte)`

Handles character rendering and cursor progression. It treats newline/carriage return explicitly and wraps/scrolls when bounds are exceeded.

#### `clear()`

Fills whole screen with spaces and resets cursor to `(0,0)`. Runs with interrupts disabled to avoid interleaved cursor state updates.

#### `write_str(s)`

Writes a string by forwarding bytes to `put_byte`. This design keeps all cursor/scroll logic in one place.

Reference: [OSDev Text UI](https://wiki.osdev.org/Text_UI)

---

## 2.5 Descriptor tables and interrupts

### `kernel/src/arch/x86_64/gdt.rs`

#### Reference code

```rust
tss.privilege_stack_table[0] = rsp0_top;
tss.interrupt_stack_table[IST_DF_INDEX as usize] = df_ist_top;
tss.interrupt_stack_table[IST_TIMER_INDEX as usize] = timer_ist_top;
// append descriptors, load GDT, set CS/DS/..., load_tss(...)
```

#### Functions

##### `init()`

Builds and installs GDT + TSS, including dedicated IST stacks for double fault and timer IRQ handling. This is crucial for robustness because critical handlers should not depend on potentially corrupted task stacks.

##### `kernel_code_selector()`, `kernel_data_selector()`, `user_code_selector()`, `user_data_selector()`

Return cached selectors recorded at GDT initialization time. They are used by user transitions and fabricated interrupt-return frames.

Reference: [x86_64 crate GDT docs](https://docs.rs/x86_64/latest/x86_64/structures/gdt/index.html)

### `kernel/src/arch/x86_64/idt.rs`

#### Reference code

```rust
idt.double_fault
    .set_handler_fn(double_fault_handler)
    .set_stack_index(crate::arch::x86_64::gdt::IST_DF_INDEX);
idt[0x20]
    .set_handler_fn(timer_irq_handler)
    .set_stack_index(crate::arch::x86_64::gdt::IST_TIMER_INDEX);
```

#### Functions

##### `init()`

Installs exception handlers, timer IRQ vector (`0x20`), and syscall gate (`0x80` with Ring 3 privilege). It then loads IDT globally.

##### Exception handlers (`divide_error_handler`, `general_protection_fault_handler`, `page_fault_handler`, `double_fault_handler`, `breakpoint_handler`)

These are diagnostic-first handlers. Most print and halt forever, except breakpoint which returns. In teaching, these functions are ideal for explaining trap frames and fault metadata.

##### `timer_irq_handler(mut stack_frame)`

This is the timer ISR pipeline:

1. increment atomic tick counter,
2. send PIC EOI,
3. publish tick to IPC mailbox,
4. optionally mutate return frame for preemptive scheduling.

The key insight is that the handler can influence **where execution resumes** by rewriting `stack_frame`.

Reference: [x86-interrupt calling convention](https://docs.rs/x86_64/latest/x86_64/structures/idt/)

---

## 2.6 PIC and PIT drivers

### `kernel/src/arch/x86_64/pic.rs`

#### Functions

##### `init(offset1, offset2)`

Performs full 8259 PIC remap sequence using ICW commands and restores saved IRQ masks at the end. This keeps legacy interrupt wiring but moves vectors away from CPU exception range.

##### `mask_line(line, masked)`

Enables/disables a specific IRQ line by modifying master/slave mask register bit.

##### `end_of_interrupt(irq)`

Sends EOI command to PIC. For IRQ>=8, slave EOI first, then master EOI.

Reference: [OSDev 8259 PIC](https://wiki.osdev.org/8259_PIC)

### `kernel/src/arch/x86_64/pit.rs`

##### `init_frequency(hz)`

Programs PIT channel 0 in mode 3 and writes the frequency divisor low byte then high byte. This sets periodic timer interrupts.

Reference: [OSDev PIT](https://wiki.osdev.org/Programmable_Interval_Timer)

---

## 2.7 Scheduler and context switching: `kernel/src/task/mod.rs`

This is the most subtle module in the kernel. Read it slowly.

### Reference code (core switch path)

```rust
unsafe fn switch_inner(old_rsp: &mut u64, new_rsp: &u64) {
    asm!(
        "push rbp", "push rbx", "push r12", "push r13", "push r14", "push r15",
        "mov rax, rsp",
        "mov [rdi], rax",
        "mov rsp, [rsi]",
        "pop r15", "pop r14", "pop r13", "pop r12", "pop rbx", "pop rbp",
        "ret",
        in("rdi") old_rsp as *mut u64,
        in("rsi") new_rsp as *const u64,
        clobber_abi("sysv64"),
    );
}
```

### Functions and structures

#### `SavedIrqFrame::from_isf(f)`

Captures architectural return state (RIP/CS/RFLAGS/RSP/SS) from an interrupt frame. This lets the scheduler preserve where a task should resume after preemption.

#### `SavedIrqFrame::write_into(frame)`

Writes saved return state back into a live interrupt frame using volatile semantics. This powers preemptive task switching by changing `iretq` destination.

#### `fabricate_for_coop_task(task)`

Synthesizes an IRQ return frame for tasks that have never yet been interrupted. The stack pointer computation is intentionally careful:

- `Task::new` creates a stack shape intended for `switch_inner` (`pop` x6 then `ret`),
- timer-preempt path does `iretq` directly to entry,
- so the fabricated RSP must point to the post-restore location.

#### `Task::new(id, name, entry)`

Allocates and seeds a per-task stack. It places fake callee-saved slots and return address so switching code can "return into" the task entry naturally.

#### `Scheduler::new()`, `add(task)`, `enable_preemption_if(on)`

Configuration and task registration APIs. These are straightforward but they define run order and preemption policy.

#### `Scheduler::run_first(index) -> !`

Performs first jump into task context. It adjusts RSP to match the stack layout expected by plain `ret` on first launch. This detail prevents invalid initial control transfers.

#### `Scheduler::yield_coop()`

Cooperative switch. It does nothing when fewer than two tasks exist. It also avoids mixing cooperative switch with preemptive mode to prevent state corruption from two switching mechanisms interacting.

#### `scheduler_mut()`, `yield_coop()`

Global singleton access and tiny wrapper. In larger kernels this would likely be replaced by per-CPU scheduler state.

#### `timer_tick_preempt(stack_frame)`

Implements periodic preemption (every 4 ticks in current config):

1. guard conditions (active flag, scheduler exists, preemption enabled),
2. save current frame,
3. choose next task,
4. restore/construct next frame,
5. return from interrupt into selected task.

This is conceptually elegant and great for teaching "interrupt return as scheduler jump."

#### `switch_inner(old_rsp, new_rsp)`

Assembly primitive that saves current context and restores target context. It is intentionally minimal and only handles callee-saved registers and stack pointer.

---

## 2.8 IPC and IRQ-to-IPC bridge

### `kernel/src/ipc/mod.rs`

#### Reference code

```rust
pub fn recv(port: usize) -> Message {
    if port >= PORTS { return Message::EMPTY; }
    loop {
        if let Some(m) = MAIL.lock()[port].take() { return m; }
        crate::task::yield_coop();
    }
}
```

#### Functions

##### `recv_try(port)`

Non-blocking mailbox dequeue for a fixed port.

##### `send(port, msg)`

Stores one message in mailbox slot and triggers syscall wakeup hook. Overwrite semantics are deliberate for this early design (single-slot mailbox).

##### `recv(port)`

Blocking receive implemented as poll + cooperative yield. This is simple and deterministic for early scheduler demos.

### `kernel/src/irq.rs`

##### `deliver_timer_tick_ipc()`

Converts hardware timer tick count into IPC message and sends it to `IPC_PORT_TIMER`. This is an example of clean "hardware event -> message" architecture.

### `kernel/src/timer.rs`

##### `ticks()`

Returns atomic tick count. It is intentionally tiny because this function is called in many places, including diagnostics and shell commands.

---

## 2.9 Memory management modules

### `kernel/src/mm/heap.rs`

##### `init_heap()`

Initializes `linked_list_allocator::LockedHeap` over static storage. This gives dynamic allocation capability (`Vec`, `Box`) without OS runtime support.

Reference: [linked_list_allocator crate](https://docs.rs/linked_list_allocator/latest/linked_list_allocator/)

### `kernel/src/mm/frame.rs`

#### Reference code

```rust
pub fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
    let max = self.bitmap.len() * 8;
    for i in 0..max {
        if self.is_free(i) {
            self.mark_used(i);
            let addr = PhysAddr::new((i as u64) * Size4KiB::SIZE);
            return Some(PhysFrame::containing_address(addr));
        }
    }
    None
}
```

#### Functions

##### `init_for_boot()`

Marks all frames used, then frees a conservative range suitable for bootstrapping. This avoids fragile early dependence on potentially misaligned multiboot tag iteration.

##### `mark_range_free`, `mark_free`, `mark_used`, `is_free`

Bitmap internals. These are pure data-structure operations and good exercises for students to unit test in isolation.

##### `reserve_physical_range(start, end)`

Marks all overlapping pages as used, protecting kernel image and reserved regions from allocator reuse.

##### `allocate_frame()`, `deallocate_frame(frame)`

Linear scan allocate + direct free by frame index. Simple and adequate for early kernel bring-up.

##### `FrameAllocator<Size4KiB>::allocate_frame()`

Trait adapter for the `x86_64` crate paging APIs.

### `kernel/src/mm/paging.rs`

##### `active_level_4_table()`

Reads CR3 and treats that physical address as a mutable page table pointer under identity-map assumption.

##### `init_mapper()`

Creates `OffsetPageTable` helper with zero physical offset.

##### `phys_to_pt_mut(phys)`, `zero_frame(phys)`

Small unsafe utilities used by manual page table wiring.

##### `map_probe_page(frames)`

Allocates PD/PT/data frames and maps one 4KiB virtual probe page. It also flushes TLB for that virtual address.

##### `probe_mapped_page()`

Writes and reads a marker value at `PROBE_VIRT`; used as phase-gate runtime proof that mapping is live.

---

## 2.10 Syscalls and user transition

### `kernel/src/syscall/mod.rs`

##### `enter_user_mode(rip, rsp)`

Builds an `iretq` frame (SS/RSP/RFLAGS/CS/RIP) and executes `iretq` to transition into ring 3.

Reference: [OSDev Ring 3 entry](https://wiki.osdev.org/Getting_to_Ring_3)

### `kernel/src/syscall/raw.rs`

#### Reference code (dispatcher)

```rust
#[no_mangle]
pub extern "C" fn handle_syscall_from_asm(frame_ptr: *mut SyscallFullFrame) {
    let f = unsafe { &mut *frame_ptr };
    match f.rax {
        abi::SYSCALL_WRITE => { /* print char */ }
        abi::SYSCALL_SEND => { /* mailbox send */ }
        abi::SYSCALL_RECV => { /* recv or block/swap */ }
        abi::SYSCALL_YIELD_PEER => { /* cooperative user handoff */ }
        _ => { f.rax = u64::MAX; }
    }
}
```

#### Functions

##### `validate_scratch(user, ptr)`

Checks whether user-provided scratch pointer is exactly one of the approved buffers. This is a minimal safety guard against arbitrary pointer writes.

##### `swap_peers(f)`, `apply_pending_user(dst_user, f)`

Core frame-copy context switch helpers for two-user cooperative demo.

##### `notify_after_send(port)`

Wakes blocked `RECV` waiter after IPC send by writing message into validated user scratch and marking pending runnable user.

##### `handle_syscall_from_asm(frame_ptr)`

Main syscall state machine. It mutates saved register frame values directly (especially `rax` return code) and implements the early ABI.

##### `seed_user(idx, rip, rsp_top)`

Creates synthetic full register frame for a user task bootstrap.

##### `start_phase3_multitask()`

Bootstraps two ring-3 tasks and enters first one via `InterruptStackFrame::iretq`.

---

## 2.11 ABI and user library

### `abi/src/lib.rs`

This module defines shared syscall numbers, `Message` layout, timer IPC port constant, and multiboot magic constants.  
The test functions (`multiboot2_information_structure_magic`, `multiboot2_header_magic_constant`, `message_empty_is_zeroed`) protect against accidental ABI drift.

### `user_lib/src/lib.rs`

#### Functions

##### `syscall3(nr, a, b, c)`

Raw `int 0x80` invocation helper with register conventions (`rax`, `rdi`, `rsi`, `rdx`).

##### `syscall1(nr, a)`, `syscall0(nr)`

Thin convenience wrappers that reduce repetitive call-site boilerplate.

---

## 2.12 Build glue and assembly symbols

### `kernel/build.rs::main()`

Cargo build script entry; injects linker script argument so kernel links with the expected memory layout.

### Key assembly labels

These labels are not Rust functions, but they are control-flow anchors:

- `boot.S`: `_start`, `long_mode_start`, `halt_loop`, `multiboot_header*`, `gdt64*`
- `syscall_asm.S`: `syscall_80_entry`
- `user_phase3.S`: `user_phase3_init`, `user_phase3_ping`
- `user_lib/examples/crt0.S`: `_start`

Treat them as "ABI surface," not implementation details.

---

## 2.13 Recommended reading order for students

1. `main.rs` (high-level orchestration),
2. `serial.rs` + `shell.rs` (observable behavior),
3. `gdt.rs` + `idt.rs` + `pic.rs` + `pit.rs` (CPU and interrupt model),
4. `frame.rs` + `paging.rs` + `heap.rs` (memory model),
5. `task/mod.rs` (context switching),
6. `ipc/mod.rs` + `irq.rs` + `syscall/*` (communication and privilege boundary),
7. `abi` + `user_lib` (shared contract).

This order mirrors cognitive load: visible outcomes first, then progressively deeper machinery.
