# Motion Lab：S31 三轴分析仪

[入口](../typescript/examples/motion-lab/scripts/main.tsx)使用 EmbedTS 0.6.0-dev.1 构建器、SDK 和支持 `ts-capabilities`、`input.wait`、`sensor.motion`、`display.waveform` 的 dangoOS 固件。请用配套的 ABI 4 固件；v0.8.0 不能加载本版应用。安装前，构建器会对每个声明的服务查询设备；缺少必需服务时不发送 `begin`。

在仓库根目录构建和上传；输出目录必须不存在。不要让另一个串口监视器占用同一设备。

```sh
(cd rust && cargo build --locked -p embedts-builder)
cli=rust/target/debug/embedts
$cli app typescript/examples/motion-lab --sdk typescript/packages/sdk --out artifacts/motion
$cli push artifacts/motion/ts-motion-lab --port PORT --run --follow
```

## 屏幕与数据

屏幕为 480 × 480。[TSX 网格](tsx.md) 共用控件绘制和点击区域。`screen.waveform` 每批最多处理 9 段，三轴每次重绘需要 21 次绘图回调，原逐线实现需要 189 次（不计背景、网格与文字）。三条曲线分别显示最近 64 个样本的 X、Y、Z，绘图区之外的数值按上下界截断。首帧全屏，此后主要更新 336 × 200 的绘图区。俯仰和横滚由加速度向量估算，移动中会受线性加速度影响。磁力计是最近一次有效性快照，不是和 IMU 同步采样，也没有做航向校准。

| 操作 | 行为 |
| --- | --- |
| Hold / Live | 暂停、恢复曲线和回放游标；仍消费 FIFO，正在进行的录制继续。 |
| Rec / Cancel | 记录接下来的 100 个 IMU 样本或取消。写入单个 `motion-v1.json` 并读回逐字比较；下一次完整录制覆盖此文件。 |
| Replay / Stop | 在每个新 IMU 样本到来时回放一行，最后自动回到实时曲线。不是按原始时间戳精确重放。 |
| Source | 在加速度（mg）、角速度（°/s）、磁场（µT）之间切换；切源时清空曲线，不混用单位。 |
| Gain | 显示增益 1、2、4 倍轮换，不改变记录值。 |
| Export | 经 USB 控制台发送上次录制的 100 行 `motion.csv`，每轮最多五行。导出中再次点击不会重复启动。没有文件或读取失败时提示 `NO RECORDING`。 |

同一次运行中，回放和导出共享已读取的录制数据，下一次写入时缓存失效。正在导出的快照不受后续录制影响。记录位于 `/data/appdata/ts-motion-lab/motion-v1.json`。每行 11 个数，包在一个平铺的数值数组中：`ms,ax,ay,az,gx,gy,gz,mx10,my10,mz10,valid`。`ms` 为固件样本时间，磁场为 `floor(µT × 10)`。`valid` 的位 0、1、2 分别表示加速度、陀螺仪、磁场有效。绘图中的数值不能替代有效位。按下和抬起必须位于同一按钮；多个触点不是独立事件流。触觉反馈可选。

## 重现实机测量

保持默认 `self_test=false`，从启动起记录 `--follow` 的完整控制台输出，不操作屏幕。至少等待 **1810 秒**，确认设备日志中的 `motion.frames ms` 已超过 1800000；从设备退出应用，收到 `native stats` 和 `native app stop ... ok=true` 后结束日志跟随。指标是应用端 `present()` 成功返回的间隔，不代表物理像素扫描或端到端触摸延迟。

另做一轮自动操作测试：在临时副本的 `launcher.json` 设置 `args.self_test=true` 后重新构建，运行至少 21 秒。自动操作会覆盖此 ID 的上一条记录，依次触发暂停、恢复、切源、增益、录制、回放和导出，**不模拟电容屏硬件**。结束后装回默认配置。两类日志不能混用：操作测试的停帧和存储延迟会计入间隔。

