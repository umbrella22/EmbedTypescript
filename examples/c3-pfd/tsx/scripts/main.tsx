import { replay } from "./replay";
import { supports } from "@embedts/sdk/device";
import { open } from "@embedts/sdk/display";

export async function main(): Promise<void> {
  const screen = open();
  try {
    while (true) {
      const panels = await supports("pfd.panels", 1);
      const rates = await supports("pfd.rates", 1);
      for (let scene = 0; scene < 6; scene++) {
        for (let step = 0; step < 48; step++) {
          await screen.frame("#080e17", ctx => {
            replay(ctx, scene, step, panels, panels && rates);
          });
        }
      }
    }
  } finally {
    screen.close();
  }
}
