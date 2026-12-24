use crate::damage::Windows;
use alloc::{boxed::Box, vec::Vec};
use lv::lv_area_t as A;
use rs_lvgl::sys as lv;

pub const ZONES: [[i32; 4]; 6] = [
    [42, 28, 156, 172],
    [0, 28, 42, 172],
    [198, 28, 42, 172],
    [0, 0, 240, 28],
    [0, 200, 240, 94],
    [0, 294, 240, 26],
];
#[repr(C)]
#[derive(Clone, PartialEq, Debug)]
pub struct Cmd {
    pub(crate) op: i32,
    pub(crate) p: [i32; 6],
    pub(crate) color: u32,
    pub(crate) txt: [u8; 24],
}
impl Cmd {
    fn draw_bounds(&self) -> A {
        let [x, y, w, h, r, s] = self.p;
        match self.op {
            2 => A {
                x1: x.min(w) - 1,
                y1: y.min(h) - 1,
                x2: x.max(w) + 1,
                y2: y.max(h) + 1,
            },
            8 => A {
                x1: x.min(w).min(r),
                y1: y.min(h).min(s),
                x2: x.max(w).max(r),
                y2: y.max(h).max(s),
            },
            9 => area([x, y, 240, w + 6]),
            _ => area([x, y, w, h]),
        }
    }
}

const _: () = assert!(core::mem::size_of::<Cmd>() == 56);
pub type Replay = unsafe extern "C" fn(*mut lv::lv_layer_t, *const Cmd, *const A, i32);

// Each band contains zone-local indices in painter order. Reuse capacity
// across frames. No pointer into a command Vec survives a producer update.
#[derive(Default, Debug)]
struct Band {
    ids: Vec<u8>,
    ends: [usize; 6],
}

#[derive(Default, Debug)]
pub struct Frame {
    pub(crate) zones: [Vec<Cmd>; 6],
    zone: usize,
    pub(crate) canvas: bool,
    pub(crate) wide: bool,
    bands: Option<Box<[Band; 20]>>,
    indexed: bool,
    replay: Option<(Replay, i32)>,
    optimized: bool,
    window: Option<Windows>,
    #[cfg(not(target_os = "none"))]
    visits: core::cell::Cell<usize>,
}
impl Frame {
    #[cfg(not(target_os = "none"))]
    pub fn visits(&self) -> usize {
        self.visits.get()
    }

    #[cfg(not(target_os = "none"))]
    pub fn same_commands(&self, other: &Self) -> bool {
        self.zones == other.zones
    }

    pub fn index_bands(&mut self) {
        // Fall back to replay if a new design outgrows byte indices.
        self.clear_index();
        if self.canvas || self.zones.iter().any(|z| z.len() > 256) {
            return;
        }
        let bands = self.bands.get_or_insert_with(Box::default);
        for band in bands.iter_mut() {
            band.ids.clear();
        }
        for (z, (zone, cmds)) in ZONES.into_iter().zip(&self.zones).enumerate() {
            let area = area(zone);
            for (i, cmd) in cmds.iter().enumerate() {
                if let Some(r) = intersect(cmd.draw_bounds(), area) {
                    for band in &mut bands[r.y1 as usize / 16..=r.y2 as usize / 16] {
                        band.ids.push(i as u8);
                    }
                }
            }
            for band in bands.iter_mut() {
                band.ends[z] = band.ids.len();
            }
        }
        self.indexed = true;
    }

    /// Install a replay backend for this refresh only.
    ///
    /// # Safety
    /// The callback must accept the current software layer, a live command
    /// and its bounds. Consume them synchronously without unwinding. Only
    /// the command text may be retained until the same refresh drains.
    pub unsafe fn set_replay(&mut self, f: Replay, mode: i32) {
        self.replay = Some((f, mode));
    }

    pub fn clear_index(&mut self) {
        self.replay = None;
        self.indexed = false;
        self.optimized = false;
        self.window = None;
    }

    pub(crate) fn optimize(&mut self, window: Option<Windows>) {
        self.bands = None;
        self.optimized = true;
        self.window = window;
    }

    fn visible(&self, clip: A) -> A {
        self.window.as_ref().map_or(clip, |w| w.clip(clip))
    }

