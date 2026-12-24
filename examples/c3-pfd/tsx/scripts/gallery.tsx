import { open } from "@embedts/sdk/display";
import { current } from "@pfd/board/gallery";
import { snapshot } from "@pfd/board/sensors";
import { dashboard } from "./dashboard";
import { home } from "./gallery/home";
import { ess } from "./gallery/ess";
import { monitor } from "./gallery/monitor";
import { printer } from "./gallery/printer";
import { eva } from "./gallery/eva";
import { limit } from "./gallery/panel-kit";

function demoThrust(step: number): number {
  if (step < 24) return 78;
  if (step < 50) return 38;
  if (step < 72) return 85;
  if (step < 102) return 99;
  return 65;
}

export async function main(): Promise<void> {
  const screen = open();
  let flight = 0,
    previous = -1,
    last = 0,
    elapsed = 0,
    room = 0,
    previousDown = false;
  let speed = 0,
    remaining = 300000,
    layer = 0,
    file = 0,
    running = false,
    hold = 0;
  let sunlight = -1,
    cloud = false,
    trip = false,
    signal = 0,
    measure = 0;
  const light = [76, 35, 83],
    movie = [false, false, false],
    ac = [true, false, true],
    cool = [false, false, true];
  let brightnessLock = false;
  try {
    while (true) {
      const s = await current();
      const page = s.page,
        step = s.step,
        demo = s.demo;
      const change = previous !== page;
      const dt = change || s.ms < last ? 0 : s.ms - last;
      elapsed = change ? 0 : elapsed + dt;
      previous = page;
      last = s.ms;
      const down = s.x >= 0,
        tap = down && !previousDown;
      previousDown = down;
      if (page === 0) {
        const data = await snapshot();
        await screen.frame("#080e17", (ctx) => {
          dashboard(ctx, data, flight);
        });
        flight = (flight + 1) % 480;
      } else if (page === 1) {
        const d = await snapshot();
        if (change) brightnessLock = false;
        if (tap && s.y >= 200) {
          room = limit((s.x - 57) / 101, 0, 2);
          brightnessLock = true;
        } else if (down && s.y >= 157 && s.y < 200) {
          light[room] = limit((s.x - 13) / 2.94, 0, 100);
          movie[room] = false;
          brightnessLock = true;
        } else if (tap && s.x < 110) ac[room] = !ac[room];
        else if (tap && s.x > 195) movie[room] = !movie[room];
        else if (tap) {
          cool[room] = !cool[room];
          brightnessLock = false;
        }
        if (!demo && !brightnessLock && d.imu) light[room] = limit(55 + d.pitch / 7, 0, 100);
        const active = demo ? Math.floor(step / 40) : room;
        const b = demo ? 76 : light[active]!,
          film = demo ? step % 40 > 28 : movie[active]!;
        await screen.frame("#080c12", (ctx) => {
          home(
            ctx,
            active,
            b,
            film,
            demo ? active === 2 : cool[active]!,
            demo ? active !== 1 : ac[active]!,
            demo || d.climate,
            demo ? 246 : d.temp,
            demo ? 52 : d.rh,
          );
        });
      } else if (page === 2) {
        if (down && s.y > 231) sunlight = limit(((s.x - 10) * 1440) / 220, 0, 1439);
        else if (tap && s.y < 149) cloud = !cloud;
        else if (tap && s.y > 195) trip = !trip;
        else if (tap) sunlight = -1;
        let minute = sunlight;
        if (demo) minute = (630 + step * 12) % 1440;
        else if (minute < 0) minute = (630 + Math.floor(elapsed * 0.03)) % 1440;
        await screen.frame("#080c12", (ctx) => {
          ess(
            ctx,
            minute,
            demo ? step >= 12 && step < 23 : cloud,
            demo ? step >= 96 && step < 104 : trip,
            demo ? step : Math.floor(elapsed / 80),
          );
        });
      } else if (page === 3) {
        if (tap && s.y < 230) signal = (signal + 1) % 4;
        if (tap && s.y >= 230) measure = 5000;
        measure = Math.max(0, measure - dt);
        const ticks = demo ? step * 9 : Math.floor((elapsed * 42) / 1000);
        await screen.frame("#080c12", (ctx) => {
          monitor(ctx, ticks, demo ? 0 : signal, demo ? step >= 10 && step < 28 : measure > 0);
        });
      } else if (page === 4) {
        const d = await snapshot();
        const x = demo ? (step < 20 ? 26 : 0) : limit(d.roll, -60, 60),
          y = demo ? (step < 20 ? -19 : 0) : limit(d.pitch, -60, 60);
        const flat = !demo && d.imu && Math.abs(x) <= 2 && Math.abs(y) <= 2;
        if (change) {
          hold = 0;
          running = false;
        }
        if (!flat) {
          running = false;
          hold = 0;
        } else hold += dt;
        if (tap && s.y < 90) {
          file = (file + (s.x < 120 ? 119 : 1)) % 120;
          layer = 0;
          running = false;
          hold = 0;
        } else if (tap && flat) {
          if (layer >= 22000) layer = 0;
          running = !running;
          hold = 1001;
        } else if (flat && hold > 1000 && layer < 22000 && hold - dt <= 1000) running = true;
        if (running) layer = Math.min(22000, layer + dt);
        if (layer >= 22000) running = false;
        await screen.frame("#080c12", (ctx) => {
          printer(
            ctx,
            x,
            y,
            demo || d.imu,
            demo ? limit((step - 30) * 12, 0, 1000) : Math.floor(layer / 22),
            demo ? true : running,
            demo ? 0 : file,
          );
        });
      } else {
        const d = await snapshot();
        let thrust = 0;
        let steer = 0;
        if (demo) {
          thrust = demoThrust(step);
          steer = -120;
        } else if (down) {
          thrust = limit(100 - s.y / 2.39, 0, 100);
          steer = limit((s.x - 160) * 2.8, -450, 450);
        } else if (d.imu) {
          thrust = limit(50 + d.roll / 7, 0, 100);
          steer = limit(-d.pitch, -450, 450);
        }
        if (change) {
          speed = 0;
          remaining = 300000;
        }
        if (thrust >= 55) remaining = Math.max(0, remaining - dt);
        if (thrust < 55 && remaining === 0) remaining = 300000;
        speed += (thrust * 2.16 - speed) * Math.min(1, dt / 300);
        const velocity = limit(demo ? thrust * 2.16 : speed, 0, 216);
        await screen.frame("#080c12", (ctx) => {
          eva(
            ctx,
            thrust,
            steer,
            velocity,
            demo ? 23476 - step * 4 : Math.floor(remaining / 10),
            demo ? step * 40 : elapsed,
            demo || down || d.imu,
          );
        });
      }
    }
  } finally {
    screen.close();
  }
}
