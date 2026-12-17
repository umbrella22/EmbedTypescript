//! Desktop RGB565 reference surface. Clip commands and count actual writes
//! independently of the plan. Track transport windows only after rasterizing.
use crate::damage::{Bounds, Damage};

#[derive(Debug)]
pub struct Surface {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u16>,
    pub writes: usize,
    pub damage: Option<[usize; 4]>,
    pub windows: Damage,
}

impl Surface {
    pub fn new(width: u16, height: u16) -> Self {
        let (width, height) = (usize::from(width), usize::from(height));
        Self {
            width,
            height,
            pixels: vec![0; width * height],
            writes: 0,
            damage: None,
            windows: Damage::default(),
        }
    }

    pub fn begin(&mut self, color: u32) {
        self.writes = 0;
        self.damage = None;
        self.windows = Damage::default();
        self.fill([0, 0, self.width as i32, self.height as i32], color);
    }

    pub fn fill(&mut self, [x, y, w, h]: [i32; 4], color: u32) {
        let alpha = color >> 24;
        if alpha == 0 || w <= 0 || h <= 0 {
            return;
        }
        let left = x.max(0) as usize;
        let top = y.max(0) as usize;
        let right = (i64::from(x) + i64::from(w)).clamp(0, self.width as i64) as usize;
        let bottom = (i64::from(y) + i64::from(h)).clamp(0, self.height as i64) as usize;
        if left >= right || top >= bottom {
            return;
        }
        self.writes += (right - left) * (bottom - top);
        self.damage = Some(match self.damage {
            Some([a, b, c, d]) => [left.min(a), top.min(b), right.max(c), bottom.max(d)],
            None => [left, top, right, bottom],
        });
        self.windows.add(Bounds {
            x: left as i32,
            y: top as i32,
            end_x: right as i32,
            end_y: bottom as i32,
        });
        let pixel =
            (((color >> 8) & 0xf800) | ((color >> 5) & 0x07e0) | ((color >> 3) & 31)) as u16;
        for row in self
            .pixels
            .chunks_exact_mut(self.width)
            .take(bottom)
            .skip(top)
        {
            let span = &mut row[left..right];
            if alpha == 255 {
                span.fill(pixel);
            } else {
                for old in span {
                    let blend = |mask: u32| {
                        (((u32::from(*old) & mask) * (255 - alpha)
                            + (u32::from(pixel) & mask) * alpha)
                            / 255)
                            & mask
                    };
                    *old = (blend(0xf800) | blend(0x07e0) | blend(31)) as u16;
                }
            }
        }
    }
}
