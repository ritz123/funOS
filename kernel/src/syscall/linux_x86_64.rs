//! Minimal Linux x86_64 syscall-number compatibility on top of `int 0x80`.
//!
//! This is a bootstrap layer for bring-up, not full Linux behavior.
use core::cmp::min;
use core::cell::SyncUnsafeCell;
use core::sync::atomic::{AtomicU64, Ordering};

use crate::arch::x86_64::serial;
use crate::fs::{fd::{self, FdKind}, vfs};

const SYS_READ: u64 = 0;
const SYS_WRITE: u64 = 1;
const SYS_FSTAT: u64 = 5;
const SYS_CLOSE: u64 = 3;
const SYS_READV: u64 = 19;
const SYS_WRITEV: u64 = 20;
const SYS_LSEEK: u64 = 8;
const SYS_POLL: u64 = 7;
const SYS_MMAP: u64 = 9;
const SYS_MUNMAP: u64 = 11;
const SYS_RT_SIGACTION: u64 = 13;
const SYS_RT_SIGPROCMASK: u64 = 14;
const SYS_IOCTL: u64 = 16;
const SYS_PIPE: u64 = 22;
const SYS_DUP: u64 = 32;
const SYS_DUP2: u64 = 33;
const SYS_NANOSLEEP: u64 = 35;
const SYS_FCNTL: u64 = 72;
const SYS_BRK: u64 = 12;
const SYS_GETUID: u64 = 102;
const SYS_GETGID: u64 = 104;
const SYS_GETEUID: u64 = 107;
const SYS_GETEGID: u64 = 108;
const SYS_UNAME: u64 = 63;
const SYS_WAIT4: u64 = 61;
const SYS_CLONE: u64 = 56;
const SYS_FORK: u64 = 57;
const SYS_VFORK: u64 = 58;
const SYS_EXECVE: u64 = 59;
const SYS_GETPID: u64 = 39;
const SYS_GETPPID: u64 = 110;
const SYS_GETCWD: u64 = 79;
const SYS_CHDIR: u64 = 80;
const SYS_SET_TID_ADDRESS: u64 = 218;
const SYS_GETDENTS64: u64 = 217;
const SYS_ARCH_PRCTL: u64 = 158;
const SYS_CLOCK_GETTIME: u64 = 228;
const SYS_EXIT_GROUP: u64 = 231;
const SYS_EXIT: u64 = 60;
const SYS_OPENAT: u64 = 257;
const SYS_READLINKAT: u64 = 267;
const SYS_FACCESSAT: u64 = 269;
const SYS_PPOLL: u64 = 271;
const SYS_DUP3: u64 = 292;
const SYS_PIPE2: u64 = 293;
const SYS_PRLIMIT64: u64 = 302;
const SYS_STATX: u64 = 332;
const SYS_NEWFSTATAT: u64 = 262;

const ENOENT: i64 = 2;
const ECHILD: i64 = 10;
const EAGAIN: i64 = 11;
const EINVAL: i64 = 22;
const EBADF: i64 = 9;
const EPIPE: i64 = 32;
const ENOSYS: i64 = 38;
const ENOTDIR: i64 = 20;
const EACCES: i64 = 13;

static PROGRAM_BREAK: AtomicU64 = AtomicU64::new(0x8000_0000);
static CLEAR_CHILD_TID: AtomicU64 = AtomicU64::new(0);
static CURRENT_CWD: SyncUnsafeCell<[u8; 256]> = SyncUnsafeCell::new([0; 256]);
static MMAP_BUMP: AtomicU64 = AtomicU64::new(crate::mm::PROBE_VIRT + 0x1000);
static SIG_MASK: AtomicU64 = AtomicU64::new(0);
static SIG_ACTIONS: SyncUnsafeCell<[LinuxSigAction; 64]> =
    SyncUnsafeCell::new([LinuxSigAction::empty(); 64]);
const AT_FDCWD: i64 = -100;

#[inline]
fn neg_errno(errno: i64) -> u64 {
    (-errno) as u64
}

#[repr(C)]
struct LinuxStat {
    st_dev: u64,
    st_ino: u64,
    st_nlink: u64,
    st_mode: u32,
    st_uid: u32,
    st_gid: u32,
    __pad0: u32,
    st_rdev: u64,
    st_size: i64,
    st_blksize: i64,
    st_blocks: i64,
    st_atime: i64,
    st_atime_nsec: i64,
    st_mtime: i64,
    st_mtime_nsec: i64,
    st_ctime: i64,
    st_ctime_nsec: i64,
    __unused: [i64; 3],
}

#[repr(C)]
struct IoVec {
    iov_base: u64,
    iov_len: u64,
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[repr(C)]
struct RLimit {
    rlim_cur: u64,
    rlim_max: u64,
}

#[repr(C)]
struct Statx {
    stx_mask: u32,
    stx_blksize: u32,
    stx_attributes: u64,
    stx_nlink: u32,
    stx_uid: u32,
    stx_gid: u32,
    stx_mode: u16,
    __spare0: u16,
    stx_ino: u64,
    stx_size: u64,
    stx_blocks: u64,
    stx_attributes_mask: u64,
    // We keep timestamps zeroed in bootstrap.
    __rest: [u8; 160],
}

#[repr(C)]
struct WinSize {
    ws_row: u16,
    ws_col: u16,
    ws_xpixel: u16,
    ws_ypixel: u16,
}

#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxSigAction {
    sa_handler: u64,
    sa_flags: u64,
    sa_restorer: u64,
    sa_mask: u64,
}

impl LinuxSigAction {
    const fn empty() -> Self {
        Self {
            sa_handler: 0,
            sa_flags: 0,
            sa_restorer: 0,
            sa_mask: 0,
        }
    }
}

#[repr(C)]
struct UtsName {
    sysname: [u8; 65],
    nodename: [u8; 65],
    release: [u8; 65],
    version: [u8; 65],
    machine: [u8; 65],
    domainname: [u8; 65],
}

fn set_cstr(dst: &mut [u8], s: &[u8]) {
    dst.fill(0);
    let n = min(dst.len().saturating_sub(1), s.len());
    dst[..n].copy_from_slice(&s[..n]);
}

