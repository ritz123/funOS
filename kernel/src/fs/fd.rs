//! Very small FD model for early Linux-compat syscall bring-up.
use core::cell::SyncUnsafeCell;

use super::vfs;

pub const STDIN_FD: u64 = 0;
pub const STDOUT_FD: u64 = 1;
pub const STDERR_FD: u64 = 2;
pub const MAX_FD: usize = 64;
const MAX_PIPES: usize = 16;
const PIPE_BUF_CAP: usize = 512;

pub const FD_CLOEXEC: u32 = 1;
pub const O_RDONLY: u32 = 0;
pub const O_WRONLY: u32 = 1;
pub const O_NONBLOCK: u32 = 0x800;
pub const POLLIN: u16 = 0x0001;
pub const POLLOUT: u16 = 0x0004;
pub const POLLERR: u16 = 0x0008;
pub const POLLHUP: u16 = 0x0010;
pub const POLLNVAL: u16 = 0x0020;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FdKind {
    Stdin,
    Stdout,
    Stderr,
    DevConsole,
    DevTty,
    DevNull,
    DevZero,
    File(vfs::NodeId),
    Dir(vfs::NodeId),
    PipeRead(u8),
    PipeWrite(u8),
    Unused,
}

#[derive(Clone, Copy, Debug)]
struct FdEntry {
    kind: FdKind,
    offset: usize,
    fd_flags: u32,
    status_flags: u32,
}

#[derive(Clone, Copy, Debug)]
struct Pipe {
    used: bool,
    buf: [u8; PIPE_BUF_CAP],
    rd: usize,
    wr: usize,
    len: usize,
    readers: u16,
    writers: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct FdTable {
    fds: [FdEntry; MAX_FD],
    pipes: [Pipe; MAX_PIPES],
}

impl FdTable {
    pub const fn new() -> Self {
        let mut fds = [FdEntry {
            kind: FdKind::Unused,
            offset: 0,
            fd_flags: 0,
            status_flags: 0,
        }; MAX_FD];
        fds[STDIN_FD as usize].kind = FdKind::Stdin;
        fds[STDIN_FD as usize].status_flags = O_RDONLY;
        fds[STDOUT_FD as usize].kind = FdKind::Stdout;
        fds[STDOUT_FD as usize].status_flags = O_WRONLY;
        fds[STDERR_FD as usize].kind = FdKind::Stderr;
        fds[STDERR_FD as usize].status_flags = O_WRONLY;
        let pipes = [Pipe {
            used: false,
            buf: [0; PIPE_BUF_CAP],
            rd: 0,
            wr: 0,
            len: 0,
            readers: 0,
            writers: 0,
        }; MAX_PIPES];
        Self { fds, pipes }
    }

