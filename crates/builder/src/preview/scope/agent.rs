//! EmbedScope v1, not a second Inspector protocol. One Agent and immutable
//! capture per connection. The native UI thread services all backend calls.
use super::{display::Display, Event};
use escope_agent::{Agent, Backend};
use escope_protocol::{self as p, capability, Operation, Status};
use std::{
    collections::VecDeque,
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    sync::mpsc::{self, SyncSender},
    thread,
    time::{Duration, Instant},
};

pub(super) struct Device {
    pub display: Option<Display>,
    pub started: Instant,
    pub boot: u32,
    pub logs: VecDeque<(u64, &'static str, String)>,
}

impl Device {
    pub fn revision(&self) -> u32 {
        self.display.as_ref().map_or(0, |display| display.revision)
    }
    pub fn screen(&mut self) -> Result<&mut Display, String> {
        self.display
            .as_mut()
            .ok_or_else(|| "no desktop display".into())
    }
    pub fn uptime(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }
}

#[derive(Default)]
struct Capture {
    id: u32,
    pixels: Option<Vec<u8>>,
}

struct Target<'a> {
    device: &'a mut Device,
    capture: &'a mut Capture,
    dropped: u64,
    tapped: bool,
}

type Reply = Result<usize, Status>;
fn encode(value: &impl p::minicbor::Encode<()>, out: &mut [u8]) -> Reply {
    p::encode_payload(value, out).map_err(|_| Status::Capacity)
}
fn decode<'a, T: p::minicbor::Decode<'a, ()>>(bytes: &'a [u8]) -> Result<T, Status> {
    p::decode_payload(bytes).map_err(|_| Status::InvalidArgument)
}

impl Backend for Target<'_> {
    fn info(&self) -> p::DeviceInfo<'_> {
        p::DeviceInfo {
            name: "EmbedTS Simulator",
            model: "Desktop / native AOT",
            firmware: env!("CARGO_PKG_VERSION"),
            build_id: "embedts-dev",
            boot_id: self.device.boot,
            uptime_ms: self.device.uptime(),
        }
    }
    fn capabilities(&self) -> u32 {
        let common = capability::LOGS | capability::METRICS;
        let Some(display) = &self.device.display else {
            return common;
        };
        common
            | capability::CAPTURE
            | capability::UI_TREE
            | if display.input() {
                capability::INPUT
            } else {
                0
            }
    }
    fn reset(&mut self) {
        self.capture.pixels = None;
    }
    fn handle(&mut self, op: u16, bytes: &[u8], out: &mut [u8]) -> Reply {
        let uptime_ms = self.device.uptime();
        let display = &mut self.device.display;
        let capture = &mut self.capture;
        match Operation::try_from(op)? {
            Operation::Metrics if bytes.is_empty() => encode(
                &p::Metrics {
                    uptime_ms,
                    frame_ms: display.as_ref().and_then(|d| d.frame_ms),
                    dropped_logs: self.dropped,
                    ..Default::default()
                },
                out,
            ),
            Operation::UiTree => {
                let display = display.as_mut().ok_or(Status::Unsupported)?;
                let q: p::TreeQuery = decode(bytes)?;
                if q.revision != 0 && q.revision != display.revision {
                    return Err(Status::Stale);
                }
                encode(&display.node(q.cursor)?, out)
            }
            Operation::InputTap => {
                let display = display.as_mut().ok_or(Status::Unsupported)?;
                display.tap(decode(bytes)?)?;
                self.tapped = true;
                Ok(0)
            }
            Operation::CaptureStart if bytes.is_empty() => {
                let display = display.as_ref().ok_or(Status::Unsupported)?;
                if capture.pixels.is_some() {
                    return Err(Status::Busy);
                }
                let [width, height] = display.size.map(u32::from);
                let capture_id = capture.id.wrapping_add(1).max(1);
                let n = encode(
                    &p::CaptureMeta {
                        capture_id,
                        width,
                        height,
                        format: p::PixelFormat::Rgb565Le,
                        total_bytes: display.pixels.len() as u32,
                        stride: width * 2,
                        frame_id: display.frame,
                    },
                    out,
                )?;
                capture.id = capture_id;
                capture.pixels = Some(display.pixels.clone());
                Ok(n)
            }
            Operation::CaptureRead => {
                let q: p::CaptureRead = decode(bytes)?;
                let pixels = capture
                    .pixels
                    .as_ref()
                    .filter(|_| q.capture_id == capture.id)
                    .ok_or(Status::Stale)?;
                let start = q.offset as usize;
                if start >= pixels.len() || !(1..=768).contains(&q.length) {
                    return Err(Status::InvalidArgument);
                }
                let end = pixels.len().min(start + q.length as usize);
                encode(
                    &p::CaptureChunk {
                        capture_id: q.capture_id,
                        offset: q.offset,
                        data: &pixels[start..end],
                        done: end == pixels.len(),
                    },
                    out,
                )
            }
            Operation::CaptureEnd => {
                let q: p::CaptureEnd = decode(bytes)?;
                if q.capture_id != capture.id || capture.pixels.take().is_none() {
                    return Err(Status::Stale);
                }
                Ok(0)
            }
            Operation::CaptureStart | Operation::Metrics => Err(Status::InvalidArgument),
            // Match the reference target: cancel releases this session's capture.
            Operation::Cancel => {
                let _: p::Cancel = decode(bytes)?;
                capture.pixels = None;
                Ok(0)
            }
            _ => Err(Status::Unsupported),
        }
    }
}

