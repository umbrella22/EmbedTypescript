#![no_std]
#![no_main]

extern crate alloc;

#[allow(dead_code)]
mod abi;
#[allow(unused_imports, unused_parens, unused_variables, non_snake_case)]
mod app;
#[allow(dead_code)]
mod device_wire;
mod number;
#[allow(dead_code)]
mod sdk;
#[allow(dead_code)]
mod view_wire;

use alloc::{boxed::Box, format, string::ToString, vec::Vec};
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::c_void,
    future::Future,
    mem::MaybeUninit,
    pin::Pin,
    sync::atomic::{AtomicPtr, Ordering},
    task::{Context, Poll, Waker},
};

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

struct Host;

fn checked(result: i32) -> sdk::Result<i32> {
    if result < 0 {
        Err("native App host call failed".into())
    } else {
        Ok(result)
    }
}

async fn suspend() {
    let mut yielded = false;
    core::future::poll_fn(|_| {
        if core::mem::replace(&mut yielded, true) {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await
}

async fn wait(operation: u32, value: u32) -> sdk::Result<i32> {
    let api = api();
    checked(unsafe { (api.wait)(api.context, operation, value) })?;
    suspend().await;
    checked(unsafe { (api.reply)(api.context) })
}

async fn service_reply<T>(
    status: i32,
    decode: impl FnOnce(&[u8]) -> sdk::Result<T>,
) -> sdk::Result<T> {
    checked(status)?;
    suspend().await;
    let api = api();
    let mut reply = MaybeUninit::uninit();
    unsafe { (api.reply_service)(api.context, reply.as_mut_ptr()) };
    let reply = unsafe { reply.assume_init() };
    let bytes = unsafe { reply.bytes.as_slice() };
    if reply.code != abi::COMPLETE {
        let message = core::str::from_utf8(bytes).unwrap_or("invalid host error text");
        return Err(format!("{} ({})", message, reply.code));
    }
    decode(bytes)
}

impl sdk::Host for Host {
    fn print(&self, text: &str) {
        let api = api();
        unsafe { (api.print)(api.context, abi::Bytes::new(text.as_bytes()), false) }
    }

    fn now_ms(&self) -> u64 {
        let api = api();
        unsafe { (api.now_ms)(api.context) }
    }

    fn open(&self) -> sdk::Result<sdk::Info> {
        let api = api();
        let mut info = MaybeUninit::uninit();
        checked(unsafe { (api.surface.open)(api.context, info.as_mut_ptr()) })?;
        let info = unsafe { info.assume_init() };
        Ok(sdk::Info {
            f_width: info.width.into(),
            f_height: info.height.into(),
            f_bpp: info.bpp.into(),
            f_framebuffer_count: info.buffers.into(),
        })
    }

    fn close(&self) {
        let api = api();
        unsafe { (api.surface.close)(api.context) }
    }

    fn begin(&self, color: u32) -> sdk::Result<()> {
        let api = api();
        checked(unsafe { (api.surface.begin)(api.context, color) }).map(drop)
    }

    fn draw(&self, draw: abi::Draw) -> sdk::Result<()> {
        let api = api();
        checked(unsafe { (api.surface.draw)(api.context, draw) }).map(drop)
    }

    fn text(&self, x: i32, y: i32, text: &str, size: i32, color: u32) -> sdk::Result<()> {
        let api = api();
        checked(unsafe {
            (api.surface.text)(
                api.context,
                x,
                y,
                abi::Bytes::new(text.as_bytes()),
                size,
                color,
            )
        })
        .map(drop)
    }

    async fn present(&self) -> sdk::Result<bool> {
        Ok(wait(abi::WAIT_PRESENT, 0).await? != 0)
    }

    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        wait(abi::WAIT_SLEEP, ms).await.map(drop)
    }

    async fn request_json(&self, operation: &str, args: &str) -> sdk::Result<serde_json::Value> {
        let api = api();
        let status = unsafe {
            (api.request_json)(
                api.context,
                abi::Bytes::new(operation.as_bytes()),
                abi::Bytes::new(args.as_bytes()),
            )
        };
        service_reply(status, |bytes| {
            serde_json::from_slice(bytes).map_err(|error| error.to_string())
        })
        .await
    }

    async fn request_device(
        &self,
        command: device_wire::Command,
    ) -> sdk::Result<sdk::device::Reply> {
        let (op, arg) = command.encode();
        let api = api();
        let status = unsafe { (api.request_device)(api.context, op, arg) };
        service_reply(status, |bytes| sdk::device::Reply::decode(command, bytes)).await
    }

    async fn request_view(&self, request: &[u8]) -> sdk::Result<Vec<u8>> {
        let api = api();
        let status = unsafe { (api.request_view)(api.context, abi::Bytes::new(request)) };
        service_reply(status, |bytes| Ok(bytes.to_vec())).await
    }
}

struct Task(Pin<Box<dyn Future<Output = sdk::Result<()>>>>);

async fn app_main() -> sdk::Result<()> {
    let args = serde_json::from_slice(unsafe { api().args.as_slice() })
        .map_err(|error| error.to_string())?;
    app::main(&sdk::Context {
        args: &args,
        host: &Host,
    })
    .await
    .map(drop)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn app_entry(op: u32, host: *const abi::Api, state: *mut *mut c_void) -> i32 {
    // The firmware lends its live API and a unique state slot for each instance.
    let state = unsafe { &mut *state };
    match op {
        abi::START if state.is_null() => {
            API.store(host.cast_mut(), Ordering::Relaxed);
            *state = Box::into_raw(Box::new(Task(Box::pin(app_main())))).cast();
        }
        abi::POLL if !state.is_null() => {}
        abi::STOP => {
            if !state.is_null() {
                drop(unsafe { Box::from_raw(state.cast::<Task>()) });
                *state = core::ptr::null_mut();
                API.store(core::ptr::null_mut(), Ordering::Relaxed);
            }
            return abi::COMPLETE;
        }
        _ => return abi::FAILED,
    }
    let task = unsafe { &mut *state.cast::<Task>() };
    match task
        .0
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Pending => abi::PENDING,
        Poll::Ready(Ok(())) => abi::COMPLETE,
        Poll::Ready(Err(error)) => {
            let api = api();
            unsafe { (api.print)(api.context, abi::Bytes::new(error.as_bytes()), true) };
            abi::FAILED
        }
    }
}
