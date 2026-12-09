//! Stage sample words and an independent Rust reference for the S31 replay.
use base64::{Engine, engine::general_purpose::STANDARD};
use eeg_dsp::{ads1299, page, recording, sigma};
use std::{env, error::Error, fs, path::Path};

const FRAMES: usize = 10_000;
const CHUNK_FRAMES: usize = 5_000;
const EEG_BYTES_PER_FRAME: usize = 6;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let source = args.next().ok_or("usage: prepare INPUT.eeg APP_DIR")?;
    let app = args.next().ok_or("usage: prepare INPUT.eeg APP_DIR")?;
    if args.next().is_some() {
        return Err("usage: prepare INPUT.eeg APP_DIR".into());
    }
    let bytes = fs::read(source)?;
    let mut check = recording::Check::default();
    check.feed(&bytes);
    let header = check.finish()?;
    if header.frames as usize != FRAMES || header.segment.id != 9 || header.first_frame != 0 {
        return Err("expected the first 20 seconds of segment 9".into());
    }

    let records = bytes[recording::HEADER_BYTES..]
        .as_chunks::<{ ads1299::FRAME_BYTES }>()
        .0;
    let mut pages = page::Pages::new(header.frames);
    let mut crc = page::WindowCrc::default();
    let (mut left, mut right, mut gate, mut bands) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut samples = Vec::with_capacity(FRAMES * EEG_BYTES_PER_FRAME);
    for frame in records {
        pages.push(ads1299::decode(frame)?.eeg_uv());
        samples.extend_from_slice(&frame[3..9]);
        while let Some(input) = pages.take_ready() {
            for window in input.analyse()?.windows {
                crc.record(&window);
                left.push(window.rms[0]);
                right.push(window.rms[1]);
                gate.push(u8::from(sigma::alert_from_fp1_rms(window.rms[0])));
                bands.extend(window.bands);
            }
        }
    }
    let dest = Path::new(&app).join("recording");
    fs::create_dir(&dest)?;
    for (index, chunk) in samples
        .chunks(CHUNK_FRAMES * EEG_BYTES_PER_FRAME)
        .enumerate()
    {
        fs::write(
            dest.join(format!("{}.b64", index * CHUNK_FRAMES)),
            STANDARD.encode(chunk),
        )?;
    }
    fs::write(
        dest.join("reference.json"),
        format!(r#"{{"fp1":{left:?},"fp2":{right:?},"gate":{gate:?},"bands":{bands:?}}}"#),
    )?;
    let [rms_crc, gate_crc, bands_crc] = crc.values();
    println!(
        "frames={} windows={} lit={} band_hops={} rms_crc={rms_crc:08x} gate_crc={gate_crc:08x} bands_crc={bands_crc:08x}",
        records.len(),
        left.len(),
        gate.iter().filter(|&&lit| lit == 1).count(),
        bands.len()
    );
    Ok(())
}
