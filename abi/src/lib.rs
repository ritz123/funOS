//! Syscall numbers and IPC types shared by kernel and user programs.
#![no_std]

/// Multiboot2 magic value (information request).
pub const MULTIBOOT2_MAGIC: u32 = 0x36d76289;

pub const SYSCALL_WRITE: u64 = 0;
pub const SYSCALL_YIELD: u64 = 1;
pub const SYSCALL_SEND: u64 = 2;
pub const SYSCALL_RECV: u64 = 3;
pub const SYSCALL_EXIT: u64 = 4;
/// Reserved for future IRQ acknowledgment from user drivers.
pub const SYSCALL_IRQ_ACK: u64 = 5;
/// Yield CPU to the other ring-3 task (Phase 3 cooperative user multitask).
pub const SYSCALL_YIELD_PEER: u64 = 6;

/// Fixed-size message for early IPC.
pub const MSG_CAP: usize = 8;

/// Mailbox port where the kernel delivers PIT timer ticks (IRQ → IPC).
pub const IPC_PORT_TIMER: usize = 2;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Message {
    pub a: u64,
    pub b: u64,
    pub c: u64,
    pub d: u64,
}

impl Message {
    pub const EMPTY: Self = Self {
        a: 0,
        b: 0,
        c: 0,
        d: 0,
    };
}

/// Multiboot2 header magic (`0xE85250D6`) as stored in the kernel `.multiboot_header` section (first `u32`, little-endian).
pub const MULTIBOOT2_HEADER_MAGIC: u32 = 0xE85250D6;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiboot2_information_structure_magic() {
        assert_eq!(MULTIBOOT2_MAGIC, 0x36d7_6289);
    }

    #[test]
    fn multiboot2_header_magic_constant() {
        assert_eq!(MULTIBOOT2_HEADER_MAGIC, 0xE85250D6);
    }

    #[test]
    fn message_empty_is_zeroed() {
        let m = Message::EMPTY;
        assert_eq!(m.a, 0);
        assert_eq!(m.b, 0);
        assert_eq!(m.c, 0);
        assert_eq!(m.d, 0);
    }
}
