//! Allocation attribution for the single-threaded native preview child only.
//! A tag travels with each block, so freeing host data inside the application
//! (or dropping application data after a poll) cannot corrupt the counters.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

thread_local! { static APP: Cell<bool> = const { Cell::new(false) }; }
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn snapshot() -> [usize; 3] {
    [LIVE.load(Relaxed), PEAK.load(Relaxed), COUNT.load(Relaxed)]
}

pub struct Scope(bool);
impl Scope {
    pub fn enter(app: bool) -> Self {
        Self(APP.replace(app))
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        APP.set(self.0);
    }
}

struct Tagged;
#[global_allocator]
static ALLOCATOR: Tagged = Tagged;

// SAFETY: prepend one alignment-sized header; both offsets and the adjusted
// layout are identical at allocation and release. No allocation in the hooks.
unsafe impl GlobalAlloc for Tagged {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Ok((tagged, offset)) = Layout::new::<u8>().extend(layout) else {
            return std::ptr::null_mut();
        };
        let ptr = unsafe { System.alloc(tagged) };
        if ptr.is_null() {
            return ptr;
        }
        let tracked = APP.try_with(Cell::get).unwrap_or(false);
        if tracked {
            let live = LIVE.fetch_add(layout.size(), Relaxed) + layout.size();
            PEAK.fetch_max(live, Relaxed);
            COUNT.fetch_add(1, Relaxed);
        }
        unsafe {
            ptr.write(tracked as u8);
            ptr.add(offset)
        }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let Ok((tagged, offset)) = Layout::new::<u8>().extend(layout) else {
            std::process::abort()
        };
        unsafe {
            let base = ptr.sub(offset);
            if base.read() != 0 {
                LIVE.fetch_sub(layout.size(), Relaxed);
            }
            System.dealloc(base, tagged);
        }
    }
}
