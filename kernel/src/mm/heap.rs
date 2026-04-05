//! Kernel heap using `linked_list_allocator` over a static buffer (identity-mapped BSS).
use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use linked_list_allocator::LockedHeap;

const HEAP_SIZE: usize = 512 * 1024;

static mut HEAP_STORAGE: [MaybeUninit<u8>; HEAP_SIZE] = [MaybeUninit::uninit(); HEAP_SIZE];

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

pub fn init_heap() {
    let start = unsafe { addr_of_mut!(HEAP_STORAGE) as *mut u8 };
    unsafe {
        ALLOCATOR.lock().init(start, HEAP_SIZE);
    }
}
