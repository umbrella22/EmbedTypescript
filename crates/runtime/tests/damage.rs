#![cfg(feature = "scene")]
#[path = "../../builder/src/preview/surface.rs"]
mod surface;
use embedts_device::damage;
use embedts_runtime::sdk::{self, Host, scene::Tile};
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};
use surface::Surface;

struct Display {
    surface: RefCell<Surface>,
    fail: Cell<bool>,
    buffers: u8,
}
impl Display {
    fn new(buffers: u8) -> Self {
        Self {
            surface: RefCell::new(Surface::new(43, 29)),
            fail: Cell::new(false),
            buffers,
        }
    }
    fn screen(&self) -> sdk::Screen<'_, Self> {
        sdk::Context {
            host: self,
            args: &serde_json::Value::Null,
        }
        .open()
        .unwrap()
    }
}
impl Host for Display {
    fn print(&self, _: &str) {}
    fn now_ms(&self) -> u64 {
        0
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        Ok(())
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 43.,
            f_height: 29.,
            f_bpp: 16.,
            f_framebuffer_count: self.buffers.into(),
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
        if self.fail.replace(false) {
            return Err("cancelled".into());
        }
        Ok(self.surface.borrow().damage.is_some())
    }
}
fn ready<T>(future: impl Future<Output = T>) -> T {
    let Poll::Ready(v) = pin!(future).poll(&mut Context::from_waker(Waker::noop())) else {
        panic!()
    };
    v
}
const BG: u32 = 0xff102030;
fn rect([x, y, w, h]: [i32; 4], c: u32) -> Tile {
    Tile::new(x.into(), y.into(), w.into(), h.into(), c.into()).unwrap()
}

#[test]
fn pixels_match_unconditional_redraw() {
    let host = Display::new(1);
    let screen = host.screen();
    let mut full = Surface::new(43, 29);
    let mut seed = 16027u32;
    let mut rand = |n| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as i32 % n
    };
    let mut layers = vec![
        ([2, 1, 29, 24], 0xff56789a),
        ([4, 6, 5, 3], 0xffffffff),
        ([11, 0, 9, 29], 0xff123456),
    ];
    let mut work = (0, 0, 0);
    for i in 0..4096 {
        match i % 16 {
            0..=7 => layers[1].0[0] = i % 53 - 4,
            8 => layers[0].1 = 0xff000000 | rand(1 << 24) as u32,
            9 => layers.push((
                [rand(60) - 12, rand(35) - 5, rand(32), rand(20)],
                0xff00ff00,
            )),
            10 => layers.swap(1, 2),
            11 => {
                layers.pop();
            }
            12 => layers[1].0 = [i32::MAX - 2, i32::MIN, 9, i32::MAX],
            13 => layers[1].0 = [rand(42), rand(30), rand(19), rand(20)],
            _ => (),
        }
        let bg = if i % 79 == 5 { 0xff112233 } else { BG };
        full.begin(bg);
        let mut tiles = vec![];
        for &(r, c) in &layers {
            full.fill(r, c);
            tiles.push(rect(r, c));
        }
        let changed = ready(screen.scene(bg.into(), &tiles).unwrap()).unwrap();
        let actual = host.surface.borrow();
        assert_eq!(actual.pixels, full.pixels, "frame {i}, layers {layers:?}");
        assert_eq!(changed, actual.writes != 0);
        work.0 += full.writes;
        work.1 += actual.writes;
        work.2 += usize::from(!changed);
    }
    assert!(work.1 < work.0 / 2 && work.2 > 300);
    println!(
        "4096 frames: full={} incremental={} clean={}",
        work.0, work.1, work.2
    );
}

