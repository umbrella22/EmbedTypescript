import { open } from "@embedts/sdk/display";
import { snapshot } from "@pfd/board/sensors";
import { dashboard } from "./dashboard";

export async function main(): Promise<void> {
  const screen = open();
  let frame = 0;
  try {
    while (true) {
      const readings = await snapshot();
      await screen.frame("#080e17", ctx => {
        dashboard(ctx, readings, frame);
        frame = (frame + 1) % 480;
      });
    }
  } finally {
    screen.close();
  }
}
