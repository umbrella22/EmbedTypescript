//! dangoOS mosaico-push v1 over a USB CDC serial port.
use crate::{app, s31, services::Services, Result};
use serialport::SerialPort;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_FILE: u64 = 1024 * 1024;
const MAX_COMMAND: usize = 320;
const PREFIX: &str = "@mosaico ";
const POLL: Duration = Duration::from_millis(100);
const REPLY_TIMEOUT: Duration = Duration::from_secs(30);

struct UploadFile {
    name: String,
    path: PathBuf,
}

fn collect_files(root: &Path, relative: &str, files: &mut Vec<UploadFile>) -> Result<()> {
    let mut entries = fs::read_dir(root.join(relative))
        .map_err(|e| e.to_string())?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    entries.sort_by_key(|item| item.file_name());
    for item in entries {
        let name = item.file_name();
        let name = name.to_str().ok_or("app file names must be UTF-8")?;
        if name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let wire = if relative.is_empty() {
            name.to_owned()
        } else {
            format!("{relative}/{name}")
        };
        if name.len() > 48
            || name.contains("..")
            || wire.split('/').count() > 6
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err(format!("{wire}: invalid dangoOS package path"));
        }
        let metadata = fs::symlink_metadata(&path).map_err(|e| format!("{wire}: {e}"))?;
        if metadata.is_dir() {
            collect_files(root, &wire, files)?;
        } else if metadata.is_file() && metadata.len() <= MAX_FILE {
            if app::is_source(&path) {
                return Err(format!(
                    "{wire}: source or retired format in USB package; rebuild with embedts app"
                ));
            }
            file_command(&wire, metadata.len(), 0)?;
            files.push(UploadFile { name: wire, path });
        } else {
            return Err(format!(
                "{wire}: expected a regular file up to {MAX_FILE} bytes"
            ));
        }
    }
    Ok(())
}

fn file_command(name: &str, bytes: u64, checksum: u32) -> Result<String> {
    let command = format!("file {name} {bytes} {checksum:08x}");
    if PREFIX.len() + command.len() > MAX_COMMAND {
        return Err(format!("{name}: path is too long for a USB upload command"));
    }
    Ok(command)
}

struct Console {
    port: Box<dyn SerialPort>,
    input: Vec<u8>,
    follow: bool,
}

impl Console {
    fn open(port: &str, follow: bool) -> Result<Self> {
        let device = serialport::new(port, 115_200)
            .timeout(POLL)
            .dtr_on_open(false)
            .open()
            .map_err(|e| format!("could not open USB console {port}: {e}"))?;
        let mut console = Console {
            port: device,
            input: Vec::new(),
            follow,
        };
        console
            .port
            .write_data_terminal_ready(true)
            .map_err(|e| e.to_string())?;
        Ok(console)
    }

    fn line_until(&mut self, deadline: Option<Instant>) -> Result<Option<String>> {
        loop {
            if let Some(end) = self.input.iter().position(|&b| b == b'\n') {
                let bytes: Vec<_> = self.input.drain(..=end).collect();
                return Ok(Some(
                    String::from_utf8_lossy(&bytes)
                        .trim_end_matches(['\r', '\n'])
                        .into(),
                ));
            }
            if deadline.is_some_and(|end| Instant::now() >= end) {
                return Ok(None);
            }
            let mut bytes = [0; 4096];
            match self.port.read(&mut bytes) {
                Ok(0) => return Err("USB console closed".into()),
                Ok(count) => self.input.extend_from_slice(&bytes[..count]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e.to_string()),
            }
            if self.input.len() > 8192 && !self.input.contains(&b'\n') {
                return Err("oversized USB console line".into());
            }
        }
    }

    fn stream(&mut self, deadline: Option<Instant>, mut output: impl Write) -> Result<()> {
        while let Some(line) = self.line_until(deadline)? {
            writeln!(output, "{line}").map_err(|e| e.to_string())?;
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
        }
        Ok(())
    }

    fn write(&mut self, data: &[u8]) -> Result<()> {
        self.port
            .set_timeout(REPLY_TIMEOUT)
            .map_err(|e| e.to_string())?;
        for chunk in data.chunks(4096) {
            self.port
                .write_all(chunk)
                .map_err(|e| format!("USB write failed: {e}"))?;
        }
        self.port.set_timeout(POLL).map_err(|e| e.to_string())
    }

    fn expect(&mut self, expected: &str) -> Result<()> {
        let deadline = Instant::now() + REPLY_TIMEOUT;
        while let Some(line) = self.line_until(Some(deadline))? {
            if self.follow {
                println!("{line}");
            }
            if let Some(reply) = line.strip_prefix("@ok ") {
                return if reply == expected {
                    Ok(())
                } else {
                    Err(format!("expected @ok {expected}, received {line}"))
                };
            }
            if line.starts_with("@err ") {
                return Err(format!("{expected}: {line}"));
            }
        }
        Err(format!("no device reply for {expected}"))
    }

