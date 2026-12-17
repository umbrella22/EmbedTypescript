# S31 宿主 ABI

本文只描述动态加载。链接 `.a` 或引入 Rust 源码包时使用 [静态宿主契约](static-host.md)，不使用此函数表。

S31 ABI 4 使用 32 位小端 RISC-V ILP32F。[`crates/device/src/abi.rs`](../../crates/device/src/abi.rs) 定义可执行应用与固件共用的 C ABI。加载器在 `dangoOS/firmware/os/src/apps/ts/`。

## 映像

`.etapp` 使用 `DGTSAOT\0` 魔数。其后七个小端 `u32` 依次记录 ABI 版本、入口偏移、初始化区大小、内存总大小、可执行区起止偏移和重定位数量。剩余数据为初始化区与按地址排序的 32 位相对重定位位置。加载器将内存总大小与文件大小分别限制在 256 KiB 内，校验 ABI 和可执行入口，复制初始化数据，清零 BSS，并为重定位值加上 PSRAM 基址。

升级需要支持 ABI 4 的固件和重新构建的 `.etapp`。应用沿用 `launcher.json` 中的 ID 即可访问已有数据。

## 生命周期

固件传入调用表并按 `START`、`POLL`、`STOP` 调用入口。应用保留不透明实例状态，`STOP` 释放该状态。可执行映像在释放完成前保持有效。应用分配和释放使用同一套宿主回调。

- 核心回调提供分配、释放、日志、时钟和休眠。宿主通过同一个等待槽接收休眠或像素帧提交，应用在下次 `POLL` 取结果。
- `surface` 回调处理 framebuffer 的打开、关闭、清屏、绘制和文字。未提供像素功能的宿主在 `open` 返回失败。应用完成打开后才使用其余像素回调。
- `request_view` 提交二进制 View 请求，S31 的 LVGL 线程串行处理。启动参数与 `request_json` 的存储请求使用 JSON。文件服务仅接受相对于 `/data/appdata/<id>` 的路径；`asset:recording/0.b64` 只读访问当前文件系统应用包内的资源。绝对路径、父目录段、反斜杠和对包资源的写入均被拒绝。已经执行的文件操作在释放实例前完成。
- 宿主在请求回调返回前复制输入。应用在 `POLL` 调用 `reply_service` 读取状态码和借用的字节区间，并在下次服务请求或 `STOP` 前读完。非零状态码的字节为 UTF-8 错误文本。
- 原生代码与固件权限相同。应用来源与固件采用同等信任。

### 运行时与宿主责任

[Instance](../../crates/runtime/src/instance.rs) 从 Idle 开始，`start(future)` 立即进行第一次轮询。Pending 后由宿主在请求完成时调用 `poll()`。正常完成或返回错误都进入 Finished，禁止再次轮询或重启，直至 `stop()`；停止可重复。无任务时 `poll()` 返回错误。单实例操作必须串行，不支持重入。该执行器不用自唤醒：宿主安排下一次轮询。

动态映像的宿主必须提供稳定的 `Api`、唯一状态槽和有效上下文，持续到 STOP 完成。动态模板独占该映像的分配回调和 panic 策略，同一映像同一时刻只能运行一个实例。`request_*` 必须先复制输入；`reply_service` 即使返回空切片也必须给合法非空指针，成功、拒绝、无效 JSON 和未接受请求是不同结果。适配层在借期内解码或复制，不能缓存 `Bytes` 指针。取消时宿主先取消或完成等待，不能向已停止的实例投递旧回执。随后 STOP 丢弃 future 和实例、清空状态槽，最后由宿主释放 View、画布、订阅和输出。异常停止不能依赖 UI 卸载通知；原生 panic 不具备异常隔离保证。

## display.waveform v1

服务复用 ABI 4 的 `surface.draw`，无需扩大调用表。`operation = 0x100 + n`，`2 ≤ n ≤ 10`。`coordinates[0]` 的低、高 16 位依次为起点 x 和等间距 step，随后五个字按低位在前的顺序各携带两个 y；所有分量均为有符号 16 位数。相邻批共享一个端点。宿主使用 `Draw::waveform_lines()` 还原同色线段，走原有裁剪和损坏区逻辑。没有跨边界指针。

`screen.waveform(x, center, step, limit, samples, cursor, scale, color)` 从 `cursor` 开始环读 2..4096 个有限数值，纵坐标为 `center - floor(clamp(sample * scale, -limit, limit))`，不修改数组。未声明可选降级的应用由打包器自动要求 `display.waveform: 1`。要兼容不提供该服务的宿主，必须显式声明为 `optional` 并自行用 `supports` 分支。