```sh
# 开发验收工具只读现有日志。用户侧构建与 USB 上传不依赖 Python。
check=tests/integration/benchmarks/motion-lab/analyze.py
python3 "$check" soak.log --segments
python3 "$check" actions.log --seconds 20 --self-test --csv motion.csv
```

- 保护现有记录时，使用尚未安装的临时应用 ID，分析时加 `--app-id <临时ID>` 精确匹配。`--segments` 给出各约 10 秒区间的帧数、错过调度点数和 IMU 样本数；`cumulative_p95` / `cumulative_p99` 仍是从启动起的累计值。`cumulative_pending` 是累计峰值，`invalid.a/g/m` 是区间内无效的加速度、角速度或磁场快照数。即使 `drop=gaps=0`，存在无效快照的完整日志也会输出 `status: failed`、返回非零退出码，不可作为长稳通过证明。
- 每 10 秒输出一次累计值。`frames.n` 为成功提交次数，`miss` 为越过的 40 ms 调度时刻数。帧间隔直方图以 1 ms 分桶，≥500 ms 均入末桶，`max` 保留实值。百分位数使用最近秩，不平均各分段的百分位数。
- `imu.n` 只计 `fresh` 的 IMU 项；`drop` 是独立前台环形队列溢出数，`gaps` 为序号与 `n + drop` 不符的观察次数。两项均为零不能证明传感器硬件和上游采集绝无漏采。`pending` 是出队后剩余项数的峰值。`a/g/m` 是有效快照次数，`m` 不是磁场更新次数。
- `heap.live/peak` 仅统计应用经 ABI 分配器请求的字节，不含固件、加载段、对齐开销、栈或 framebuffer。STOP 后 `live=0` 表示这些申请已释放。`max_poll_us` 是最慢的 START/POLL 同步执行区间，不含在宿主等待的时间。

## 队列溢出和停止测试

单独构建 [probe](../tests/integration/benchmarks/motion-lab/probe)（测试 ID `ts-mbench-ui`，请确认设备上未占用）。不触碰屏幕，等待它读取第一个样本后故意休眠 950 ms，再读取一项。预期 `first=1`、`drop>0`、`pending=31`、`seq=drop+2`。看到 `probe.wait 60000` 后通过设备系统退出或由串口发送 `@mosaico stop`；不应等待完整 60 秒。重复启动检查首次序号和 `native stats ... live=0`。探针还会检查受限相册能力不可用、启动参数、缺失文件恢复以及 Canvas 绘制。不要把这轮刻意溢出的数据并入长测。

## 关联设备异常（dangoOS 49f7de2 起）

保留 `native app start` 到 `native app stop` 之间的 `motion.diag` 固件警告，而不只是 `ts[应用 ID]` 的输出。同一条分析命令在有警告时生成 `sensor_events`，按设备开机毫秒 `ms` 排序。跨核输出顺序不是采集顺序，不能把 `ms` 当作应用相对时间。

- `tick`：开始时刻、距上次任务开始的 `gap`、读长度时 FIFO 总帧数 `depth`、BMI270 读取错误标志和各阶段耗时（毫秒，含等待调度）。`slots` 包括相机维护和插槽扫描。慢周期和后续积压分开限频。
- `mag`：BMM150 所在总线、地址、首次失败的寄存器（`0x42` 为数据，`0x4a` 为状态）、错误和本次轮询是否成功恢复。整次轮询最多额外读一次，只重读失败的寄存器。数据重读无新转换或溢出不算恢复。另一颗磁力计可能在同轮提供有效值，所以单凭此条不能断定应用收到无效值。
- `dequeue`：队列出队时剩余条数和该条样本看到的磁场有效位。无丢样、无序号缺口时，按 `seq` 匹配从 1 开始的 `segment`；最后一个完整上报之后的样本标为 `null`。即使只在尾段明确看到 `valid=false` 也不算通过。

警告限频且控制台队列有上限，缺少警告不能证明总线从未出错。统计以应用累计计数为准，警告用于定位，不能用重读成功次数替代样本有效性检查。旧固件日志仍可离线分析，但无法倒推出具体事务错误。
