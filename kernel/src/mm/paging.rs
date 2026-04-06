//! Identity `OffsetPageTable` + manual 4 KiB mappings on top of boot page tables.
//!
//! Boot leaves the first 1 GiB identity-mapped with 2 MiB pages. Virtual `0x4000_0000` (start of
//! the second GiB under PML4[0]) is unmapped; we hang a new PD → PT chain off **PDPT[1]** and map
//! one page for a Phase 2 proof (allocate frames, install tables, read/write).

use x86_64::instructions::tlb;
use x86_64::registers::control::Cr3;
use x86_64::structures::paging::{OffsetPageTable, PageTable, PageTableFlags};
use x86_64::{PhysAddr, VirtAddr};

use super::frame::BitmapFrameAllocator;

/// Virtual page used for the Phase 2 mapping probe (first page in the 1–2 GiB window).
pub const PROBE_VIRT: u64 = 0x4000_0000;

/// Active PML4 as an `OffsetPageTable` with physical offset 0 (identity map from boot).
pub unsafe fn active_level_4_table() -> &'static mut PageTable {
    let (frame, _) = Cr3::read();
    let phys = frame.start_address();
    let virt = phys.as_u64() as *mut PageTable;
    &mut *virt
}

#[allow(dead_code)]
pub unsafe fn init_mapper() -> OffsetPageTable<'static> {
    let l4 = active_level_4_table();
    OffsetPageTable::new(l4, VirtAddr::new(0))
}

#[inline]
unsafe fn phys_to_pt_mut(phys: PhysAddr) -> *mut PageTable {
    phys.as_u64() as *mut PageTable
}

/// Zero a 4 KiB frame (identity-mapped physical address).
unsafe fn zero_frame(phys: PhysAddr) {
    core::ptr::write_bytes(phys.as_u64() as *mut u8, 0, 4096);
}

/// Allocate PD + PT + data frames; link **PDPT[1]** → PD → PT → data at [`PROBE_VIRT`].
///
/// # Safety
/// Boot page tables must be active; identity map must hold for all allocated physical frames.
pub unsafe fn map_probe_page(frames: &mut BitmapFrameAllocator) -> Result<(), &'static str> {
    let pd_frame = frames
        .allocate_frame()
        .ok_or("map_probe_page: no frame for PD")?;
    let pt_frame = frames
        .allocate_frame()
        .ok_or("map_probe_page: no frame for PT")?;
    let data_frame = frames
        .allocate_frame()
        .ok_or("map_probe_page: no frame for data page")?;

    let pd_phys = pd_frame.start_address();
    let pt_phys = pt_frame.start_address();
    let data_phys = data_frame.start_address();

    zero_frame(pd_phys);
    zero_frame(pt_phys);

    let l4 = active_level_4_table();
    let pdpt_phys = l4[0].addr();
    if !l4[0].flags().contains(PageTableFlags::PRESENT) {
        return Err("map_probe_page: PML4[0] not present");
    }
    if !l4[0].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let cur_addr = l4[0].addr();
        let cur_flags = l4[0].flags() | PageTableFlags::USER_ACCESSIBLE;
        l4[0].set_addr(cur_addr, cur_flags);
    }

    let pdpt = &mut *phys_to_pt_mut(pdpt_phys);
    if !pdpt[1].is_unused() {
        return Err("map_probe_page: PDPT[1] already in use");
    }

    let flags = PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::USER_ACCESSIBLE;
    pdpt[1].set_addr(pd_phys, flags);

    let pd = &mut *phys_to_pt_mut(pd_phys);
    pd[0].set_addr(pt_phys, flags);

    let pt = &mut *phys_to_pt_mut(pt_phys);
    pt[0].set_addr(
        data_phys,
        flags | PageTableFlags::GLOBAL,
    );

    tlb::flush(VirtAddr::new(PROBE_VIRT));
    Ok(())
}

/// Read/write the probe mapping to verify it is backed by RAM distinct from low identity map.
pub unsafe fn probe_mapped_page() -> (u64, u64) {
    let p = PROBE_VIRT as *mut u64;
    let wrote = 0xCAFE_BABE_DEAD_0000u64;
    core::ptr::write_volatile(p, wrote);
    let read = core::ptr::read_volatile(p);
    (wrote, read)
}

