//! Physical frames (bitmap), identity `OffsetPageTable`, and kernel heap.
pub mod frame;
pub mod heap;
pub mod paging;

pub use frame::BitmapFrameAllocator;
pub use heap::init_heap;

/// Global physical frame allocator (filled from Multiboot2 memory map).
pub static mut FRAMES: Option<BitmapFrameAllocator> = None;
