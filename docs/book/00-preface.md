# Preface

FunOS is intentionally small, but it touches almost every core OS concept:

- boot protocols,
- CPU mode transitions,
- interrupt handling,
- memory management,
- scheduling and context switching,
- syscall boundaries.

That makes it excellent teaching material.

This book has two goals:

1. **Narrative clarity:** explain what happens from power-up to shell prompt in a vivid, ordered way.
2. **Reference precision:** document what each function does and how it does it, so students can map concepts directly to source.

---

## Suggested classroom use

- Lecture: walk through Chapter 1 with a timeline on the board.
- Lab: use Chapter 2 as a code-reading checklist.
- Discussion: use Chapter 3 for design trade-offs.
- Assignment: pick one lab from Chapter 4 and extend the kernel.

---

## Core external references

- Intel 64 and IA-32 Software Developer's Manual (official ISA and architecture details):  
  [Intel SDM landing page](https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html)
- AMD64 Architecture Programmer's Manual (excellent companion reference):  
  [AMD64 manuals](https://www.amd.com/en/support/tech-docs/amd64-architecture-programmers-manual-volumes-1-5)
- OSDev Wiki (practical systems programming notes):  
  [OSDev Wiki](https://wiki.osdev.org/)
- Rust `x86_64` crate docs (used heavily in this codebase):  
  [x86_64 crate docs](https://docs.rs/x86_64/latest/x86_64/)
- Multiboot2 specification resources:  
  [GNU Multiboot2 overview](https://www.gnu.org/software/grub/manual/multiboot2/multiboot.html)

---

## A note on scope

Students often ask: "Can we run BusyBox?"

Current answer: **we can boot into a BusyBox-compatible shell path** (`busybox sh>`) with Linux-compat syscall scaffolding, initramfs-backed `/bin/busybox` and `/etc/motd`, and interactive command handling.

However, **full parity with unmodified upstream BusyBox is still a stretch goal**. Some Linux semantics remain intentionally simplified for teaching and incremental bring-up (for example deeper process/signal/tty/session behavior).
