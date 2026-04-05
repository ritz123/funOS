//! Identity-mapped `OffsetPageTable` (virtual 0 == physical 0) for extra mappings.
#![allow(dead_code)]
use x86_64::registers::control::Cr3;
use x86_64::structures::paging::OffsetPageTable;
use x86_64::structures::paging::PageTable;
use x86_64::VirtAddr;

/// Active PML4 as an `OffsetPageTable` with physical offset 0 (identity map from boot).
pub unsafe fn active_level_4_table() -> &'static mut PageTable {
    let (frame, _) = Cr3::read();
    let phys = frame.start_address();
    let virt = phys.as_u64() as *mut PageTable;
    &mut *virt
}

pub unsafe fn init_mapper() -> OffsetPageTable<'static> {
    let l4 = active_level_4_table();
    OffsetPageTable::new(l4, VirtAddr::new(0))
}
