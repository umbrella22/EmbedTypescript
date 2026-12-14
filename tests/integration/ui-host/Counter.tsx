export function Counter(props: { count: number; title: string }) {
  return <view>
    <column x={24} y={50} width={432} height={201} gap={4} padding={2}>
      <label key="title" text={props.title} />
      <label key="value" text={`Count ${props.count}`} />
      <button key="increment" text="+1" onClick="inc" />
    </column>
  </view>;
}