/// Temporarily allow Ring 3 access to the identity-mapped 2 MiB region containing `virt`.
///
/// This is a bring-up helper for early userspace stubs linked into low memory.
pub unsafe fn allow_user_access_for_identity_2m(virt: u64) -> Result<(), &'static str> {
    let l4 = active_level_4_table();
    if !l4[0].flags().contains(PageTableFlags::PRESENT) {
        return Err("allow_user_access: PML4[0] missing");
    }
    if !l4[0].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let a = l4[0].addr();
        let f = l4[0].flags() | PageTableFlags::USER_ACCESSIBLE;
        l4[0].set_addr(a, f);
    }
    let pdpt = &mut *phys_to_pt_mut(l4[0].addr());
    if !pdpt[0].flags().contains(PageTableFlags::PRESENT) {
        return Err("allow_user_access: PDPT[0] missing");
    }
    if !pdpt[0].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let a = pdpt[0].addr();
        let f = pdpt[0].flags() | PageTableFlags::USER_ACCESSIBLE;
        pdpt[0].set_addr(a, f);
    }
    let pd = &mut *phys_to_pt_mut(pdpt[0].addr());
    let pd_index = ((virt >> 21) & 0x1ff) as usize;
    if !pd[pd_index].flags().contains(PageTableFlags::PRESENT) {
        return Err("allow_user_access: target PDE missing");
    }
    if !pd[pd_index].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let a = pd[pd_index].addr();
        let f = pd[pd_index].flags() | PageTableFlags::USER_ACCESSIBLE;
        pd[pd_index].set_addr(a, f);
    }
    tlb::flush(VirtAddr::new(virt));
    Ok(())
}

/// Map one user-accessible anonymous 4KiB page in the existing PDPT[1]/PD[0]/PT chain.
///
/// Valid range: 0x4000_1000 .. 0x401f_ffff (same 2 MiB window as probe, excluding page 0).
pub unsafe fn map_user_anon_page(
    frames: &mut BitmapFrameAllocator,
    virt: u64,
) -> Result<(), &'static str> {
    if virt < (PROBE_VIRT + 0x1000) || virt >= (PROBE_VIRT + 0x20_0000) || (virt & 0xfff) != 0 {
        return Err("map_user_anon_page: virtual address out of user anon window");
    }

    let l4 = active_level_4_table();
    if !l4[0].flags().contains(PageTableFlags::PRESENT) {
        return Err("map_user_anon_page: PML4[0] missing");
    }
    if !l4[0].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let cur_addr = l4[0].addr();
        let cur_flags = l4[0].flags() | PageTableFlags::USER_ACCESSIBLE;
        l4[0].set_addr(cur_addr, cur_flags);
    }
    let pdpt = &mut *phys_to_pt_mut(l4[0].addr());
    if !pdpt[1].flags().contains(PageTableFlags::PRESENT) {
        return Err("map_user_anon_page: PDPT[1] missing");
    }
    if !pdpt[1].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let cur_addr = pdpt[1].addr();
        let cur_flags = pdpt[1].flags() | PageTableFlags::USER_ACCESSIBLE;
        pdpt[1].set_addr(cur_addr, cur_flags);
    }
    let pd = &mut *phys_to_pt_mut(pdpt[1].addr());
    if !pd[0].flags().contains(PageTableFlags::PRESENT) {
        return Err("map_user_anon_page: PD[0] missing");
    }
    if !pd[0].flags().contains(PageTableFlags::USER_ACCESSIBLE) {
        let cur_addr = pd[0].addr();
        let cur_flags = pd[0].flags() | PageTableFlags::USER_ACCESSIBLE;
        pd[0].set_addr(cur_addr, cur_flags);
    }
    let pt = &mut *phys_to_pt_mut(pd[0].addr());

    let page_index = ((virt - PROBE_VIRT) >> 12) as usize;
    if !pt[page_index].is_unused() {
        // Already mapped: treat as success for idempotent behavior.
        return Ok(());
    }

    let frame = frames
        .allocate_frame()
        .ok_or("map_user_anon_page: out of physical frames")?;
    let phys = frame.start_address();
    zero_frame(phys);

    let flags =
        PageTableFlags::PRESENT | PageTableFlags::WRITABLE | PageTableFlags::USER_ACCESSIBLE;
    pt[page_index].set_addr(phys, flags);
    tlb::flush(VirtAddr::new(virt));
    Ok(())
}
