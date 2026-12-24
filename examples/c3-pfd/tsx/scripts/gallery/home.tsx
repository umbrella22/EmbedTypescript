import { rgb, type Frame } from "@embedts/sdk/display";
import { white } from "../theme";
import { caption, disc, han, tenth } from "./panel-kit";

function airflowOffset(segment: number): number {
  if (segment === 0) return -2;
  if (segment === 3) return 2;
  return segment < 2 ? -1 : 1;
}

function roomName(room: number): string {
  switch (room) {
    case 0: return "客厅";
    case 1: return "卧室";
    default: return "书房";
  }
}

const ink = rgb("#1b2928"),
  cream = rgb("#f4eddc"),
  wood = rgb("#874732");
const lamp = rgb("#ffca72"),
  base = rgb("#17232f"),
  peach = rgb("#dda066");

function furniture(ctx: Frame, room: number): void {
  if (room === 0) {
    ctx.fillRoundRect(132, 102, 114, 38, 9, wood);
    ctx.fillRoundRect(139, 101, 47, 24, 6, peach);
    ctx.fillRoundRect(190, 101, 48, 24, 6, peach);
    ctx.fillRoundRect(130, 123, 116, 16, 6, rgb("#ba7546"));
    ctx.fillRoundRect(125, 117, 13, 25, 5, wood);
    ctx.fillRoundRect(238, 117, 13, 25, 5, wood);
    ctx.fillTriangle(207, 101, 227, 106, 220, 123, lamp);
    ctx.fillTriangle(207, 101, 220, 123, 202, 118, lamp);
  } else if (room === 1) {
    ctx.fillRoundRect(120, 89, 82, 48, 6, wood);
    ctx.fillRoundRect(120, 113, 139, 29, 4, peach);
    ctx.fillRoundRect(128, 103, 48, 12, 6, cream);
    ctx.fillRoundRect(172, 111, 92, 30, 5, rgb("#d48871"));
  } else {
    ctx.fillRect(126, 113, 135, 6, peach);
    ctx.fillRect(134, 119, 6, 23, base);
    ctx.fillRect(249, 119, 6, 23, base);
    ctx.fillRect(165, 74, 61, 34, base);
    ctx.fillRect(169, 78, 53, 25, rgb("#86c6c8"));
    ctx.fillRect(190, 107, 10, 6, base);
    ctx.fillRect(141, 91, 14, 22, lamp);
  }
}

export function home(
  ctx: Frame,
  room: number,
  light: number,
  movie: boolean,
  cool: boolean,
  ac: boolean,
  valid: boolean,
  temp: number,
  rh: number,
): void {
  const b = movie ? 12 : light;
  const shade = Math.floor(b / 5);
  const wall = rgb("#242a34") + shade * (cool ? 132100 : 262657);
  ctx.fillRect(0, 0, 320, 240, cream);
  han(ctx, 13, 5, "家", ink);
  ctx.line(37, 7, 32, 21, ink);
  han(ctx, 43, 5, roomName(room), ink);
  caption(ctx, 218, 9, cool ? "COOL   /  SIM" : "WARM  /  SIM", ink);
  ctx.fillRoundRect(10, 31, 300, 123, 7, wall);
  ctx.fillRect(202, 38, 97, 104, rgb("#263458"));
  disc(ctx, 274, 57, 9, cream);
  disc(ctx, 271, 54, 8, rgb("#263458"));
  for (let i = 0; i < 9; i++) {
    const y = 72 + ((i * 17) % 25);
    ctx.fillRect(202 + i * 10, y, 10, 140 - y, base);
    for (let j = 0; j < 4; j++)
      ctx.fillRect(205 + i * 10, y + 4 + j * 10, 3, 4, (i + j) % 3 === 0 ? lamp : rgb("#32446a"));
  }
  ctx.fillRect(246, 38, 4, 105, wall);
  ctx.fillRect(201, 95, 98, 4, wall);
  if (movie) for (let i = 0; i < 9; i++) ctx.fillRect(201, 38 + i * 10, 99, 8, base);
  ctx.fillRoundRect(10, 136, 300, 18, 4, base);
  ctx.fillRect(160, 31, 2, 22, base);
  const beam = wall + shade * (cool ? 66050 : 131584);
  ctx.fillTriangle(146, 59, 112, 136, 210, 136, beam);
  ctx.fillTriangle(146, 59, 176, 59, 210, 136, beam);
  ctx.fillRoundRect(145, 47, 32, 15, 6, base);
  ctx.fillRect(146, 60, 30, 3, b === 0 ? base : cool ? white : lamp);
  furniture(ctx, room);
  ctx.fillTriangle(274, 129, 257, 94, 272, 106, rgb("#85ac79"));
  ctx.fillTriangle(273, 126, 291, 88, 291, 111, rgb("#6e9575"));
  ctx.fillRoundRect(264, 122, 20, 19, 4, peach);
  han(ctx, 21, 39, "室内温湿度", cream);
  <text x={19} y={60} fontSize={28} color={white} text={valid ? `${tenth(temp)}°` : "--"} />;
  <text x={22} y={94} fontSize={12} color={cream} text={valid ? `${rh}% RH` : "--% RH"} />;
  caption(ctx, 22, 115, ac ? "A/C   23.0°" : "A/C   OFF", cream);
  if (ac)
    for (let i = 0; i < 3; i++) {
      const y = 68 + i * 5;
      for (let j = 0; j < 6; j++)
        ctx.line(
          106 + 4 * j,
          y + (j < 3 ? -1 : 1),
          110 + 4 * j,
          y + airflowOffset(j),
          rgb("#bde5f3"),
        );
    }
  han(ctx, 13, 158, movie ? "观影模式" : "主灯亮度", ink);
  <text x={258} y={158} fontSize={16} color={ink} text={`${b}%`} />;
  ctx.fillRoundRect(13, 183, 294, 6, 3, rgb("#d6cebf"));
  const fill = Math.floor((294 * b) / 100);
  ctx.fillRect(13, 183, Math.max(1, fill), 6, rgb("#bf582d"));
  disc(ctx, 13 + fill, 186, 6, ink);
  for (let i = 0; i < 3; i++) {
    ctx.fillRoundRect(11 + i * 101, 201, 95, 30, 7, room === i ? ink : rgb("#e5ddca"));
    han(ctx, 44 + i * 101, 207, roomName(i), room === i ? white : ink);
  }
}
