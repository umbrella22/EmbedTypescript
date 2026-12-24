//! Damage planning and immediate, synchronous strip rendering.
use crate::schedule::TSX;
use pfd_native::{damage::Damage, paint, paint::Frame};
use rs_lvgl::sys as lv;
mod strips;
pub(crate) use strips::Scratch;

pub(crate) const SLOT_PIXELS: usize = 240 * 16;

pub(crate) fn panel(wide: bool) -> rs_lvgl::transfer::PanelTransform {
    use rs_lvgl::transfer::{PanelTransform, Rotation};
    if wide {
        PanelTransform::new(320, 240, Rotation::Clockwise)
    } else {
        PanelTransform::new(240, 320, Rotation::None)
    }
    .expect("fixed panel geometry")
}

extern "C" {
    pub(crate) fn pfd_counts(out: *mut u32);
    fn pfd_draw(
        layer: *mut lv::lv_layer_t,
        cmd: *const paint::Cmd,
        bounds: *const lv::lv_area_t,
        mode: i32,
    );
}

pub(crate) fn prepare(
    front: &mut Frame,
    next: &mut Frame,
    engine: i32,
    patch: bool,
    full: bool,
) -> Option<Damage> {
    let damage = if patch && engine >= TSX {
        next.retain_rates(front);
        Damage::prepare_patch(front, next, true, full)
    } else {
        Damage::prepare(front, next, 3, full)
    };
    // SAFETY: the bundled software backend consumes every command synchronously.
    unsafe {
        let kernel = if next.is_canvas() {
            0
        } else {
            match engine {
                3 => 5,     // Short-line cache off
                2 | 6 => 7, // Include the ground edge mask
                _ => 6,
            }
        };
        next.set_replay(pfd_draw, kernel);
    }
    core::mem::swap(front, next);
    damage
}