## 声明式 View

View 使用稳定键和有序控件列表。SDK 将文字和矩形变动合并成每个控件一条更新，将点击索引映射为类型化 action。协议定义在 [`crates/device/src/view_wire.rs`](../../crates/device/src/view_wire.rs)。

| 请求首字节 | 字节布局 | 成功回执 |
| --- | --- | --- |
| `1` Mount | `u8` 控件数。每个控件包括 `u8` 类型（标签 0、按钮 1，其余见下）、四个小端 `i32`（x、y、宽、高）、文本 | 零字节 |
| `2` Render | `u8` 记录数。每条记录包括 `u8` 控件索引和 `u8` 字段位图，按位置、尺寸、文字顺序附带变动字段。位图的低三位分别代表位置、尺寸和文字 | 零字节 |
| `3` PollActions | 单字节请求 | 按到达顺序排列的 `u8` 控件索引 |
| `4` Unmount | 单字节请求，需 `view.unmount` v1 | 删除子树、清空排队事件、归还前台后回复零字节 |

文本为小端 `u16` 字节长度加 UTF-8。位置和尺寸各由两个小端 `i32` 表示。控件索引从零开始。基础宿主 16 个控件，`view.widgets32` v1 扩展至 32 个，每次请求至多 16 KiB，事件队列最多保留最近 256 次点击。

`view.controls` v1 独立于 `view.unmount` 协商，基础标签/按钮的旧编码不变。新类型为 Switch 2、Slider 3、Progress 4、Image 5、Icon 6。类型字节后、矩形前追加以下字段：

1. 类型高位 `0x80` 表示样式：小端 `u32 color, accent`（0 继承或不透明 ARGB）、`u8 font`（0 继承、1/2/3 对应正文、标题、大标题）、`u8 radius`（255 继承）。
2. 2/3/4 附 `u8 value`（0..1 / 0..100 / 0..100）；5 附两个 `u8` 宽高（各 1..32）及紧排小端 RGB565 数据。仍有统一的矩形和文本字段，非文字控件文本长度为零。类型、样式、图像源在挂载期间固定。
3. `Render` 增加位 `0x08`，在已有字段之后附 `u8 value`。接收方校验整批索引、目标种类和范围后再修改。带交互控件的 `runPage` 改用单字节 `5` PollValues，逐事件返回 `[index:u8,value:u8]`，按钮值为 0。和 PollActions 共用一个消费队列，上限 256 **个事件**。

挂载在一次请求内创建并发布首屏，失败时释放已建控件。更新在修改控件前校验整批输入。宿主在应用退出时删除子树并释放事件队列。基于宿主 LVGL 根容器的接入见 [embedts-ui-rslvgl](../../crates/ui-rslvgl/README.md)。

### `view.canvas` v1：View 持有的局部画布

独立协商，不改变 ABI 4 入口、`display` 或原有控件的字节布局。使用 [View 编解码器](../../crates/device/src/view_wire.rs) 的 Rust 宿主在非画布 `WidgetSpec` / `Change` 中填 `canvas: None`。

- `Mount` 类型 7：类型和可选样式后、位置前放一份完整的指令列表。位置仍用 `i32 × 2`，值限 `i16` 范围；尺寸各 1–4096；文本为空，不接受 value。`Render` 位 `0x10`：在其他字段后追加整份替换列表，只能发给画布。整批验证先于修改；失败保持旧列表。宿主独立持有解码结果，不借用请求或应用指针。
- 列表是 `count:u8, clear:u16`，随后 `count` 组 `x:i16, y:i16, width:u16, height:u16, fill:u16`。小端，颜色为不透明 RGB565，`0 ≤ count ≤ 32`，最多 **323 B**，仍计入请求上限。以节点左上角为原点，宽高为零则不可见；先裁剪到节点，再裁剪到父容器和本次刷新区域。底色先画，矩形按序叠加，节点之间按挂载顺序后画在上。画布不消费指针，动作仍由命中的可交互控件产生。
- [LVGL 适配器](../../crates/ui-rslvgl/src/canvas.rs) 在 UI 线程持有命令，用 DRAW_MAIN 画到 LVGL 当前图层，不申请像素平面。源码版将变动指令的旧、新可见矩形分别裁剪后交给[窗口规划器](../../crates/device/src/damage.rs)，最多标记 4 个区域。各区重放相关层，包括未变的遮挡物；底色变化刷新整个节点。LVGL 和驱动仍可合并窗口，分区不是线协议要求。几何调整交由 LVGL 处理新旧范围。`Unmount` / STOP 先删除对象再释放其回调数据。
- **完成边界**：View 的 ACK 只确认状态已经提交给 UI 所有者，不代表屏幕刷新或 DMA 完成。S31 按当前 PARTIAL 区域的真实 stride 将像素复制到空闲 shadow，之后 `flush_ready` 允许 LVGL 重用绘制缓冲；shadow 的传输租约要等显示驱动完成才可重用。桌面 Inspector 冻结的是已完成的 RGB565 画面。全屏 `open()` 与 `mount()` 仍互斥，内嵌节点不能调用 `present()`。

