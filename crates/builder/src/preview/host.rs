//! Compiled into a temporary native executable. The host, not the inspector,
//! drives every poll, signal evaluation, service and pixel update.
#![allow(dead_code, unused_imports, async_fn_in_trait)]
extern crate alloc;
mod abi;
#[allow(unused_parens, unused_variables, non_snake_case)]
mod app;
mod damage;
mod device_wire;
mod font;
mod memory;
mod number;
mod pipe;
mod raster;
mod sdk;
mod services;
mod surface;
mod touch;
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
    services: services::Tape,
    args: Value,
    view: VecDeque<[u32; 3]>,
    touch: VecDeque<[u32; 4]>,
    motion: VecDeque<[i32; 7]>,
    battery: Option<u8>,
}
impl Fixture {
    fn parse(text: &str) -> Result<Self> {
        let mut data: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let obj = data.as_object_mut().ok_or("expected a JSON object")?;
        let args = obj.remove("args").unwrap_or(json!({}));
        let services = services::Tape::parse(obj.remove("services"))?;
        let events: Vec<[u32; 3]> = serde_json::from_value(obj.remove("view").unwrap_or(json!([])))
            .map_err(|_| "expected view: [[poll,index,value], ...]")?;
        let touch: Vec<[u32; 4]> = serde_json::from_value(obj.remove("touch").unwrap_or(json!([])))
            .map_err(|_| "expected touch: [[ms,x,y,down], ...]")?;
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
            || !touch.is_sorted_by_key(|s| s[0])
            || touch.iter().any(|s| s[3] > 1)
            || !samples.is_sorted_by_key(|e| e[0])
            || samples.iter().any(|e| e[0] < 0)
        {
            return Err("invalid fixture: check keys, ranges and event order".into());
        }
        Ok(Self {
            services,
            args,
            view: events.into(),
            motion: samples.into(),
            touch: touch.into(),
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
    contact: RefCell<touch::Contact>,
    prepaid: Cell<u64>,
    surface: RefCell<Option<Surface>>,
    drawing: Cell<bool>,
    plan: Cell<Option<(Option<usize>, Option<&'static str>)>>,
    first: Cell<bool>,
    widgets: RefCell<Option<Vec<Value>>>,
    fixture: RefCell<Fixture>,
    polls: Cell<u32>,
    sequence: Cell<u32>,
    frame: Cell<Option<Value>>,
    logs: RefCell<Vec<String>>,
}
impl Desktop {
    fn contact(&self, timeout: u32, words: &mut [u32]) -> Result<()> {
        if self.live {
            let reply = call(pipe::TOUCH, &timeout.to_le_bytes())?;
            if reply.len() != 36 {
                return Err("invalid contact snapshot".into());
            }
            let ms = u32::from_le_bytes(reply[..4].try_into().unwrap()) as u64;
            self.clock.set(self.clock.get() + ms);
            self.prepaid.set(ms);
            for (word, bytes) in words[..8].iter_mut().zip(reply[4..].chunks_exact(4)) {
                *word = u32::from_le_bytes(bytes.try_into().unwrap());
            }
        } else {
            let mut fixture = self.fixture.borrow_mut();
            let mut contact = self.contact.borrow_mut();
            let now = self.clock.get();
            let deadline = now + u64::from(timeout);
            let until = fixture
                .touch
                .front()
                .map_or(deadline, |s| u64::from(s[0]).clamp(now, deadline));
            while let Some(edge) = fixture.touch.pop_front_if(|s| u64::from(s[0]) <= until) {
                contact.update(edge);
            }
            self.clock.set(until);
            words[..8].copy_from_slice(&contact.words);
        }
        Ok(())
    }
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
        let _scope = memory::Scope::enter(false);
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
            self.fixture.borrow().services.supports(op, v)
                || v == 1
                    && match op {
                        "view" | "view.canvas" | "view.controls" | "view.unmount"
                        | "view.widgets32" | "display" | "display.waveform" | "input.wait" => true,
                        "sensor.motion" => {
                            self.sequence.get() != 0 || !self.fixture.borrow().motion.is_empty()
                        }
                        "power.battery" => self.fixture.borrow().battery.is_some(),
                        _ => false,
                    },
        )
    }
    async fn request_json(&self, op: &str, args: &str) -> Result<Value> {
        let _scope = memory::Scope::enter(false);
        self.fixture
            .borrow_mut()
            .services
            .request(op, args, self.clock.get(), self.live)
    }
    async fn request_device(&self, cmd: Command) -> Result<sdk::device::Reply> {
        let _scope = memory::Scope::enter(false);
        let mut words = [0u32; 24];
        match cmd {
            Command::Touch(timeout) => self.contact(timeout, &mut words)?,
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
                let now = self.clock.get();
                let until = now + u64::from(timeout);
                let next = self
                    .fixture
                    .borrow()
                    .motion
                    .front()
                    .map_or(until, |s| (s[0] as u64).clamp(now, until));
                // A touch can wake the same wait early. Never pop a future IMU sample.
                self.contact((next - now) as u32, &mut words)?;
                let sample = self
                    .fixture
                    .borrow_mut()
                    .motion
                    .pop_front_if(|s| s[0] as u64 <= self.clock.get());
                if let Some([ms, ax, ay, az, gx, gy, gz]) = sample {
                    self.sequence.set(self.sequence.get() + 1);
                    words[11] = ms as u32;
                    words[12] = 7;
                    words[13..19].copy_from_slice(&[ax, ay, az, gx, gy, gz].map(|v| v as u32));
                }
                words[8] = self.sequence.get();
                let [live, peak, _] = memory::snapshot();
                words[22] = live.min(u32::MAX as usize) as u32;
                words[23] = peak.min(u32::MAX as usize) as u32;
            }
            _ => return Err(format!("unsupported preview device request {cmd:?}")),
        }
        let mut bytes = [0; 96];
        for (dst, w) in bytes.chunks_exact_mut(4).zip(words) {
            dst.copy_from_slice(&w.to_le_bytes());
        }
        drop(_scope);
        suspend().await;
        sdk::device::Reply::decode(cmd, &bytes[..cmd.reply_bytes()])
    }
    async fn request_view(&self, b: &[u8]) -> Result<Vec<u8>> {
        let _scope = memory::Scope::enter(false);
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
        drop(_scope);
        suspend().await;
        Ok(result)
    }
    fn open(&self) -> Result<sdk::Info> {
        let _scope = memory::Scope::enter(false);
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
        let _scope = memory::Scope::enter(false);
        if self.live {
            let _ = call(pipe::CLOSED, &[]);
        }
        self.surface.take();
        self.drawing.set(false);
    }
    fn begin(&self, c: u32) -> Result<()> {
        let mut state = self.surface.borrow_mut();
        let surface = state.as_mut().ok_or("closed surface")?;
        if self.drawing.replace(true) {
            return Err("frame already open".into());
        }
        self.plan.set(None);
        surface.begin(c);
        Ok(())
    }
    fn frame_plan(&self, commands: Option<usize>, fallback: Option<&'static str>) {
        self.plan.set(Some((commands, fallback)));
    }
    #[cfg(feature = "scene")]
    fn scene_bounds(&self, command: &sdk::scene::Primitive) -> Option<[i32; 4]> {
        use sdk::scene::Primitive::*;
        match command {
            Rect(_) => None,
            Line([x, y, u, v], _) => Some([
                (*x).min(*u),
                (*y).min(*v),
                (*x).max(*u).saturating_add(1),
                (*y).max(*v).saturating_add(1),
            ]),
            Triangle([x, y, u, v, a, b], _) => Some([
                (*x).min(*u).min(*a),
                (*y).min(*v).min(*b),
                (*x).max(*u).max(*a).saturating_add(1),
                (*y).max(*v).max(*b).saturating_add(1),
            ]),
            Rounded([x, y, w, h, r], _) if *w > 0 && *h > 0 && *r >= 0 => {
                Some([*x, *y, x.saturating_add(*w), y.saturating_add(*h)])
            }
            // The desktop rasterizer uses fixed-width ASCII cells. Do not
            // generalize this metric to device fonts or control characters.
            Text(x, y, text, size, _)
                if (8..=64).contains(size) && text.bytes().all(|b| (32..=126).contains(&b)) =>
            {
                let width = i32::try_from(text.len())
                    .ok()?
                    .checked_mul((*size + 1) / 2)?;
                Some([*x, *y, x.saturating_add(width), y.saturating_add(*size)])
            }
            _ => None,
        }
    }
    fn draw(&self, d: sdk::Draw) -> Result<()> {
        let _scope = memory::Scope::enter(false);
        if !self.drawing.get() {
            return Err("draw outside frame".into());
        }
        self.surface
            .borrow_mut()
            .as_mut()
            .ok_or("closed surface")?
            .command(d)
    }
    fn text(&self, x: i32, y: i32, s: &str, size: i32, color: u32) -> Result<()> {
        let _scope = memory::Scope::enter(false);
        if !self.drawing.get() {
            return Err("text outside frame".into());
        }
        self.surface
            .borrow_mut()
            .as_mut()
            .ok_or("closed surface")?
            .text(x, y, s, size, color)
    }
    async fn present(&self) -> Result<bool> {
        let _scope = memory::Scope::enter(false);
        if !self.drawing.replace(false) {
            return Err("present outside frame".into());
        }
        let changed = {
            let state = self.surface.borrow();
            let s = state.as_ref().ok_or("closed surface")?;
            let mut runs = Vec::<u32>::new();
            // A new lease must not inherit pixels from the previous owner when
            // replaying forward or seeking backwards in the inspector.
            let first = self.first.replace(false);
            let damage = if first {
                Some([0, 0, s.width, s.height])
            } else {
                s.damage
            };
            let regions = damage.into_iter().filter(|_| first).chain(
                s.windows.regions().iter().filter(|_| !first).map(|r| {
                    [
                        r.x as usize,
                        r.y as usize,
                        r.end_x as usize,
                        r.end_y as usize,
                    ]
                }),
            );
            if self.live {
                // All windows travel as one request and publish exactly once.
                let bytes = regions
                    .clone()
                    .map(|[x, y, r, b]| 8 + (r - x) * (b - y) * 2)
                    .sum();
                let mut patch = Vec::with_capacity(bytes);
                for [x, y, right, bottom] in regions {
                    for coordinate in [x, y, right, bottom] {
                        patch.extend((coordinate as u16).to_le_bytes());
                    }
                    for row in s.pixels.chunks_exact(s.width).take(bottom).skip(y) {
                        for &pixel in &row[x..right] {
                            patch.extend(pixel.to_le_bytes());
                        }
                    }
                }
                if !patch.is_empty() {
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
                // Keep the self-contained bounding-box RLE for trace readers.
                let mut frame =
                    json!({"kind":"canvas","damage":damage,"writes":s.writes,"runs":runs});
                if let Some((commands, reason)) = self.plan.take() {
                    frame["expanded_commands"] = json!(commands);
                    frame["scene_fallback_reason"] = json!(reason);
                }
                if !first && s.windows.regions().len() > 1 {
                    frame["regions"] = json!(regions.collect::<Vec<_>>());
                }
                self.publish(frame);
            }
            damage.is_some()
        };
        self.clock.set(self.clock.get() + 16);
        drop(_scope);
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
    if fixture
        .touch
        .iter()
        .any(|s| s[1] >= u32::from(size[0]) || s[2] >= u32::from(size[1]))
    {
        return Err("touch outside preview".into());
    }
    if live && !fixture.touch.is_empty() {
        return Err("use --out for scripted touch".into());
    }
    if live && !fixture.view.is_empty() {
        return Err("use --out for scripted view events, or remove view for live input".into());
    }
    let args = fixture.args.take();
    let host = Desktop {
        live,
        mounted: Cell::new(false),
        size,
        clock: Cell::new(0),
        contact: RefCell::default(),
        prepaid: Cell::new(0),
        surface: RefCell::new(None),
        drawing: Cell::new(false),
        plan: Cell::new(None),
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
        let mut last = None;
        let mut max_poll_us = 0;
        loop {
            let before = host.clock.get();
            let started = Instant::now();
            let result = {
                let _app = memory::Scope::enter(true);
                program.as_mut().poll(&mut cx)
            };
            let now = Instant::now();
            max_poll_us = max_poll_us.max(now.duration_since(started).as_micros());
            if result.is_ready() || last.is_none_or(|t| now.duration_since(t).as_millis() >= 500) {
                let [live, peak, count] = memory::snapshot();
                let canvas = host
                    .surface
                    .borrow()
                    .as_ref()
                    .map_or(0, |s| s.pixels.len() * 2);
                call(
                    pipe::MEMORY,
                    format!("app live={live} peak={peak} allocations={count} canvas={canvas} B max_host_poll_us={max_poll_us}")
                        .as_bytes(),
                )?;
                last = Some(now);
            }
            if let Poll::Ready(result) = result {
                result?;
                return host.fixture.borrow().services.check(true);
            }
            let delay = (host.clock.get() - before).saturating_sub(host.prepaid.take());
            if delay != 0 {
                call(pipe::WAIT, &delay.to_le_bytes())?;
            }
        }
    }
    let mut done = false;
    let mut polls = 0;
    let mut max_poll_us = 0;
    let mut frames = String::new();
    let mut fallbacks = std::collections::BTreeMap::new();
    for step in 0..steps {
        let start = Instant::now();
        let result = {
            let _app = memory::Scope::enter(true);
            program.as_mut().poll(&mut cx)
        };
        let elapsed = start.elapsed().as_micros() as u64;
        max_poll_us = max_poll_us.max(elapsed);
        polls += 1;
        if let Some(mut frame) = host.frame.take() {
            if let Some(reason) = frame["scene_fallback_reason"].as_str() {
                *fallbacks.entry(reason.to_owned()).or_insert(0usize) += 1;
            }
            frame["step"] = json!(step);
            frame["heap"] = json!(memory::snapshot());
            frame["canvas_bytes"] = json!(
                host.surface
                    .borrow()
                    .as_ref()
                    .map_or(0, |s| s.pixels.len() * 2)
            );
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
    fixture.services.check(done)?;
    let [live, peak, allocations] = memory::snapshot();
    let mut meta = json!({
        "max_host_poll_us":max_poll_us, "virtual_ms":host.clock.get(),
        "app_live_bytes":live,"app_peak_bytes":peak,"app_allocations":allocations,"unused_touch":fixture.touch.len(),
        "size":size, "polls":polls, "done":done,
        "future_bytes":std::mem::size_of_val(&*program), "logs":*host.logs.borrow(),
        "unused_view":fixture.view.len(), "unused_motion":fixture.motion.len()
    });
    fixture.services.report(&mut meta);
    for (reason, count) in fallbacks {
        println!("scene_fallback={reason} frames={count}");
    }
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