pub(super) struct Client {
    agent: Agent,
    capture: Capture,
    socket: TcpStream,
    outgoing: SyncSender<Vec<u8>>,
    // Inspector requests its snapshot immediately after the tap reply. Give
    // runPage a chance to poll, wake and commit without blocking LVGL or TCP.
    pending: Option<(u32, Instant, Vec<u8>)>,
}

impl Client {
    pub fn connect(stream: TcpStream, id: u32, events: SyncSender<Event>) -> io::Result<Self> {
        // BSD/macOS may inherit O_NONBLOCK from the listening socket.
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut reader = stream.try_clone()?;
        let mut writer = stream.try_clone()?;
        let (outgoing, frames) = mpsc::sync_channel::<Vec<u8>>(32);
        // Neither partial reads nor a stalled Inspector block the LVGL owner.
        thread::spawn(move || {
            for packet in frames {
                if writer.write_all(&packet).is_err() {
                    let _ = writer.shutdown(Shutdown::Both);
                    break;
                }
            }
        });
        thread::spawn(move || {
            let mut decoder = p::FrameDecoder::new();
            let mut bytes = [0; 2048];
            while let Ok(n) = reader.read(&mut bytes) {
                if n == 0 {
                    break;
                }
                for &byte in &bytes[..n] {
                    if let Some(Ok(frame)) = decoder.push(byte) {
                        if events.send(Event::Request(id, frame.to_vec())).is_err() {
                            return;
                        }
                    }
                }
            }
            let _ = events.send(Event::Closed(id));
        });
        Ok(Self {
            agent: Agent::new(id),
            capture: Capture::default(),
            socket: stream,
            outgoing,
            pending: None,
        })
    }
    pub fn flush_tap(&mut self, revision: u32, force: bool) -> bool {
        if let Some((before, deadline, _)) = &self.pending {
            if force || revision != *before || Instant::now() >= *deadline {
                let (_, _, reply) = self.pending.take().unwrap();
                return self.outgoing.try_send(reply).is_ok();
            }
        }
        true
    }
    pub fn request(&mut self, device: &mut Device, frame: &[u8]) -> bool {
        let mut scratch = [0; p::MAX_FRAME];
        let mut out = [0; p::MAX_FRAME];
        let Ok(request) = p::decode_frame(frame, &mut scratch) else {
            return true;
        };
        // Do not hold subsequent (pipelined) requests behind an idle app.
        if !self.flush_tap(device.revision(), true) {
            return false;
        }
        let mut target = Target {
            device,
            capture: &mut self.capture,
            dropped: self.agent.dropped_logs(),
            tapped: false,
        };
        let Ok(n) = self.agent.handle(request, &mut target, &mut out) else {
            return false;
        };
        if target.tapped {
            self.pending = Some((
                device.revision(),
                Instant::now() + Duration::from_millis(120),
                out[..n].to_vec(),
            ));
            return true;
        }
        if self.outgoing.try_send(out[..n].to_vec()).is_err() {
            return false;
        }
        if request.op == Operation::LogsSubscribe as u16
            && request.session == self.agent.session_id()
        {
            // Replay a short tail so a client connecting after mount sees startup.
            for (time, target, line) in &device.logs {
                if !self.log(*time, target, line) {
                    return false;
                }
            }
        }
        true
    }
    pub fn reset(&mut self, device: &mut Device) {
        self.agent.reset(&mut Target {
            device,
            capture: &mut self.capture,
            dropped: 0,
            tapped: false,
        });
    }
    pub fn release_capture(&mut self) {
        self.capture.pixels = None;
    }
    pub fn log(&mut self, time: u64, target: &str, line: &str) -> bool {
        let _ = self.agent.push_log(time, 3, target, line);
        let mut out = [0; p::MAX_FRAME];
        match self.agent.poll_event(&mut out) {
            Ok(Some(n)) => match self.outgoing.try_send(out[..n].to_vec()) {
                Ok(()) => true,
                Err(mpsc::TrySendError::Full(_)) => {
                    self.agent.record_dropped_logs(1);
                    true
                }
                Err(mpsc::TrySendError::Disconnected(_)) => false,
            },
            Ok(None) => true,
            Err(_) => false,
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
