# 用固定输入回放应用

`embedts dev --out` 在本机执行原生应用，生成可离线打开的 `index.html` 和可供测试读取的 `trace.json`。需要 Rust 和本机链接器，不需要开发板、目标固件或 Inspector。只运行可信源码；回放包含应用文本和日志，不要把私人数据写进可分发的文件。

已有[计数器工程](first-app.md)时，在它的父目录运行（这里假设 `embedts` 在 PATH 中）：

```sh
embedts dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

打开 `replay/index.html` 单步播放。要用鼠标点击真实 LVGL 控件，换用[实时调试](preview.md)；离线 View 的事件是按控件下标注入的。

## 仓库示例：信号、动画和仪表

在仓库根目录构建源码版 CLI，输出目录必须是新目录。已缓存 Cargo 依赖时可加 `--offline`。

```sh
cargo build --locked -p embedts-builder
cli=target/debug/embedts
ui=tests/integration/ui-host

$cli dev "$ui/signals.tsx" --input "$ui/signals.input.json" --size 320x360 --out target/demo-signals
$cli dev "$ui/pulse/scripts/main.tsx" --out target/demo-pulse
$cli dev "$ui/dashboard/scripts/main.tsx" --input "$ui/dashboard.input.json" --out target/demo-dashboard
```

打开各输出目录的 `index.html`，拖动时间线或切换覆盖框。

| 想验证什么 | 看哪一帧 | 改一处，再用新目录重跑 |
| --- | --- | --- |
| 两次 `set` 怎么影响 `computed`？ | [signals](../../tests/integration/ui-host/signals.tsx) 第 3 帧，计数器从 `0/0` 到 `4/4`，中间没有 `2/2` 的画面 | 删除 [输入](../../tests/integration/ui-host/signals.input.json) 中一个 `[0, 2, 0]`。也可以保留两次点击，把 `twice` 的 `* 2` 改为 `* 3`。先预测结果，再验证。 |
| 移动为什么不会留残影？ | [Pulse](../../tests/integration/ui-host/pulse/scripts/main.tsx) 第 2 帧是 22 × 56，包含前后两个位置；第 46 帧观察遮挡；第 97 帧回到起点，左右两端各有两个窗口 | 将 `redraw="auto"` 改为 `redraw="full"`，关闭覆盖框对比画面，再打开看写入和面积。 |
| 原生输入和应用回写有何区别？ | [仪表](../../tests/integration/ui-host/dashboard/scripts/main.tsx) 第 3 帧 Slider 先到 80，下一帧标签才从 50% 变成 80% | 修改 [输入](../../tests/integration/ui-host/dashboard.input.json) 的电量或目标值，观察开关暂停和恢复时的控件树。 |

## 离线输入约定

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

## 没有屏幕：按顺序回放扩展服务

**源码版**。使用上面的仓库构建。第一条 `dev` 命令只回放一次读数，不会读真实水表。第二条是可选的实时调试，需先用 `cargo build --locked -p embedts-builder --features scope` 重新构建。

```sh
entry=examples/water-meter/main.ts
fixture=examples/water-meter/input.json
target/debug/embedts dev "$entry" --input "$fixture" --out target/read-once
# 下面一条需要 CLI 启用 scope
target/debug/embedts dev "$entry" --input "$fixture" --scope --port 0 --watch
```

`services` 是本地响应脚本，不是通用 RPC 转发。只接受编译器在应用调用里收集到的扩展名和版本。一次请求对应一项，最多 512 项。必须包含 `name`、`version`、`args` 数组，且 `ok` 与 `error` 二选一。`void` 用 `"ok": null`，正常的业务拒绝可用 `"ok": false`；`"error": "offline"` 则走 TS 的异常分支。脚本中的版本是本次回放声明支持的版本，不能证明硬件也有该服务。

复制一份 [input.json](../../examples/water-meter/input.json)，把最后一项的 12 改为 11。用副本作为 `--input`，换一个输出目录再运行。业务实际发出 `[1000, 1012, 12]`，第二个请求不匹配，终端应报告 `service order or arguments differ at index 1`。名称、顺序、参数错误即使被 TS 捕获，也不能使回放通过。正常退出时不允许剩余响应；达到步数上限则在 `unused_services` 里报告剩余数量。

无帧的 HTML 显示服务时间线而非黑屏。示例应先后出现 `water.read`、`water.enqueue`，日志为 `queued 12 L`。`meta.services` 只记名称、版本、虚拟时刻和宿主返回状态；`ok` 不代表设备上报成功。`max_host_poll_us` 是桌面最长一次轮询，含宿主和采集开销。

`--scope` 用日志协议传 `embedts.service`、`embedts.memory` 与应用日志；连接后只补发最近 16 条。服务遥测不包含参数、返回值或错误原文，应用自己打印的内容及本机终端的未捕获异常不受此保护。无屏 `--scope --watch` 即使第一次调用就抛错也会保留监听与最近日志；修正输入文件后可在同一连接查看新一代。无屏 IMU 的等待仅由定时器唤醒，不创建空白屏幕。纯无屏程序不创建桌面 LVGL 屏幕，也不宣告截图、控件树和点击能力。启用 `scope` 的 **CLI** 仍需链接桌面显示依赖。

## 读懂回放证据

`frames` 记录挂载、非空输入、控件变更、卸载和 Canvas 提交。View 是用协议中的位置、文案、颜色、值等重建的示意图，不是 LVGL 字形或抗锯齿参考。全屏 Canvas 每次重新开屏的第一帧都包含整屏快照，之后区分三个量：

- `damage` 是半开外包框 `[left,top,right,bottom]`，无变化为 `null`。`runs` 仍按**整个外包框**逐行回放，交替记录连续像素数和 RGB565 整数；不要按分区重切它。
- **源码版**：多个窗口时另有 `regions`，每项与 `damage` 使用相同格式。覆盖面积是这些不相交窗口的面积之和。无此字段时按 `damage` 计算。第 97 帧的外包框有 22,288 像素，但四窗只覆盖 1,560 像素。
- `writes` 包含清底和重叠图层的重复写入。同一帧为 3,736 次，不是传输字节数。

实时 `--scope` 不传离线回放的外包框编码。一个内部请求携带同一帧的所有窗口，接收端先验证整包，再一次发布，避免先看到旧位置消失、再看到新位置出现。离线帧数据超过 16 MiB 时应减少步数。日志仅保留前 512 行，每行最多 512 个字符。

`host_us` 包含主机采集开销，`future_bytes` 是桌面 Future 自身大小，不含堆指向的数据。虚拟 `sleep`、设备样本时间和每次 `present` 的 16 ms 只为驱动应用，不是计时基准；不可从回放日志推断 S31 的 FPS、系统堆或面板延迟。应用提交和面板传输的区别见[一帧的旅程](../knowledge/inside-a-frame.md)。

读代码时可从 [TSX 降级](../../crates/builder/src/aot/jsx.rs) 的 `jsx_scene` 或 `page_renderer` 出发，跟到 [场景回放](../../crates/runtime/src/scene.rs) 或 [页面提交](../../crates/runtime/src/view.rs)，再看[桌面宿主](../../crates/builder/src/preview/host.rs) 实际收到了什么。测试入口为 [test_preview.py](../../tests/integration/test_preview.py)。