#[inline]
fn sig_index(signum: u64) -> Option<usize> {
    if (1..=64).contains(&signum) {
        Some((signum - 1) as usize)
    } else {
        None
    }
}

unsafe fn linux_read(fd: u64, buf: u64, count: u64) -> u64 {
    match fd::kind(fd) {
        Some(FdKind::Stdin) => {
            if count == 0 {
                return 0;
            }
            let max = min(count as usize, 4096);
            let p = buf as *mut u8;
            let mut n = 0usize;
            while n < max {
                match serial::try_read_byte() {
                    Some(b) => {
                        if b == 8 || b == 127 {
                            if n > 0 {
                                n -= 1;
                                // Erase one character on the terminal.
                                serial::print(format_args!("\x08 \x08"));
                            }
                            continue;
                        }
                        // Treat CR as newline so interactive shells work across terminals.
                        let out = if b == b'\r' { b'\n' } else { b };
                        p.add(n).write(out);
                        n += 1;
                        // Canonical tty-style echo for interactive shell input.
                        serial::print(format_args!("{}", out as char));
                        if out == b'\n' {
                            break;
                        }
                    }
                    None => core::hint::spin_loop(),
                }
            }
            n as u64
        }
        Some(FdKind::File(_)) => {
            let max = min(count as usize, 4096);
            match fd::read_file(fd, buf as *mut u8, max) {
                Some(n) => n as u64,
                None => neg_errno(EBADF),
            }
        }
        Some(FdKind::DevTty) | Some(FdKind::DevConsole) => linux_read(0, buf, count),
        Some(FdKind::DevNull) => 0,
        Some(FdKind::DevZero) => {
            if count == 0 {
                return 0;
            }
            let max = min(count as usize, 4096);
            core::ptr::write_bytes(buf as *mut u8, 0, max);
            max as u64
        }
        Some(FdKind::PipeRead(_)) => {
            let max = min(count as usize, 4096);
            match fd::read_pipe(fd, buf as *mut u8, max) {
                Some(n) => n as u64,
                None => neg_errno(EBADF),
            }
        }
        _ => neg_errno(EBADF),
    }
}

unsafe fn linux_readv(fd: u64, iov_ptr: u64, iovcnt: u64) -> u64 {
    if iovcnt == 0 || iovcnt > 32 {
        return neg_errno(EINVAL);
    }
    let mut total = 0u64;
    let mut i = 0u64;
    while i < iovcnt {
        let iov = (iov_ptr as *const IoVec).add(i as usize).read();
        let n = linux_read(fd, iov.iov_base, iov.iov_len);
        if (n as i64) < 0 {
            return if total > 0 { total } else { n };
        }
        total = total.saturating_add(n);
        if n < iov.iov_len {
            break;
        }
        i += 1;
    }
    total
}

unsafe fn linux_write(fd: u64, buf: u64, count: u64) -> u64 {
    let kind = fd::kind(fd);
    match kind {
        Some(FdKind::Stdout) | Some(FdKind::Stderr) => {
            if count == 0 {
                return 0;
            }
            let p = buf as *const u8;
            let mut i = 0usize;
            while i < count as usize {
                let b = p.add(i).read();
                serial::print(format_args!("{}", b as char));
                i += 1;
            }
            count
        }
        Some(FdKind::DevTty) | Some(FdKind::DevConsole) => linux_write(1, buf, count),
        Some(FdKind::DevNull) => count,
        Some(FdKind::DevZero) => count,
        Some(FdKind::PipeWrite(_)) => {
            let max = min(count as usize, 4096);
            match fd::write_pipe(fd, buf as *const u8, max) {
                Some(0) if count != 0 => neg_errno(EPIPE),
                Some(n) => n as u64,
                None => neg_errno(EBADF),
            }
        }
        _ => neg_errno(EBADF),
    }
}

unsafe fn linux_writev(fd: u64, iov_ptr: u64, iovcnt: u64) -> u64 {
    if iovcnt == 0 || iovcnt > 32 {
        return neg_errno(EINVAL);
    }
    let mut total = 0u64;
    let mut i = 0u64;
    while i < iovcnt {
        let iov = (iov_ptr as *const IoVec).add(i as usize).read();
        let n = linux_write(fd, iov.iov_base, iov.iov_len);
        if (n as i64) < 0 {
            return if total > 0 { total } else { n };
        }
        total = total.saturating_add(n);
        i += 1;
    }
    total
}

unsafe fn linux_uname(ptr: u64) -> u64 {
    let mut u = UtsName {
        sysname: [0; 65],
        nodename: [0; 65],
        release: [0; 65],
        version: [0; 65],
        machine: [0; 65],
        domainname: [0; 65],
    };
    set_cstr(&mut u.sysname, b"FunOS");
    set_cstr(&mut u.nodename, b"funos");
    set_cstr(&mut u.release, b"0.1.0");
    set_cstr(&mut u.version, b"linux-compat-bootstrap");
    set_cstr(&mut u.machine, b"x86_64");
    set_cstr(&mut u.domainname, b"localdomain");
    (ptr as *mut UtsName).write(u);
    0
}

unsafe fn linux_clock_gettime(_clock_id: u64, ts_ptr: u64) -> u64 {
    let ticks = crate::timer::ticks() as i64;
    let sec = ticks / 100;
    let nsec = (ticks % 100) * 10_000_000;
    (ts_ptr as *mut Timespec).write(Timespec {
        tv_sec: sec,
        tv_nsec: nsec,
    });
    0
}

unsafe fn read_cstr_user(ptr: u64, out: &mut [u8]) -> Result<usize, i64> {
    if ptr == 0 || out.is_empty() {
        return Err(EINVAL);
    }
    let mut i = 0usize;
    while i < out.len() {
        let b = (ptr as *const u8).add(i).read();
        if b == 0 {
            return Ok(i);
        }
        out[i] = b;
        i += 1;
    }
    Err(EINVAL)
}

