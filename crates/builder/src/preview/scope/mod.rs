//! Long-lived, loopback-only Inspector target. Rebuilds replace only the native
//! application process; the display owner and Inspector connections stay up.
mod agent;
mod display;
use super::{pipe, prepare, Program};
use crate::{BuildOptions, Result};
use agent::{Client, Device};
use display::Display;
use std::{
    collections::HashMap,
    io::{self, BufReader},
    net::{Ipv4Addr, TcpListener},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, SyncSender},
        Arc,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

enum Event {
    Request(u32, Vec<u8>),
    Closed(u32),
    Call(u64, u8, Vec<u8>),
    Stopped(u64),
    Built(Result<Program>),
}

struct App {
    child: Child,
    program: Program,
    wake: Option<Instant>,
    contact: Option<Instant>,
    last_call: Instant,
    future_bytes: u64,
}
impl App {
    fn launch(
        program: Program,
        size: [u16; 2],
        generation: u64,
        events: SyncSender<Event>,
    ) -> Result<Self> {
        let mut child = Command::new(&program.path)
            .current_dir(program.dir.path())
            .args(size.map(|v| v.to_string()))
            .arg("0")
            .stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("desktop program: {e}"))?;
        let mut input = BufReader::new(child.stdout.take().unwrap());
        // Before its first poll the generated executable parses the fixture
        // and blocks on START. Keep the previous app alive until that succeeds.
        let mut app = Self {
            child,
            program,
            wake: None,
            contact: None,
            last_call: Instant::now(),
            future_bytes: 0,
        };
        let (pipe::START, size) =
            pipe::read(&mut input).map_err(|e| format!("desktop program failed to start: {e}"))?
        else {
            return Err("missing desktop START".into());
        };
        app.future_bytes = u64::from_le_bytes(size.try_into().map_err(|_| "invalid start")?);
        thread::spawn(move || {
            while let Ok((op, bytes)) = pipe::read(&mut input) {
                if events.send(Event::Call(generation, op, bytes)).is_err() {
                    return;
                }
            }
            let _ = events.send(Event::Stopped(generation));
        });
        app.reply(Ok(Vec::new())).map_err(|e| e.to_string())?;
        Ok(app)
    }
    fn reply(&mut self, result: Result<Vec<u8>>) -> io::Result<()> {
        self.last_call = Instant::now();
        let stdin = self.child.stdin.as_mut().unwrap();
        match result {
            Ok(data) => pipe::write(stdin, pipe::OK, &data),
            Err(error) => pipe::write(stdin, pipe::ERROR, error.as_bytes()),
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Server {
    size: [u16; 2],
    device: Device,
    clients: HashMap<u32, Client>,
    session: u32,
    generation: u64,
    // A watch session can outlive the entire LVGL instance. Never reuse an
    // earlier screen's tree revision or frame number on reattachment.
    retired_screen: (u32, u64),
    app: Option<App>,
    events: SyncSender<Event>,
}
impl Server {
    fn log(&mut self, target: &'static str, line: String) {
        let now = self.device.uptime();
        self.clients.retain(|_, client| {
            if client.log(now, target, &line) {
                return true;
            }
            client.reset(&mut self.device);
            false
        });
        if self.device.logs.len() == 16 {
            self.device.logs.pop_front();
        }
        self.device.logs.push_back((now, target, line));
    }
    fn launch(&mut self, program: Program) -> Result<()> {
        let generation = self.generation + 1;
        let needs_display = program.needs_display;
        let app = App::launch(program, self.size, generation, self.events.clone())?;
        let future = app.future_bytes;
        self.app = Some(app);
        self.generation = generation;
        // Allocate a simulated display only for a program that uses it. A
        // failed rebuild must not tear down the old screen or its captures.
        if needs_display {
            // SAFETY: serve owns the only LVGL context on this thread.
            let screen = self.device.display.get_or_insert_with(|| {
                let mut screen = unsafe { Display::new(self.size) };
                (screen.revision, screen.frame) = self.retired_screen;
                screen
            });
            screen.reset();
        } else if let Some(old) = self.device.display.take() {
            self.retired_screen = (old.revision, old.frame);
            for client in self.clients.values_mut() {
                client.release_capture();
            }
        }
        self.device.logs.clear();
        let line = format!(
            "generation={generation} desktop future={future} B RGB565={} B",
            self.device.display.as_ref().map_or(0, |d| d.pixels.len())
        );
        eprintln!("{line}");
        self.log("embedts.dev", line);
        Ok(())
    }
    fn stop(&mut self, message: String) {
        self.app.take();
        if let Some(display) = &mut self.device.display {
            display.close_canvas();
            if display.mounted {
                display.reset();
            }
        }
        eprintln!("{message}");
        self.log("embedts.dev", message);
    }
    fn service(&mut self, op: u8, bytes: Vec<u8>) -> Result<Vec<u8>> {
        match op {
            pipe::VIEW => return self.device.screen()?.view(&bytes),
            pipe::PATCH => {
                let screen = self.device.screen()?;
                screen.patch(&bytes)?;
                screen.interactive = self.app.as_ref().is_some_and(|a| a.program.interactive);
            }
            pipe::CLOSED => self.device.screen()?.close_canvas(),
            pipe::MEMORY => self.log(
                "embedts.memory",
                String::from_utf8_lossy(&bytes).into_owned(),
            ),
            pipe::LOG => self.log("embedts.app", String::from_utf8_lossy(&bytes).into_owned()),
            pipe::SERVICE => self.log(
                "embedts.service",
                String::from_utf8_lossy(&bytes).into_owned(),
            ),
            _ => return Err("unknown desktop request".into()),
        }
        Ok(Vec::new())
    }
    fn accept(&mut self, listener: &TcpListener) -> io::Result<()> {
        match listener.accept() {
            Ok((socket, _)) if self.clients.len() < 4 => {
                self.session = self.session.wrapping_add(1).max(1);
                let id = self.session;
                let client = Client::connect(socket, id, self.events.clone())?;
                self.clients.insert(id, client);
            }
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
            Err(e) => return Err(e),
        }
        Ok(())
    }
    fn close(&mut self, id: u32) {
        if let Some(mut client) = self.clients.remove(&id) {
            client.reset(&mut self.device);
        }
    }
    fn step(&mut self) -> Duration {
        if let Some(d) = &mut self.device.display {
            d.advance(false);
        }
        self.clients.retain(|_, client| {
            if client.flush_tap(self.device.revision(), false) {
                return true;
            }
            client.reset(&mut self.device);
            false
        });
        let delay = Duration::from_millis(if self.device.display.is_some() {
            8
        } else {
            100
        });
        if let Some(app) = &mut self.app {
            if let Some(wake) = app.wake {
                let left = wake.saturating_duration_since(Instant::now());
                let reply = if let Some(started) = app.contact {
                    Display::contact(self.device.display.as_mut(), started, left.is_zero())
                } else {
                    left.is_zero().then(Vec::new)
                };
                let Some(data) = reply else {
                    return left.min(delay);
                };
                app.wake = None;
                app.contact = None;
                let _ = app.reply(Ok(data));
            } else if app.last_call.elapsed() > Duration::from_secs(15) {
                self.stop("desktop program unresponsive for 15 s".into());
            }
        }
        delay
    }
}

// Poll only the compiler's actual source graph and the explicit fixture. Do
// not traverse unrelated checkouts, target directories or private resources.
type Stamp = Option<(SystemTime, u64)>;
fn stamp(path: &Path) -> Stamp {
    let meta = path.metadata().ok()?;
    Some((meta.modified().ok()?, meta.len()))
}
fn sources(app: &Program, entry: &Path, fixture: Option<&Path>) -> HashMap<PathBuf, Stamp> {
    app.sources
        .iter()
        .map(PathBuf::as_path)
        .chain([entry])
        .chain(fixture)
        .map(|p| (p.to_owned(), stamp(p)))
        .collect()
}

/// Run the desktop simulator on the calling thread.
///
/// # Safety
/// Only call from the standalone CLI: the process must not have another LVGL
/// owner or depend on existing Unix signal handlers. Run only trusted inputs.
pub unsafe fn serve(
    entry: &Path,
    options: &BuildOptions,
    size: [u16; 2],
    fixture: Option<&Path>,
    port: u16,
    watch: bool,
    inspector: Option<&Path>,
) -> Result<()> {
    if !size.iter().all(|v| (1..=1024).contains(v)) {
        return Err("expected --size 1..1024x1..1024".into());
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|e| format!("127.0.0.1:{port}: {e}"))?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let endpoint = listener.local_addr().map_err(|e| e.to_string())?;
    let app = prepare(entry, options, fixture)?;
    let mut files = sources(&app, entry, fixture);
    let (tx, rx) = mpsc::sync_channel(32);
    let boot = (SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u32)
        .max(1);
    let stop = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    for signal in [signal_hook::consts::SIGINT, signal_hook::consts::SIGTERM] {
        signal_hook::flag::register(signal, stop.clone()).map_err(|e| e.to_string())?;
    }
    let mut server = Server {
        size,
        device: Device {
            display: None,
            started: Instant::now(),
            boot,
            logs: Default::default(),
        },
        clients: HashMap::new(),
        session: boot,
        generation: 0,
        retired_screen: (1, 1),
        app: None,
        events: tx.clone(),
    };
    server.launch(app)?;
    let mut announced = false;
    let mut inspector_process = None;
    let mut building = false;
    let mut last_scan = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if let Some(process) = &mut inspector_process {
            if let Some(status) = Child::try_wait(process).map_err(|e| e.to_string())? {
                if !status.success() {
                    return Err(format!("Inspector stopped: {status}"));
                }
                break;
            }
        }
        if announced {
            server.accept(&listener).map_err(|e| e.to_string())?;
        }
        let timeout = server.step();
        if !announced && server.app.is_none() {
            return Err("desktop program unresponsive for 15 s".into());
        }
        if watch && !building && last_scan.elapsed() >= Duration::from_millis(250) {
            last_scan = Instant::now();
            if files.iter().any(|(p, s)| stamp(p) != *s) {
                for (p, s) in &mut files {
                    *s = stamp(p);
                }
                let (tx, entry, options, fixture) = (
                    tx.clone(),
                    entry.to_owned(),
                    options.clone(),
                    fixture.map(Path::to_owned),
                );
                building = true;
                thread::spawn(move || {
                    let _ = tx.send(Event::Built(prepare(&entry, &options, fixture.as_deref())));
                });
            }
        }
        let Ok(event) = rx.recv_timeout(timeout) else {
            continue;
        };
        match event {
            Event::Request(id, bytes) => {
                if let Some(client) = server.clients.get_mut(&id) {
                    if !client.request(&mut server.device, &bytes) {
                        server.close(id);
                    }
                }
            }
            Event::Closed(id) => server.close(id),
            Event::Call(g, op, bytes) if g == server.generation && server.app.is_some() => {
                if op == pipe::TOUCH {
                    let ms =
                        u32::from_le_bytes(bytes.try_into().map_err(|_| "invalid touch timeout")?);
                    let start = Instant::now();
                    let app = server.app.as_mut().unwrap();
                    app.contact = Some(start);
                    app.wake = Some(start + Duration::from_millis(ms.into()));
                } else if op == pipe::WAIT {
                    let ms = u64::from_le_bytes(bytes.try_into().map_err(|_| "invalid sleep")?);
                    server.app.as_mut().unwrap().wake =
                        Some(Instant::now() + Duration::from_millis(ms.min(u32::MAX.into())));
                } else {
                    let result = server.service(op, bytes);
                    let _ = server.app.as_mut().unwrap().reply(result);
                }
            }
            Event::Stopped(g) if g == server.generation && server.app.is_some() => {
                let status = server
                    .app
                    .as_mut()
                    .unwrap()
                    .child
                    .wait()
                    .map_err(|e| e.to_string())?;
                // In watch mode a headless program may fail its very first
                // service call. Keep the log tail and allow a fixture repair.
                if !announced && !status.success() && (!watch || server.device.display.is_some()) {
                    return Err(format!("desktop program stopped: {status}"));
                }
                server.stop(format!("desktop program stopped: {status}"));
            }
            Event::Built(build) => {
                building = false;
                if files.iter().any(|(p, s)| stamp(p) != *s) {
                    continue;
                }
                if let Err(error) = build.and_then(|program| {
                    let new_files = sources(&program, entry, fixture);
                    server.launch(program)?;
                    files = new_files;
                    Ok::<_, String>(())
                }) {
                    eprintln!(
                        "rebuild failed; keeping generation {}: {error}",
                        server.generation
                    );
                    server.log("embedts.dev", "rebuild failed; see terminal".into());
                }
            }
            _ => (), // late messages from a retired process
        }
        if !announced
            && (server
                .device
                .display
                .as_ref()
                .is_some_and(|d| d.mounted || d.canvas)
                || server.app.as_ref().is_none_or(|a| a.wake.is_some()))
        {
            let address = format!("tcp://{endpoint}");
            println!("EmbedScope {address}");
            announced = true;
            if let Some(executable) = inspector {
                inspector_process = Some(
                    Command::new(executable)
                        .arg("--live")
                        .arg(address)
                        .spawn()
                        .map_err(|e| format!("Inspector {}: {e}", executable.display()))?,
                );
            }
        }
    }
    for (_, mut client) in server.clients.drain() {
        client.reset(&mut server.device);
    }
    Ok(())
}
