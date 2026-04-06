//! Round-robin kernel threads with stack switching (cooperative + timer preempt).
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::arch::asm;
use core::cell::SyncUnsafeCell;
use core::sync::atomic::{AtomicUsize, Ordering};

use x86_64::registers::rflags::RFlags;
use x86_64::structures::gdt::SegmentSelector;
use x86_64::structures::idt::InterruptStackFrame;
use x86_64::VirtAddr;

const TASK_STACK_SIZE: usize = 16 * 1024;

#[repr(align(16))]
struct TaskStack([u8; TASK_STACK_SIZE]);

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct TaskId(pub usize);

/// Minimal copy of the CPU interrupt return frame (for timer preemption).
#[derive(Clone, Copy)]
pub struct SavedIrqFrame {
    rip: u64,
    cs: u64,
    rflags: u64,
    rsp: u64,
    ss: u64,
}

impl SavedIrqFrame {
    pub fn from_isf(f: &InterruptStackFrame) -> Self {
        Self {
            rip: f.instruction_pointer.as_u64(),
            cs: u64::from(f.code_segment.0),
            rflags: f.cpu_flags.bits(),
            rsp: f.stack_pointer.as_u64(),
            ss: u64::from(f.stack_segment.0),
        }
    }

    pub fn write_into(self, frame: &mut InterruptStackFrame) {
        unsafe {
            let mut v = frame.as_mut();
            let mut val = v.read();
            val.instruction_pointer = VirtAddr::new(self.rip);
            val.code_segment = SegmentSelector(self.cs as u16);
            val.cpu_flags = RFlags::from_bits_truncate(self.rflags);
            val.stack_pointer = VirtAddr::new(self.rsp);
            val.stack_segment = SegmentSelector(self.ss as u16);
            v.write(val);
        }
    }
}

fn fabricate_for_coop_task(task: &Task) -> SavedIrqFrame {
    use crate::arch::x86_64::gdt;
    // `Task::new` seeds stack as if `switch_inner` will restore 6 callee-saved regs then `ret`
    // into `entry`. For first timer-based dispatch we `iretq` straight to `entry`, so we must
    // provide the post-switch RSP (`task.rsp + 7 * 8`), not the raw saved-switch pointer.
    let entry_rsp = task.rsp + (7 * core::mem::size_of::<u64>() as u64);
    SavedIrqFrame {
        rip: task.entry as usize as u64,
        cs: u64::from(gdt::kernel_code_selector().0),
        rflags: RFlags::INTERRUPT_FLAG.bits() | 0x2,
        rsp: entry_rsp,
        ss: u64::from(gdt::kernel_data_selector().0),
    }
}

#[allow(dead_code)]
pub struct Task {
    pub id: TaskId,
    pub name: &'static str,
    /// CR3 for a private address space; `0` means shared kernel page tables (Phase 2 default).
    pub cr3: u64,
    // Debug builds plus interrupt/preemption paths can use sizable stack frames.
    // Keep per-task stacks comfortably larger than one page to avoid corruption.
    stack: TaskStack,
    /// Saved kernel RSP while this task is not running (cooperative path).
    pub rsp: u64,
    pub entry: fn() -> !,
    /// Filled when this task is preempted by the timer IRQ; `None` until first timer slice.
    pub saved_irq: Option<SavedIrqFrame>,
}

impl Task {
    pub fn new(id: usize, name: &'static str, entry: fn() -> !) -> Self {
        let mut t = Task {
            id: TaskId(id),
            name,
            cr3: 0,
            stack: TaskStack([0; TASK_STACK_SIZE]),
            rsp: 0,
            entry,
            saved_irq: None,
        };
        let top = t.stack.0.as_ptr() as u64 + TASK_STACK_SIZE as u64;
        let mut sp = top as *mut u64;
        unsafe {
            /* ret pops entry; then switch_inner pops 6 callee-saved slots */
            sp = sp.offset(-1);
            sp.write(entry as usize as u64);
            for _ in 0..6 {
                sp = sp.offset(-1);
                sp.write(0);
            }
            t.rsp = sp as u64;
        }
        t
    }
}

