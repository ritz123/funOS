//! Round-robin kernel threads with stack switching (cooperative + timer preempt).
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::arch::asm;
use core::cell::SyncUnsafeCell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TaskId(pub usize);

#[allow(dead_code)]
pub struct Task {
    pub id: TaskId,
    pub name: &'static str,
    /// CR3 for a private address space; `0` means shared kernel page tables (Phase 2 default).
    pub cr3: u64,
    stack: [u8; 4096],
    /// Saved kernel RSP while this task is not running.
    pub rsp: u64,
    pub entry: fn() -> !,
}

impl Task {
    pub fn new(id: usize, name: &'static str, entry: fn() -> !) -> Self {
        let mut t = Task {
            id: TaskId(id),
            name,
            cr3: 0,
            stack: [0; 4096],
            rsp: 0,
            entry,
        };
        let top = t.stack.as_ptr() as u64 + 4096;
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
    #[allow(dead_code)]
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

    #[allow(dead_code)]
    pub fn enable_preemption(&mut self) {
        self.preempt_enabled = true;
    }

    /// Enter first task (never returns).
    pub unsafe fn run_first(&mut self, index: usize) -> ! {
        self.current = index;
        let rsp = self.tasks[index].rsp;
        asm!("mov rsp, {sp}", "ret", sp = in(reg) rsp, options(noreturn));
    }

    pub fn yield_coop(&mut self) {
        if self.tasks.len() < 2 {
            return;
        }
        let from = self.current;
        let to = (from + 1) % self.tasks.len();
        self.current = to;
        unsafe {
            let base = self.tasks.as_mut_ptr();
            let old = &mut (*base.add(from)).rsp;
            let new = &(*base.add(to)).rsp;
            switch_inner(old, new);
        }
    }

    #[allow(dead_code)]
    pub fn tick(&mut self) {
        if !self.preempt_enabled || self.tasks.len() < 2 {
            return;
        }
        self.yield_coop();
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
