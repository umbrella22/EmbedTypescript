# `embedts dev`：用桌面回放检查一次更新

`dev` 在电脑上编译并运行真实的 TypeScript/TSX 生成程序。浏览器只显示采集结果，不执行应用，也不需要接开发板。它是模拟器的第一步，适合复现一组已知输入；目前还不是实时点按、自动监视文件的设备仿真器。

## 先试三个例子

在仓库根目录构建一次 CLI，输出目录必须是新目录。已缓存 Cargo 依赖时可加 `--offline`。需要本机 Rust 工具链和链接器，不需要 S31 交叉编译器、设备固件、Node 或 Python。

```sh
(cd rust && cargo build --locked -p embedts-builder)
cli=rust/target/debug/embedts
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

## 输入约定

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
- 已接入 View 协议、时钟、日志、上述输入及 RGB565 矩形。没有实现的 Canvas 操作（例如文字、圆角）、物理触摸、存储、网络和产品扩展不能当作已仿真。未提供电量或 IMU 时请求会报错。应用可以先查询能力。

## 读懂证据

`frames` 记录挂载、非空输入、控件变更、卸载和 Canvas 提交。View 是用协议中的位置、文案、颜色、值等重建的示意图，不是 LVGL 字形或抗锯齿参考。Canvas 从软件缓冲取半开区间 `[left,top,right,bottom]`，`runs` 交替记录连续像素数量和 RGB565 整数，按行回放。每次重新开屏的第一帧都包含整屏快照。`writes` 包含重叠写入，和覆盖面积不同。帧数据超过 16 MiB 时应减少步数。日志仅保留前 512 行，每行最多 512 个字符。

`host_us` 包含主机采集开销，`future_bytes` 是桌面 Future 自身大小，不含堆指向的数据。虚拟 `sleep`、设备样本时间和每次 `present` 的 16 ms 只为驱动应用，不是计时基准；不可从回放日志推断 S31 的 FPS、系统堆或面板延迟。实机对照见 [GEN-024](genesis.md)。

读代码时可从 [TSX 降级](../rust/builder/src/aot/jsx.rs) 的 `jsx_scene` 或 `page_renderer` 出发，跟到 [场景回放](../rust/runtime/src/scene.rs) 或 [页面提交](../rust/runtime/src/view.rs)，再看[桌面宿主](../rust/builder/src/preview/host.rs) 实际收到了什么。测试入口为 [test_preview.py](../tests/integration/test_preview.py)。
