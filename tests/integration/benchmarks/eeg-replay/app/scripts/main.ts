import { open, rgb, type Screen } from "@dango/sdk/display";
import { at, boolArg } from "@dango/sdk/game";
import { f32, f32Buffer, u32, type F32, type F32Buffer, type U32 } from "@dango/sdk/numeric";
import { nowMs, print, sleep } from "@dango/sdk/system";
import { request } from "@dango/sdk/native";
import {
  decode_samples as decodeSamples, fir_decimate as rustFir,
  sigma_envelopes as sigmaEnvelopes, welch as rustWelch,
} from "rust:eeg-spectrum";

interface Spectrum {
  fir: F32Buffer;
  hann: F32Buffer;
  factors: F32Buffer;
  scale: F32;
}

interface Reference {
  fp1: number[];
  fp2: number[];
  gate: number[];
  bands: number[][];
}

const frames = 10000;
const pageFrames = 4500;
const marginFrames = 1500;
const windowFrames = 100;
const periodMs = 200;
const tapCount = 101;
const fftWindow = 200;
const threshold = 19;
const history = 52;
const pi = 3.141592653589793;
const lsbUv = 4500000 / (24 * 8388608);
const assetRoot = "/data/apps/eeg-replay-ts/recording/";

const bg = rgb(0x080d15);
const card = rgb(0x101926);
const grid = rgb(0x263344);
const ink = rgb(0xeaf1f8);
const muted = rgb(0x97abbf);
const cyan = rgb(0x22d3ee);
const orange = rgb(0xfb923c);
const gateLine = rgb(0x936543);
const bandNames = ["Delta", "Theta", "Alpha", "Sigma", "Beta"];

function microvolts(word: number): number {
  if (word < 0 || word >= 16777216 || Math.floor(word) !== word) {
    throw new Error("invalid ADS1299 channel word");
  }
  const signed = word >= 8388608 ? word - 16777216 : word;
  return Math.fround(signed * lsbUv);
}

function besselI0(x: number): number {
  let sum = 1;
  let term = 1;
  for (let k = 1; k < 20; k++) {
    const t = x / (2 * k);
    term = term * (t * t);
    sum += term;
  }
  return sum;
}

function initSpectrum(): Spectrum {
  const fir = f32Buffer(u32(tapCount));
  const hann = f32Buffer(u32(fftWindow));
  const factors = f32Buffer(u32(61));
  const normalizer = besselI0(5);
  let sum = f32(0);
  for (let i = 0; i < tapCount; i++) {
    const x = i - 50;
    const s = x === 0 ? 0.2 : Math.sin(0.2 * pi * x) / (pi * x);
    const r = x / 50;
    const coefficient = f32(s * besselI0(5 * Math.sqrt(1 - r * r)) / normalizer);
    fir.push(coefficient);
    sum = f32.add(sum, coefficient);
  }
  for (let i = u32(0); u32.lt(i, fir.length); i = u32.add(i, u32(1))) {
    fir.set(i, f32.div(fir.get(i), sum));
  }
  let hannSum = f32(0);
  for (let i = 0; i < fftWindow; i++) {
    const h = f32(0.5 - 0.5 * Math.cos(2 * pi * i / (fftWindow - 1)));
    hann.push(h);
    hannSum = f32.add(hannSum, h);
  }
  for (let k = 0; k <= 60; k++) factors.push(f32(2 * Math.cos(2 * pi * k / fftWindow)));
  const denom = f32.mul(f32.mul(f32.mul(hannSum, hannSum), f32(2)), f32(1.5));
  const scale = f32.div(f32(4), denom);
  return { fir, hann, factors, scale };
}

function lowpass(input: F32Buffer, fir: F32Buffer): F32Buffer {
  const length = input.length;
  const result = f32Buffer(u32(Math.floor((u32.toNumber(length) + 4) / 5)));
  for (let center = u32(0); u32.lt(center, length); center = u32.add(center, u32(5))) {
    const start = u32.saturatingSub(center, u32(50));
    const end = u32.min(length, u32.add(center, u32(51)));
    let tap = u32.sub(u32.add(start, u32(50)), center);
    let sum = f32(0);
    for (let sample = start; u32.lt(sample, end); sample = u32.add(sample, u32(1))) {
      const product = f32.mul(fir.get(tap), input.get(sample));
      sum = f32.add(sum, product);
      tap = u32.add(tap, u32(1));
    }
    result.push(sum);
  }
  return result;
}