    fn alloc_fd_from(&self, start: usize) -> Option<usize> {
        let mut i = start;
        while i < self.fds.len() {
            if self.fds[i].kind == FdKind::Unused {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn alloc_pipe_slot(&self) -> Option<usize> {
        let mut i = 0usize;
        while i < self.pipes.len() {
            if !self.pipes[i].used {
                return Some(i);
            }
            i += 1;
        }
        None
    }

    fn drop_fd_kind(&mut self, kind: FdKind) {
        match kind {
            FdKind::PipeRead(id) => {
                let p = &mut self.pipes[id as usize];
                if p.readers > 0 {
                    p.readers -= 1;
                }
                if p.readers == 0 && p.writers == 0 {
                    p.used = false;
                    p.len = 0;
                    p.rd = 0;
                    p.wr = 0;
                }
            }
            FdKind::PipeWrite(id) => {
                let p = &mut self.pipes[id as usize];
                if p.writers > 0 {
                    p.writers -= 1;
                }
                if p.readers == 0 && p.writers == 0 {
                    p.used = false;
                    p.len = 0;
                    p.rd = 0;
                    p.wr = 0;
                }
            }
            _ => {}
        }
    }

    fn install_fd(&mut self, idx: usize, kind: FdKind, offset: usize, fd_flags: u32, status_flags: u32) {
        self.fds[idx].kind = kind;
        self.fds[idx].offset = offset;
        self.fds[idx].fd_flags = fd_flags;
        self.fds[idx].status_flags = status_flags;
    }

    pub fn kind(&self, fd: u64) -> Option<FdKind> {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return None;
        }
        match self.fds[idx].kind {
            FdKind::Unused => None,
            k => Some(k),
        }
    }

    pub fn open_path(&mut self, path: &str) -> Option<u64> {
        let special = match path {
            "/dev/console" => Some(FdKind::DevConsole),
            "/dev/tty" => Some(FdKind::DevTty),
            "/dev/null" => Some(FdKind::DevNull),
            "/dev/zero" => Some(FdKind::DevZero),
            _ => None,
        };
        if let Some(kind) = special {
            let i = self.alloc_fd_from(STDERR_FD as usize + 1)?;
            let status = match kind {
                FdKind::DevNull => O_WRONLY,
                _ => O_RDONLY,
            };
            self.install_fd(i, kind, 0, 0, status);
            return Some(i as u64);
        }
        let node = vfs::lookup(path)?;
        let kind = match vfs::kind(node)? {
            vfs::NodeKind::File => FdKind::File(node),
            vfs::NodeKind::Dir => FdKind::Dir(node),
        };
        let i = self.alloc_fd_from(STDERR_FD as usize + 1)?;
        self.install_fd(i, kind, 0, 0, O_RDONLY);
        Some(i as u64)
    }

    pub fn read_file(&mut self, fd: u64, dst: *mut u8, count: usize) -> Option<usize> {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return None;
        }
        let FdKind::File(node) = self.fds[idx].kind else {
            return None;
        };
        let n = vfs::read_at(node, self.fds[idx].offset, dst, count);
        self.fds[idx].offset = self.fds[idx].offset.saturating_add(n);
        Some(n)
    }

    pub fn read_pipe(&mut self, fd: u64, dst: *mut u8, count: usize) -> Option<usize> {
        let idx = fd as usize;
        if idx >= self.fds.len() || count == 0 {
            return None;
        }
        let FdKind::PipeRead(pipe_id) = self.fds[idx].kind else {
            return None;
        };
        let p = &mut self.pipes[pipe_id as usize];
        if !p.used {
            return Some(0);
        }
        if p.len == 0 {
            return Some(0);
        }
        let mut n = 0usize;
        while n < count && p.len > 0 {
            unsafe {
                dst.add(n).write(p.buf[p.rd]);
            }
            p.rd = (p.rd + 1) % PIPE_BUF_CAP;
            p.len -= 1;
            n += 1;
        }
        Some(n)
    }

    pub fn write_pipe(&mut self, fd: u64, src: *const u8, count: usize) -> Option<usize> {
        let idx = fd as usize;
        if idx >= self.fds.len() || count == 0 {
            return None;
        }
        let FdKind::PipeWrite(pipe_id) = self.fds[idx].kind else {
            return None;
        };
        let p = &mut self.pipes[pipe_id as usize];
        if !p.used || p.readers == 0 {
            return Some(0);
        }
        let mut n = 0usize;
        while n < count && p.len < PIPE_BUF_CAP {
            let b = unsafe { src.add(n).read() };
            p.buf[p.wr] = b;
            p.wr = (p.wr + 1) % PIPE_BUF_CAP;
            p.len += 1;
            n += 1;
        }
        Some(n)
    }

    pub fn pipe(&mut self) -> Option<(u64, u64)> {
        let pipe_id = self.alloc_pipe_slot()?;
        let read_fd = self.alloc_fd_from(STDERR_FD as usize + 1)?;
        let write_fd = self.alloc_fd_from(read_fd + 1)?;
        self.pipes[pipe_id].used = true;
        self.pipes[pipe_id].len = 0;
        self.pipes[pipe_id].rd = 0;
        self.pipes[pipe_id].wr = 0;
        self.pipes[pipe_id].readers = 1;
        self.pipes[pipe_id].writers = 1;
        self.install_fd(read_fd, FdKind::PipeRead(pipe_id as u8), 0, 0, O_RDONLY);
        self.install_fd(write_fd, FdKind::PipeWrite(pipe_id as u8), 0, 0, O_WRONLY);
        Some((read_fd as u64, write_fd as u64))
    }

    pub fn dup(&mut self, oldfd: u64) -> Option<u64> {
        let old = oldfd as usize;
        if old >= self.fds.len() {
            return None;
        }
        let olde = self.fds[old];
        if olde.kind == FdKind::Unused {
            return None;
        }
        let new_idx = self.alloc_fd_from(0)?;
        if let FdKind::PipeRead(id) = olde.kind {
            self.pipes[id as usize].readers = self.pipes[id as usize].readers.saturating_add(1);
        } else if let FdKind::PipeWrite(id) = olde.kind {
            self.pipes[id as usize].writers = self.pipes[id as usize].writers.saturating_add(1);
        }
        self.install_fd(new_idx, olde.kind, olde.offset, olde.fd_flags, olde.status_flags);
        Some(new_idx as u64)
    }

    pub fn dup_to(&mut self, oldfd: u64, newfd: u64) -> Option<u64> {
        let old = oldfd as usize;
        let newi = newfd as usize;
        if old >= self.fds.len() || newi >= self.fds.len() {
            return None;
        }
        let olde = self.fds[old];
        if olde.kind == FdKind::Unused {
            return None;
        }
        if old == newi {
            return Some(newfd);
        }
        let _ = self.close(newfd);
        if let FdKind::PipeRead(id) = olde.kind {
            self.pipes[id as usize].readers = self.pipes[id as usize].readers.saturating_add(1);
        } else if let FdKind::PipeWrite(id) = olde.kind {
            self.pipes[id as usize].writers = self.pipes[id as usize].writers.saturating_add(1);
        }
        self.install_fd(newi, olde.kind, olde.offset, olde.fd_flags, olde.status_flags);
        Some(newfd)
    }

    pub fn get_fd_flags(&self, fd: u64) -> Option<u32> {
        let idx = fd as usize;
        if idx >= self.fds.len() || self.fds[idx].kind == FdKind::Unused {
            return None;
        }
        Some(self.fds[idx].fd_flags)
    }

    pub fn set_fd_flags(&mut self, fd: u64, flags: u32) -> bool {
        let idx = fd as usize;
        if idx >= self.fds.len() || self.fds[idx].kind == FdKind::Unused {
            return false;
        }
        self.fds[idx].fd_flags = flags;
        true
    }

    pub fn get_status_flags(&self, fd: u64) -> Option<u32> {
        let idx = fd as usize;
        if idx >= self.fds.len() || self.fds[idx].kind == FdKind::Unused {
            return None;
        }
        Some(self.fds[idx].status_flags)
    }

    pub fn set_status_flags(&mut self, fd: u64, flags: u32) -> bool {
        let idx = fd as usize;
        if idx >= self.fds.len() || self.fds[idx].kind == FdKind::Unused {
            return false;
        }
        self.fds[idx].status_flags = flags;
        true
    }

    pub fn dir_node(&self, fd: u64) -> Option<vfs::NodeId> {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return None;
        }
        if let FdKind::Dir(node) = self.fds[idx].kind {
            Some(node)
        } else {
            None
        }
    }

