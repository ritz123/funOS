//! Raw `int 0x80` path: full GPR save in [`syscall_asm.S`](../arch/x86_64/syscall_asm.S), Phase 3 user multitask.
use abi::Message;
use core::arch::global_asm;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicU8, Ordering};
use core::cell::SyncUnsafeCell;
use spin::Mutex;
use x86_64::registers::rflags::RFlags;
use x86_64::structures::idt::InterruptStackFrame;
use x86_64::VirtAddr;

use crate::arch::x86_64::gdt;
use crate::arch::x86_64::serial;
use crate::ipc;
use crate::syscall;

global_asm!(include_str!("../arch/x86_64/syscall_asm.S"), options(att_syntax));
global_asm!(include_str!("../arch/x86_64/syscall64_asm.S"), options(att_syntax));
global_asm!(include_str!("../arch/x86_64/user_phase3.S"), options(att_syntax));

extern "C" {
    pub fn syscall_80_entry();
    pub fn syscall_linux_entry();
    fn user_phase3_init();
    fn user_phase3_ping();
}

extern "C" {
    static user_ipc_scratch: u8;
}

/// Layout must match push order in `syscall_asm.S` (rax at lowest address).
#[repr(C)]
pub struct SyscallFullFrame {
    pub rax: u64,
    pub rcx: u64,
    pub rdx: u64,
    pub rbx: u64,
    pub rbp: u64,
    pub rsi: u64,
    pub rdi: u64,
    pub r8: u64,
    pub r9: u64,
    pub r10: u64,
    pub r11: u64,
    pub r12: u64,
    pub r13: u64,
    pub r14: u64,
    pub r15: u64,
    pub rip: u64,
    pub cs: u64,
    pub rflags: u64,
    pub user_rsp: u64,
    pub user_ss: u64,
}

/// Layout must match push order in `syscall64_asm.S`.
#[repr(C)]
pub struct SyscallFastFrame {
    pub rax: u64,
    pub rdi: u64,
    pub rsi: u64,
    pub rdx: u64,
    pub r10: u64,
    pub r8: u64,
    pub r9: u64,
    pub rcx: u64,
    pub r11: u64,
    pub user_rsp: u64,
}

struct RecvWait {
    user: u8,
    port: usize,
    scratch: u64,
}

static CURRENT_USER: AtomicU8 = AtomicU8::new(0);

static USER_SAVE: [SyncUnsafeCell<MaybeUninit<SyscallFullFrame>>; 2] = [
    SyncUnsafeCell::new(MaybeUninit::uninit()),
    SyncUnsafeCell::new(MaybeUninit::uninit()),
];

static RECV_WAIT: Mutex<Option<RecvWait>> = Mutex::new(None);
static PENDING_RUN: Mutex<Option<u8>> = Mutex::new(None);

static mut INIT_STACK: [u8; 4096] = [0; 4096];
static mut PING_STACK: [u8; 4096] = [0; 4096];

fn validate_scratch(user: u8, ptr: u64) -> bool {
    let base = core::ptr::addr_of!(user_ipc_scratch) as u64;
    let expect = base + if user == 0 { 0 } else { 4096 };
    ptr == expect
}

unsafe fn swap_peers(f: *mut SyscallFullFrame) {
    let cur = CURRENT_USER.load(Ordering::Relaxed) as usize;
    let nxt = 1 - cur;
    let dst_cur = (*USER_SAVE[cur].get()).as_mut_ptr();
    core::ptr::copy_nonoverlapping(f, dst_cur, 1);
    let src_nxt = (*USER_SAVE[nxt].get()).as_ptr();
    core::ptr::copy_nonoverlapping(src_nxt, f, 1);
    CURRENT_USER.store(nxt as u8, Ordering::Relaxed);
}

unsafe fn apply_pending_user(dst_user: usize, f: *mut SyscallFullFrame) {
    let src = (*USER_SAVE[dst_user].get()).as_ptr();
    core::ptr::copy_nonoverlapping(src, f, 1);
    CURRENT_USER.store(dst_user as u8, Ordering::Relaxed);
}

/// Called from `ipc::send` after the mailbox is updated. Wakes a blocked `SYSCALL_RECV` waiter.
pub fn notify_after_send(port: usize) {
    let mut g = RECV_WAIT.lock();
    if let Some(w) = g.take() {
        if w.port == port {
            if let Some(m) = ipc::recv_try(port) {
                unsafe {
                    (w.scratch as *mut Message).write(m);
                    (*USER_SAVE[w.user as usize].get()).assume_init_mut().rax = 1;
                }
                *PENDING_RUN.lock() = Some(w.user);
            } else {
                *g = Some(w);
            }
        } else {
            *g = Some(w);
        }
    }
}

