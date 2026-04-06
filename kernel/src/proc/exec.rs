//! Minimal execve image preparation for Linux-compat bring-up.
//!
//! We parse ELF64, map/load PT_LOAD segments into the current address space,
//! and record launch metadata. Final context switch is still pending.
use core::cell::SyncUnsafeCell;

use crate::{elf, fs::vfs, mm};

// Linux errno numbers we return as negative values in syscall layer.
const ENOENT: i64 = 2;
const ENOMEM: i64 = 12;
const EINVAL: i64 = 22;
const ENOEXEC: i64 = 8;
const ENOSYS: i64 = 38;

const USER_EXEC_BASE: u64 = mm::PROBE_VIRT + 0x1000;
const USER_EXEC_END: u64 = mm::PROBE_VIRT + 0x20_0000;
const USER_STACK_TOP: u64 = USER_EXEC_END - 0x1000;
const USER_STACK_SIZE: u64 = 0x4000;

#[derive(Clone, Copy, Debug)]
pub struct PreparedExec {
    pub entry: u64,
    pub mapped_pages: u64,
    pub load_segments: u16,
    pub initial_rsp: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct ExecTransition {
    pub rip: u64,
    pub user_rsp: u64,
}

static LAST_PREPARED_EXEC: SyncUnsafeCell<Option<PreparedExec>> = SyncUnsafeCell::new(None);
static PENDING_EXEC_TRANSITION: SyncUnsafeCell<Option<ExecTransition>> = SyncUnsafeCell::new(None);

fn resolve_path(path: &str) -> Result<vfs::NodeId, i64> {
    if !path.starts_with('/') {
        return Err(EINVAL);
    }
    vfs::lookup(path).ok_or(ENOENT)
}

fn map_pages_for_range(start: u64, size: u64) -> Result<u64, i64> {
    if size == 0 {
        return Ok(0);
    }
    let first = start & !0xfff;
    let last = start
        .checked_add(size)
        .and_then(|v| v.checked_sub(1))
        .ok_or(ENOEXEC)?;
    let end_inclusive = last & !0xfff;

    if first < USER_EXEC_BASE || end_inclusive >= USER_EXEC_END {
        return Err(ENOEXEC);
    }

    let frames_slot = mm::FRAMES.get();
    let Some(frames) = (unsafe { &mut *frames_slot }).as_mut() else {
        return Err(ENOSYS);
    };

    let mut v = first;
    let mut pages = 0u64;
    loop {
        unsafe { mm::map_user_anon_page(frames, v).map_err(|_| ENOMEM)? };
        pages += 1;
        if v == end_inclusive {
            break;
        }
        v = v.saturating_add(0x1000);
    }
    Ok(pages)
}

fn write_u64_user(ptr: u64, val: u64) {
    unsafe {
        (ptr as *mut u64).write(val);
    }
}

fn build_initial_user_stack(path: &str) -> Result<(u64, u64), i64> {
    // Reserve + map a simple fixed stack region near the top of the current user window.
    let stack_base = USER_STACK_TOP.checked_sub(USER_STACK_SIZE).ok_or(ENOEXEC)?;
    let mapped = map_pages_for_range(stack_base, USER_STACK_SIZE)?;

    let mut rsp = USER_STACK_TOP;
    let path_bytes = path.as_bytes();
    let str_len = path_bytes.len().saturating_add(1);
    rsp = rsp.checked_sub(str_len as u64).ok_or(ENOEXEC)?;
    let arg0_ptr = rsp;
    unsafe {
        core::ptr::copy_nonoverlapping(path_bytes.as_ptr(), arg0_ptr as *mut u8, path_bytes.len());
        (arg0_ptr as *mut u8).add(path_bytes.len()).write(0);
    }

    // SysV x86_64 ABI prefers 16-byte alignment at process entry.
    rsp &= !0xf;
    rsp = rsp.checked_sub(8).ok_or(ENOEXEC)?; // NULL envp
    write_u64_user(rsp, 0);
    rsp = rsp.checked_sub(8).ok_or(ENOEXEC)?; // argv[1] = NULL
    write_u64_user(rsp, 0);
    rsp = rsp.checked_sub(8).ok_or(ENOEXEC)?; // argv[0] -> path
    write_u64_user(rsp, arg0_ptr);
    rsp = rsp.checked_sub(8).ok_or(ENOEXEC)?; // argc = 1
    write_u64_user(rsp, 1);

    Ok((rsp, mapped))
}

/// Parse ELF and stage loadable segments into mapped user pages.
///
/// This keeps execution semantics Linux-like (load segments, zero bss) but does not
/// yet perform the final task image switch into ring 3.
pub fn prepare_exec_image(path: &str) -> Result<PreparedExec, i64> {
    let node = resolve_path(path)?;
    let data = vfs::file_data(node).ok_or(ENOEXEC)?;
    let hdr = match elf::parse_header(data) {
        Ok(h) => h,
        Err(_) => return Err(ENOEXEC),
    };
    if hdr.e_entry < USER_EXEC_BASE || hdr.e_entry >= USER_EXEC_END {
        return Err(ENOEXEC);
    }

    let mut mapped_pages = 0u64;
    let mut load_segments = 0u16;
    for i in 0..hdr.e_phnum as usize {
        let ph = match elf::parse_program_header(data, &hdr, i) {
            Ok(p) => p,
            Err(_) => return Err(ENOEXEC),
        };
        if ph.p_type != elf::PT_LOAD {
            continue;
        }
        load_segments = load_segments.saturating_add(1);

        if ph.p_memsz == 0 {
            continue;
        }
        let seg_start = ph.p_vaddr;
        let seg_mem = ph.p_memsz;
        mapped_pages = mapped_pages.saturating_add(map_pages_for_range(seg_start, seg_mem)?);

        // Copy file-backed bytes.
        if ph.p_filesz != 0 {
            let src_start = ph.p_offset as usize;
            let src_end = src_start.saturating_add(ph.p_filesz as usize);
            if src_end > data.len() {
                return Err(ENOEXEC);
            }
            let dst = seg_start as *mut u8;
            unsafe {
                core::ptr::copy_nonoverlapping(data[src_start..src_end].as_ptr(), dst, ph.p_filesz as usize);
            }
        }
        // Zero bss tail (`p_memsz - p_filesz`).
        if ph.p_memsz > ph.p_filesz {
            let zptr = (seg_start + ph.p_filesz) as *mut u8;
            let zlen = (ph.p_memsz - ph.p_filesz) as usize;
            unsafe {
                core::ptr::write_bytes(zptr, 0, zlen);
            }
        }
    }

    if load_segments == 0 {
        return Err(ENOEXEC);
    }

    let (initial_rsp, stack_pages) = build_initial_user_stack(path)?;
    mapped_pages = mapped_pages.saturating_add(stack_pages);

    let prepared = PreparedExec {
        entry: hdr.e_entry,
        mapped_pages,
        load_segments,
        initial_rsp,
    };
    unsafe {
        *LAST_PREPARED_EXEC.get() = Some(prepared);
        *PENDING_EXEC_TRANSITION.get() = Some(ExecTransition {
            rip: prepared.entry,
            user_rsp: prepared.initial_rsp,
        });
    }
    Ok(prepared)
}

pub fn last_prepared_exec() -> Option<PreparedExec> {
    unsafe { *LAST_PREPARED_EXEC.get() }
}

pub fn take_exec_transition() -> Option<ExecTransition> {
    unsafe { (*PENDING_EXEC_TRANSITION.get()).take() }
}

#[allow(dead_code)]
pub fn clear_exec_transition() {
    unsafe {
        *PENDING_EXEC_TRANSITION.get() = None;
    }
}
