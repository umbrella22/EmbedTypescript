//! Link the same simulated meter as the desktop test, without std or an OS.
#![no_std]
use core::alloc::{GlobalAlloc, Layout};
mod meter;

unsafe extern "C" {
    fn embedts_alloc(n: usize, align: usize) -> *mut u8;
    fn embedts_free(ptr: *mut u8, n: usize, align: usize);
    fn embedts_abort() -> !;
    fn meter_log(bytes: *const u8, len: usize);
}

struct Arena;

// SAFETY: single hart, no interrupts, no reentry. The C arena honors Layout
// or returns null, and rewinds only when all live allocations are released.
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { embedts_alloc(layout.size(), layout.align()) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { embedts_free(ptr, layout.size(), layout.align()) }
    }
}

#[global_allocator]
static ARENA: Arena = Arena;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { embedts_abort() }
}

#[unsafe(no_mangle)]
pub extern "C" fn meter_test() {
    // SAFETY: the HTIF write completes synchronously and retains no pointer.
    meter::exercise(|line| unsafe { meter_log(line.as_ptr(), line.len()) });
}
