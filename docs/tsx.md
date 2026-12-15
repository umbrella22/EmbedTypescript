# 用 TSX 写 S31 界面

将入口改为 `scripts/main.tsx`，同步 `launcher.json` 的 `entry`，编辑器使用 `"jsx": "preserve"`。运行 `embedts check scripts/main.tsx` 和 `embedts app . --out ../build` 即可。具名相对导入可以混用 `.ts` 和 `.tsx`，无需 JSX 插件。SDK 提供 JSX 类型，Rust 构建器从检查过的语法树直接生成代码。设备不加载 JS、React、Vue、虚拟 DOM 或样式表。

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

`let` 就是状态。`runView` 挂载一次，按收到的顺序处理一批点击，再计算一次界面。只把变动的文字、位置、尺寸或画布指令交给原生控件；没有动作时不重新求值。两次轮询之间休眠 20 ms。计时器、传感器或异步操作需要主动刷新时，可以用下方 `runPage`，也可用 [System Demo](../typescript/examples/system-demo/scripts/main.tsx) 中的 `mount`、`pollActions`、`render`。

- 单参数形式要求直接返回 `<view>`，内联 `onClick` 是无参数、同步、返回 `void` 的箭头函数。使用块体，不要返回 `count++` 的数值。
- 复用页面时，定义返回 `<view>` 的同步具名函数，接收零个参数或一份必填字段的 props 记录。用 `<Panel count={count} />` 作为根或 `<view>` 的直接子项。组件内按钮使用 `onClick="inc"`，父级通过 `await runView(() => <Panel count={count} />, action => { if (action === "inc") count++; })` 处理动作。见 [组件](../tests/integration/ui-host/Counter.tsx) 和 [调用](../tests/integration/ui-host/reactive.tsx)。
- 控件使用非空字面量 `key`。基础宿主每屏 16 个控件，支持 `view.widgets32` v1 可到 32 个，键全局唯一，顺序、类型和动作固定。动态值写在 `text={...}` 等属性里。不要使用任意 HTML、子文本、属性展开或动态子树。

## 有边界的页面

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

`runPage` 等挂载成功才向第二个回调分发 `onMount`（外层到内层、按节点顺序），随后按批取动作、等待第三个回调。返回 `true` 刷新，`false` 卸载，宿主释放子树、清空事件并确认后才反序分发 `onUnmount`。请在唤醒回调中等待时钟或设备，避免空转；等待期间不会并行派发点击。钩子是非空字面量动作，只能用于 `runPage`，不要与点击动作重名。[嵌套组件示例](../tests/integration/ui-host/page.tsx)。

手动 `mount` 时用 `await unmount(handle)` 归还前台，之后才能重新挂载或打开全屏 Canvas。所有别名一起失效，拒绝卸载时可以重试。两种路径都要求宿主支持 `view.unmount` v1；只有正常完成的页面有退出通知。异常尽力卸载，取消和强停由宿主收尾，不依赖应用回调做硬件清理。

## 局部求值

动手实验：[为什么第二次 Reset 没有重画？](inside-counter.md) 从输入回放追到 `Signal::set`、`memo` 和控件更新位图。

`import { signal, computed } from "@embedts/sdk/view"`。用 `const count = signal(0)`、`const doubled = computed(() => count.get() * 2)` 声明；事件或异步回调中 `count.set(count.get() + 1)`。在 `runPage` 直接返回的 `<view>` 中使用 ``<label key="n" text={`总计 ${doubled.get()}`} />``（置于布局内）。[完整例子](../tests/integration/ui-host/signals.tsx)。

- 状态限数字、字符串与布尔值。句柄只在词法作用域内使用，不支持赋给别名或作为 props 传递。`.set` 不触发同步渲染，连续修改在下一次唤醒合并；同值不置脏，数字区分正负零、合并 NaN。
- 编译器追踪字面量、`.get()`、模板、算术、比较、布尔运算、条件的两条分支。纯 `computed` 按源版本缓存，静态节点只求值一次。未知调用、普通 `let`、块体等无法证明安全的表达式每次求值；组件组合或非直接返回的页面仍做全量求值和字段差分。`runView` 的轮询语义不变。

