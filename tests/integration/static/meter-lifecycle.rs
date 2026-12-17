//! Compile as an independent consumer of the generated Rust app. The virtual
//! meter and expected checkpoint are separate; no device or wall clock needed.
use embedts_app::{Value, instance::Instance, run, sdk, services};
use std::{cell::Cell, future::poll_fn, task::Poll};

struct Lease<'a>(&'a Cell<bool>);
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        assert!(self.0.replace(false));
    }
}

#[derive(Default)]
struct Host {
    leased: Cell<bool>,
    version: Cell<u16>,
    total: Cell<u32>,
    checkpoint: Cell<u32>,
    calls: Cell<usize>,
    full: Cell<bool>,
    offline: Cell<bool>,
}

impl Host {
    async fn wait(&self) {
        assert!(!self.leased.replace(true));
        let _lease = Lease(&self.leased);
        let mut first = true;
        poll_fn(|_| {
            if std::mem::take(&mut first) {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }
}

impl sdk::Host for Host {
    fn now_ms(&self) -> u64 {
        unreachable!()
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    fn print(&self, _: &str) {}
    async fn request_json(&self, _: &str, _: &str) -> sdk::Result<Value> {
        panic!("unexpected fallback or duplicate dispatch")
    }
    fn local_supports(&self, name: &str, v: u16) -> Option<bool> {
        if self.version.get() == 0 {
            return None;
        }
        Some(v == self.version.get() && services::declared(name, v))
    }
}

impl services::Host for Host {
    async fn call_water_read_v1(&self) -> sdk::Result<services::Reply_water_read_v1> {
        self.calls.set(self.calls.get() + 1);
        self.wait().await;
        Ok(services::Reply_water_read_v1 {
            f_checkpoint: self.checkpoint.get().into(),
            f_total: self.total.get().into(),
        })
    }

    async fn call_water_enqueue_v1(&self, from: f64, to: f64, litres: f64) -> sdk::Result<bool> {
        self.calls.set(self.calls.get() + 1);
        self.wait().await;
        assert_eq!(from, f64::from(self.checkpoint.get()));
        assert_eq!(to, f64::from(self.total.get()));
        assert!(to > from && litres == to - from);
        if self.offline.get() {
            return Err("offline".into());
        }
        if self.full.get() {
            return Ok(false);
        }
        self.checkpoint.set(self.total.get());
        Ok(true)
    }
}

fn main() {
    let host = Host::default();
    let mut app = Instance::default();
    for version in [0, 2] {
        host.version.set(version);
        let Poll::Ready(Err(error)) = app.start(run(&host, &Value::Null)) else {
            panic!("missing version was accepted")
        };
        assert!(error.contains("missing service water.enqueue v1"));
        assert_eq!(host.calls.get(), 0);
        app.stop();
    }
    host.version.set(1);

    let cycles: u32 = std::env::args()
        .nth(1)
        .map(|v| v.parse().unwrap())
        .unwrap_or(10_000);
    let mut seed = 0x52db31u32;
    let mut expected = 0;
    let mut counts = [0; 5];
    for sample in 1..=cycles {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let case = (seed % 5) as usize;
        counts[case] += 1;
        host.calls.set(0);
        host.total.set(sample);
        host.full.set(case == 2);
        host.offline.set(case == 3);
        assert!(app.start(run(&host, &Value::Null)).is_pending());
        assert!(host.leased.get());
        if case != 0 {
            assert!(app.poll().is_pending());
            assert!(host.leased.get());
            if case != 1 {
                let Poll::Ready(result) = app.poll() else {
                    panic!("unexpected wait")
                };
                if case == 3 {
                    assert_eq!(result.unwrap_err(), "offline");
                } else {
                    result.unwrap();
                }
                if case == 4 {
                    expected = sample;
                }
            }
        }
        app.stop();
        app.stop();
        assert!(!host.leased.get());
        assert_eq!(host.calls.get(), if case == 0 { 1 } else { 2 });
        assert_eq!(host.checkpoint.get(), expected);
    }
    assert!(counts.iter().all(|&n| n > 0));
    println!(
        "cycles={cycles} cancel_read={} cancel_enqueue={} full={} failed={} committed={} leased=false",
        counts[0], counts[1], counts[2], counts[3], counts[4]
    );
}
