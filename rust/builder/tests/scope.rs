//! Full checkout only: compiled desktop application + LVGL + real wire protocol.
#![cfg(all(feature = "scope", unix))]
use escope_protocol::{self as p, decode_payload as decode, Operation as Op, Status};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

struct Simulator(Child);
impl Drop for Simulator {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            let _ = Command::new("kill").arg(self.0.id().to_string()).status();
            let _ = self.0.wait();
        }
    }
}

struct Client {
    tcp: BufReader<TcpStream>,
    session: u32,
    id: u32,
}
fn payload(value: impl p::minicbor::Encode<()>) -> Vec<u8> {
    let mut b = [0; p::MAX_PAYLOAD];
    let len = p::encode_payload(&value, &mut b).unwrap();
    b[..len].to_vec()
}
impl Client {
    fn connect(addr: &str) -> Self {
        let tcp = TcpStream::connect(addr).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        tcp.set_nodelay(true).unwrap();
        let mut client = Self {
            tcp: BufReader::new(tcp),
            session: 0,
            id: 0,
        };
        // An invalid packet must not poison the following Hello.
        client.tcp.get_mut().write_all(&[3, 4, 0]).unwrap();
        let raw = client.call(Op::Hello, &[]).unwrap();
        let hello: p::HelloReply = decode(&raw).unwrap();
        assert_eq!(hello.name, "EmbedTS Simulator");
        assert_eq!(hello.capabilities & p::capability::CRASH, 0);
        client.session = hello.session;
        client
    }
    fn call(&mut self, op: Op, bytes: &[u8]) -> Result<Vec<u8>, Status> {
        self.id += 1;
        let mut packet = [0; p::MAX_FRAME];
        let len = p::encode_frame(
            &p::Envelope {
                version: p::VERSION,
                kind: p::Kind::Request,
                session: self.session,
                id: self.id,
                op: op.into(),
                status: Status::Ok,
                payload: bytes,
            },
            &mut packet,
        )
        .unwrap();
        self.tcp.get_mut().write_all(&packet[..len]).unwrap();
        let mut decoder = p::FrameDecoder::new();
        loop {
            let mut byte = [0];
            self.tcp.read_exact(&mut byte).unwrap();
            if let Some(frame) = decoder.push(byte[0]) {
                let r = p::decode_frame(frame.unwrap(), &mut packet).unwrap();
                assert_eq!(r.id, self.id);
                if r.status != Status::Ok {
                    return Err(r.status);
                }
                return Ok(r.payload.to_vec());
            }
        }
    }
    fn node(&mut self, cursor: u32) -> (u32, String) {
        let raw = self
            .call(
                Op::UiTree,
                &payload(p::TreeQuery {
                    cursor,
                    revision: 0,
                }),
            )
            .unwrap();
        let node: p::UiNode = decode(&raw).unwrap();
        (node.revision, node.name.to_owned())
    }
    fn pixel(&mut self, id: u32, x: u32, y: u32) -> u16 {
        let raw = self
            .call(
                Op::CaptureRead,
                &payload(p::CaptureRead {
                    capture_id: id,
                    offset: 2 * (y * 480 + x),
                    length: 2,
                }),
            )
            .unwrap();
        u16::from_le_bytes(
            decode::<p::CaptureChunk>(&raw)
                .unwrap()
                .data
                .try_into()
                .unwrap(),
        )
    }
    fn chunk(&mut self, id: u32) -> Vec<u8> {
        let raw = self
            .call(
                Op::CaptureRead,
                &payload(p::CaptureRead {
                    capture_id: id,
                    offset: 0,
                    length: 768,
                }),
            )
            .unwrap();
        decode::<p::CaptureChunk>(&raw).unwrap().data.to_vec()
    }
}

