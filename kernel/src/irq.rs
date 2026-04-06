//! IRQ → IPC glue (timer and future device lines).
use abi::{Message, IPC_PORT_TIMER};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::arch::x86_64::idt::TIMER_TICKS;
use crate::ipc;

/// Mailbox port used for PIT timer ticks (kernel or user `recv` waiters).
pub const TIMER_NOTIFY_PORT: usize = IPC_PORT_TIMER;

/// Set when the kernel is running the cooperative + preempt demo (`run_first` path).
/// Timer preemption is skipped when false (e.g. early boot, or ring-3 Phase 3 only).
pub static KERNEL_PREEMPT_SCHED_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Deliver current tick count to [`TIMER_NOTIFY_PORT`] (safe from IRQ context; uses `ipc` mutex).
pub fn deliver_timer_tick_ipc() {
    let tick = TIMER_TICKS.load(Ordering::Relaxed);
    ipc::send(
        IPC_PORT_TIMER,
        Message {
            a: tick as u64,
            b: 0,
            c: 0,
            d: 0,
        },
    );
}
