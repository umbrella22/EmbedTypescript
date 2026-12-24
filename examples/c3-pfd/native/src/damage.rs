//! At most two bounded spans per 16-line band, keeping the full render's AA boundaries.
use crate::paint::{Cmd, Frame, ZONES};
use core::cmp::{max, min};
use rs_lvgl::transfer::DirtySpans;

#[cfg(feature = "tiled-transfer")]
mod tiles;

const BANDS: usize = 20;
// lv_display_private.h reserves 32 invalid areas. Leave room for a
// single window on every remaining band even if the frame is dense.
const EXTRA_WINDOWS: usize = 32 - BANDS;
const MIN_GAP: i32 = 32;

// Absolute inclusive pixel bounds, compact enough to keep with each frame.
// y coordinates need nine bits. Both dimensions can reach 320.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Windows([(u16, u16, u16, u16); BANDS]);

impl Windows {
    fn add(&mut self, band: usize, x0: i32, x1: i32, y0: i32, y1: i32) {
        let (l, r, t, b) = &mut self.0[band];
        *l = (*l).min(x0 as u16);
        *r = (*r).max((x1 - 1) as u16);
        *t = (*t).min(y0 as u16);
        *b = (*b).max((y1 - 1) as u16);
    }

    pub(crate) fn clip(&self, area: rs_lvgl::sys::lv_area_t) -> rs_lvgl::sys::lv_area_t {
        if area.y1 < 0 || area.y1 / 16 != area.y2 / 16 {
            return area;
        }
        let Some(&(l, r, t, b)) = self.0.get(area.y1 as usize / 16) else {
            return area;
        };
        let result = rs_lvgl::sys::lv_area_t {
            x1: area.x1.max(l.into()),
            x2: area.x2.min(r.into()),
            y1: area.y1.max(t.into()),
            y2: area.y2.min(b.into()),
        };
        if result.x1 <= result.x2 && result.y1 <= result.y2 {
            result
        } else {
            area
        }
    }
}

pub struct Damage {
    #[cfg(feature = "tiled-transfer")]
    tiles: tiles::Tiles,
    bands: [DirtySpans; BANDS],
    window: Option<Windows>,
    // Actual horizontal command extents before the conservative AA expansion.
    wire: Option<[DirtySpans; BANDS]>,
}
impl Damage {
    /// All modes use split damage. Only mode 1 builds the command index.
    /// Modes 2 and 3 crop transfers after preserving LVGL's AA clip.
    /// Mode 3 also tracks gaps and uses tighter numeric label bounds.
    pub fn prepare(old: &Frame, new: &mut Frame, mode: i32, full: bool) -> Option<Self> {
        let full = full || old.canvas != new.canvas || old.wide != new.wide;
        let mut damage = (!full).then(|| Self::between(old, new, mode >= 2, mode == 3, false));
        if mode == 1 && damage.as_ref().is_none_or(|d| d.areas().next().is_some()) {
            new.index_bands();
        } else {
            new.clear_index();
            if mode >= 2 {
                new.optimize(damage.as_mut().and_then(|d| d.window.take()));
            }
        }
        damage
    }

    /// Apply a negotiated patch from the PFD host. Omitted panels move
    /// from the previous complete frame without copying their commands.
    /// The caller replaces the old frame immediately after this returns.
    /// A forced refresh can still draw all previously retained panels.
    pub fn prepare_patch(
        old: &mut Frame,
        new: &mut Frame,
        split: bool,
        full: bool,
    ) -> Option<Self> {
        let mut damage = (!full).then(|| Self::between(old, new, true, split, true));
        new.clear_index();
        for (before, after) in old.zones.iter_mut().zip(&mut new.zones) {
            if after.is_empty() {
                assert!(!before.is_empty(), "missing initial panel");
                core::mem::swap(before, after);
            }
        }
        new.optimize(damage.as_mut().and_then(|d| d.window.take()));
        damage
    }

