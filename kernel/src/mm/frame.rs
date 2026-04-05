//! Bitmap over physical 4KiB frames (first `FRAME_COUNT_MAX` frames).
use multiboot2::{BootInformation, MemoryAreaType};
use x86_64::structures::paging::{FrameAllocator, PageSize, PhysFrame, Size4KiB};
use x86_64::PhysAddr;

/// Enough bits for 512 MiB of RAM (131072 frames).
const FRAME_BYTES: usize = 131072 / 8;

pub struct BitmapFrameAllocator {
    bitmap: [u8; FRAME_BYTES],
}

impl BitmapFrameAllocator {
    pub const fn new() -> Self {
        Self {
            bitmap: [0xFF; FRAME_BYTES],
        }
    }

    /// Mark everything reserved, then free usable RAM from 16 MiB upward (kernel / boot below).
    pub fn init_from_multiboot(&mut self, info: &BootInformation) {
        self.bitmap.fill(0xFF);
        let Some(tag) = info.memory_map_tag() else {
            return;
        };
        for area in tag.memory_areas() {
            if area.typ() != MemoryAreaType::Available {
                continue;
            }
            let mut addr = area.start_address();
            let end = area.end_address();
            while addr + Size4KiB::SIZE <= end {
                if addr >= 16 * 1024 * 1024 {
                    let fi = (addr / Size4KiB::SIZE) as usize;
                    if fi < FRAME_BYTES * 8 {
                        self.mark_free(fi);
                    }
                }
                addr += Size4KiB::SIZE;
            }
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
