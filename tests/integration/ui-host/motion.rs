//! Run actual generated app code on a deterministic host. Times and gestures
//! below are test inputs; the physical board is the only performance oracle.
use super::{abi, ready, sdk};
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
    frame: Cell<bool>,
    draws: RefCell<Vec<[i32; 6]>>,
    closed: Cell<bool>,
    messages: RefCell<Vec<String>>,
    elapsed: Cell<u64>,
    seq: Cell<u32>,
    feedback: Cell<u32>,
    file: RefCell<Option<String>>,
}
impl Host {
    fn context(&self) -> sdk::Context<'_, Self> {
        sdk::Context {
            args: &Value::Null,
            host: self,
        }
    }
    fn packet(&self, motion: bool, timeout: u32) -> sdk::Result<Vec<u8>> {
        let mut words = [0u32; 24];
        if !self.app {
            assert_eq!(timeout, if motion { 65537 } else { 513 });
            words[2] = 1;
            words[3] = (-20i32) as u32;
            words[6] = 77;
            words[9..13].copy_from_slice(&[4, 7, u32::MAX, 0x16]);
            words[17] = (-40i32) as u32;
            words[19] = (-1.5f32).to_bits();
            words[21] = 3.25f32.to_bits();
            words[22..].copy_from_slice(&[512, 1024]);
        } else if motion {
            let n = self.seq.get() + 1;
            if n > 255 {
                return Err("stop test".into());
            }
            self.seq.set(n);
            self.elapsed.set(u64::from(n) * 20);
            words[8] = n;
            words[11] = n * 20;
            words[12] = 0x17;
            words[15] = 1000;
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
                (125, 320, 330, 320),
                (235, 320, 380, 320),
            ] {
                if n >= when {
                    words[0] += 1;
                    words[1] += 1;
                    words[3..8].copy_from_slice(&[x, y, end_x, y, when * 20]);
                }
            }
        }
        Ok(words[..if motion { 24 } else { 8 }]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect())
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
    async fn request_input(&self, motion: bool, timeout: u32) -> sdk::Result<sdk::device::Input> {
        sdk::device::Input::decode(motion, &self.packet(motion, timeout)?)
    }
    async fn request_json(&self, op: &str, args: &str) -> sdk::Result<Value> {
        // Check wire form too: numbers must use the same spelling as TS JSON.
        match op {
            "audio.tone" => assert_eq!(args, "[440,30]"),
            "hardware.button" => assert_eq!(args, "[7]"),
            "app.string_arg" => assert_eq!(args, r#"["title\"\\\n团子"]"#),
            "app.rgb_arg" => assert_eq!(args, r#"["color",255]"#),
            "hardware.snapshot" | "hardware.feedback" => assert_eq!(args, "[]"),
            _ => {}
        }
        let args: Value = serde_json::from_str(args).unwrap();
        Ok(match op {
            "system.supports" if self.app => {
                assert_eq!(args[0], "hardware.feedback");
                json!(true)
            }
            "system.supports" => json!(false),
            "hardware.feedback" => {
                self.feedback.set(self.feedback.get() + 1);
                json!(true)
            }
            "hardware.button" => json!(false),
            "hardware.snapshot" => {
                json!({"available":7,"valid":35,"accel":[1,2,3],"gyro":[0,0,0],"magnetic":[1.5,0,1],"temperature":0,"sensor_time":0,"imu_status":0,"magnet_status":0,"magnet_state":0,"voltage_mv":3850,"current_ma":-25,"soc":85,"charging":0,"button_pins":[7,8],"button_pressed":[0,0]})
            }
            "app.string_arg" => json!("probe"),
            "app.rgb_arg" => args[1].clone(),
            "audio.tone" => json!(true),
            "storage.write_text" => {
                assert_eq!(args[0], "motion-v1.json");
                self.file.replace(Some(args[1].as_str().unwrap().into()));
                Value::Null
            }
            "storage.read_text" => match args[0].as_str().unwrap() {
                "ok" => json!("[1,2,3]"),
                "bad" => json!("!"),
                "empty" => json!("[]"),
                "motion-v1.json" if self.file.borrow().is_some() => json!(*self.file.borrow()),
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
    use sdk::device::Input;
    for (motion, size) in [(false, 32), (true, 96)] {
        assert!(Input::decode(motion, &vec![0; size - 1]).is_err());
        assert!(Input::decode(motion, &vec![0; size + 1]).is_err());
        let mut data = vec![0; size];
        data[8] = 2;
        assert!(Input::decode(motion, &data).is_err());
    }
    let mut data = [0; 96];
    data[48] = 8;
    assert!(Input::decode(true, &data).is_err());
}
#[test]
fn scripted_touch_runs_actual_motion_lab_and_closes_screen_on_error() {
    let h = Host {
        app: true,
        ..Default::default()
    };
    assert_eq!(ready(lab::main(&h.context())).unwrap_err(), "stop test");
    assert!(h.closed.get() && !h.frame.get());
    assert_eq!(h.feedback.get(), 8);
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
