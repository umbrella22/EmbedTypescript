extern crate alloc;
use embedts_device::view_wire::Request;
use embedts_runtime::sdk;
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::BTreeMap,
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
mod app {
    include!(concat!(env!("OUT_DIR"), "/stability.rs"));
}

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod guard_order {
    include!(concat!(env!("OUT_DIR"), "/guard_order.rs"));
}

thread_local! {
    static COUNTS: RefCell<BTreeMap<String, usize>> = const { RefCell::new(BTreeMap::new()) };
}
fn count(key: &str) {
    COUNTS.with_borrow_mut(|all| *all.entry(key.into()).or_default() += 1);
}
fn measured_node(
    key: Cow<'static, str>,
    text: Cow<'static, str>,
    bounds: [f64; 4],
    click: Option<Cow<'static, str>>,
) -> sdk::Result<sdk::view::Node> {
    count(&key);
    sdk::view::Node::from_parts(key, text, bounds, click)
}

#[derive(Default)]
struct Host {
    round: Cell<usize>,
    reports: Cell<usize>,
    renders: Cell<usize>,
}
impl sdk::Host for Host {
    fn print(&self, text: &str) {
        assert_eq!(text, "low");
        self.reports.set(self.reports.get() + 1);
    }
    fn now_ms(&self) -> u64 {
        self.round.get() as u64 * 16
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        self.round.set(self.round.get() + 1);
        Ok(())
    }
    async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
        match Request::decode(bytes)? {
            Request::Mount(nodes) => {
                assert_eq!(nodes[0].text, "充足");
                assert_eq!(nodes[4].text, "0");
                COUNTS.with_borrow_mut(|counts| counts.clear());
            }
            Request::Render(changes) => {
                let round = self.round.get();
                assert_eq!(round, self.renders.get() + 1);
                self.renders.set(round);
                let percent = [99, 98, 97, 80, 79, 78, 77, 30, 29][round - 1];
                let level = match round {
                    1..=4 => "充足",
                    5..=8 => "正常",
                    _ => "低电量",
                };
                let mut expected = vec![(1, format!("{level} · {percent}%"))];
                if round == 5 || round == 9 {
                    expected.insert(0, (0, level.to_owned()));
                    expected.push((2, format!("档位：{level}")));
                }
                if round == 9 {
                    expected.extend([(3, "!".into()), (4, "1".into()), (5, "!".into())]);
                }
                let actual: Vec<_> = changes
                    .iter()
                    .map(|c| (c.index, c.text.unwrap().to_owned()))
                    .collect();
                assert_eq!(actual, expected);
            }
            Request::Unmount | Request::PollActions => (),
            Request::PollValues => unreachable!(),
        }
        Ok(Vec::new())
    }
}

#[test]
fn only_stable_consumers_skip_the_seven_same_level_updates() {
    let host = Host::default();
    let context = sdk::Context {
        host: &host,
        args: &serde_json::Value::Null,
    };
    let mut app = pin!(app::main(&context));
    assert_eq!(
        app.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(()))
    );
    assert_eq!(host.round.get(), 11);
    assert_eq!(host.reports.get(), 2);
    assert_eq!(host.renders.get(), 9);
    COUNTS.with_borrow(|counts| {
        println!(
            "after mount: {counts:?}; future={}B",
            std::mem::size_of_val(&*app)
        );
        assert_eq!(counts["compute"], 9);
        assert_eq!(counts["level"], 2);
        assert_eq!(counts["shared"], 2);
        assert_eq!(counts["mixed"], 9);
        assert_eq!(counts["low"], 1);
        assert_eq!(counts["bucket"], 1);
        assert_eq!(counts["probe"], 10);
    });
}

#[test]
fn native_invalidation_is_per_slot_and_an_effect_splits_a_shared_guard() {
    #[derive(Default)]
    struct Panel {
        renders: Cell<usize>,
    }
    impl sdk::Host for Panel {
        fn print(&self, _: &str) {
            unreachable!()
        }
        fn now_ms(&self) -> u64 {
            0
        }
        async fn sleep(&self, _: u32) -> sdk::Result<()> {
            unreachable!()
        }
        async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
            match Request::decode(bytes)? {
                Request::Mount(nodes) => {
                    assert_eq!(
                        (nodes[0].text, nodes[1].value, nodes[3].text),
                        ("A", 1, "B")
                    );
                }
                Request::PollValues if self.renders.get() == 0 => return Ok(vec![1, 0]),
                Request::Render(edits) => {
                    let n = self.renders.get();
                    let fields: Vec<_> = edits.iter().map(|e| (e.index, e.text, e.value)).collect();
                    match n {
                        // The ignored toggle must be restored even though A is clean.
                        // Only B comes after the write and sees it on this pass.
                        0 => assert_eq!(fields, [(1, None, Some(1)), (3, Some("b"), None)]),
                        1 => assert_eq!(fields, [(0, Some("a"), None), (1, None, Some(0))]),
                        _ => panic!("extra render"),
                    }
                    self.renders.set(n + 1);
                }
                Request::PollValues | Request::Unmount => (),
                Request::PollActions => unreachable!(),
            }
            Ok(Vec::new())
        }
    }
    let panel = Panel::default();
    let context = sdk::Context {
        host: &panel,
        args: &serde_json::Value::Null,
    };
    let mut task = pin!(guard_order::main(&context));
    assert_eq!(
        task.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(()))
    );
    assert_eq!(panel.renders.get(), 2);
}