    pub fn transfer_area(&self, src: rs_lvgl::Area) -> A {
        self.visible(A {
            x1: src.x1,
            y1: src.y1,
            x2: src.x2,
            y2: src.y2,
        })
    }

    /// Crop visible RGB565 bytes after LVGL has selected the actual row stride.
    pub fn transfer<'a>(
        &self,
        src: rs_lvgl::Area,
        rows: impl Iterator<Item = &'a [u8]>,
    ) -> (A, impl Iterator<Item = &'a [u8]>) {
        let dst = self.transfer_area(src);
        let left = (dst.x1 - src.x1) as usize * 2;
        let end = (dst.x2 - src.x1 + 1) as usize * 2;
        let rows = rows
            .skip((dst.y1 - src.y1) as usize)
            .take((dst.y2 - dst.y1 + 1) as usize)
            .map(move |row| &row[left..end]);
        (dst, rows)
    }

    pub fn command_count(&self) -> usize {
        self.zones.iter().map(Vec::len).sum()
    }

    /// The negotiated PFD rates fragment follows the instrument background
    /// and three cards (rectangle, title and value). The chart and warning
    /// variants never use it. Fall back to a complete panel on scene entry.
    pub fn retain_rates(&mut self, previous: &Self) {
        const HEADER: usize = 1 + 3 * 3;
        let panel = &mut self.zones[4];
        if panel.len() != HEADER {
            return;
        }
        let old = &previous.zones[4];
        let card = &old[HEADER];
        assert_eq!((card.op, card.p), (6, [4, 248, 112, 42, 5, 0]));
        panel.extend_from_slice(&old[HEADER..]);
    }

    pub fn reset(&mut self) {
        self.clear_index();
        #[cfg(not(target_os = "none"))]
        self.visits.set(0);
        for z in &mut self.zones {
            z.clear()
        }
        self.zone = 0;
        self.canvas = false;
        self.wide = false;
    }
    /// A complete, ordered surface. The first opaque fill defines the
    /// background even when the producer emits no primitives.
    pub fn begin_canvas(&mut self, clear: u32) {
        self.begin_surface(clear, false);
    }

    pub fn surface(&self) -> [i32; 4] {
        if self.wide {
            [0, 0, 320, 240]
        } else {
            [0, 0, 240, 320]
        }
    }

    pub fn begin_surface(&mut self, clear: u32, wide: bool) {
        self.reset();
        self.canvas = true;
        self.wide = wide;
        // Reserve for the densest gallery page before replay. Growing the
        // previous 352 slots to 704 would require a contiguous 39,424 bytes
        // while both the previous frame and the old allocation are live.
        self.zones[0].reserve_exact(432);
        let [_, _, w, h] = self.surface();
        self.rect(0, 0, w, h, clear);
    }
    pub fn is_canvas(&self) -> bool {
        self.canvas
    }

    pub fn push(&mut self, op: i32, p: [i32; 6], color: u32, t: &str) {
        self.clear_index();
        // Both producers start each opaque panel with its exact background.
        if self.canvas && op == 0 && p[..4] == self.surface() && p[4] == 0 {
            // Opaque replacement makes all preceding commands invisible.
            self.zones[0].clear();
        }
        if !self.canvas && op == 0 {
            if let Some(i) = ZONES.iter().position(|z| p[..4] == z[..]) {
                self.zone = i
            }
        }
        let mut txt = [0; 24];
        assert!(t.len() < 24);
        txt[..t.len()].copy_from_slice(t.as_bytes());
        self.zones[self.zone].push(Cmd {
            op,
            p,
            color: color & 0xffffff,
            txt,
        });
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        if w > 0 && h > 0 {
            self.push(0, [x, y, w, h, 0, 0], c, "")
        }
    }
    pub fn line(&mut self, x: i32, y: i32, u: i32, v: i32, c: u32) {
        self.push(2, [x, y, u, v, 0, 0], c, "")
    }
    pub fn tri(&mut self, p: [i32; 6], c: u32) {
        self.push(8, p, c, "")
    }
    pub fn text(&mut self, x: i32, y: i32, s: i32, c: u32, t: &str) {
        self.push(9, [x, y, s, 0, 0, 0], c, t)
    }
    pub fn card(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        self.push(6, [x, y, w, h, r, 0], c, "")
    }
}
pub fn area([x, y, w, h]: [i32; 4]) -> A {
    A {
        x1: x,
        y1: y,
        x2: x + w - 1,
        y2: y + h - 1,
    }
}
fn intersect(a: A, b: A) -> Option<A> {
    let r = A {
        x1: a.x1.max(b.x1),
        x2: a.x2.min(b.x2),
        y1: a.y1.max(b.y1),
        y2: a.y2.min(b.y2),
    };
    (r.x1 <= r.x2 && r.y1 <= r.y2).then_some(r)
}
/// Submit the clipped display list on the active software layer.
///
/// # Safety
/// Register only for DRAW_MAIN with a live pointer to a RefCell<Frame>.
/// Keep the cell and its text storage immutable through synchronous refresh,
/// including deferred tasks. Remove the hook before releasing the cell.
pub unsafe extern "C" fn paint(e: *mut lv::lv_event_t) {
    let l = lv::lv_event_get_layer(e);
    let state = &*lv::lv_event_get_user_data(e).cast::<core::cell::RefCell<Frame>>();
    let Ok(frame) = state.try_borrow() else {
        return;
    };
    // SAFETY: DRAW_MAIN lends the active layer for this callback.
    unsafe {
        draw_layer(&frame, l);
    }
}

