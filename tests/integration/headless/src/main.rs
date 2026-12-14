//! A clock, a logical key and a log. No display adapter, USB transport or RTOS.
extern crate alloc;
use embedts_device::{Button, Command};
use embedts_runtime::{instance::Instance, sdk};
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    task::Poll,
};

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod app {
    include!(concat!(env!("OUT_DIR"), "/headless.rs"));
}

#[derive(Default)]
struct Board {
    clock: Cell<u64>,
    timer: Cell<Option<u32>>,
    pressed: bool,
    feedback: bool,
    output: Cell<u32>,
    messages: RefCell<Vec<String>>,
    offline: bool,
}

struct Timer<'a>(&'a Cell<Option<u32>>);
impl Drop for Timer<'_> {
    fn drop(&mut self) {
        self.0.take();
    }
}

impl sdk::Host for Board {
    fn print(&self, line: &str) {
        self.messages.borrow_mut().push(line.to_owned());
    }
    fn now_ms(&self) -> u64 {
        self.clock.get()
    }
    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        assert!(self.timer.replace(Some(ms)).is_none());
        let _timer = Timer(&self.timer);
        poll_fn(|_| {
            if self.timer.get().is_some() {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        Ok(())
    }
    async fn request_device(&self, cmd: Command) -> sdk::Result<sdk::device::Reply> {
        let result = match cmd {
            Command::Button(Button::Primary) => self.pressed,
            Command::Feedback if self.feedback => {
                self.output.set(self.output.get() + 1);
                true
            }
            _ => return Err("unsupported device operation".into()),
        };
        sdk::device::Reply::decode(cmd, &u32::from(result).to_le_bytes())
    }
    async fn request_json(&self, op: &str, args: &str) -> sdk::Result<Value> {
        if self.offline {
            return Err("transport disconnected".into());
        }
        match op {
            "system.supports" => Ok(json!(self.feedback && args == r#"["output.feedback",1]"#)),
            _ => Err("unknown service".into()),
        }
    }
}
impl Board {
    fn fire(&self) {
        self.clock
            .set(self.clock.get() + u64::from(self.timer.take().unwrap()));
    }
}
fn main() {
    let board = Board {
        pressed: true,
        ..Default::default()
    };
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    let mut instance = Instance::default();
    assert_eq!(instance.start(app::main(&ctx)), Poll::Pending);
    board.fire();
    assert_eq!(instance.poll(), Poll::Ready(Ok(())));
    instance.stop();
    for line in board.messages.borrow().iter() {
        println!("{line}");
    }
}

#[cfg(test)]
mod tests;
