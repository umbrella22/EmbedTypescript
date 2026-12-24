import { computed, reactive, trackChanges } from "@embedts/sdk/view";
import type { Frame } from "@embedts/sdk/display";
import { green, gold, blue, red, bg, roundSigned } from "./theme";
import { horizon } from "./components/attitude";
import { tape } from "./components/tape";
import { dial } from "./components/dial";
import { Heading, AttitudeReadings, MeterBackground, Meter, Status, Footer, Metric } from "./components/readouts";
import { chart } from "./components/chart";

// Each comparison observes its inputs even on a forced repaint.
const attitude = trackChanges();
const speed = trackChanges();
const altitude = trackChanges();
const heading = trackChanges();
const power = trackChanges();
const readings = trackChanges();
const footer = trackChanges();

const panel = reactive({
  airspeed: 0, altitude: 0, climb: 0, headingDegrees: 0, batteryPercent: 0, voltageTenths: 0,
});

const speedText = computed(() => `${panel.airspeed}`);
const groundText = computed(() => `GS ${panel.airspeed - 3}`);
const altitudeText = computed(() => `${panel.altitude}`);
const climbMagnitude = computed(() => Math.abs(panel.climb));
const climbText = computed(() =>
  `${panel.climb >= 0 ? "+" : "-"}${Math.floor(climbMagnitude() / 10)}.${climbMagnitude() % 10}`);
const headingText = computed(() =>
  `${panel.headingDegrees < 10 ? "00" : panel.headingDegrees < 100 ? "0" : ""}${panel.headingDegrees}°`);
const batteryText = computed(() => `${panel.batteryPercent}%`);
const voltageText = computed(() => `${Math.floor(panel.voltageTenths / 10)}.${panel.voltageTenths % 10}V`);

// Private to the PFD host. A normal display v1 owner receives all panels.
export function replay(ctx: Frame, scenario: number, step: number, panels: boolean, retainRates: boolean): void {
  const t = step / 10;
  let roll = 18 * Math.sin(t * 0.85),
    pitch = 2 + 7 * Math.sin(t * 0.55),
    hdg = roundSigned(270 + t * 6) % 360;
  let ias = roundSigned(64 + 5 * Math.sin(t * 0.4)),
    alt = roundSigned(148 + 18 * Math.sin(t * 0.25)),
    vsi = roundSigned(28 * Math.cos(t * 0.25));
  let slip = roundSigned(2 * Math.sin(t * 1.1)),
    thr = 72,
    bat = 86,
    g = 100 + roundSigned(22 * Math.abs(Math.sin(t * 0.85)));
  if (scenario === 1) {
    roll = 58 * Math.sin(t * 2.2);
    pitch = 29 * Math.cos(t * 1.8);
    hdg = roundSigned(t * 36) % 360;
    ias = roundSigned(86 + 32 * Math.sin(t * 1.4));
    alt = roundSigned(220 + 65 * Math.sin(t));
    vsi = roundSigned(74 * Math.cos(t));
    slip = roundSigned(5.76 * Math.sin(t * 3));
    thr = roundSigned(56 + 38 * Math.sin(t * 1.3));
    g = 110 + roundSigned(210 * Math.abs(Math.sin(t * 2.2)));
  } else if (scenario === 2) {
    roll = 48 + 4.5 * Math.sin(3 * t);
    pitch = 32 + 3 * Math.cos(2.4 * t);
    hdg = 274;
    ias = roundSigned(18 + 2 * Math.sin(t * 2));
    alt = 148;
    vsi = -42;
    slip = 0;
    bat = 14;
    g = 260;
  } else if (scenario === 4) {
    roll = 0;
    pitch = 0;
    hdg = 274;
    ias = 62 + (Math.floor(step / 12) % 3);
    alt = 150 + (Math.floor(step / 12) % 2);
    vsi = 0;
    slip = 0;
    g = 100;
  }
  const warn = Math.abs(roll) >= 45 || Math.abs(pitch) >= 28 || bat <= 20,
    bc = bat <= 20 ? red : green;
  const full = !panels || step === 0;
  const blink = warn && step % 16 < 11;
  if (attitude(roll, pitch, slip, warn, blink) || full) {
    horizon(ctx, roll, pitch, slip, scenario === 3, warn, step);
  }
  panel.airspeed = ias;
  panel.altitude = alt;
  panel.climb = vsi;

  if (speed(ias) || full) tape(ctx, false, ias, vsi, speedText(), groundText());
  if (altitude(alt, vsi) || full) tape(ctx, true, alt, vsi, altitudeText(), climbText());
  panel.headingDegrees = hdg;
  panel.batteryPercent = bat;
  if (heading(hdg, warn, bat) || full) {
    const badge = scenario === 1 ? gold : scenario === 4 ? blue : green;
    <Heading heading={hdg} visible={true} caption={headingText()}
      mode={scenario === 1 ? "ACRO" : scenario === 4 ? "HOLD" : "STAB"} badge={badge} warning={warn}
      indicator={batteryText()} color={bc} status={green} level={Math.floor(bat / 5)} />;
  }
  const v = 102 + roundSigned(bat * 0.24);
  panel.voltageTenths = v;
  const refreshPower = power(bat, thr) || full;
  const refreshReadings = scenario === 1 ? step % 2 === 0 : readings(roll, pitch, g) || refreshPower;
  if (refreshReadings || full) {
    ctx.fillRect(0, 200, 240, 94, bg);
    if (scenario === 1) chart(ctx, step);
    else {
      <AttitudeReadings valid={true} roll={roll} pitch={pitch} load={g} />;
      if (scenario === 2) {
        <Metric x={4} y={248} name="THR" value={`${thr}%`} color={gold} />;
        <Metric x={82} y={248} name="BATTERY" value={voltageText()} color={bc} />;
        <Metric x={160} y={248} name="GPS / RF" value="14 SAT" color={green} />;
      } else if (!retainRates || refreshPower) {
        <MeterBackground />;
        <Meter y={251} name="THR" x={76} value={`${thr}%`} width={thr} color={gold} valid={true} />;
        <Meter y={270} name="BAT" x={76} value={voltageText()} width={bat} color={bc} valid={true} />;
        dial(ctx, thr, `${thr}`);
        <Status y={252} label="GPS 14" color={green} />;
        <Status y={264} label="IMU OK" color={blue} />;
        <Status y={276} label="RF -62" color={bc} />;
      }
    }
  }
  if (footer(bat) || full) {
    <Footer left="GPS 14 SAT" middle="LINK 98%" right={voltageText()} x={201} value="03:42" />;
  }
}
