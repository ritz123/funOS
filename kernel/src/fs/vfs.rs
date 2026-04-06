//! Tiny read-only VFS shim backed by in-kernel static files/directories.
use alloc::boxed::Box;
use alloc::vec::Vec;
use core::cell::SyncUnsafeCell;

pub type NodeId = u16;

pub const S_IFDIR: u32 = 0o040000;
pub const S_IFREG: u32 = 0o100000;
pub const S_IRUSR: u32 = 0o0400;
pub const S_IWUSR: u32 = 0o0200;
pub const S_IRGRP: u32 = 0o0040;
pub const S_IROTH: u32 = 0o0004;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File,
    Dir,
}

#[derive(Clone, Copy, Debug)]
pub struct StatLite {
    pub ino: u64,
    pub mode: u32,
    pub nlink: u64,
    pub size: u64,
}

#[derive(Clone, Copy)]
struct Node {
    path: &'static str,
    kind: NodeKind,
    data: &'static [u8],
}

static INITRAMFS_BUSYBOX: SyncUnsafeCell<Option<&'static [u8]>> = SyncUnsafeCell::new(None);
static INITRAMFS_MOTD: SyncUnsafeCell<Option<&'static [u8]>> = SyncUnsafeCell::new(None);

static FILE_ETC_MOTD: &[u8] = b"Welcome to FunOS linux-compat bring-up.\n";
static FILE_PROC_VERSION: &[u8] = b"FunOS 0.1.0 linux-compat-bootstrap x86_64\n";
// Minimal executable ELF64 image (header + one PT_LOAD segment).
// It prints "ELF exec image entered\n" and then exits via int 0x80.
// This is a bootstrap stand-in until a real initramfs-backed busybox is loaded.
static FILE_BIN_BUSYBOX: &[u8] = &[
    // Elf64_Ehdr (64 bytes)
    0x7f, b'E', b'L', b'F', 0x02, 0x01, 0x01, 0x00, 0, 0, 0, 0, 0, 0, 0, 0, // e_ident
    0x02, 0x00, // e_type = ET_EXEC
    0x3e, 0x00, // e_machine = EM_X86_64
    0x01, 0x00, 0x00, 0x00, // e_version
    0x00, 0x10, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, // e_entry = 0x40001000
    0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // e_phoff = 64
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // e_shoff = 0
    0x00, 0x00, 0x00, 0x00, // e_flags
    0x40, 0x00, // e_ehsize = 64
    0x38, 0x00, // e_phentsize = 56
    0x01, 0x00, // e_phnum = 1
    0x00, 0x00, // e_shentsize = 0
    0x00, 0x00, // e_shnum = 0
    0x00, 0x00, // e_shstrndx = 0
    // Elf64_Phdr (56 bytes)
    0x01, 0x00, 0x00, 0x00, // p_type = PT_LOAD
    0x05, 0x00, 0x00, 0x00, // p_flags = R|X
    0x78, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // p_offset = 0x78
    0x00, 0x10, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, // p_vaddr = 0x40001000
    0x00, 0x10, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, // p_paddr = 0x40001000
    0x57, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // p_filesz = 0x57
    0x57, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // p_memsz = 0x57
    0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // p_align = 0x1000
    // Segment payload at file offset 0x78, mapped at vaddr 0x40001000:
    // write(1, 0x40001040, 23); exit_group(0)
    0x48, 0xc7, 0xc0, 0x01, 0x00, 0x00, 0x00, // mov rax, 1
    0x48, 0xc7, 0xc7, 0x01, 0x00, 0x00, 0x00, // mov rdi, 1
    0x48, 0xbe, 0x40, 0x10, 0x00, 0x40, 0x00, 0x00, 0x00, 0x00, // movabs rsi, 0x40001040
    0x48, 0xc7, 0xc2, 0x17, 0x00, 0x00, 0x00, // mov rdx, 23
    0xcd, 0x80, // int 0x80
    0x48, 0x31, 0xff, // xor rdi, rdi
    0x48, 0xc7, 0xc0, 0xe7, 0x00, 0x00, 0x00, // mov rax, 231
    0xcd, 0x80, // int 0x80
    0xeb, 0xfe, // jmp $
    // Padding to message at +0x40 from segment start.
    0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
    0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
    // "ELF exec image entered\n"
    0x45, 0x4c, 0x46, 0x20, 0x65, 0x78, 0x65, 0x63, 0x20, 0x69, 0x6d, 0x61,
    0x67, 0x65, 0x20, 0x65, 0x6e, 0x74, 0x65, 0x72, 0x65, 0x64, 0x0a,
];

