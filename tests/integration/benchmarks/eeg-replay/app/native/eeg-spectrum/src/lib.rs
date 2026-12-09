#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use base64::{Engine, engine::general_purpose::STANDARD};

const DECIMATION: usize = 5;
const FIR_TAPS: usize = 101;
const WINDOW: usize = 200;
const HOP: usize = 100;
const BINS: usize = 61;
const BANDS: [(usize, usize); 5] = [(1, 8), (8, 16), (16, 26), (22, 32), (26, 60)];

/// Decode interleaved, signed ADS1299 words for the two replay channels.
pub fn decode_samples(encoded: &str, frames: u32) -> Result<Vec<f64>, &'static str> {
    const MICROVOLTS_PER_LSB: f64 = 4_500_000.0 / (24.0 * 8_388_608.0);
    // Two 24-bit samples encode to eight Base64 characters per frame.
    if (frames as usize).checked_mul(8) != Some(encoded.len()) {
        return Err("unexpected EEG chunk length");
    }
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "invalid EEG sample encoding")?;
    let (words, remainder) = bytes.as_chunks::<3>();
    if !remainder.is_empty() || words.len() / 2 != frames as usize || words.len() % 2 != 0 {
        return Err("unexpected EEG sample count");
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(words.len())
        .map_err(|_| "EEG sample allocation failed")?;
    for &[high, middle, low] in words {
        let sign = ((high as i8) >> 7) as u8;
        let code = i32::from_be_bytes([sign, high, middle, low]);
        samples.push(f64::from((f64::from(code) * MICROVOLTS_PER_LSB) as f32));
    }
    Ok(samples)
}

const SIGMA_WINDOW: usize = 20;
const SIGMA_SECTIONS: [[f64; 5]; 2] = [
    [
        0.02008336556421126,
        0.04016673112842251,
        0.02008336556421126,
        -1.0288602219864948,
        0.782949500977218,
    ],
    [1.0, -2.0, 1.0, -1.3554379512004324, 0.8191480258395678],
];

fn filter_sigma<'a>(samples: impl Iterator<Item = &'a mut f32>, [b0, b1, b2, a1, a2]: [f64; 5]) {
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for sample in samples {
        let x = f64::from(*sample);
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        *sample = y as f32;
        (x1, x2, y1, y2) = (x, x1, y, y1);
    }
}

pub fn sigma_envelopes(
    input: &[f64],
    origin: u32,
    start: u32,
    end: u32,
    through: u32,
) -> Result<Vec<f64>, &'static str> {
    let (origin, start, end, through) = (
        origin as usize,
        start as usize,
        end as usize,
        through as usize,
    );
    if !(origin <= start && start <= end && end <= through)
        || ![start, end, through]
            .iter()
            .all(|&frame| (frame - origin).is_multiple_of(DECIMATION))
    {
        return Err("invalid Sigma page bounds");
    }
    let frames = input
        .get(origin..through)
        .ok_or("Sigma page exceeds the recording")?;
    let first = (start - origin) / DECIMATION;
    let last = (end - origin) / DECIMATION;
    if last - first < SIGMA_WINDOW {
        return Ok(Vec::new());
    }

    let groups = frames.chunks_exact(DECIMATION);
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(groups.len())
        .map_err(|_| "Sigma page allocation failed")?;
    let mut sum = 0.0;
    for group in groups {
        let mean =
            (group.iter().fold(0.0, |total, &value| total + value) / DECIMATION as f64) as f32;
        samples.push(mean);
        sum += f64::from(mean);
    }
    let mean = sum / samples.len() as f64;
    for sample in &mut samples {
        *sample = (f64::from(*sample) - mean) as f32;
    }
    // SOS state stays binary64. The samples round to binary32 between sections.
    for section in SIGMA_SECTIONS {
        filter_sigma(samples.iter_mut(), section);
    }
    for section in SIGMA_SECTIONS {
        filter_sigma(samples.iter_mut().rev(), section);
    }

    let windows = samples[first..last].chunks_exact(SIGMA_WINDOW);
    let mut output = Vec::new();
    output
        .try_reserve_exact(windows.len())
        .map_err(|_| "Sigma output allocation failed")?;
    for window in windows {
        let squares = window.iter().fold(0.0, |squares, &sample| {
            let value = f64::from(sample);
            squares + value * value
        });
        output.push(libm::sqrt(squares / SIGMA_WINDOW as f64));
    }
    Ok(output)
}

pub fn fir_decimate(samples: &[f32], taps: &[f32]) -> Result<Vec<f32>, &'static str> {
    let taps: &[f32; FIR_TAPS] = taps.try_into().map_err(|_| "expected 101 FIR taps")?;
    let mut filtered = Vec::new();
    filtered
        .try_reserve_exact(samples.len().div_ceil(DECIMATION))
        .map_err(|_| "FIR output allocation failed")?;
    let half = FIR_TAPS / 2;
    for center in (0..samples.len()).step_by(DECIMATION) {
        let start = center.saturating_sub(half);
        let end = (center + half + 1).min(samples.len());
        let first_tap = start + half - center;
        let value = taps[first_tap..]
            .iter()
            .zip(&samples[start..end])
            .map(|(tap, sample)| tap * sample)
            .sum();
        filtered.push(value);
    }
    Ok(filtered)
}

fn periodogram(
    samples: &[f32],
    hann: &[f32; WINDOW],
    factors: &[f32; BINS],
    scale: f32,
) -> [f32; 5] {
    let mean = samples.iter().sum::<f32>() / WINDOW as f32;
    let window: [f32; WINDOW] = core::array::from_fn(|i| (samples[i] - mean) * hann[i]);
    let mut powers = [0.0; BINS];
    for (power, &factor) in powers[1..].iter_mut().zip(&factors[1..]) {
        let (mut prev, mut prev2) = (0.0, 0.0);
        for &value in &window {
            let next = value + factor * prev - prev2;
            prev2 = prev;
            prev = next;
        }
        *power = (prev * prev + prev2 * prev2 - factor * prev * prev2).max(0.0) * scale;
    }
    BANDS.map(|(lo, hi)| powers[lo..=hi].iter().sum())
}

pub fn welch(
    filtered: &[f32],
    hann: &[f32],
    factors: &[f32],
    scale: f32,
) -> Result<Vec<f32>, &'static str> {
    let hann = hann
        .try_into()
        .map_err(|_| "expected 200 Hann coefficients")?;
    let factors = factors
        .try_into()
        .map_err(|_| "expected 61 Goertzel factors")?;
    let windows = filtered.windows(WINDOW).step_by(HOP);
    let mut output = Vec::new();
    output
        .try_reserve_exact(windows.len() * BANDS.len())
        .map_err(|_| "Welch output allocation failed")?;
    let mut previous = None;
    for samples in windows {
        let bands = periodogram(samples, hann, factors, scale);
        output.extend(previous.map_or(bands, |prev: [f32; 5]| {
            core::array::from_fn(|index| (prev[index] + bands[index]) * 0.5)
        }));
        previous = Some(bands);
    }
    Ok(output)
}
