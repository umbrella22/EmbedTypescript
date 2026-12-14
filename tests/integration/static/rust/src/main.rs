//! Only dependency: the directory exported by `--emit rust`.
use embedts_app::{
    Value,
    device_wire::{Button, Command},
    instance::Instance,
    run, sdk,
};
use std::{cell::Cell, future::poll_fn, task::Poll};

#[derive(Default)]
struct Board {
    time: Cell<u64>,
    pulses: Cell<u32>,
    has_key: Cell<bool>,
}
impl sdk::Host for Board {
    fn now_ms(&self) -> u64 {
        self.time.get()
    }
    fn print(&self, line: &str) {
        println!("{line}");
    }
    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        let end = self.time.get() + u64::from(ms);
        poll_fn(|_| {
            if self.time.get() < end {
                Poll::Pending
            } else {
                Poll::Ready(Ok(()))
            }
        })
        .await
    }
    fn local_supports(&self, name: &str, version: u16) -> Option<bool> {
        Some(
            version == 1
                && (name == "output.feedback" || (name == "input.button" && self.has_key.get())),
        )
    }
    async fn request_device(&self, cmd: Command) -> sdk::Result<sdk::device::Reply> {
        match cmd {
            Command::Button(Button::Primary) => (),
            Command::Feedback => self.pulses.set(self.pulses.get() + 1),
            _ => return Err("unsupported".into()),
        }
        sdk::device::Reply::decode(cmd, &1_u32.to_le_bytes())
    }
}
fn main() {
    let board = Board::default();
    let mut app = Instance::default();
    assert_eq!(embedts_app::REQUIRED, &[("input.button", 1)]);
    assert_eq!(embedts_app::OPTIONAL, &[("output.feedback", 1)]);
    assert_eq!(
        app.start(run(&board, &Value::Null)),
        Poll::Ready(Err("missing service input.button v1".into()))
    );
    app.stop();
    board.has_key.set(true);
    assert_eq!(app.start(run(&board, &Value::Null)), Poll::Pending);
    app.stop();
    assert_eq!(app.start(run(&board, &Value::Null)), Poll::Pending);
    board.time.set(24);
    assert_eq!(app.poll(), Poll::Pending);
    assert_eq!(board.pulses.get(), 0);
    board.time.set(25);
    assert_eq!(app.poll(), Poll::Ready(Ok(())));
    assert_eq!(board.pulses.get(), 1);
    app.stop();
}
