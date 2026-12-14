import { runView } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  let count = 0;
  await runView(() => (
    <view>
      <column x={60} y={90} width={360} height={240} gap={12}>
        <label key="title" text="Counter" />
        <label key="value" text={`Count ${count}`} />
        <button key="inc" text="+1" onClick={() => { count++; }} />
      </column>
    </view>
  ));
}
