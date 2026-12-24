use crate::paint::Frame;
use alloc::format;
use libm::{cos, round, sin};
const WHITE: u32 = 0xf4f8ff;
const GREEN: u32 = 0x22e088;
const GOLD: u32 = 0xf8cc00;
const BLUE: u32 = 0x30c8f8;
const RED: u32 = 0xf84848;
const MUTED: u32 = 0x91aaca;
const BG: u32 = 0x080e17;
const CARD: u32 = 0x111f31;
const INK: u32 = 0x04080d;
fn n(x: f64) -> i32 {
    round(x) as i32
}
fn angle(x: i32) -> alloc::string::String {
    format!(
        "{}{}.{}°",
        if x < 0 { "-" } else { "+" },
        x.abs() / 10,
        x.abs() % 10
    )
}
type Point = (i32, i32);
const MARKS: [i32; 11] = [-60, -45, -30, -20, -10, 0, 10, 20, 30, 45, 60];

fn polar(deg: f64, r: f64) -> Point {
    let a = deg * core::f64::consts::PI / 180.;
    (120 + n(r * sin(a)), 104 - n(r * cos(a)))
}
fn bank_point(i: usize) -> Point {
    polar((i as i32 - 12) as f64 * 5., 66.)
}
fn mark(i: usize) -> Point {
    let j = MARKS[i];
    polar(j as f64, if j % 30 == 0 { 59. } else { 62. })
}
fn dial_point(i: usize) -> Point {
    let a = (135. + 270. * i as f64 / 32.) * core::f64::consts::PI / 180.;
    (141 + n(15. * cos(a)), 270 + n(15. * sin(a)))
}

/// Immutable geometry shared across frames. Only angles fixed by the design
/// are cached. The bank indicator and slip still track the current roll.
pub struct Geometry {
    arc: [Point; 25],
    marks: [Point; 11],
    dial: [Point; 33],
}
impl Default for Geometry {
    fn default() -> Self {
        Self {
            arc: core::array::from_fn(bank_point),
            marks: core::array::from_fn(mark),
            dial: core::array::from_fn(dial_point),
        }
    }
}

