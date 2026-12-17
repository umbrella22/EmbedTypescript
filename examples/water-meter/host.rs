//! Deterministic simulator. No display driver, network or persistent storage.
//! Each call to wake starts a fresh TS task; the simulated device outlives it.
use core::{cell::Cell, task::Poll};
use embedts_app::{Value, instance::Instance, run, sdk};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Report {
    from: u32,
    to: u32,
    litres: u32,
}

struct Meter {
    reading: Cell<f64>,
    log: fn(&str),
    // One-slot outbox and the last enqueued total, NOT the last sample.
    journal: Cell<(u32, Option<Report>)>,
}

impl sdk::Host for Meter {
    fn now_ms(&self) -> u64 {
        unreachable!()
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    fn print(&self, line: &str) {
        (self.log)(line);
    }
    fn local_supports(&self, name: &str, version: u16) -> Option<bool> {
        #[cfg(feature = "native-services")]
        return Some(embedts_app::services::declared(name, version));
        #[cfg(not(feature = "native-services"))]
        Some(version == 1 && matches!(name, "water.read" | "water.enqueue"))
    }
    #[cfg(not(feature = "native-services"))]
    async fn request_json(&self, op: &str, args: &str) -> sdk::Result<Value> {
        match op {
            "water.read" if args == "[]" => {
                let mut reply = Value::Object(Default::default());
                reply["total"] = self.reading.get().into();
                reply["checkpoint"] = self.journal.get().0.into();
                Ok(reply)
            }
            "water.enqueue" => {
                let data = sdk::json_parse(args.into())?;
                let [from, to, litres] = data.as_array().ok_or("expected array")?.as_slice() else {
                    return Err("expected three counters".into());
                };
                let counter = |v: &Value| {
                    v.as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or("expected u32")
                };
                let (from, to, litres) = (counter(from)?, counter(to)?, counter(litres)?);
                self.enqueue(from, to, litres).map(Value::from)
            }
            _ => Err("unsupported operation".into()),
        }
    }
}

#[cfg(feature = "native-services")]
impl embedts_app::services::Host for Meter {
    async fn call_water_read_v1(&self) -> sdk::Result<embedts_app::services::Reply_water_read_v1> {
        Ok(embedts_app::services::Reply_water_read_v1 {
            f_checkpoint: self.journal.get().0.into(),
            f_total: self.reading.get(),
        })
    }
    async fn call_water_enqueue_v1(&self, from: f64, to: f64, litres: f64) -> sdk::Result<bool> {
        // TS number is not u32. A saturating cast alone would accept bad samples.
        let counter = |v: f64| {
            let n = v as u32;
            (f64::from(n) == v).then_some(n).ok_or("expected u32")
        };
        self.enqueue(counter(from)?, counter(to)?, counter(litres)?)
    }
}

impl Meter {
    fn enqueue(&self, from: u32, to: u32, litres: u32) -> sdk::Result<bool> {
        let (checkpoint, pending) = self.journal.get();
        if from >= to || to - from != litres {
            return Err("invalid interval".into());
        }
        if pending.is_some() || checkpoint != from {
            return Ok(false);
        }
        // A real implementation must commit BOTH changes durably.
        self.journal.set((to, Some(Report { from, to, litres })));
        Ok(true)
    }

    fn wake(&self, reading: f64) -> sdk::Result<()> {
        self.reading.set(reading);
        let mut task = Instance::default();
        // This simulator answers inline. Real I/O may suspend and needs poll.
        let Poll::Ready(result) = task.start(run(self, &Value::Null)) else {
            panic!("unexpected wait");
        };
        task.stop();
        result
    }
}

pub fn exercise(log: fn(&str)) {
    let meter = Meter {
        reading: Cell::new(0.),
        log,
        journal: Cell::new((1000, None)),
    };
    meter.wake(1012.).unwrap();
    let first = (
        1012,
        Some(Report {
            from: 1000,
            to: 1012,
            litres: 12,
        }),
    );
    assert_eq!(meter.journal.get(), first);
    meter.wake(1012.).unwrap(); // Duplicate reading, no new interval.
    meter.wake(1017.).unwrap(); // Outbox full: don't lose the five litres.
    let (checkpoint, pending) = meter.journal.get();
    assert_eq!((checkpoint, pending), first);
    meter.journal.set((checkpoint, None)); // Simulated acknowledgement.
    meter.wake(1020.).unwrap();
    let second = (
        1020,
        Some(Report {
            from: 1012,
            to: 1020,
            litres: 8,
        }),
    );
    assert_eq!(meter.journal.get(), second);
    assert_eq!(meter.wake(3.).unwrap_err(), "counter moved backwards");
    for invalid in [-1., 1020.5, 4294967296.] {
        assert_eq!(meter.wake(invalid).unwrap_err(), "invalid counter");
    }
    assert_eq!(meter.journal.get(), second);
}

#[cfg(not(target_os = "none"))]
fn main() {
    exercise(|line| println!("{line}"));
}
