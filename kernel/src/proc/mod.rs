//! Early process model scaffolding for Linux-compat bring-up.
use core::cell::SyncUnsafeCell;
use core::sync::atomic::{AtomicU32, Ordering};

pub mod exec;

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessState {
    Ready,
    Running,
    Zombie,
}

#[derive(Clone, Copy, Debug)]
pub struct Process {
    pub pid: u32,
    pub ppid: u32,
    pub name: &'static str,
    pub cr3: u64,
    pub state: ProcessState,
    pub exit_status: i32,
}

const MAX_PROCS: usize = 64;

pub struct ProcessTable {
    next_pid: u32,
    entries: [Option<Process>; MAX_PROCS],
}

impl ProcessTable {
    pub const fn new() -> Self {
        Self {
            next_pid: 1,
            entries: [None; MAX_PROCS],
        }
    }

    fn alloc_pid(&mut self) -> u32 {
        let pid = self.next_pid;
        self.next_pid = self.next_pid.saturating_add(1);
        pid
    }

    pub fn spawn_kernel_bootstrap(&mut self, name: &'static str) -> Option<u32> {
        let mut free_idx = None;
        for i in 0..self.entries.len() {
            if self.entries[i].is_none() {
                free_idx = Some(i);
                break;
            }
        }
        if let Some(i) = free_idx {
            let pid = self.alloc_pid();
            self.entries[i] = Some(Process {
                pid,
                ppid: 0,
                name,
                cr3: 0,
                state: ProcessState::Running,
                exit_status: 0,
            });
            Some(pid)
        } else {
            None
        }
    }

    pub fn spawn_fake_child(&mut self, ppid: u32, name: &'static str) -> Option<u32> {
        let mut free_idx = None;
        for i in 0..self.entries.len() {
            if self.entries[i].is_none() {
                free_idx = Some(i);
                break;
            }
        }
        if let Some(i) = free_idx {
            let pid = self.alloc_pid();
            self.entries[i] = Some(Process {
                pid,
                ppid,
                name,
                cr3: 0,
                state: ProcessState::Zombie,
                // Wait status encoding: exited(0)
                exit_status: 0,
            });
            Some(pid)
        } else {
            None
        }
    }

    pub fn reap_child(&mut self, ppid: u32, wait_pid: i32) -> Option<(u32, i32)> {
        for i in 0..self.entries.len() {
            if let Some(p) = self.entries[i] {
                if p.ppid != ppid || p.state != ProcessState::Zombie {
                    continue;
                }
                if wait_pid != -1 && p.pid as i32 != wait_pid {
                    continue;
                }
                let out = (p.pid, p.exit_status);
                self.entries[i] = None;
                return Some(out);
            }
        }
        None
    }

    pub fn find(&self, pid: u32) -> Option<Process> {
        for entry in self.entries {
            if let Some(p) = entry {
                if p.pid == pid {
                    return Some(p);
                }
            }
        }
        None
    }
}

pub static PROCESS_TABLE: SyncUnsafeCell<ProcessTable> = SyncUnsafeCell::new(ProcessTable::new());
static CURRENT_PID: AtomicU32 = AtomicU32::new(0);

pub fn init_bootstrap() -> u32 {
    unsafe {
        let t = &mut *PROCESS_TABLE.get();
        let pid = t.spawn_kernel_bootstrap("kinit").unwrap_or(0);
        CURRENT_PID.store(pid, Ordering::SeqCst);
        pid
    }
}

pub fn get(pid: u32) -> Option<Process> {
    unsafe { (&*PROCESS_TABLE.get()).find(pid) }
}

pub fn current_pid() -> u32 {
    CURRENT_PID.load(Ordering::SeqCst)
}

pub fn spawn_fake_child(name: &'static str) -> Option<u32> {
    let ppid = current_pid();
    unsafe { (&mut *PROCESS_TABLE.get()).spawn_fake_child(ppid, name) }
}

pub fn reap_child(wait_pid: i32) -> Option<(u32, i32)> {
    let ppid = current_pid();
    unsafe { (&mut *PROCESS_TABLE.get()).reap_child(ppid, wait_pid) }
}

#[allow(dead_code)]
pub fn set_current_pid(pid: u32) {
    CURRENT_PID.store(pid, Ordering::SeqCst);
}
