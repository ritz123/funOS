//! Physical frames (bitmap), identity `OffsetPageTable`, and kernel heap.
use core::cell::SyncUnsafeCell;

pub mod frame;
pub mod heap;
pub mod paging;

pub use frame::BitmapFrameAllocator;
pub use heap::init_heap;
pub use paging::{
    allow_user_access_for_identity_2m, map_probe_page, map_user_anon_page, probe_mapped_page,
    PROBE_VIRT,
};

/// Global physical frame allocator (filled from Multiboot2 memory map).
pub static FRAMES: SyncUnsafeCell<Option<BitmapFrameAllocator>> = SyncUnsafeCell::new(None);