unsafe fn linux_openat(_dirfd: u64, path_ptr: u64, _flags: u64, _mode: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let raw_path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    let mut full = [0u8; 256];
    let path = if raw_path.starts_with('/') {
        raw_path
    } else if _dirfd as i64 == AT_FDCWD {
        let cwd = cwd_str();
        let needed = cwd.len() + 1 + raw_path.len();
        if needed >= full.len() {
            return neg_errno(EINVAL);
        }
        let mut k = 0usize;
        for b in cwd.as_bytes() {
            full[k] = *b;
            k += 1;
        }
        if !cwd.ends_with('/') {
            full[k] = b'/';
            k += 1;
        }
        for b in raw_path.as_bytes() {
            full[k] = *b;
            k += 1;
        }
        match core::str::from_utf8(&full[..k]) {
            Ok(s) => s,
            Err(_) => return neg_errno(EINVAL),
        }
    } else {
        return neg_errno(ENOSYS);
    };
    match fd::open_path(path) {
        Some(newfd) => newfd,
        None => neg_errno(ENOENT),
    }
}

fn cwd_str() -> &'static str {
    unsafe {
        let cwd = &*CURRENT_CWD.get();
        let mut n = 0usize;
        while n < cwd.len() && cwd[n] != 0 {
            n += 1;
        }
        if n == 0 {
            return "/";
        }
        core::str::from_utf8_unchecked(&cwd[..n])
    }
}

unsafe fn set_cwd(path: &str) {
    let cwd = &mut *CURRENT_CWD.get();
    cwd.fill(0);
    let bytes = path.as_bytes();
    let n = core::cmp::min(bytes.len(), cwd.len().saturating_sub(1));
    cwd[..n].copy_from_slice(&bytes[..n]);
}

unsafe fn linux_getcwd(buf_ptr: u64, size: u64) -> u64 {
    if buf_ptr == 0 || size == 0 {
        return neg_errno(EINVAL);
    }
    let cwd = cwd_str().as_bytes();
    let needed = cwd.len() + 1;
    if needed > size as usize {
        return neg_errno(EINVAL);
    }
    core::ptr::copy_nonoverlapping(cwd.as_ptr(), buf_ptr as *mut u8, cwd.len());
    (buf_ptr as *mut u8).add(cwd.len()).write(0);
    buf_ptr
}

unsafe fn linux_chdir(path_ptr: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    let Some(node) = vfs::lookup(path) else {
        return neg_errno(ENOENT);
    };
    if vfs::kind(node) != Some(vfs::NodeKind::Dir) {
        return neg_errno(ENOTDIR);
    }
    set_cwd(path);
    0
}

fn to_linux_stat(st: vfs::StatLite) -> LinuxStat {
    LinuxStat {
        st_dev: 1,
        st_ino: st.ino,
        st_nlink: st.nlink,
        st_mode: st.mode,
        st_uid: 0,
        st_gid: 0,
        __pad0: 0,
        st_rdev: 0,
        st_size: st.size as i64,
        st_blksize: 4096,
        st_blocks: ((st.size + 511) / 512) as i64,
        st_atime: 0,
        st_atime_nsec: 0,
        st_mtime: 0,
        st_mtime_nsec: 0,
        st_ctime: 0,
        st_ctime_nsec: 0,
        __unused: [0; 3],
    }
}

fn to_linux_chr_stat() -> LinuxStat {
    // Minimal synthetic char-device stat for /dev entries.
    LinuxStat {
        st_dev: 1,
        st_ino: 1,
        st_nlink: 1,
        st_mode: 0o020000 | 0o0666, // S_IFCHR | rw-rw-rw-
        st_uid: 0,
        st_gid: 0,
        __pad0: 0,
        st_rdev: 0,
        st_size: 0,
        st_blksize: 4096,
        st_blocks: 0,
        st_atime: 0,
        st_atime_nsec: 0,
        st_mtime: 0,
        st_mtime_nsec: 0,
        st_ctime: 0,
        st_ctime_nsec: 0,
        __unused: [0; 3],
    }
}

unsafe fn linux_fstat(fd_num: u64, stat_ptr: u64) -> u64 {
    match fd::kind(fd_num) {
        Some(FdKind::Stdin)
        | Some(FdKind::Stdout)
        | Some(FdKind::Stderr)
        | Some(FdKind::DevConsole)
        | Some(FdKind::DevTty)
        | Some(FdKind::DevNull)
        | Some(FdKind::DevZero) => {
            (stat_ptr as *mut LinuxStat).write(to_linux_chr_stat());
            return 0;
        }
        _ => {}
    }
    let Some(node) = fd::file_node(fd_num) else {
        return neg_errno(EBADF);
    };
    let Some(st) = vfs::stat(node) else {
        return neg_errno(ENOENT);
    };
    (stat_ptr as *mut LinuxStat).write(to_linux_stat(st));
    0
}

unsafe fn linux_newfstatat(dirfd: u64, path_ptr: u64, stat_ptr: u64, _flags: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    let full_path = if path.starts_with('/') {
        path
    } else if dirfd as i64 == AT_FDCWD {
        return neg_errno(ENOENT);
    } else {
        return neg_errno(ENOSYS);
    };
    let Some(node) = vfs::lookup(full_path) else {
        return neg_errno(ENOENT);
    };
    let Some(st) = vfs::stat(node) else {
        return neg_errno(ENOENT);
    };
    (stat_ptr as *mut LinuxStat).write(to_linux_stat(st));
    0
}

unsafe fn linux_lseek(fd_num: u64, offset: u64, whence: u64) -> u64 {
    let Some(cur) = fd::offset(fd_num) else {
        return neg_errno(EBADF);
    };
    let Some(node) = fd::file_node(fd_num) else {
        return neg_errno(EBADF);
    };
    let size = vfs::stat(node).map(|s| s.size as i64).unwrap_or(0);
    let base = match whence {
        0 => 0i64,          // SEEK_SET
        1 => cur as i64,    // SEEK_CUR
        2 => size,          // SEEK_END
        _ => return neg_errno(EINVAL),
    };
    let new_off = base.saturating_add(offset as i64);
    if new_off < 0 {
        return neg_errno(EINVAL);
    }
    if !fd::set_offset(fd_num, new_off as usize) {
        return neg_errno(EBADF);
    }
    new_off as u64
}

