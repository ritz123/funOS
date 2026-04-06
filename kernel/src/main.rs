//! Microkernel-style demo kernel: Multiboot2, serial, GDT/IDT/TSS, bitmap frames, heap,
//! cooperative tasks + IPC, `int 0x80` syscalls, ring-3 user snippet, PIT/PIC timer IRQs.
#![no_std]
#![no_main]
#![feature(abi_x86_interrupt)]
#![feature(alloc_error_handler)]
#![feature(sync_unsafe_cell)]
extern crate alloc;

use abi::{Message, MULTIBOOT2_MAGIC};
use core::arch::global_asm;
use core::panic::PanicInfo;
use x86_64::instructions::interrupts;

mod arch;
mod elf;
mod fs;
mod ipc;
mod irq;
mod mm;
mod proc;
mod shell;
mod syscall;
mod task;
mod timer;
mod user;

/// Legacy single-user ring-3 smoke test (`user_entry` prints `U`).
const RUN_USER_DEMO: bool = false;

/// Phase 3: two ring-3 tasks (init + ping) exchange IPC via syscalls (`int 0x80`).
const RUN_PHASE3_USERS: bool = false;

/// Phase 4: cooperative kernel tasks A/B plus timer server C, timer IRQ → port 2, preemptive RR.
const RUN_KERNEL_PREEMPT_DEMO: bool = true;
/// Boot into the interactive serial shell instead of the scheduler demo.
const RUN_INTERACTIVE_SHELL: bool = false;
/// Boot directly into a BusyBox-style userspace shell loop.
const RUN_BUSYBOX_COMPAT_SHELL: bool = true;

global_asm!(include_str!("arch/x86_64/boot.S"), options(att_syntax));

#[alloc_error_handler]
fn alloc_error(_layout: core::alloc::Layout) -> ! {
    loop {
        x86_64::instructions::hlt();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    serial_println!("kernel panic: {}", info);
    loop {
        x86_64::instructions::hlt();
    }
}

#[no_mangle]
pub extern "C" fn kernel_main(multiboot_magic: u32, _multiboot_info: u32) -> ! {
    arch::x86_64::serial::init();
    serial_println!("microkernel demo: boot (Multiboot2 handoff)");

    if multiboot_magic != MULTIBOOT2_MAGIC {
        serial_println!("non-Multiboot2 magic {:#x}, continuing anyway", multiboot_magic);
    }

    /* Frame allocator without walking the MBI tag list here: `multiboot2::TagIter::new` asserts
     * 8-byte alignment of the MBI payload; some GRUB builds violate that while the CPU is still
     * in the boot environment. A conservative RAM window matches our 512 MiB bitmap. */
    let mut frames = mm::BitmapFrameAllocator::new();
    frames.init_for_boot();
    unsafe {
        extern "C" {
            static kernel_image_end: u8;
        }
        let k_end = core::ptr::addr_of!(kernel_image_end) as u64;
        frames.reserve_physical_range(0x100000, k_end);
        *mm::FRAMES.get() = Some(frames);
    }
    mm::init_heap();
    serial_println!("mm: heap + physical bitmap + kernel image reserved");

    unsafe {
        let f = (*mm::FRAMES.get()).as_mut().unwrap();
        mm::map_probe_page(f).expect("Phase 2: map_probe_page");
        let (wrote, readback) = mm::probe_mapped_page();
        assert_eq!(
            wrote, readback,
            "mapped page at PROBE_VIRT must read back written value"
        );
        serial_println!(
            "mm: Phase 2 paging OK — 4K @ {:#x} probe {:#x}",
            mm::PROBE_VIRT,
            readback
        );
    }

    arch::x86_64::gdt::init();
    unsafe {
        arch::x86_64::idt::init();
        syscall::init_syscall_instruction_path();
    }
    serial_println!("cpu: GDT + IDT loaded + syscall/sysret path");

    /* Timer / PIC: show IRQs before cooperative multitasking. */
    unsafe {
        arch::x86_64::pic::init(0x20, 0x28);
        arch::x86_64::pic::mask_line(0, false);
        for i in 1u8..16 {
            arch::x86_64::pic::mask_line(i, true);
        }
        arch::x86_64::pit::init_frequency(100);
    }
    interrupts::enable();
    let t0 = timer::ticks();
    for _ in 0..500_000 {
        x86_64::instructions::nop();
    }
    let t1 = timer::ticks();
    serial_println!("irq: PIT ticks (approx 100 Hz) delta ~{}", t1.saturating_sub(t0));
    interrupts::disable();

    fs::fd::init_bootstrap();
    if let Some(initrd) = unsafe { first_multiboot_module(_multiboot_info) } {
        match fs::mount_initramfs(initrd) {
            Ok(n) => serial_println!("initramfs: mounted, installed {} known files", n),
            Err(e) => serial_println!("initramfs: parse error: {}", e),
        }
    } else {
        serial_println!("initramfs: no multiboot module found");
    }
    let init_pid = proc::init_bootstrap();
    serial_println!("proc: bootstrap process initialized pid={}", init_pid);

    if RUN_BUSYBOX_COMPAT_SHELL {
        serial_println!("running linux-compat syscall selftest...");
        syscall::set_linux_compat_mode(true);
        syscall::linux_x86_64::selftest();
        busybox_compat_shell();
    }

    if RUN_INTERACTIVE_SHELL {
        interrupts::enable();
        shell::run();
    }

    if RUN_USER_DEMO {
        user_demo();
    }

    if RUN_PHASE3_USERS {
        unsafe {
            syscall::start_phase3_multitask();
        }
    }

    /* Cooperative kernel tasks + IPC (ring 0) + timer IRQ → port 2 + optional preempt */
    ipc::send(
        0,
        Message {
            a: 1,
            b: 0,
            c: 0,
            d: 0,
        },
    );

    unsafe {
        let sched_slot = task::SCHEDULER.get();
        *sched_slot = Some(task::Scheduler::new());
        let s = (*sched_slot).as_mut().unwrap();
        s.add(task::Task::new(0, "A", task_a));
        s.add(task::Task::new(1, "B", task_b));
        s.add(task::Task::new(2, "T", task_timer));
        s.enable_preemption_if(RUN_KERNEL_PREEMPT_DEMO);
        serial_println!(
            "sched: A/B + timer task (port {}), timer_preempt={}",
            irq::TIMER_NOTIFY_PORT,
            s.preempt_enabled
        );
        irq::KERNEL_PREEMPT_SCHED_ACTIVE.store(true, core::sync::atomic::Ordering::SeqCst);
        interrupts::enable();
        s.run_first(0);
    }
}

unsafe fn first_multiboot_module(mbi_ptr: u32) -> Option<&'static [u8]> {
    if mbi_ptr == 0 {
        return None;
    }
    let base = mbi_ptr as usize;
    let total_size = *(base as *const u32) as usize;
    if total_size < 16 {
        return None;
    }
    let mut off = 8usize;
    while off + 8 <= total_size {
        let tag = base + off;
        let typ = *(tag as *const u32);
        let size = *((tag + 4) as *const u32) as usize;
        if size < 8 || off + size > total_size {
            break;
        }
        if typ == 3 && size >= 16 {
            let mod_start = *((tag + 8) as *const u32) as usize;
            let mod_end = *((tag + 12) as *const u32) as usize;
            if mod_end > mod_start {
                let len = mod_end - mod_start;
                return Some(core::slice::from_raw_parts(mod_start as *const u8, len));
            }
        }
        if typ == 0 {
            break;
        }
        off = (off + size + 7) & !7;
    }
    None
}

