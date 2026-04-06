//! Minimal CPIO `newc` parser scaffolding for initramfs bring-up.
#![allow(dead_code)]

const NEWC_MAGIC: &[u8; 6] = b"070701";

#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub name: &'a str,
    pub mode: u32,
    pub size: u32,
    pub data: &'a [u8],
}

fn parse_hex_u32(s: &[u8]) -> Option<u32> {
    if s.len() != 8 {
        return None;
    }
    let mut v = 0u32;
    for b in s {
        let d = match *b {
            b'0'..=b'9' => (b - b'0') as u32,
            b'a'..=b'f' => (b - b'a' + 10) as u32,
            b'A'..=b'F' => (b - b'A' + 10) as u32,
            _ => return None,
        };
        v = (v << 4) | d;
    }
    Some(v)
}

#[inline]
fn align4(x: usize) -> usize {
    (x + 3) & !3
}

/// Iterate over CPIO `newc` archive entries.
pub fn iter<'a>(archive: &'a [u8], mut f: impl FnMut(Entry<'a>)) -> Result<(), &'static str> {
    let mut off = 0usize;
    while off + 110 <= archive.len() {
        let hdr = &archive[off..off + 110];
        if &hdr[0..6] != NEWC_MAGIC {
            return Err("initramfs: bad newc magic");
        }
        let mode = parse_hex_u32(&hdr[14..22]).ok_or("initramfs: bad mode")?;
        let file_size = parse_hex_u32(&hdr[54..62]).ok_or("initramfs: bad size")? as usize;
        let name_size = parse_hex_u32(&hdr[94..102]).ok_or("initramfs: bad namesize")? as usize;

        let name_off = off + 110;
        let name_end = name_off + name_size;
        if name_end > archive.len() || name_size == 0 {
            return Err("initramfs: bad name bounds");
        }
        let raw_name = &archive[name_off..name_end - 1]; // exclude trailing NUL
        let name = core::str::from_utf8(raw_name).map_err(|_| "initramfs: non-utf8 name")?;

        let data_off = align4(name_end);
        let data_end = data_off + file_size;
        if data_end > archive.len() {
            return Err("initramfs: bad data bounds");
        }

        if name == "TRAILER!!!" {
            return Ok(());
        }

        f(Entry {
            name,
            mode,
            size: file_size as u32,
            data: &archive[data_off..data_end],
        });

        off = align4(data_end);
    }
    Ok(())
}
