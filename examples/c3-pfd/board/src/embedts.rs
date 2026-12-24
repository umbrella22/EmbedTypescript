//! Standalone EmbedTS display v1 adapter with PFD panels or one ordered canvas.
use core::{cell::RefCell, future::poll_fn, task::Poll};
use embedts_app::sdk;
use pfd_native::paint::Frame;
// A landscape pixel (x,y) is transmitted to panel pixel (239-y,x).
fn contact(page: i32, raw: i32) -> (i32, i32) {
    if raw < 0 {
        return (-1, -1);
    }
    let (x, y) = (raw & 65535, raw >> 16);
    crate::renderer::panel(matches!(page, 1 | 5))
        .logical_point(x, y)
        .unwrap_or((-1, -1))
}
#[cfg(target_os = "none")]
fn controls() -> (bool, i32) {
    extern "C" {
        fn gallery_automatic() -> bool;
        fn gallery_contact() -> i32;
    }
    // SAFETY: the synchronous UI owner has exclusive bus and selection access.
    unsafe {
        let auto = gallery_automatic();
        (auto, if auto { -1 } else { gallery_contact() })
    }
}
#[cfg(not(target_os = "none"))]
fn controls() -> (bool, i32) {
    (true, -1)
}

pub struct Host<'a> {
    frame: &'a RefCell<Frame>,
    marks: core::cell::Cell<[u32; 6]>,
    scene: core::cell::Cell<Option<(i32, usize)>>,
    zones: core::cell::Cell<u8>,
    mode: core::cell::Cell<i32>,
}
impl<'a> Host<'a> {
    pub fn new(frame: &'a RefCell<Frame>) -> Self {
        Self {
            frame,
            marks: Default::default(),
            scene: Default::default(),
            zones: Default::default(),
            mode: Default::default(),
        }
    }

    pub fn scene(&self, page: i32, step: usize) {
        self.scene.set(Some((page, step)));
    }

    pub fn select(&self, mode: i32) {
        self.mode.set(mode);
    }

