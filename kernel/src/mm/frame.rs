//! Bitmap over physical 4KiB frames (first `FRAME_COUNT_MAX` frames).
use x86_64::structures::paging::{FrameAllocator, PageSize, PhysFrame, Size4KiB};
use x86_64::PhysAddr;

/// Enough bits for 512 MiB of RAM (131072 frames).
const FRAME_BYTES: usize = 131072 / 8;

/// First physical frame index we may allocate (avoid clobbering low conventional / boot).
const MIN_ALLOC_PHYS: u64 = 16 * 1024 * 1024;

/// Upper bound of RAM this bitmap can represent (512 MiB at 4 KiB frames).
const BITMAP_RAM_END: u64 = (FRAME_BYTES * 8) as u64 * Size4KiB::SIZE;

pub struct BitmapFrameAllocator {
    bitmap: [u8; FRAME_BYTES],
}

impl BitmapFrameAllocator {
    pub const fn new() -> Self {
        Self {
            bitmap: [0xFF; FRAME_BYTES],
        }
    }

    /// Conservative bring-up: mark 16 MiB … end of bitmap range as free.
    ///
    /// We do not walk the Multiboot2 memory map here: `multiboot2` builds a `TagIter` over the
    /// MBI payload that **asserts** 8-byte alignment; some GRUB builds place the structure on a
    /// 4-byte boundary, which aborts before `panic_handler` runs. A fixed window matches typical
    /// QEMU RAM and this bitmap’s capacity.
    ///
    /// **Stack:** this struct is ~16 KiB; the boot stack must be large enough (see `linker.ld`).
    pub fn init_for_boot(&mut self) {
        self.bitmap.fill(0xFF);
        self.mark_range_free(MIN_ALLOC_PHYS, BITMAP_RAM_END);
    }

    fn mark_range_free(&mut self, start: u64, end: u64) {
        if end <= start {
            return;
        }
        let p = Size4KiB::SIZE;
        let mut addr = (start + p - 1) & !(p - 1);
        let end = end & !(p - 1);
        while addr + p <= end {
            if addr >= MIN_ALLOC_PHYS {
                let fi = (addr / p) as usize;
                if fi < FRAME_BYTES * 8 {
                    self.mark_free(fi);
                }
            }
            addr += p;
        }
    }

    fn mark_free(&mut self, frame: usize) {
        let (byte, bit) = (frame / 8, frame % 8);
        if byte < self.bitmap.len() {
            self.bitmap[byte] &= !(1 << bit);
        }
    }

    fn mark_used(&mut self, frame: usize) {
        let (byte, bit) = (frame / 8, frame % 8);
        if byte < self.bitmap.len() {
            self.bitmap[byte] |= 1 << bit;
        }
    }

    fn is_free(&self, frame: usize) -> bool {
        let (byte, bit) = (frame / 8, frame % 8);
        if byte >= self.bitmap.len() {
            return false;
        }
        self.bitmap[byte] & (1 << bit) == 0
    }

    /// Mark every 4 KiB frame overlapping `[start, end)` as used (for kernel image, MMIO, etc.).
    pub fn reserve_physical_range(&mut self, start: u64, end: u64) {
        if end <= start {
            return;
        }
        let page = Size4KiB::SIZE;
        let mut a = start & !(page - 1);
        let end = (end + page - 1) & !(page - 1);
        while a < end {
            let fi = (a / page) as usize;
            if fi < self.bitmap.len() * 8 {
                self.mark_used(fi);
            }
            a += page;
        }
    }

    pub fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
        let max = self.bitmap.len() * 8;
        for i in 0..max {
            if self.is_free(i) {
                self.mark_used(i);
                let addr = PhysAddr::new((i as u64) * Size4KiB::SIZE);
                return Some(PhysFrame::containing_address(addr));
            }
        }
        None
    }

    #[allow(dead_code)]
    pub fn deallocate_frame(&mut self, frame: PhysFrame<Size4KiB>) {
        let idx = (frame.start_address().as_u64() / Size4KiB::SIZE) as usize;
        self.mark_free(idx);
    }
}

unsafe impl FrameAllocator<Size4KiB> for BitmapFrameAllocator {
    fn allocate_frame(&mut self) -> Option<PhysFrame<Size4KiB>> {
        BitmapFrameAllocator::allocate_frame(self)
    }
}
