//! Synchronous board snapshots. The C driver owns the I2C bus on the UI task.
use embedts_app::{sdk, Value};

fn angle(y: f64, x: f64) -> i32 {
    let tenths = sdk::atan2(y, x).to_degrees() * 10.;
    (tenths + if tenths < 0. { -0.5 } else { 0.5 }) as i32
}

fn decode(data: [i32; 10]) -> Value {
    let [flags, ax, ay, az, gz, mx, my, temp, rh, _] = data;
    let (x, y, z) = (ax as f64, ay as f64, az as f64);
    let norm = sdk::sqrt(x * x + y * y + z * z);
    // Gravity-relative angles in the accelerometer frame. At free fall there
    // is no gravity vector to orient the horizon.
    let valid = flags & 1 != 0 && norm > 819.;
    let mut result = Value::Object(Default::default());
    result["imu"] = valid.into();
    result["roll"] = angle(y, z).into();
    result["pitch"] = angle(-x, sdk::sqrt(y * y + z * z)).into();
    result["load"] = ((norm * 100. / 8192. + 0.5) as i32).into();
    result["yawRate"] = (gz / 64).into();
    result["mag"] = (flags & 2 != 0 && (mx != 0 || my != 0)).into();
    result["heading"] = (((angle(my as f64, mx as f64) + 3605) / 10) % 360).into();
    result["climate"] = (flags & 4 != 0).into();
    result["temp"] = ((temp * 1750 + 32767) / 65535 - 450).into();
    result["rh"] = ((rh * 100 + 32767) / 65535).into();
    result
}

#[cfg(target_os = "none")]
pub fn snapshot() -> Value {
    extern "C" {
        fn pfd_snapshot(data: *mut i32);
    }
    let mut raw = [0; 10];
    // SAFETY: only the UI task enters this synchronous call. The C function
    // writes at most ten i32 slots and retains no pointers.
    unsafe { pfd_snapshot(raw.as_mut_ptr()) };
    decode(raw)
}

// The host regression uses known vectors, including missing and inverted sensors.
#[cfg(not(target_os = "none"))]
pub fn snapshot() -> Value {
    use core::cell::Cell;
    thread_local! { static STEP: Cell<usize> = const { Cell::new(0) }; }
    let i = STEP.with(|s| s.replace(s.get() + 1));
    let mut data = [7, 0, 0, 8192, 128, 0, 900, 26214, 32768, 0];
    match i % 8 {
        0 => data = [0; 10],
        1 => (),
        2 => data[2] = -8192,
        3 => data[1] = 8192,
        4 => data[3] = -8192,
        5 => data[0] = 1,
        // Changing both climate readings crops the strip at x=148. The
        // adjacent dial line contributes an antialiased pixel at (148,258).
        6 => {
            data[7] = 65535;
            data[8] = 5731;
        }
        _ => {
            data[7] = 0;
            data[8] = 6252;
        }
    }
    decode(data)
}

#[test]
fn known_units_and_validity() {
    let a = decode([7, 0, 8192, 8192, -640, 0, -900, 26214, 32768, 0]);
    assert_eq!(a["roll"], 450);
    assert_eq!(a["pitch"], 0);
    assert_eq!(a["load"], 141);
    assert_eq!(a["yawRate"], -10);
    assert_eq!(a["heading"], 270);
    assert_eq!(a["temp"], 250);
    assert_eq!(a["rh"], 50);
    assert_eq!(decode([1, -8192, 0, 8192, 0, 0, 0, 0, 0, 0])["pitch"], 450);
    for f in [0, 7] {
        let a = decode([f, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(a["imu"], false);
        assert_eq!(a["mag"], false);
        assert_eq!(a["climate"], f == 7);
    }
}