function periodogram(filtered: F32Buffer, end: U32, spectrum: Spectrum): F32Buffer {
  const size = u32(fftWindow);
  const start = u32.sub(end, size);
  let sum = f32(0);
  for (let i = start; u32.lt(i, end); i = u32.add(i, u32(1))) {
    sum = f32.add(sum, filtered.get(i));
  }
  const mean = f32.div(sum, f32.fromU32(size));
  const window = f32Buffer(size);
  for (let i = u32(0); u32.lt(i, size); i = u32.add(i, u32(1))) {
    const centered = f32.sub(filtered.get(u32.add(start, i)), mean);
    window.push(f32.mul(centered, spectrum.hann.get(i)));
  }
  const powers = f32Buffer(u32(61));
  powers.push(f32(0));
  for (let bin = u32(1); u32.lt(bin, u32(61)); bin = u32.add(bin, u32(1))) {
    const factor = spectrum.factors.get(bin);
    let prev = f32(0);
    let prev2 = f32(0);
    for (let i = u32(0); u32.lt(i, size); i = u32.add(i, u32(1))) {
      const next = f32.sub(f32.add(window.get(i), f32.mul(factor, prev)), prev2);
      prev2 = prev;
      prev = next;
    }
    const energy = f32.add(f32.mul(prev, prev), f32.mul(prev2, prev2));
    const cross = f32.mul(f32.mul(factor, prev), prev2);
    powers.push(f32.mul(f32.max(f32(0), f32.sub(energy, cross)), spectrum.scale));
  }
  const bounds = [u32(1), u32(8), u32(8), u32(16), u32(16),
    u32(26), u32(22), u32(32), u32(26), u32(60)];
  const bands = f32Buffer(u32(5));
  for (let i = 0; i < bounds.length; i += 2) {
    let band = f32(0);
    const hi = at(bounds, i + 1);
    for (let j = at(bounds, i); u32.le(j, hi); j = u32.add(j, u32(1))) {
      band = f32.add(band, powers.get(j));
    }
    bands.push(band);
  }
  return bands;
}

function welch(filtered: F32Buffer, spectrum: Spectrum): F32Buffer {
  const powers = f32Buffer(u32(95));
  const bandCount = u32(5);
  let previous = periodogram(filtered, u32(fftWindow), spectrum);
  for (let band = u32(0); u32.lt(band, bandCount); band = u32.add(band, u32(1))) {
    powers.push(previous.get(band));
  }
  for (let stop = u32(300); u32.le(stop, filtered.length); stop = u32.add(stop, u32(100))) {
    const current = periodogram(filtered, stop, spectrum);
    for (let band = u32(0); u32.lt(band, bandCount); band = u32.add(band, u32(1))) {
      powers.push(f32.mul(f32.add(previous.get(band), current.get(band)), f32(0.5)));
    }
    previous = current;
  }
  return powers;
}

function oneDecimal(value: number): number {
  return Math.floor(value * 10 + 0.5) / 10;
}

function background(screen: Screen): void {
  screen.begin(bg);
  screen.text(22, 17, "EEG Replay", { fontSize: 24, color: ink });
  screen.text(336, 19, "500 SPS / 1x", { fontSize: 20, color: muted });
  screen.fillRoundRect(12, 58, 456, 194, 12, card);
  screen.fillRoundRect(12, 264, 456, 162, 12, card);
  screen.text(25, 274, "Fp1 Band Power", { fontSize: 20, color: ink });
  screen.text(376, 274, "uV^2", { fontSize: 20, color: muted });
  for (let i = 0; i < bandNames.length; i++) {
    screen.text(25, 304 + i * 22, at(bandNames, i), { fontSize: 20, color: ink });
  }
}

