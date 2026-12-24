import { rgb, type Frame } from "@embedts/sdk/display";
import { white, muted, roundSigned } from "../theme";
import { caption, disc, han, two } from "./panel-kit";
const sheet = rgb("#10262d"),
  gold = rgb("#ffd367"),
  mint = rgb("#69efbc"),
  sky = rgb("#63d7fe"),
  violet = rgb("#a69cfe");
function kw(n: number): string {
  const v = Math.abs(n);
  return `${Math.floor(v / 100)}.${two(v % 100)}`;
}
function power(t: number, cloud: boolean, trip: boolean): number {
  return trip ? 0 : Math.max(0, roundSigned((cloud ? 88 : 540) * Math.sin((t - 360) * 0.00436332313)));
}
function landscape(
  ctx: Frame,
  night: boolean,
  dusk: boolean,
  cloud: boolean,
  minute: number,
  tick: number,
): void {
  let bg = rgb("#85d1e6");
  if (night) bg = rgb("#212c56");
  else if (cloud) bg = rgb("#abc6cf");
  else if (dusk) bg = rgb("#ffc08c");
  const trees = night ? rgb("#162d3a") : rgb("#245950"),
    wall = night ? rgb("#627b91") : rgb("#fff5cc");
  const roof = rgb("#304e5a"),
    glass = night || dusk ? gold : rgb("#396582");
  ctx.fillRect(0, 0, 240, 150, bg);
  const sun = night ? 174 : 130 + Math.floor((minute - 360) / 9);
  disc(ctx, sun, 35, 18, night ? rgb("#485078") : rgb("#d4e8c5"));
  disc(ctx, sun, 35, 13, gold);
  if (night) disc(ctx, sun - 5, 31, 12, bg);
  for (let i = 0; i < 3; i++) {
    const x = 108 + ((i * 53 + tick) % 139);
    const c = night ? rgb("#67729f") : white;
    ctx.fillRoundRect(x, 22 + i * 18, cloud ? 53 : 28, 6, 3, c);
    disc(ctx, x + 12, 22 + i * 18, 5, c);
  }
  for (let i = 0; i < 5; i++) {
    ctx.fillTriangle(
      i * 60 - 48,
      105,
      i * 60,
      53 + 13 * (i % 2),
      i * 60 + 60,
      105,
      night ? rgb("#354366") : rgb("#80ad9f"),
    );
  }
  ctx.fillRect(0, 95, 240, 55, night ? rgb("#1f4656") : rgb("#47816b"));
  ctx.fillTriangle(-12, 150, 115, 93, 249, 150, night ? rgb("#31535c") : rgb("#92bd69"));
  for (let i = 0; i < 15; i++) {
    const x = i * 17;
    ctx.fillTriangle(x - 4, 99, x, 84 + (i % 5), x + 4, 99, trees);
  }
  for (let i = 0; i < 2; i++) {
    const x = 48 + i * 30;
    ctx.fillTriangle(x - 2, 101, x, 78, x + 2, 101, white);
    for (let j = 0; j < 3; j++) {
      const theta = tick * 0.05 + j * 2.0943951;
      ctx.line(
        x,
        78,
        x + roundSigned(14 * Math.cos(theta)),
        78 + roundSigned(14 * Math.sin(theta)),
        white,
      );
    }
  }
  ctx.fillRect(108, 86, 54, 25, wall);
  ctx.fillTriangle(108, 86, 134, 65, 162, 86, wall);
  ctx.fillRect(162, 81, 25, 25, night ? roof : rgb("#bec6ae"));
  ctx.fillTriangle(133, 64, 160, 57, 191, 79, roof);
  ctx.fillTriangle(133, 64, 164, 88, 191, 79, roof);
  ctx.line(103, 89, 133, 64, roof);
  ctx.line(133, 64, 164, 88, roof);
  for (let i = 0; i < 4; i++) ctx.line(141 + i * 5, 66 - i, 164 + i * 5, 83 - i, sky);
  ctx.line(152, 74, 172, 69, sky);
  ctx.fillRect(117, 91, 13, 20, rgb("#694939"));
  ctx.fillRect(136, 89, 16, 13, glass);
  ctx.fillRect(144, 89, 1, 13, wall);
  ctx.fillRect(136, 95, 16, 1, wall);
  disc(ctx, 133, 80, 3, glass);
  for (let i = 0; i < 3; i++) {
    const x = i === 0 ? 15 : i === 1 ? 98 : 194;
    ctx.fillRect(x - 1, 101, 2, 14, roof);
    ctx.fillTriangle(x - 8, 109, x, 81, x + 8, 109, trees);
  }
  const wire = night ? muted : roof;
  ctx.line(202, 121, 217, 64, wire);
  ctx.line(217, 64, 232, 121, wire);
  ctx.line(202, 121, 227, 101, wire);
  ctx.line(232, 121, 207, 101, wire);
  ctx.line(207, 101, 224, 86, wire);
  ctx.line(227, 101, 210, 86, wire);
  ctx.line(199, 88, 235, 88, wire);
  ctx.line(204, 79, 230, 79, wire);
  ctx.line(199, 88, 177, 92, wire);
  ctx.line(235, 88, 240, 89, wire);
  ctx.fillTriangle(34, 135, 49, 106, 96, 106, rgb("#163f66"));
  ctx.fillTriangle(34, 135, 82, 135, 96, 106, rgb("#163f66"));
  for (let i = 0; i < 6; i++) ctx.line(49 + i * 9, 106, 34 + i * 9, 135, sky);
  for (let i = 0; i < 4; i++) ctx.line(49 - i * 5, 106 + i * 10, 96 - i * 5, 106 + i * 10, white);
  ctx.fillRoundRect(109, 116, 23, 26, 2, wall);
  for (let i = 0; i < 5; i++) ctx.fillRect(114, 121 + i * 4, 13, 2, i < 2 ? muted : rgb("#1ba576"));
}