unsafe fn write_dirent64(
    out: *mut u8,
    cap: usize,
    ino: u64,
    off_next: i64,
    d_type: u8,
    name: &str,
) -> Option<usize> {
    let name_bytes = name.as_bytes();
    let base = 8 + 8 + 2 + 1; // ino + off + reclen + type
    let reclen = (base + name_bytes.len() + 1 + 7) & !7;
    if reclen > cap {
        return None;
    }
    let mut p = out;
    (p as *mut u64).write_unaligned(ino);
    p = p.add(8);
    (p as *mut i64).write_unaligned(off_next);
    p = p.add(8);
    (p as *mut u16).write_unaligned(reclen as u16);
    p = p.add(2);
    p.write(d_type);
    p = p.add(1);
    core::ptr::copy_nonoverlapping(name_bytes.as_ptr(), p, name_bytes.len());
    p.add(name_bytes.len()).write(0);
    Some(reclen)
}

unsafe fn linux_getdents64(fd_num: u64, dirp: u64, count: u64) -> u64 {
    let Some(dir_node) = fd::dir_node(fd_num) else {
        return neg_errno(ENOTDIR);
    };
    let start = fd::offset(fd_num).unwrap_or(0);
    let mut ids = [0u16; 16];
    let n = vfs::list_dir(dir_node, start, &mut ids);
    let mut written = 0usize;
    for i in 0..n {
        let id = ids[i];
        let Some(st) = vfs::stat(id) else {
            continue;
        };
        let name = vfs::name(id).unwrap_or("?");
        let d_type = match vfs::kind(id) {
            Some(vfs::NodeKind::Dir) => 4,  // DT_DIR
            Some(vfs::NodeKind::File) => 8, // DT_REG
            None => 0,
        };
        let left = (count as usize).saturating_sub(written);
        if left == 0 {
            break;
        }
        let rec = write_dirent64(
            (dirp as *mut u8).add(written),
            left,
            st.ino,
            (start + i + 1) as i64,
            d_type,
            name,
        );
        let Some(rec_len) = rec else {
            break;
        };
        written += rec_len;
    }
    let _ = fd::set_offset(fd_num, start + n);
    written as u64
}

unsafe fn linux_ioctl(fd_num: u64, req: u64, argp: u64) -> u64 {
    // Minimal TTY ioctl coverage for shell-like user programs.
    const TCGETS: u64 = 0x5401;
    const TIOCGWINSZ: u64 = 0x5413;
    if fd::kind(fd_num).is_none() {
        return neg_errno(EBADF);
    }
    match req {
        TCGETS => {
            // Write zeroed termios-ish buffer (enough for permissive callers).
            core::ptr::write_bytes(argp as *mut u8, 0, 64);
            0
        }
        TIOCGWINSZ => {
            (argp as *mut WinSize).write(WinSize {
                ws_row: 25,
                ws_col: 80,
                ws_xpixel: 0,
                ws_ypixel: 0,
            });
            0
        }
        _ => neg_errno(ENOSYS),
    }
}

unsafe fn linux_mmap(addr: u64, len: u64, _prot: u64, flags: u64, fd_num: u64, _off: u64) -> u64 {
    const MAP_PRIVATE: u64 = 0x02;
    const MAP_ANON: u64 = 0x20;
    if len == 0 {
        return neg_errno(EINVAL);
    }
    if (flags & MAP_PRIVATE) == 0 || (flags & MAP_ANON) == 0 {
        return neg_errno(ENOSYS);
    }
    if fd_num != u64::MAX {
        return neg_errno(EBADF);
    }

    let page_len = ((len + 0xfff) & !0xfff) as usize;
    let base = if addr != 0 {
        addr & !0xfff
    } else {
        MMAP_BUMP.fetch_add(page_len as u64, Ordering::SeqCst)
    };
    let end = base.saturating_add(page_len as u64);
    if base < (crate::mm::PROBE_VIRT + 0x1000) || end > (crate::mm::PROBE_VIRT + 0x20_0000) {
        return neg_errno(ENOSYS);
    }

    let frames_slot = crate::mm::FRAMES.get();
    let Some(frames) = (&mut *frames_slot).as_mut() else {
        return neg_errno(ENOSYS);
    };
    let mut v = base;
    while v < end {
        if let Err(_) = crate::mm::map_user_anon_page(frames, v) {
            return neg_errno(ENOSYS);
        }
        v += 0x1000;
    }
    base
}

unsafe fn linux_rt_sigaction(signum: u64, act_ptr: u64, oldact_ptr: u64, sigset_size: u64) -> u64 {
    if sigset_size != 8 {
        return neg_errno(EINVAL);
    }
    let Some(idx) = sig_index(signum) else {
        return neg_errno(EINVAL);
    };
    let table = &mut *SIG_ACTIONS.get();
    if oldact_ptr != 0 {
        (oldact_ptr as *mut LinuxSigAction).write(table[idx]);
    }
    if act_ptr != 0 {
        table[idx] = (act_ptr as *const LinuxSigAction).read();
    }
    0
}

unsafe fn linux_rt_sigprocmask(how: u64, set_ptr: u64, oldset_ptr: u64, sigset_size: u64) -> u64 {
    const SIG_BLOCK: u64 = 0;
    const SIG_UNBLOCK: u64 = 1;
    const SIG_SETMASK: u64 = 2;
    if sigset_size != 8 {
        return neg_errno(EINVAL);
    }
    let cur = SIG_MASK.load(Ordering::SeqCst);
    if oldset_ptr != 0 {
        (oldset_ptr as *mut u64).write(cur);
    }
    if set_ptr == 0 {
        return 0;
    }
    let req = (set_ptr as *const u64).read();
    let next = match how {
        SIG_BLOCK => cur | req,
        SIG_UNBLOCK => cur & !req,
        SIG_SETMASK => req,
        _ => return neg_errno(EINVAL),
    };
    SIG_MASK.store(next, Ordering::SeqCst);
    0
}

unsafe fn linux_readlinkat(_dirfd: u64, path_ptr: u64, buf_ptr: u64, buf_sz: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    let target = match path {
        "/proc/self/exe" => "/bin/busybox",
        _ => return neg_errno(ENOENT),
    };
    let out = target.as_bytes();
    let n = core::cmp::min(out.len(), buf_sz as usize);
    core::ptr::copy_nonoverlapping(out.as_ptr(), buf_ptr as *mut u8, n);
    n as u64
}

unsafe fn linux_faccessat(_dirfd: u64, path_ptr: u64, _mode: u64, _flags: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    if vfs::lookup(path).is_some() {
        0
    } else {
        neg_errno(EACCES)
    }
}

