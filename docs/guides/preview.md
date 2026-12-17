# 用 EmbedScope 实时调试

在电脑上运行可信的原生程序，用 Inspector 检查控件、点击和日志。不连板也可以调试。若只需复现一组固定输入，改用[离线回放](replay.md)，不需要安装 Inspector。`--scope` 与 `--out` 不能同时使用，均不提供沙箱，也不执行 `rust:` 本地扩展。

## 运行自己的应用

在空目录中准备 Rust 1.100+、本机 C 工具链和 libclang。已有启用 `scope` 的 CLI 和已配置 SDK 的工程，可直接执行最后一行。需要查看界面时另备 EmbedScope Inspector，不必检出它的源码。

```sh
cargo install embedts-builder --version 0.6.0-dev.1 --locked --features scope
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.1
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts dev counter/scripts/main.tsx --scope --watch --port 0
```

如需 `dev.2` 的多窗口刷新，用 `cargo install embedts-builder --version '=0.6.0-dev.2' --locked --features scope`，并让 `--sdk` 指向[同版独立工具包](first-app.md)的 `sdk/` 目录。

将输出的 `tcp://127.0.0.1:PORT` 交给 Inspector 或 `escope -d`。在 Inspector 里启用「发送点击 / Send taps」，点两次 Add，再点 Reset。预期计数依次为 1、2、0。只做模拟时，CLI 安装命令可加 `--no-default-features` 去掉 USB 支持。

## 仓库示例：滑块、按钮和自动重建

以下例子使用仓库中的测试应用，从仓库根目录运行。假定 `escope-desktop` 和 `escope` 已在 PATH 中，否则改用实际可执行文件路径。默认构建的 CLI 不含模拟器；设备固件也不依赖它。

```sh
cargo build --locked -p embedts-builder --features scope
target/debug/embedts dev tests/integration/ui-host/scope.tsx \
  --scope --watch --port 0 --inspector "$(command -v escope-desktop)"
```

`--inspector` 指向支持 `--live` 的可执行文件，关闭该窗口会结束本次模拟。Inspector 自动连接并刷新，**默认只选中控件**。切到「发送点击 / Send taps」，尝试以下操作：

1. 点 **Add**。[示例](../../tests/integration/ui-host/scope.tsx) 的 `count` 从 0 变成 25，`doubled` 变成 50。检查控件树中 `label` 的文字以及 `embedts.app` 日志。
2. 点滑块约 75% 处，再点 **Add**，计数变成 100。关闭开关再点 **Add**，计数不变。坐标由 LVGL 命中，不是直接改信号。
3. 把 `count.get() * 2` 改成 `count.get() * 3`，同时改掉 `Double` 文案并保存。窗口保持连接，应用从初始状态重新运行。故意写错类型，旧应用继续运行，错误在终端显示。恢复后再保存。

只需命令行或已有 Inspector？去掉 `--inspector`，使用终端打印的地址。默认端口 9337，`--port 0` 由系统分配。不要同时在同一端口运行 `escope simulate`，那是合成的参考设备而非你的程序。以下命令假设保留默认端口：

```sh
# 终端 A
target/debug/embedts dev tests/integration/ui-host/scope.tsx --scope --watch
# 终端 B
addr=tcp://127.0.0.1:9337
escope -d "$addr" info
escope -d "$addr" input tap 155 208
escope -d "$addr" ui tree
escope -d "$addr" display capture target/count.png
escope -d "$addr" logs --count 2
```

### 同屏实验

```sh
target/debug/embedts dev tests/integration/ui-host/mixer/scripts/main.tsx \
  --scope --watch --port 0 --inspector "$(command -v escope-desktop)"
```

在 Inspector 中选择「发送点击」。[Mixer](../../tests/integration/ui-host/mixer/scripts/main.tsx) 是图形交互示例，不驱动音频。先点画布空白处，步数不变；点画布和 **Next** 重叠处 `(350, 302)`，步数从 1 变 2。橙色游标在画布内从 `x=15` 移到 `47`，在屏幕上则从 `47` 移到 `79`。点滑条 `(144, 428)`，Gain 变成 25%，第三、第七和第十根柱子改变高度。树上只有一个 `canvas` 子节点，矩形不会各自创建一个控件。

离线回放时用 `--out` 替换实时选项并传 `--steps 32`，输入 JSON `{"view":[[0,3,0],[2,5,25]]}` 对应同一组动作。离线按控件索引注入，不做坐标命中。`nodes[].canvas` 保存 `clear` 和矩形列表，控件示意与真实 LVGL 截图要区分。