    fn between(old: &Frame, new: &Frame, tight: bool, split: bool, patch: bool) -> Self {
        let mut result = Self {
            #[cfg(feature = "tiled-transfer")]
            tiles: tiles::Tiles::default(),
            bands: [DirtySpans::new(); BANDS],
            wire: split.then_some([DirtySpans::new(); BANDS]),
            window: tight.then_some(Windows([(320, 0, 320, 0); BANDS])),
        };
        for (zone, (a, b)) in ZONES.into_iter().zip(old.zones.iter().zip(&new.zones)) {
            let zone = if new.canvas {
                if b.is_empty() {
                    continue;
                }
                new.surface()
            } else {
                zone
            };
            if patch && b.is_empty() {
                continue;
            }
            assert!(!b.is_empty());
            if a == b {
                continue;
            }
            let (a, b) = if zone == ZONES[0]
                && a.len() > 1
                && b.len() > 1
                && a[0] == b[0]
                && a[1].ground()
                && b[1].ground()
                && a[1].color == b[1].color
            {
                // The oversized ground triangle covers the lower half-plane
                // inside this instrument. Only the swept horizon can change.
                if a[1] != b[1] {
                    result.sweep(&a[1], &b[1]);
                }
                (&a[2..], &b[2..])
            } else {
                (&a[..], &b[..])
            };
            // Reordering and insertions can change which commands overlap.
            // Only trim the common prefix and suffix across a length change.
            if a.len() != b.len() {
                let left = a.iter().zip(b).take_while(|(x, y)| x == y).count();
                let right = a[left..]
                    .iter()
                    .rev()
                    .zip(b[left..].iter().rev())
                    .take_while(|(x, y)| x == y)
                    .count();
                for c in a[left..a.len() - right]
                    .iter()
                    .chain(&b[left..b.len() - right])
                {
                    result.command(c, zone);
                }
            } else {
                for (before, after) in a.iter().zip(b) {
                    if before == after {
                        continue;
                    }
                    result.command(before, zone);
                    result.command(after, zone);
                }
            }
        }
        result
    }
    fn command(&mut self, cmd: &Cmd, zone: [i32; 4]) {
        if zone == [0, 0, 240, 320] || zone == [0, 0, 320, 240] {
            // No assumptions about the PFD horizon or its numeric alphabet.
            let [x, y, w, h] = cmd.p[..4].try_into().unwrap();
            let bounds = match cmd.op {
                2 => [
                    min(x, w) - 2,
                    min(y, h) - 2,
                    (x - w).abs() + 5,
                    (y - h).abs() + 5,
                ],
                9 => {
                    let bytes = cmd.txt.iter().take_while(|&&c| c != 0).count() as i32;
                    [x - 2, y - 2, (w + 2) * bytes + 4, w + 10]
                }
                _ => cmd.bounds(false),
            };
            self.add(bounds, zone);
        } else if zone == ZONES[0] && cmd.op == 2 && cmd.p[0] < 42 && cmd.p[2] > 197 {
            self.sweep(cmd, cmd);
        } else {
            let bounds = if self.wire.is_some() {
                cmd.numeric_bounds().unwrap_or_else(|| cmd.bounds(true))
            } else {
                cmd.bounds(true)
            };
            self.add(bounds, zone);
        }
    }

    // The two horizon edges are affine in x. Their extrema within a
    // column occur at its ends. Keep the AA margin on both edges.
    fn sweep(&mut self, before: &Cmd, after: &Cmd) {
        let width = if self.window.is_some() { 12 } else { 156 };
        for x in (42..198).step_by(width as usize) {
            let (u, v) = before.horizon(x, x + width - 1);
            let (s, t) = after.horizon(x, x + width - 1);
            let top = u.min(s);
            self.add([x, top, width, v.max(t) - top + 1], ZONES[0]);
        }
    }

    fn add(&mut self, [x, y, w, h]: [i32; 4], [zx, zy, zw, zh]: [i32; 4]) {
        let (x0, x1) = (max(x, zx), min(x + w, zx + zw));
        let (y0, y1) = (max(y, zy), min(y + h, zy + zh));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        #[cfg(feature = "tiled-transfer")]
        if zw <= 240 {
            self.tiles.add(x0, y0, x1, y1);
        }
        // Keep the whole attitude width on touched strips. Clipping a
        // one-pixel antialiased slant at its x endpoint changes edge samples.
        let span = if zw == 320 || [zx, zy, zw, zh] == [0, 0, 240, 320] {
            // Preserve the original AA clip while cropping outgoing bytes.
            (0, zw)
        } else if zx == 42 {
            (42, 198)
        } else {
            (x0, x1)
        };
        for i in (y0 / 16) as usize..((y1 + 15) / 16) as usize {
            self.bands[i].add(span.0..span.1).unwrap();
            if let Some(wire) = &mut self.wire {
                wire[i].add(x0..x1).unwrap();
            }
            if let Some(window) = &mut self.window {
                window.add(i, x0, x1, y0, y1);
            }
        }
    }

