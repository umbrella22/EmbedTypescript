# `embedts dev`：实时调试与离线回放

两种模式都在电脑上用同一套 AOT 和原生 Runtime 运行可信的 TypeScript/TSX 应用，不用连板。想改代码、点控件、看应用响应，选 `--scope`；想复现一组固定输入、逐帧查脏区，选 `--out`。两者互斥，都不是沙箱，也不执行 `rust:` 本地扩展。

## 在 EmbedScope 中运行 TSX

**不检出源码**：准备解包后的 `@embedts/sdk` 0.6.0-dev.1 和 Rust 1.100+。已有应用配置好 SDK 时可跳过 `init`。

```sh
cargo install embedts-builder --version 0.6.0-dev.1 --locked --features scope
embedts init counter --sdk /path/to/sdk
embedts dev counter/scripts/main.tsx --scope --watch --port 0
```

将输出的 `tcp://127.0.0.1:PORT` 交给 Inspector 或 `escope -d`。也可加 `--inspector /path/to/escope-desktop` 拉起支持 `--live` 的 Inspector。只运行可信应用。

**开发仓库示例**：以下从 EmbedTypescript 根目录执行，假设 EmbedScope 源码在相邻目录；用已安装的客户端时无需该仓库。构建实时版 CLI 需要本机 Rust、C 工具链和 libclang；Inspector 用其自己的桌面构建环境。只启用 `scope` 时可加 `--no-default-features` 去掉 USB 支持。默认 CLI 和设备不依赖这个模拟器。

```sh
cargo build --locked -p embedts-builder --features scope
(cd ../EmbedScope && cargo build --locked -p escope-desktop -p escope-cli)

target/debug/embedts dev tests/integration/ui-host/scope.tsx \
  --scope --watch --port 0 --inspector ../EmbedScope/target/debug/escope-desktop
```

`--inspector` 指向支持 `--live` 的可执行文件，关闭该窗口会结束本次模拟。Inspector 自动连接并刷新，**默认只选中控件**。切到「发送点击 / Send taps」，尝试以下操作：

1. 点 **Add**。[示例](../tests/integration/ui-host/scope.tsx) 的 `count` 从 0 变成 25，`doubled` 变成 50。检查控件树中 `label` 的文字以及 `embedts.app` 日志。
2. 点滑块约 75% 处，再点 **Add**，计数变成 100。关闭开关再点 **Add**，计数不变。坐标由 LVGL 命中，不是直接改信号。
3. 把 `count.get() * 2` 改成 `count.get() * 3`，同时改掉 `Double` 文案并保存。窗口保持连接，应用从初始状态重新运行。故意写错类型，旧应用继续运行，错误在终端显示。恢复后再保存。

只需命令行或已有 Inspector？去掉 `--inspector`，使用终端打印的地址。默认端口 9337，`--port 0` 由系统分配。不要同时在同一端口运行 `escope simulate`，那是合成的参考设备而非你的程序。以下命令假设保留默认端口：

```sh
# 终端 A
target/debug/embedts dev tests/integration/ui-host/scope.tsx --scope --watch
# 终端 B
escope=../EmbedScope/target/debug/escope
addr=tcp://127.0.0.1:9337
$escope -d "$addr" info
$escope -d "$addr" input tap 155 208
$escope -d "$addr" ui tree
$escope -d "$addr" display capture target/count.png
$escope -d "$addr" logs --count 2
```

### 同屏实验

```sh
target/debug/embedts dev tests/integration/ui-host/mixer/scripts/main.tsx \
  --scope --watch --port 0 --inspector ../EmbedScope/target/debug/escope-desktop
```

在 Inspector 中选择「发送点击」。[Mixer](../tests/integration/ui-host/mixer/scripts/main.tsx) 是图形交互示例，不驱动音频。先点画布空白处，步数不变；点画布和 **Next** 重叠处 `(350, 302)`，步数从 1 变 2。橙色游标在画布内从 `x=15` 移到 `47`，在屏幕上则从 `47` 移到 `79`。点滑条 `(144, 428)`，Gain 变成 25%，第三、第七和第十根柱子改变高度。树上只有一个 `canvas` 子节点，矩形不会各自创建一个控件。

离线回放时用 `--out` 替换实时选项并传 `--steps 32`，输入 JSON `{"view":[[0,3,0],[2,5,25]]}` 对应同一组动作。离线按控件索引注入，不做坐标命中。`nodes[].canvas` 保存 `clear` 和矩形列表，控件示意与真实 LVGL 截图要区分。

### 读懂实时模式的结果

