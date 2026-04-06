//! x86_64 port: boot entry is in `boot.S` (included from `main.rs`).

pub mod gdt;
pub mod idt;
pub mod pic;
pub mod pit;
pub mod serial;
pub mod vga;
