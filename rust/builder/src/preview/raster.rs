//! Desktop implementation of the public Screen operations. Iterate only
//! visible rows, even when the caller supplies extreme signed coordinates.
use crate::{
    font,
    sdk::{Draw, Result},
    surface::Surface,
};

impl Surface {
    fn span(&mut self, y: i64, left: i64, right: i64, color: u32) {
        let l = left.max(0);
        let r = right.min(self.width as i64);
        if l < r {
            self.fill([l as i32, y as i32, (r - l) as i32, 1], color);
        }
    }
    fn line(&mut self, [x, y, u, v, _, _]: [i32; 6], color: u32) {
        let (x, y) = (x as f64, y as f64);
        let (dx, dy) = (u as f64 - x, v as f64 - y);
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for (d, dist) in [
            (-dx, x),
            (dx, self.width as f64 - 1. - x),
            (-dy, y),
            (dy, self.height as f64 - 1. - y),
        ] {
            if d < 0. {
                lo = lo.max(dist / d)
            } else if d > 0. {
                hi = hi.min(dist / d)
            } else if dist < 0. {
                return;
            }
        }
        if lo > hi {
            return;
        }
        let point = |t: f64| ((x + t * dx).round() as i32, (y + t * dy).round() as i32);
        let (mut x, mut y) = point(lo);
        let (u, v) = point(hi);
        let (dx, dy) = ((u - x).abs(), -(v - y).abs());
        let mut error = dx + dy;
        loop {
            self.fill([x, y, 1, 1], color);
            if x == u && y == v {
                break;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += (u - x).signum();
            }
            if twice <= dx {
                error += dx;
                y += (v - y).signum();
            }
        }
    }
    fn triangle(&mut self, points: [(i64, i64); 3], color: u32) {
        let mut p = points;
        p.sort_unstable_by_key(|&(_, y)| y);
        for y in p[0].1.max(0)..=p[2].1.min(self.height as i64 - 1) {
            let mut left = i64::MAX;
            let mut right = i64::MIN;
            for (a, b) in [(0, 1), (1, 2), (0, 2)] {
                let ((x0, y0), (x1, y1)) = (p[a], p[b]);
                if y < y0 || y > y1 {
                    continue;
                }
                if y0 == y1 {
                    left = left.min(x0.min(x1));
                    right = right.max(x0.max(x1));
                    continue;
                }
                // Products of two i32 differences need more than 63 bits.
                let n = i128::from(x1 - x0) * i128::from(y - y0);
                let d = i128::from(y1 - y0);
                left = left.min(x0 - (-n).div_euclid(d) as i64);
                right = right.max(x0 + n.div_euclid(d) as i64);
            }
            self.span(y, left, right + 1, color);
        }
    }
    fn rounded(&mut self, [x, y, w, h]: [i64; 4], radius: i64, stroke: bool, color: u32) {
        if w <= 0 || h <= 0 || radius < 0 {
            return;
        }
        let r = radius.min((w - 1) / 2).min((h - 1) / 2);
        let inset = |r: i64, edge: i64| {
            let dy = (r - edge).max(0);
            r - (r * r - dy * dy).isqrt()
        };
        for row in y.max(0)..(y + h).min(self.height as i64) {
            let edge = (row - y).min(y + h - 1 - row);
            let offset = inset(r, edge);
            if stroke && edge > 0 && w > 2 {
                let inner = 1 + inset((r - 1).max(0), edge - 1);
                self.span(row, x + offset, x + inner, color);
                self.span(row, x + w - inner, x + w - offset, color);
            } else {
                self.span(row, x + offset, x + w - offset, color);
            }
        }
    }
    pub fn command(&mut self, d: Draw) -> Result<()> {
        let [x, y, w, h, r, z] = d.coordinates.map(i64::from);
        let c = d.color;
        match d.operation {
            0 => self.fill(d.coordinates[..4].try_into().unwrap(), c),
            1 => self.rounded([x, y, w, h], 0, true, c),
            2 => self.line(d.coordinates, c),
            3 | 4 => self.rounded([x - w, y - w, 2 * w + 1, 2 * w + 1], w, d.operation == 4, c),
            6 | 7 => self.rounded([x, y, w, h], r, d.operation == 7, c),
            8 => self.triangle([(x, y), (w, h), (r, z)], c),
            _ => {
                for line in d.waveform_lines().ok_or("unknown Canvas opcode")? {
                    self.line(line, c);
                }
            }
        }
        Ok(())
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, size: i32, color: u32) -> Result<()> {
        if !(8..=64).contains(&size)
            || !s
                .bytes()
                .all(|b| matches!(b, 32..=126 | b'\r' | b'\n' | b'\t'))
        {
            return Err("Canvas text requires printable ASCII, CR/LF/tab and size 8..64".into());
        }
        let h = size as usize;
        let w = h.div_ceil(2);
        let source = h.next_multiple_of(4).clamp(12, 48);
        let stride = source.div_ceil(16);
        let base: usize = (12usize..source)
            .step_by(4)
            .map(|n| 95 * n * n.div_ceil(16))
            .sum();
        let (mut col, mut row) = (i64::from(x), i64::from(y));
        for b in s.bytes() {
            match b {
                b'\r' | b'\n' => {
                    col = x.into();
                    if b == b'\n' {
                        row += h as i64;
                    }
                    continue;
                }
                b'\t' => {
                    col += 4 * w as i64;
                    continue;
                }
                _ => {}
            }
            let glyph = base + (b - 32) as usize * source * stride;
            if col < self.width as i64
                && col + w as i64 > 0
                && row < self.height as i64
                && row + h as i64 > 0
            {
                for v in 0..h {
                    let line = glyph + (v * source / h) * stride;
                    for u in 0..w {
                        let bit = u * (source / 2) / w;
                        if font::DATA[line + bit / 8] & (128 >> (bit % 8)) != 0 {
                            self.fill(
                                [(col + u as i64) as i32, (row + v as i64) as i32, 1, 1],
                                color,
                            );
                        }
                    }
                }
            }
            col += w as i64;
        }
        Ok(())
    }
}