function draw(
  screen: Screen, index: number, fp1: number[], fp2: number[], bands: number[],
): void {
  screen.begin();
  screen.fillRect(24, 68, 432, 172, card);
  screen.text(25, 71, "Sigma 11-16 Hz", { fontSize: 16, color: ink });
  const v1 = at(fp1, index);
  const v2 = at(fp2, index);
  const lit = v1 >= threshold;
  screen.fillRoundRect(153, 68, 95, 23, 6, lit ? orange : grid);
  screen.text(172, 71, "SPINDLE", { fontSize: 16, color: lit ? bg : ink });
  screen.text(264, 69, "Fp1 " + oneDecimal(v1), { fontSize: 20, color: cyan });
  screen.text(361, 69, "Fp2 " + oneDecimal(v2), { fontSize: 20, color: orange });

  const first = Math.max(0, index + 1 - history);
  let top = 40;
  for (let i = first; i <= index; i++) top = Math.max(top, Math.max(at(fp1, i), at(fp2, i)));
  top = -40 * Math.floor(-top / 40);
  for (let i = 0; i <= 4; i++) {
    const y = 104 + 32 * i;
    screen.line(53, y, 448, y, grid);
  }
  for (let i = 1; i <= 4; i++) screen.line(53 + 79 * i, 104, 53 + 79 * i, 232, grid);
  screen.text(26, 96, "" + top, { fontSize: 16, color: muted });
  screen.text(26, 219, "0", { fontSize: 16, color: muted });
  const limitY = 232 - Math.floor(128 * threshold / top);
  for (let x = 53; x < 448; x += 12) screen.line(x, limitY, x + 5, limitY, gateLine);
  for (let channel = 0; channel < 2; channel++) {
    const values = channel === 0 ? fp2 : fp1;
    const color = channel === 0 ? orange : cyan;
    let lastY = 232 - Math.floor(128 * at(values, first) / top);
    let lastX = 448 - Math.floor(395 * (index - first) / (history - 1));
    for (let i = first + 1; i <= index; i++) {
      const y = 232 - Math.floor(128 * at(values, i) / top);
      const x = 448 - Math.floor(395 * (index - i) / (history - 1));
      screen.line(lastX, lastY, x, y, color);
      lastY = y;
      lastX = x;
    }
    screen.fillCircle(lastX, lastY, 2, color);
  }

  // Power changes once per second. Retain it across the four intervening frames.
  if (index === 0 || (index >= 9 && (index + 1) % 5 === 0)) {
    screen.fillRect(98, 304, 358, 108, card);
    let maximum = 1;
    for (const p of bands) maximum = Math.max(maximum, p);
    for (let i = 0; i < bandNames.length; i++) {
      const y = 304 + i * 22;
      screen.fillRoundRect(100, y + 7, 256, 7, 3, grid);
      const p = at(bands, i);
      const width = Math.floor(256 * p / maximum);
      if (width > 0) screen.fillRect(100, y + 7, width, 7, i === 3 ? orange : cyan);
      screen.text(376, y, index < 9 ? "--" : "" + oneDecimal(p), { fontSize: 20, color: ink });
    }
  }
  screen.fillRect(22, 432, 434, 31, bg);
  const complete = index + 1 === frames / windowFrames;
  screen.text(22, 437, oneDecimal((index + 1) / 5) + " / 20 s", { fontSize: 20, color: ink });
  screen.text(364, 437, complete ? "Complete" : "Preload", { fontSize: 20, color: muted });
}

function summarize(samples: number[]): string {
  samples.sort((a, b) => a - b);
  const last = samples.length - 1;
  return "" + at(samples, Math.floor(last / 2)) + "/" +
    at(samples, Math.floor((samples.length * 95 + 99) / 100) - 1) + "/" + at(samples, last);
}

