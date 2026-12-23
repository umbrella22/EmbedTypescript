import { print } from "@embedts/sdk/system";
import { computed, runPage, signal } from "@embedts/sdk/view";

function Header() {
  return <view>
    <label key="brand" x={0} y={0} width={100} height={24} text="Workshop" />
    <label key="units" x={100} y={0} width={60} height={24} text="kWh" />
  </view>;
}

function Meter(props: { reading: string; active: boolean }) {
  return <view>
    <row x={0} y={24} width={160} height={40}>
      <label key="usage" text={props.reading} />
      <switch key="relay" checked={props.active} onChange="toggle" />
    </row>
  </view>;
}

export async function main(): Promise<void> {
  const energy = signal(12);
  const live = signal(true);
  const whole = computed(() => Math.floor(energy.get() / 10));
  let step = 0;
  await runPage(
    () => <view onMount="enter" onUnmount="leave" theme={{ radius: 6 }}>
      <Header />
      <Meter reading={`${whole.get()}`} active={live.get()} />
      <label key="raw" x={0} y={70} width={160} height={20} text={`${energy.get()}`} />
    </view>,
    (action, value) => { print(action); },
    async () => {
      step++;
      if (step === 2) energy.set(19);
      if (step === 3) energy.set(20);
      if (step === 4) live.set(false);
      return step <= 5;
    }
  );
}
