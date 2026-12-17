#![cfg(feature = "view")]

use embedts_device::damage::{Bounds, Damage, CAPACITY};

fn rect(x: i32, y: i32, end_x: i32, end_y: i32) -> Bounds {
    Bounds { x, y, end_x, end_y }
}

#[test]
fn overflow_and_chained_merges_keep_every_input_covered_once() {
    let mut damage = Damage::default();
    let changes = [
        rect(0, 0, 5, 5),
        rect(100, 0, 105, 5),
        rect(0, 100, 5, 105),
        rect(100, 100, 105, 105),
        rect(80, 100, 85, 105),
        rect(4, 4, 101, 101),
    ];
    for (index, &next) in changes.iter().enumerate() {
        damage.add(next);
        let windows = damage.regions();
        if index == 4 {
            assert_eq!(windows.len(), CAPACITY);
            assert!(windows.contains(&rect(80, 100, 105, 105)));
        }
        for (i, &a) in windows.iter().enumerate() {
            assert!(windows[..i].iter().all(|&b| a.intersect(b).is_none()));
        }
        for &input in &changes[..=index] {
            assert!(windows.iter().any(|&r| r.intersect(input) == Some(input)));
        }
    }
    assert_eq!(damage.regions(), [rect(0, 0, 105, 105)]);
}

#[test]
fn ignores_empty_bounds_and_handles_the_full_coordinate_range() {
    let mut damage = Damage::default();
    damage.add(rect(0, 0, 1, 0));
    damage.add(rect(1, 0, 0, 1));
    assert!(damage.regions().is_empty());
    let (lo, hi) = (i32::MIN, i32::MAX);
    let a = rect(lo, lo, lo + 1, lo + 1);
    let b = rect(hi - 1, hi - 1, hi, hi);
    damage.add(a);
    damage.add(b);
    assert_eq!(damage.regions(), [a, b]);
    let full = rect(lo, lo, hi, hi);
    damage.add(full);
    damage.add(a);
    assert_eq!(damage.regions(), [full]);
}