pub fn render(f: &mut Frame, k: i32, i: i32, cache: Option<&Geometry>) {
    let t = i as f64 / 10.;
    let (roll, pitch, hdg, ias, alt, vsi, slip, thr, bat, g) = match k {
        1 => (
            58. * sin(t * 2.2),
            29. * cos(t * 1.8),
            n(t * 36.) % 360,
            n(86. + 32. * sin(t * 1.4)),
            n(220. + 65. * sin(t)),
            n(74. * cos(t)),
            n(5.76 * sin(t * 3.)),
            n(56. + 38. * sin(t * 1.3)),
            86,
            110 + n(210. * sin(t * 2.2).abs()),
        ),
        2 => (
            48. + 4.5 * sin(3. * t),
            32. + 3. * cos(2.4 * t),
            274,
            n(18. + 2. * sin(t * 2.)),
            148,
            -42,
            0,
            72,
            14,
            260,
        ),
        4 => (
            0.,
            0.,
            274,
            62 + (i / 12) % 3,
            150 + (i / 12) % 2,
            0,
            0,
            72,
            86,
            100,
        ),
        _ => (
            18. * sin(t * 0.85),
            2. + 7. * sin(t * 0.55),
            n(270. + t * 6.) % 360,
            n(64. + 5. * sin(t * 0.4)),
            n(148. + 18. * sin(t * 0.25)),
            n(28. * cos(t * 0.25)),
            n(2. * sin(t * 1.1)),
            72,
            86,
            100 + n(22. * sin(t * 0.85).abs()),
        ),
    };
    let vec = k == 3;
    let warn = roll.abs() >= 45. || pitch.abs() >= 28. || bat <= 20;
    let a = roll * core::f64::consts::PI / 180.;
    let (sn, cs) = (sin(a), cos(a));
    let point = |x: f64, y: f64| {
        let v = y + pitch * 2.45;
        (120 + n(x * cs + v * sn), 114 + n(v * cs - x * sn))
    };
    let lc = if vec { GREEN } else { WHITE };
    f.rect(42, 28, 156, 172, if vec { 0x05090e } else { 0x146cc4 });
    let (x, y) = point(-360., 0.);
    let (u, v) = point(360., 0.);
    let (q, b) = point(0., 420.);
    if !vec {
        f.tri([x, y, u, v, q, b], 0x854c1e);
    }
    f.line(x, y, u, v, lc);
    f.line(x, y + 1, u, v + 1, lc);
    for d in -6i32..=6 {
        if d == 0 {
            continue;
        }
        let major = d % 2 == 0;
        let half = if major { 24 } else { 11 };
        let ly = -12.25 * d as f64;
        let (x, y) = point(-half as f64, ly);
        let (u, v) = point(half as f64, ly);
        if y.min(v) < 55 || y.max(v) > 171 {
            continue;
        }
        if d > 0 {
            f.line(x, y, u, v, lc)
        } else {
            for j in (-half..half).step_by(7) {
                let (a, b) = point(j as f64, ly);
                let (e, g) = point((j + 4).min(half) as f64, ly);
                f.line(a, b, e, g, lc);
            }
        }
        if major {
            for j in [-half, half] {
                let (a, b) = point(j as f64, ly);
                let (e, g) = point(j as f64, ly + 4.5 * d.signum() as f64);
                f.line(a, b, e, g, lc);
            }
            let (tx, ty) = point(34., ly);
            f.text(tx - 6, ty - 6, 10, lc, &format!("{}", d.abs() * 5));
        }
    }
    let arc = |index: usize| cache.map_or_else(|| bank_point(index), |c| c.arc[index]);
    for j in 0..24 {
        let (x, y) = arc(j);
        let (u, v) = arc(j + 1);
        f.line(x, y, u, v, if vec { 0x1a5a3a } else { 0x94c6ed })
    }
    for (index, j) in MARKS.into_iter().enumerate() {
        let (x, y) = arc(((j + 60) / 5) as usize);
        let (u, v) = cache.map_or_else(|| mark(index), |c| c.marks[index]);
        f.line(
            x,
            y,
            u,
            v,
            if j == 0 {
                GOLD
            } else if j.abs() >= 45 {
                RED
            } else {
                lc
            },
        );
    }
    let (bx, by) = polar(roll, 57.);
    let bank = |x: i32, y: i32| {
        (
            bx + n(x as f64 * cs - y as f64 * sn),
            by + n(x as f64 * sn + y as f64 * cs),
        )
    };
    let (x, y) = bank(0, -5);
    let (u, v) = bank(-5, 3);
    let (q, b) = bank(5, 3);
    f.tri([x, y, u, v, q, b], GOLD);
    for j in 5..8 {
        let (x, y) = bank(slip - 5, j);
        let (u, v) = bank(slip + 5, j);
        f.line(x, y, u, v, WHITE);
    }
    for (b, c) in [(1, INK), (0, GOLD)] {
        for x in [86, 131] {
            f.rect(x - b, 113 - b, 23 + 2 * b, 3 + 2 * b, c)
        }
        for x in [106, 131] {
            f.rect(x - b, 113 - b, 3 + 2 * b, 8 + 2 * b, c)
        }
        f.rect(117 - b, 111 - b, 6 + 2 * b, 6 + 2 * b, c);
    }
    if warn && i % 16 < 11 {
        let dir = if pitch >= 0. { 1 } else { -1 };
        for j in [0, 1, 2, 7, 8, 9] {
            let y = 114 + (j - 52) * dir;
            f.line(108, y, 120, y + dir * 10, RED);
            f.line(120, y + dir * 10, 132, y, RED);
        }
    }
    for right in [false, true] {
        let (x, val, step) = if right { (198, alt, 10) } else { (0, ias, 5) };
        f.rect(x, 28, 42, 172, 0x0c1624);
        f.text(x + 3, 33, 10, BLUE, if right { "ALT" } else { "IAS" });
        f.text(x + 27, 33, 10, MUTED, if right { "M" } else { "KT" });
        for j in -6..=6 {
            let num = (val / step + j) * step;
            let y = 114 - n((num - val) as f64 * 11.5 / step as f64);
            if num < 0 || !(55..=173).contains(&y) {
                continue;
            }
            let major = num % (step * 2) == 0;
            let w = if major { 9 } else { 5 };
            f.rect(
                if right { x + 1 } else { x + 41 - w },
                y,
                w,
                1,
                if major { 0xc8daf0 } else { 0x4a627d },
            );
            if major && (y - 114).abs() > 16 {
                f.text(
                    x + if right {
                        11
                    } else if num >= 100 {
                        9
                    } else {
                        15
                    },
                    y - 6,
                    10,
                    MUTED,
                    &format!("{num}"),
                )
            }
        }
        let col = if val < 25 { RED } else { WHITE };
        f.card(x + 1, 100, 40, 28, 4, col);
        f.card(x + 2, 101, 38, 26, 3, INK);
        f.text(
            x + if val >= 100 { 5 } else { 10 },
            103,
            18,
            col,
            &format!("{val}"),
        );
        if right {
            let h = n(vsi.abs() as f64 * 0.52);
            let c = if vsi >= 0 { GREEN } else { GOLD };
            f.rect(235, 61, 4, 106, 0x24354a);
            f.rect(235, if vsi >= 0 { 114 - h } else { 114 }, 4, h, c);
            f.text(
                205,
                181,
                12,
                c,
                &format!(
                    "{}{}.{}",
                    if vsi >= 0 { "+" } else { "-" },
                    vsi.abs() / 10,
                    vsi.abs() % 10
                ),
            );
        } else {
            f.text(4, 182, 10, MUTED, &format!("GS {}", ias - 3))
        }
    }
    f.rect(0, 0, 240, 28, BG);
    let (pill, pc) = if warn {
        ("WARN", RED)
    } else if k == 1 {
        ("ACRO", GOLD)
    } else if k == 4 {
        ("HOLD", BLUE)
    } else {
        ("STAB", GREEN)
    };
    f.card(4, 5, 44, 18, 4, pc);
    f.text(9, 8, 10, if warn { WHITE } else { INK }, pill);
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let idx = n(hdg as f64 / 45.) as usize;
    f.text(65, 8, 10, MUTED, dirs[(idx + 7) % 8]);
    f.text(148, 8, 10, MUTED, dirs[(idx + 1) % 8]);
    f.card(85, 2, 56, 24, 5, 0x183047);
    f.text(95, 4, 16, BLUE, &format!("{hdg:03}°"));
    let bc = if bat <= 20 { RED } else { GREEN };
    f.card(173, 11, 6, 6, 3, GREEN);
    f.text(184, 8, 10, bc, &format!("{bat}%"));
    f.rect(214, 10, 22, 8, 0x26384c);
    f.rect(215, 11, bat / 5, 6, bc);
    f.rect(0, 200, 240, 94, BG);
    let volts = 102 + n(bat as f64 * 0.24);
    if k == 1 {
        f.card(5, 205, 230, 84, 6, CARD);
        f.text(12, 211, 10, MUTED, "ATTITUDE TRACE");
        f.text(135, 211, 10, BLUE, "ROLL");
        f.text(184, 211, 10, GOLD, "PITCH");
        for y in [239, 256, 273] {
            f.rect(12, y, 216, 1, 0x263850)
        }
        for j in 0..31 {
            let p = |j: i32| {
                let m = i / 2 * 2 - (31 - j) * 2;
                let t = m as f64 / 10.;
                if m < 0 {
                    (256, 256)
                } else {
                    (
                        256 - n(58. * sin(t * 2.2) * 24. / 75.),
                        256 - n(29. * cos(t * 1.8) * 24. / 45.),
                    )
                }
            };
            let (a, b) = p(j);
            let (c, d) = p(j + 1);
            f.line(12 + j * 7, a, 19 + j * 7, c, BLUE);
            f.line(12 + j * 7, b, 19 + j * 7, d, GOLD);
        }
    } else {
        let vals = [
            angle(n(roll * 10.)),
            angle(n(pitch * 10.)),
            format!("{}.{:02}G", g / 100, g % 100),
            format!("{thr}%"),
            format!("{}.{}V", volts / 10, volts % 10),
            "14 SAT".into(),
        ];
        for j in 0..if k == 2 { 6 } else { 3 } {
            let x = 4 + (j as i32 % 3) * 78;
            let y = 204 + (j as i32 / 3) * 44;
            f.card(x, y, 74, 40, 5, CARD);
            f.text(
                x + 6,
                y + 4,
                10,
                MUTED,
                ["ROLL", "PITCH", "G-LOAD", "THR", "BATTERY", "GPS / RF"][j],
            );
            f.text(
                x + 6,
                y + 17,
                16,
                [
                    WHITE,
                    WHITE,
                    if g > 220 { GOLD } else { BLUE },
                    GOLD,
                    bc,
                    GREEN,
                ][j],
                &vals[j],
            );
        }
        if k != 2 {
            f.card(4, 248, 112, 42, 5, CARD);
            f.card(120, 248, 114, 42, 5, CARD);
            for (y, key, val, c) in [(251, "THR", thr, GOLD), (270, "BAT", bat, bc)] {
                f.text(10, y, 10, MUTED, key);
                f.text(
                    76,
                    y,
                    10,
                    c,
                    &if y == 251 {
                        format!("{val}%")
                    } else {
                        format!("{}.{}V", volts / 10, volts % 10)
                    },
                );
                f.rect(10, y + 13, 99, 3, 0x293e56);
                f.rect(10, y + 13, val, 3, c);
            }
            for j in 0..32 {
                let p = |i: usize| cache.map_or_else(|| dial_point(i), |c| c.dial[i]);
                let (x, y) = p(j);
                let (u, v) = p(j + 1);
                f.line(
                    x,
                    y,
                    u,
                    v,
                    if (j as i32) * 100 < 32 * thr {
                        BLUE
                    } else {
                        0x31465b
                    },
                )
            }
            f.text(134, 264, 10, WHITE, &format!("{thr}"));
            for (y, c, t) in [
                (252, GREEN, "GPS 14"),
                (264, BLUE, "IMU OK"),
                (276, bc, "RF -62"),
            ] {
                f.card(165, y + 3, 6, 6, 3, c);
                f.text(177, y, 10, WHITE, t);
            }
        }
    }
    f.rect(0, 294, 240, 26, INK);
    f.text(6, 301, 10, GREEN, "GPS 14 SAT");
    f.text(83, 301, 10, BLUE, "LINK 98%");
    f.text(
        148,
        301,
        10,
        MUTED,
        &format!("{}.{}V", volts / 10, volts % 10),
    );
    f.text(201, 301, 10, GOLD, "03:42");
}
