// Append only to the exported, unmodified idle.tsx crate. No runtime hooks.
#[cfg(test)]
mod wake_phases {
    extern crate std;
    use super::*;
    use core::{cell::Cell, future::poll_fn, hint::black_box, task::Poll};
    use std::{time::Instant, vec::Vec};

    #[derive(Default)]
    struct Host {
        drains: Cell<usize>,
        sleeps: Cell<usize>,
        events: Cell<usize>,
    }

    impl Host {
        // Check ordering as well as the update counts in the wire headers.
        fn record(&self, kind: &str, count: u8) {
            const EXPECTED: [(&str, usize, u8); 6] = [
                ("mount", 0, 32),
                ("enter", 0, 0),
                ("render", 32, 11),
                ("render", 64, 22),
                ("unmount", 101, 0),
                ("exit", 101, 0),
            ];
            let n = self.events.get();
            assert_eq!((kind, self.drains.get(), count), EXPECTED[n]);
            self.events.set(n + 1);
        }
    }

    impl sdk::Host for Host {
        fn local_supports(&self, name: &str, v: u16) -> Option<bool> {
            Some(v == 1 && matches!(name, "view" | "view.unmount" | "view.widgets32"))
        }
        fn now_ms(&self) -> u64 {
            self.sleeps.get() as u64
        }
        fn print(&self, line: &str) {
            self.record(line, 0);
        }
        async fn sleep(&self, ms: u32) -> sdk::Result<()> {
            assert_eq!(black_box(ms), 1);
            self.sleeps.set(self.sleeps.get() + 1);
            let mut first = true;
            poll_fn(|cx| {
                if core::mem::take(&mut first) {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    Poll::Ready(Ok(()))
                }
            })
            .await
        }
        async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
            match black_box(bytes) {
                [view_wire::POLL_ACTIONS] => self.drains.set(self.drains.get() + 1),
                [view_wire::MOUNT, n, ..] => self.record("mount", *n),
                [view_wire::RENDER, n, ..] => self.record("render", *n),
                [view_wire::UNMOUNT] => self.record("unmount", 0),
                _ => panic!("unexpected request"),
            }
            Ok(Vec::new())
        }
    }

    fn pending(task: &mut instance::Instance<'_>, n: usize) -> u64 {
        let start = Instant::now();
        for _ in 0..n {
            assert!(task.poll().is_pending());
        }
        start.elapsed().as_nanos() as u64
    }

    fn sample() -> [u64; 5] {
        let host = Host::default();
        let mut task = instance::Instance::default();
        let start = Instant::now();
        assert!(task.start(run(&host, &Value::Null)).is_pending());
        let mount = start.elapsed().as_nanos() as u64;

        // Batch the 98 idle polls: individual reads are near clock resolution.
        let mut idle = pending(&mut task, 31);
        let update11 = pending(&mut task, 1);
        idle += pending(&mut task, 31);
        let update22 = pending(&mut task, 1);
        idle += pending(&mut task, 36);

        let start = Instant::now();
        assert_eq!(task.poll(), Poll::Ready(Ok(())));
        task.stop();
        let unmount = start.elapsed().as_nanos() as u64;
        assert_eq!(
            (host.events.get(), host.sleeps.get(), host.drains.get()),
            (6, 101, 101)
        );
        [mount, idle, update11, update22, unmount]
    }

    #[test]
    fn measure() {
        for _ in 0..200 {
            black_box(sample());
        }
        const N: usize = 3000;
        let mut samples: Vec<_> = (0..N).map(|_| sample()).collect();
        for (i, name) in ["mount", "idle_mean", "update11", "update22", "unmount"]
            .iter()
            .enumerate()
        {
            samples.sort_unstable_by_key(|s| s[i]);
            let divisor = if i == 1 { 98.0 } else { 1.0 };
            let ns = |p: usize| samples[N * p / 100 - 1][i] as f64 / divisor;
            std::println!("{name} p50_ns={:.2} p95_ns={:.2}", ns(50), ns(95));
        }
    }
}
