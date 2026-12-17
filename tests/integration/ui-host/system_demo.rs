extern crate alloc;
use embedts_device::wire as device_wire;

use embedts_device::abi;
use embedts_runtime::sdk;
mod motion;
#[allow(
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case,
    while_true
)]
mod leases {
    include!(concat!(env!("OUT_DIR"), "/leases.rs"));
}
#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod dashboard {
    include!(concat!(env!("OUT_DIR"), "/dashboard.rs"));
}
mod semantics;

#[allow(
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case,
    while_true
)]
mod app {
    include!(concat!(env!("OUT_DIR"), "/system_demo.rs"));
}

#[allow(unused_parens, unused_variables, unused_imports, non_snake_case)]
mod reactive {
    include!(concat!(env!("OUT_DIR"), "/reactive.rs"));
}

#[allow(unused_parens, unused_variables, unused_imports, non_snake_case)]
mod inline {
    include!(concat!(env!("OUT_DIR"), "/inline.rs"));
}

#[allow(
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case,
    while_true
)]
mod page {
    include!(concat!(env!("OUT_DIR"), "/page.rs"));
}

use embedts_ui_rslvgl::{Adapter, wire as view_wire};
use rs_lvgl_sys as lv;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    future::{Future, poll_fn},
    pin::pin,
    ptr::{self, NonNull},
    task::{Context, Poll, Waker},
};

struct Host {
    adapter: RefCell<Adapter>,
    root: NonNull<lv::lv_obj_t>,
    store: RefCell<Option<String>>,
    canvas: Cell<bool>,
    taps: Cell<u32>,
    elapsed: Cell<u64>,
    messages: RefCell<Vec<String>>,
    fail_operation: Cell<Option<&'static str>>,
}