    /// Refine an existing, on-panel copy after rendering. Both outputs
    /// use the same source stride. The caller still owns the full clip.
    #[cfg(feature = "tiled-transfer")]
    pub fn tiled_windows(
        &self,
        area: rs_lvgl::Area,
        penalty: u32,
        small_first: bool,
    ) -> Result<[Option<rs_lvgl::Area>; 2], rs_lvgl::DisplayConfigError> {
        if area.x1 < 0
            || area.y1 < 0
            || area.x2 >= 240
            || area.y2 >= 320
            || area.x1 > area.x2
            || area.y1 > area.y2
        {
            return Err(rs_lvgl::DisplayConfigError::InvalidDimensions);
        }
        Ok(self.tiles.split(area, penalty, small_first))
    }

    /// Only omit pixels inside a single band. Joined tape windows
    /// keep their entire width, including all intervening rows.
    pub fn transfer_spans(&self, area: rs_lvgl::sys::lv_area_t) -> Option<DirtySpans> {
        if area.y1 < 0 || area.y1 / 16 != area.y2 / 16 {
            return None;
        }
        self.wire.as_ref()?.get(area.y1 as usize / 16).copied()
    }

    /// Join consecutive tape-only strips on each edge. A wider union
    /// costs pixels, but avoids replaying labels at strip boundaries.
    /// Never merge across the attitude zone or a gap in the dirty rows.
    pub fn tapes(&self) -> impl Iterator<Item = [i32; 4]> {
        let mut spans = [[0; 4]; 32];
        let mut count = 0;
        for [x, y, w, h] in self.areas() {
            let left = x + w <= 42;
            if y >= 48 && y + h <= 192 && (left || x >= 198) {
                if let Some(prev) = spans[..count].iter_mut().rev().find(|p| {
                    p[1] >= 48
                        && p[1] + p[3] == y
                        && (if left { p[0] + p[2] <= 42 } else { p[0] >= 198 })
                        && (max(p[0] + p[2], x + w) - min(p[0], x)) * (p[3] + h) <= 3800
                }) {
                    let end = max(x + w, prev[0] + prev[2]);
                    prev[0] = min(x, prev[0]);
                    prev[2] = end - prev[0];
                    prev[3] += h;
                    continue;
                }
            }
            spans[count] = [x, y, w, h];
            count += 1;
        }
        spans.into_iter().take(count)
    }

    pub fn areas(&self) -> impl Iterator<Item = [i32; 4]> + '_ {
        let mut extra = EXTRA_WINDOWS;
        self.bands.iter().enumerate().flat_map(move |(i, band)| {
            let mut spans = band.ranges();
            let mut first = spans.next();
            let mut second = spans.next();
            if let (Some(a), Some(b)) = (&mut first, &second) {
                if extra > 0 && b.start - a.end >= MIN_GAP {
                    extra -= 1;
                } else {
                    a.end = b.end;
                    second = None;
                }
            }
            [first, second]
                .into_iter()
                .flatten()
                .map(move |r| [r.start, i as i32 * 16, r.end - r.start, 16])
        })
    }
}

