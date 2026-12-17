//! Opaque, ordered fills on a persistent RGB565 surface. No driver-side clip,
//! second framebuffer or retained TSX tree is required.
use super::{Draw, Host, Result, Screen, i32_value, u32_value};
use alloc::vec::Vec;

use crate::damage::{Bounds, Damage};

fn fill(r: Bounds, host: &impl Host, color: u32) -> Result<()> {
    host.draw(Draw {
        operation: 0,
        coordinates: [r.x, r.y, r.end_x - r.x, r.end_y - r.y, 0, 0],
        color,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    bounds: Bounds,
    color: u32,
}

impl Tile {
    pub fn new(x: f64, y: f64, w: f64, h: f64, color: f64) -> Result<Self> {
        let (x, y) = (i32_value(x)?, i32_value(y)?);
        // Right and bottom are exclusive. Saturate *before* clipping: a
        // positive extent near i32::MAX must not wrap back onto the surface.
        Ok(Self {
            bounds: Bounds {
                x,
                y,
                end_x: x.saturating_add(i32_value(w)?),
                end_y: y.saturating_add(i32_value(h)?),
            },
            color: u32_value(color)?,
        })
    }
}

pub(super) struct Snapshot {
    clear: u32,
    tiles: Vec<Tile>,
}

impl Snapshot {
    fn damage(&self, next: &[Tile], screen: Bounds, dirty: &mut Damage) {
        for i in 0..self.tiles.len().max(next.len()) {
            let (before, after) = (self.tiles.get(i), next.get(i));
            if before != after {
                for tile in [before, after].into_iter().flatten() {
                    if let Some(r) = tile.bounds.intersect(screen) {
                        dirty.add(r);
                    }
                }
            }
        }
    }
}

impl<'a, H: Host> Screen<'a, H> {
    // The generated array lives only during synchronous painting, never in
    // the suspended application future. Commit the baseline only on success.
    pub fn scene<'s>(
        &'s self,
        clear: f64,
        tiles: &[Tile],
    ) -> Result<impl Future<Output = Result<bool>> + use<'a, 's, H>> {
        self.live()?;
        let clear = u32_value(clear)?;
        let screen = Bounds {
            x: 0,
            y: 0,
            end_x: i32_value(self.info.f_width)?,
            end_y: i32_value(self.info.f_height)?,
        };
        let safe = clear >> 24 == 255
            && tiles.iter().all(|t| t.color >> 24 == 255)
            && self.info.f_bpp == 16.
            && self.info.f_framebuffer_count == 1.;
        let previous = self.scene.take();
        let mut damage = Damage::default();
        match previous.as_ref() {
            Some(last) if safe && last.clear == clear => last.damage(tiles, screen, &mut damage),
            _ => damage.add(screen),
        }
        // Only this bool crosses the await, not the window array. Always
        // present, even with zero draws: this is a cooperative scheduling point.
        let clean = damage.regions().is_empty();
        let full = damage.regions() == [screen];
        self.host.begin(if full { clear } else { 0 })?;
        for &clip in damage.regions() {
            if !full {
                fill(clip, self.host, clear)?;
            }
            // Include unchanged foreground and background layers, in order.
            for tile in tiles {
                if let Some(r) = tile.bounds.intersect(clip) {
                    fill(r, self.host, tile.color)?;
                }
            }
        }
        let pending = safe.then(|| {
            let mut saved = previous.map_or_else(Vec::new, |s| s.tiles);
            saved.clear();
            saved.extend_from_slice(tiles);
            Snapshot {
                clear,
                tiles: saved,
            }
        });
        Ok(async move {
            let changed = self.host.present().await?;
            if changed || clean {
                self.scene.set(pending);
            }
            Ok(changed)
        })
    }
}