#[test]
fn live_view_input_capture_and_restart_share_one_inspector_session() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.tsx");
    let source = fs::read_to_string(root.join("tests/integration/ui-host/scope.tsx")).unwrap();
    fs::write(&path, &source).unwrap();
    let (_dev, addr) = start(&root, &path);
    let addr = addr.as_str();
    let mut c = Client::connect(addr);
    let (revision, name) = c.node(2);
    assert_eq!(name, "Count 0  /  Double 0");
    let tap = |x, y| payload(p::InputTap { x, y, hold_ms: 60 });
    assert_eq!(
        c.call(Op::InputTap, &tap(480, 0)),
        Err(Status::InvalidArgument)
    );
    c.call(Op::InputTap, &tap(160, 210)).unwrap();
    assert_eq!(c.node(2).1, "Count 25  /  Double 50");
    assert_eq!(
        c.call(
            Op::UiTree,
            &payload(p::TreeQuery {
                cursor: 1,
                revision
            })
        ),
        Err(Status::Stale)
    );
    c.call(Op::InputTap, &tap(396, 292)).unwrap();
    assert_eq!(c.node(5).1, "Paused");
    c.call(Op::InputTap, &tap(336, 416)).unwrap();
    assert_eq!(c.node(7).1, "Step  75");
    let m: p::Metrics = decode(&c.call(Op::Metrics, &[]).unwrap()).unwrap();
    assert!(m.heap_free.is_none() && m.psram_free.is_none());
    let meta: p::CaptureMeta = decode(&c.call(Op::CaptureStart, &[]).unwrap()).unwrap();
    assert_eq!(meta.format, p::PixelFormat::Rgb565Le);
    assert_eq!(meta.total_bytes, 480 * 480 * 2);
    let id = meta.capture_id;
    let initial = c.chunk(id);
    assert_eq!(c.call(Op::CaptureStart, &[]), Err(Status::Busy));
    let mut other = Client::connect(addr);
    assert_ne!(c.session, other.session);
    other.call(Op::CaptureStart, &[]).unwrap();
    drop(other); // Abandon a capture without affecting the first session.
    fs::write(&path, "export const bad = ;").unwrap();
    std::thread::sleep(Duration::from_millis(750));
    assert_eq!(c.node(5).1, "Paused");
    let scene = r##"import { open } from "@embedts/sdk/display";
        export async function main(): Promise<void> {
          const s = open();
          await s.present(<scene clear="#f00" redraw="auto"><rect x={3} y={0} width={1} height={1} fill="#fff" /></scene>);
          await s.present(<scene clear="#f00" redraw="auto"><rect x={6} y={0} width={1} height={1} fill="#fff" /></scene>);
          s.close();
        }"##;
    fs::write(&path, scene).unwrap();
    let start = Instant::now();
    loop {
        let raw = c
            .call(Op::UiTree, &payload(p::TreeQuery::default()))
            .unwrap();
        if decode::<p::UiNode>(&raw).unwrap().kind == "canvas" {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(45),
            "Canvas restart timeout"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(c.call(Op::InputTap, &tap(10, 10)), Err(Status::Unsupported));
    assert_eq!(c.chunk(id), initial); // The old RGB565 capture stays frozen.
    let end = payload(p::CaptureEnd { capture_id: id });
    c.call(Op::CaptureEnd, &end).unwrap();
    assert_eq!(c.call(Op::CaptureEnd, &end), Err(Status::Stale));
    std::thread::sleep(Duration::from_millis(100));
    let next: p::CaptureMeta = decode(&c.call(Op::CaptureStart, &[]).unwrap()).unwrap();
    assert!(next.frame_id > meta.frame_id);
    let rgb = c.chunk(next.capture_id);
    assert_eq!(&rgb[6..8], &[0, 248]); // Previous rectangle was repaired.
    assert_eq!(&rgb[12..14], &[255, 255]);
}

fn start(root: &Path, path: &Path) -> (Simulator, String) {
    let mut dev = Simulator(
        Command::new(env!("CARGO_BIN_EXE_embedts"))
            .arg("dev")
            .arg(path)
            .args([
                "--locked",
                "--offline",
                "--scope",
                "--watch",
                "--port",
                "0",
                "--sdk",
            ])
            .arg(root.join("typescript/packages/sdk"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(dev.0.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let addr = line.trim().strip_prefix("EmbedScope tcp://").unwrap();
    assert!(addr.starts_with("127.0.0.1:"));
    (dev, addr.to_owned())
}

#[test]
fn mixed_layers_route_taps_to_widgets_and_preserve_frozen_pixels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mixed.tsx");
    let source =
        fs::read_to_string(root.join("tests/integration/ui-host/mixer/scripts/main.tsx")).unwrap();
    // Force an additional canvas *over* the button to check input transparency.
    fs::write(
        &path,
        source.replace(
            "</view>",
            r##"<canvas key="top" clear="#f00" x={300} y={290} width={14} height={14} /></view>"##,
        ),
    )
    .unwrap();
    let (_dev, addr) = start(&root, &path);
    let mut c = Client::connect(&addr);
    let raw = c
        .call(
            Op::UiTree,
            &payload(p::TreeQuery {
                cursor: 3,
                revision: 0,
            }),
        )
        .unwrap();
    let track: p::UiNode = decode(&raw).unwrap();
    assert_eq!(
        (track.kind, track.x, track.y, track.width, track.height),
        ("canvas", 32, 98, 416, 224)
    );
    let capture = |c: &mut Client| {
        decode::<p::CaptureMeta>(&c.call(Op::CaptureStart, &[]).unwrap())
            .unwrap()
            .capture_id
    };
    let tap = |c: &mut Client, x, y| {
        c.call(Op::InputTap, &payload(p::InputTap { x, y, hold_ms: 60 }))
            .unwrap();
    };
    let rgb = |c: u32| (((c >> 8) & 0xf800) | ((c >> 5) & 0x7e0) | ((c >> 3) & 31)) as u16;
    let old = capture(&mut c);
    assert_eq!(c.pixel(old, 47, 118), rgb(0xffb854));
    assert_eq!(c.pixel(old, 31, 158), rgb(0x10202c));
    assert_eq!(c.pixel(old, 32, 158), rgb(0x26495a));
    assert_eq!(c.pixel(old, 447, 158), rgb(0x26495a));
    assert_eq!(c.pixel(old, 448, 158), rgb(0x10202c));
    assert_eq!(c.pixel(old, 306, 298), 0xf800);
    assert_eq!(c.pixel(old, 124, 174), rgb(0x55d4ba));
    tap(&mut c, 100, 155);
    assert_eq!(c.node(2).1, "1 / 12");
    tap(&mut c, 306, 298);
    assert_eq!(c.node(2).1, "2 / 12");
    tap(&mut c, 144, 428);
    assert_eq!(c.node(5).1, "Gain  25%");
    assert_eq!(c.pixel(old, 47, 118), rgb(0xffb854));
    c.call(Op::CaptureEnd, &payload(p::CaptureEnd { capture_id: old }))
        .unwrap();
    let new = capture(&mut c);
    assert_eq!(c.pixel(new, 47, 118), rgb(0x182f40));
    assert_eq!(c.pixel(new, 79, 118), rgb(0xffb854));
    assert_eq!(c.pixel(new, 79, 258), rgb(0x82acb8));
    assert_eq!(c.pixel(new, 124, 174), rgb(0x182f40));
    assert_eq!(c.pixel(new, 79, 322), rgb(0x10202c));
    c.call(Op::CaptureEnd, &payload(p::CaptureEnd { capture_id: new }))
        .unwrap();
}

#[test]
fn canvas_wait_wakes_on_both_edges_and_freezes_last_pixels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("touch.ts");
    fs::write(
        &path,
        r##"import { open } from "@embedts/sdk/display";
       import { readTouch } from "@embedts/sdk/device";
       export async function main(): Promise<void> {
          const screen=open(); screen.begin("#000"); await screen.present();
          for(let i=0;i<8;i++) {
            const t=await readTouch(3000);
            if(t.releases===1 && !t.pressed && t.presses===1) {
              screen.begin();screen.fillCircle(t.endX,t.endY,3,"#0f0");await screen.present();break;
            }
          }
          screen.close();
       }"##,
    )
    .unwrap();
    let (_dev, addr) = start(&root, &path);
    let mut c = Client::connect(&addr);
    let tap = |x| {
        payload(p::InputTap {
            x,
            y: 18,
            hold_ms: 40,
        })
    };
    assert_eq!(
        c.call(Op::InputTap, &tap(480)),
        Err(Status::InvalidArgument)
    );
    c.call(Op::InputTap, &tap(21)).unwrap();
    let meta: p::CaptureMeta = decode(&c.call(Op::CaptureStart, &[]).unwrap()).unwrap();
    assert_eq!(c.pixel(meta.capture_id, 21, 18), 0x07e0);
    assert_eq!(c.pixel(meta.capture_id, 0, 0), 0);
    assert_eq!(c.call(Op::InputTap, &tap(21)), Err(Status::Unsupported));
}
