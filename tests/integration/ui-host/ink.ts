import { open } from "@embedts/sdk/display";
import { readTouch } from "@embedts/sdk/device";

// A tap can start and finish between reads. Use cumulative release counts.
export async function main(): Promise<void> {
  const screen = open();
  try {
    screen.begin("#0d2230");
    screen.fillRoundRect(24, 24, 264, 56, 16, "#183b4b");
    screen.text(40, 40, "Tap to draw", { fontSize: 24, color: "#c3fff2" });
    await screen.present();
    let releases = 0;
    for (let i = 0; i < 128; i++) {
      const t = await readTouch(1000);
      if (t.releases !== releases) {
        releases = t.releases;
        screen.begin();
        screen.fillCircle(t.endX, t.endY, 12, "#ffb951");
        screen.circle(t.endX, t.endY, 19, "#ffda94");
        await screen.present();
      }
    }
  } finally {
    screen.close();
  }
}
