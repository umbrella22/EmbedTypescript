# 一帧的旅程：从 `tick.set(1)` 到屏幕

打开 [Pulse 的 TSX 源码](../tests/integration/ui-host/pulse/scripts/main.tsx)。它画了一条轨道，一枚每次移动 4 像素的游标，以及一条挡在游标前面的橙条。先想三个问题：`set` 时谁重画？为什么两次读 `x` 只算一次？为什么第 2 帧只改一小块，`await` 反而可能等最久？

## 1. 先看编译产物

```ts
const tick = signal(0);
const x = computed(() => 48 + (tick.get() % 96) * 4);
```

`@embedts/sdk/view` 给编辑器和类型检查器提供声明。真正决定这些调用做什么的是 [AOT 编译器](../rust/builder/src/aot/reactive.rs) 和 [原生 Runtime](../rust/runtime/src/reactive.rs)。在导出的 `src/app.rs` 中可以找到下面两行（省略冗余括号并换行，临时变量编号可能变化）：

```rust
let v8_tick = sdk::reactive::Signal::new(0.0_f64, sdk::reactive::same_number);
let v9_x = sdk::reactive::memo(
    || [v8_tick.version()],
    || -> sdk::Result<f64> {
        Ok(48.0_f64 + sdk::remainder(v8_tick.get(), 96.0_f64) * 4.0_f64)
    },
);
```

第一行创建一个存值和版本号的对象。第二行传给 `memo` 两个函数：第一个回答**上次的结果还能不能用**，第二个才计算坐标。编译器认识 `.get()` 和这里的运算，能在编译时把依赖缩成长度为 1 的版本号数组。运行时没有全局订阅表，也没有扫描整个页面的任务。

| 操作 | `tick` 的版本 | `x` 的行为 |
| --- | ---: | --- |
| 初始化，再 `tick.set(0)` | 0 | 同值不改版本，还没算过 `x` |
| 第 1 帧读两次 `x.get()` | 0 | 第一次算出 48，第二次命中缓存 |
| `tick.set(1)` | 1 | 改值和版本，不立即算、不发绘图命令 |
| 第 2 帧读两次 `x.get()` | 1 | 第一次算出 52，第二次直接取 52 |

这里缓存的是**上次的输入版本和结果**，不是所有算过的值。第 97 帧回到 48 仍要重新计算。数字比较区分 `+0` 和 `-0`，视两个 `NaN` 为相同。求值报错不更新缓存。嵌套 `computed` 可以追溯到底层信号，条件表达式保守追踪两个分支。普通可变变量、未知调用等无法证明安全时，编译器保留每次计算，不会因为猜错依赖而留下过期值。

**谁让界面更新？** Pulse 自己的 `for` 循环。对于 [原生控件页面](../tests/integration/ui-host/signals.tsx)，则由 [`runPage`](../rust/runtime/src/view.rs) 批量处理输入、等待唤醒，再按依赖和原生控件变化生成更新。两条路径共享 `signal`，但不是同一个渲染循环。`set` 不是 `render`。

## 2. TSX 最后变成什么

[编译器的 `jsx_scene`](../rust/builder/src/aot/jsx.rs) 解析 `await screen.present(<scene ...>)`。颜色 `#07121d` 变成带不透明度的 `0xff07121d`，即生成代码里的 `4278653469_f64`。两个 `x.get()` 都变成调用 `v9_x()?`。这份场景符合优化条件，因此它生成一组按原顺序排列的 `Tile`，交给 `screen.scene(...)`。板上没有 JSX 解析器、浏览器、React 或 Vue。

同样写 TSX，三个入口承担不同工作：

| 应用要做的事 | 入口 | 谁保留状态 |
| --- | --- | --- |
| 按钮、文字、滑条和布局 | `<view>` | 应用保存节点快照，宿主持有原生控件，按字段更新 |
| 控件间画小型仪表 | `<view><canvas key=…>…` | 宿主持有有界矩形指令表，LVGL 在树内按层合成 |
| 独占屏幕的动画、游戏 | `open()` + `<scene>` 或命令式 Canvas | 应用通过宿主操作像素表面；`auto` 额外保留上次安全提交的矩形列表 |