fn busybox_compat_shell() -> ! {
    serial_println!("boot: entering BusyBox-compatible userspace shell");
    unsafe {
        mm::allow_user_access_for_identity_2m(user::linux_busybox_sh_entry as *const () as u64)
            .expect("allow user exec on low identity mapping");
    }
    static mut USER_STACK: [u8; 8192] = [0; 8192];
    let top = unsafe {
        core::ptr::addr_of!(USER_STACK)
            .cast::<u8>()
            .add(8192) as u64
    };
    unsafe {
        syscall::enter_user_mode(user::linux_busybox_sh_entry as *const () as u64, top);
    }
    loop {
        x86_64::instructions::hlt();
    }
}

fn task_a() -> ! {
    loop {
        let _ = ipc::recv(1);
        serial_print!("A");
        ipc::send(
            0,
            Message {
                a: 2,
                b: 0,
                c: 0,
                d: 0,
            },
        );
        task::yield_coop();
    }
}

fn task_b() -> ! {
    loop {
        let _ = ipc::recv(0);
        serial_print!("B");
        ipc::send(
            1,
            Message {
                a: 3,
                b: 0,
                c: 0,
                d: 0,
            },
        );
        task::yield_coop();
    }
}

/// Consumes timer ticks delivered on [`irq::TIMER_NOTIFY_PORT`] (IRQ → IPC).
fn task_timer() -> ! {
    loop {
        let m = ipc::recv(irq::TIMER_NOTIFY_PORT);
        if m.a != 0 && m.a % 10 == 0 {
            serial_print!(".");
        }
        task::yield_coop();
    }
}

/* After cooperative demo we never reach here without changing boot flow;
 * second-stage `user_demo` is linked for future use. */
#[allow(dead_code)]
fn user_demo() -> ! {
    serial_println!("user: entering ring 3 (prints 'U' via syscall)");
    static mut USER_STACK: [u8; 4096] = [0; 4096];
    let top = unsafe {
        core::ptr::addr_of!(USER_STACK)
            .cast::<u8>()
            .add(4096) as u64
    };
    unsafe {
        syscall::enter_user_mode(user::user_entry as *const () as u64, top);
    }
    loop {
        x86_64::instructions::hlt();
    }
}
