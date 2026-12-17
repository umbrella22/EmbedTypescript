//! Small, disjoint paint windows. All coordinates are half-open. No display
//! alignment here: only the host knows which extra pixels it can safely send.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub end_x: i32,
    pub end_y: i32,
}

impl Bounds {
    pub fn intersect(self, other: Self) -> Option<Self> {
        let r = Self {
            x: self.x.max(other.x),
            y: self.y.max(other.y),
            end_x: self.end_x.min(other.end_x),
            end_y: self.end_y.min(other.end_y),
        };
        (r.x < r.end_x && r.y < r.end_y).then_some(r)
    }

    fn union(self, other: Self) -> Self {
        Self {
            x: self.x.min(other.x),
            y: self.y.min(other.y),
            end_x: self.end_x.max(other.end_x),
            end_y: self.end_y.max(other.end_y),
        }
    }

    fn area(self) -> u64 {
        u64::from(self.end_x.abs_diff(self.x)) * u64::from(self.end_y.abs_diff(self.y))
    }
}

pub const CAPACITY: usize = 4;
// A little overdraw avoids a separate clear and layer walk for tiny gaps.
// This is a pixel budget, not an estimate of any particular panel's timing.
const MERGE_SLACK: u64 = 32;

#[derive(Debug, Default)]
pub struct Damage {
    windows: [Bounds; CAPACITY],
    len: usize,
}

impl Damage {
    pub fn regions(&self) -> &[Bounds] {
        &self.windows[..self.len]
    }

    /// Insert an already clipped rectangle. If full, grow the cheapest
    /// existing window rather than dropping a change or clearing the screen.
    pub fn add(&mut self, mut next: Bounds) {
        if next.x >= next.end_x || next.y >= next.end_y {
            return;
        }
        loop {
            let mut cheapest = (u64::MAX, 0);
            let budget = next.area().saturating_add(MERGE_SLACK);
            for (i, &old) in self.regions().iter().enumerate() {
                if let Some(overlap) = old.intersect(next) {
                    // Common when the scene has already cleared this window.
                    if overlap == next {
                        return;
                    }
                    cheapest = (0, i);
                    break;
                }
                let extra = old.union(next).area() - old.area();
                if extra < cheapest.0 {
                    cheapest = (extra, i);
                }
            }
            let (extra, index) = cheapest;
            if self.len == 0 || (self.len < CAPACITY && extra > budget) {
                self.windows[self.len] = next;
                self.len += 1;
                return;
            }
            next = self.windows[index].union(next);
            self.len -= 1;
            self.windows[index] = self.windows[self.len];
            // Growing a window may reach an earlier one. Each retry consumes
            // a slot, so even a chain of merges is bounded by CAPACITY.
        }
    }
}
