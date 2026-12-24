//! Compact command damage for the fixed 240 x 320 opaque display.
//! Each entry stores inclusive x/y bounds relative to its 16 x 16 tile.
//! This changes outgoing copies only, never the layer's AA clip.
use super::BANDS;
use rs_lvgl::Area;

const COLS: usize = 15;
const EMPTY: u16 = 0x00ff; // min=(15,15), max=(0,0)

#[derive(Clone, Copy)]
pub(super) struct Tiles([[u16; COLS]; BANDS]);

impl Default for Tiles {
    fn default() -> Self {
        Self([[EMPTY; COLS]; BANDS])
    }
}

fn union(a: Area, b: Area) -> Area {
    Area {
        x1: a.x1.min(b.x1),
        y1: a.y1.min(b.y1),
        x2: a.x2.max(b.x2),
        y2: a.y2.max(b.y2),
    }
}

fn merge(a: Option<Area>, b: Area) -> Area {
    a.map_or(b, |r| union(r, b))
}

fn pixels(a: Area) -> i32 {
    (a.x2 - a.x1 + 1) * (a.y2 - a.y1 + 1)
}

impl Tiles {
    // Damage::add has already clipped these half-open ranges to the panel.
    pub(super) fn add(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        debug_assert!(0 <= x0 && x0 < x1 && x1 <= 240 && 0 <= y0 && y0 < y1 && y1 <= 320);
        for row in y0 / 16..=(y1 - 1) / 16 {
            let top = (y0 - row * 16).max(0) as u16;
            let bottom = (y1 - 1 - row * 16).min(15) as u16;
            for col in x0 / 16..=(x1 - 1) / 16 {
                let left = (x0 - col * 16).max(0) as u16;
                let right = (x1 - 1 - col * 16).min(15) as u16;
                let tile = &mut self.0[row as usize][col as usize];
                *tile = (*tile & 15).min(left)
                    | ((*tile >> 4 & 15).min(top) << 4)
                    | ((*tile >> 8 & 15).max(right) << 8)
                    | ((*tile >> 12).max(bottom) << 12);
            }
        }
    }

    // Clip each tile before combining. A pre-existing horizontal split or
    // a multi-band tape may cover only part of the tile.
    fn column(&self, area: Area, col: i32) -> Option<Area> {
        let mut rect = None;
        for row in area.y1 / 16..=area.y2 / 16 {
            let bits = self.0[row as usize][col as usize];
            if bits == EMPTY {
                continue;
            }
            let a = Area {
                x1: area.x1.max(col * 16 + i32::from(bits & 15)),
                x2: area.x2.min(col * 16 + i32::from((bits >> 8) & 15)),
                y1: area.y1.max(row * 16 + i32::from((bits >> 4) & 15)),
                y2: area.y2.min(row * 16 + i32::from(bits >> 12)),
            };
            if a.x1 <= a.x2 && a.y1 <= a.y2 {
                rect = Some(merge(rect, a));
            }
        }
        rect
    }

    pub(super) fn split(&self, area: Area, penalty: u32, small_first: bool) -> [Option<Area>; 2] {
        debug_assert!(
            0 <= area.x1
                && area.x1 <= area.x2
                && area.x2 < 240
                && 0 <= area.y1
                && area.y1 <= area.y2
                && area.y2 < 320
        );
        // One prefix and one suffix scan compare all single vertical cuts.
        // Fixed storage, no recursion or per-window heap traffic.
        let mut columns = [area; COLS];
        let mut prefix = [area; COLS];
        let mut n = 0;
        for col in area.x1 / 16..=area.x2 / 16 {
            if let Some(r) = self.column(area, col) {
                columns[n] = r;
                prefix[n] = if n == 0 { r } else { union(prefix[n - 1], r) };
                n += 1;
            }
        }
        if n == 0 {
            return [Some(area), None];
        }
        let mut parts = [Some(prefix[n - 1]), None];
        let mut best = pixels(prefix[n - 1]);
        let merged = best;
        let mut right = columns[n - 1];
        for i in (1..n).rev() {
            right = union(right, columns[i]);
            let left = prefix[i - 1];
            let (l, r) = (pixels(left), pixels(right));
            let cost = l + r;
            if cost < best && (merged - cost) as u32 > penalty {
                best = cost;
                parts = if small_first && l > r {
                    [Some(right), Some(left)]
                } else {
                    [Some(left), Some(right)]
                };
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x1: i32, y1: i32, x2: i32, y2: i32) -> Area {
        Area { x1, y1, x2, y2 }
    }

    #[test]
    fn covers_edges_and_prefers_one_window_at_break_even() {
        assert_eq!(core::mem::size_of::<Tiles>(), 600);
        let mut tiles = Tiles::default();
        let full = area(0, 0, 239, 319);
        assert_eq!(tiles.split(full, 0, true), [Some(full), None]);
        tiles.add(0, 0, 16, 16);
        tiles.add(239, 319, 240, 320);
        let a = area(0, 0, 15, 15);
        let b = area(239, 319, 239, 319);
        assert_eq!(tiles.split(full, 500, true), [Some(b), Some(a)]);
        assert_eq!(tiles.split(full, 500, false), [Some(a), Some(b)]);
        let cost = (pixels(full) - pixels(a) - pixels(b)) as u32;
        assert_eq!(tiles.split(full, cost, true), [Some(full), None]);
        assert_eq!(tiles.split(full, cost - 1, true), [Some(b), Some(a)]);
        assert_eq!(tiles.split(full, u32::MAX, true), [Some(full), None]);
    }

    #[test]
    fn random_clips_preserve_every_dirty_intersection_within_budget() {
        let mut seed = 0x81234u32;
        let mut pick = |n: i32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as i32 % n
        };
        for _ in 0..2000 {
            let mut tiles = Tiles::default();
            let mut dirty = [area(0, 0, 0, 0); 12];
            for rect in &mut dirty {
                let x = pick(240);
                let y = pick(320);
                *rect = area(x, y, (x + pick(60)).min(239), (y + pick(40)).min(319));
                tiles.add(x, y, rect.x2 + 1, rect.y2 + 1);
            }
            let x = pick(240);
            let y = pick(320);
            let clip = area(x, y, (x + pick(240)).min(239), (y + pick(96)).min(319));
            let penalty = pick(1000);
            let parts = tiles.split(clip, penalty as u32, true);
            let first = parts[0].unwrap();
            let mut cost = pixels(first);
            if let Some(second) = parts[1] {
                assert!(first.x2 < second.x1 || second.x2 < first.x1);
                assert!(pixels(first) <= pixels(second));
                cost += pixels(second) + penalty;
            }
            assert!(cost <= pixels(clip));
            for part in parts.into_iter().flatten() {
                assert!(part.x1 <= part.x2 && part.y1 <= part.y2);
                assert_eq!(union(part, clip), clip);
            }
            for rect in dirty {
                for x in rect.x1.max(clip.x1)..=rect.x2.min(clip.x2) {
                    let top = rect.y1.max(clip.y1);
                    let bottom = rect.y2.min(clip.y2);
                    if top <= bottom {
                        assert!(parts
                            .iter()
                            .flatten()
                            .any(|r| r.x1 <= x && x <= r.x2 && r.y1 <= top && bottom <= r.y2));
                    }
                }
            }
        }
    }
}
