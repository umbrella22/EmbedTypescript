//! Compiled into a temporary native executable. The host, not the inspector,
//! drives every poll, signal evaluation, service and pixel update.
#![allow(dead_code, unused_imports, async_fn_in_trait)]
extern crate alloc;
mod abi;
#[allow(unused_parens, unused_variables, non_snake_case)]
mod app;
mod device_wire;
mod number;
mod pipe;
mod sdk;
mod surface;
mod view_wire;

use device_wire::Command;
use sdk::Result;
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
    time::Instant,
};
use surface::Surface;
use view_wire::Request;

async fn suspend() {
    let mut first = true;
    std::future::poll_fn(|_| {
        if std::mem::take(&mut first) {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await
}

struct Fixture {
    args: Value,
    view: VecDeque<[u32; 3]>,
    motion: VecDeque<[i32; 7]>,
    battery: Option<u8>,
}
impl Fixture {
    fn parse(text: &str) -> Result<Self> {
        let mut data: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let obj = data.as_object_mut().ok_or("expected a JSON object")?;
        let args = obj.remove("args").unwrap_or(json!({}));
        let events: Vec<[u32; 3]> = serde_json::from_value(obj.remove("view").unwrap_or(json!([])))
            .map_err(|_| "expected view: [[poll,index,value], ...]")?;
        let samples: Vec<[i32; 7]> =
            serde_json::from_value(obj.remove("motion").unwrap_or(json!([])))
                .map_err(|_| "expected motion: [[ms,ax,ay,az,gx,gy,gz], ...]")?;
        let battery: Option<u8> =
            serde_json::from_value(obj.remove("battery").unwrap_or(Value::Null))
                .map_err(|_| "expected battery percentage")?;
        if !obj.is_empty()
            || !args.is_object()
            || battery.is_some_and(|p| p > 100)
            || !events.is_sorted_by_key(|e| e[0])
            || events.iter().any(|e| e[1] >= 32 || e[2] > 100)
            || !samples.is_sorted_by_key(|e| e[0])
            || samples.iter().any(|e| e[0] < 0)
        {
            return Err("invalid fixture: check keys, ranges and event order".into());
        }
        Ok(Self {
            args,
            view: events.into(),
            motion: samples.into(),
            battery,
        })
    }
}
fn call(tag: u8, bytes: &[u8]) -> Result<Vec<u8>> {
    pipe::write(std::io::stdout().lock(), tag, bytes).map_err(|e| e.to_string())?;
    match pipe::read(std::io::stdin().lock()).map_err(|e| e.to_string())? {
        (pipe::OK, bytes) => Ok(bytes),
        (_, error) => Err(String::from_utf8_lossy(&error).into_owned()),
    }
}

fn canvas(list: &view_wire::Canvas) -> Value {
    let rects: Vec<_> = list
        .rects
        .iter()
        .map(|r| json!([r.x, r.y, r.width, r.height, r.rgb565]))
        .collect();
    json!({ "clear": list.clear, "rects": rects })
}

struct Desktop {
    live: bool,
    mounted: Cell<bool>,
    size: [u16; 2],
    clock: Cell<u64>,
    surface: RefCell<Option<Surface>>,
    drawing: Cell<bool>,
    first: Cell<bool>,
    widgets: RefCell<Option<Vec<Value>>>,
    fixture: RefCell<Fixture>,
    polls: Cell<u32>,
    sequence: Cell<u32>,
    frame: Cell<Option<Value>>,
    logs: RefCell<Vec<String>>,
}
impl Desktop {
    fn publish(&self, frame: Value) {
        self.frame.set(Some(frame));
    }
    fn view(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        let mut state = self.widgets.borrow_mut();
        let request = Request::decode(bytes)?;
        let mut reply = Vec::new();
        let kind = match request {
            Request::Mount(nodes) => {
                if state.is_some() || self.surface.borrow().is_some() {
                    return Err("screen already leased".into());
                }
                let widgets = nodes.into_iter().map(|n| {
                    let a = n.appearance;
                    json!({
                        "kind": format!("{:?}",a.kind), "position":n.position, "size":n.size,
                        "text":n.text, "value":n.value, "color":a.style.color,
                        "accent":a.style.accent, "font":a.style.font, "radius":a.style.radius,
                        "image":a.image, "canvas": n.canvas.as_deref().map(canvas)
                    })
                });
                *state = Some(widgets.collect());
                "mount"
            }
            Request::Render(edits) => {
                let nodes = state.as_mut().ok_or("view not mounted")?;
                for e in &edits {
                    let node = nodes.get(usize::from(e.index)).ok_or("bad widget index")?;
                    if node["kind"] == "Canvas" {
                        view_wire::Canvas::bounds(e.position, e.size)?;
                        if e.text.is_some() || e.value.is_some() {
                            return Err("invalid canvas edit".into());
                        }
                    } else if e.canvas.is_some() {
                        return Err("expected canvas target".into());
                    }
                }
                for e in edits {
                    let node = nodes
                        .get_mut(usize::from(e.index))
                        .ok_or("bad widget index")?;
                    if let Some(c) = e.canvas {
                        node["canvas"] = canvas(&c);
                    }
                    if let Some(p) = e.position {
                        node["position"] = json!(p);
                    }
                    if let Some(s) = e.size {
                        node["size"] = json!(s);
                    }
                    if let Some(t) = e.text {
                        node["text"] = json!(t);
                    }
                    if let Some(v) = e.value {
                        node["value"] = json!(v);
                    }
                }
                "render"
            }
            Request::Unmount => {
                state.take().ok_or("view not mounted")?;
                "unmount"
            }
            Request::PollActions | Request::PollValues => {
                let nodes = state.as_mut().ok_or("view not mounted")?;
                let poll = self.polls.get();
                self.polls.set(poll + 1);
                let mut fixture = self.fixture.borrow_mut();
                while let Some([_, index, value]) = fixture.view.pop_front_if(|e| e[0] == poll) {
                    let node = nodes
                        .get_mut(index as usize)
                        .ok_or("fixture points outside mounted view")?;
                    match node["kind"].as_str() {
                        Some("Button") if value == 0 => (),
                        Some("Switch") if value <= 1 => (),
                        Some("Slider") if value <= 100 => (),
                        _ => {
                            return Err(
                                "view fixture targets an inert widget or invalid value".into()
                            );
                        }
                    }
                    node["value"] = json!(value);
                    reply.push(index as u8);
                    if matches!(request, Request::PollValues) {
                        reply.push(value as u8);
                    }
                }
                if reply.is_empty() {
                    return Ok(reply);
                }
                "input"
            }
        };
        self.publish(json!({"kind":kind,"nodes":*state}));
        Ok(reply)
    }
}
impl sdk::Host for Desktop {
    fn print(&self, text: &str) {
        if self.live {
            let line: String = text.chars().take(512).collect();
            let _ = call(pipe::LOG, line.as_bytes());
            return;
        }
        let mut lines = self.logs.borrow_mut();
        if lines.len() < 512 {
            lines.push(text.chars().take(512).collect());
        }
    }
    fn now_ms(&self) -> u64 {
        self.clock.get()
    }
    async fn sleep(&self, ms: u32) -> Result<()> {
        self.clock.set(self.clock.get() + u64::from(ms));
        suspend().await;
        Ok(())
    }
    fn local_supports(&self, op: &str, v: u16) -> Option<bool> {
        Some(
            v == 1
                && match op {
                    "view" | "view.canvas" | "view.controls" | "view.unmount"
                    | "view.widgets32" | "display" => true,
                    "sensor.motion" => {
                        self.sequence.get() != 0 || !self.fixture.borrow().motion.is_empty()
                    }
                    "power.battery" => self.fixture.borrow().battery.is_some(),
                    _ => false,
                },
        )
    }
    async fn request_device(&self, cmd: Command) -> Result<sdk::device::Reply> {
        let mut words = [0u32; 24];
        match cmd {
            Command::Battery => {
                words[1] = self
                    .fixture
                    .borrow()
                    .battery
                    .ok_or("dev needs a battery fixture")?
                    .into();
                words[0] = 1;
            }
            Command::Motion(timeout) => {
                if self.sequence.get() == 0 && self.fixture.borrow().motion.is_empty() {
                    return Err("dev needs a motion fixture".into());
                }
                let deadline = self.clock.get() + u64::from(timeout);
                let sample = self
                    .fixture
                    .borrow_mut()
                    .motion
                    .pop_front_if(|s| s[0] as u64 <= deadline);
                if let Some([ms, ax, ay, az, gx, gy, gz]) = sample {
                    self.clock.set(self.clock.get().max(ms as u64));
                    self.sequence.set(self.sequence.get() + 1);
                    words[11] = ms as u32;
                    words[12] = 7;
                    words[13..19].copy_from_slice(&[ax, ay, az, gx, gy, gz].map(|v| v as u32));
                } else {
                    self.clock.set(deadline);
                }
                words[8] = self.sequence.get();
            }
            _ => return Err(format!("unsupported preview device request {cmd:?}")),
        }
        let mut bytes = [0; 96];
        for (dst, w) in bytes.chunks_exact_mut(4).zip(words) {
            dst.copy_from_slice(&w.to_le_bytes());
        }
        suspend().await;
        sdk::device::Reply::decode(cmd, &bytes[..cmd.reply_bytes()])
    }
    async fn request_view(&self, b: &[u8]) -> Result<Vec<u8>> {
        let result = if self.live {
            if self.surface.borrow().is_some() {
                return Err("screen already leased".into());
            }
            let reply = call(pipe::VIEW, b)?;
            match b.first() {
                Some(&view_wire::MOUNT) => self.mounted.set(true),
                Some(&view_wire::UNMOUNT) => self.mounted.set(false),
                _ => (),
            }
            reply
        } else {
            self.view(b)?
        };
        suspend().await;
        Ok(result)
    }
    fn open(&self) -> Result<sdk::Info> {
        if self.mounted.get() || self.widgets.borrow().is_some() || self.surface.borrow().is_some()
        {
            return Err("screen already leased".into());
        }
        let [w, h] = self.size;
        *self.surface.borrow_mut() = Some(Surface::new(w, h));
        self.first.set(true);
        Ok(sdk::Info {
            f_width: w.into(),
            f_height: h.into(),
            f_bpp: 16.,
            f_framebuffer_count: 1.,
        })
    }
    fn close(&self) {
        self.surface.take();
        self.drawing.set(false);
    }
    fn begin(&self, c: u32) -> Result<()> {
        let mut state = self.surface.borrow_mut();
        let surface = state.as_mut().ok_or("closed surface")?;
        if self.drawing.replace(true) {
            return Err("frame already open".into());
        }
        surface.begin(c);
        Ok(())
    }
    fn draw(&self, d: sdk::Draw) -> Result<()> {
        if !self.drawing.get() {
            return Err("draw outside frame".into());
        }
        if d.operation != 0 {
            return Err(format!(
                "dev supports filled rectangles, not draw opcode {}",
                d.operation
            ));
        }
        self.surface
            .borrow_mut()
            .as_mut()
            .ok_or("closed surface")?
            .fill(d.coordinates[..4].try_into().unwrap(), d.color);
        Ok(())
    }
    fn text(&self, _: i32, _: i32, _: &str, _: i32, _: u32) -> Result<()> {
        Err("Canvas text needs a host font; use a view label for dev".into())
    }
    async fn present(&self) -> Result<bool> {
        if !self.drawing.replace(false) {
            return Err("present outside frame".into());
        }
        let changed = {
            let state = self.surface.borrow();
            let s = state.as_ref().ok_or("closed surface")?;
            let mut runs = Vec::<u32>::new();
            // A new lease must not inherit pixels from the previous owner when
            // replaying forward or seeking backwards in the inspector.
            let damage = if self.first.replace(false) {
                Some([0, 0, s.width, s.height])
            } else {
                s.damage
            };
            if self.live {
                if let Some([x, y, right, bottom]) = damage {
                    let mut patch = Vec::with_capacity(8 + (right - x) * (bottom - y) * 2);
                    for coordinate in [x, y, right, bottom] {
                        patch.extend((coordinate as u16).to_le_bytes());
                    }
                    for row in s.pixels.chunks_exact(s.width).take(bottom).skip(y) {
                        for &pixel in &row[x..right] {
                            patch.extend(pixel.to_le_bytes());
                        }
                    }
                    call(pipe::PATCH, &patch)?;
                }
            } else {
                if let Some([x, y, right, bottom]) = damage {
                    for row in s.pixels.chunks_exact(s.width).take(bottom).skip(y) {
                        for &p in &row[x..right] {
                            let n = runs.len();
                            if n != 0 && runs[n - 1] == u32::from(p) {
                                runs[n - 2] += 1;
                            } else {
                                runs.extend([1, u32::from(p)]);
                            }
                        }
                    }
                }
                self.publish(
                    json!({"kind":"canvas","damage":damage,"writes":s.writes,"runs":runs}),
                );
            }
            damage.is_some()
        };
        self.clock.set(self.clock.get() + 16);
        suspend().await;
        Ok(changed)
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let size = [
        args.next().unwrap().parse().unwrap(),
        args.next().unwrap().parse().unwrap(),
    ];
    let steps: u32 = args.next().unwrap().parse().unwrap();
    let mut fixture =
        Fixture::parse(&std::fs::read_to_string("input.json").map_err(|e| e.to_string())?)?;
    let live = steps == 0; // private mode selected by the supervisor only
    if live && !fixture.view.is_empty() {
        return Err("use --out for scripted view events, or remove view for live input".into());
    }
    let args = fixture.args.take();
    let host = Desktop {
        live,
        mounted: Cell::new(false),
        size,
        clock: Cell::new(0),
        surface: RefCell::new(None),
        drawing: Cell::new(false),
        first: Cell::new(true),
        widgets: RefCell::new(None),
        fixture: RefCell::new(fixture),
        polls: Cell::new(0),
        sequence: Cell::new(0),
        frame: Cell::new(None),
        logs: RefCell::new(Vec::new()),
    };
    let ctx = sdk::Context {
        host: &host,
        args: &args,
    };
    let mut program = pin!(app::main(&ctx));
    let mut cx = Context::from_waker(Waker::noop());
    if live {
        call(
            pipe::START,
            &(std::mem::size_of_val(&*program) as u64).to_le_bytes(),
        )?;
        loop {
            let before = host.clock.get();
            if let Poll::Ready(result) = program.as_mut().poll(&mut cx) {
                return result;
            }
            let delay = host.clock.get() - before;
            if delay != 0 {
                call(pipe::WAIT, &delay.to_le_bytes())?;
            }
        }
    }
    let mut done = false;
    let mut polls = 0;
    let mut frames = String::new();
    for step in 0..steps {
        let start = Instant::now();
        let result = program.as_mut().poll(&mut cx);
        let elapsed = start.elapsed().as_micros() as u64;
        polls += 1;
        if let Some(mut frame) = host.frame.take() {
            frame["step"] = json!(step);
            frame["ms"] = json!(host.clock.get());
            frame["host_us"] = json!(elapsed);
            if !frames.is_empty() {
                frames.push(',');
            }
            frames.push_str(&frame.to_string());
            if frames.len() > 16 * 1024 * 1024 {
                return Err("preview exceeds 16 MiB; reduce --steps".into());
            }
        }
        if let Poll::Ready(result) = result {
            result?;
            done = true;
            break;
        }
    }
    let fixture = host.fixture.borrow();
    let meta = json!({
        "size":size, "polls":polls, "done":done,
        "future_bytes":std::mem::size_of_val(&*program), "logs":*host.logs.borrow(),
        "unused_view":fixture.view.len(), "unused_motion":fixture.motion.len()
    });
    println!(
        "polls={polls} complete={done} virtual_ms={} unused_view={} unused_motion={}",
        host.clock.get(),
        fixture.view.len(),
        fixture.motion.len()
    );
    std::fs::write(
        "trace.json",
        format!("{{\"meta\":{meta},\"frames\":[{frames}]}}\n"),
    )
    .map_err(|e| e.to_string())
}
