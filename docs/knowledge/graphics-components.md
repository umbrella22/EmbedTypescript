# 用 TypeScript 组织一帧图形

一块姿态仪每帧读一次传感器。横滚角决定地平线的斜率，也决定数字和警告色。如果三个地方各自读传感器，就可能显示三个时间点的状态。把读取放在循环开头，再把同一份数据交给绘图函数，代码顺序就解释了屏幕上的结果。

[实战派 C3](../../examples/c3-pfd/README.md) 把这件事分成三处。先看 [live.tsx](../../examples/c3-pfd/tsx/scripts/live.tsx) 里的采样、开帧与提交，再看 [dashboard.tsx](../../examples/c3-pfd/tsx/scripts/dashboard.tsx) 怎么处理掉线，最后看 [readouts.tsx](../../examples/c3-pfd/tsx/scripts/components/readouts.tsx) 怎么复用一张读数卡。

> 以下图形函数、`reactive` 和 `trackChanges` 需要配套的 `0.6.0-dev.6` CLI 和 SDK。已有应用可以继续使用 `signal` 和 `computed`。采用新写法时请重新生成应用。

## 从一个可运行的例子开始

保存为仓库根目录下的 `meter.tsx`。这里故意先提交一次，再改变数值提交第二次。

```tsx
import { open, type Draw } from "@embedts/sdk/display";
import { reactive, computed } from "@embedts/sdk/view";

function Meter({ value }: { value: number }): Draw {
  const caption = `${value}%`;
  <rect x={8} y={8} width={100} height={12} fill="#203040" />;
  <rect x={8} y={8} width={value} height={12} fill={value >= 80 ? "#ff9933" : "#33cc88"} />;
  <text x={8} y={24} text={caption} fontSize={16} color="#fff" />;
}

export async function main() {
  const level = reactive({ tenths: 350 });
  const percent = computed(() => Math.floor(level.tenths / 10));
  const screen = open();
  try {
    await screen.frame("#081020", () => {
      <Meter value={percent()} />;
    });
    level.tenths = 850;
    await screen.frame("#081020", () => {
      <Meter value={percent()} />;
    });
  } finally {
    screen.close();
  }
}
```

```sh
cargo build --locked -p embedts-builder
target/debug/embedts dev meter.tsx --sdk packages/sdk --size 240x320 --steps 16 --out target/meter-preview
```

用新的输出目录运行。回放里绿色的 35% 变成橙色的 85%。给字段赋值只更新状态，第二次 `frame` 才把新值交给显示端。单个局部数字也可以直接用 `let`。

## 一个标签到底做了什么

| 写法 | 谁拥有目标 | 执行结果 |
| --- | --- | --- |
| `<view>` 中的控件 | 页面宿主 | 挂载原生节点，可以接收动作、更新属性 |
| `<view>` 中的局部 `<canvas key="…">` | 页面宿主 | 一个有边界的控件，v1 只接受直接矩形，有独立的容量限制 |
| `await screen.frame(clear, ctx => { … })` | 显式打开屏幕的调用者 | 借出当前帧，按顺序画完后提交一次 |
| `<canvas screen={screen}>` | 显式打开屏幕的调用者 | 在当前帧追加命令，可与 `screen.line(...)` 等调用交织 |
| `await screen.present(<scene ...>)` | 同一位屏幕持有者 | 描述并提交完整的一帧，包含清屏色 |
| `<Meter value={v} />` | 外层图形目标 | 在这个位置执行函数，按书写顺序追加图元 |

矩形和文字看起来很像 SVG。区别在下一帧就能看出来。这里没有可查询的图元节点、继承样式或可单独移动的文字对象。先画背景再画读数，交换顺序就可能盖住文字。需要点击、焦点或原生布局时，先看[原生控件](../guides/tsx.md)。少量直线和三角形可以写成 `<line>` 和 `<triangle>`。需要循环生成刻度时，直接写接受 `Frame` 的普通函数，像[地平线](../../examples/c3-pfd/tsx/scripts/components/attitude.tsx)那样。

## 为什么让编译器传入绘制目标