#[no_mangle]
pub extern "C" fn handle_syscall_from_asm(frame_ptr: *mut SyscallFullFrame) {
    let f = unsafe { &mut *frame_ptr };
    let nr = f.rax;

    if syscall::linux_compat_mode() {
        syscall::set_user_syscall_context(true);
        unsafe {
            f.rax = syscall::linux_x86_64::dispatch(nr, f.rdi, f.rsi, f.rdx, f.r10, f.r8, f.r9);
        }
        syscall::set_user_syscall_context(false);
        if let Some(next) = crate::proc::exec::take_exec_transition() {
            f.rip = next.rip;
            f.user_rsp = next.user_rsp;
            f.rax = 0;
        }
        return;
    }

    let cur = CURRENT_USER.load(Ordering::Relaxed);

    match nr {
        abi::SYSCALL_WRITE => {
            serial::print(format_args!("{}", f.rdi as u8 as char));
            f.rax = 0;
        }
        abi::SYSCALL_YIELD => {
            x86_64::instructions::interrupts::without_interrupts(|| unsafe {
                crate::task::scheduler_mut().yield_coop();
            });
            f.rax = 0;
        }
        abi::SYSCALL_SEND => {
            let port = f.rdi as usize;
            let msg = Message {
                a: f.rsi,
                b: f.rdx,
                c: 0,
                d: 0,
            };
            ipc::send(port, msg);
            f.rax = 0;
        }
        abi::SYSCALL_RECV => {
            let port = f.rdi as usize;
            let scratch = f.rsi;
            if !validate_scratch(cur, scratch) {
                f.rax = u64::MAX;
                return;
            }
            loop {
                if let Some(m) = ipc::recv_try(port) {
                    unsafe {
                        (scratch as *mut Message).write(m);
                    }
                    f.rax = 1;
                    return;
                }
                {
                    let mut w = RECV_WAIT.lock();
                    *w = Some(RecvWait {
                        user: cur,
                        port,
                        scratch,
                    });
                }
                unsafe {
                    swap_peers(frame_ptr);
                }
                return;
            }
        }
        abi::SYSCALL_EXIT => {
            crate::serial_println!("user{}: SYSCALL_EXIT", cur);
            loop {
                x86_64::instructions::hlt();
            }
        }
        abi::SYSCALL_YIELD_PEER => {
            if let Some(u) = PENDING_RUN.lock().take() {
                unsafe {
                    apply_pending_user(u as usize, frame_ptr);
                }
                return;
            }
            unsafe {
                swap_peers(frame_ptr);
            }
        }
        abi::SYSCALL_IRQ_ACK => {
            f.rax = 0;
        }
        _ => {
            serial::print(format_args!("[syscall] unknown {}\n", nr));
            f.rax = u64::MAX;
        }
    }
}

#[no_mangle]
pub extern "C" fn handle_linux_syscall_from_syscall(frame_ptr: *mut SyscallFastFrame) {
    let f = unsafe { &mut *frame_ptr };
    syscall::set_user_syscall_context(true);
    unsafe {
        f.rax = syscall::linux_x86_64::dispatch(f.rax, f.rdi, f.rsi, f.rdx, f.r10, f.r8, f.r9);
    }
    syscall::set_user_syscall_context(false);
    if let Some(next) = crate::proc::exec::take_exec_transition() {
        f.rcx = next.rip;
        f.user_rsp = next.user_rsp;
    }
}

fn seed_user(idx: usize, rip: u64, rsp_top: u64) {
    let fr = SyscallFullFrame {
        rax: 0,
        rcx: 0,
        rdx: 0,
        rbx: 0,
        rbp: 0,
        rsi: 0,
        rdi: 0,
        r8: 0,
        r9: 0,
        r10: 0,
        r11: 0,
        r12: 0,
        r13: 0,
        r14: 0,
        r15: 0,
        rip,
        cs: gdt::user_code_selector().0 as u64,
        rflags: 0x2,
        user_rsp: rsp_top,
        user_ss: gdt::user_data_selector().0 as u64,
    };
    unsafe {
        (*USER_SAVE[idx].get()).write(fr);
    }
}

/// Bootstrap two ring-3 tasks and `iretq` into init (user 0).
pub unsafe fn start_phase3_multitask() -> ! {
    let init_rip = user_phase3_init as *const () as u64;
    let ping_rip = user_phase3_ping as *const () as u64;
    let init_top = core::ptr::addr_of_mut!(INIT_STACK).cast::<u8>().add(4096) as u64;
    let ping_top = core::ptr::addr_of_mut!(PING_STACK).cast::<u8>().add(4096) as u64;

    seed_user(0, init_rip, init_top);
    seed_user(1, ping_rip, ping_top);
    CURRENT_USER.store(0, Ordering::Relaxed);

    ipc::send(
        0,
        Message {
            a: 0,
            b: 0,
            c: 0,
            d: 0,
        },
    );

    crate::serial_println!("phase3: entering ring-3 init (expect I then P on serial)");

    let s = (*USER_SAVE[0].get()).assume_init_ref();
    use x86_64::structures::gdt::SegmentSelector;
    let frame = InterruptStackFrame::new(
        VirtAddr::new(s.rip),
        SegmentSelector(s.cs as u16),
        RFlags::from_bits_truncate(s.rflags),
        VirtAddr::new(s.user_rsp),
        SegmentSelector(s.user_ss as u16),
    );
    frame.iretq();
}