## 服务版本与二进制设备调用

装载 ABI 和设备服务分开协商。`launcher.json` 的 `requires`、`optional` 为服务名到最低版本的对象；名字为 1–64 个 ASCII 字母、数字、`.`、`_` 或 `-`，版本为 1–65535 的整数，同一名字不能同时出现。`push` 在 `hello` 后、`begin` 前发 `@mosaico ts-capabilities <id> <name>`，期待 `@ok ts-capabilities 4 <name>=<version>`。0 表示不提供；单项查询避免 158 字节控制台文本上限。未声明服务时查询 `display` 以核对 ABI。刚启动时后台更新可能占用控制台。只有只读能力查询明确返回 `@err update busy` 时，CLI 才会在该项原有的 30 秒期限内每隔 500 ms 重试；超时、协议错误、未识别的命令和 ABI 不匹配都会中止安装。不会自动重放 `begin`、文件写入或 `commit`。宿主登记应用时也验证要求，相册服务仅向 `photo` 提供。`supports(name, version)` 用 JSON `system.supports` 做运行时查询，不支持时返回 false，通信错误抛出异常。服务存在不保证传感器当前有效。

`Api` 为 76 字节。偏移 68 是 `request_device(context, op: u32, arg: u32)`，偏移 72 是 `reply_service`。保留二字调用约定，服务按名字独立协商。以下操作不经过 JSON、View 或 LVGL，成功回执均为小端定长字。操作码和参数由 [`Command`](../../crates/device/src/wire.rs) 编解码。

| op | v1 服务 | 参数 | 成功回执 |
| --- | --- | --- | --- |
| 0 | `input.wait` | 超时毫秒 `u32` | 触摸 32 B |
| 1 | `sensor.motion` | 超时毫秒 `u32` | 运动和触摸 96 B |
| 2 | `input.button` | 0 主键、1 次键、2 左、3 右 | 按下 0/1，4 B |
| 3 | `output.tone` | 低 16 位 Hz，高 16 位毫秒 | 接受 0/1，4 B |
| 4 | `output.feedback` | 0 | 接受 0/1，4 B |
| 5 | `power.battery` | 0 | 有效 0/1、百分比、mV、有符号 mA、充电 0/1，共 20 B |

`buttonPressed` 不再接受 GPIO；`readBattery()` 和 `readMotion()` 取代板级 `hardwareSnapshot()`。不暴露原始寄存器、GPIO 或控制器状态。旧 JSON 设备调用已移除，重编应用并同步清单。音效和按键等可选能力应在初始化阶段用 `supports` 查询一次。触摸与运动的 0 ms 表示不等待，触摸边沿、样本到达或超时可唤醒，STOP 可中断等待。

| 32 位字下标 | 内容 |
| --- | --- |
| 0–7（两种回复共有） | 按下次数、释放次数、按下状态 0/1、最近一次完成触摸的起止坐标 `i32 × 4`、最后边沿毫秒数 |
| 8–12（仅 Motion） | 序号、累计溢出、队列剩余数、样本毫秒数、有效标志（位 0 加速度、1 角速度、2 新样本、4 磁场） |
| 13–18 | 加速度 mg、角速度 °/s，各三轴 `i32` |
| 19–21 | 磁场 µT，三轴 `f32` |
| 22–23 | 应用存活与峰值申请字节数 |

触摸回复为 32 字节，Motion 为 96 字节。序号和时钟为回绕的 `u32`。IMU 队列仅在前台首次读取后启用，容量 32，溢出丢最早一项，STOP 重置。只有 `fresh` 为真才增加采样计数。磁场来自取包时的最新快照。[Motion Lab](../guides/motion-lab.md) 给出显示、录制及长测方法。