const NODES: [Node; 12] = [
    Node {
        path: "/",
        kind: NodeKind::Dir,
        data: &[],
    },
    Node {
        path: "/etc",
        kind: NodeKind::Dir,
        data: &[],
    },
    Node {
        path: "/proc",
        kind: NodeKind::Dir,
        data: &[],
    },
    Node {
        path: "/bin",
        kind: NodeKind::Dir,
        data: &[],
    },
    Node {
        path: "/dev",
        kind: NodeKind::Dir,
        data: &[],
    },
    Node {
        path: "/dev/console",
        kind: NodeKind::File,
        data: &[],
    },
    Node {
        path: "/dev/tty",
        kind: NodeKind::File,
        data: &[],
    },
    Node {
        path: "/dev/null",
        kind: NodeKind::File,
        data: &[],
    },
    Node {
        path: "/dev/zero",
        kind: NodeKind::File,
        data: &[],
    },
    Node {
        path: "/etc/motd",
        kind: NodeKind::File,
        data: FILE_ETC_MOTD,
    },
    Node {
        path: "/proc/version",
        kind: NodeKind::File,
        data: FILE_PROC_VERSION,
    },
    Node {
        path: "/bin/busybox",
        kind: NodeKind::File,
        data: FILE_BIN_BUSYBOX,
    },
];

#[inline]
fn node(idx: NodeId) -> Option<Node> {
    NODES.get(idx as usize).copied()
}

fn maybe_override_data(path: &str) -> Option<&'static [u8]> {
    unsafe {
        match path {
            "/bin/busybox" => (*INITRAMFS_BUSYBOX.get()).as_ref().copied(),
            "/etc/motd" => (*INITRAMFS_MOTD.get()).as_ref().copied(),
            _ => None,
        }
    }
}

fn node_data(n: Node) -> &'static [u8] {
    maybe_override_data(n.path).unwrap_or(n.data)
}

fn basename(path: &str) -> &str {
    if path == "/" {
        return "/";
    }
    path.rsplit('/').next().unwrap_or(path)
}

fn parent_of(path: &str) -> &str {
    if path == "/" {
        return "/";
    }
    if let Some((head, _)) = path.rsplit_once('/') {
        if head.is_empty() {
            "/"
        } else {
            head
        }
    } else {
        "/"
    }
}

pub fn lookup(path: &str) -> Option<NodeId> {
    let mut i = 0usize;
    while i < NODES.len() {
        if NODES[i].path == path {
            return Some(i as NodeId);
        }
        i += 1;
    }
    None
}

pub fn kind(id: NodeId) -> Option<NodeKind> {
    node(id).map(|n| n.kind)
}

pub fn stat(id: NodeId) -> Option<StatLite> {
    let n = node(id)?;
    let mode = match n.kind {
        NodeKind::Dir => S_IFDIR | S_IRUSR | S_IWUSR | S_IRGRP | S_IROTH,
        NodeKind::File => S_IFREG | S_IRUSR | S_IRGRP | S_IROTH,
    };
    Some(StatLite {
        ino: (id as u64) + 1,
        mode,
        nlink: 1,
        size: node_data(n).len() as u64,
    })
}

pub fn read_at(id: NodeId, offset: usize, dst: *mut u8, count: usize) -> usize {
    let Some(n) = node(id) else {
        return 0;
    };
    if n.kind != NodeKind::File || count == 0 {
        return 0;
    }
    let data = node_data(n);
    if offset >= data.len() {
        return 0;
    }
    let nbytes = core::cmp::min(count, data.len() - offset);
    unsafe {
        core::ptr::copy_nonoverlapping(data.as_ptr().add(offset), dst, nbytes);
    }
    nbytes
}

pub fn file_data(id: NodeId) -> Option<&'static [u8]> {
    let n = node(id)?;
    if n.kind != NodeKind::File {
        return None;
    }
    Some(node_data(n))
}

pub fn list_dir(id: NodeId, start: usize, out: &mut [NodeId]) -> usize {
    let Some(cur) = node(id) else {
        return 0;
    };
    if cur.kind != NodeKind::Dir {
        return 0;
    }
    let mut seen = 0usize;
    let mut wrote = 0usize;
    let mut i = 0usize;
    while i < NODES.len() {
        let p = NODES[i].path;
        if p != "/" && parent_of(p) == cur.path {
            if seen >= start && wrote < out.len() {
                out[wrote] = i as NodeId;
                wrote += 1;
            }
            seen += 1;
        }
        i += 1;
    }
    wrote
}

pub fn name(id: NodeId) -> Option<&'static str> {
    node(id).map(|n| basename(n.path))
}

fn install_override(slot: &SyncUnsafeCell<Option<&'static [u8]>>, data: &[u8]) -> bool {
    let mut v = Vec::new();
    if v.try_reserve_exact(data.len()).is_err() {
        return false;
    }
    v.extend_from_slice(data);
    let leaked: &'static [u8] = Box::leak(v.into_boxed_slice());
    unsafe {
        *slot.get() = Some(leaked);
    }
    true
}

/// Install data from initramfs for known files.
pub fn install_initramfs_file(path: &str, data: &[u8]) -> bool {
    match path {
        "/bin/busybox" => install_override(&INITRAMFS_BUSYBOX, data),
        "/etc/motd" => install_override(&INITRAMFS_MOTD, data),
        _ => false,
    }
}
