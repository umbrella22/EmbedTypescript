import type { Draw, Frame } from "@embedts/sdk/display";
import { green, gold, red, bg, roundSigned } from "./theme";
import { horizon } from "./components/attitude";
import { tape } from "./components/tape";
import { dial } from "./components/dial";
import { Heading, AttitudeReadings, MeterBackground, Meter, Status, Footer } from "./components/readouts";

type Readings = Awaited<ReturnType<typeof import("@pfd/board/sensors").snapshot>>;

// Simulated side tapes. This board has no airspeed or altitude service.
function demoTapes(ctx: Frame, frame: number): void {
  const t = frame * 6.283185307179586 / 480;
  const speed = roundSigned(64 + 5 * Math.sin(t));
  const altitude = roundSigned(148 + 18 * Math.sin(t));
  const climb = roundSigned(28 * Math.cos(t));
  const magnitude = Math.abs(climb);
  tape(ctx, false, speed, climb, `${speed}`, `GS ${speed - 3}`);
  tape(ctx, true, altitude, climb, `${altitude}`,
    `${climb >= 0 ? "+" : "-"}${Math.floor(magnitude / 10)}.${magnitude % 10}`);
}

function Climate(p: { valid: boolean; temp: number; rh: number }): Draw {
  const magnitude = Math.abs(p.temp);
  const label = `${p.temp < 0 ? "-" : ""}${Math.floor(magnitude / 10)}.${magnitude % 10}C`;
  const heat = Math.min(99, Math.max(1, Math.floor(p.temp / 5)));
  <MeterBackground />;
  <Meter y={251} name="TEMP" x={68} value={label} width={heat} color={gold} valid={p.valid} />;
  <Meter y={270} name="RH" x={68} value={`${p.rh}%`} width={Math.max(1, p.rh)} color={green} valid={p.valid} />;
}

export function dashboard(ctx: Frame, data: Readings, frame: number): void {
  const roll = data.roll / 10;
  const pitch = data.pitch / 10;
  const slip = Math.max(-6, Math.min(6, roundSigned(data.yawRate / 12)));
  const warning = Math.abs(roll) >= 45 || Math.abs(pitch) >= 28;
  const compass = data.mag && data.imu && Math.abs(roll) < 15 && Math.abs(pitch) < 15;
  const degrees = data.heading;
  const caption = `${degrees < 10 ? "00" : degrees < 100 ? "0" : ""}${degrees}°`;

  if (data.imu) {
    horizon(ctx, roll, pitch, slip, false, warning, frame);
  } else {
    ctx.fillRect(42, 28, 156, 172, bg);
    ctx.text(73, 105, "IMU OFFLINE", { fontSize: 16, color: gold });
  }
  demoTapes(ctx, frame);

  <Heading heading={degrees} visible={compass} caption={caption}
    mode="LIVE" badge={green} warning={warning} indicator="RH" color={green}
    status={data.climate ? green : red} level={data.climate ? Math.max(1, Math.floor(data.rh / 5)) : 1} />;
  <rect x={0} y={200} width={240} height={94} fill={bg} />;
  <AttitudeReadings valid={data.imu} roll={roll} pitch={pitch} load={data.load} />;
  <Climate valid={data.climate} temp={data.temp} rh={data.rh} />;

  dial(ctx, data.rh, data.climate ? `${data.rh}` : "--");
  <Status y={252} label="MAG" color={data.mag ? green : red} />;
  <Status y={264} label="IMU" color={data.imu ? green : red} />;
  <Status y={276} label="TEMP/RH" color={data.climate ? green : red} />;
  <Footer left="SIM IAS/ALT" middle={compass ? "MAG RAW" : data.mag ? "LEVEL" : "NO MAG"}
    right="GYRO Z" x={193} value={data.imu ? `${data.yawRate}°/s` : "--"} />;
}