    pub fn file_node(&self, fd: u64) -> Option<vfs::NodeId> {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return None;
        }
        match self.fds[idx].kind {
            FdKind::File(node) | FdKind::Dir(node) => Some(node),
            _ => None,
        }
    }

    pub fn offset(&self, fd: u64) -> Option<usize> {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return None;
        }
        if self.fds[idx].kind == FdKind::Unused {
            return None;
        }
        Some(self.fds[idx].offset)
    }

    pub fn set_offset(&mut self, fd: u64, off: usize) -> bool {
        let idx = fd as usize;
        if idx >= self.fds.len() || self.fds[idx].kind == FdKind::Unused {
            return false;
        }
        self.fds[idx].offset = off;
        true
    }

    pub fn close(&mut self, fd: u64) -> bool {
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return false;
        }
        if idx <= STDERR_FD as usize {
            // Keep stdio fixed for now.
            return true;
        }
        if self.fds[idx].kind == FdKind::Unused {
            return false;
        }
        let old = self.fds[idx].kind;
        self.drop_fd_kind(old);
        self.fds[idx].kind = FdKind::Unused;
        self.fds[idx].offset = 0;
        self.fds[idx].fd_flags = 0;
        self.fds[idx].status_flags = 0;
        true
    }

    pub fn close_cloexec(&mut self) {
        let mut i = (STDERR_FD as usize) + 1;
        while i < self.fds.len() {
            if self.fds[i].kind != FdKind::Unused && (self.fds[i].fd_flags & FD_CLOEXEC) != 0 {
                let _ = self.close(i as u64);
            }
            i += 1;
        }
    }

    pub fn poll_revents(&self, fd: i32, events: u16) -> u16 {
        if fd < 0 {
            return 0;
        }
        let idx = fd as usize;
        if idx >= self.fds.len() {
            return POLLNVAL;
        }
        let ent = self.fds[idx];
        match ent.kind {
            FdKind::Unused => POLLNVAL,
            FdKind::Stdin => {
                let mut r = 0u16;
                if (events & POLLIN) != 0 {
                    r |= POLLIN;
                }
                r
            }
            FdKind::Stdout
            | FdKind::Stderr
            | FdKind::DevConsole
            | FdKind::DevTty
            | FdKind::DevNull
            | FdKind::DevZero
            | FdKind::File(_)
            | FdKind::Dir(_) => {
                let mut r = 0u16;
                if (events & POLLIN) != 0 {
                    r |= POLLIN;
                }
                if (events & POLLOUT) != 0 {
                    r |= POLLOUT;
                }
                r
            }
            FdKind::PipeRead(id) => {
                let p = &self.pipes[id as usize];
                let mut r = 0u16;
                if (events & POLLIN) != 0 && p.len > 0 {
                    r |= POLLIN;
                }
                if p.writers == 0 {
                    r |= POLLHUP;
                }
                r
            }
            FdKind::PipeWrite(id) => {
                let p = &self.pipes[id as usize];
                let mut r = 0u16;
                if p.readers == 0 {
                    r |= POLLERR | POLLHUP;
                } else if (events & POLLOUT) != 0 && p.len < PIPE_BUF_CAP {
                    r |= POLLOUT;
                }
                r
            }
        }
    }
}

