//! Borrowed ABI adapter. Only the dynamic target owns the allocator and panic entry.
use crate::{abi, device_wire, sdk};
use alloc::{string::ToString, vec::Vec};
use core::{mem::MaybeUninit, task::Poll};
pub struct Host<'a>(&'a abi::Api);
impl<'a> Host<'a> {
    /// # Safety
    /// The context, callbacks and argument bytes must remain valid for `'a`.
    /// Serialize polls, complete or cancel each in-flight request before the
    /// next poll or STOP, and keep reply bytes valid until the next request.
    pub unsafe fn new(api: &'a abi::Api) -> Self {
        Self(api)
    }
}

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

async fn wait(api: &abi::Api, operation: u32, value: u32) -> sdk::Result<i32> {
    checked(unsafe { (api.wait)(api.context, operation, value) })?;
    suspend().await;
    checked(unsafe { (api.reply)(api.context) })
}

async fn service_reply<T>(
    api: &abi::Api,
    status: i32,
    decode: impl FnOnce(&[u8]) -> sdk::Result<T>,
) -> Result<T, sdk::ServiceFailure> {
    checked(status).map_err(sdk::ServiceFailure::host)?;
    suspend().await;
    let mut reply = MaybeUninit::uninit();
    unsafe { (api.reply_service)(api.context, reply.as_mut_ptr()) };
    let reply = unsafe { reply.assume_init() };
    let bytes = unsafe { reply.bytes.as_slice() };
    if reply.code != abi::COMPLETE {
        let message = core::str::from_utf8(bytes).unwrap_or("invalid host error text");
        return Err(sdk::ServiceFailure::Host {
            message: message.into(),
            code: Some(reply.code),
        });
    }
    decode(bytes).map_err(sdk::ServiceFailure::Decode)
}

impl sdk::Host for Host<'_> {
    fn print(&self, text: &str) {
        unsafe { (self.0.print)(self.0.context, abi::Bytes::new(text.as_bytes()), false) }
    }

    fn now_ms(&self) -> u64 {
        unsafe { (self.0.now_ms)(self.0.context) }
    }

    fn open(&self) -> sdk::Result<sdk::Info> {
        let mut info = MaybeUninit::uninit();
        checked(unsafe { (self.0.surface.open)(self.0.context, info.as_mut_ptr()) })?;
        let info = unsafe { info.assume_init() };
        Ok(sdk::Info {
            f_width: info.width.into(),
            f_height: info.height.into(),
            f_bpp: info.bpp.into(),
            f_framebuffer_count: info.buffers.into(),
        })
    }

    fn close(&self) {
        unsafe { (self.0.surface.close)(self.0.context) }
    }

    fn begin(&self, color: u32) -> sdk::Result<()> {
        checked(unsafe { (self.0.surface.begin)(self.0.context, color) }).map(drop)
    }

    fn draw(&self, draw: abi::Draw) -> sdk::Result<()> {
        checked(unsafe { (self.0.surface.draw)(self.0.context, draw) }).map(drop)
    }

    fn text(&self, x: i32, y: i32, text: &str, size: i32, color: u32) -> sdk::Result<()> {
        checked(unsafe {
            (self.0.surface.text)(
                self.0.context,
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
        Ok(wait(self.0, abi::WAIT_PRESENT, 0).await? != 0)
    }

    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        wait(self.0, abi::WAIT_SLEEP, ms).await.map(drop)
    }

    async fn request_json(&self, operation: &str, args: &str) -> sdk::Result<serde_json::Value> {
        self.request_json_detailed(operation, args)
            .await
            .map_err(sdk::ServiceFailure::into_message)
    }

    async fn request_json_detailed(
        &self,
        operation: &str,
        args: &str,
    ) -> Result<serde_json::Value, sdk::ServiceFailure> {
        let status = unsafe {
            (self.0.request_json)(
                self.0.context,
                abi::Bytes::new(operation.as_bytes()),
                abi::Bytes::new(args.as_bytes()),
            )
        };
        service_reply(self.0, status, |bytes| {
            serde_json::from_slice(bytes).map_err(|error| error.to_string())
        })
        .await
    }

    async fn request_device(
        &self,
        command: device_wire::Command,
    ) -> sdk::Result<sdk::device::Reply> {
        let (op, arg) = command.encode();
        let status = unsafe { (self.0.request_device)(self.0.context, op, arg) };
        service_reply(self.0, status, |bytes| {
            sdk::device::Reply::decode(command, bytes)
        })
        .await
        .map_err(sdk::ServiceFailure::into_message)
    }

    async fn request_view(&self, request: &[u8]) -> sdk::Result<Vec<u8>> {
        let status = unsafe { (self.0.request_view)(self.0.context, abi::Bytes::new(request)) };
        service_reply(self.0, status, |bytes| Ok(bytes.to_vec()))
            .await
            .map_err(sdk::ServiceFailure::into_message)
    }
}
