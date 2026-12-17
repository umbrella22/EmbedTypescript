#[cfg(test)]
mod wake_bench {
    extern crate std;
    use super::*;
    use std::{
        cell::Cell,
        hint::black_box,
        pin::pin,
        task::{Context, Waker},
        time::Instant,
        vec::Vec,
    };

    #[derive(Default)]
    struct Host {
        rounds: Cell<usize>,
        renders: Cell<usize>,
    }

    impl sdk::Host for Host {
        fn now_ms(&self) -> u64 {
            self.rounds.get() as u64
        }
        fn print(&self, s: &str) {
            black_box(s);
        }
        async fn sleep(&self, ms: u32) -> sdk::Result<()> {
            self.rounds.set(self.rounds.get() + black_box(ms) as usize);
            Ok(())
        }
        async fn request_view(&self, bytes: &[u8]) -> sdk::Result<Vec<u8>> {
            if black_box(bytes)[0] == view_wire::RENDER {
                self.renders.set(self.renders.get() + 1);
            }
            Ok(Vec::new())
        }
    }

    #[test]
    fn measure() {
        let host = Host::default();
        let start = Instant::now();
        let mut task = pin!(execute(&host, &Value::Null));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(matches!(
            task.as_mut().poll(&mut cx),
            core::task::Poll::Ready(Ok(()))
        ));
        let run_ns = start.elapsed().as_nanos();
        assert_eq!(host.rounds.get(), 1_000_001);
        assert_eq!(host.renders.get(), 2);
        std::println!("run_ns={run_ns}");
    }
}
