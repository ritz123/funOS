# Chapter 4: Teaching labs and demos

These labs are meant to be run in order.

## Lab 1: Follow the boot pipeline

Goal: explain each transition from `_start` to `kernel_main`.

- Read `kernel/src/arch/x86_64/boot.S`.
- Match each step to Chapter 1 timeline.
- Verify by running `./scripts/run-qemu.sh` and annotating serial logs.

Deliverable: one-page annotated boot timeline.

## Lab 2: Interrupt anatomy

Goal: understand exception/IRQ handler structure.

- Read `kernel/src/arch/x86_64/idt.rs`.
- Trigger a controlled exception in a sandbox branch.
- Capture and explain `InterruptStackFrame` output fields.

Deliverable: explanation of RIP/CS/RFLAGS/RSP/SS in trap output.

## Lab 3: Memory management mini-audit

Goal: map frame allocator + paging probe data path.

- Trace calls from `kernel_main` into `mm/frame.rs` and `mm/paging.rs`.
- Explain why `reserve_physical_range` is needed.
- Explain why TLB flush appears after probe mapping.

Deliverable: short report with a "what can go wrong" section.

## Lab 4: Extend the shell

Goal: implement one new command safely.

Recommended command ideas:

- `uptime` (ticks to approximate seconds),
- `about` (kernel version/features),
- `cat /proc/version` style command in userspace shell path,
- `help -v` (verbose command docs).

Implementation note: current default boot path enters the BusyBox-compatible userspace shell prompt (`busybox sh>`). You can still exercise legacy kernel shell code paths if you temporarily toggle boot constants in `kernel/src/main.rs`.

Deliverable: working command + short design note.

## Lab 5: Controlled scheduler experiment

Goal: compare cooperative and preemptive behavior.

- Observe scheduler demo behavior with/without preemption path.
- Explain why stack layout correctness is crucial in `run_first` and switch paths.
- Discuss why dedicated IST stacks improve reliability.

Deliverable: behavior comparison and failure-mode analysis.

## Lab 6: Documentation as engineering

Goal: teach students that docs are executable thinking.

- Pick one modified function.
- Update Chapter 2 entry for that function.
- Update Chapter 1/3 if control flow or design assumptions changed.

Deliverable: merged code + updated book sections.
