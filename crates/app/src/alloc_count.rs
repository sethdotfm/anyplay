//! Counts heap allocations of a thread, for `--trace` and the test that caps them. A frame runs on
//! one thread, so the work of mpv, the jobs and the readers does not add noise.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    // Const and with no destructor, so a read inside the allocator never allocates.
    static COUNT: Cell<u64> = const { Cell::new(0) };
}

/// The system allocator with a count of the calls that take or grow a block.
pub struct Counting;

fn add() {
    // A thread that ends has no counter any more; that call goes uncounted.
    let _ = COUNT.try_with(|c| c.set(c.get() + 1));
}

/// Allocations of this thread since it started. Always 0 without `Counting` as global allocator.
pub fn count() -> u64 {
    COUNT.try_with(Cell::get).unwrap_or(0)
}

// SAFETY: each call goes to `System` with the arguments it came with.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        add();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        add();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        add();
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
