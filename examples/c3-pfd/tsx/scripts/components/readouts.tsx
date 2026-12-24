import type { Draw } from "@embedts/sdk/display";
import { white, green, gold, blue, red, muted, bg, card, ink, roundSigned, angle } from "../theme";

function compassDirection(index: number): string {
  switch (index) {
    case 0: return "N";
    case 1: return "NE";
    case 2: return "E";
    case 3: return "SE";
    case 4: return "S";
    case 5: return "SW";
    case 6: return "W";
    default: return "NW";
  }
}

export function Metric(p: { x: number; y: number; name: string; value: string; color: number }): Draw {
  <rect x={p.x} y={p.y} width={74} height={40} radius={5} fill={card} />;
  <text x={p.x + 6} y={p.y + 4} text={p.name} fontSize={10} color={muted} />;
  <text x={p.x + 6} y={p.y + 17} text={p.value} fontSize={16} color={p.color} />;
}

export function AttitudeReadings(p: { valid: boolean; roll: number; pitch: number; load: number }): Draw {
  const g = p.load;
  const load = `${Math.floor(g / 100)}.${g % 100 < 10 ? "0" : ""}${g % 100}G`;
  <Metric x={4} y={204} name="ROLL" value={p.valid ? angle(roundSigned(p.roll * 10)) : "--"} color={white} />;
  <Metric x={82} y={204} name="PITCH" value={p.valid ? angle(roundSigned(p.pitch * 10)) : "--"} color={white} />;
  <Metric x={160} y={204} name="G-LOAD" value={p.valid ? load : "--"} color={g > 220 ? gold : blue} />;
}

export function Heading(p: {
  heading: number; visible: boolean; caption: string;
  mode: string; badge: number; warning: boolean;
  indicator: string; color: number; status: number; level: number;
}): Draw {
  const idx = roundSigned(p.heading / 45);
  <rect x={0} y={0} width={240} height={28} fill={bg} />;
  <rect x={4} y={5} width={44} height={18} radius={4} fill={p.warning ? red : p.badge} />;
  <text x={9} y={8} fontSize={10} color={p.warning ? white : ink} text={p.warning ? "WARN" : p.mode} />;
  <text x={65} y={8} fontSize={10} color={muted} text={p.visible ? compassDirection((idx + 7) % 8) : ""} />;
  <text x={148} y={8} fontSize={10} color={muted} text={p.visible ? compassDirection((idx + 1) % 8) : ""} />;
  <rect x={85} y={2} width={56} height={24} radius={5} fill="#183047" />;
  <text x={95} y={4} fontSize={16} color={blue} text={p.visible ? p.caption : "---"} />;
  <rect x={173} y={11} width={6} height={6} radius={3} fill={p.status} />;
  <text x={184} y={8} fontSize={10} color={p.color} text={p.indicator} />;
  <rect x={214} y={10} width={22} height={8} fill="#26384c" />;
  <rect x={215} y={11} width={p.level} height={6} fill={p.status === red ? red : p.color} />;
}

export function MeterBackground(): Draw {
  <rect x={4} y={248} width={112} height={42} radius={5} fill={card} />;
  <rect x={120} y={248} width={114} height={42} radius={5} fill={card} />;
}

export function Meter(p: { y: number; name: string; x: number; value: string; width: number; color: number; valid: boolean }): Draw {
  <text x={10} y={p.y} text={p.name} fontSize={10} color={muted} />;
  <text x={p.x} y={p.y} text={p.valid ? p.value : "--"} fontSize={10} color={p.color} />;
  <rect x={10} y={p.y + 13} width={99} height={3} fill="#293e56" />;
  <rect x={10} y={p.y + 13} width={p.valid ? p.width : 1} height={3} fill={p.valid ? p.color : red} />;
}

export function Status(p: { y: number; label: string; color: number }): Draw {
  <rect x={165} y={p.y + 3} width={6} height={6} radius={3} fill={p.color} />;
  <text x={177} y={p.y} text={p.label} fontSize={10} color={white} />;
}

export function Footer(p: { left: string; middle: string; right: string; x: number; value: string }): Draw {
  <rect x={0} y={294} width={240} height={26} fill={ink} />;
  <text x={6} y={301} fontSize={10} color={green} text={p.left} />;
  <text x={83} y={301} fontSize={10} color={blue} text={p.middle} />;
  <text x={148} y={301} fontSize={10} color={muted} text={p.right} />;
  <text x={p.x} y={301} fontSize={10} color={gold} text={p.value} />;
}
