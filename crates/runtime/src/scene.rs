//! Opaque, ordered fills on a persistent RGB565 surface. No driver-side clip,
//! second framebuffer or retained TSX tree is required.
use super::{Draw, Host, Result, Screen, i32_value, u32_value};
use alloc::{string::String, vec::Vec};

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
    rect: [i32; 4],
    color: u32,
}

impl Tile {
    pub fn new(x: f64, y: f64, w: f64, h: f64, color: f64) -> Result<Self> {
        Ok(Self {
            rect: coords([x, y, w, h])?,
            color: u32_value(color)?,
        })
    }

    // Keep the original extents for hosts observing whole commands. Only
    // the damage calculation needs saturating, exclusive end coordinates.
    fn bounds(self) -> Bounds {
        let [x, y, w, h] = self.rect;
        Bounds {
            x,
            y,
            end_x: x.saturating_add(w),
            end_y: y.saturating_add(h),
        }
    }
}

pub(super) enum Snapshot {
    Rectangles(Rectangles),
    Mixed {
        clear: u32,
        commands: Vec<Primitive>,
    },
}

pub(super) struct Rectangles {
    clear: u32,
    tiles: Vec<Tile>,
}

impl Rectangles {
    fn damage(&self, next: &[Tile], screen: Bounds, dirty: &mut Damage) {
        for i in 0..self.tiles.len().max(next.len()) {
            let (before, after) = (self.tiles.get(i), next.get(i));
            if before != after {
                for tile in [before, after].into_iter().flatten() {
                    if let Some(r) = tile.bounds().intersect(screen) {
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
        let reason = if self.info.f_bpp != 16. || self.info.f_framebuffer_count != 1. {
            Some("unsupported_surface")
        } else if clear >> 24 != 255 || tiles.iter().any(|t| t.color >> 24 != 255) {
            Some("non_opaque")
        } else {
            None
        };
        let safe = reason.is_none();
        let previous = match self.scene.take() {
            Some(Snapshot::Rectangles(last)) => Some(last),
            _ => None,
        };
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
        self.report_plan(Some(tiles.len()), reason);
        self.paint_checked(|| {
            for &clip in damage.regions() {
                if !full {
                    fill(clip, self.host, clear)?;
                }
                // Include unchanged foreground and background layers, in order.
                for tile in tiles {
                    if let Some(r) = tile.bounds().intersect(clip) {
                        fill(r, self.host, tile.color)?;
                    }
                }
            }
            Ok(())
        })?;
        let pending = safe.then(|| {
            let mut saved = previous.map_or_else(Vec::new, |s| s.tiles);
            saved.clear();
            saved.extend_from_slice(tiles);
            Snapshot::Rectangles(Rectangles {
                clear,
                tiles: saved,
            })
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

/// One command in an automatically planned mixed frame. Keep the compact
/// Tile path independent of text storage and of the host bounds contract.
#[derive(Debug, PartialEq, Eq)]
pub enum Primitive {
    Rect(Tile),
    Line([i32; 4], u32),
    Triangle([i32; 6], u32),
    Rounded([i32; 5], u32),
    Text(i32, i32, String, i32, u32),
}

impl From<Tile> for Primitive {
    fn from(value: Tile) -> Self {
        Self::Rect(value)
    }
}

fn coords<const N: usize>(values: [f64; N]) -> Result<[i32; N]> {
    let mut out = [0; N];
    for (slot, value) in out.iter_mut().zip(values) {
        *slot = i32_value(value)?;
    }
    Ok(out)
}

impl Primitive {
    pub fn line(points: [f64; 4], color: f64) -> Result<Self> {
        Ok(Self::Line(coords(points)?, u32_value(color)?))
    }

    pub fn triangle(points: [f64; 6], color: f64) -> Result<Self> {
        Ok(Self::Triangle(coords(points)?, u32_value(color)?))
    }

    pub fn rounded(rect: [f64; 5], color: f64) -> Result<Self> {
        Ok(Self::Rounded(coords(rect)?, u32_value(color)?))
    }

    pub fn text(x: f64, y: f64, text: String, opts: super::TextOptions) -> Result<Self> {
        Ok(Self::Text(
            i32_value(x)?,
            i32_value(y)?,
            text,
            i32_value(opts.size)?,
            u32_value(opts.color)?,
        ))
    }

    fn color(&self) -> u32 {
        match self {
            Self::Rect(t) => t.color,
            Self::Line(_, c)
            | Self::Triangle(_, c)
            | Self::Rounded(_, c)
            | Self::Text(_, _, _, _, c) => *c,
        }
    }

    fn bounds(&self, host: &impl Host) -> Option<Bounds> {
        if let Self::Rect(t) = self {
            return Some(t.bounds());
        }
        let [x, y, end_x, end_y] = host.scene_bounds(self)?;
        (x <= end_x && y <= end_y).then_some(Bounds { x, y, end_x, end_y })
    }

    fn paint(&self, host: &impl Host) -> Result<()> {
        let (operation, coordinates, color) = match self {
            Self::Rect(tile) => {
                let [x, y, w, h] = tile.rect;
                (0, [x, y, w, h, 0, 0], tile.color)
            }
            Self::Line([x, y, u, v], c) => (2, [*x, *y, *u, *v, 0, 0], *c),
            Self::Triangle(points, c) => (8, *points, *c),
            Self::Rounded([x, y, w, h, r], c) => (6, [*x, *y, *w, *h, *r, 0], *c),
            Self::Text(x, y, s, size, c) => return host.text(*x, *y, s, *size, *c),
        };
        host.draw(Draw {
            operation,
            coordinates,
            color,
        })
    }
}

fn touches(dirty: &Damage, area: Bounds) -> bool {
    dirty.regions().iter().any(|r| area.intersect(*r).is_some())
}

// A clipped line can rasterize differently even when the endpoints lie on
// the same mathematical line. Grow damage until each intersecting command
// fits whole. A newly reached foreground can in turn touch an earlier layer.
fn mixed_damage<H: Host>(
    host: &H,
    screen: Bounds,
    old: &[Primitive],
    next: &[Primitive],
) -> Option<(Damage, u32)> {
    let mut dirty = Damage::default();
    for i in 0..old.len().max(next.len()) {
        let (a, b) = (old.get(i), next.get(i));
        if a != b {
            for cmd in [a, b].into_iter().flatten() {
                if let Some(r) = cmd.bounds(host)?.intersect(screen) {
                    dirty.add(r);
                }
            }
        }
    }
    if dirty.regions().is_empty() {
        return Some((dirty, 0));
    }
    let mut expanded = 0u32;
    loop {
        let before = expanded;
        for (i, cmd) in next.iter().enumerate() {
            if matches!(cmd, Primitive::Rect(_)) || expanded & (1 << i) != 0 {
                continue;
            }
            if let Some(r) = cmd.bounds(host)?.intersect(screen) {
                if touches(&dirty, r) {
                    dirty.add(r);
                    expanded |= 1 << i;
                }
            }
        }
        if expanded == before {
            return Some((dirty, expanded));
        }
    }
}

impl<'a, H: Host> Screen<'a, H> {
    pub fn mixed<'s, const N: usize>(
        &'s self,
        clear: f64,
        commands: [Primitive; N],
    ) -> Result<impl Future<Output = Result<bool>> + use<'a, 's, H, N>> {
        self.live()?;
        let clear = u32_value(clear)?;
        let screen = Bounds {
            x: 0,
            y: 0,
            end_x: i32_value(self.info.f_width)?,
            end_y: i32_value(self.info.f_height)?,
        };
        let reason = if N > 32 {
            Some("command_budget_exceeded")
        } else if self.info.f_bpp != 16. || self.info.f_framebuffer_count != 1. {
            Some("unsupported_surface")
        } else if clear >> 24 != 255 || commands.iter().any(|cmd| cmd.color() >> 24 != 255) {
            Some("non_opaque")
        } else if commands.iter().any(|cmd| cmd.bounds(self.host).is_none()) {
            Some("unknown_bounds")
        } else {
            None
        };
        let safe = reason.is_none();
        let previous = self.scene.take();
        let damage = match &previous {
            Some(Snapshot::Mixed {
                clear: color,
                commands: last,
            }) if safe && *color == clear => mixed_damage(self.host, screen, last, &commands),
            _ => None,
        };
        let clean = damage.as_ref().is_some_and(|(d, _)| d.regions().is_empty());
        let partial = damage.filter(|(d, _)| d.regions() != [screen]);
        self.host.begin(if partial.is_some() { 0 } else { clear })?;
        self.report_plan(Some(N), reason);
        self.paint_checked(|| {
            if let Some((dirty, replay)) = partial {
                for &r in dirty.regions() {
                    fill(r, self.host, clear)?;
                }
                // Each glyph or antialiased line is replayed at most once.
                for (i, cmd) in commands.iter().enumerate() {
                    if let Primitive::Rect(tile) = cmd {
                        for &clip in dirty.regions() {
                            if let Some(r) = tile.bounds().intersect(clip) {
                                fill(r, self.host, tile.color)?;
                            }
                        }
                    } else if replay & (1 << i) != 0 {
                        cmd.paint(self.host)?;
                    }
                }
            } else {
                for cmd in &commands {
                    cmd.paint(self.host)?;
                }
            }
            Ok(())
        })?;
        let pending = safe.then(|| {
            let mut saved = match previous {
                Some(Snapshot::Mixed { commands, .. }) => commands,
                _ => Vec::new(),
            };
            saved.clear();
            saved.extend(commands);
            Snapshot::Mixed {
                clear,
                commands: saved,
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