unsafe fn linux_execve(path_ptr: u64, _argv: u64, _envp: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    if !crate::syscall::in_user_syscall_context() {
        // Called from kernel-side tests/shell context: keep old behavior.
        return neg_errno(ENOSYS);
    }
    match crate::proc::exec::prepare_exec_image(path) {
        Ok(_prepared) => {
            fd::close_cloexec();
            0
        }
        Err(errno) => neg_errno(errno),
    }
}

unsafe fn linux_fork_like() -> u64 {
    match crate::proc::spawn_fake_child("fork-child") {
        Some(pid) => pid as u64,
        None => neg_errno(EAGAIN),
    }
}

unsafe fn linux_wait4(pid: u64, status_ptr: u64, options: u64, _rusage: u64) -> u64 {
    const WNOHANG: u64 = 1;
    if (options & !WNOHANG) != 0 {
        return neg_errno(EINVAL);
    }
    let wait_pid = pid as i64 as i32;
    if let Some((child, status)) = crate::proc::reap_child(wait_pid) {
        if status_ptr != 0 {
            (status_ptr as *mut i32).write(status);
        }
        child as u64
    } else if (options & WNOHANG) != 0 {
        0
    } else {
        neg_errno(ECHILD)
    }
}

unsafe fn linux_dup(oldfd: u64) -> u64 {
    match fd::dup(oldfd) {
        Some(newfd) => newfd,
        None => neg_errno(EBADF),
    }
}

unsafe fn linux_dup2(oldfd: u64, newfd: u64) -> u64 {
    match fd::dup_to(oldfd, newfd) {
        Some(fd) => fd,
        None => neg_errno(EBADF),
    }
}

unsafe fn linux_dup3(oldfd: u64, newfd: u64, flags: u64) -> u64 {
    // Support O_CLOEXEC only.
    const O_CLOEXEC: u64 = 0x80000;
    if (flags & !O_CLOEXEC) != 0 {
        return neg_errno(EINVAL);
    }
    let fdn = match fd::dup_to(oldfd, newfd) {
        Some(fdn) => fdn,
        None => return neg_errno(EBADF),
    };
    if (flags & O_CLOEXEC) != 0 {
        let cur = fd::get_fd_flags(fdn).unwrap_or(0);
        let _ = fd::set_fd_flags(fdn, cur | fd::FD_CLOEXEC);
    }
    fdn
}

unsafe fn linux_pipe2(pipefd_ptr: u64, flags: u64) -> u64 {
    const O_CLOEXEC: u64 = 0x80000;
    const O_NONBLOCK: u64 = 0x800;
    if (flags & !(O_CLOEXEC | O_NONBLOCK)) != 0 {
        return neg_errno(EINVAL);
    }
    let (rfd, wfd) = match fd::pipe() {
        Some(p) => p,
        None => return neg_errno(EAGAIN),
    };
    if (flags & O_CLOEXEC) != 0 {
        let _ = fd::set_fd_flags(rfd, fd::FD_CLOEXEC);
        let _ = fd::set_fd_flags(wfd, fd::FD_CLOEXEC);
    }
    if (flags & O_NONBLOCK) != 0 {
        let rfl = fd::get_status_flags(rfd).unwrap_or(fd::O_RDONLY);
        let wfl = fd::get_status_flags(wfd).unwrap_or(fd::O_WRONLY);
        let _ = fd::set_status_flags(rfd, rfl | fd::O_NONBLOCK);
        let _ = fd::set_status_flags(wfd, wfl | fd::O_NONBLOCK);
    }
    (pipefd_ptr as *mut i32).write(rfd as i32);
    (pipefd_ptr as *mut i32).add(1).write(wfd as i32);
    0
}

unsafe fn linux_fcntl(fd_num: u64, cmd: u64, arg: u64) -> u64 {
    const F_GETFD: u64 = 1;
    const F_SETFD: u64 = 2;
    const F_GETFL: u64 = 3;
    const F_SETFL: u64 = 4;
    if fd::kind(fd_num).is_none() {
        return neg_errno(EBADF);
    }
    match cmd {
        F_GETFD => fd::get_fd_flags(fd_num).map(|f| f as u64).unwrap_or_else(|| neg_errno(EBADF)),
        F_SETFD => {
            if fd::set_fd_flags(fd_num, arg as u32) {
                0
            } else {
                neg_errno(EBADF)
            }
        }
        F_GETFL => fd::get_status_flags(fd_num).map(|f| f as u64).unwrap_or_else(|| neg_errno(EBADF)),
        F_SETFL => {
            if fd::set_status_flags(fd_num, arg as u32) {
                0
            } else {
                neg_errno(EBADF)
            }
        }
        _ => neg_errno(ENOSYS),
    }
}

unsafe fn linux_poll(fds_ptr: u64, nfds: u64, _timeout_ms: i64) -> u64 {
    if nfds > 256 {
        return neg_errno(EINVAL);
    }
    if nfds != 0 && fds_ptr == 0 {
        return neg_errno(EINVAL);
    }
    let timeout_ms = _timeout_ms;
    let start_ticks = crate::timer::ticks();
    let timeout_ticks: Option<usize> = if timeout_ms < 0 {
        None
    } else {
        // PIT runs at ~100Hz => ~10ms/tick.
        let ms = timeout_ms as u64;
        Some(((ms.saturating_add(9)) / 10) as usize)
    };
    // Fallback loop budget in case timer ticks do not advance (e.g., IF=0 context).
    let mut spin_budget = if timeout_ms < 0 {
        u64::MAX
    } else {
        (timeout_ms as u64).saturating_mul(50_000).saturating_add(1)
    };

    loop {
        let mut ready = 0u64;
        let mut i = 0u64;
        while i < nfds {
            let p = (fds_ptr as *mut PollFd).add(i as usize);
            let mut e = p.read();
            let rev = fd::poll_revents(e.fd, e.events as u16);
            e.revents = rev as i16;
            p.write(e);
            if rev != 0 {
                ready += 1;
            }
            i += 1;
        }
        if ready != 0 {
            return ready;
        }
        if timeout_ms == 0 {
            return 0;
        }
        if let Some(tt) = timeout_ticks {
            if crate::timer::ticks().saturating_sub(start_ticks) >= tt {
                return 0;
            }
        }
        if spin_budget == 0 {
            return 0;
        }
        spin_budget = spin_budget.saturating_sub(1);
        core::hint::spin_loop();
    }
}

