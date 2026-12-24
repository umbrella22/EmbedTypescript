import { print, sleep } from "@embedts/sdk/system";
import { computed, reactive, signal, runPage } from "@embedts/sdk/view";

function sample(value: number): number {
  print("sample");
  return value;
}

export async function main(): Promise<void> {
  // Each field must invalidate independently alongside a standalone signal.
  const state = reactive({
    raw: 0, limit: 3,
    get level() { return Math.min(this.limit, Math.max(0, Math.floor(Math.abs(this.raw) / 10))); },
  });
  const divisor = signal(1);
  const zero = computed(() => Math.floor(0 / divisor.get()));
  // The second argument is effectful only on a cold branch.
  const probe = computed(() => Math.max(0, state.raw < 0 ? sample(state.raw) : 0));
  let tick = 0;
  await runPage(
    () => <view>
      <column x={0} y={0} width={240} height={240}>
        <label key="level" text={`${state.level}`} />
        <label key="mixed" text={`${state.raw}:${state.level}`} />
        <label key="sign" text={`${1 / zero.get()}`} />
        <label key="probe" text={`${probe.get()}`} />
      </column>
    </view>,
    action => {},
    async () => {
      await sleep(10);
      tick++;
      if (tick === 1) state.raw = 4;
      if (tick === 2) { state.raw = -12; divisor.set(-1); }
      if (tick === 3) { state.limit = 0; divisor.set(0); }
      if (tick === 4) divisor.set(-0);
      if (tick === 5) { state.raw = 12; state.limit = 3; }
      if (tick === 6) state.raw = 0;
      return tick <= 6;
    },
  );
}