全屏 `open()` 和顶层 `mount()` 仍互斥。`<scene>` 的自动脏区不是所有绘制指令都能用：目前只为至多 32 个可分析的实心直角矩形生成该路径。文字、任意函数调用或强制 `redraw="full"` 等走普通绘制。仍可手写 `begin` / 绘图 / `present()`；不要在 `<scene>` 前多加一个 `begin`，它会使历史快照失效。

## 3. 亲手算一次第 2 帧

游标由 12×56 的主体和右侧 6×18 的小块组成。第 1 帧覆盖横向 `[48,66)`，第 2 帧覆盖 `[52,70)`。只画新位置，左边就会留残影。[`Snapshot::damage`](../rust/runtime/src/scene.rs) 比较前后两份指令，对变化项取新旧范围、裁剪并合成包围盒。这次是 `[48,70) × [212,268)`。

- **几何面积**：22 × 56 = 1,232 像素。先清这一块，再按原顺序重画所有和它相交的层。第 46 帧橙条自己没动，但仍要画在游标上面。
- **软件写入**：第 2 帧清除 1,232、背景 1,232、横线 44、主体 672、小块 108，共 3,288 次写入。同一位置可被多次覆盖。
- **驱动像素载荷**：这块 S31 按 4 列、2 行对齐窗口。横向扩成 `[48,72)`，24 × 56 × 2 = **2,688 B**。多出的两列来自已初始化的影子缓冲。这不含窗口命令和总线空闲时间。

第 97 帧从 428 跳回 48，单个包围盒会把中间一大片也包进去：398 × 56，驱动提交 400 × 56 × 2 = 44,800 B。这是用一个简单矩形控制复杂度的代价。第 1 帧无历史，直接建立全图 480 × 480 × 2 = 460,800 B。合计 `460800 + 190 × 2688 + 44800 = 1,016,320 B`，实测八轮局部重绘每轮都一样。全量对照每轮 88,473,600 B；局部路径的像素提交量约为全量的 1/87，**不代表速度快 87 倍**。

## 4. `await` 的两边是谁

S31 动态应用把编译好的原生程序封装成 `.etapp`。[ABI 4](host-abi.md) 是程序和固件之间的调用约定。`START` 建立并首次轮询 [应用实例](../rust/runtime/src/instance.rs)。当 [桥接层](../rust/runtime/src/bridge.rs) 请求 `WAIT_PRESENT`，应用可返回 `PENDING` 把执行权让给宿主。宿主处理完请求再 `POLL`。跨边界传的是请求和结果，不是 Rust Future 本身。`STOP` 在代码和分配器仍有效时释放应用状态。强停不能依赖应用自己的正常退出钩子。

以下是 **dangoOS 的实现**，不是对所有 EmbedTS 宿主的要求：

```text
应用：画入应用缓冲 → 发布只读借用 → 等待 ─────── 收到 ACK → 画下一帧
                                        ↑
UI：                   取帧 → 拷入影子 → 归还应用借用 → 交给显示任务
                                                    ↓
显示任务：                                    持有影子 → 等 TE → 分块上传 → 归还影子
```

这里有两份不同的使用权。应用拿回的是自己的绘图缓冲；DMA 还在使用显示任务持有的影子缓冲。完整覆盖可以写另一块空闲影子，局部修改则不能随便选一块旧底图。为了保证未改的像素仍然正确，当前宿主等两槽都空闲才允许局部写入。信号只是让 UI 提前醒来，不能代替所有权检查。

要跨仓跟代码，从 dangoOS 的 `firmware/os/src/` 开始：`apps/ts/native.rs` 驱动 `START/POLL/STOP` → `apps/ts/board.rs` 发布并等待 → `shell/runtime/frames.rs` 拷贝、确认、交接 → `services/display/plane.rs` 同步并上传 → `services/display/lvgl_port.rs` 的 `ScreenLease::drop` 释放影子。板级分块和 SPI 在 `firmware/platform/s31/src/display.rs`。编译器不需要知道 S31 的引脚或屏幕时序。

