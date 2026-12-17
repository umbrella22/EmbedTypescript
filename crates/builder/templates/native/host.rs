//! Standalone simulator. The TS application chooses the threshold, not the host.
use embedts_app::{Value, instance::Instance, run, sdk, services};
use std::{cell::Cell, task::Poll};

#[derive(Default)]
struct Room {
    recorded: Cell<Option<bool>>,
}

impl sdk::Host for Room {
    fn local_supports(&self, name: &str, version: u16) -> Option<bool> {
        Some(version == 1 && matches!(name, "room.sample" | "room.note"))
    }
    fn print(&self, line: &str) {
        println!("{line}");
    }
    fn now_ms(&self) -> u64 {
        unreachable!("no clock in this demo")
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        Err("no timer in this demo".into())
    }
}

impl services::Host for Room {
    async fn call_room_sample_v1(&self) -> sdk::Result<services::Reply_room_sample_v1> {
        Ok(services::Reply_room_sample_v1 {
            f_valid: true,
            f_celsius: 26.5,
        })
    }
    async fn call_room_note_v1(&self, warm: bool) -> sdk::Result<()> {
        self.recorded.set(Some(warm));
        Ok(())
    }
}

fn main() -> sdk::Result<()> {
    let room = Room::default();
    let mut app = Instance::default();
    // Both services complete inline. A real scheduler should poll a pending
    // task again when the device is ready, or stop it on cancellation.
    let result = app.start(run(&room, &Value::Null));
    app.stop();
    match result {
        Poll::Ready(result) => result?,
        Poll::Pending => return Err("unexpected wait".into()),
    }
    room.recorded.get().ok_or("missing classification")?;
    Ok(())
}
