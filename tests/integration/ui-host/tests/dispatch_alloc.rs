//! Count only the synchronous interval from the host reply to the first wait.
extern crate alloc;

use embedts_device::view_wire::{EVENTS_MAX, Request};
use embedts_runtime::{instance::Instance, sdk};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod dashboard {
    include!(concat!(env!("OUT_DIR"), "/dashboard.rs"));
}

struct Meter;
#[global_allocator]
static ALLOCATOR: Meter = Meter;
thread_local! {
    static CALLS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: forward each request unchanged. The thread-local counter has no
// destructor and requires no allocation or synchronization with other tests.
unsafe impl GlobalAlloc for Meter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.set(CALLS.get().wrapping_add(1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

struct Host {
    reply: Vec<u8>,
    dispatch_calls: Cell<Option<usize>>,
}

impl sdk::Host for Host {
    fn now_ms(&self) -> u64 {
        0
    }
    fn print(&self, _: &str) {}
    async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
        match Request::decode(bytes)? {
            Request::Mount(_) => Ok(Vec::new()),
            Request::PollValues => {
                CALLS.set(0);
                // Same owned reply copy as the ABI 4 bridge.
                Ok(self.reply.to_vec())
            }
            _ => panic!("unexpected request before first wait"),
        }
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        self.dispatch_calls.set(Some(CALLS.get()));
        std::future::pending().await
    }
}

#[test]
fn dashboard_only_allocates_the_nonempty_reply() {
    for count in [0, 1, 8, EVENTS_MAX] {
        let host = Host {
            reply: (0..count).flat_map(|i| [8, (i % 101) as u8]).collect(),
            dispatch_calls: Cell::new(None),
        };
        let ctx = sdk::Context {
            host: &host,
            args: &serde_json::Value::Null,
        };
        let mut app = Instance::default();
        assert!(app.start(dashboard::main(&ctx)).is_pending());
        assert_eq!(host.dispatch_calls.get(), Some(usize::from(count > 0)));
        app.stop();
    }
}
