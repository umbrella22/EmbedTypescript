//! The new flat canvas must never rely on the six legacy PFD rectangles.
use pfd_native::{
    damage::Damage,
    paint::{Frame, ZONES},
};

#[test]
fn opaque_replacement_and_layout_changes() {
    let mut canvas = Frame::default();
    canvas.begin_canvas(0x123456);
    for [x, y, w, h] in ZONES.into_iter().rev() {
        canvas.rect(x, y, w, h, 0);
    }
    canvas.card(0, 0, 240, 320, 3, 0xf00);
    assert_eq!(canvas.command_count(), 8);
    canvas.rect(0, 0, 240, 320, 0);
    assert_eq!(canvas.command_count(), 1);
    let mut panels = Frame::default();
    for [x, y, w, h] in ZONES {
        panels.rect(x, y, w, h, 0);
    }
    assert!(Damage::prepare(&panels, &mut canvas, 3, false).is_none());
    assert!(Damage::prepare(&canvas, &mut panels, 3, false).is_none());
    canvas.reset();
    assert!(!canvas.is_canvas());
}

#[test]
fn full_width_line_outside_the_horizon_and_unchanged_frame() {
    let mut before = Frame::default();
    before.begin_canvas(0);
    before.line(0, 296, 239, 296, 0xffffff);
    let mut after = Frame::default();
    after.begin_canvas(0);
    after.line(0, 296, 239, 296, 0xffffff);
    let unchanged = Damage::prepare(&before, &mut after, 3, false).unwrap();
    assert_eq!(unchanged.areas().count(), 0);
    after.begin_canvas(0);
    after.line(0, 84, 239, 84, 0xffffff);
    let changed = Damage::prepare(&before, &mut after, 3, false).unwrap();
    assert_eq!(
        changed.areas().collect::<Vec<_>>(),
        [[0, 80, 240, 16], [0, 288, 240, 16]]
    );
}

#[test]
fn overlay_removal_and_large_display_lists() {
    let mut before = Frame::default();
    let mut after = Frame::default();
    for canvas in [&mut before, &mut after] {
        canvas.begin_canvas(0);
        for i in 0..310 {
            canvas.rect(i % 240, i, 1, 1, 0x123456);
        }
    }
    before.rect(0, 78, 240, 164, 0xff0000);
    after.index_bands();
    let damage = Damage::prepare(&before, &mut after, 3, false).unwrap();
    assert_eq!(after.command_count(), 311);
    let areas = damage.areas().collect::<Vec<_>>();
    assert_eq!(areas.len(), 12);
    assert_eq!(areas[0], [0, 64, 240, 16]);
    assert_eq!(areas[11], [0, 240, 240, 16]);
}

#[test]
fn landscape_edges_and_rotation_invalidate_correctly() {
    let mut portrait = Frame::default();
    portrait.begin_canvas(0);
    let mut wide = Frame::default();
    wide.begin_surface(0, true);
    assert_eq!(wide.surface(), [0, 0, 320, 240]);
    assert!(Damage::prepare(&portrait, &mut wide, 3, false).is_none());
    assert!(Damage::prepare(&wide, &mut portrait, 3, false).is_none());
    let mut next = Frame::default();
    next.begin_surface(0, true);
    next.rect(319, 239, 1, 1, 0xff0000);
    let dirty = Damage::prepare(&wide, &mut next, 3, false).unwrap();
    let regions = dirty.areas().collect::<Vec<_>>();
    assert_eq!(regions.len(), 1);
    let [x, y, w, h] = regions[0];
    assert_eq!((x + w, y + h), (320, 240));
}
