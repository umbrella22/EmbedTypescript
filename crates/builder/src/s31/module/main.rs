#![no_std]
#![no_main]

extern crate alloc;

#[allow(dead_code)]
mod abi;
#[allow(unused_imports, unused_parens, unused_variables, non_snake_case)]
mod app;
mod bridge;
#[cfg(feature = "scene")]
mod damage;
#[allow(dead_code)]
mod device_wire;
mod instance;
mod number;
#[allow(dead_code, unused_imports)]
mod sdk;
#[allow(dead_code)]
mod view_wire;

use alloc::{boxed::Box, string::ToString};
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::c_void,
    sync::atomic::{AtomicPtr, Ordering},
    task::Poll,
};
use instance::Instance;

static API: AtomicPtr<abi::Api> = AtomicPtr::new(core::ptr::null_mut());

fn api() -> &'static abi::Api {
    // Only the owner task enters the module, from START until STOP returns.
    unsafe { &*API.load(Ordering::Relaxed) }
}

struct Allocator;

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        (api().alloc)(layout.size(), layout.align())
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { (api().free)(ptr, layout.size(), layout.align()) }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    (api().panic)()
}

async fn app_main() -> sdk::Result<()> {
    let args = serde_json::from_slice(unsafe { api().args.as_slice() })
        .map_err(|error| error.to_string())?;
    app::main(&sdk::Context {
        args: &args,
        host: &unsafe { bridge::Host::new(api()) },
    })
    .await
    .map(drop)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn app_entry(op: u32, host: *const abi::Api, state: *mut *mut c_void) -> i32 {
    // A dynamically linked image owns exactly one allocator context. Never
    // replace it while the previous instance (including its drops) is live.
    if state.is_null() || host.is_null() {
        return abi::FAILED;
    }
    let state = unsafe { &mut *state };
    let owner = API.load(Ordering::Relaxed);
    let outcome = match op {
        abi::START if state.is_null() && owner.is_null() => {
            API.store(host.cast_mut(), Ordering::Relaxed);
            let mut task = Box::new(Instance::default());
            let result = task.start(app_main());
            *state = Box::into_raw(task).cast();
            result
        }
        abi::POLL if !state.is_null() && owner.cast_const() == host => {
            unsafe { &mut *state.cast::<Instance<'static>>() }.poll()
        }
        abi::STOP if state.is_null() => return abi::COMPLETE,
        abi::STOP if owner.cast_const() == host => {
            let mut task = unsafe { Box::from_raw(state.cast::<Instance<'static>>()) };
            task.stop();
            drop(task);
            *state = core::ptr::null_mut();
            API.store(core::ptr::null_mut(), Ordering::Relaxed);
            return abi::COMPLETE;
        }
        _ => return abi::FAILED,
    };
    match outcome {
        Poll::Pending => abi::PENDING,
        Poll::Ready(Ok(())) => abi::COMPLETE,
        Poll::Ready(Err(error)) => {
            let api = api();
            unsafe { (api.print)(api.context, abi::Bytes::new(error.as_bytes()), true) };
            abi::FAILED
        }
    }
}
