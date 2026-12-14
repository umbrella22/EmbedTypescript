import { print, sleep } from "@embedts/sdk/system";
import { runPage } from "@embedts/sdk/view";

function Counter(props: { count: number }) {
  return <view onMount="counter+" onUnmount="counter-">
    <column x={24} y={50} width={432} height={210} gap={8}>
      <label key="title" text="Counter" />
      <label key="total" text={`Total ${props.count}`} />
      <button key="inc" text="+1" onClick="inc" />
    </column>
  </view>;
}

export async function main(): Promise<void> {
  for (let i = 0; i < 2; i++) {
    let count = 0;
    let ticks = 0;
    await runPage(
      () => <view onMount="page+" onUnmount="page-"><Counter count={count} /></view>,
      action => {
        if (action === "inc") count++;
        print(`${action}:${count}`);
      },
      async () => {
        await sleep(20);
        ticks++;
        return ticks < 2;
      },
    );
  }
}