## 主题与原生控件

[完整电量仪表](../tests/integration/ui-host/dashboard/scripts/main.tsx) 可以直接通过 `embedts app tests/integration/ui-host/dashboard --out target/bloom-meter` 编译。声明 `const level = signal(50)` 之后，把下面的 JSX 放在 `runPage` 的第一个回调中：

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

## 布局和画布

`row`、`column` 和 `grid` 在构建时计算矩形，不占用设备控件。最外层写 `x/y/width/height`，子项继承单元格，不再写坐标。支持嵌套、`padding`、`gap`，网格另有 `columns` 和 `rowGap`。布局参数用非负整数字面量，宽高及列数为正；余下的像素从第一行或列起依次分配。布局外的控件可以使用动态坐标。

### 一屏里既有控件又有图形

在 `<view>` 内用 `<canvas key="…" clear="…">`，不要 `open()`。它和按钮一样占一个控件槽。下面是 `runPage` 的视图回调；`gain` 是 `signal(60)`，在动作回调里执行 `if (action === "gain") gain.set(value)`。

```tsx
() => <view>
  <canvas key="meter" x={32} y={96} width={216} height={60} clear="#182f40">
    <rect x={8} y={12} width={gain.get() * 2} height={36} fill="#55d4ba" />
  </canvas>
  <slider key="level" x={40} y={192} width={200} height={14} value={gain.get()} onChange="gain" />
</view>
```

