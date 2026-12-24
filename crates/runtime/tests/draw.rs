//! Check the fixed Draw payload independently of any rasterizer or backend.
use embedts_runtime::sdk::{self, Draw, Host};
use std::cell::RefCell;

#[derive(Default)]
struct Sink(RefCell<Vec<Draw>>);

impl Host for Sink {
    fn print(&self, _: &str) {}
    fn now_ms(&self) -> u64 {
        0
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        unreachable!()
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 128.,
            f_height: 64.,
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn draw(&self, draw: Draw) -> sdk::Result<()> {
        self.0.borrow_mut().push(draw);
        Ok(())
    }
}

#[test]
fn check_only_supplied_coordinates_and_zero_every_unused_slot() -> sdk::Result<()> {
    let host = Sink::default();
    let screen = sdk::Context {
        host: &host,
        args: &serde_json::Value::Null,
    }
    .open()?;
    let c = f64::from(u32::MAX);
    screen.fill_triangle([-1., 2., 3., 4., 5., 6.], c)?;
    screen.fill_circle(-1., 2., 3., c)?;
    screen.circle(-1., 2., 3., c)?;
    screen.rect(-1., 2., 3., 4., c)?;
    screen.fill_rect(-1., 2., 3., 4., c)?;
    screen.line(-1., 2., 3., 4., c)?;
    screen.round_rect(-1., 2., 3., 4., 5., c)?;
    screen.fill_round_rect(-1., 2., 3., 4., 5., c)?;

    for bad in [f64::NAN, 1.5, f64::from(i32::MAX) + 1.] {
        assert!(screen.circle(1., 2., bad, c).is_err());
        assert!(screen.line(1., 2., 3., bad, c).is_err());
        assert!(screen.round_rect(1., 2., 3., 4., bad, c).is_err());
        assert!(screen.fill_triangle([1., 2., 3., 4., 5., bad], c).is_err());
    }
    assert!(screen.fill_rect(1., 2., 3., 4., c + 1.).is_err());
    screen.close();
    assert!(screen.line(1., 2., 3., 4., c).is_err());

    let draws = host.0.borrow();
    assert_eq!(draws.len(), 8);
    for (draw, (op, n)) in draws.iter().zip([
        (8, 6),
        (3, 3),
        (4, 3),
        (1, 4),
        (0, 4),
        (2, 4),
        (7, 5),
        (6, 5),
    ]) {
        let mut expected = [-1, 2, 3, 4, 5, 6];
        expected[n..].fill(0);
        assert_eq!(draw.operation, op);
        assert_eq!(draw.coordinates, expected);
        assert_eq!(draw.color, u32::MAX);
    }
    Ok(())
}
