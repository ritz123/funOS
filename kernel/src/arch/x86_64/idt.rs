//! IDT: exceptions, hardware IRQ 0 (0x20), syscall `int 0x80`.
use core::sync::atomic::{AtomicUsize, Ordering};
use x86_64::structures::idt::{InterruptDescriptorTable, InterruptStackFrame, PageFaultErrorCode};
use x86_64::{PrivilegeLevel, VirtAddr};

use crate::arch::x86_64::pic;
use crate::syscall;

pub static TIMER_TICKS: AtomicUsize = AtomicUsize::new(0);

static mut IDT: InterruptDescriptorTable = InterruptDescriptorTable::new();

pub unsafe fn init() {
    let idt = &mut *core::ptr::addr_of_mut!(IDT);
    idt.divide_error.set_handler_fn(divide_error_handler);
    idt.general_protection_fault
        .set_handler_fn(general_protection_fault_handler);
    idt.page_fault.set_handler_fn(page_fault_handler);
    idt.double_fault
        .set_handler_fn(double_fault_handler)
        .set_stack_index(crate::arch::x86_64::gdt::IST_DF_INDEX);
    idt.breakpoint.set_handler_fn(breakpoint_handler);

    idt[0x20]
        .set_handler_fn(timer_irq_handler)
        .set_stack_index(crate::arch::x86_64::gdt::IST_TIMER_INDEX);
    unsafe {
        idt[0x80]
            .set_handler_addr(VirtAddr::new(syscall::syscall_80_entry as *const () as u64))
            .set_privilege_level(PrivilegeLevel::Ring3);
    }

    idt.load();
}

extern "x86-interrupt" fn divide_error_handler(frame: InterruptStackFrame) {
    crate::serial_println!("EXCEPTION: #DE divide error\n{:#?}", frame);
    loop {
        x86_64::instructions::hlt();
    }
}

extern "x86-interrupt" fn general_protection_fault_handler(
    frame: InterruptStackFrame,
    error: u64,
) {
    crate::serial_println!(
        "EXCEPTION: #GP general protection fault error={:#x}\n{:#?}",
        error,
        frame
    );
    loop {
        x86_64::instructions::hlt();
    }
}

extern "x86-interrupt" fn page_fault_handler(
    frame: InterruptStackFrame,
    code: PageFaultErrorCode,
) {
    let addr = x86_64::registers::control::Cr2::read_raw();
    crate::serial_println!(
        "EXCEPTION: #PF accessed={:#x} code={:?}\n{:#?}",
        addr,
        code,
        frame
    );
    loop {
        x86_64::instructions::hlt();
    }
}

extern "x86-interrupt" fn double_fault_handler(
    frame: InterruptStackFrame,
    error: u64,
) -> ! {
    crate::serial_println!("EXCEPTION: #DF double fault err={:#x}\n{:#?}", error, frame);
    loop {
        x86_64::instructions::hlt();
    }
}

extern "x86-interrupt" fn breakpoint_handler(frame: InterruptStackFrame) {
    crate::serial_println!("EXCEPTION: #BP breakpoint\n{:#?}", frame);
}

extern "x86-interrupt" fn timer_irq_handler(mut stack_frame: InterruptStackFrame) {
    TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
    pic::end_of_interrupt(0);
    crate::irq::deliver_timer_tick_ipc();
    unsafe {
        crate::task::timer_tick_preempt(&mut stack_frame);
    }
}

