//! A counting allocator proves that parsing allocates nothing once the line buffer is warm.
use anyplay_meters::parse::TapParser;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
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
    let before = ALLOCS.load(Ordering::Relaxed);
    for _ in 0..20 {
        p.feed(text.as_bytes(), |_| frames += 1);
    }
    assert_eq!(ALLOCS.load(Ordering::Relaxed), before);
    assert!(frames >= 100);
}