unsafe fn linux_ppoll(fds_ptr: u64, nfds: u64, _ts_ptr: u64, _sigmask: u64, _sigset_size: u64) -> u64 {
    let timeout_ms = if _ts_ptr == 0 {
        -1
    } else {
        let ts = (_ts_ptr as *const Timespec).read();
        if ts.tv_sec < 0 || ts.tv_nsec < 0 {
            return neg_errno(EINVAL);
        }
        let sec_ms = (ts.tv_sec as i128).saturating_mul(1000);
        let nsec_ms = (ts.tv_nsec as i128) / 1_000_000;
        let total = sec_ms.saturating_add(nsec_ms);
        if total > i64::MAX as i128 {
            i64::MAX
        } else {
            total as i64
        }
    };
    linux_poll(fds_ptr, nfds, timeout_ms)
}

unsafe fn linux_nanosleep(req_ptr: u64, rem_ptr: u64) -> u64 {
    if req_ptr == 0 {
        return neg_errno(EINVAL);
    }
    let req = (req_ptr as *const Timespec).read();
    if req.tv_sec < 0 || req.tv_nsec < 0 || req.tv_nsec >= 1_000_000_000 {
        return neg_errno(EINVAL);
    }
    if rem_ptr != 0 {
        (rem_ptr as *mut Timespec).write(Timespec { tv_sec: 0, tv_nsec: 0 });
    }

    let total_ns = (req.tv_sec as i128)
        .saturating_mul(1_000_000_000)
        .saturating_add(req.tv_nsec as i128);
    if total_ns <= 0 {
        return 0;
    }
    let total_ms = (total_ns / 1_000_000) as u64;
    let timeout_ticks = ((total_ms.saturating_add(9)) / 10) as usize;
    let start_ticks = crate::timer::ticks();
    let mut spin_budget = total_ms.saturating_mul(50_000).saturating_add(1);
    loop {
        if crate::timer::ticks().saturating_sub(start_ticks) >= timeout_ticks {
            return 0;
        }
        if spin_budget == 0 {
            return 0;
        }
        spin_budget = spin_budget.saturating_sub(1);
        core::hint::spin_loop();
    }
}

unsafe fn linux_prlimit64(_pid: u64, _resource: u64, new_ptr: u64, old_ptr: u64) -> u64 {
    if new_ptr != 0 {
        // Refuse changing limits for now.
        return neg_errno(ENOSYS);
    }
    if old_ptr != 0 {
        (old_ptr as *mut RLimit).write(RLimit {
            rlim_cur: u64::MAX,
            rlim_max: u64::MAX,
        });
    }
    0
}

unsafe fn linux_statx(_dirfd: u64, path_ptr: u64, _flags: u64, _mask: u64, statx_ptr: u64) -> u64 {
    let mut path_buf = [0u8; 256];
    let len = match read_cstr_user(path_ptr, &mut path_buf) {
        Ok(n) => n,
        Err(e) => return neg_errno(e),
    };
    let path = match core::str::from_utf8(&path_buf[..len]) {
        Ok(s) => s,
        Err(_) => return neg_errno(EINVAL),
    };
    let Some(node) = vfs::lookup(path) else {
        return neg_errno(ENOENT);
    };
    let Some(st) = vfs::stat(node) else {
        return neg_errno(ENOENT);
    };
    let sx = Statx {
        stx_mask: 0x0000_0001 | 0x0000_0002 | 0x0000_0200, // TYPE|MODE|SIZE
        stx_blksize: 4096,
        stx_attributes: 0,
        stx_nlink: st.nlink as u32,
        stx_uid: 0,
        stx_gid: 0,
        stx_mode: (st.mode & 0xffff) as u16,
        __spare0: 0,
        stx_ino: st.ino,
        stx_size: st.size,
        stx_blocks: (st.size + 511) / 512,
        stx_attributes_mask: 0,
        __rest: [0; 160],
    };
    (statx_ptr as *mut Statx).write(sx);
    0
}

pub unsafe fn dispatch(nr: u64, a0: u64, a1: u64, a2: u64, _a3: u64, _a4: u64, _a5: u64) -> u64 {
    match nr {
        SYS_READ => linux_read(a0, a1, a2),
        SYS_WRITE => linux_write(a0, a1, a2),
        SYS_READV => linux_readv(a0, a1, a2),
        SYS_WRITEV => linux_writev(a0, a1, a2),
        SYS_CLOSE => {
            if fd::close(a0) {
                0
            } else {
                neg_errno(EBADF)
            }
        }
        SYS_OPENAT => linux_openat(a0, a1, a2, _a3),
        SYS_IOCTL => linux_ioctl(a0, a1, a2),
        SYS_READLINKAT => linux_readlinkat(a0, a1, a2, _a3),
        SYS_FACCESSAT => linux_faccessat(a0, a1, a2, _a3),
        SYS_DUP => linux_dup(a0),
        SYS_DUP2 => linux_dup2(a0, a1),
        SYS_DUP3 => linux_dup3(a0, a1, a2),
        SYS_PIPE => linux_pipe2(a0, 0),
        SYS_PIPE2 => linux_pipe2(a0, a1),
        SYS_POLL => linux_poll(a0, a1, a2 as i64),
        SYS_PPOLL => linux_ppoll(a0, a1, a2, _a3, _a4),
        SYS_FCNTL => linux_fcntl(a0, a1, a2),
        SYS_FSTAT => linux_fstat(a0, a1),
        SYS_NEWFSTATAT => linux_newfstatat(a0, a1, a2, _a3),
        SYS_GETDENTS64 => linux_getdents64(a0, a1, a2),
        SYS_LSEEK => linux_lseek(a0, a1, a2),
        SYS_MMAP => linux_mmap(a0, a1, a2, _a3, _a4, _a5),
        SYS_MUNMAP => 0,
        SYS_RT_SIGACTION => linux_rt_sigaction(a0, a1, a2, _a3),
        SYS_RT_SIGPROCMASK => linux_rt_sigprocmask(a0, a1, a2, _a3),
        SYS_CLONE | SYS_FORK | SYS_VFORK => linux_fork_like(),
        SYS_EXECVE => linux_execve(a0, a1, a2),
        SYS_EXIT => loop {
            x86_64::instructions::hlt();
        },
        SYS_NANOSLEEP => linux_nanosleep(a0, a1),
        SYS_WAIT4 => linux_wait4(a0, a1, a2, _a3),
        SYS_BRK => {
            if a0 != 0 {
                PROGRAM_BREAK.store(a0, Ordering::Relaxed);
            }
            PROGRAM_BREAK.load(Ordering::Relaxed)
        }
        SYS_UNAME => linux_uname(a0),
        SYS_GETUID | SYS_GETGID | SYS_GETEUID | SYS_GETEGID => 0,
        SYS_GETPID => crate::proc::current_pid() as u64,
        SYS_GETPPID => {
            if let Some(p) = crate::proc::get(crate::proc::current_pid()) {
                p.ppid as u64
            } else {
                0
            }
        }
        SYS_SET_TID_ADDRESS => {
            CLEAR_CHILD_TID.store(a0, Ordering::Relaxed);
            crate::proc::current_pid() as u64
        }
        SYS_GETCWD => linux_getcwd(a0, a1),
        SYS_CHDIR => linux_chdir(a0),
        SYS_ARCH_PRCTL => 0,
        SYS_CLOCK_GETTIME => linux_clock_gettime(a0, a1),
        SYS_PRLIMIT64 => linux_prlimit64(a0, a1, a2, _a3),
        SYS_STATX => linux_statx(a0, a1, a2, _a3, _a4),
        SYS_EXIT_GROUP => loop {
            x86_64::instructions::hlt();
        },
        _ => neg_errno(EINVAL),
    }
}

