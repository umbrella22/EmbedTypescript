# 用 TSX 写原生控件

使用同一份源码构建的 CLI 和 SDK 时，推荐用 [`reactive` 标量字段](../knowledge/graphics-components.md#什么时候需要响应式字段)保存可写状态，用 [`computed`](#局部求值) 声明只读计算属性。

运行[计数器模板](first-app.md)即可开始。手动创建工程时，将入口改为 `scripts/main.tsx`，同步 `launcher.json` 的 `entry`，编辑器使用 `"jsx": "preserve"`。在工程根目录运行 `embedts check scripts/main.tsx`，再用[桌面回放](replay.md)查看结果。打包 S31 应用时运行 `embedts app . --out ../build`。具名相对导入可以混用 `.ts` 和 `.tsx`，无需 JSX 插件。SDK 提供 JSX 类型，Rust 构建器从检查过的语法树直接生成代码。设备不加载 JS、React、Vue、虚拟 DOM 或样式表。

## 一屏原生控件

```tsx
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
```

`let` 就是状态。`runView` 挂载一次，按收到的顺序处理一批点击，再计算一次界面。只把变动的文字、位置、尺寸或画布指令交给原生控件；没有动作时不重新求值。两次轮询之间休眠 20 ms。计时器、传感器或异步操作需要主动刷新时，可以用下方 `runPage`，也可用 [System Demo](../../examples/system-demo/scripts/main.tsx) 中的 `mount`、`pollActions`、`render`。

- 单参数形式要求直接返回 `<view>`，内联 `onClick` 是无参数、同步、返回 `void` 的箭头函数。使用块体，不要返回 `count++` 的数值。
- 复用页面时，定义返回 `<view>` 的同步具名函数，接收零个参数或一份必填字段的 props 记录。用 `<Panel count={count} />` 作为根或 `<view>` 的直接子项。组件内按钮使用 `onClick="inc"`，父级通过 `await runView(() => <Panel count={count} />, action => { if (action === "inc") count++; })` 处理动作。见 [组件](../../tests/integration/ui-host/Counter.tsx) 和 [调用](../../tests/integration/ui-host/reactive.tsx)。
- 控件使用非空字面量 `key`。基础宿主每屏 16 个控件，支持 `view.widgets32` v1 可到 32 个，键全局唯一，顺序、类型和动作固定。动态值写在 `text={...}` 等属性里。不要使用任意 HTML、子文本、属性展开或动态子树。
- **dev.6**：原生 View 的节点快照直接引用应用里的字面量键、动作名、图标和固定文字。`text={meter.hot ? "高" : "低"}` 只选择一个静态引用；若某一支是动态拼出的字符串，只有选中那一支才计算并持有结果。字段仍按内容比较，发送给宿主时仍按原协议编码。Canvas 即时绘制不经过这条路径。

## 用 runPage 管理页面生命周期

```tsx
import { runPage } from "@embedts/sdk/view";
import { sleep } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  let running = true;
  await runPage(
    () => <view onMount="enter" onUnmount="exit">
      <button key="back" text="Back" x={24} y={40} width={200} height={64} onClick="back" />
    </view>,
    action => { if (action === "back") running = false; },
    async () => { await sleep(20); return running; },
  );
}
```

`runPage` 等挂载成功才向第二个回调分发 `onMount`（外层到内层、按节点顺序），随后按批取动作、等待第三个回调。返回 `true` 刷新，`false` 卸载，宿主释放子树、清空事件并确认后才反序分发 `onUnmount`。请在唤醒回调中等待时钟或设备，避免空转；等待期间不会并行派发点击。钩子是非空字面量动作，只能用于 `runPage`，不要与点击动作重名。[嵌套组件示例](../../tests/integration/ui-host/page.tsx)。

从 `0.6.0-dev.8` 起，生成代码在同步回调内借用动作名。直接与字符串字面量比较时无需逐条复制名称。多个控件可以共用动作名，重复事件仍按顺序处理。保存到业务状态时会保留独立的字符串，显式调用 `pollActions()` 得到的名称在卸载后仍可读。

手动 `mount` 时用 `await unmount(handle)` 归还前台，之后才能重新挂载或打开全屏 Canvas。所有别名一起失效，拒绝卸载时可以重试。两种路径都要求宿主支持 `view.unmount` v1；只有正常完成的页面有退出通知。异常尽力卸载，取消和强停由宿主收尾，不依赖应用回调做硬件清理。

## 局部求值

把传感器读数写进字段。需要显示时，调用计算属性读取当前结果。

```ts
import { reactive, computed } from "@embedts/sdk/view";
import { print } from "@embedts/sdk/system";

export function main() {
  const meter = reactive({ tenths: 237 });
  const degrees = computed(() => Math.floor(meter.tenths / 10));
  const caption = computed(() => `${degrees()} C`);

  const first = caption();
  meter.tenths = 241;
  print(first);     // 23 C
  print(caption()); // 24 C
}
```

- `meter.tenths` 可以读写，`degrees()` 与 `caption()` 只能读取。赋给 `first` 或传给组件的值是当时的快照。在 TSX 中写 `<label key="temp" text={caption()} />`，下次求值才会读到新值。写入本身不会触发同步刷新。连续修改可以在下次唤醒一起显示。
- 状态与计算结果限数字、字符串、布尔值。用 `const` 直接绑定，不能把句柄赋给别名或作为 props 传递。同值写入不更新版本，数字区分正负零、合并 NaN。对象内已有的纯 getter 也可以直接读取。
- `computed` 接收同步无参箭头函数，支持表达式、`if / else`、嵌套块和 `return`，所有路径都要有返回值。编译器跟踪字段、其他计算属性、模板、算术、比较、布尔运算和条件分支。可以调用只依赖必填标量参数、仅返回一条纯表达式的同步辅助函数。辅助函数内不能再调用其他自定义函数。
- 直接调用计算属性时，无法追踪的依赖会报错。把设备采样、打印、写入等操作移到计算之外，再把结果写进状态。现有 `signal` 的 `.get() / .set()` 和 `computed` 的 `.get()` 仍可用。不可追踪的旧计算用 `.get()` 读取时每次都会执行，迁移前先拆出副作用。`Signal<T>` 不能作为可调用的 `Computed<T>` 使用。

[跨模块示例](../../tests/integration/test_computed_calls.py)覆盖快照、分支和新旧读取方式混用。[为什么第二次 Reset 没有重画？](../knowledge/inside-counter.md) 从输入回放追到 `Signal::set`、`memo` 和控件更新位图。

### 哪些变化能停在计算属性？

以下说明编译器如何在直接返回 `<view>` 的 `runPage` 中复用计算结果。非直接返回的页面仍做全量求值和字段差分。`runView` 的轮询语义不变。

```tsx
const battery = reactive({ percent: 100 });
const level = computed(() => {
  if (battery.percent >= 80) return "充足";
  if (battery.percent >= 30) return "正常";
  return "低电量";
});
// runPage 直接返回的 view 布局内：
// <label key="level" text={level()} />
// <label key="mixed" text={`${level()} · ${battery.percent}%`} />
```

99 → 98 时，`level` 要重新判断一次；输出仍是“充足”，只读档位的标签跳过，混合标签直接依赖 `battery`，仍更新到 98%。80 → 79 时两个标签一起更新。[使用旧读取方式的对照程序](../../tests/integration/ui-host/stability.tsx)。

可追踪的数学调用包括全局 `Math.floor(x)`、`Math.abs(x)`、`Math.min(x, y)`、`Math.max(x, y)`。参数必须是可追踪的数字表达式。

例如，`const degrees = computed(() => Math.floor(meter.tenths / 10))` 把十分之一度换成整数度。读数从 231 变到 239 时，只显示 `degrees` 的标签可以跳过格式化和构造，同时显示原始读数的标签仍会更新。到 240 时两者都要更新。[可运行的对照用例](../../tests/integration/ui-host/math_projection.tsx)还覆盖嵌套限幅、正负零和带副作用的分支。

- 对直接读取数字信号、只做数值运算且最外层为上述函数的计算属性，编译器可在唤醒时重算数字，用节点已有的检查位置记录上次结果。数字比较沿用信号的正负零和 NaN 规则。此方式省去独立的计算快照，但检查本身会执行算术，新增依赖也可能增大异步任务。每次都改变显示值时，分配次数可能不变。
- 编译器先筛选比较结果、分支返回固定值等候选。只有平面 `runPage` 中确有节点能靠它跳过求值，才加独立输出版本。普通乘法、单个布尔源的一对一映射、所有消费者都直接依赖全部源等仍用输入缓存。候选中的纯字面量字符串可缓存为静态文本，真正取值时才构造 `String`。
- 检查输出版本前先按需刷新；结果相同也要记住新输入版本。条件分支与短路右侧保守追踪到底层源，不能为了检查版本提前执行未选中的计算。不会建立运行时订阅图。
- 平面 `runPage` 首次挂载构造全部节点。若所有节点的依赖都可静态追踪，[编译器](../../crates/builder/src/aot/jsx.rs)把每组相同的版本键对应到一个槽位掩码。唤醒时将发生变化的组与原生开关、滑块的变化位取并集。结果为零直接返回空 Patch；否则按置位数一次分配编辑列表，仍按槽位顺序求值。
- 遇到无法追踪的节点时，保留源顺序，不做整页提前返回，也不跨该节点复用检查。提前返回只省去节点检查和构造，不跳过事件轮询、应用的 `wake` 或生命周期回调。即使信号不变，原生控件也能回滚未被业务接受的输入。

### 函数组件里的局部更新

`0.6.0-dev.8` 编译器可以把直接返回 `<view>` 的简单组件展开到 `runPage` 的槽位中。[车间电表](../../tests/integration/ui-host/components.tsx)把固定标题和读数拆成两个组件。电量从 12 变到 19 时，原始读数会更新，显示整数档位的标签仍显示 1。到了 20，两个读数才一起更新。如果宿主报告开关被拨动，业务没有接受，下一次提交仍会恢复开关状态。

- 组件函数体只含一条返回语句，布局固定，可以有自己的字面量主题。标题等固定内容首次挂载时构造。传给组件的可追踪表达式可通过一次直接的属性读取绑定到 `text`、`checked` 或 `value`。每个参数字段只使用一次。
- 组件自身有生命周期动作、嵌套组件、重复或未使用的参数、未知调用，或展开后超过 32 个槽位时，整页保留原有的完整构造和字段差分。页面本身的生命周期、组件的主题边界和宿主的控件预算不变。
- 增量检查可能增加异步任务中的版本记录。请同时比较任务大小和峰值堆占用。使用新版编译器重新构建即可，现有 TSX、SDK 与宿主协议无需修改。

## 主题与原生控件

[完整电量仪表](../../tests/integration/ui-host/dashboard/scripts/main.tsx) 可以直接通过 `embedts app tests/integration/ui-host/dashboard --out target/dashboard` 编译。声明 `const level = signal(50)` 之后，把下面的 JSX 放在 `runPage` 的第一个回调中：

```tsx
<view theme={{ color: "#fff", accent: "#45d1b6", font: "title", radius: 10, gap: 12 }}>
  <column x={40} y={60} width={400} height={160}>
    <label key="caption" text={`Target ${level.get()}%`} />
    <progress key="bar" value={level.get()} />
    <slider key="target" value={level.get()} onChange="level" />
  </column>
</view>
```

第二个回调用 `(action, value) => { if (action === "level") level.set(value); }`。`slider` / `progress` 是 0..100 整数；`switch` 用 `checked={enabled.get()}` 与 `onChange="enable"`，回调收到 0 或 1。交互控件要求 `runPage`，在宿主先响应手势，下一次刷新对齐应用状态。即使回调忽略变化也会还原。普通按钮和生命周期的值为 0。事件排队期间不触发同步渲染。

- `theme` 是当前 `<view>` 的字面量配置，不穿透其他函数组件。`color` 指文字、`accent` 指按钮或指示条；`font` 为宿主字体槽 `body` / `title` / `heading`（S31 为 20/24/30）。`radius` 为 0..254，`gap`、`padding` 作为布局默认值，显式属性优先。没有运行时样式表。
- `<icon key="plus" glyph="+" />` 使用宿主字体的单个字符；`<image key="tile" src="#fff #123; #123 #fff" />` 支持最大 32×32 的内联像素图，分号换行、空白分隔，编译成 RGB565，按控件大小拉伸。二者需处在布局内或显式指定矩形。大图或照片仍用 Canvas / 宿主扩展，不解析 URL 或用户文件。
- 新控件及原生样式需要 `view.controls` v1。直接列表超过 16 项会自动声明 `view.widgets32`，超过 32 项拒绝编译。跨组件展开和手工拼接的最终数量、16 KiB 请求预算由宿主协议再次检查；若动态构造超过 16 项，应在 `launcher.json` 的 `requires` 中主动声明 `"view.widgets32": 1`。预算不保证剩余堆足够。

## 布局

`row`、`column` 和 `grid` 在构建时计算矩形，不占用设备控件。最外层写 `x/y/width/height`，子项继承单元格，不再写坐标。支持嵌套、`padding`、`gap`，网格另有 `columns` 和 `rowGap`。布局参数用非负整数字面量，宽高及列数为正；余下的像素从第一行或列起依次分配。布局外的控件可以使用动态坐标。

需要在控件旁边画仪表，或独占屏幕做动画？继续看 [Canvas 与场景绘制](canvas.md)。
