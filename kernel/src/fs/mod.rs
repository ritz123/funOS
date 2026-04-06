//! Filesystem/VFS scaffolding entry point.

pub mod fd;
pub mod initramfs;
pub mod vfs;

/// Parse a CPIO newc archive and install known files into VFS overrides.
pub fn mount_initramfs(archive: &[u8]) -> Result<usize, &'static str> {
    let mut installed = 0usize;
    initramfs::iter(archive, |e| {
        let mut p = e.name;
        if let Some(rest) = p.strip_prefix("./") {
            p = rest;
        }
        let mut full_buf = [0u8; 256];
        let path = if p.starts_with('/') {
            p
        } else {
            let b = p.as_bytes();
            if b.len() + 1 >= full_buf.len() {
                return;
            }
            full_buf[0] = b'/';
            let mut i = 0usize;
            while i < b.len() {
                full_buf[i + 1] = b[i];
                i += 1;
            }
            match core::str::from_utf8(&full_buf[..(b.len() + 1)]) {
                Ok(s) => s,
                Err(_) => return,
            }
        };
        if vfs::install_initramfs_file(path, e.data) {
            installed = installed.saturating_add(1);
        }
    })?;
    Ok(installed)
}
