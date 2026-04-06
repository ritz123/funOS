//! Minimal ELF64 parsing helpers for future user-program loading.
#![allow(dead_code)]

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Elf64Ehdr {
    pub e_ident: [u8; 16],
    pub e_type: u16,
    pub e_machine: u16,
    pub e_version: u32,
    pub e_entry: u64,
    pub e_phoff: u64,
    pub e_shoff: u64,
    pub e_flags: u32,
    pub e_ehsize: u16,
    pub e_phentsize: u16,
    pub e_phnum: u16,
    pub e_shentsize: u16,
    pub e_shnum: u16,
    pub e_shstrndx: u16,
}

pub const ELF_MAGIC: [u8; 4] = [0x7f, b'E', b'L', b'F'];
pub const ELFCLASS64: u8 = 2;
pub const ELFDATA2LSB: u8 = 1;
pub const EM_X86_64: u16 = 62;
pub const PT_LOAD: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Elf64Phdr {
    pub p_type: u32,
    pub p_flags: u32,
    pub p_offset: u64,
    pub p_vaddr: u64,
    pub p_paddr: u64,
    pub p_filesz: u64,
    pub p_memsz: u64,
    pub p_align: u64,
}

pub fn parse_header(image: &[u8]) -> Result<Elf64Ehdr, &'static str> {
    if image.len() < core::mem::size_of::<Elf64Ehdr>() {
        return Err("ELF image too small");
    }
    let hdr = unsafe { *(image.as_ptr() as *const Elf64Ehdr) };
    validate_header(&hdr)?;
    Ok(hdr)
}

pub fn validate_header(hdr: &Elf64Ehdr) -> Result<(), &'static str> {
    if hdr.e_ident[0..4] != ELF_MAGIC {
        return Err("bad ELF magic");
    }
    if hdr.e_ident[4] != ELFCLASS64 {
        return Err("ELF is not 64-bit");
    }
    if hdr.e_ident[5] != ELFDATA2LSB {
        return Err("ELF is not little-endian");
    }
    if hdr.e_machine != EM_X86_64 {
        return Err("ELF is not x86_64");
    }
    if hdr.e_phoff == 0 || hdr.e_phnum == 0 {
        return Err("ELF has no program headers");
    }
    if hdr.e_phentsize as usize != core::mem::size_of::<Elf64Phdr>() {
        return Err("unsupported program header size");
    }
    Ok(())
}

pub fn parse_program_header(image: &[u8], hdr: &Elf64Ehdr, index: usize) -> Result<Elf64Phdr, &'static str> {
    if index >= hdr.e_phnum as usize {
        return Err("program header index out of range");
    }
    let off = hdr.e_phoff as usize + index * core::mem::size_of::<Elf64Phdr>();
    let end = off + core::mem::size_of::<Elf64Phdr>();
    if end > image.len() {
        return Err("program header out of bounds");
    }
    let ph = unsafe { *(image[off..end].as_ptr() as *const Elf64Phdr) };
    if ph.p_filesz > ph.p_memsz {
        return Err("invalid segment: filesz > memsz");
    }
    let seg_end = ph.p_offset.saturating_add(ph.p_filesz);
    if seg_end as usize > image.len() {
        return Err("segment data out of bounds");
    }
    Ok(ph)
}

pub fn count_load_segments(image: &[u8], hdr: &Elf64Ehdr) -> Result<usize, &'static str> {
    let mut n = 0usize;
    for i in 0..hdr.e_phnum as usize {
        let ph = parse_program_header(image, hdr, i)?;
        if ph.p_type == PT_LOAD {
            n += 1;
        }
    }
    Ok(n)
}
