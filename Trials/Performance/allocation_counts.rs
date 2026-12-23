//! Optional Rust heap traffic in the benchmark. Enable separately from time trials.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static ON: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicU64 = AtomicU64::new(0);
static BYTES: AtomicU64 = AtomicU64::new(0);
struct Counted;
fn add(n: usize) {
    if ON.load(Relaxed) {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(n as u64, Relaxed);
    }
}
// SAFETY: layouts, pointers and sizes are forwarded verbatim. Counter updates
// cannot allocate, unwind or access the allocation being counted.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        add(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        add(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        add(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe {
            System.dealloc(p, l);
        }
    }
}
#[global_allocator]
static HEAP: Counted = Counted;
pub fn begin() {
    ON.store(std::env::var_os("HEWN_ALLOCATIONS").is_some(), Relaxed);
}
pub fn end() {
    if ON.swap(false, Relaxed) {
        eprintln!("allocations,{},{}", CALLS.load(Relaxed), BYTES.load(Relaxed));
    }
}