- 画布左上角是局部 `(0, 0)`。这里绿条从屏幕 `(40, 108)` 开始。把滑块拖到 0，条宽为零，之前的区域由背景和其他图元重新合成，不用自己擦除。
- `view.canvas` v1 支持不透明 RGB565 底色和 0–32 个直接 `<rect>`。画布位置为有符号 16 位整数，尺寸各 1–4096。局部坐标为有符号 16 位，宽高 0–65535；越界裁剪，不缩放。局部暂不接受 `text`、`pad`、圆角、嵌套布局或触摸参数。用同级原生控件做文字和交互。
- **越靠后越靠上**，画布不接收点击，也不会挡住后面的可点击控件；不要用它屏蔽输入。信号依赖包含所有矩形属性。画布内容变动时，传递该节点的新指令列表，由宿主确定局部刷新区域；不变时跳过提交。
- [Pulse Mixer 完整例子](../tests/integration/ui-host/mixer/scripts/main.tsx) 与[调试步骤](preview.md#同屏实验)。编译器按需启用 `view-canvas`。包声明 `view.canvas` v1，不需要为内嵌画布申请 `display`。旧宿主需先升级或另写不使用该能力的页面。

### 全屏命令式绘制

```tsx
import { open, rgb } from "@embedts/sdk/display";

export async function main(): Promise<void> {
  const s = open();
  const accent = rgb("#65d7fa");
  try {
    s.begin("#07121d");
    <canvas screen={s}>
      <rect x={80} y={90} width={320} height={220} radius={12} fill="#123" />
      <text x={100} y={110} text="Motion" fontSize={18} color={accent} />
    </canvas>;
    s.line(100, 230, 370, 180, "rgb(124, 232, 192)");
    await s.present();
  } finally { s.close(); }
}
```

独立的 `<canvas screen={s}>` 是一条绘图语句，不会自动开屏、清屏或提交。可与手写绘图循环交替，不能将它作为 `View` 或在同一屏同时租用 LVGL View 和 Screen。`rect`、`pad` 可以排进布局；`text` 使用绝对坐标。`pad` 的 `insetX/Y` 为文字偏移。色值支持 `#rgb`、`#rrggbb`、`rgb(r, g, b)` 三种不透明字面量（十进制整数通道 0..255），编译时转换；条件表达式可选色。动态调色板先用 `rgb(...)` 得到数值，不在板上解析字符串。原数字颜色语义不变，`begin()` 不传色保留上一帧。

[Motion Lab](../typescript/examples/motion-lab/scripts/main.tsx) 的 `controls` 同时定义绘制和点击。仅在 `releases` 变化时传入 `touch` 并令 `hitTest={true}`，此时不绘制、不执行文字表达式，按下和抬起都在同一 `pad` 才运行第一个命中的 `onTap`。命中区域是左闭右开的静态矩形，不包括网格间隙。正常绘制传 `hitTest={false}`，此时不触发动作。

[2048](../typescript/examples/games/2048/scripts/main.tsx) 用 TSX 画标题、背景和结果层，方块动画仍用命令式绘制。相册应用和扩展由 dangoOS 提供，见[扩展接入](exodus.md)。纯 `.ts` 游戏不必迁移。

## Pulse：让编译器接管一整帧

```tsx
import { open } from "@embedts/sdk/display";
import { signal, computed } from "@embedts/sdk/view";

export async function main(): Promise<void> {
  const s = open();
  const step = signal(0);
  const x = computed(() => 16 + step.get() * 4);
  try {
    for (let i = 0; i < 80; i++) {
      step.set(i);
      await s.present(
        <scene clear="#07121d" redraw="auto">
          <rect x={x.get()} y={120} width={24} height={48} fill="#58e1c1" />
          <rect x={160} y={80} width={12} height={128} fill="#ffaf67" />
        </scene>
      );
    }
  } finally { s.close(); }
}
```

`present(<scene ...>)` 包含开始、绘制和提交，不要在前面加 `begin()`。它只能直接出现在 `await screen.present(...)` 中，不是可存储的节点。手写 `begin` / `<canvas>` / `present()` 的语义不变。两种帧可以交替，调用任意别名的 `begin` 都会丢弃上一场景的缓存。

- `auto` 是默认值。AOT 只为至多 32 个可证明的直角实心矩形生成紧凑指令；保留属性顺序，不跳过求值。字面量、简单变量、可证明无副作用的信号读和计算可用。文字、圆角、任意函数调用等回退到普通绘制。`redraw="full"` 强制普通路径，适合作对照。
- 单缓冲 RGB565、背景与所有填充均不透明时，运行时才复用结果。首帧、换底色、手绘后及上次提交失败后完整绘制。局部帧取变化图层的**旧位置和新位置**，裁到屏内，恢复底色，再按原顺序重画与该区域相交的**所有**图层。移除上例第二个矩形即可观察前后遮挡差别。单个包围盒跨越很远时可能覆盖大部分屏幕。
- `present` 返回宿主是否发布了内容。静止帧仍经过异步提交点，可以返回 `false`，不表示应用崩溃。一般绘制模式仍要求宿主支持 `begin(0)` 保留像素。没有第二张帧缓冲，只有上一帧指令；未使用该优化的原生包不启用 `scene` 特性。

[同源动画对照](../tests/integration/ui-host/pulse/scripts/main.tsx)：只改 `redraw`。在 `tests/integration/ui-host` 运行 `cargo test --locked --offline --test pulse -- --nocapture`，对比 192 帧的 RGB565 像素、写入数和包围盒面积。主机数字不是实测面板带宽；设备例子按 `present` 返回计时，`late40` 是 191 个相邻完成间隔中严格大于 40 ms 的个数，不是主动限速器的跳帧计数。

`firstGap` 单列从第 1 次到第 2 次 `present` 返回的间隔，`restMax` 是其余 190 个间隔的最大值（ms）。两者不改变全样本统计。见[一帧的旅程](inside-a-frame.md)，跟着一条真板记录分清应用、UI、TE 和上传时间。
