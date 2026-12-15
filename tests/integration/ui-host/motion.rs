//! Run actual generated app code on a deterministic host. Times and gestures
//! below are test inputs; the physical board is the only performance oracle.
use super::{abi, ready, sdk};
use embedts_device::{Battery, Button, Command, Device, Motion, Service, Touch};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    unreachable_code,
    non_snake_case
)]
mod device {
    include!(concat!(env!("OUT_DIR"), "/device.rs"));
}
#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    unreachable_code,
    non_snake_case,
    while_true
)]
mod lab {
    include!(concat!(env!("OUT_DIR"), "/motion.rs"));
}

#[allow(
    dead_code,
    unused_parens,
    unused_variables,
    unused_imports,
    non_snake_case
)]
mod canvas {
    include!(concat!(env!("OUT_DIR"), "/canvas.rs"));
}

#[derive(Default)]
struct Host {
    app: bool,
    snapshot_trace: bool,
    frame: Cell<bool>,
    waves: Cell<usize>,
    segments: RefCell<Vec<[i32; 6]>>,
    draws: RefCell<Vec<[i32; 6]>>,
    closed: Cell<bool>,
    messages: RefCell<Vec<String>>,
    elapsed: Cell<u64>,
    seq: Cell<u32>,
    feedback: Cell<u32>,
    file: RefCell<Option<String>>,
    recording_reads: Cell<usize>,
    corrupt_write: bool,
}
impl Host {
    fn context(&self) -> sdk::Context<'_, Self> {
        sdk::Context {
            args: &Value::Null,
            host: self,
        }
    }
}
impl Device for Host {
    const SERVICES: &'static [Service] = &[
        Service::Touch,
        Service::Motion,
        Service::Button,
        Service::Tone,
        Service::Feedback,
        Service::Battery,
    ];
    fn button(&self, key: Button) -> Option<bool> {
        assert_eq!(key, Button::Primary);
        Some(false)
    }
    fn tone(&self, hz: u16, ms: u16) -> Option<bool> {
        assert_eq!((hz, ms), (440, 30));
        Some(true)
    }
    fn feedback(&self) -> Option<bool> {
        self.feedback.set(self.feedback.get() + 1);
        Some(true)
    }
    fn battery(&self) -> Option<Battery> {
        Some(Battery {
            valid: true,
            percent: 85,
            millivolts: 3850,
            milliamps: -25,
            charging: false,
        })
    }
    async fn touch(&self, timeout: u32) -> Option<Touch> {
        if !self.app {
            assert_eq!(timeout, 513);
        }
        Some(Touch {
            pressed: true,
            start: [-20, 0],
            ..Default::default()
        })
    }
    async fn motion(&self, timeout: u32) -> Option<Motion> {
        if !self.app {
            assert_eq!(timeout, 65537);
            return Some(Motion {
                touch: Touch {
                    end: [0, 77],
                    ..Default::default()
                },
                dropped: 4,
                pending: 7,
                sample_ms: Some(u32::MAX),
                gyro_dps: Some([0, -40, 0]),
                magnetic_ut: Some([-1.5, 0., 3.25]),
                heap_bytes: 512,
                peak_bytes: 1024,
                ..Default::default()
            });
        }
        let mut touch = Touch::default();
        let n = self.seq.get() + 1;
        if self.snapshot_trace {
            // Exercise the real packet and generated counters. Identical queue
            // pressure with and without a magnetic snapshot must stay distinct.
            if n > 1500 {
                return None;
            }
            self.seq.set(n);
            self.elapsed.set(u64::from(n) * 20);
            return Some(Motion {
                sequence: n,
                sample_ms: Some(n * 20),
                accel_mg: Some([0, 0, 1000]),
                gyro_dps: Some([0; 3]),
                pending: if matches!(n, 250 | 750) { 31 } else { 0 },
                magnetic_ut: (n != 750).then_some([0.; 3]),
                ..Default::default()
            });
        }
        if n > 255 {
            return None;
        }
        self.seq.set(n);
        self.elapsed.set(u64::from(n) * 20);
        // Cross-button drag ignored, then hold/resume, source, gain,
        // missing file, record, replay and export via real hit tests.
        for (when, x, y, end_x) in [
            (3, 80, 330, 200),
            (5, 80, 330, 80),
            (10, 80, 330, 80),
            (12, 80, 380, 80),
            (14, 200, 380, 200),
            (16, 320, 330, 320),
            (20, 200, 330, 200),
            // A partial overwrite and cancel must preserve the verified clip.
            (121, 200, 330, 200),
            (123, 200, 330, 200),
            (125, 320, 330, 320),
            (235, 320, 380, 320),
            // A second recording during export cannot change its snapshot.
            (236, 200, 330, 200),
            (242, 200, 330, 200),
        ] {
            if n >= when {
                touch.presses += 1;
                touch.releases += 1;
                touch.start = [x, y];
                touch.end = [end_x, y];
                touch.edge_ms = when * 20;
            }
        }
        Some(Motion {
            touch,
            sequence: n,
            sample_ms: Some(n * 20),
            accel_mg: Some([0, 0, 1000]),
            gyro_dps: Some([0; 3]),
            magnetic_ut: Some([0.; 3]),
            ..Default::default()
        })
    }
}
impl sdk::Host for Host {
    fn print(&self, text: &str) {
        self.messages.borrow_mut().push(text.to_owned());
    }
    fn now_ms(&self) -> u64 {
        self.elapsed.get()
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 480.,
            f_height: 480.,
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn close(&self) {
        assert!(!self.closed.replace(true));
    }
    fn begin(&self, _: u32) -> sdk::Result<()> {
        assert!(!self.frame.replace(true), "unpresented frame");
        Ok(())
    }
    fn draw(&self, d: abi::Draw) -> sdk::Result<()> {
        assert!(self.frame.get());
        if !self.app {
            self.draws.borrow_mut().push(d.coordinates);
        }
        if let Some(lines) = d.waveform_lines() {
            self.waves.set(self.waves.get() + 1);
            self.segments.borrow_mut().extend(lines);
        }
        if d.operation == 2 {
            assert!(d.coordinates[..4].iter().all(|v| (0..480).contains(v)));
        }
        Ok(())
    }
    fn text(&self, _: i32, _: i32, _: &str, _: i32, _: u32) -> sdk::Result<()> {
        assert!(self.frame.get());
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        assert!(self.frame.replace(false));
        Ok(true)
    }
    async fn sleep(&self, ms: u32) -> sdk::Result<()> {
        self.elapsed.set(self.elapsed.get() + u64::from(ms));
        Ok(())
    }
    async fn request_view(&self, _: &[u8]) -> sdk::Result<Vec<u8>> {
        panic!("input must not reach View")
    }
    async fn request_device(&self, command: Command) -> sdk::Result<sdk::device::Reply> {
        let (op, arg) = command.encode();
        let decoded = Command::decode(op, arg).unwrap();
        assert_eq!(decoded, command);
        let packet = embedts_device::dispatch(self, decoded)
            .await
            .ok_or("stop test")?;
        sdk::device::Reply::decode(command, packet.as_slice())
    }
    async fn request_json(&self, op: &str, args: &str) -> sdk::Result<Value> {
        // Check wire form too: numbers must use the same spelling as TS JSON.
        match op {
            "app.string_arg" => assert_eq!(args, r#"["title\"\\\n团子"]"#),
            "app.rgb_arg" => assert_eq!(args, r#"["color",255]"#),
            _ => {}
        }
        let args: Value = serde_json::from_str(args).unwrap();
        Ok(match op {
            "system.supports" => {
                json!(Self::SERVICES.iter().any(|svc| svc.name() == args[0]) && args[1] == 1)
            }
            "app.string_arg" => json!("probe"),
            "app.rgb_arg" => args[1].clone(),
            "storage.write_text" => {
                assert_eq!(args[0], "motion-v1.json");
                let persisted = if self.corrupt_write {
                    "[]"
                } else {
                    args[1].as_str().unwrap()
                };
                self.file.replace(Some(persisted.into()));
                Value::Null
            }
            "storage.read_text" => match args[0].as_str().unwrap() {
                "ok" => json!("[1,2,3]"),
                "bad" => json!("!"),
                "empty" => json!("[]"),
                "motion-v1.json" => {
                    self.recording_reads.set(self.recording_reads.get() + 1);
                    json!(self.file.borrow().as_ref().ok_or("missing")?)
                }
                _ => return Err("missing".into()),
            },
            _ => panic!("unexpected request {op}"),
        })
    }
}

#[test]
fn typed_packets_async_return_and_nested_recovery() {
    let h = Host::default();
    assert_eq!(ready(device::main(&h.context())).unwrap(), 66.);
    assert_eq!(
        *h.messages.borrow(),
        ["[-1.5,-40,512,1024,77]", "probe 255 85"]
    );
}
#[test]
fn input_lengths_and_reserved_flags_are_checked() {
    use sdk::device::Reply;
    for (motion, size) in [(Command::Touch(0), 32), (Command::Motion(0), 96)] {
        assert!(Reply::decode(motion, &vec![0; size - 1]).is_err());
        assert!(Reply::decode(motion, &vec![0; size + 1]).is_err());
        let mut data = vec![0; size];
        data[8] = 2;
        assert!(Reply::decode(motion, &data).is_err());
    }
    let mut data = [0; 96];
    data[48] = 8;
    assert!(Reply::decode(Command::Motion(0), &data).is_err());
}
#[test]
fn motion_lab_distinguishes_a_missing_snapshot_from_queue_loss_and_reports_recovery() {
    let h = Host {
        app: true,
        snapshot_trace: true,
        ..Default::default()
    };
    assert_eq!(ready(lab::main(&h.context())).unwrap_err(), "stop test");
    assert!(h.closed.get());
    let messages = h.messages.borrow();
    let mut imu = messages
        .iter()
        .filter(|line| line.starts_with("motion.imu "));
    for (samples, valid) in [(500, 500), (1000, 999), (1500, 1499)] {
        assert_eq!(
            imu.next().unwrap(),
            &format!(
                "motion.imu n={samples} drop=0 gaps=0 pending=31 a={samples} g={samples} m={valid}"
            ),
        );
    }
    assert!(imu.next().is_none());
}

#[test]
fn scripted_touch_runs_actual_motion_lab_and_closes_screen_on_error() {
    let h = Host {
        app: true,
        ..Default::default()
    };
    assert_eq!(ready(lab::main(&h.context())).unwrap_err(), "stop test");
    assert!(h.closed.get() && !h.frame.get());
    assert_eq!(h.feedback.get(), 12);
    // Initial miss + post-write readback. Replay and export use the snapshot.
    assert_eq!(h.recording_reads.get(), 2);
    assert!(h.waves.get() > 0);
    assert_eq!(h.waves.get() % 21, 0);
    assert_eq!(h.segments.borrow().len(), h.waves.get() * 9);
    let logs = h.messages.borrow();
    for event in [
        "state=NO RECORDING",
        "hold=true",
        "page=1",
        "gain=2",
        "motion.saved verified=true rows=100",
        "motion.replay complete",
        "motion.csv end",
    ] {
        assert!(logs.iter().any(|s| s.contains(event)), "missing {event}");
    }
    assert_eq!(
        logs.iter()
            .filter(|line| line.starts_with("motion.csv "))
            .count(),
        102
    );
    let data: Vec<i64> = serde_json::from_str(h.file.borrow().as_ref().unwrap()).unwrap();
    assert_eq!(data.len(), 1100);
    assert_eq!(data[0], 400);
    assert_eq!(data[1089], 2380);
    let exported: Vec<i64> = logs
        .iter()
        .filter_map(|s| s.strip_prefix("motion.csv "))
        .skip(1)
        .take(100)
        .flat_map(|row| row.split(',').map(|s| s.parse::<i64>().unwrap()))
        .collect();
    assert_eq!(exported, data);
}

#[test]
fn mismatched_readback_does_not_publish_unverified_samples() {
    let h = Host {
        app: true,
        corrupt_write: true,
        ..Default::default()
    };
    assert_eq!(ready(lab::main(&h.context())).unwrap_err(), "stop test");
    let logs = h.messages.borrow();
    assert!(
        logs.iter()
            .any(|s| s == "motion.saved verified=false rows=100")
    );
    assert!(
        !logs
            .iter()
            .any(|s| s.starts_with("motion.csv ") || s == "motion.replay complete")
    );
    // Neither replay nor export is allowed to reuse the failed recording.
    assert_eq!(h.recording_reads.get(), 4);
}
#[test]
fn sdk_source_components_share_bounds_and_clip_coordinates() {
    let h = Host::default();
    assert_eq!(ready(canvas::main(&h.context())).unwrap(), 50.);
    assert_eq!(
        *h.draws.borrow(),
        [
            [51, 10, 50, 21, 0, 0],
            [51, 10, 50, 21, 0, 0],
            [51, 30, 75, 20, 0, 0],
            [75, 20, 100, 10, 0, 0],
        ]
    );
}

#[test]
fn invalid_output_arguments_never_reach_hardware_and_invalid_replies_fail() {
    let host = Host::default();
    let context = host.context();
    for key in [-1., 1.5, 4., 61.] {
        assert!(ready(sdk::device::button(&context, key)).is_err());
    }
    for n in [-1., 2.5, 65536., f64::NAN] {
        assert!(ready(sdk::device::tone(&context, n, 30.)).is_err());
        assert!(ready(sdk::device::tone(&context, 440., n)).is_err());
    }
    use sdk::device::Reply;
    assert!(Reply::decode(Command::Feedback, &2u32.to_le_bytes()).is_err());
    assert!(Reply::decode(Command::Battery, &[0; 19]).is_err());
    let mut battery = [0; 20];
    battery[0] = 1;
    battery[4] = 101;
    assert!(Reply::decode(Command::Battery, &battery).is_err());
    battery[4] = 0;
    battery[16] = 2;
    assert!(Reply::decode(Command::Battery, &battery).is_err());
}

#[test]
fn waveform_matches_each_scalar_line_including_wrap_clipping_and_tail() {
    let h = Host::default();
    let sdk = h.context();
    let s = sdk.open().unwrap();
    s.begin(0.).unwrap();
    for n in [2, 9, 10, 11, 18, 19, 20, 64, 65] {
        let points: Vec<f64> = (0..n).map(|i| (i as f64 - 3.25) * 11.3).collect();
        let cursor = n - 2;
        let ys: Vec<i32> = (0..n)
            .map(|i| 3 - (points[(i + cursor) % n] * 1.7).clamp(-68., 68.).floor() as i32)
            .collect();
        let mut expected = vec![];
        for i in 1..n {
            let x = 25 - 5 * i as i32;
            expected.push([x + 5, ys[i - 1], x, ys[i], 0, 0]);
        }
        s.waveform(
            25.,
            3.,
            -5.,
            68.,
            sdk::Array::from_vec(points),
            cursor as f64,
            1.7,
            0.,
        )
        .unwrap();
        assert_eq!(h.segments.take(), expected);
        assert_eq!(h.waves.take(), (n - 1).div_ceil(9));
    }
    for samples in [vec![], vec![1.], vec![0., f64::NAN], vec![0.; 4097]] {
        assert!(
            s.waveform(0., 0., 1., 10., sdk::Array::from_vec(samples), 0., 1., 0.)
                .is_err()
        );
    }
    assert_eq!(h.waves.get(), 0);
}