pub static BOOT_FD_TABLE: SyncUnsafeCell<FdTable> = SyncUnsafeCell::new(FdTable::new());

pub fn init_bootstrap() {
    unsafe {
        *BOOT_FD_TABLE.get() = FdTable::new();
    }
}

pub fn kind(fd: u64) -> Option<FdKind> {
    unsafe { (&*BOOT_FD_TABLE.get()).kind(fd) }
}

pub fn close(fd: u64) -> bool {
    unsafe { (&mut *BOOT_FD_TABLE.get()).close(fd) }
}

pub fn open_path(path: &str) -> Option<u64> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).open_path(path) }
}

pub fn read_file(fd: u64, dst: *mut u8, count: usize) -> Option<usize> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).read_file(fd, dst, count) }
}

pub fn read_pipe(fd: u64, dst: *mut u8, count: usize) -> Option<usize> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).read_pipe(fd, dst, count) }
}

pub fn write_pipe(fd: u64, src: *const u8, count: usize) -> Option<usize> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).write_pipe(fd, src, count) }
}

pub fn pipe() -> Option<(u64, u64)> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).pipe() }
}

pub fn dup(fd: u64) -> Option<u64> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).dup(fd) }
}

pub fn dup_to(oldfd: u64, newfd: u64) -> Option<u64> {
    unsafe { (&mut *BOOT_FD_TABLE.get()).dup_to(oldfd, newfd) }
}

pub fn get_fd_flags(fd: u64) -> Option<u32> {
    unsafe { (&*BOOT_FD_TABLE.get()).get_fd_flags(fd) }
}

pub fn set_fd_flags(fd: u64, flags: u32) -> bool {
    unsafe { (&mut *BOOT_FD_TABLE.get()).set_fd_flags(fd, flags) }
}

pub fn get_status_flags(fd: u64) -> Option<u32> {
    unsafe { (&*BOOT_FD_TABLE.get()).get_status_flags(fd) }
}

pub fn set_status_flags(fd: u64, flags: u32) -> bool {
    unsafe { (&mut *BOOT_FD_TABLE.get()).set_status_flags(fd, flags) }
}

pub fn dir_node(fd: u64) -> Option<vfs::NodeId> {
    unsafe { (&*BOOT_FD_TABLE.get()).dir_node(fd) }
}

pub fn file_node(fd: u64) -> Option<vfs::NodeId> {
    unsafe { (&*BOOT_FD_TABLE.get()).file_node(fd) }
}

pub fn offset(fd: u64) -> Option<usize> {
    unsafe { (&*BOOT_FD_TABLE.get()).offset(fd) }
}

pub fn set_offset(fd: u64, off: usize) -> bool {
    unsafe { (&mut *BOOT_FD_TABLE.get()).set_offset(fd, off) }
}

pub fn close_cloexec() {
    unsafe {
        (&mut *BOOT_FD_TABLE.get()).close_cloexec();
    }
}

pub fn poll_revents(fd: i32, events: u16) -> u16 {
    unsafe { (&*BOOT_FD_TABLE.get()).poll_revents(fd, events) }
}
