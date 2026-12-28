use super::*;

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod extension {
    include!(concat!(env!("OUT_DIR"), "/extension.rs"));
}

#[test]
fn clock_key_and_optional_output_follow_the_real_control_flow() {
    for (pressed, feedback) in [(false, true), (true, false), (true, true)] {
        let board = Board {
            pressed,
            feedback,
            ..Default::default()
        };
        let ctx = sdk::Context {
            host: &board,
            args: &Value::Null,
        };
        assert!(ctx.open().is_err());
        let mut instance = Instance::default();
        for i in 1..=3 {
            assert_eq!(instance.start(app::main(&ctx)), Poll::Pending);
            assert_eq!(board.timer.get(), Some(25));
            board.fire();
            assert_eq!(instance.poll(), Poll::Ready(Ok(())));
            assert_eq!(board.output.get(), if feedback && pressed { i } else { 0 });
            assert_eq!(
                board.messages.borrow().last().unwrap(),
                &format!("elapsed=25 pressed={pressed}")
            );
            assert!(matches!(instance.poll(), Poll::Ready(Err(_))));
            instance.stop();
        }
    }
}

#[test]
fn cancel_failure_and_restart_release_pending_state() {
    let board = Board {
        offline: true,
        pressed: true,
        ..Default::default()
    };
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    let mut instance = Instance::default();
    assert!(matches!(instance.poll(), Poll::Ready(Err(_))));
    for _ in 0..4 {
        assert_eq!(instance.start(app::main(&ctx)), Poll::Pending);
        assert!(matches!(
            instance.start(app::main(&ctx)),
            Poll::Ready(Err(_))
        ));
        instance.stop();
        instance.stop();
        assert_eq!(board.timer.get(), None);
        assert_eq!(instance.start(app::main(&ctx)), Poll::Pending);
        board.fire();
        assert_eq!(
            instance.poll(),
            Poll::Ready(Err("transport disconnected".into()))
        );
        assert!(board.messages.borrow().is_empty());
        assert_eq!(board.timer.get(), None);
        instance.stop();
    }
}

// Exercise the same borrowed reply adapter as the dynamic image. Every request
// overwrites the previous buffer, even when the preceding result is still in use.
mod wire {
    use super::*;
    use embedts_device::abi::{self, Api, Bytes, Surface};
    use embedts_runtime::bridge;
    use std::ffi::c_void;
    type Ptr = *const c_void;

    #[derive(Default)]
    struct Channel {
        log: RefCell<Vec<String>>,
        calls: RefCell<Vec<(String, String)>>,
        bytes: RefCell<Vec<u8>>,
        code: Cell<i32>,
        replies: Cell<u32>,
        optional: bool,
        failure: Option<&'static str>,
    }
    // All pointers below refer to the test-local Channel, kept alive through STOP.
    unsafe fn channel<'a>(p: Ptr) -> &'a Channel {
        unsafe { &*p.cast::<Channel>() }
    }
    unsafe fn text(bytes: Bytes) -> String {
        String::from_utf8_lossy(unsafe { bytes.as_slice() }).into_owned()
    }
    unsafe extern "C" fn log(p: Ptr, b: Bytes, _: bool) {
        unsafe { channel(p).log.borrow_mut().push(text(b)) };
    }
    unsafe extern "C" fn request(p: Ptr, op: Bytes, args: Bytes) -> i32 {
        let (ch, op, args) = unsafe { (channel(p), text(op), text(args)) };
        ch.calls.borrow_mut().push((op.clone(), args));
        let value = match (op.as_str(), ch.failure) {
            ("meter.read", Some("transport")) => return abi::FAILED,
            ("meter.read", Some("denied")) => {
                ch.code.set(-13);
                "denied"
            }
            ("meter.read", Some("bad type")) => r#"{"label":"A","value":false}"#,
            ("meter.read", Some("broken json")) => "{",
            ("meter.read", _) => r#"{"label":"sample","value":42}"#,
            ("system.supports", _) if !ch.optional => "false",
            ("system.supports" | "meter.mark", _) => "true",
            _ => return abi::FAILED,
        };
        let mut bytes = ch.bytes.borrow_mut();
        bytes.clear();
        bytes.extend_from_slice(value.as_bytes());
        abi::COMPLETE
    }
    unsafe extern "C" fn reply(p: Ptr, out: *mut abi::ServiceReply) {
        let ch = unsafe { channel(p) };
        ch.replies.set(ch.replies.get() + 1);
        unsafe {
            out.write(abi::ServiceReply {
                code: ch.code.get(),
                bytes: Bytes::new(&ch.bytes.borrow()),
            })
        };
    }
    // Reject every unadvertised operation. These allocator slots are not used by
    // the Rust test host, which keeps its own process allocator and panic policy.
    extern "C" fn alloc(_: usize, _: usize) -> *mut u8 {
        std::ptr::null_mut()
    }
    unsafe extern "C" fn free(_: *mut u8, _: usize, _: usize) {}
    extern "C" fn panic() -> ! {
        std::process::abort()
    }
    unsafe extern "C" fn now_ms(_: Ptr) -> u64 {
        0
    }
    unsafe extern "C" fn open(_: Ptr, _: *mut abi::ScreenInfo) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn close(_: Ptr) {}
    unsafe extern "C" fn begin(_: Ptr, _: u32) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn draw(_: Ptr, _: abi::Draw) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn paint(_: Ptr, _: i32, _: i32, _: Bytes, _: i32, _: u32) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn reject(_: Ptr, _: u32, _: u32) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn no_reply(_: Ptr) -> i32 {
        abi::FAILED
    }
    unsafe extern "C" fn no_view(_: Ptr, _: Bytes) -> i32 {
        abi::FAILED
    }
    fn api(channel: &Channel) -> Api {
        Api {
            context: std::ptr::from_ref(channel).cast(),
            args: Bytes::new(b"{}"),
            alloc,
            free,
            panic,
            print: log,
            now_ms,
            surface: Surface {
                open,
                close,
                begin,
                draw,
                text: paint,
            },
            wait: reject,
            reply: no_reply,
            request_json: request,
            request_view: no_view,
            request_device: reject,
            reply_service: reply,
        }
    }
    #[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
    mod outcome {
        include!(concat!(env!("OUT_DIR"), "/outcome.rs"));
    }