#[test]
fn preserve_only_after_success_and_invalidate_through_alias() {
    let host = Display::new(1);
    let screen = host.screen();
    let alias = screen.clone();
    let paint = |x| {
        ready(
            screen
                .scene(BG.into(), &[rect([x, 3, 4, 5], 0xff55aaaa)])
                .unwrap(),
        )
    };
    assert_eq!(paint(2), Ok(true));
    assert_eq!(paint(2), Ok(false));
    assert_eq!(paint(5), Ok(true));
    assert_eq!(host.surface.borrow().damage, Some([2, 3, 9, 8]));
    host.fail.set(true);
    assert!(paint(7).is_err());
    assert_eq!(paint(5), Ok(true));
    assert_eq!(host.surface.borrow().damage, Some([0, 0, 43, 29]));
    alias.begin(0xffffffffu32.into()).unwrap();
    assert!(ready(alias.present()).unwrap());
    assert!(paint(5).unwrap());
    assert_eq!(host.surface.borrow().pixels[0], 0x1106);
    alias.close();
    assert!(screen.scene(0., &[]).is_err());
}

#[test]
fn unsafe_blending_and_multiple_buffers_repaint() {
    for (buffers, color) in [(1, 0x80ffffff), (2, 0xffffffff)] {
        let host = Display::new(buffers);
        let screen = host.screen();
        for _ in 0..3 {
            let frame = screen
                .scene(BG.into(), &[rect([5, 5, 3, 3], color)])
                .unwrap();
            assert!(ready(frame).unwrap());
            assert_eq!(host.surface.borrow().damage, Some([0, 0, 43, 29]));
        }
    }
    assert!(Tile::new(f64::NAN, 0., 1., 1., 0.).is_err());
    assert!(Tile::new(0., 0., 1., 1., -1.).is_err());
}

#[test]
fn distant_jumps_trails_and_overflow_restore_all_layers() {
    let host = Display::new(1);
    let screen = host.screen();
    let mut reference = Surface::new(43, 29);
    let paint = |xs: &[i32], reference: &mut Surface| {
        reference.begin(BG);
        let mut tiles = Vec::new();
        let mut layer = |r: [i32; 4], c| {
            reference.fill(r, c);
            tiles.push(rect(r, c));
        };
        layer([0, 3, 43, 16], 0xff003344);
        for &x in xs {
            layer([x, 6, 2, 8], 0xffcc9933);
        }
        layer([0, 9, 43, 2], 0xff32ff78);
        ready(screen.scene(BG.into(), &tiles).unwrap()).unwrap();
        let s = host.surface.borrow();
        assert_eq!(s.pixels, reference.pixels);
        assert!(s.windows.regions().len() <= damage::CAPACITY);
    };
    // Keep a fixed foreground index across the jump. Clear 32 pixels,
    // restore 32 background, 16 object and 8 foreground pixels.
    paint(&[1], &mut reference);
    paint(&[39], &mut reference);
    assert_eq!(host.surface.borrow().writes, 88);
    assert_eq!(host.surface.borrow().windows.regions().len(), 2);
    // Six separated trail samples move while the foreground keeps its
    // index, then disappear. The window limit must never lose a sample.
    for xs in [
        &[0, 8, 16, 24, 32, 40][..],
        &[1, 9, 17, 25, 33, 41],
        &[9, 17, 25, 33, 41],
        &[41],
        &[],
    ] {
        paint(xs, &mut reference);
    }
}

#[test]
fn dropped_or_rejected_partial_publication_cannot_be_the_next_baseline() {
    let host = Display::new(1);
    let screen = host.screen();
    let paint = |x| {
        screen
            .scene(BG.into(), &[rect([x, 2, 3, 7], 0xffffffff)])
            .unwrap()
    };
    assert!(ready(paint(1)).unwrap());
    drop(paint(39));
    assert!(ready(paint(1)).unwrap());
    assert_eq!(host.surface.borrow().damage, Some([0, 0, 43, 29]));
    // A host can also decline a dirty publication without returning an error.
    let pending = paint(39);
    host.surface.borrow_mut().damage = None;
    assert!(!ready(pending).unwrap());
    assert!(ready(paint(1)).unwrap());
    assert_eq!(host.surface.borrow().damage, Some([0, 0, 43, 29]));
}