    // Boot can be Ready while the background updater still owns the console.
    // Retry only an explicitly rejected, read-only query, never an ambiguous
    // timeout or a command that could have opened an upload transaction.
    fn capability(&mut self, id: &str, name: &str, deadline: Instant) -> Result<String> {
        const BACKOFF: Duration = Duration::from_millis(500);
        let query = format!("{PREFIX}ts-capabilities {id} {name}\n");
        self.write(query.as_bytes())?;
        while let Some(line) = self.line_until(Some(deadline))? {
            if self.follow {
                println!("{line}");
            }
            if line == "@err update busy" {
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(BACKOFF.min(remaining));
                if Instant::now() >= deadline {
                    return Err("device update busy; retry after the update finishes".into());
                }
                self.write(query.as_bytes())?;
            } else if line.starts_with("@ok ") || line.starts_with("@err ") {
                return Ok(line);
            }
        }
        Err("no capability reply".into())
    }

    fn command(&mut self, command: &str, expected: &str) -> Result<()> {
        self.write(format!("{PREFIX}{command}\n").as_bytes())?;
        self.expect(expected)
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        // In particular, do not send a text abort after a partial binary write:
        // the board resets the upload framing and staging when DTR goes low.
        if self.port.write_data_terminal_ready(false).is_ok() {
            // The receive task polls DTR, then drains queued OUT packets.
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Passive CDC stream. No greeting, reset, probe or installation commands.
pub fn monitor(port: &str, seconds: Option<u32>) -> Result<()> {
    let mut console = Console::open(port, true)?;
    let deadline = seconds.map(|n| Instant::now() + Duration::from_secs(n.into()));
    console.stream(deadline, io::stdout().lock())
}

/// Install a built package over USB, optionally start it and stream device logs.
pub fn push_app(root: &Path, port: &str, run: bool, follow: bool) -> Result<()> {
    let mut files = Vec::new();
    collect_files(root, "", &mut files)?;
    let manifest: serde_json::Value = serde_json::from_slice(
        &fs::read(root.join("launcher.json")).map_err(|e| format!("launcher.json: {e}"))?,
    )
    .map_err(|e| format!("launcher.json: {e}"))?;
    let id = app::identity(&manifest)?;
    crate::profile::Delivery::Dynamic(crate::AppTarget::S31).validate(&manifest)?;
    let services = Services::parse(&manifest)?;
    let entry = manifest["entry"]
        .as_str()
        .ok_or("launcher requires an entry")?;
    if !entry.ends_with(".etapp") {
        return Err("rebuild the TypeScript app as an ABI 4 .etapp".into());
    }
    // The device VFS accepts repeated separators and current-directory components.
    let entry_parts = entry.split('/').filter(|part| !matches!(*part, "" | "."));
    let payload = files
        .iter()
        .find(|file| !entry.starts_with('/') && file.name.split('/').eq(entry_parts.clone()))
        .ok_or_else(|| format!("launcher entry is missing from the package: {entry}"))?;
    let mut header = [0; 12];
    fs::File::open(&payload.path)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| format!("{entry}: {error}"))?;
    s31::validate_abi(&header)?;
    if run && manifest["visible"].as_bool() == Some(false) {
        return Err("set launcher visible to true to run this app".into());
    }

    let mut console = Console::open(port, follow)?;
    console.command("hello", "hello mosaico-push 1")?;
    for name in services.probes() {
        let reply = console.capability(id, name, Instant::now() + REPLY_TIMEOUT)?;
        services.negotiate(name, &reply)?;
    }
    let begin = format!("begin {id}");
    console.command(&begin, &begin)?;
    let started = Instant::now();
    let mut bytes = 0;
    for file in &files {
        let mut data = Vec::new();
        fs::File::open(&file.path)
            .and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut data))
            .map_err(|e| format!("{}: {e}", file.name))?;
        if data.len() as u64 > MAX_FILE {
            return Err(format!("{}: file exceeds {MAX_FILE} bytes", file.name));
        }
        let checksum = crc32fast::hash(&data);
        console.command(
            &file_command(&file.name, data.len() as u64, checksum)?,
            &format!("ready {}", file.name),
        )?;
        if !data.is_empty() {
            console.write(&data)?;
        }
        console.expect(&format!("file {}", file.name))?;
        println!("  {} ({} B)", file.name, data.len());
        bytes += data.len();
    }
    let commit = format!("commit {id}");
    let suffix = if run { " run" } else { "" };
    console.command(&format!("{commit}{suffix}"), &commit)?;
    println!(
        "installed {id}: {} files, {bytes} B in {:.2}s",
        files.len(),
        started.elapsed().as_secs_f64()
    );
    if follow {
        console.stream(None, io::stdout().lock())?;
    }
    Ok(())
}

