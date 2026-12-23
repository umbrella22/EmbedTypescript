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

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod math_projection {
    include!(concat!(env!("OUT_DIR"), "/math_projection.rs"));
}

#[test]
fn numeric_keys_skip_repeated_outputs_but_keep_raw_reads_effects_and_signed_zero() {
    #[derive(Default)]
    struct Panel {
        tick: Cell<usize>,
        samples: RefCell<Vec<usize>>,
        patches: RefCell<Vec<(usize, u8, String)>>,
    }
    impl sdk::Host for Panel {
        fn print(&self, text: &str) {
            assert_eq!(text, "sample");
            self.samples.borrow_mut().push(self.tick.get());
        }
        fn now_ms(&self) -> u64 {
            self.tick.get() as u64 * 10
        }
        async fn sleep(&self, _: u32) -> sdk::Result<()> {
            self.tick.set(self.tick.get() + 1);
            Ok(())
        }
        async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
            match Request::decode(bytes)? {
                Request::Mount(nodes) => {
                    let labels: Vec<_> = nodes.iter().map(|node| node.text).collect();
                    assert_eq!(labels, ["0", "0:0", "Infinity", "0"]);
                }
                Request::Render(edits) => {
                    for edit in edits {
                        self.patches.borrow_mut().push((
                            self.tick.get(),
                            edit.index,
                            edit.text.unwrap().to_owned(),
                        ));
                    }
                }
                Request::PollActions | Request::Unmount => (),
                Request::PollValues => unreachable!(),
            }
            Ok(Vec::new())
        }
    }
    COUNTS.with_borrow_mut(|counts| counts.clear());
    let panel = Panel::default();
    let context = sdk::Context {
        host: &panel,
        args: &serde_json::Value::Null,
    };
    let mut task = pin!(math_projection::main(&context));
    assert_eq!(
        task.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(()))
    );
    assert_eq!(*panel.samples.borrow(), [2, 3, 4]);
    assert_eq!(
        *panel.patches.borrow(),
        [
            (1, 1, "4:0".into()),
            (2, 0, "1".into()),
            (2, 1, "-12:1".into()),
            (2, 2, "-Infinity".into()),
            (3, 0, "0".into()),
            (3, 1, "-12:0".into()),
            (3, 2, "NaN".into()),
            (5, 0, "1".into()),
            (5, 1, "12:1".into()),
            (6, 0, "0".into()),
            (6, 1, "0:0".into()),
        ]
    );
    COUNTS.with_borrow(|counts| {
        println!("including mount: {counts:?}");
        assert_eq!(counts["level"], 5);
        assert_eq!(counts["mixed"], 6);
        assert_eq!(counts["sign"], 3);
        assert_eq!(counts["probe"], 7);
    });
}

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod components {
    include!(concat!(env!("OUT_DIR"), "/components.rs"));
}

#[test]
fn component_slots_track_readings_and_rejected_native_inputs_independently() {
    #[derive(Default)]
    struct Meter {
        polls: Cell<usize>,
        patches: RefCell<Vec<(usize, usize, Option<String>, Option<u8>)>>,
        actions: RefCell<Vec<String>>,
    }
    impl sdk::Host for Meter {
        fn print(&self, s: &str) {
            self.actions.borrow_mut().push(s.to_owned());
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
                    assert_eq!(nodes.len(), 5);
                    assert_eq!(
                        (
                            nodes[0].text,
                            nodes[1].text,
                            nodes[2].text,
                            nodes[3].value,
                            nodes[4].text
                        ),
                        ("Workshop", "kWh", "1", 1, "12")
                    );
                    assert_ne!(nodes[0].appearance.style.radius, 6);
                    assert_eq!(nodes[4].appearance.style.radius, 6);
                }
                Request::PollValues => {
                    self.polls.set(self.polls.get() + 1);
                    if self.polls.get() == 1 {
                        return Ok(vec![3, 0]);
                    }
                }
                Request::Render(edits) => {
                    for edit in edits {
                        self.patches.borrow_mut().push((
                            self.polls.get(),
                            edit.index as usize,
                            edit.text.map(str::to_owned),
                            edit.value,
                        ));
                    }
                }
                Request::Unmount => (),
                Request::PollActions => unreachable!(),
            }
            Ok(Vec::new())
        }
    }
    COUNTS.with_borrow_mut(|counts| counts.clear());
    let panel = Meter::default();
    let context = sdk::Context {
        host: &panel,
        args: &serde_json::Value::Null,
    };
    let mut task = pin!(components::main(&context));
    assert_eq!(
        task.as_mut().poll(&mut Context::from_waker(Waker::noop())),
        Poll::Ready(Ok(()))
    );
    assert_eq!(*panel.actions.borrow(), ["enter", "toggle", "leave"]);
    assert_eq!(
        *panel.patches.borrow(),
        [
            (1, 3, None, Some(1)),
            (2, 4, Some("19".into()), None),
            (3, 2, Some("2".into()), None),
            (3, 4, Some("20".into()), None),
            (4, 3, None, Some(0))
        ]
    );
    COUNTS.with_borrow(|counts| {
        println!("including mount: {counts:?}");
        assert_eq!(
            [
                counts["brand"],
                counts["units"],
                counts["usage"],
                counts["relay"],
                counts["raw"]
            ],
            [1, 1, 2, 3, 3]
        );
    });
}