- **程序**：`--watch` 每 250 ms 检查编译器读到的本地源码和显式 `--input` 文件。后台重新检查并复用 Cargo 增量缓存；新进程通过输入解析后替换旧进程。不是保留变量的热替换，也不保证运行出错后回滚。启动后超过 15 秒无宿主交互的进程会被终止，显式等待的时间除外。`--steps` 只用于离线模式。
- **View**：子进程发出 ABI 4 请求，由模拟器线程的 [LVGL 适配器](../crates/ui-rslvgl/src/lib.rs) 绘制，导出实际对象几何、文本、状态。使用桌面 LVGL 配置和 Montserrat 字体，不承诺设备字库、中文覆盖或主题逐像素相同。点击在一次调用中产生按下和释放，`hold_ms` 推进 LVGL 时钟；回复最多等 120 ms 给应用更新机会，不代表业务一定成功。卸载后不再有可点控件。
- **全屏 Canvas**：用 `tests/integration/ui-host/pulse/scripts/main.tsx` 替换入口，观察随时间变化的 RGB565 图像。只传已提交的矩形脏区，保留最后一帧；树只有 `canvas` 根，不伪造控件或触摸能力。跨 View / Canvas 切换后需要重新连接才能刷新握手时协商的输入能力。同屏合成走上面的 View 子节点，不是两个全屏所有者。只有声明了触摸或运动读取、已提交画面且仍在运行的全屏应用才接受点击。
- **诊断**：仅监听 `127.0.0.1`，最多 4 个本机连接，没有鉴权；只运行可信项目，不传私人数据。每个客户端独立冻结一份截图，启动日志回放最近 16 条。`frame_ms` 是最近两次桌面画面发布的墙钟间隔，包含空闲等待；Inspector 自动刷新是抽样，不是逐帧播放。`--live` 仅在回环地址使用 100 ms 目标周期，普通连接保持 1 秒，慢采集不并发追帧。未测的堆、PSRAM 等保留空值。`embedts.dev` 记录 Future 自身大小和一张 RGB565 图像的大小，不代表应用总占用。`nowMs` 和应用内统计来自虚拟时钟，不能作为真机性能。
- **输入**：实时模式接受与下文相同的 `--size`、启动参数、模拟电量和 IMU 样本。非空 `view` 脚本仅用于离线模式。用 Ctrl+C 结束服务。回归测试：完整检出后在仓库根目录运行 `cargo test --locked -p embedts-builder --features scope --test scope`（Unix）。

## 在两种宿主中画同一个点

```sh
cli=target/debug/embedts
ui=tests/integration/ui-host
$cli dev "$ui/ink.ts" --input "$ui/ink.input.json" --out target/ink
$cli dev "$ui/ink.ts" --scope --watch --port 0 --inspector ../EmbedScope/target/debug/escope-desktop
```

[Ink](../tests/integration/ui-host/ink.ts) 先画标题，之后 `readTouch(1000)` 等待边沿。只看 `pressed` 会漏掉两次轮询之间已经完成的短按；所以这里比较 `releases` 并取最后的有效坐标。离线运行预期三帧：初始画面、(80,160)、(136,212)。实时预览要先启用「发送点击」。模拟器按 `hold_ms` 定时释放，断开客户端不会卡在按下态，过早重按返回 Busy。停止时保留最后画面但关闭输入，切换应用清除接触状态。

全屏 `Screen` 支持填充/描边矩形、圆、圆角、线段、三角形、批量波形及文字。Canvas 使用[内置位图](../crates/builder/src/preview/ascii.md)，字号 8–64，支持可打印 ASCII、换行、回车和制表，不支持的字符报错。不是 View 的 Montserrat，也没有模拟产品私有字体。软件绘图以实际写入估算覆盖，不能用来推断面板窗口或 DMA 次数。

**桌面内存**：`embedts.memory` 在轮询边界至多约每 500 ms 汇报一次，结束时再报。离线 `frames[].heap` 是 `[当前字节, 峰值字节, 累计申请次数]`，`canvas_bytes` 单列。桌面原生子进程只标记应用轮询期间（排除宿主回调）的分配，按分配时的所有者核销；不含分配头、堆碎片、协议、宿主控件和截图。CPU 位宽、分配器、Future 存放方式与设备不同，勿用它替代[真机预算](budgets.md)。

## 离线回放：先试三个例子

在仓库根目录构建一次 CLI，输出目录必须是新目录。已缓存 Cargo 依赖时可加 `--offline`。需要本机 Rust 工具链和链接器，不需要 S31 交叉编译器、设备固件、Node 或 Python。

```sh
cargo build --locked -p embedts-builder
cli=target/debug/embedts
ui=tests/integration/ui-host

$cli dev "$ui/signals.tsx" --input "$ui/signals.input.json" --size 320x360 --out target/demo-signals
$cli dev "$ui/pulse/scripts/main.tsx" --out target/demo-pulse
$cli dev "$ui/dashboard/scripts/main.tsx" --input "$ui/dashboard.input.json" --out target/demo-dashboard
```

打开输出目录的 `index.html`，可以离线播放、前后单步、拖动时间线、开关覆盖框。旁边的 `trace.json` 可以单独交给测试程序。两者包含程序文字和日志，不要把私人数据写入可分发的回放。

