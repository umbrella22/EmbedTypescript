//! Single-owner C adapter. Only the final C archive supplies allocator/panic hooks.
use crate::{Value, device_wire::Command, instance::Instance, sdk};
use core::{
    alloc::{GlobalAlloc, Layout},
    ffi::c_void,
    future::poll_fn,
    task::Poll,
};

include!("requirements.rs");
const COMPLETE: i32 = 0;
const PENDING: i32 = 1;
const INVALID: i32 = -1;
const STATE: i32 = -2;
const UNSUPPORTED: i32 = -3;
const FAILED: i32 = -4;
const BUSY: i32 = -5;

unsafe extern "C" {
    fn embedts_alloc(size: usize, align: usize) -> *mut u8;
    fn embedts_free(ptr: *mut u8, size: usize, align: usize);
    fn embedts_abort() -> !;
}
struct Allocator;
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { embedts_alloc(layout.size(), layout.align()) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { embedts_free(ptr, layout.size(), layout.align()) }
    }
}
#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { embedts_abort() }
}

type Context = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy)]
struct Host {
    abi: u32,
    size: u32,
    context: Context,
    now_ms: Option<extern "C" fn(Context) -> u64>,
    log: Option<extern "C" fn(Context, *const u8, usize, u32)>,
    button: Option<extern "C" fn(Context, u32) -> i32>,
    feedback: Option<extern "C" fn(Context) -> i32>,
}
impl Host {
    async fn run(self) -> sdk::Result<()> {
        let result = crate::execute(&self, &Value::Null).await;
        if let (Err(error), Some(log)) = (&result, self.log) {
            log(self.context, error.as_ptr(), error.len(), 1);
        }
        result
    }
}
impl sdk::Host for Host {
    fn print(&self, text: &str) {
        if let Some(log) = self.log {
            log(self.context, text.as_ptr(), text.len(), 0);
        }
    }
    fn now_ms(&self) -> u64 {
        self.now_ms.map_or(0, |now| now(self.context))
    }
    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        let start = self.now_ms();
        let mut first = true;
        poll_fn(|_| {
            let elapsed = if first {
                0
            } else {
                self.now_ms().saturating_sub(start)
            };
            if !first && elapsed >= ms as u64 {
                return Poll::Ready(Ok(()));
            }
            first = false;
            // Even sleep(0) yields once. No host timer or borrowed pointer survives STOP.
            unsafe { WAIT_MS = ms - elapsed as u32 };
            Poll::Pending
        })
        .await
    }
    fn local_supports(&self, service: &str, version: u16) -> Option<bool> {
        if native_supports(service, version) {
            return Some(true);
        }
        Some(
            version == 1
                && match service {
                    "input.button" => self.button.is_some(),
                    "output.feedback" => self.feedback.is_some(),
                    _ => false,
                },
        )
    }
    async fn request_device(&self, cmd: Command) -> sdk::Result<sdk::device::Reply> {
        let value = match cmd {
            Command::Button(key) => {
                self.button.ok_or("input.button unavailable")?(self.context, key as u32)
            }
            Command::Feedback => self.feedback.ok_or("output.feedback unavailable")?(self.context),
            _ => return Err("unsupported device operation".into()),
        };
        if !matches!(value, 0 | 1) {
            return Err("invalid device callback result".into());
        }
        sdk::device::Reply::decode(cmd, &value.to_le_bytes())
    }
}

// The C contract requires serialized calls on one task, including RV32IMC
// targets without CAS. Check re-entry *before* borrowing the task, even from
// allocator and logging callbacks. No reference to TASK escapes the closure.
static mut ENTERED: bool = false;
static mut TASK: Instance<'static> = Instance::Idle;
static mut WAIT_MS: u32 = 0;
unsafe fn enter(f: impl FnOnce(&mut Instance<'static>) -> i32) -> i32 {
    unsafe {
        if ENTERED {
            return BUSY;
        }
        ENTERED = true;
        let result = f(&mut *(&raw mut TASK));
        ENTERED = false;
        result
    }
}
unsafe fn status(result: Poll<sdk::Result<()>>, wait: *mut u32) -> i32 {
    match result {
        Poll::Ready(Ok(())) => COMPLETE,
        Poll::Ready(Err(_)) => FAILED,
        Poll::Pending => {
            unsafe { wait.write(WAIT_MS) };
            PENDING
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn embedts_app_start(host: *const Host, wait: *mut u32) -> i32 {
    unsafe {
        enter(|task| {
            if !matches!(task, Instance::Idle) {
                return STATE;
            }
            if host.is_null() || wait.is_null() {
                return INVALID;
            }
            // Inspect only the prefix before reading the rest of a foreign table.
            let prefix = host.cast::<u32>();
            if prefix.read() != ABI || prefix.add(1).read() < size_of::<Host>() as u32 {
                return INVALID;
            }
            let host = host.read();
            if (NEED_CLOCK && host.now_ms.is_none())
                || (NEED_LOG && host.log.is_none())
                || (NEED_BUTTON && host.button.is_none())
                || (NEED_FEEDBACK && host.feedback.is_none())
            {
                return UNSUPPORTED;
            }
            status(task.start(host.run()), wait)
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn embedts_app_poll(wait: *mut u32) -> i32 {
    unsafe {
        enter(|task| {
            if wait.is_null() {
                return INVALID;
            }
            if !matches!(task, Instance::Running(_)) {
                return STATE;
            }
            status(task.poll(), wait)
        })
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn embedts_app_stop() -> i32 {
    unsafe {
        enter(|task| {
            task.stop();
            COMPLETE
        })
    }
}