## 5. 为什么一个 2,688 B 的小更新会等 52 ms

2026-12-15，诊断固件 `045c1bc`，Pulse 局部重绘第 3 轮。以第 1 帧应用收到 ACK 为零点，所有时间来自同一设备时钟：

| 相对时刻 | 发生的事 |
| ---: | --- |
| −0.111 ms | 显示任务开始处理第 1 帧，等 TE 16.147 ms，随后全图上传 30.007 ms |
| 0 ms | 应用收到第 1 帧 ACK，开始下一轮 |
| 1.179 ms | 第 2 帧已就绪，但还不能在上一张影子上写 |
| 46.043 ms | 第 1 帧上传返回 |
| 51.151 ms | UI 取走第 2 帧，距上一帧上传返回又过了 5.108 ms |
| 51.901 ms | 拷贝完成，归还应用缓冲借用 |
| 52.385 ms | 显示任务开始处理第 2 帧 |
| 52.404 ms | 应用收到第 2 帧 ACK |
| 67.163 ms | 第 2 帧上传返回；其中实际上传阶段只占 1.003 ms |

`52.404 = 1.179 + 49.972 + 0.750 + 0.503`。大头是排队，它包含和上一帧重叠的时间，不能再把两帧的 TE 和传输耗时加上去。相邻两次上传返回实际相差 **21.120 ms**。两种间隔都不能直接当成面板光学帧率。

`0592290` 没有关闭 TE。它只在前台局部帧已排队时，用影子释放通知提前结束 UI 的空闲期；5 ms 定时器照常兜底，输入、退出、转场和写权限都在原主循环复查。两版各 4 轮、各 764 个局部帧间隔，上传返回到 UI 取下一帧的 P95 从 5.584 降至 1.731 ms，ACK 间隔 P95 从 19.616 降至 17.043 ms。两边仍各有两次超过 40 ms，都在第 1 → 2 帧。**优化的是调度抖动，首张全图的传输成本仍在。**

## 6. 自己验证，不需要接板

从仓库根目录运行。编译器和依赖已安装时可追加 `--offline`。先用 `dev` 单步看第 2、46、97 帧，再对照 `src/app.rs`；最后跑逐像素测试。创建单独的临时应用是为了不把仓库的动态 `s31` profile 带进静态导出，不需要改原工程。

```sh
(cd rust && cargo build --locked -p embedts-builder)
cli="$PWD/rust/target/debug/embedts"
lab=$(mktemp -d)
cp -R tests/integration/ui-host/pulse "$lab/pulse"
entry="$lab/pulse/scripts/main.tsx"
"$cli" dev "$entry" --sdk "$PWD/typescript/packages/sdk" --out "$lab/replay" --locked
"$cli" build "$entry" --sdk "$PWD/typescript/packages/sdk" --mode static \
  --target "$(rustc --print host-tuple)" --emit rust --locked \
  --launcher "$lab/pulse/launcher.json" --out "$lab/rust"
echo "$lab/replay/index.html" "$lab/rust/src/app.rs"
(cd tests/integration/ui-host && cargo test --locked --test pulse -- --nocapture)
```

桌面重放用虚拟时钟。静态 Rust 工程展示的是同一前端的生成结果，不是 S31 机器码。设备报告的 `firstGap` 是第 1 → 2 帧的应用间隔，`restMax` 是其余 190 个间隔的最大值；`late40`、P95、P99 和最大值仍包含全部 191 个间隔。不要把 `firstGap` 当成从启动到首帧的用时。

**练习**：只在临时副本里把 `% 96` 换成 `% 48`。先预测哪几帧会出现宽脏区，再向新目录回放。然后把 `redraw="auto"` 换成 `"full"`。如果两条路径画面不同，应先修正确性，再讨论性能。想跟踪原生控件而非像素，接着读 [Signals 与 Mixer 实验](preview.md)。