function flow(ctx: Frame, x: number, current: number, color: number, tick: number): void {
  ctx.fillRect(x, 208, 60, 2, rgb("#385767"));
  if (current === 0) return;
  const dir = current > 0 ? 1 : -1;
  ctx.fillTriangle(x + 30 + dir * 4, 209, x + 30 - dir * 3, 205, x + 30 - dir * 3, 213, color);
  for (let i = 0; i < 5; i++) {
    const offset = (i * 12 + (current > 0 ? tick % 12 : 11 - (tick % 12))) % 60;
    ctx.fillRect(x + offset, 208, Math.min(5, 60 - offset), 2, color);
  }
}
function powerReading(
  ctx: Frame, x: number, title: string, value: number, action: string, color: number,
): void {
  han(ctx, x - 14, 151, title, color);
  <text x={x - 19} y={168} fontSize={16} color={white} text={kw(value)} />;
  han(ctx, x - 14, 185, action, color);
  ctx.fillRect(x, 201, 1, 8, color);
  disc(ctx, x, 209, 3, color);
}

function solarStatus(trip: boolean, night: boolean, cloud: boolean): string {
  if (trip) return "保护停机";
  if (night) return "夜间待机";
  return cloud ? "云遮降载" : "实时发电";
}

export function ess(ctx: Frame, minute: number, cloud: boolean, trip: boolean, tick: number): void {
  const night = minute < 360 || minute >= 1080,
    dusk = minute < 475 || minute > 965;
  const pv = power(minute, cloud, trip),
    bat = Math.min(240, Math.max(-160, pv - 220)),
    grid = pv - 220 - bat;
  const fg = night ? white : rgb("#113b43");
  ctx.fillRect(0, 0, 240, 320, sheet);
  landscape(ctx, night, dusk, cloud, minute, tick);
  han(ctx, 8, 1, "屋顶电站", fg);
  <text x={9} y={15} fontSize={28} color={fg} text={kw(pv)} />;
  caption(ctx, 79, 31, "kW", fg);
  caption(ctx, 196, 4, `${two(Math.floor(minute / 60))}:${two(minute % 60)}`, fg);
  han(ctx, 8, 45, solarStatus(trip, night, cloud), fg);
  flow(ctx, 28, pv, gold, tick);
  flow(ctx, 88, pv - bat, sky, tick);
  flow(ctx, 148, grid, violet, tick);
  const batteryAction = bat < 0 ? "放电" : bat > 0 ? "充电" : "平衡";
  const gridAction = grid < 0 ? "购电" : grid > 0 ? "上网" : "平衡";
  powerReading(ctx, 28, "光伏", pv, "发电", gold);
  powerReading(ctx, 88, "电池", bat, batteryAction, mint);
  powerReading(ctx, 148, "负载", 220, "用电", sky);
  powerReading(ctx, 208, "电网", grid, gridAction, violet);
  han(ctx, 9, 215, "日发电曲线", muted);
  han(ctx, 159, 215, "储能", mint);
  caption(ctx, 192, 219, `${Math.floor(47 + 12 * Math.sin((minute - 630) * 0.00436332313))}%`, mint);
  for (let i = 0; i < 3; i++) ctx.fillRect(10, 238 + i * 21, 220, 1, rgb("#29444b"));
  ctx.fillRect(10, 262, 220, 1, sky);
  let last = 282;
  for (let i = 1; i <= 44; i++) {
    const y = 282 - roundSigned(power((i * 1440) / 44, cloud, trip) / 12);
    ctx.line(5 + i * 5, last, 10 + i * 5, y, gold);
    last = y;
  }
  const x = 10 + Math.floor((minute * 220) / 1440);
  ctx.fillRect(x, 236, 1, 47, white);
  disc(ctx, x, 282 - roundSigned(pv / 12), 3, gold);
  for (let i = 0; i < 5; i++) caption(ctx, 4 + i * 55, 285, two(i * 6), muted);
  ctx.fillRect(0, 300, 240, 20, trip ? rgb("#993823") : rgb("#193b40"));
  han(ctx, 9, 302, trip ? "过温保护" : bat > 0 ? "余电优先储存" : "储能补充负载", white);
  caption(ctx, 161, 304, "SIM / 96 kWh", white);
}
