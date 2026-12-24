//! Benchmarks run before the steady TSX loop only in the replay export.
pub(crate) const N: usize = 48;
pub(crate) const TSX: i32 = 3;
pub(crate) const LAST: i32 = 6;
pub(crate) const LIVE: i32 = 3 * (LAST + 1);
// Replay identical scenes forward and backward after the checked pass.
pub(crate) fn mode(pass: i32) -> i32 {
    match pass {
        0..=6 => pass,
        7..=13 => pass - 7,
        14..=20 => 20 - pass,
        _ => LAST,
    }
}
#[cfg(test)]
#[test]
fn replay_modes_and_return_to_tsx() {
    assert_eq!(
        (0..7).map(mode).collect::<Vec<_>>(),
        (0..7).collect::<Vec<_>>()
    );
    assert_eq!(
        (7..14).map(mode).collect::<Vec<_>>(),
        (0..7).collect::<Vec<_>>()
    );
    assert_eq!(
        (14..LIVE).map(mode).collect::<Vec<_>>(),
        (0..7).rev().collect::<Vec<_>>()
    );
    assert_eq!((mode(LIVE), mode(LIVE + 1)), (LAST, LAST));
}