这种调用约定常称为 destination-passing style（DPS）。编译器把当前屏幕的借用传给图形函数。每次调用先求参数和局部变量，再把片段中的指令依次写入同一个目标。函数不创建子屏幕，不持有一棵待比较的图形树，也不会替外层提交一帧。字符串、参数和命令缓冲仍有成本。

因此无需为仪表、刻度或图层逐项添加内建标签。上例的 `Meter` 就在应用里定义。它没有挂载回调和隐式初始化阶段。把查表数据放在循环外可以复用，放在函数体里就随调用重新计算。编译器不会猜测哪些语句只需运行一次。传感器、定时器和资源释放都应在可以看到执行次序的位置处理。

## 画面复杂时怎么拆文件

把带类型的普通函数放进独立的 `.tsx` 模块。用 `import type { Draw, Frame } from "@embedts/sdk/display"` 导入声明。标准 TypeScript 语言服务可从标签跳到函数，从属性跳到对应的 props 定义，并提供自动导入和补全。可用[多文件测试](../../tests/integration/editor/main.tsx)试一试。

- **复用一组图元**，用 `function Meter(props: Props): Draw`。可无参或接收一份可解构的记录，使用自闭合标签调用。每条 TSX 语句后写分号。支持普通的 `if`、`for` 和 `return;`。函数同步、非泛型，直接标注 SDK 导出的 `Draw`。它不能当作节点保存，也不能用 `Meter(props)` 直接调用。
- **混合命令、循环和标签**，用 `function tape(ctx: Frame, …): void`，在当前帧调用 `tape(ctx, …)`。同一个目标可以交给下一层函数。只传递直接形参，不能保存、返回或让异步任务捕获它。
- **控制设备和提交时机**，由 `main` 持有 `Screen`，在回调外采样。用同步内联箭头和块体，参数可省略。回调内不能开屏、关屏、再次开帧或等待异步操作。提前 `return;` 会结束当前函数，帧仍正常提交。需要结束主循环时在回调外判断。

`Draw` 的 TypeScript 定义是 `undefined`。这让同步函数可以省略返回值，同时排除普通 `void` 函数和异步函数。类型系统仍可能接受其他显式返回 `undefined` 的函数。标签能否绘制、借用范围和计算纯度最终由 `embedts check` 检查。旧的 `return <>…</>` 图形函数仍然可以嵌套使用。

## 什么时候需要响应式字段

一次采样的结果已经是快照，直接读 `data.roll` 即可。[回放](../../examples/c3-pfd/tsx/scripts/replay.tsx)则要比较前一帧，还要复用格式化的文字。这时用 `const state = reactive({ speed: 0, valid: false })`，读 `state.speed`，写 `state.speed = 64`。每个字段使用已有标量信号的相等判断和版本号。静态依赖分析可以分别追踪它们。无法证明的计算继续求值。

目前限定为直接绑定到 `const` 的非空对象字面量，字段显式写出名称和初值，值限数字、字符串、布尔值，保留类型推断。只按字段名读写。不要传递整个记录、展开、嵌套、使用动态键或依赖代理拦截。

### 把计算属性单独命名

```ts
import { reactive, computed } from "@embedts/sdk/view";
import { print } from "@embedts/sdk/system";

export async function main() {
  const meter = reactive({ tenths: 237 });
  const degrees = computed(() => Math.floor(meter.tenths / 10));
  const caption = computed(() => `${degrees()} C`);
  const previous = caption();
  meter.tenths = 241;
  print(previous);  // 23 C
  print(caption()); // 24 C
}
```