    #[test]
    fn typed_failures_distinguish_transport_reply_and_decode_without_retry() {
        for (failure, expected) in [
            (None, "2 true 42 sample"),
            (Some("transport"), "2 false meter.read host 0 true"),
            (Some("denied"), "2 false meter.read host -13 true"),
            (Some("bad type"), "2 false meter.read decode 0 true"),
            (Some("broken json"), "2 false meter.read decode 0 true"),
            (Some("cancel"), ""),
        ] {
            let ch = Channel {
                failure,
                ..Default::default()
            };
            let api = api(&ch);
            let host = unsafe { bridge::Host::new(&api) };
            let ctx = sdk::Context {
                host: &host,
                args: &Value::Null,
            };
            let mut task = Instance::default();
            let state = task.start(outcome::main(&ctx));
            assert_eq!(
                *ch.calls.borrow(),
                [("meter.read".to_owned(), r#"["A",2]"#.to_owned())]
            );
            if failure == Some("cancel") {
                assert_eq!(state, Poll::Pending);
                task.stop();
                assert_eq!(*ch.log.borrow(), ["bad argument"]);
                assert_eq!(ch.replies.get(), 0);
                continue;
            }
            let end = if state.is_pending() {
                task.poll()
            } else {
                state
            };
            assert_eq!(end, Poll::Ready(Ok(())));
            task.stop();
            assert_eq!(ch.calls.borrow().len(), 1);
            assert_eq!(*ch.log.borrow(), ["bad argument", expected]);
        }

        // Existing Rust hosts only supply messages, never fabricated codes.
        let board = Board::default();
        let ctx = sdk::Context {
            host: &board,
            args: &Value::Null,
        };
        assert_eq!(
            Instance::default().start(outcome::main(&ctx)),
            Poll::Ready(Ok(()))
        );
        assert_eq!(
            *board.messages.borrow(),
            ["bad argument", "2 false meter.read host 0 true"]
        );
    }

    #[test]
    fn typed_extension_round_trips_and_optional_absence_skips_the_call() {
        for optional in [true, false] {
            let ch = Channel {
                optional,
                ..Default::default()
            };
            let api = api(&ch);
            let host = unsafe { bridge::Host::new(&api) };
            let ctx = sdk::Context {
                host: &host,
                args: &Value::Null,
            };
            let mut instance = Instance::default();
            assert_eq!(instance.start(extension::main(&ctx)), Poll::Pending);
            assert_eq!(instance.poll(), Poll::Pending);
            if optional {
                assert_eq!(instance.poll(), Poll::Pending);
            }
            assert_eq!(instance.poll(), Poll::Ready(Ok(())));
            instance.stop();
            let mut expected = vec![
                ("meter.read".into(), r#"["axis\"X",2]"#.into()),
                ("system.supports".into(), r#"["meter.mark",2]"#.into()),
            ];
            if optional {
                expected.push(("meter.mark".into(), "[true]".into()));
            }
            assert_eq!(*ch.calls.borrow(), expected);
            assert_eq!(*ch.log.borrow(), ["sample=42"]);
        }
    }
    #[test]
    fn failed_start_rejected_reply_invalid_payload_and_cancel_are_distinct() {
        for failure in ["transport", "denied", "broken json", "bad type", "cancel"] {
            let ch = Channel {
                failure: Some(failure),
                ..Default::default()
            };
            let api = api(&ch);
            let host = unsafe { bridge::Host::new(&api) };
            let ctx = sdk::Context {
                host: &host,
                args: &Value::Null,
            };
            let mut instance = Instance::default();
            let first = instance.start(extension::main(&ctx));
            if failure == "transport" {
                assert!(matches!(first, Poll::Ready(Err(_))));
            } else {
                assert_eq!(first, Poll::Pending);
                if failure != "cancel" {
                    let Poll::Ready(Err(message)) = instance.poll() else {
                        panic!("expected {failure}")
                    };
                    if failure == "denied" {
                        assert_eq!(message, "denied (-13)");
                    }
                }
            }
            instance.stop();
            assert_eq!(
                ch.replies.get(),
                u32::from(!matches!(failure, "cancel" | "transport"))
            );
            assert!(ch.log.borrow().is_empty());
            assert_eq!(ch.calls.borrow().len(), 1);
        }
    }
}

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod telemetry {
    include!(concat!(env!("OUT_DIR"), "/telemetry.rs"));
}

#[test]
fn synthetic_samples_need_no_device_or_display() {
    let board = Board::default();
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    assert_eq!(
        Instance::default().start(telemetry::main(&ctx)),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        &*board.messages.borrow(),
        &["stale", "snapshot 3 1 true 1 4 6 6 2"]
    );
}

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod bounds {
    include!(concat!(env!("OUT_DIR"), "/bounds.rs"));
}

#[test]
fn indexing_never_grows_a_dense_array_or_panics() {
    let board = Board::default();
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    assert_eq!(
        Instance::default().start(bounds::main(&ctx)),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        &*board.messages.borrow(),
        &[
            "invalid packet",
            "invalid packet",
            "invalid packet",
            "invalid packet",
            "missing -1 length 2",
            "index rejected",
            "preserved 4 0"
        ]
    );
}

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod cleanup {
    include!(concat!(env!("OUT_DIR"), "/cleanup.rs"));
}

#[test]
fn pending_finally_preserves_returns_overrides_errors_and_releases_timers_on_stop() {
    let board = Board::default();
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    let mut instance = Instance::default();
    assert_eq!(instance.start(cleanup::main(&ctx)), Poll::Pending);
    assert_eq!(board.timer.get(), Some(5));
    instance.stop();
    assert_eq!(board.timer.get(), None);
    assert!(board.messages.borrow().is_empty());
    assert_eq!(instance.start(cleanup::main(&ctx)), Poll::Pending);
    board.fire();
    assert_eq!(instance.poll(), Poll::Pending);
    assert_eq!(
        &*board.messages.borrow(),
        &["cleanup", "ok 7", "Error: lost"]
    );
    assert_eq!(board.timer.get(), Some(5));
    board.fire();
    assert_eq!(instance.poll(), Poll::Ready(Ok(())));
    assert_eq!(
        &*board.messages.borrow(),
        &["cleanup", "ok 7", "Error: lost", "cleanup", "override"]
    );
    assert_eq!(board.timer.get(), None);
}

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod templates {
    include!(concat!(env!("OUT_DIR"), "/templates.rs"));
}

#[test]
fn templates_preserve_order_and_stop_at_the_first_error() {
    let board = Board::default();
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    assert_eq!(
        Instance::default().start(templates::main(&ctx)),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        &*board.messages.borrow(),
        &[
            "温度 12° true false 0",
            "片段 2",
            "1e-7 / 1e+21 / Infinity / NaN",
            "3",
            "true true true",
            "ready",
            "false off"
        ]
    );
    let generated = include_str!(concat!(env!("OUT_DIR"), "/templates.rs"));
    assert!(!generated.contains("sdk::concat("));
    assert!(generated.contains("sdk::string("));
    assert!(generated.contains(r#"_name.as_str() == "ready""#));
    assert!(generated.contains(r#""off" != v"#));
    assert!(generated.contains("_other.as_str()"));
    assert!(!generated.contains("_maybe.as_str()"));
    assert!(generated.contains("_mode.borrow().clone()"));
}

#[allow(unused_imports, unused_variables, unused_parens, non_snake_case)]
mod integers {
    include!(concat!(env!("OUT_DIR"), "/integers.rs"));
}

#[test]
fn integer_fast_paths_preserve_number_semantics_and_checked_reads() {
    let board = Board::default();
    let ctx = sdk::Context {
        host: &board,
        args: &Value::Null,
    };
    assert_eq!(
        Instance::default().start(integers::main(&ctx)),
        Poll::Ready(Ok(()))
    );
    assert_eq!(
        &*board.messages.borrow(),
        &[
            "5091",
            "-2 true 31 31",
            "-1 true 32 32",
            "0 true 33 33",
            "0 true 34 34",
            "-1 Error: invalid array index 4",
            "11",
            "-Infinity -Infinity -0.6666666666666666 -4000000000",
            "-Infinity -1 -0.3333333333333333 -2000000000",
            "Infinity Infinity 0 0",
            "-Infinity",
            "2147483648",
            "2147483645 2147483648",
            "2147483646 2147483649",
            "2147483647 2147483650",
            "-2147483648 -2147483651",
            "2147483645",
            "-2147483646",
            "1",
            "3",
            "5",
            "33",
            "34",
            "35",
        ]
    );
    let code = include_str!(concat!(env!("OUT_DIR"), "/integers.rs"));
    assert!(!code.contains("<= 2147483647_i32"));
    assert!(!code.contains(">= -2147483648_i32"));
    assert!(code.contains(".div_euclid("));
    assert!(code.contains("sdk::get_at_index("));
    assert!(code.contains("sdk::at_index("));
    assert!(code.contains("sdk::remainder("));
}