/// Replay on an active display layer or a temporary RGB565 software layer.
///
/// # Safety
/// The layer and backing memory must cover its clip and be uniquely
/// available for drawing. Retain all command storage until tasks finish.
/// Scratch layers require a synchronous replay backend that queues no tasks.
pub unsafe fn draw_layer(frame: &Frame, l: *mut lv::lv_layer_t) {
    let saved = (*l)._clip_area;
    // An unexpected multi-band clip must use the complete ordered list.
    let visible = frame.visible(saved);
    let band = frame
        .bands
        .as_ref()
        .filter(|_| frame.indexed && saved.y1 >= 0 && saved.y1 / 16 == saved.y2 / 16)
        .and_then(|b| b.get(saved.y1 as usize / 16));
    for (z, (zone, cmds)) in ZONES.into_iter().zip(&frame.zones).enumerate() {
        if cmds.is_empty() {
            continue;
        }
        let zone = if frame.canvas { frame.surface() } else { zone };
        let Some(clip) = intersect(saved, area(zone)) else {
            continue;
        };
        let Some(target) = intersect(visible, clip) else {
            continue;
        };
        // Only reject commands. Changing the layer clip changes edge samples.
        (*l)._clip_area = clip;
        let ids = band.map(|b| {
            let start = if z == 0 { 0 } else { b.ends[z - 1] };
            &b.ids[start..b.ends[z]]
        });
        let fast = frame.replay.is_some_and(|(_, mode)| mode >= 3);
        let n = ids.map_or(cmds.len(), |indices| indices.len());
        #[cfg(not(target_os = "none"))]
        frame.visits.set(frame.visits.get() + n);
        for i in 0..n {
            let cmd = &cmds[ids.map_or(i, |indices| usize::from(indices[i]))];
            let [x, y, w, h, r, _] = cmd.p;
            // Reject off-strip lines before building the full draw bounds.
            if fast && cmd.op == 2 && (y.min(h) - 1 > target.y2 || y.max(h) + 1 < target.y1) {
                continue;
            }
            let mut bounds = cmd.draw_bounds();
            if intersect(bounds, target).is_none() {
                continue;
            }
            if frame.optimized && !frame.canvas {
                match cmd.op {
                    9 if intersect(area(cmd.bounds(true)), target).is_none() => continue,
                    2 if x < 42 && w > 197 => {
                        let (top, bottom) = cmd.horizon(target.x1, target.x2);
                        if target.y2 < top || target.y1 > bottom {
                            continue;
                        }
                    }
                    8 if cmd.ground() && target.y2 < cmd.horizon(target.x1, target.x2).0 => {
                        continue
                    }
                    _ => {}
                }
            }
            if let Some((replay, mode)) = frame.replay {
                // SAFETY: installed for this layer and synchronous refresh only.
                // Only opaque square fills can ignore their original extent.
                // Rounded corners, glyphs and slants still see the AA clip.
                if (fast || frame.canvas) && cmd.op == 0 && r == 0 {
                    bounds = intersect(bounds, target).unwrap();
                }
                // Reuse short-line coverage without enabling the instrument's
                // ground shortcut on general canvas triangles.
                replay(
                    l,
                    cmd,
                    &bounds,
                    if frame.canvas && cmd.op == 2 { 6 } else { mode },
                );
                continue;
            }
            let c = lv::lv_color_hex(cmd.color);
            match cmd.op {
                2 => {
                    let mut d = core::mem::zeroed();
                    lv::lv_draw_line_dsc_init(&mut d);
                    d.color = c;
                    d.width = 1;
                    d.p1.x = x;
                    d.p1.y = y;
                    d.p2.x = w;
                    d.p2.y = h;
                    lv::lv_draw_line(l, &d);
                }
                8 => {
                    let mut d = core::mem::zeroed();
                    lv::lv_draw_triangle_dsc_init(&mut d);
                    d.color = c;
                    for (pt, p) in d.p.iter_mut().zip(cmd.p.chunks_exact(2)) {
                        pt.x = p[0];
                        pt.y = p[1];
                    }
                    lv::lv_draw_triangle(l, &d);
                }
                9 => {
                    let mut d = core::mem::zeroed();
                    lv::lv_draw_label_dsc_init(&mut d);
                    d.color = c;
                    d.text = cmd.txt.as_ptr().cast();
                    d.font = match w {
                        #[cfg(feature = "gallery")]
                        28 => &lv::lv_font_montserrat_28,
                        #[cfg(feature = "gallery")]
                        14 if cmd.txt.iter().any(|&b| b >= 0xe0) => {
                            // Static 14 px subset compiled with the board raster sources.
                            extern "C" {
                                static gallery_han: lv::lv_font_t;
                            }
                            &gallery_han
                        }
                        10 => &lv::lv_font_montserrat_10,
                        12 => &lv::lv_font_montserrat_12,
                        16 => &lv::lv_font_montserrat_16,
                        18 => &lv::lv_font_montserrat_18,
                        _ => &lv::lv_font_montserrat_14,
                    };
                    lv::lv_draw_label(l, &d, &bounds);
                }
                _ => {
                    let mut d = core::mem::zeroed();
                    lv::lv_draw_rect_dsc_init(&mut d);
                    d.radius = r;
                    d.bg_color = c;
                    d.bg_opa = 255;
                    lv::lv_draw_rect(l, &d, &bounds);
                }
            }
        }
        (*l)._clip_area = saved;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_retains_painter_order_and_falls_back_on_overflow() {
        let mut frame = Frame::default();
        for i in 0..256 {
            frame.rect(55, if i % 2 == 0 { 63 } else { 120 }, 4, 2, 0);
        }
        frame.index_bands();
        assert!(frame.indexed);
        for b in [3, 4] {
            let band = &frame.bands.as_ref().unwrap()[b];
            assert!(band.ids.iter().copied().eq((0..=255u8).step_by(2)));
        }
        frame.rect(58, 60, 2, 1, 0);
        assert!(!frame.indexed);
        frame.index_bands();
        assert!(!frame.indexed);
        frame.reset();
        frame.index_bands();
        assert!(frame
            .bands
            .as_ref()
            .unwrap()
            .iter()
            .all(|b| b.ids.is_empty()));
    }
}

#[test]
fn gallery_peak_fits_without_reallocation() {
    let mut frame = Frame::default();
    frame.begin_canvas(0);
    let capacity = frame.zones[0].capacity();
    assert!(capacity >= 418);
    let ptr = frame.zones[0].as_ptr();
    for wide in [true, false, true] {
        frame.begin_surface(0, wide);
        for i in 1..418 {
            frame.rect(i % 230, i % 220, 1, 1, 0xff00ff);
        }
        assert_eq!(frame.command_count(), 418);
        assert_eq!(frame.zones[0].capacity(), capacity);
        assert_eq!(frame.zones[0].as_ptr(), ptr);
    }
}
