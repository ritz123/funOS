//! Exposes PIT tick count (updated from IRQ0 handler).
use core::sync::atomic::Ordering;

pub fn ticks() -> usize {
    crate::arch::x86_64::idt::TIMER_TICKS.load(Ordering::Relaxed)
}