| 想验证什么 | 看哪一帧 | 改一处，再用新目录重跑 |
| --- | --- | --- |
| 两次 `set` 怎么影响 `computed`？ | [signals](../tests/integration/ui-host/signals.tsx) 第 3 帧，计数器从 `0/0` 到 `4/4`，中间没有 `2/2` 的画面 | 删除 [输入](../tests/integration/ui-host/signals.input.json) 中一个 `[0, 2, 0]`。也可以保留两次点击，把 `twice` 的 `* 2` 改为 `* 3`。先预测结果，再验证。 |
| 移动为什么不会留残影？ | [Pulse](../tests/integration/ui-host/pulse/scripts/main.tsx) 第 2 帧是 22 × 56，包含前后两个位置；第 46 帧观察遮挡；第 97 帧回到起点，包围盒变宽 | 将 `redraw="auto"` 改为 `redraw="full"`，关闭覆盖框对比画面，再打开看写入和面积。 |
| 原生输入和应用回写有何区别？ | [仪表](../tests/integration/ui-host/dashboard/scripts/main.tsx) 第 3 帧 Slider 先到 80，下一帧标签才从 50% 变成 80% | 修改 [输入](../tests/integration/ui-host/dashboard.input.json) 的电量或目标值，观察开关暂停和恢复时的控件树。 |

### 离线输入约定

`--size WIDTHxHEIGHT` 默认 `480x480`，每边 1–1024，改变的是宿主尺寸，不会缩放应用写死的坐标。`--steps N` 默认 256，范围 1–4096，按 **Future 轮询**计数。`done=false` 表示主动停止采集，不是应用正常退出；定时器、输入等待等轮询不一定产生画面。单次运行另有 15 秒墙钟限制，非编译超时。只运行可信源码，不提供安全沙箱。`rust:` 本地扩展不参与回放。

`--input` 接受不超过 1 MiB 的 JSON 对象，所有字段可选：

```json
{
  "args": { "level": 2 },
  "view": [[0, 2, 0], [0, 2, 0]],
  "battery": 87,
  "motion": [[10, -31, 0, 1024, 15, 8, 3]]
}
```

- `args` 是启动参数。`view` 每项 `[第几次取事件, 控件下标, 值]`，前两者从 0 开始。按取事件次序排列，跨页面累计；同一次可以批量注入。按钮取 0，开关 0/1，滑块 0–100。下标可在控件树查看。不能向标签等静态节点投递。这里模拟的是原生动作，不是物理触摸坐标。
- `battery` 模拟固定有效电量百分比，不提供真实电流。`motion` 按时间排列，每行是七个整数 `[虚拟毫秒, ax, ay, az, gx, gy, gz]`，单位 mg 和 °/s。每次 `readMotion` 最多取一条到期样本，等待超时则 `fresh=false`，无磁场数据。`unused_view`、`unused_motion` 可检查输入是否消耗完。
- `touch` 为按时间排序的 `[虚拟毫秒,x,y,down]`，坐标必须在屏幕内，down 为 0 或 1；`unused_touch` 为未消费条数。触摸可提前唤醒 `readMotion`，但不会伪造 IMU 新样本。实时模式不用脚本化 `touch` 或 `view`。物理触控、存储、网络和产品扩展不能当作已仿真。未提供电量或 IMU 时请求会报错。应用可以先查询能力。

### 读懂回放证据

`frames` 记录挂载、非空输入、控件变更、卸载和 Canvas 提交。View 是用协议中的位置、文案、颜色、值等重建的示意图，不是 LVGL 字形或抗锯齿参考。Canvas 从软件缓冲取半开区间 `[left,top,right,bottom]`，`runs` 交替记录连续像素数量和 RGB565 整数，按行回放。每次重新开屏的第一帧都包含整屏快照。`writes` 包含重叠写入，和覆盖面积不同。帧数据超过 16 MiB 时应减少步数。日志仅保留前 512 行，每行最多 512 个字符。

`host_us` 包含主机采集开销，`future_bytes` 是桌面 Future 自身大小，不含堆指向的数据。虚拟 `sleep`、设备样本时间和每次 `present` 的 16 ms 只为驱动应用，不是计时基准；不可从回放日志推断 S31 的 FPS、系统堆或面板延迟。实机对照见 [GEN-024](genesis.md)。

读代码时可从 [TSX 降级](../crates/builder/src/aot/jsx.rs) 的 `jsx_scene` 或 `page_renderer` 出发，跟到 [场景回放](../crates/runtime/src/scene.rs) 或 [页面提交](../crates/runtime/src/view.rs)，再看[桌面宿主](../crates/builder/src/preview/host.rs) 实际收到了什么。测试入口为 [test_preview.py](../tests/integration/test_preview.py)。
