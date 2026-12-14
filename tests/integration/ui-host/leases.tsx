import { open } from "@embedts/sdk/display";
import { print, sleep } from "@embedts/sdk/system";
import { mount, unmount } from "@embedts/sdk/view";

// Exercise both directions in one instance. Never present or poll through a
// handle whose owner has released it, even after its replacement is live.
export async function main(): Promise<void> {
  let blocked = 0;
  let frames = 0;
  for (let i = 0; i < 20; i++) {
    const page = <view>
      <label key="total" x={60} y={150} width={360} height={55} text={`Frame ${i + 1}`} />
      <progress key="bar" x={60} y={228} width={360} height={24} value={(i + 1) * 5} />
    </view>;
    const handle = await mount(page);
    try {
      const overlap = open();
      overlap.close();
    } catch {
      blocked++;
    }
    await sleep(80);
    await unmount(handle);
    const screen = open();
    try {
      try {
        const overlap = await mount(page);
        await unmount(overlap);
      } catch {
        blocked++;
      }
      screen.begin("#0c1320");
      <canvas screen={screen}>
        <rect x={60} y={228} width={(i + 1) * 18} height={24} fill="#45d1b6" />
      </canvas>;
      if (await screen.present()) frames++;
      await sleep(80);
    } finally { screen.close(); }
  }
  print(`leases blocked=${blocked} frames=${frames}`);
}
