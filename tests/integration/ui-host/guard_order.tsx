import { computed, signal, runPage } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const x = signal(2);
  const ready = computed(() => x.get() > 1);
  let pass = 0;
  const write = computed(() => {
    if (pass === 1) x.set(0);
    return "write";
  });
  await runPage(
    () => <view>
      <column x={0} y={0} width={180} height={200}>
        <label key="a" text={ready.get() ? "A" : "a"} />
        <switch key="s" checked={ready.get()} onChange="toggle" />
        <label key="write" text={write.get()} />
        <label key="b" text={ready.get() ? "B" : "b"} />
      </column>
    </view>,
    (action, value) => {}, // Reject the native toggle; the app state wins.
    async () => { pass++; return pass <= 2; },
  );
}