`caption()` 读取当前派生值，`previous` 是当时的快照。计算只能读可追踪的标量，采样和写入留在外层。已有 getter 和 `.get()` 可以保留。无法证明依赖的旧计算用 `.get()` 会每次执行，改成直接调用前请先移出副作用。详见[计算属性约束](../guides/tsx.md#局部求值)。

## 组件拆开后还能局部刷新吗

把下面的函数放在第一个例子的 `main` 前面。用 `<Bar value={percent()} />` 代替两处 `<Meter ... />`。这个版本只需要两个直角矩形，适合无法提供字体边界的宿主。

```tsx
function Bar({ value }: { value: number }): Draw {
  <rect x={8} y={8} width={100} height={12} fill="#203040" />;
  <rect x={8} y={8} width={value} height={12} fill="#33cc88" />;
}
```

只含顺序绘图标签的 `frame` 可以使用和 `scene` 的 `redraw="auto"` 相同的优化。编译器按书写顺序展开嵌套调用，整帧合计最多 32 条指令。纯矩形用紧凑指令。带文字、线段、三角形或圆角矩形的场景还需要宿主能给出可靠的覆盖范围。运行时对照上次成功提交的指令，恢复旧位置和新位置的背景，再按原顺序重画相交图层。静止帧仍会提交。用旧入口 `<scene redraw="full" …>` 可以对照完整重画的结果。

比如数字从 `12000` 变成 `9`，只画新字会留下四位残影。即使变化只有一个数字，压在它上面的斜线也可能需要重画。运行时会扩展变化区域，直到可以整条重画相交的斜线和文字。如果宿主不确定字形会覆盖哪些像素，就重画整帧。详见[场景与屏幕契约](../guides/canvas.md)。

## 文字每帧都要重新拼吗

上例将 `caption` 单独写成一个 `const`。当编译器能把模板字符串的输入归结为一到四个可直接读取的数字或布尔值时，它先记住输入。连续第二次遇到相同值才保留字符串，以后命中时复用格式化结果。每次都变化的读数不会额外复制一份进缓存。纯数字计算中的 `Math.sin`、`Math.cos`、`Math.atan2` 和 `Math.sqrt` 可以从第一次开始保留结果。

每个符合条件的局部常量在所属图形函数中只保留最近一组输入。两处调用交替传不同值可能一直无法命中。保存键和值占用空间，读取拥有所有权的字符串仍可能分配。普通函数调用、可变捕获、可选字段和依赖不完整的表达式继续求值。缓存只省计算，清屏后仍然要画文字。

### 文本的分配与借用

源码版编译器对只有一个插值的模板直接转换该值。组合模板按源码顺序把字面量、数字和布尔值写入同一个结果字符串。长文本仍可能扩容，插值里的函数也可能自行分配。无屏日志同样受益。

同步绘制 `<text>` 和 `<pad>` 时，编译器可以借用字面量、不可变的字符串局部变量和不可变记录上的普通字符串字段。例如 `<text text={caption} x={x} y={4} />` 可以直接读取上面的 `const caption`。如果 `caption` 可变，后面的属性求值又会改写它，这一次绘制仍使用读取时的值。跨帧保留的场景指令会保存自己的文本，宿主仍需在同步回调结束前复制要留用的内容。

使用配套的源码版编译器与运行时重新构建应用。静态集成需要重新导出应用并重新链接固件。无需更改现有 TSX 写法或宿主协议。

## 什么时候需要手动比较输入

可静态展开的帧让运行时判断哪些像素需要恢复即可。只有宿主明确允许省略整组命令时，才像 [C3 回放](../../examples/c3-pfd/tsx/scripts/replay.tsx) 一样，用 `trackChanges` 比较输入。这个函数也从 `@embedts/sdk/view` 导入。

```ts
import { trackChanges } from "@embedts/sdk/view";

const altitude = trackChanges();

function needsTape(height: number, climb: number, full: boolean) {
  return altitude(height, climb) || full;
}
```

每个直接绑定的 `const` 独立记住上一次调用的输入。首次返回 `true`。后续只要有一项变化就返回 `true`，同时记下新值。每个比较器固定接收 1 到 8 个数字或布尔值，数量和类型顺序要一致。`+0` 和 `-0` 分开比较，所有 `NaN` 视为相同。上例把比较放在 `|| full` 前面，使全量帧也能更新记录。

它无法得知绘制是否成功。换场景、宿主没有保留能力、提交失败或保留状态丢失时，调用者要强制完整重画。不要用它跳过采样、业务逻辑或者普通画布上的必要绘制。实时仪表盘始终读取完整快照。
