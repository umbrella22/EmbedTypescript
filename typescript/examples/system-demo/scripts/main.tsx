import { exists, readText, writeText } from "@embedts/sdk/storage";
import { nowMs, parseJsonNumber, print, sleep } from "@embedts/sdk/system";
import { mount, pollActions, render } from "@embedts/sdk/view";

interface Model {
  launches: number;
  refreshes: number;
  uptime: number;
}

function Dashboard(state: Model) {
  return <view>
    <label key="title" text="TypeScript · dangoOS" x={32} y={40} width={416} height={48} />
    <label key="status" x={32} y={114} width={416} height={92}
      text={`启动 ${state.launches} 次 · 刷新 ${state.refreshes} 次\n系统运行 ${state.uptime} ms`} />
    <button key="refresh" text="刷新系统状态" x={32} y={224} width={260} height={58} onClick="refresh" />
  </view>;
}

export async function main(): Promise<void> {
  const counter = "launches.txt";
  let launches = 0;
  if (await exists(counter)) {
    launches = parseJsonNumber(await readText(counter), 0);
    if (launches < 0 || launches >= 9007199254740991 || launches !== Math.floor(launches)) {
      launches = 0;
    }
  }
  launches++;
  await writeText(counter, `${launches}`);

  let state: Model = { launches: launches, refreshes: 0, uptime: nowMs() };
  const started = nowMs();
  const mounted = await mount(<Dashboard launches={launches} refreshes={state.refreshes} uptime={state.uptime} />);
  print(`system-demo ready launches=${launches} mount_ms=${nowMs() - started}`);
  while (true) {
    const actions = await pollActions(mounted);
    for (const action of actions) {
      if (action === "refresh") {
        state = { launches: launches, refreshes: state.refreshes + 1, uptime: nowMs() };
        const started = nowMs();
        await render(mounted, <Dashboard launches={launches} refreshes={state.refreshes} uptime={state.uptime} />);
        print(`system-demo refresh=${state.refreshes} uptime_ms=${state.uptime} render_ms=${nowMs() - started}`);
      }
    }
    await sleep(20);
  }
}
