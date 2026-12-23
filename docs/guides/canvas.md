# Canvas 与场景绘制

需要原生按钮、滑块和自定义图形同屏时，在 [TSX 页面](tsx.md)内嵌 `<canvas>`。需要控制整屏像素和每帧提交时，用 `open()` 获取屏幕；重复绘制同一组矩形的动画还可以使用 `<scene>`。两种模式不能同时占用屏幕。

## 一屏里既有控件又有图形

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
- 使用 `0.6.0-dev.5` 编译器重新构建时，连续的整数坐标、尺寸和字面量颜色矩形可在编译期转换成只读 RGB565 指令块。动态矩形仍在原位置求值和校验，前后两段静态矩形不会跨过它合并。每次需要构造画布时，运行时把这些块按顺序复制到原有列表。该优化只适用于内嵌画布，保留完整列表传输和 32 个矩形的上限。
- [Pulse Mixer 完整例子](../../tests/integration/ui-host/mixer/scripts/main.tsx) 与[调试步骤](preview.md#同屏实验)。编译器按需启用 `view-canvas`。包声明 `view.canvas` v1，不需要为内嵌画布申请 `display`。旧宿主需先升级或另写不使用该能力的页面。

## 全屏命令式绘制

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

[Motion Lab](../../examples/motion-lab/scripts/main.tsx) 的 `controls` 同时定义绘制和点击。仅在 `releases` 变化时传入 `touch` 并令 `hitTest={true}`，此时不绘制、不执行文字表达式，按下和抬起都在同一 `pad` 才运行第一个命中的 `onTap`。命中区域是左闭右开的静态矩形，不包括网格间隙。正常绘制传 `hitTest={false}`，此时不触发动作。

[2048](../../examples/games/2048/scripts/main.tsx) 用 TSX 画标题、背景和结果层，方块动画仍用命令式绘制。相册应用和扩展由 dangoOS 提供，见[扩展接入](../integration/service-extensions.md)。纯 `.ts` 游戏不必迁移。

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
- 单缓冲 RGB565、背景与所有填充均不透明时，运行时才复用结果。首帧、换底色、手绘后及上次提交失败后完整绘制。局部帧取变化图层的**旧位置和新位置**，裁到屏内。每个窗口分别恢复底色，再按原顺序重画与它相交的**所有**图层。移除上例第二个矩形即可观察前后遮挡差别。
- **源码版**：[窗口规划器](../../crates/device/src/damage.rs)使用固定数组，最多保留 4 个互不重叠的半开矩形。重叠时合并；分开时若合并多画不超过 32 像素也合并。满时扩张额外面积最小的已有窗口，再检查有无新的重叠。它优先保证不漏画，不保证面积全局最小。32 是软件像素预算，不是面板测时。原生控件树中的 Canvas 也用同一规则标记内容变化，最终窗口由 LVGL 和驱动决定。
- `present` 返回宿主是否发布了内容。静止帧仍经过异步提交点，可以返回 `false`，不表示应用崩溃。一般绘制模式仍要求宿主支持 `begin(0)` 保留像素。没有第二张帧缓冲，只有上一帧指令；未使用该优化的原生包不启用 `scene` 特性。

[同源动画对照](../../tests/integration/ui-host/pulse/scripts/main.tsx)：只改 `redraw`。在 `tests/integration/ui-host` 运行 `cargo test --locked --offline --test pulse -- --nocapture`，对比 192 帧的 RGB565 像素、写入数、外包框和窗口覆盖面积。主机数字不是实测面板带宽；设备例子按 `present` 返回计时，`late40` 是 191 个相邻完成间隔中严格大于 40 ms 的个数，不是主动限速器的跳帧计数。

`firstGap` 单列从第 1 次到第 2 次 `present` 返回的间隔，`restMax` 是其余 190 个间隔的最大值（ms）。两者不改变全样本统计。见[一帧的旅程](../knowledge/inside-a-frame.md)，跟着一条真板记录分清应用、UI、TE 和上传时间。