impl Cmd {
    // Montserrat 10 and 18 tabulation for the pinned digit glyphs only.
    // Cover their maximum advances, full-height ink and an extra x pixel.
    fn numeric_bounds(&self) -> Option<[i32; 4]> {
        let [x, y, size, _, _, _] = self.p;
        if self.op != 9 {
            return None;
        }
        let (advance, top, height) = match size {
            10 => (7, 2, 7),
            18 => (13, 4, 13),
            _ => return None,
        };
        let count = self.txt.iter().take_while(|c| c.is_ascii_digit()).count();
        (count > 0 && self.txt.get(count) == Some(&0)).then_some([
            x,
            y + top,
            count as i32 * advance + 1,
            height,
        ])
    }
    pub(crate) fn ground(&self) -> bool {
        // Only the fixed PFD generator produces this shape, at local
        // coordinates (-360,0), (360,0), (0,420) with roll within ±58°.
        self.op == 8 && self.p[0] < 42 && self.p[2] > 197
    }
    pub(crate) fn horizon(&self, left: i32, right: i32) -> (i32, i32) {
        let [x, y, w, h, _, _] = self.p;
        let at = |edge| y + (h - y) * (edge - x) / (w - x);
        let (a, b) = (at(left), at(right));
        (min(a, b) - 5, max(a, b) + 5)
    }
    pub(crate) fn bounds(&self, split: bool) -> [i32; 4] {
        let [x, y, w, h, u, v] = self.p;
        match self.op {
            2 if x < 42 && w > 197 => {
                let (u, v) = self.horizon(42, 197);
                [42, u, 156, v - u + 1]
            }
            2 => [
                min(x, w) - 2,
                min(y, h) - 2,
                (x - w).abs() + 5,
                (y - h).abs() + 5,
            ],
            8 => {
                let l = min(x, min(w, u));
                let t = min(y, min(h, v));
                [
                    l - 1,
                    t - 1,
                    max(x, max(w, u)) - l + 3,
                    max(y, max(h, v)) - t + 3,
                ]
            }
            // The bundled Montserrat 16 places the baseline at +15.
            // Digits, signs, dot, G and degree occupy rows +3..=+14.
            // Keep the full label layout in paint, narrow only the damage.
            9 if split && w == 16 => {
                let mut width = 0;
                for c in self.txt.iter().copied().take_while(|&b| b != 0) {
                    width += match c {
                        b'0'..=b'9' | b'+' | b'-' => 12,
                        b'.' => 5,
                        b'G' => 14,
                        0xc2 | 0xb0 => 4,
                        _ => return self.bounds(false),
                    };
                }
                [x - 1, y + 3, width + 2, 12]
            }
            // The PFD only uses Montserrat digits, short Latin labels and
            // the degree symbol. One em per UTF-8 byte plus edge padding.
            9 => [
                x - 2,
                y - 2,
                w * self.txt.iter().take_while(|&&b| b != 0).count() as i32 + 4,
                w + 10,
            ],
            _ => [x, y, w, h],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[test]
    fn retained_panels_survive_empty_steps_replacement_and_forced_refresh() {
        let mut front = Frame::default();
        for [x, y, w, h] in ZONES {
            front.rect(x, y, w, h, 0);
        }
        front.text(20, 304, 10, 0, "old");
        let mut patch = Frame::default();
        let initial = front.command_count();
        for full in [false, true, false] {
            patch.reset();
            let d = Damage::prepare_patch(&mut front, &mut patch, false, full);
            assert_eq!(d.is_none(), full);
            if let Some(d) = d {
                assert_eq!(d.areas().count(), 0);
            }
            assert_eq!(patch.command_count(), initial);
            core::mem::swap(&mut front, &mut patch);
        }
        patch.reset();
        patch.rect(0, 294, 240, 26, 0);
        let damage = Damage::prepare_patch(&mut front, &mut patch, true, false).unwrap();
        assert!(damage.areas().next().is_some());
        assert_eq!(patch.command_count(), initial - 1);
        assert_eq!(patch.zones[5].len(), 1);
    }

    #[test]
    #[should_panic(expected = "missing initial panel")]
    fn empty_patch_needs_a_complete_base() {
        Damage::prepare_patch(&mut Frame::default(), &mut Frame::default(), false, true);
    }

    #[test]
    fn gap_retains_both_islands_and_never_crosses_bands() {
        let gap = |d: &Damage, a: rs_lvgl::sys::lv_area_t| {
            let area = rs_lvgl::Area {
                x1: a.x1,
                x2: a.x2,
                y1: a.y1,
                y2: a.y2,
            };
            let mut parts = d
                .transfer_spans(a)?
                .windows(area, 500, rs_lvgl::transfer::WindowOrder::LeftFirst)
                .unwrap();
            Some((parts.next()?.x2 + 1, parts.next()?.x1))
        };
        let mut d = Damage {
            #[cfg(feature = "tiled-transfer")]
            tiles: tiles::Tiles::default(),
            bands: [DirtySpans::new(); BANDS],
            window: None,
            wire: Some([DirtySpans::new(); BANDS]),
        };
        d.add([88, 48, 12, 16], ZONES[0]);
        d.add([235, 48, 4, 16], ZONES[2]);
        let window = crate::paint::area([88, 48, 151, 16]);
        assert_eq!(gap(&d, window), Some((100, 235)));
        assert_eq!(gap(&d, crate::paint::area([88, 48, 12, 16])), None);
        assert_eq!(gap(&d, crate::paint::area([88, 48, 151, 32])), None);
        d.add([100, 48, 98, 16], ZONES[0]);
        d.add([198, 48, 27, 16], ZONES[2]);
        assert_eq!(gap(&d, window), None);
    }

    #[test]
    fn unordered_islands_and_bridges_preserve_coverage() {
        let spans = [
            (0, 10),
            (4, 8),
            (15, 50),
            (50, 70),
            (120, 160),
            (7, 220),
            (239, 240),
        ];
        for a in spans {
            for b in spans {
                for c in spans {
                    for d in spans {
                        let mut band = DirtySpans::new();
                        for span in [a, b, c, d] {
                            band.add(span.0..span.1).unwrap();
                        }
                        let ranges = band.ranges().collect::<Vec<_>>();
                        assert!(
                            ranges.len() <= 2 && ranges.windows(2).all(|r| r[0].end < r[1].start)
                        );
                        for (x, y) in [a, b, c, d] {
                            assert!(ranges.iter().any(|r| r.start <= x && y <= r.end));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn transfer_crops_visible_rows_without_moving_the_aa_clip() {
        let mut damage = Damage {
            #[cfg(feature = "tiled-transfer")]
            tiles: tiles::Tiles::default(),
            bands: [DirtySpans::new(); BANDS],
            wire: None,
            window: Some(Windows([(320, 0, 320, 0); BANDS])),
        };
        damage.add([161, 53, 3, 2], ZONES[0]);
        assert_eq!(damage.areas().collect::<Vec<_>>(), [[42, 48, 156, 16]]);
        let mut frame = Frame::default();
        frame.optimize(damage.window);
        let src = rs_lvgl::Area {
            x1: 42,
            x2: 197,
            y1: 48,
            y2: 63,
        };
        let buf: Vec<u8> = (0..320 * 16).map(|i| i as u8).collect();
        let rows = || buf.chunks_exact(320).map(|r| &r[..312]);
        let (dst, data) = frame.transfer(src, rows());
        assert_eq!([dst.x1, dst.y1, dst.x2, dst.y2], [161, 53, 163, 54]);
        assert_eq!(
            data.collect::<Vec<_>>(),
            [&buf[1838..1844], &buf[2158..2164]]
        );
        frame.clear_index();
        let (_, data) = frame.transfer(src, rows());
        assert!(data.eq(rows()));
    }

    fn pair(a: core::ops::Range<i32>, b: core::ops::Range<i32>) -> DirtySpans {
        let mut band = DirtySpans::new();
        band.add(a).unwrap();
        band.add(b).unwrap();
        band
    }

    #[test]
    fn tapes_preserve_disjoint_windows_and_respect_capacity() {
        let mut d = Damage {
            #[cfg(feature = "tiled-transfer")]
            tiles: tiles::Tiles::default(),
            bands: [DirtySpans::new(); BANDS],
            window: None,
            wire: None,
        };
        for i in [3, 4, 5, 6, 7, 8, 10, 11] {
            d.bands[i] = pair(0..42, 198..240);
        }
        d.bands[9].add(42..198).unwrap();
        let out: Vec<_> = d.tapes().collect();
        assert!(out.contains(&[42, 144, 156, 16]));
        assert!(out.iter().all(|r| r[2] * r[3] <= 3840));
        for [x, y, w, h] in d.areas() {
            assert!(out
                .iter()
                .any(|&[a, b, c, d]| a <= x && b <= y && x + w <= a + c && y + h <= b + d));
        }
        assert!(out.len() < d.areas().count());
    }

    #[test]
    fn budget_merges_without_losing_either_edge() {
        let mut damage = Damage {
            #[cfg(feature = "tiled-transfer")]
            tiles: tiles::Tiles::default(),
            bands: [pair(0..4, 236..240); BANDS],
            window: None,
            wire: None,
        };
        let windows: Vec<_> = damage.areas().collect();
        assert_eq!(windows.len(), 32);
        for y in (0..320).step_by(16) {
            for x in [0, 239] {
                assert!(windows
                    .iter()
                    .any(|&[l, t, w, h]| t == y && h == 16 && l <= x && x < l + w));
            }
        }
        damage.bands.fill(pair(1..10, 39..50));
        assert!(damage.areas().all(|[x, _, w, _]| (x, w) == (1, 49)));
    }
}
