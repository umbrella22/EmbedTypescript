//! Run the actual TSX through both compiler paths, including async present.
#![allow(
    unused_imports,
    unused_parens,
    unused_variables,
    non_snake_case,
    dead_code
)]
extern crate alloc;
use embedts_device::damage;
use embedts_runtime::sdk;
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};
#[path = "../../../../crates/builder/src/preview/surface.rs"]
mod surface;
use surface::Surface;
mod pulse {
    include!(concat!(env!("OUT_DIR"), "/pulse.rs"));
}
mod control {
    include!(concat!(env!("OUT_DIR"), "/control.rs"));
}
struct Host {
    surface: RefCell<Surface>,
    ms: Cell<u64>,
    report: RefCell<String>,
}
impl Host {
    fn new() -> Self {
        Self {
            surface: RefCell::new(Surface::new(480, 480)),
            ms: Cell::new(0),
            report: RefCell::new(String::new()),
        }
    }
    fn context(&self) -> sdk::Context<'_, Self> {
        sdk::Context {
            args: &serde_json::Value::Null,
            host: self,
        }
    }
}
impl sdk::Host for Host {
    fn print(&self, text: &str) {
        self.report.borrow_mut().push_str(text);
    }
    fn now_ms(&self) -> u64 {
        self.ms.get()
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 480.,
            f_height: 480.,
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn begin(&self, c: u32) -> sdk::Result<()> {
        self.surface.borrow_mut().begin(c);
        Ok(())
    }
    fn draw(&self, d: sdk::Draw) -> sdk::Result<()> {
        assert_eq!(d.operation, 0);
        self.surface
            .borrow_mut()
            .fill(d.coordinates[..4].try_into().unwrap(), d.color);
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        let mut wait = true;
        std::future::poll_fn(|_| {
            if std::mem::take(&mut wait) {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
        Ok(self.surface.borrow().damage.is_some())
    }
}
#[test]
fn same_tsx_same_pixels() {
    let (a, b) = (Host::new(), Host::new());
    let (ctx_a, ctx_b) = (a.context(), b.context());
    let mut auto = pin!(pulse::main(&ctx_a));
    let mut full = pin!(control::main(&ctx_b));
    let mut cx = Context::from_waker(Waker::noop());
    let mut writes = [0; 2];
    let mut damage = [0; 2];
    let mut covered = [0; 2];
    for i in 0..192 {
        assert_eq!(auto.as_mut().poll(&mut cx), Poll::Pending);
        assert_eq!(full.as_mut().poll(&mut cx), Poll::Pending);
        // Advance the mock clock *after* publication. The 20 ms first render
        // is not a gap, 52 is the first gap and exactly 40 is not late.
        let dt = match i {
            0 => 20,
            1 => 52,
            2 => 40,
            _ => 16,
        };
        a.ms.set(a.ms.get() + dt);
        b.ms.set(b.ms.get() + dt);
        let (left, right) = (a.surface.borrow(), b.surface.borrow());
        assert!(left.pixels == right.pixels, "frame {i}");
        for (j, s) in [&*left, &*right].into_iter().enumerate() {
            writes[j] += s.writes;
            let [x0, y0, x1, y1] = s.damage.unwrap();
            damage[j] += (x1 - x0) * (y1 - y0);
            for r in s.windows.regions() {
                covered[j] += (r.end_x - r.x) * (r.end_y - r.y);
            }
        }
        if i == 96 {
            assert_eq!(left.writes, 3736);
            assert_eq!(left.windows.regions().len(), 4);
            assert!(
                left.windows
                    .regions()
                    .iter()
                    .all(|r| r.end_x <= 66 || r.x >= 428)
            );
        }
    }
    assert_eq!(auto.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    assert_eq!(full.as_mut().poll(&mut cx), Poll::Ready(Ok(())));
    for host in [&a, &b] {
        assert_eq!(
            *host.report.borrow(),
            "pulse n=192 ms=3136 late40=1 p95=16 p99=40 max=52 firstGap=52 restMax=40"
        );
    }
    assert_eq!(
        damage,
        [480 * 480 + 190 * 22 * 56 + 398 * 56, 192 * 480 * 480]
    );
    assert_eq!(
        covered,
        [
            480 * 480 + 190 * 22 * 56 + 2 * (12 * 56 + 6 * 18),
            192 * 480 * 480
        ]
    );
    println!("frames=192 auto/full writes={writes:?} bounding={damage:?} covered={covered:?}");
}
