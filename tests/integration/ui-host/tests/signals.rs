extern crate alloc;
use embedts_device::{
    Command,
    view_wire::{Request, WIDGETS_MAX},
};
use embedts_runtime::sdk;
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod signals {
    include!(concat!(env!("OUT_DIR"), "/signals.rs"));
}

thread_local! {static COUNT:Cell<usize>=const {Cell::new(0)};}
fn measured_node(
    key: Cow<'static, str>,
    text: Cow<'static, str>,
    bounds: [f64; 4],
    click: Option<Cow<'static, str>>,
) -> sdk::Result<sdk::view::Node> {
    COUNT.set(COUNT.get() + 1);
    sdk::view::Node::from_parts(key, text, bounds, click)
}
#[derive(Default)]
struct Host {
    polls: Cell<usize>,
    reads: Cell<usize>,
    elapsed: Cell<u64>,
    messages: RefCell<Vec<String>>,
    renders: RefCell<Vec<(u8, String)>>,
}
impl sdk::Host for Host {
    fn print(&self, text: &str) {
        self.messages.borrow_mut().push(text.into());
    }
    fn now_ms(&self) -> u64 {
        self.elapsed.get()
    }
    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        self.elapsed.set(self.elapsed.get() + u64::from(ms));
        Ok(())
    }
    async fn request_device(&self, command: Command) -> sdk::Result<sdk::device::Reply> {
        assert_eq!(command, Command::Battery);
        let mut wait = true;
        std::future::poll_fn(|_| {
            if std::mem::take(&mut wait) {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        self.reads.set(self.reads.get() + 1);
        let mut bytes = [0u8; 20];
        bytes[0] = 1;
        bytes[4] = 87;
        sdk::device::Reply::decode(command, &bytes)
    }
    async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
        match Request::decode(bytes)? {
            Request::Mount(nodes) => {
                assert_eq!(nodes.len(), 4);
                assert_eq!(nodes[0].text, "0/0");
                assert_eq!(nodes[1].text, "--");
            }
            Request::Render(edits) => {
                assert_eq!(edits.len(), 1);
                self.renders
                    .borrow_mut()
                    .push((edits[0].index, edits[0].text.unwrap().to_owned()));
            }
            Request::PollActions => {
                self.polls.set(self.polls.get() + 1);
                if self.polls.get() == 1 {
                    return Ok(vec![2, 2]);
                }
            }
            Request::PollValues => unreachable!(),
            Request::Unmount => assert_eq!(self.polls.get(), 5),
        }
        Ok(Vec::new())
    }
}
#[test]
fn batched_clicks_clock_and_device_drive_only_dependent_nodes() {
    COUNT.set(0);
    let host = Host::default();
    let context = sdk::Context {
        args: &serde_json::Value::Null,
        host: &host,
    };
    let mut app = pin!(signals::main(&context));
    let bytes = std::mem::size_of_val(&*app);
    let mut cx = Context::from_waker(Waker::noop());
    for expected in [6, 8] {
        assert_eq!(app.as_mut().poll(&mut cx), Poll::Pending);
        assert_eq!(COUNT.get(), expected);
    }
    assert_eq!(app.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(host.elapsed.get(), 100);
    assert_eq!(host.reads.get(), 2);
    assert_eq!(
        *host.messages.borrow(),
        [
            "tick:0", "start", "tick:1", "tick:2", "tick:3", "tick:4", "end"
        ]
    );
    assert_eq!(
        *host.renders.borrow(),
        [
            (0, "4/4".to_owned()),
            (1, "87%".to_owned()),
            (0, "6/6".to_owned())
        ]
    );
    assert_eq!(COUNT.get(), 11); // 4 initial + 3 local + 4 fallback. Full would be 20.
    println!(
        "node evaluations={}/20 renders={} future={}B node={}B limit={}",
        COUNT.get(),
        host.renders.borrow().len(),
        bytes,
        std::mem::size_of::<sdk::view::Node>(),
        WIDGETS_MAX
    );
}
