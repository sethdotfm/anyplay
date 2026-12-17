//! A counting allocator proves that parsing allocates nothing once the line buffer is warm.
use anyplay_meters::parse::TapParser;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    // Only the test thread counts: the harness and other threads allocate at any time.
    static COUNTING: Cell<bool> = const { Cell::new(false) };
}

fn count() {
    if COUNTING.with(Cell::get) {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(p, l, n) }
    }
}

#[global_allocator]
static A: Counting = Counting;

#[test]
fn tap_parse_no_alloc_after_warmup() {
    let text = include_str!("fixtures/tap_astats_16ch.txt");
    let mut p = TapParser::new();
    let mut frames = 0u32;
    p.feed(text.as_bytes(), |_| frames += 1);
    COUNTING.with(|c| c.set(true));
    for _ in 0..20 {
        p.feed(text.as_bytes(), |_| frames += 1);
    }
    COUNTING.with(|c| c.set(false));
    assert_eq!(ALLOCS.load(Ordering::Relaxed), 0);
    assert!(frames >= 100);
}