function compare(fp1: number[], fp2: number[], power: number[][], reference: Reference): void {
  if (reference.fp1.length !== fp1.length || reference.fp2.length !== fp2.length ||
      reference.gate.length !== fp1.length || reference.bands.length !== power.length) {
    throw new Error("invalid Rust reference length");
  }
  let rmsMax = 0;
  let bandMax = 0;
  let rmsDifferent = 0;
  let gateDifferent = 0;
  let bandDifferent = 0;
  let lit = 0;
  for (let i = 0; i < fp1.length; i++) {
    const left = at(fp1, i);
    const right = at(fp2, i);
    const leftRef = at(reference.fp1, i);
    const rightRef = at(reference.fp2, i);
    rmsMax = Math.max(rmsMax, Math.max(Math.abs(left - leftRef), Math.abs(right - rightRef)));
    if (Math.fround(left) !== Math.fround(leftRef)) rmsDifferent++;
    if (Math.fround(right) !== Math.fround(rightRef)) rmsDifferent++;
    const gate = left >= threshold ? 1 : 0;
    lit += gate;
    if (gate !== at(reference.gate, i)) gateDifferent++;
  }
  for (let i = 0; i < power.length; i++) {
    const actual = at(power, i);
    const expected = at(reference.bands, i);
    for (let band = 0; band < bandNames.length; band++) {
      const delta = Math.abs(at(actual, band) - Math.fround(at(expected, band)));
      bandMax = Math.max(bandMax, delta);
      if (delta !== 0) bandDifferent++;
    }
  }
  print("eeg.compare windows=" + fp1.length + " band_hops=" + power.length + " lit=" + lit +
    " rms_f32_diff=" + rmsDifferent + " gate_diff=" + gateDifferent + " band_f32_diff=" + bandDifferent);
  print("eeg.error rms_max_uv=" + rmsMax + " band_max_uv2=" + bandMax);
  if (gateDifferent !== 0 || rmsMax > 0.00001 || bandMax > 0.001) {
    throw new Error("EEG replay differs from the Rust reference");
  }
}