    // Unsubmitted panels have zero duration. Time up to the first
    // emitted command, including a completely empty step, is setup.
    pub fn phases(&self, start: u32, elapsed: u32, require_all: bool) -> ([u32; 7], u8) {
        let mask = self.zones.get();
        if require_all {
            assert_eq!(mask, 63, "incomplete scene entry");
        }
        let marks = self.marks.get();
        let mut end = start.wrapping_add(elapsed);
        let mut times = [0; 7];
        for z in (0..6).rev() {
            if mask & (1 << z) != 0 {
                times[z + 1] = end.wrapping_sub(marks[z]);
                end = marks[z];
            }
        }
        times[0] = end.wrapping_sub(start);
        (times, mask)
    }
}
impl sdk::Host for Host<'_> {
    fn local_supports(&self, name: &str, v: u16) -> Option<bool> {
        Some(
            v == 1
                && match name {
                    "display" | "pfd.snapshot" => true,
                    "pfd.gallery" => self.scene.get().is_some(),
                    "pfd.panels" => self.mode.get() >= 3,
                    "pfd.rates" => self.mode.get() >= 3,
                    _ => false,
                },
        )
    }
    async fn request_json(&self, name: &str, args: &str) -> sdk::Result<embedts_app::Value> {
        if let ("pfd.gallery", "[]", Some((page, step))) = (name, args, self.scene.get()) {
            let mut value = embedts_app::Value::Object(Default::default());
            value["page"] = page.into();
            value["step"] = (step as u32).into();
            let (demo, raw) = if page == 0 { (false, -1) } else { controls() };
            let (x, y) = contact(page, raw);
            value["demo"] = demo.into();
            value["x"] = x.into();
            value["y"] = y.into();
            value["ms"] = (self.now_ms() as u32).into();
            Ok(value)
        } else if name == "pfd.snapshot" && args == "[]" {
            Ok(crate::drivers::sensors::snapshot())
        } else {
            Err("unknown sensor request".into())
        }
    }
    fn print(&self, _: &str) {}
    fn now_ms(&self) -> u64 {
        (crate::drivers::now() / 1000) as u64
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        Err("unsupported sleep".into())
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 240.,
            f_height: 320.,
            f_bpp: 16.,
            f_framebuffer_count: 0.,
        })
    }
    fn begin(&self, c: u32) -> sdk::Result<()> {
        if self.scene.get().is_some_and(|(page, _)| page != 0) {
            self.frame
                .borrow_mut()
                .begin_surface(c, self.scene.get().is_some_and(|(p, _)| matches!(p, 1 | 5)));
            self.zones.set(0);
            return Ok(());
        }
        if c & 0xffffff != 0x080e17 {
            return Err("unexpected clear".into());
        }
        self.zones.set(0);
        self.frame.borrow_mut().reset();
        Ok(())
    }
    fn draw(&self, d: sdk::Draw) -> sdk::Result<()> {
        if !matches!(d.operation, 0 | 2 | 6 | 8) {
            return Err("unsupported draw".into());
        }
        if self.frame.borrow().is_canvas() {
            self.frame
                .borrow_mut()
                .push(d.operation, d.coordinates, d.color, "");
            return Ok(());
        }
        let mask = self.zones.get();
        if let Some(z) = (d.operation == 0)
            .then(|| {
                pfd_native::paint::ZONES
                    .iter()
                    .position(|r| d.coordinates[..4] == r[..])
            })
            .flatten()
        {
            if mask >= 1 << z {
                return Err("out-of-order panel".into());
            }
            let mut marks = self.marks.get();
            marks[z] = crate::runtime::stamp();
            self.marks.set(marks);
            self.zones.set(mask | 1 << z);
        } else if mask == 0 {
            return Err("missing panel background".into());
        }
        self.frame
            .borrow_mut()
            .push(d.operation, d.coordinates, d.color, "");
        Ok(())
    }
    fn text(&self, x: i32, y: i32, t: &str, size: i32, c: u32) -> sdk::Result<()> {
        if (self.zones.get() == 0 && !self.frame.borrow().is_canvas())
            || t.len() >= 24
            || t.contains('\0')
        {
            return Err("text capacity".into());
        }
        self.frame.borrow_mut().text(x, y, size, c, t);
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        // The owner resumes exactly once after consuming the preceding frame.
        let mut sent = false;
        poll_fn(|_| {
            if core::mem::replace(&mut sent, true) {
                Poll::Ready(Ok(true))
            } else {
                Poll::Pending
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedts_app::sdk::Host as _;
    #[test]
    fn touch_inverse_matches_panel_clockwise_rotation() {
        for page in 0..6 {
            assert_eq!(contact(page, -1), (-1, -1));
            assert_eq!(contact(page, 240), (-1, -1));
            assert_eq!(contact(page, 320 << 16), (-1, -1));
            for (x, y) in [(0, 0), (239, 319), (78, 127)] {
                let (u, v) = contact(page, x | (y << 16));
                let panel = if matches!(page, 1 | 5) {
                    (239 - v, u)
                } else {
                    (u, v)
                };
                assert_eq!(panel, (x, y));
            }
        }
    }
    #[test]
    fn capabilities_and_sparse_timing() {
        let frame = RefCell::new(Frame::default());
        let host = Host::new(&frame);
        assert_eq!(host.local_supports("pfd.panels", 1), Some(false));
        host.select(4);
        assert_eq!(host.local_supports("pfd.panels", 1), Some(true));
        assert_eq!(host.local_supports("pfd.panels", 2), Some(false));
        assert_eq!(host.local_supports("pfd.rates", 1), Some(true));
        host.select(2);
        assert_eq!(host.local_supports("pfd.rates", 1), Some(false));
        assert_eq!(host.phases(42, 100, false), ([100, 0, 0, 0, 0, 0, 0], 0));
        host.zones.set(0b100010);
        host.marks.set([0, 0xffff_fffe, 0, 0, 0, 3]);
        assert_eq!(
            host.phases(0xffff_fffc, 10, false),
            ([2, 0, 5, 0, 0, 0, 3], 34)
        );
    }
}