/// Kernel-side smoke test for the Linux compatibility dispatcher.
pub fn selftest() {
    static MSG: &[u8] = b"linux-compat selftest: write/getpid/uname/clock_gettime\n";
    static MOTD_PATH: &[u8] = b"/etc/motd\0";
    static ROOT_PATH: &[u8] = b"/\0";
    static PROC_PATH: &[u8] = b"/proc\0";
    static REL_VERSION_PATH: &[u8] = b"version\0";
    static SELF_EXE_PATH: &[u8] = b"/proc/self/exe\0";
    static BUSYBOX_PATH: &[u8] = b"/bin/busybox\0";
    static DEV_NULL_PATH: &[u8] = b"/dev/null\0";
    static DEV_ZERO_PATH: &[u8] = b"/dev/zero\0";
    static DEV_TTY_PATH: &[u8] = b"/dev/tty\0";
    let mut uts = UtsName {
        sysname: [0; 65],
        nodename: [0; 65],
        release: [0; 65],
        version: [0; 65],
        machine: [0; 65],
        domainname: [0; 65],
    };
    let mut ts = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };

    unsafe {
        let _ = dispatch(SYS_WRITE, 1, MSG.as_ptr() as u64, MSG.len() as u64, 0, 0, 0);
        let pid = dispatch(SYS_GETPID, 0, 0, 0, 0, 0, 0);
        let ppid = dispatch(SYS_GETPPID, 0, 0, 0, 0, 0, 0);
        let motd_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            MOTD_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        );
        let mut motd = [0u8; 96];
        let motd_n = if (motd_fd as i64) < 0 {
            0usize
        } else {
            dispatch(
                SYS_READ,
                motd_fd,
                motd.as_mut_ptr() as u64,
                motd.len() as u64,
                0,
                0,
                0,
            ) as usize
        };
        if (motd_fd as i64) >= 0 {
            let _ = dispatch(SYS_CLOSE, motd_fd, 0, 0, 0, 0, 0);
        }
        let root_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            ROOT_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        );
        let mut dents = [0u8; 256];
        let dents_n = if (root_fd as i64) < 0 {
            0usize
        } else {
            dispatch(
                SYS_GETDENTS64,
                root_fd,
                dents.as_mut_ptr() as u64,
                dents.len() as u64,
                0,
                0,
                0,
            ) as usize
        };
        if (root_fd as i64) >= 0 {
            let _ = dispatch(SYS_CLOSE, root_fd, 0, 0, 0, 0, 0);
        }
        let _ = dispatch(SYS_CHDIR, PROC_PATH.as_ptr() as u64, 0, 0, 0, 0, 0);
        let rel_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            REL_VERSION_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        );
        let mut ver = [0u8; 96];
        let ver_n = if (rel_fd as i64) < 0 {
            0usize
        } else {
            dispatch(
                SYS_READ,
                rel_fd,
                ver.as_mut_ptr() as u64,
                ver.len() as u64,
                0,
                0,
                0,
            ) as usize
        };
        if (rel_fd as i64) >= 0 {
            let _ = dispatch(SYS_CLOSE, rel_fd, 0, 0, 0, 0, 0);
        }
        let _ = dispatch(SYS_UNAME, (&mut uts as *mut UtsName) as u64, 0, 0, 0, 0, 0);
        let mut exe = [0u8; 64];
        let exe_n = dispatch(
            SYS_READLINKAT,
            AT_FDCWD as u64,
            SELF_EXE_PATH.as_ptr() as u64,
            exe.as_mut_ptr() as u64,
            exe.len() as u64,
            0,
            0,
        ) as usize;
        let exec_ret = dispatch(
            SYS_EXECVE,
            BUSYBOX_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
            0,
        ) as i64;
        let fork_pid = dispatch(SYS_FORK, 0, 0, 0, 0, 0, 0) as i64;
        let mut wait_status = -1i32;
        let wait_nohang = if fork_pid > 0 {
            dispatch(SYS_WAIT4, 999_999, 0, 1, 0, 0, 0) as i64
        } else {
            -1
        };
        let wait_ret = if fork_pid > 0 {
            dispatch(
                SYS_WAIT4,
                fork_pid as u64,
                (&mut wait_status as *mut i32) as u64,
                0,
                0,
                0,
                0,
            ) as i64
        } else {
            -1
        };
        let t_before_sleep = dispatch(SYS_CLOCK_GETTIME, 0, (&mut ts as *mut Timespec) as u64, 0, 0, 0, 0);
        let mut req_sleep = Timespec {
            tv_sec: 0,
            tv_nsec: 20_000_000, // 20ms
        };
        let nanosleep_ret = dispatch(
            SYS_NANOSLEEP,
            (&mut req_sleep as *mut Timespec) as u64,
            0,
            0,
            0,
            0,
            0,
        ) as i64;
        let _ = dispatch(
            SYS_CLOCK_GETTIME,
            0,
            (&mut ts as *mut Timespec) as u64,
            0,
            0,
            0,
            0,
        );
        let prep = crate::proc::exec::last_prepared_exec();
        let dup_fd = dispatch(SYS_DUP, 1, 0, 0, 0, 0, 0) as i64;
        if dup_fd >= 0 {
            let _ = dispatch(SYS_WRITE, dup_fd as u64, b"dup-ok\n".as_ptr() as u64, 7, 0, 0, 0);
            let _ = dispatch(SYS_CLOSE, dup_fd as u64, 0, 0, 0, 0, 0);
        }
        let mut pfd = [-1i32; 2];
        let pipe_ret = dispatch(SYS_PIPE2, pfd.as_mut_ptr() as u64, 0, 0, 0, 0, 0) as i64;
        let mut pipe_read_n = -1i64;
        let mut poll_ret = -1i64;
        if pipe_ret == 0 {
            let _ = dispatch(SYS_WRITE, pfd[1] as u64, b"pi".as_ptr() as u64, 2, 0, 0, 0);
            let mut pe = PollFd {
                fd: pfd[0],
                events: fd::POLLIN as i16,
                revents: 0,
            };
            poll_ret = dispatch(SYS_POLL, (&mut pe as *mut PollFd) as u64, 1, 0, 0, 0, 0) as i64;
            let mut pbuf = [0u8; 4];
            pipe_read_n = dispatch(SYS_READ, pfd[0] as u64, pbuf.as_mut_ptr() as u64, 2, 0, 0, 0) as i64;
            let _ = dispatch(SYS_CLOSE, pfd[0] as u64, 0, 0, 0, 0, 0);
            let _ = dispatch(SYS_CLOSE, pfd[1] as u64, 0, 0, 0, 0, 0);
        }
        let mut old_mask = 0u64;
        let mut req_mask = 1u64 << 13;
        let sigpm_ret = dispatch(
            SYS_RT_SIGPROCMASK,
            0,
            (&mut req_mask as *mut u64) as u64,
            (&mut old_mask as *mut u64) as u64,
            8,
            0,
            0,
        ) as i64;
        let mut old_action = LinuxSigAction::empty();
        let new_action = LinuxSigAction {
            sa_handler: 1,
            sa_flags: 0,
            sa_restorer: 0,
            sa_mask: 0,
        };
        let sigact_ret = dispatch(
            SYS_RT_SIGACTION,
            13,
            (&new_action as *const LinuxSigAction) as u64,
            (&mut old_action as *mut LinuxSigAction) as u64,
            8,
            0,
            0,
        ) as i64;
        let dev_null_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            DEV_NULL_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        ) as i64;
        let dev_zero_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            DEV_ZERO_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        ) as i64;
        let dev_tty_fd = dispatch(
            SYS_OPENAT,
            AT_FDCWD as u64,
            DEV_TTY_PATH.as_ptr() as u64,
            0,
            0,
            0,
            0,
        ) as i64;
        let mut zero_buf = [1u8; 8];
        let dev_zero_read = if dev_zero_fd >= 0 {
            dispatch(
                SYS_READ,
                dev_zero_fd as u64,
                zero_buf.as_mut_ptr() as u64,
                zero_buf.len() as u64,
                0,
                0,
                0,
            ) as i64
        } else {
            -1
        };
        let dev_zero_first = zero_buf[0];
        if dev_null_fd >= 0 {
            let _ = dispatch(
                SYS_WRITE,
                dev_null_fd as u64,
                b"drop".as_ptr() as u64,
                4,
                0,
                0,
                0,
            );
            let _ = dispatch(SYS_CLOSE, dev_null_fd as u64, 0, 0, 0, 0, 0);
        }
        if dev_zero_fd >= 0 {
            let _ = dispatch(SYS_CLOSE, dev_zero_fd as u64, 0, 0, 0, 0, 0);
        }
        if dev_tty_fd >= 0 {
            let _ = dispatch(SYS_CLOSE, dev_tty_fd as u64, 0, 0, 0, 0, 0);
        }
        let (prep_entry, prep_pages, prep_segs, prep_rsp) = if let Some(p) = prep {
            (p.entry, p.mapped_pages, p.load_segments, p.initial_rsp)
        } else {
            (0, 0, 0, 0)
        };
        serial::print(format_args!(
            "linux-compat selftest ok: pid={} ppid={} uts.sysname={} time={}s motd='{}' dents={}B exe='{}' relver='{}' execve_ret={} prep_entry={:#x} prep_pages={} prep_segs={} prep_rsp={:#x} fork_pid={} wait_nohang={} wait_ret={} wait_status={} dup_fd={} pipe_ret={} pipe_read_n={} poll_ret={} sigpm_ret={} sigact_ret={} old_mask={:#x} devnull_fd={} devzero_read={} devzero_first={} devtty_fd={} nanosleep_ret={} t_before_sleep_ret={}\n",
            pid,
            ppid,
            core::str::from_utf8_unchecked(&uts.sysname[..5]),
            ts.tv_sec,
            core::str::from_utf8_unchecked(&motd[..motd_n]),
            dents_n,
            core::str::from_utf8_unchecked(&exe[..exe_n]),
            core::str::from_utf8_unchecked(&ver[..ver_n]),
            exec_ret,
            prep_entry,
            prep_pages,
            prep_segs,
            prep_rsp,
            fork_pid,
            wait_nohang,
            wait_ret,
            wait_status,
            dup_fd,
            pipe_ret,
            pipe_read_n,
            poll_ret,
            sigpm_ret,
            sigact_ret,
            old_mask,
            dev_null_fd,
            dev_zero_read,
            dev_zero_first,
            dev_tty_fd,
            nanosleep_ret,
            t_before_sleep as i64,
        ));
    }
}