pub struct Scheduler {
    tasks: Vec<Box<Task>>,
    pub current: usize,
    pub preempt_enabled: bool,
}

impl Scheduler {
    pub fn new() -> Self {
        Self {
            tasks: Vec::new(),
            current: 0,
            preempt_enabled: false,
        }
    }

    pub fn add(&mut self, task: Task) {
        self.tasks.push(Box::new(task));
    }

    pub fn enable_preemption_if(&mut self, on: bool) {
        self.preempt_enabled = on;
    }

    /// Enter first task (never returns).
    pub unsafe fn run_first(&mut self, index: usize) -> ! {
        self.current = index;
        // `Task::new` seeds stacks for `switch_inner` (`pop r15..rbp; ret`).
        // `run_first` executes only `ret`, so skip those 6 callee-saved slots.
        let rsp = self.tasks[index].rsp + (6 * core::mem::size_of::<u64>() as u64);
        asm!("mov rsp, {sp}", "ret", sp = in(reg) rsp, options(noreturn));
    }

    pub fn yield_coop(&mut self) {
        if self.tasks.len() < 2 {
            return;
        }

        // Timer-preemptive mode switches tasks by rewriting the IRQ return frame (`iretq` path).
        // Mixing that with cooperative `switch_inner` stack handoffs corrupts per-task context.
        if self.preempt_enabled {
            return;
        }
        x86_64::instructions::interrupts::without_interrupts(|| {
            let from = self.current;
            let to = (from + 1) % self.tasks.len();
            self.current = to;
            unsafe {
                let base = self.tasks.as_mut_ptr();
                let old = &mut (*base.add(from)).rsp;
                let new = &(*base.add(to)).rsp;
                switch_inner(old, new);
            }
        });
    }

}

pub static SCHEDULER: SyncUnsafeCell<Option<Scheduler>> = SyncUnsafeCell::new(None);

pub unsafe fn scheduler_mut() -> &'static mut Scheduler {
    (&mut *SCHEDULER.get()).as_mut().expect("scheduler")
}

pub fn yield_coop() {
    unsafe {
        scheduler_mut().yield_coop();
    }
}

/// Timer IRQ: save current frame, round-robin, overwrite stack frame for `iretq`.
///
/// # Safety
/// Only safe when the interrupted context is a kernel task from this scheduler (not syscall path).
pub unsafe fn timer_tick_preempt(stack_frame: &mut InterruptStackFrame) {
    use crate::irq::KERNEL_PREEMPT_SCHED_ACTIVE;

    if !KERNEL_PREEMPT_SCHED_ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let sched = match (&mut *SCHEDULER.get()).as_mut() {
        Some(s) => s,
        None => return,
    };
    if !sched.preempt_enabled || sched.tasks.len() < 2 {
        return;
    }

    static PREEMPT_TICK: AtomicUsize = AtomicUsize::new(0);
    if PREEMPT_TICK.fetch_add(1, Ordering::Relaxed) % 4 != 0 {
        return;
    }

    let cur = sched.current;
    let n = sched.tasks.len();
    let next = (cur + 1) % n;
    let base = sched.tasks.as_mut_ptr();

    (*base.add(cur)).saved_irq = Some(SavedIrqFrame::from_isf(stack_frame));
    sched.current = next;

    let next_saved = (*base.add(next)).saved_irq;
    match next_saved {
        Some(saved) => saved.write_into(stack_frame),
        None => fabricate_for_coop_task(&*base.add(next)).write_into(stack_frame),
    }
}

/// Save current RSP into `old_rsp`, load `new_rsp`, restore callee-saved, `ret`.
unsafe fn switch_inner(old_rsp: &mut u64, new_rsp: &u64) {
    asm!(
        "push rbp",
        "push rbx",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "mov rax, rsp",
        "mov [rdi], rax",
        "mov rsp, [rsi]",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbx",
        "pop rbp",
        "ret",
        in("rdi") old_rsp as *mut u64,
        in("rsi") new_rsp as *const u64,
        clobber_abi("sysv64"),
    );
}