### 读懂实时模式的结果

- **程序**：`--watch` 每 250 ms 检查编译器读到的本地源码和显式 `--input` 文件。后台重新检查并复用 Cargo 增量缓存；新进程通过输入解析后替换旧进程。不是保留变量的热替换，也不保证运行出错后回滚。启动后超过 15 秒无宿主交互的进程会被终止，显式等待的时间除外。`--steps` 只用于离线模式。
- **View**：子进程发出 ABI 4 请求，由模拟器线程的 [LVGL 适配器](../../crates/ui-rslvgl/src/lib.rs) 绘制，导出实际对象几何、文本、状态。使用桌面 LVGL 配置和 Montserrat 字体，不承诺设备字库、中文覆盖或主题逐像素相同。点击在一次调用中产生按下和释放，`hold_ms` 推进 LVGL 时钟；回复最多等 120 ms 给应用更新机会，不代表业务一定成功。卸载后不再有可点控件。
- **全屏 Canvas**：用 `tests/integration/ui-host/pulse/scripts/main.tsx` 替换入口，观察随时间变化的 RGB565 图像。只传已提交的矩形脏区（`dev.2` 支持多个窗口），保留最后一帧；树只有 `canvas` 根，不伪造控件或触摸能力。跨 View / Canvas 切换后需要重新连接才能刷新握手时协商的输入能力。同屏合成走上面的 View 子节点，不是两个全屏所有者。只有声明了触摸或运动读取、已提交画面且仍在运行的全屏应用才接受点击。
- **诊断**：仅监听 `127.0.0.1`，最多 4 个本机连接，没有鉴权；只运行可信项目，不传私人数据。每个客户端独立冻结一份截图，启动日志回放最近 16 条。`frame_ms` 是最近两次桌面画面发布的墙钟间隔，包含空闲等待；Inspector 自动刷新是抽样，不是逐帧播放。`--live` 仅在回环地址使用 100 ms 目标周期，普通连接保持 1 秒，慢采集不并发追帧。未测的堆、PSRAM 等保留空值。`embedts.dev` 记录 Future 自身大小和一张 RGB565 图像的大小，不代表应用总占用。`nowMs` 和应用内统计来自虚拟时钟，不能作为真机性能。
- **输入**：实时模式接受与[离线回放](replay.md#离线输入约定)相同的 `--size`、启动参数、模拟电量和 IMU 样本。非空 `view` 和 `touch` 脚本仅用于离线模式。用 Ctrl+C 结束服务。回归测试：完整检出后在仓库根目录运行 `cargo test --locked -p embedts-builder --features scope --test scope`（Unix）。

## 在两种宿主中画同一个点

```sh
cli=target/debug/embedts
ui=tests/integration/ui-host
$cli dev "$ui/ink.ts" --input "$ui/ink.input.json" --out target/ink
$cli dev "$ui/ink.ts" --scope --watch --port 0 --inspector "$(command -v escope-desktop)"
```

[Ink](../../tests/integration/ui-host/ink.ts) 先画标题，之后 `readTouch(1000)` 等待边沿。只看 `pressed` 会漏掉两次轮询之间已经完成的短按；所以这里比较 `releases` 并取最后的有效坐标。离线运行预期三帧：初始画面、(80,160)、(136,212)。实时预览要先启用「发送点击」。模拟器按 `hold_ms` 定时释放，断开客户端不会卡在按下态，过早重按返回 Busy。停止时保留最后画面但关闭输入，切换应用清除接触状态。

全屏 `Screen` 支持填充/描边矩形、圆、圆角、线段、三角形、批量波形及文字。Canvas 使用[内置位图](../../crates/builder/src/preview/ascii.md)，字号 8–64，支持可打印 ASCII、换行、回车和制表，不支持的字符报错。不是 View 的 Montserrat，也没有模拟产品私有字体。软件绘图以实际写入估算覆盖，不能用来推断面板窗口或 DMA 次数。

**桌面内存**：`embedts.memory` 在轮询边界至多约每 500 ms 汇报一次，结束时再报。离线 `frames[].heap` 是 `[当前字节, 峰值字节, 累计申请次数]`，`canvas_bytes` 单列。桌面原生子进程只标记应用轮询期间（排除宿主回调）的分配，按分配时的所有者核销；不含分配头、堆碎片、协议、宿主控件和截图。CPU 位宽、分配器、Future 存放方式与设备不同，勿用它替代[真机预算](../knowledge/budgets.md)。
