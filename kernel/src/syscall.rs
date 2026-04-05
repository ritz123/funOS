//! `int 0x80` dispatch: rax = syscall, rdi/rsi/rdx = args.
use abi::Message;
use core::arch::asm;
use x86_64::instructions::interrupts;

use crate::arch::x86_64::gdt;
use crate::arch::x86_64::serial;
use crate::ipc;

/// Read syscall arguments as the first action in the interrupt handler (best-effort).
#[inline(never)]
unsafe fn syscall_args() -> (u64, u64, u64, u64) {
    let nr: u64;
    let a1: u64;
    let a2: u64;
    let a3: u64;
    asm!(
        "mov {nr}, rax",
        "mov {a1}, rdi",
        "mov {a2}, rsi",
        "mov {a3}, rdx",
        nr = out(reg) nr,
        a1 = out(reg) a1,
        a2 = out(reg) a2,
        a3 = out(reg) a3,
    );
    (nr, a1, a2, a3)
}

pub fn dispatch() {
    let (nr, a1, a2, a3) = unsafe { syscall_args() };
    match nr {
        abi::SYSCALL_WRITE => {
            let c = a1 as u8;
            serial::print(format_args!("{}", c as char));
        }
        abi::SYSCALL_YIELD => {
            interrupts::without_interrupts(|| unsafe {
                crate::task::scheduler_mut().yield_coop();
            });
        }
        abi::SYSCALL_SEND => {
            let port = a1 as usize;
            ipc::send(
                port,
                Message {
                    a: a2,
                    b: a3,
                    c: 0,
                    d: 0,
                },
            );
        }
        abi::SYSCALL_RECV => {
            let port = a1 as usize;
            let m = ipc::recv(port);
            serial::print(format_args!("[recv] port={} a={}\n", port, m.a));
        }
        abi::SYSCALL_EXIT => loop {
            x86_64::instructions::hlt();
        },
        _ => {
            serial::print(format_args!("[syscall] unknown {}\n", nr));
        }
    }
}

/// Enter ring 3 at `rip` with `rsp`. RFLAGS.IF = 0 (timer off during user slice for this demo).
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
