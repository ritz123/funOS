//! System calls (`int 0x80`) and ring-3 entry helpers.
pub(crate) mod raw;

pub use raw::{start_phase3_multitask, syscall_80_entry};
pub(crate) use raw::notify_after_send;

use core::arch::asm;

use crate::arch::x86_64::gdt;

/// Enter ring 3 at `rip` with `rsp`. RFLAGS.IF = 0 (legacy single-user demo).
pub unsafe fn enter_user_mode(rip: u64, rsp: u64) {
    let cs = gdt::user_code_selector().0 as u64;
    let ss = gdt::user_data_selector().0 as u64;
    let rflags: u64 = 0x2;
    asm!(
        "push {ss}",
        "push {rsp}",
        "push {rflags}",
        "push {cs}",
        "push {rip}",
        "iretq",
        ss = in(reg) ss,
        rsp = in(reg) rsp,
        rflags = in(reg) rflags,
        cs = in(reg) cs,
        rip = in(reg) rip,
        options(nostack),
    );
}
