use super::{abi, ready, sdk};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    process::Command,
};

#[allow(unused_parens, unused_variables, unused_imports)]
#[expect(
    clippy::eq_op,
    reason = "semantics.ts deliberately serializes 0 / 0 (NaN)"
)]
mod language {
    include!(concat!(env!("OUT_DIR"), "/semantics.rs"));
}
#[allow(unused_parens, unused_variables, unused_imports)]
mod screen {
    include!(concat!(env!("OUT_DIR"), "/screen.rs"));
}

#[derive(Default)]
struct Probe {
    messages: RefCell<Vec<String>>,
    open: Cell<bool>,
    closes: Cell<usize>,
}

impl Probe {
    fn context(&self) -> sdk::Context<'_, Self> {
        sdk::Context {
            args: &Value::Null,
            host: self,
        }
    }
}

impl sdk::Host for Probe {
    fn print(&self, text: &str) {
        self.messages.borrow_mut().push(text.to_owned());
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        assert!(!self.open.replace(true));
        Ok(sdk::Info {
            f_width: 480.,
            f_height: 320.,
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn close(&self) {
        assert!(self.open.replace(false));
        self.closes.set(self.closes.get() + 1);
    }
    fn begin(&self, _: u32) -> sdk::Result<()> {
        assert!(self.open.get());
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        assert!(self.open.get());
        Ok(true)
    }
    fn now_ms(&self) -> u64 {
        unreachable!()
    }
    fn draw(&self, _: abi::Draw) -> sdk::Result<()> {
        unreachable!()
    }
    fn text(&self, _: i32, _: i32, _: &str, _: i32, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    async fn request_json(&self, _: &str, _: &str) -> sdk::Result<Value> {
        unreachable!()
    }
    async fn request_device(
        &self,
        _: crate::device_wire::Command,
    ) -> sdk::Result<sdk::device::Reply> {
        panic!("unexpected input request")
    }
    async fn request_view(&self, _: &[u8]) -> sdk::Result<Vec<u8>> {
        unreachable!()
    }
}

#[test]
fn generated_code_matches_node() {
    let reference = Command::new("node")
        .arg("reference.mjs")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the differential test requires Node 24+");
    assert!(
        reference.status.success(),
        "{}",
        String::from_utf8_lossy(&reference.stderr)
    );
    let expected = String::from_utf8(reference.stdout).unwrap();
    let probe = Probe::default();
    ready(language::main(&probe.context())).unwrap();
    assert_eq!(
        *probe.messages.borrow(),
        expected.lines().collect::<Vec<_>>()
    );
}

#[test]
fn closing_a_stale_alias_does_not_close_the_next_display() {
    let probe = Probe::default();
    assert_eq!(ready(screen::main(&probe.context())).unwrap(), 800.);
    assert_eq!(probe.closes.get(), 2);
    assert!(!probe.open.get());
}

#[test]
fn closed_screen_operations_fail_before_calling_the_host() {
    let probe = Probe::default();
    let screen = probe.context().open().unwrap();
    let alias = screen.clone();
    screen.close();
    alias.close();
    assert_eq!(probe.closes.get(), 1);
    for result in [
        alias.info().map(drop),
        alias.begin(0.),
        alias.rect(0., 0., 1., 1., 0.),
        alias.text(0., 0., "text".into(), sdk::TextOptions::default()),
        ready(alias.present()).map(drop),
    ] {
        assert_eq!(result.unwrap_err(), "closed display handle");
    }
}

#[test]
fn array_length_limits_do_not_relax_explicit_u32_conversions() {
    for length in [4_294_967_296., f64::INFINITY] {
        assert!(sdk::Array::<f64>::from_length(length, |_| unreachable!()).is_err());
    }
    for length in [-1., 2.5, f64::NAN] {
        assert!(sdk::u32_value(length).is_err());
    }
}