impl sdk::Host for Host {
    fn print(&self, text: &str) {
        self.messages.borrow_mut().push(text.to_owned());
    }
    fn now_ms(&self) -> u64 {
        self.elapsed.get()
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        if children(self) != 0 || self.canvas.replace(true) {
            return Err("screen already leased".into());
        }
        Ok(sdk::Info {
            f_width: 480.,
            f_height: 480.,
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn close(&self) {
        assert!(self.canvas.replace(false));
    }
    fn begin(&self, _: u32) -> sdk::Result<()> {
        assert!(self.canvas.get());
        Ok(())
    }
    fn draw(&self, draw: abi::Draw) -> sdk::Result<()> {
        assert!(self.canvas.get());
        assert_eq!(draw.operation, 0);
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        assert!(self.canvas.get());
        Ok(true)
    }
    async fn sleep(&self, millis: u32) -> sdk::Result<()> {
        self.elapsed.set(self.elapsed.get() + u64::from(millis));
        let mut first = true;
        poll_fn(|_| {
            if std::mem::take(&mut first) {
                Poll::Pending
            } else {
                Poll::Ready(Ok(()))
            }
        })
        .await
    }
    async fn request_json(&self, operation: &str, args: &str) -> sdk::Result<Value> {
        if self.fail_operation.get() == Some(operation) {
            return Err(format!("injected {operation} failure").into());
        }
        let args: Value = serde_json::from_str(args).unwrap();
        assert_eq!(args[0], "launches.txt");
        Ok(match operation {
            "storage.exists" => json!(self.store.borrow().is_some()),
            "storage.read_text" => json!(self.store.borrow().as_deref().unwrap()),
            "storage.write_text" => {
                self.store
                    .replace(Some(args[1].as_str().unwrap().to_owned()));
                Value::Null
            }
            _ => unreachable!("{operation}"),
        })
    }

    async fn request_device(
        &self,
        command: crate::device_wire::Command,
    ) -> sdk::Result<sdk::device::Reply> {
        assert_eq!(command, crate::device_wire::Command::Battery);
        let mut reply = [0; 20];
        reply[0] = 1;
        reply[4] = 78;
        sdk::device::Reply::decode(command, &reply)
    }
    async fn request_view(&self, request: &[u8]) -> sdk::Result<Vec<u8>> {
        if self.canvas.get() {
            return Err("framebuffer already owns screen".into());
        }
        if self.fail_operation.get() == Some("poll") && request == [view_wire::POLL_ACTIONS] {
            return Err("injected poll failure".into());
        }
        if self.fail_operation.get() == Some("release") && request == [view_wire::UNMOUNT] {
            return Err("injected release failure".into());
        }
        if request == [view_wire::POLL_ACTIONS] && self.taps.get() > 0 {
            // SAFETY: run on the LVGL owner thread after mounting the demo's three widgets.
            unsafe {
                let screen = lv::lv_obj_get_child(self.root.as_ptr(), 0);
                let button = lv::lv_obj_get_child(screen, 2);
                assert!(!button.is_null());
                lv::lv_obj_send_event(
                    button,
                    lv::lv_event_code_t_LV_EVENT_CLICKED,
                    ptr::null_mut(),
                );
            }
            self.taps.set(self.taps.get() - 1);
        }
        Ok(self.adapter.borrow_mut().request(request)?)
    }
}

fn ready<F: Future>(future: F) -> F::Output {
    let Poll::Ready(result) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("expected an immediate result from the test host");
    };
    result
}

fn children(host: &Host) -> u32 {
    // SAFETY: the test display and its active screen outlive the host.
    unsafe { lv::lv_obj_get_child_count(host.root.as_ptr()) }
}

fn check_mount_rollback(context: &sdk::Context<'_, Host>) {
    let host = context.host;
    let node = |key: &str, text: &str| {
        sdk::view::Node::new(key.into(), text.into(), [0., 0., 80., 32.], None).unwrap()
    };
    // TSX and hand-built nodes must compare by value, not storage kind.
    let literal =
        sdk::view::Node::from_parts("first".into(), "Test".into(), [0., 0., 80., 32.], None)
            .unwrap();
    let duplicate = ready(sdk::view::mount(
        context,
        sdk::Array::from_vec(vec![literal.clone(), node("first", "other")]),
    ));
    assert_eq!(duplicate.err().unwrap(), "duplicate view key");
    assert_eq!(children(host), 0);
    let mount = |text| {
        ready(sdk::view::mount(
            context,
            sdk::Array::from_vec(vec![node("first", "Test"), node("second", text)]),
        ))
    };
    let error = mount("invalid\0text").err().expect("mount must fail");
    assert_eq!(error, "UI text contains a NUL");
    assert_eq!(children(host), 0);
    let handle = mount("valid").unwrap();
    assert_eq!(children(host), 1);
    ready(sdk::view::render(
        context,
        handle.clone(),
        sdk::Array::from_vec(vec![literal, node("second", "valid")]),
    ))
    .unwrap();
    let error = mount("duplicate").err().expect("duplicate mount must fail");
    assert_eq!(error, "a view is already mounted");
    assert_eq!(children(host), 1);
    host.fail_operation.set(Some("release"));
    assert_eq!(
        ready(sdk::view::unmount(context, handle.clone())).unwrap_err(),
        "injected release failure"
    );
    assert_eq!(children(host), 1);
    host.fail_operation.set(None);
    ready(sdk::view::unmount(context, handle.clone())).unwrap();
    let replacement = mount("replacement").unwrap();
    assert!(ready(sdk::view::poll_actions(context, handle.clone())).is_err());
    assert!(
        ready(sdk::view::render(
            context,
            handle.clone(),
            sdk::Array::from_vec(vec![node("first", "wrong"), node("second", "old")])
        ))
        .is_err()
    );
    assert!(ready(sdk::view::unmount(context, handle)).is_err());
    assert_eq!(children(host), 1);
    ready(sdk::view::unmount(context, replacement)).unwrap();
}

fn check_launch(context: &sdk::Context<'_, Host>, count: &str) {
    let host = context.host;
    host.taps.set(2);
    host.messages.borrow_mut().clear();
    {
        let mut app = pin!(app::main(context));
        let mut cx = Context::from_waker(Waker::noop());
        for _ in 0..3 {
            assert!(app.as_mut().poll(&mut cx).is_pending());
        }
    }
    assert_eq!(host.store.borrow().as_deref(), Some(count));
    let messages = host.messages.borrow();
    assert_eq!(messages.len(), 3);
    assert!(messages[0].starts_with(&format!("system-demo ready launches={count} ")));
    assert!(messages[1].starts_with("system-demo refresh=1 "));
    assert!(messages[2].starts_with("system-demo refresh=2 "));
    // SAFETY: the generated app mounted its status label on this thread.
    unsafe {
        let screen = lv::lv_obj_get_child(host.root.as_ptr(), 0);
        let status = lv::lv_obj_get_child(screen, 1);
        assert!(!status.is_null());
        let text = CStr::from_ptr(lv::lv_label_get_text(status))
            .to_str()
            .unwrap();
        assert!(text.starts_with(&format!("启动 {count} 次 · 刷新 2 次")));
    }
    host.adapter.borrow_mut().release();
    assert_eq!(children(host), 0);
}

fn check_page(context: &sdk::Context<'_, Host>) {
    let host = context.host;
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..50 {
        host.taps.set(4);
        host.messages.borrow_mut().clear();
        let mut app = pin!(page::main(context));
        for _ in 0..4 {
            assert!(app.as_mut().poll(&mut cx).is_pending());
            assert_eq!(children(host), 1);
        }
        assert_eq!(app.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
        assert_eq!(children(host), 0);
        let expected = [
            "page+:0",
            "counter+:0",
            "inc:1",
            "inc:2",
            "counter-:2",
            "page-:2",
        ];
        assert_eq!(*host.messages.borrow(), expected.repeat(2));
    }
    host.messages.borrow_mut().clear();
    host.fail_operation.set(Some("poll"));
    assert_eq!(
        ready(page::main(context)).unwrap_err(),
        "injected poll failure"
    );
    host.fail_operation.set(None);
    assert_eq!(children(host), 0);
    assert_eq!(*host.messages.borrow(), ["page+:0", "counter+:0"]);
    host.messages.borrow_mut().clear();
    {
        let mut app = pin!(page::main(context));
        assert!(app.as_mut().poll(&mut cx).is_pending());
    }
    host.adapter.borrow_mut().release(); // STOP, no calls into a dropped future
    assert_eq!(children(host), 0);
    assert_eq!(*host.messages.borrow(), ["page+:0", "counter+:0"]);
}

fn check_dashboard(context: &sdk::Context<'_, Host>) {
    let host = context.host;
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..10 {
        host.messages.borrow_mut().clear();
        let mut app = pin!(dashboard::main(context));
        assert!(app.as_mut().poll(&mut cx).is_pending());
        // SAFETY: same owner thread, the page stays mounted across the first four sleeps.
        unsafe {
            let root = lv::lv_obj_get_child(host.root.as_ptr(), 0);
            assert_eq!(lv::lv_obj_get_child_count(root), 9);
            let child = |i| lv::lv_obj_get_child(root, i);
            let text = |i| {
                CStr::from_ptr(lv::lv_label_get_text(child(i)))
                    .to_str()
                    .unwrap()
            };
            let send = |i| {
                lv::lv_obj_send_event(
                    child(i),
                    lv::lv_event_code_t_LV_EVENT_VALUE_CHANGED,
                    ptr::null_mut(),
                )
            };
            assert_eq!(text(1), "Bloom");
            assert_eq!(text(2), "+");
            let image = lv::lv_image_get_src(child(0)).cast::<lv::lv_image_dsc_t>();
            assert_eq!((*image).data_size, 18);
            assert_eq!(*(*image).data.cast::<u16>().add(4), 0xffff);
            assert_eq!(lv::lv_slider_get_value(child(8)), 50);
            lv::lv_obj_set_state(child(6), lv::lv_state_t_LV_STATE_CHECKED, false);
            send(6);
            for value in [73, 81] {
                lv::lv_slider_set_value(child(8), value, false);
                send(8);
            }
            assert!(app.as_mut().poll(&mut cx).is_pending());
            assert_eq!(text(3), "Battery  78%");
            assert_eq!(lv::lv_bar_get_value(child(4)), 78);
            assert!(app.as_mut().poll(&mut cx).is_pending());
            assert_eq!(text(5), "Hold");
            assert_eq!(text(7), "Target  81%");
        }
        for _ in 3..100 {
            assert!(app.as_mut().poll(&mut cx).is_pending());
        }
        assert_eq!(app.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
        assert_eq!(children(host), 0);
        assert_eq!(
            *host.messages.borrow(),
            [
                "meter mount samples=0 ticks=0",
                "meter release samples=1 ticks=100"
            ]
        );
    }
}

#[test]
fn generated_system_demo_uses_native_views_and_storage() {
    // The test owns LVGL and its display on this thread.
    let display = unsafe {
        lv::lv_init();
        lv::lv_display_create(480, 480)
    };
    assert!(!display.is_null());
    let root = NonNull::new(unsafe { lv::lv_display_get_screen_active(display) }).unwrap();
    {
        let host = Host {
            adapter: RefCell::new(unsafe { Adapter::new(root) }),
            root,
            store: RefCell::new(None),
            canvas: Cell::new(false),
            taps: Cell::new(0),
            elapsed: Cell::new(1024),
            messages: RefCell::new(Vec::new()),
            fail_operation: Cell::new(None),
        };
        let context = sdk::Context {
            args: &Value::Null,
            host: &host,
        };
        check_mount_rollback(&context);
        check_page(&context);
        check_dashboard(&context);
        host.messages.borrow_mut().clear();
        {
            let mut app = pin!(leases::main(&context));
            let mut cx = Context::from_waker(Waker::noop());
            for step in 0..40 {
                assert!(app.as_mut().poll(&mut cx).is_pending());
                assert_eq!(host.canvas.get(), step % 2 == 1);
                assert_eq!(children(&host), 1 - step % 2);
            }
            assert_eq!(app.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
            assert!(!host.canvas.get());
            assert_eq!(children(&host), 0);
            assert_eq!(*host.messages.borrow(), ["leases blocked=40 frames=20"]);
        }
        for mut app in [
            Box::pin(reactive::main(&context))
                as std::pin::Pin<Box<dyn Future<Output = sdk::Result<()>> + '_>>,
            Box::pin(inline::main(&context)),
        ] {
            host.taps.set(2);
            {
                for count in [1, 2, 2] {
                    assert!(
                        app.as_mut()
                            .poll(&mut Context::from_waker(Waker::noop()))
                            .is_pending()
                    );
                    // SAFETY: same owner thread and live LVGL display as check_launch.
                    unsafe {
                        let screen = lv::lv_obj_get_child(host.root.as_ptr(), 0);
                        assert!(!screen.is_null());
                        let value = lv::lv_obj_get_child(screen, 1);
                        assert!(!value.is_null());
                        assert_eq!(
                            CStr::from_ptr(lv::lv_label_get_text(value))
                                .to_str()
                                .unwrap(),
                            format!("Count {count}")
                        );
                    }
                }
            }
            host.adapter.borrow_mut().release();
        }
        check_launch(&context, "1");
        check_launch(&context, "2");
        for invalid in ["null", "bad JSON", "-1", "1.5", "1e999", "9007199254740991"] {
            host.store.replace(Some(invalid.into()));
            check_launch(&context, "1");
        }
        for operation in ["storage.read_text", "storage.write_text"] {
            host.fail_operation.set(Some(operation));
            let error = ready(app::main(&context)).unwrap_err();
            assert_eq!(error.to_string(), format!("injected {operation} failure"));
            assert_eq!(children(&host), 0);
            assert_eq!(host.store.borrow().as_deref(), Some("1"));
        }
    }
    unsafe {
        lv::lv_display_delete(display);
        lv::lv_deinit();
    }
}