impl Services {
    // Even an app without service dependencies must verify the host ABI before begin.
    pub fn probes(&self) -> impl Iterator<Item = &str> {
        let mut names = self
            .required
            .keys()
            .chain(self.optional.keys())
            .map(String::as_str);
        core::iter::once(names.next().unwrap_or("display")).chain(names)
    }
    pub fn negotiate(&self, name: &str, reply: &str) -> Result<()> {
        let prefix = format!("@ok ts-capabilities {} {name}=", crate::profile::HOST_ABI);
        let available = reply
            .strip_prefix(&prefix)
            .and_then(|v| v.parse::<u16>().ok())
            .ok_or_else(|| {
                format!(
                    "expected S31 ABI {} capability reply, got: {reply}",
                    crate::profile::HOST_ABI
                )
            })?;
        if let Some(&version) = self.required.get(name) {
            if available < version {
                return Err(format!(
                    "device missing service {name} v{version}; update firmware before uploading"
                ));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[cfg(unix)]
    #[test]
    fn monitor_stream_is_passive_and_observes_an_idle_deadline() {
        let (mut peer, mut port) = serialport::TTYPort::pair().unwrap();
        port.set_timeout(Duration::from_millis(20)).unwrap();
        let mut console = Console {
            port: Box::new(port),
            input: b"[IN".to_vec(),
            follow: true,
        };
        peer.write_all(b"FO] ready\r\n@err update busy\nlast partial")
            .unwrap();
        let mut output = Vec::new();
        let end = Instant::now() + Duration::from_millis(150);
        console.stream(Some(end), &mut output).unwrap();
        assert!(Instant::now() >= end);
        assert_eq!(output, b"[INFO] ready\n@err update busy\n");
        assert_eq!(console.input, b"last partial");
        assert_eq!(peer.bytes_to_read().unwrap(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn update_busy_retries_only_the_read_only_probe() {
        let (mut peer, port) = serialport::TTYPort::pair().unwrap();
        peer.set_timeout(Duration::from_secs(2)).unwrap();
        let mut console = Console {
            port: Box::new(port),
            input: Vec::new(),
            follow: false,
        };
        let probe = "@mosaico ts-capabilities demo display\n";
        peer.write_all(b"[INFO] boot\r\n@err update busy\r\n@ok ts-capabilities 4 display=1\r\n")
            .unwrap();
        let reply = console
            .capability("demo", "display", Instant::now() + Duration::from_secs(3))
            .unwrap();
        assert_eq!(reply, "@ok ts-capabilities 4 display=1");
        let mut bytes = vec![0; probe.len() * 2];
        peer.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, probe.repeat(2).as_bytes());

        // A busy response near expiry cannot renew the deadline. Other errors
        // and a rejected begin must propagate without a second request.
        peer.write_all(b"@err update busy\n@err unknown\n@err update busy\n")
            .unwrap();
        let deadline = Instant::now() + Duration::from_millis(300);
        assert!(console
            .capability("demo", "display", deadline)
            .unwrap_err()
            .contains("update busy"));
        let reply = console
            .capability("demo", "display", Instant::now() + REPLY_TIMEOUT)
            .unwrap();
        assert_eq!(reply, "@err unknown");
        assert!(console
            .command("begin demo", "begin demo")
            .unwrap_err()
            .contains("update busy"));
        let expected = format!("{probe}{probe}@mosaico begin demo\n");
        bytes.resize(expected.len(), 0);
        peer.read_exact(&mut bytes).unwrap();
        assert_eq!(bytes, expected.as_bytes());
        assert_eq!(peer.bytes_to_read().unwrap(), 0);
    }

    #[test]
    fn required_and_optional_before_upload() {
        for bad in [
            json!({"requires":[]}),
            json!({"requires":{"a":1},"optional":{"a":1}}),
            json!({"requires":{"a":0}}),
            json!({"optional":{"a":65536}}),
            json!({"requires":{"a":1.1}}),
            json!({"optional":{" ":1}}),
        ] {
            assert!(Services::parse(&bad).is_err());
        }
        assert_eq!(
            Services::default().probes().collect::<Vec<_>>(),
            ["display"]
        );
        let legacy = "@err bad command: ts-capabilities sample";
        let s = Services::parse(&json!({"requires":{"sensor.motion":2},"optional":{"future":2}}))
            .unwrap();
        assert!(s
            .negotiate("future", "@ok ts-capabilities 4 future=0")
            .is_ok());
        for bad in [
            legacy,
            "@ok ts-capabilities 3 sensor.motion=2",
            "@ok ts-capabilities 4 sensor.motion=1",
            "@ok ts-capabilities 4 sensor.motion=2 sensor.motion=3",
            "@err busy",
        ] {
            assert!(s.negotiate("sensor.motion", bad).is_err());
        }
        assert!(s
            .negotiate("sensor.motion", "@ok ts-capabilities 4 sensor.motion=2")
            .is_ok());
        assert!(Services::parse(&json!({"optional":{"future":1}}))
            .unwrap()
            .negotiate("future", legacy)
            .is_err());
    }
}
