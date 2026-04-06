# Chapter 3: Design and best practices

This chapter explains why the code is structured this way and what practices keep it robust.

## 1) Design principles in this codebase

- **Small trusted core:** architecture setup, memory, interrupts, scheduling, syscall plumbing.
- **Explicit phase gates:** feature flags and demos (`RUN_*`) control bring-up complexity.
- **Machine-state clarity:** assembly handles only what Rust cannot do ergonomically.
- **Observable behavior first:** serial logs and deterministic probes make debugging teachable.

## 2) Best practices visible in the code

- **Keep `unsafe` localized**
  - Example: page table pointer casts, context switch assembly, interrupt frame mutation.
  - Rule: place a short safety rationale near every `unsafe` block.

- **Use strong data layouts**
  - `#[repr(C)]` for ABI-visible structures (`Message`, syscall frame).
  - explicit stack alignment and controlled stack construction for switches.

- **Separate mechanisms from policy**
  - Mechanism: mailbox IPC primitive.
  - Policy: which task/server reads which port.

- **Always preserve bring-up diagnostics**
  - serial boot banners,
  - timer sanity checks,
  - panic and exception diagnostics.

- **Treat interrupts as a special execution domain**
  - use dedicated IST stacks for critical handlers (`#DF`, timer IRQ),
  - keep handlers short,
  - defer complex work to normal flow where possible.

## 3) Architectural trade-offs (teaching notes)

- **Legacy PIC/PIT vs APIC/HPET**
  - PIC/PIT is simpler and good for first principles.
  - APIC/HPET gives modern behavior and better scaling.

- **`int 0x80` vs `syscall/sysret`**
  - `int 0x80` is straightforward for teaching and tracing.
  - `syscall/sysret` is lower overhead but has more setup details.

- **Cooperative + preemptive blend**
  - Good for understanding two models.
  - Requires careful invariants to avoid mixed-switch corruption.

## 4) Recommended classroom "red flags" checklist

When students change low-level code, ask them to check:

1. Did you preserve stack alignment and calling convention?
2. Did you introduce any re-entrancy risk in interrupt path?
3. Are page-table assumptions still valid under current mapping model?
4. Are all selector and privilege transitions still coherent?
5. Is failure behavior observable (logs, asserts, trap output)?

## 5) Documentation hygiene for OS projects

- Keep one "story" document (control-flow chapter).
- Keep one "atlas" document (function-level reference).
- Keep one "design" document (trade-offs and rationale).
- Update all three whenever boot flow or ABI changes.

This book structure enforces that discipline.
