extern crate alloc;

use embedts_device::view_wire::{EVENTS_MAX, Request};
use embedts_runtime::{instance::Instance, sdk};
use std::{
    cell::{Cell, RefCell},
    task::Poll,
};

#[allow(unused_parens, unused_variables, unused_imports, non_snake_case)]
mod app {
    include!(concat!(env!("OUT_DIR"), "/actions.rs"));
}

#[derive(Default)]
struct Host {
    time: u64,
    values: RefCell<Vec<u8>>,
    buttons: Vec<u8>,
    lines: RefCell<Vec<String>>,
    unmounts: Cell<usize>,
    renders: Cell<usize>,
}

impl sdk::Host for Host {
    fn now_ms(&self) -> u64 {
        self.time
    }
    fn print(&self, text: &str) {
        self.lines.borrow_mut().push(text.into());
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
        match Request::decode(bytes)? {
            Request::Mount(_) => {}
            Request::PollValues => return Ok(self.values.take()),
            Request::PollActions => return Ok(self.buttons.clone()),
            Request::Render(changes) => {
                self.renders.set(self.renders.get() + 1);
                // Only the second native slider needs correction after rejecting 90.
                assert_eq!(changes.len(), 1);
                assert_eq!((changes[0].index, changes[0].value), (1, Some(40)));
            }
            Request::Unmount => self.unmounts.set(self.unmounts.get() + 1),
        }
        Ok(Vec::new())
    }
}

fn run(host: &Host) -> sdk::Result<()> {
    let ctx = sdk::Context {
        host,
        args: &serde_json::Value::Null,
    };
    let Poll::Ready(result) = Instance::default().start(app::main(&ctx)) else {
        panic!("unexpected wait")
    };
    result
}

#[test]
fn borrowed_names_survive_comparison_and_escape_as_owned_values() {
    let generated = include_str!(concat!(env!("OUT_DIR"), "/actions.rs"));
    assert!(generated.contains("_action: &str"));
    assert!(generated.contains(r#""level" == v"#));
    assert!(generated.contains("_name.as_str()"));
    assert!(!generated.contains("_action.clone()"));
    for (time, name) in [(0, "day"), (1, "night")] {
        let host = Host {
            time,
            values: RefCell::new(vec![0, 40, 1, 90, 0, 40]),
            buttons: vec![0, 0],
            ..Default::default()
        };
        run(&host).unwrap();
        assert_eq!(host.unmounts.get(), 3);
        assert_eq!(host.renders.get(), 1);
        let click = format!("click={name}");
        assert_eq!(
            *host.lines.borrow(),
            [
                "level=40", "level=90", "level=40", "exit=0", &click, &click, name, name, name
            ]
        );
    }
}

#[test]
fn bad_batches_do_not_dispatch_a_valid_prefix() {
    for values in [
        vec![0, 40, 1],
        vec![0, 40, 2, 0],
        vec![0, 40, 1, 101],
        vec![0; 2 * (EVENTS_MAX + 1)],
    ] {
        let host = Host {
            values: RefCell::new(values),
            ..Default::default()
        };
        assert!(run(&host).is_err());
        assert!(host.lines.borrow().is_empty());
        assert_eq!(host.unmounts.get(), 1);
    }
    for buttons in [vec![0, 1], vec![0; EVENTS_MAX + 1]] {
        let host = Host {
            buttons,
            ..Default::default()
        };
        assert!(run(&host).is_err());
        assert_eq!(*host.lines.borrow(), ["exit=0"]);
        assert_eq!(host.unmounts.get(), 2);
    }
}