export async function main(): Promise<void> {
  const screen = open();
  try {
    if (screen.info().width !== 480 || screen.info().height !== 480) {
      throw new Error("EEG replay requires a 480 × 480 panel");
    }
    background(screen);
    screen.text(22, 437, "Loading recording", { fontSize: 20, color: ink });
    if (!(await screen.present())) throw new Error("missing EEG loading frame");

    const input1: number[] = [];
    const input2: number[] = [];
    const preloadStart = nowMs();
    const packed = (await request("storage.exists", JSON.stringify([assetRoot + "0.b64"]))) as boolean;
    const chunkFrames = packed ? 5000 : 2000;
    const extension = packed ? ".b64" : ".json";
    let readMs = 0;
    let parseMs = 0;
    let decodeMs = 0;
    for (let start = 0; start < frames; start += chunkFrames) {
      const file = assetRoot + start + extension;
      const readStart = nowMs();
      const text = (await request("storage.read_text", JSON.stringify([file]))) as string;
      const parseStart = nowMs();
      const chunk = packed ? decodeSamples(text, u32(chunkFrames)) : (JSON.parse(text) as number[]);
      if (chunk.length !== chunkFrames * 2) throw new Error("unexpected EEG chunk length");
      const decodeStart = nowMs();
      readMs += parseStart - readStart;
      parseMs += decodeStart - parseStart;
      for (let i = 0; i < chunk.length; i += 2) {
        const left = at(chunk, i);
        const right = at(chunk, i + 1);
        input1.push(packed ? left : microvolts(left));
        input2.push(packed ? right : microvolts(right));
      }
      decodeMs += nowMs() - decodeStart;
    }
    const loadMs = nowMs() - preloadStart;
    const fp1: number[] = [];
    const fp2: number[] = [];
    const powers: number[][] = [];
    let sigmaMs = 0;
    for (let start = 0; start < frames; start += pageFrames) {
      const pageStart = nowMs();
      const end = Math.min(start + pageFrames, frames);
      const origin = Math.max(0, start - marginFrames);
      const through = Math.min(end + marginFrames, frames);
      for (const value of sigmaEnvelopes(input1, u32(origin), u32(start), u32(end), u32(through))) {
        fp1.push(value);
      }
      for (const value of sigmaEnvelopes(input2, u32(origin), u32(start), u32(end), u32(through))) {
        fp2.push(value);
      }
      const pageMs = nowMs() - pageStart;
      sigmaMs += pageMs;
      print("eeg.page range=" + start + ".." + end + " sigma_ms=" + pageMs);
      await sleep(0);
    }

    const setupStart = nowMs();
    const samples = f32Buffer(u32(input1.length));
    for (const value of input1) samples.push(f32(value));
    const spectrum = initSpectrum();
    const setupMs = nowMs() - setupStart;
    const useTypedTs = boolArg("ts_spectrum", false);
    const firStart = nowMs();
    // The 3 s page margins cover the 2 s windows, previous hop and 50-tap
    // half-width. Adjacent pages therefore share the same decimated samples.
    const filtered = useTypedTs ? lowpass(samples, spectrum.fir) : rustFir(samples, spectrum.fir);
    const firMs = nowMs() - firStart;
    const powerStart = nowMs();
    const bands = useTypedTs ? welch(filtered, spectrum)
      : rustWelch(filtered, spectrum.hann, spectrum.factors, spectrum.scale);
    const powerMs = nowMs() - powerStart;
    for (let i = u32(0); u32.lt(i, bands.length); i = u32.add(i, u32(5))) {
      const window: number[] = [];
      for (let band = u32(0); u32.lt(band, u32(5)); band = u32.add(band, u32(1))) {
        window.push(f32.toNumber(bands.get(u32.add(i, band))));
      }
      powers.push(window);
    }
    print("eeg.dsp spectrum=" + (useTypedTs ? "ts_f32" : "rust") + " sigma_ms=" + sigmaMs +
      " setup_ms=" + setupMs + " fir_ms=" + firMs + " welch_ms=" + powerMs);
    print("eeg.ready frames=" + frames + " preload_ms=" + (nowMs() - preloadStart) +
      " load_decode_ms=" + loadMs + " storage_read_ms=" + readMs +
      " " + (packed ? "sample_decode_ms=" : "json_parse_ms=") + parseMs +
      " " + (packed ? "channel_split_ms=" : "adc_decode_ms=") + decodeMs);

    const drawMs: number[] = [];
    const presentMs: number[] = [];
    const cadenceMs: number[] = [];
    const began = nowMs();
    let firstPresent = 0;
    let lastPresent = 0;
    let missed = 0;
    for (let i = 0; i < fp1.length; i++) {
      const deadline = began + (i + 1) * periodMs;
      const delay = deadline - nowMs();
      if (delay > 0) await sleep(delay);
      const painting = nowMs();
      const powerIndex = Math.floor((i + 1) / 5) - 2;
      const bands = powerIndex < 0 ? [0, 0, 0, 0, 0] : at(powers, powerIndex);
      draw(screen, i, fp1, fp2, bands);
      const submit = nowMs();
      if (!(await screen.present())) throw new Error("missing EEG replay frame");
      const finished = nowMs();
      if (i === 0) firstPresent = finished;
      if (i > 0) cadenceMs.push(finished - lastPresent);
      lastPresent = finished;
      drawMs.push(submit - painting);
      presentMs.push(finished - submit);
      if (finished >= deadline + periodMs) missed++;
    }
    print("eeg.display n=" + fp1.length + " elapsed_ms=" + (lastPresent - began) +
      " span_ms=" + (lastPresent - firstPresent) + " missed=" + missed);
    print("eeg.render draw_p50_p95_max_ms=" + summarize(drawMs) +
      " present_p50_p95_max_ms=" + summarize(presentMs));
    print("eeg.cadence interval_p50_p95_max_ms=" + summarize(cadenceMs));
    const referencePath = assetRoot + "reference.json";
    const referenceText = (await request("storage.read_text", JSON.stringify([referencePath]))) as string;
    compare(fp1, fp2, powers, JSON.parse(referenceText) as Reference);
    print("eeg.done");
    while (true) await sleep(1000);
  } finally {
    screen.close();
  }
}
