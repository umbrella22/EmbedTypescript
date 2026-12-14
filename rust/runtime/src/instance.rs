//! One owner drives each application. START performs the first POLL; STOP
//! is idempotent and drops the future, even halfway through a host request.
use crate::sdk::Result;
use alloc::boxed::Box;
use core::{
    future::Future,
    pin::Pin,
    task::{Context, Poll, Waker},
};

#[derive(Default)]
pub enum Instance<'a> {
    #[default]
    Idle,
    Running(Pin<Box<dyn Future<Output = Result<()>> + 'a>>),
    Finished,
}

impl<'a> Instance<'a> {
    pub fn start(&mut self, task: impl Future<Output = Result<()>> + 'a) -> Poll<Result<()>> {
        if !matches!(self, Self::Idle) {
            return Poll::Ready(Err("already started".into()));
        }
        *self = Self::Running(Box::pin(task));
        self.poll()
    }
    /// Host-driven: resume only after completing the outstanding wait/reply.
    pub fn poll(&mut self) -> Poll<Result<()>> {
        let Self::Running(task) = self else {
            return Poll::Ready(Err("not running".into()));
        };
        let result = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        if result.is_ready() {
            *self = Self::Finished;
        }
        result
    }
    /// Cancel the host's waiter first. Its allocator and callbacks stay alive
    /// until this returns, then the host must release any outstanding leases.
    pub fn stop(&mut self) {
        *self = Self::Idle;
    }
}
