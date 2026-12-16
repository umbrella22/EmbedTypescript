# EmbedTS · Project Genesis

**Write TypeScript. Build Native. Run Embedded.**

EmbedTS 把 TypeScript / TSX 编译成可嵌入现有固件的原生应用。dangoOS 是完整的参考宿主；没有 dangoOS、LVGL 或显示屏的项目也应能按需接入。跨平台承诺以**同一份业务源码重新编译、行为一致**为准，不承诺不同 CPU 共用原生二进制。

## 进度与接续

| 字段 | 当前记录 |
| --- | --- |
| 路线起点 | 2026-12-14，Phase 0 为冻结的候选基线，Phase 1 于 2026-12-15 完成 |
| 当前任务 | GEN-001 至 GEN-030 开发验收 30/30：Exodus 12/12、Freedom 6/6、Bloom 4/4、Pulse 5/5、Ecosystem 3/3。Motion Lab 操作专项完成。完整工具链及固件未发版。 |
| Rust 包首发 | 2026-12-15，crates.io：`embedts-device` / `embedts-ui-rslvgl` 0.1.0，`embedts-builder` / `embedts-runtime` 0.6.0-dev.1。ABI 4 不变。已从注册表安装带 `scope` 的 CLI，核对五个工厂载荷并通过本机实时输入和显示捕获；本轮未刷板。见[分包边界](../crates/README.md)。 |
| 下一项 | 开发清单已闭合。发行前另行确认 Photo 安全实测条件、其他桌面平台与物理测量；下次讲解从[计数器](inside-counter.md)开始。 |
| 验收资料 | 本地 `genesis-20261215-dc38ee6/`：独立工具包、可单步的计数器与 Ink、实机报告、镜像读回、回归日志。CLI `dc38ee6`，应用至 `8f022f4`。 |
| 当前实机 | dangoOS `1538a83` 默认固件，S31 代次 47 / Ready，主应用回读一致，原清单与 Photo 条目保留。EmbedTS `dc38ee6` / EmbedScope `182d670`。以下记录为分阶段对照。 |
| 显示调度 | EmbedTS `6d35a93`，dangoOS `0592290` 生产固件，S31 代次 37 / Ready。诊断对照：局部上一帧上传返回到 UI 取下一帧 P95 5.584 → 1.731 ms，首张全图仍有慢间隔。见[一帧的旅程](inside-a-frame.md)，`target/gen026.NUXx6A/` 和独立归档 `canvas-s31-20261215-0592290`。 |
| 同屏证据 | EmbedTS `797b9fc` / dangoOS `ddf0d50`，S31 代次 22 / Ready，ABI 4 `view.canvas` v1。`target/gen025.wI3clX/`、独立本地归档 `mixed-s31-20261215-797b9fc`。[Mixer 实验](preview.md#同屏实验)。 |
| 模拟器证据 | EmbedTS `b55ed2a` / EmbedScope `4a52592` / dangoOS `536e80f`。`--scope --watch` 实时调试，`--out` 离线回放。`target/scope.eeJY7E/` 与独立本地归档 `scope-desktop-20261215-b55ed2a`。见[启动与验证](preview.md)。 |
| EEG 公开范围 | 2026-12-16 已确认：保留两仓历史中的功能代码、回放示例与现有板测汇总；原始录音和私人资源不入仓、不分发。 |
| Pulse 证据 | `1f165f3` / 板上 `281dac4`，S31 同源动画 30.02 → 59.10 次提交/s，局部仍有两次超 40 ms。`target/pulse.KqKXST/`、独立归档 `pulse-s31-20261215-8b4d503`。该轮未刷入的 CDC 长回复修复 `010e03c` 已随 GEN-025 上板。 |
| Bloom 证据 | EmbedTS 9a9d557 / dangoOS 281dac4。S31 代次 17 / Ready。全量与局部对照 2,245 → 70 次应用分配，峰值 +160 B。`target/bloom.RpEvI7/`、独立本地归档 `bloom-s31-20261215-9a9d557`。 |
| C3 证据 | EmbedTS 20d1f13 / dangoOS 49f7de2。`target/gen018.Bkn5LZ/`、独立归档 `gen018-c3-20261215-20d1f13`：同源 headless 在 RV32IMC 真板静态运行，复位后 1,000 轮 25–26 ms，GPIO9 三次低/高，峰值 240 B、STOP 0。见 [C3 构建与验收](freedom.md#立创实战派-esp32-c3-真板验证)。 |
| Freedom 对照 | EmbedTS 3608e6b / dangoOS 49f7de2。同源 headless：arm64 C/Rust、RV32IMAC Spike、S31 动态。`target/freedom.2HBzDQ/` 与独立本地归档 `freedom-20261215-3608e6b`，8 个示例与 5 个工厂应用均与 Exodus 逐字节一致。 |
| Exodus 证据 | EmbedTS 13b4c87 / dangoOS 49f7de2。S31 generation 12 / Ready；长稳 1,810.019 s、45,250 帧、90,934 条样本，三类有效数一致，drop/gaps=0/0，STOP live=0。首轮异常保留，见 GEN-011 两轮对照与本地归档 gen011-s31-20261215-49f7de2。 |

接续时先核对两仓实际 HEAD、工作区和下方任务状态。基线提交用于对比，不是回退目标。每完成一项或遇到阻塞，更新上表、任务复选框与文末记录，保留验证命令、结果及证据位置。已完成项不重复开发；部分通过的项目保留未验收范围。硬件暂不可用时，设备项保持待验，继续不依赖设备的工作。

## 目标架构与职责

```text
TypeScript / TSX 应用 ── @embedts/sdk + 可选的宿主扩展声明
                            │
                   类型检查 → 通用 AOT 降级与优化
                            │
                   共用原生 Runtime 与宿主契约
                 ┌──────────┴───────────┐
          Static：Rust / .a + .h    Dynamic：目标映像 / .etapp
                 │                      │
            固件链接与主循环         目标加载器与应用管理
                 └──────────┬───────────┘
                    Rust Trait / C ABI
                            │
          独立固件、桌面测试宿主、dangoOS 等平台适配
```

CPU 与工具链、操作系统与宿主、板级驱动、交付形式分别建模。传输工具也独立选择：USB Mosaico 协议只服务于匹配的宿主。S31 动态链路和 [Freedom 静态模式](freedom.md) 已实现。实战派 C3 是独立固件测试宿主，不是新的动态加载器或通用 USB 传输后端。

| 边界 | 负责 | 不应承担 |
| --- | --- | --- |
| 引擎与 `@embedts/sdk` | 类型检查、语言语义、编译期布局与颜色、数值、标准服务契约、应用启动参数 | 产品 ID、相册规则、GPIO 映射、具体 RTOS |
| 通用 Runtime / Host | 实例生命周期、内存归属、异步等待与取消、事件、能力版本、错误语义、View / Surface 契约 | S31 地址布局、USB 命令、产品权限策略 |
| 目标与交付适配 | 工具链、链接、映像、重定位、加载器对接、安装协议 | 复制 TS 语义或通用 SDK 实现 |
| dangoOS 与板级适配 | 驱动、显示缓冲与调度、文件路径和权限、相册、团子、桌面、语音等扩展 | 通过修改通用编译器新增一个产品服务 |

### 持续约束

1. 核心不依赖具体产品；dangoOS 可以独立演进，扩展由使用方显式引入。
2. 保持原生 AOT，不引入 JavaScript VM。
3. 借鉴 React / Vue 的开发体验，不引入其运行时或 Virtual DOM。
4. 静态可确定的布局、颜色、依赖和常量尽量在构建机处理，不能安全推导时走正确的保守路径。
5. 未使用的能力尽量不占用 Flash、RAM 或回调路径。用链接结果和资源报告验证，不以功能开关替代测量。
6. Canvas 与 TSX 都是一等接口。保留命令式绘制、局部刷新和纯 `.ts` 应用。
7. Rust 实现不要求宿主改写为 Rust。提供 C 集成边界；原生应用构建及 USB 部署路径不强制 Node.js 或 Python。开发回归可用额外工具。
8. 1.0 前允许有计划的破坏性升级，配迁移指引与可复现构建，不保留无用途的旧包名或协议分支。SDK 版本、宿主 ABI 和各服务版本分别管理。
9. 性能、兼容性和硬件支持以可复跑的证据为准。模拟结果、设备提交完成、面板扫描、触摸到光子及电流测量分别记录。

## Phase 0 · Foundation — 冻结对照基线

以下是规划起点的本地候选，尚未公开发行。后续版本号是建议里程碑，不是自动改版、打标签或发布指令。

| 仓库 | 候选 | Git 基线 | 宿主 |
| --- | --- | --- | --- |
| EmbedTypescript | 0.5.0 | `d7c85e490e2bc67ab12df1aeecab176d1e1e3d0f` | S31 ABI 4 |
| dangoOS（esp-32） | 0.9.0 | `b399225743cea336b60df667664e781bc80789fe` | S31 ABI 4 |

已具备 TSX 函数组件、Props、内联事件、原生控件差量更新、编译期行列网格和不透明颜色、Canvas 绘制与命中、`no_std` 设备协议、`display.waveform` v1（每次三轴绘制 189 → 21 次回调）。8 个示例构建，5 个工厂应用逐字节复编，主机 LVGL 事件注入，原生工具链脱离源码构建，main/full 包检查，S31 主镜像读回和 Ready 确认均已有记录。未把 full 包验证等同于实机全量刷写。

### S31 Motion Lab 对照数据

| 负载 | 时长 | 完成帧 / FPS | 40 ms 调度点错过 | P95 / P99 | IMU 样本 / 丢样 / 序号缺口 | 应用堆峰值 / STOP 存活 |
| --- | --- | --- | --- | --- | --- | --- |
| 实时 | 60.017 s | 1,500 / 24.9929 | 1 | 42 / 42 ms | 3,014 / 0 / 0 | 15,894 / 0 B |
| 自动操作 | 20.017 s | 481 / 24.0296 | 7 | 43 / 56 ms | 1,005 / 0 / 0 | 98,102 / 0 B |

FPS 统计 `present()` 成功返回；操作负载含主动 Hold、录制、读回、回放及 100 行 CSV 导出。两种负载分开测，不能把主动暂停或全部延误直接归因于渲染。主镜像 5,434,000 B，Motion Lab 108,004 B，应用堆不含映像、栈和 framebuffer。基线为短测，不是长期保证。

复测方法见 [Motion Lab](motion-lab.md)。本地证据位于 `target/tsx/board/tsx-wave2-b399225.json`、`target/tsx/board/tsx-auto2-b399225.json`、`target/tsx/final/`、`target/tsx/os-package/`。这些构建目录可能被清理；保留独立验收归档，不用新结果覆盖原始记录。

**发行与专项待验**（与 Phase 1 分开追踪）：

- [x] 完成 30 分钟实时长稳采集与 STOP 核查，记录分段统计、调度、内存和丢样；采集完成不代表验收通过。
- [x] GEN-011 驱动与任务层回归：单次传输重试、无新样本不恢复、跨批积压时间、异常限频诊断。
- [x] 处理 GEN-011 的无效磁场快照，同载荷 30 分钟复验通过。设备未复现上次瞬态，不能认定唯一根因。
- [x] 独立插桩区分本次主动 Hold 和调度延误。基线 7 次缺逐帧日志，不能事后逐次归因。
- [x] 操作负载优化：分开测量录制写入、校验和回放再次读取；保留持久化校验，消除成功录制后的重复读与解析。见[同板对照](motion-lab.md#录制与回放的开销)。
- [ ] Photo 新版独立实机验收。宿主按应用 ID 授权，不能靠改 ID 假定可测；保护已有应用与相册数据，不放宽生产权限。
- [ ] 其他桌面平台发行 CI、独立安装和校验。起点仅有 macOS arm64 本地分发验证。
- [x] 2026-12-16 确认 EEG 功能代码和现有汇总可以公开，保持原历史，不将原始录音或私人资源加入源码或安装包。
- [ ] 触摸到光子、撕裂、功耗单独实测，缺仪器时明确未测，不阻塞与这些指标无关的开发。

## Phase 1 · Exodus — 0.6.0 引擎独立化（开发验收完成）

**首个证明：Photo 保持原有权限和行为，通用编译器无需知道相册是什么。** 第二个证明是在没有 dangoOS 源码的环境里独立构建、测试和分发通用 SDK。先贯通实际路径，再决定哪些边界需要独立 crate。

### 执行清单

- [x] **GEN-001 · P0 基线** — 对齐上表提交与现有证据。记录编译、ABI、资源占用、分发、板测的可复跑检查，区分复用结果和新增测量。
- [x] **GEN-002 · P0 耦合清单** — 逐项标出 `@dango/sdk`、`embedts.s31`、硬编码服务名、S31 编译/链接、`.etapp`、Mosaico USB、dangoOS 工厂构建及 vendored 副本。分类为通用契约、目标后端、产品实现或测试样例，给出迁移去向及验证方式。
- [x] **GEN-003 · P0 标准 SDK** — 迁移至 `@embedts/sdk`，同步导出、诊断、调用方、工作区、锁文件和包产物；不保留旧包名别名。保持外部 SDK 自定义包名与导出解析，不把新包名硬编码成编译条件。
- [x] **GEN-004 · P0 元数据** — 将 SDK 能力、CPU/工具链、宿主 ABI、服务版本、交付格式与部署传输解耦。S31 profile 显式选择原有后端；缺失必需服务、版本冲突或目标不匹配应在适当阶段明确拒绝。
- [x] **GEN-005 · P0 类型化扩展** — 建立可声明的参数/返回类型、服务名、版本及 `requires` / `optional` 协议。覆盖错误参数、未知/缺失服务、可选降级、宿主拒绝及传输失败。高频设备和绘图保留紧凑二进制路径。扩展声明不能授予宿主权限。
- [x] **GEN-006 · P0 Photo 迁移** — 相册 SDK 与业务归 dangoOS；通用降级器移除 `listPhotos`、`drawPhoto`、`removePhoto` 特判。用真实 Photo 和独立自定义服务夹具验证新增服务无需改编译器；保留应用身份、路径、权限及错误语义。基础引擎回归不得要求产品源码。
- [x] **GEN-007 · P0 通用 AOT** — 提取 TS / TSX 类型语义、组件、布局、颜色、数值及通用 Rust 生成。目标特有的三元组、链接、重定位、映像和部署留在后端。用原有正反例、语义测试及 S31 构建对照。
- [x] **GEN-008 · P0 Runtime 与生命周期** — 提取通用数值、字符串、数组、异步、内存、服务与 UI 接口。约定 `START / POLL / STOP`、等待取消、借用回复有效期、异常退出、分配与回收归属；验证中途停止、失败清理和重复启停。不可依赖组件卸载钩子兜底。静态集成不得强占宿主的全局分配器或 panic 策略。
- [x] **GEN-009 · P0 独立宿主** — 复用现有 ui-host 测试，补充不需要 dangoOS、LVGL、屏幕或 USB 的最小宿主。运行生成的真实应用代码，验证时钟、等待、按键、能力降级、错误和 STOP；不只检查生成字符串。
- [x] **GEN-010 · P0 两仓集成** — 同步示例、工厂应用、SDK、固件接入、工具与 CI、发行物选择和版本校验。通用 SDK 只保留标准能力，产品扩展单独交付。检查协议副本一致性与应用载荷源码排除。
- [x] **GEN-011 · P0 回归** — 两仓全量检查、脱离 checkout 的 SDK/CLI、仅 Rust 工具的原生构建、8 个示例与 5 个工厂应用等效覆盖、匹配版本内可复现构建、主镜像/Recovery/资源预算、S31 短测与 30 分钟长稳。对比同负载的 FPS、miss、P95/P99、丢样、STOP、Flash/RAM；显著回退先排查。**首轮长稳有 1 个无效快照；修复后同载荷两轮短测、严格长稳及退出回收通过。**
- [x] **GEN-012 · P1 接入文档** — 更新架构、SDK 迁移、宿主 ABI、扩展开发和最小工程；在独立目录照文档跑通。列明已支持目标与剩余限制。

### GEN-011 · 2026-12-14 实测

引擎 `fc2e761`；dangoOS 集成 `24f5a4b`。以下运行的是新编译的应用，板上仍为 `b399225`（ABI 4）。三份临时安装包的程序载荷均与最终 release 模式编译结果一致。新固件只做本地封装验证，不计为刷写成功。

| 负载 | 时长 | 完成帧 / FPS | miss | P95 / P99 | IMU / 丢样 / 序号缺口 | 磁场快照无效 | 应用堆峰值 / STOP 存活 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 实时 | 60.016 s | 1,500 / 24.9933 | 1 | 43 / 44 ms | 3,015 / 0 / 0 | 0 | 15,906 / 0 B |
| 自动操作 | 20.016 s | 482 / 24.0807 | 6 | 43 / 54 ms | 1,004 / 0 / 0 | 0 | 98,114 / 0 B |
| 实时长稳 | 1,810.016 s | 45,250 / 24.9998 | 1 | 42 / 43 ms | 90,934 / 0 / 0 | **1** | 15,912 / 0 B |

- 口径同 Phase 0：应用 `present()` 返回，不是光学测量。操作负载完成 100 行导出；两次操作负载的 7 / 6 个 miss 都出现在前 10 s，尚无分阶段因果证据。两轮短测堆峰值分别较基线增加 12 B。Motion Lab 108,004 → 108,324 B，Photo 80,952 → 81,348 B。主镜像 5,434,000 → 5,436,032 B，内部静态区 449,692 B、主栈 62,216 B 均未变。
- 长稳有 181 个完整上报，存活堆均为 15,778 B。第 131、132 个窗口分别收到 447、558 条，两窗均完成 250 帧。第 132 窗（1,310.013–1,320.018 s）累计排队峰值从 2 升至 31，磁场有效数比 IMU 新样本少 1，随后正常增长。`motion.rs` 出队时读取独立磁场快照，`sensors.rs` 的 BMM150 读取错误路径会清除有效位；没有逐事务记录，无法断定底层原因，也没有 Phase 0 同长度对照。
- `tests/integration/ui-host/motion.rs` 用 1,500 条合成样本执行真实生成程序，验证相同队列水位下的有效、无效及恢复计数；不是设备复现。`analyze.py --app-id gen-wave30-exodus1 --segments` 对原始长稳日志返回非零和失败 JSON，不忽略无效样本。三份临时应用均已卸载，原 Photo 仍在，板上 generation 7 / Ready，串口已释放。
- 本地独立归档 `genesis-exodus-20261214/` 与基线 `tsx-s31-20261214-d7c85e4/` 同级，含 `board/` 原始日志与分段 JSON、`checks/` 两仓回执及 `SHA256SUMS`。复跑方法见 [Motion Lab](motion-lab.md)。

### GEN-011 · 2026-12-14 至 15 日复验（通过）

S31 只经 Recovery 更新主镜像至 `49f7de2`，整镜像读回通过，generation 7 → 11 Testing → 12 Ready。系统卷、原有 Photo 和配置未替换。与首轮同一份 108,324 B Motion Lab（SHA256 前缀 `4eda73fa6855`），仅调整临时 ID 与自动操作开关。仍按 `present()` 返回计帧。

| 负载 | 时长 | 完成帧 / FPS | miss | P95 / P99 | IMU / 磁场有效 | 出队后排队峰值 | 应用堆峰值 / STOP 存活 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 实时 | 60.015 s | 1,500 / 24.9938 | 1 | 42 / 44 ms | 3,014 / 3,014 | 1 | 15,906 / 0 B |
| 自动操作 | 20.016 s | 480 / 23.9808 | 8 | 43 / 54 ms | 1,005 / 1,005 | 14 | 97,914 / 0 B |
| 实时长稳 | 1,810.019 s | 45,250 / 24.9997 | 1 | 43 / 44 ms | 90,934 / 90,934 | 2 | 15,912 / 0 B |

- 三轮加速度、角速度、磁场有效数均等于 IMU 数，`drop=gaps=0`。长稳 181 窗存活堆均为 15,778 B，每窗 501–504 条，只有第一窗 1 个 miss。第 131、132 窗为 503、502，累计排队峰值 2。两轮上电时长不同。相对首轮长稳 P95/P99 各增加 1 ms，帧数、miss、堆峰值未变。
- 固件按 BMI270 FIFO 总深度回推时间，跨周期晚醒时不连续补跑；BMM150 只重读失败的寄存器，每轮询至多额外一次，无新转换或溢出不能把传输故障变成恢复。长稳有 125 条限频 tick 记录，未见磁力计错误、IMU 读错误或异常出队告警。重读路径由主机注入验证，不是板上复现。主镜像、内部静态区、主栈相对 `24f5a4b` 分别 +6,288 B、+144 B、−144 B，仍在预算内。
- **独立插桩，不混入上表**：111,880 B 的另一份程序同样出现 8 个 miss。启动阶段 1 个；保存与读回校验 207 ms 对应 5 个；回放加载 69 ms 对应 1 个；导出期间控件重绘帧 42 ms 对应 1 个。另有 13 个 Hold 主动不绘制的时刻，未记为 miss。两次操作均回放并导出 100 行。不能用插桩结果精确归因未插桩的历史帧。
- EmbedTS `19cb35c` 只对 `begin` 前明确被后台更新拒绝的能力查询限时重试，Unix PTY 覆盖，无写入重放；`13b4c87` 关联异常时间与出队序号，最后上报至 STOP 间的明确无效出队也会失败。重编 8+5 载荷与清单不变。四份临时安装均移除，原应用 ID 集合未变，`photos.list` 仅对 `photo` 可用，未读取相册。独立归档 `gen011-s31-20261215-49f7de2/` 含原始筛选日志、严格分析、trace 补丁及哈希；本仓工作目录 `target/gen011.NzmyM1/`。

### 起点与验证入口

| 路径（相对各自仓库） | 核查内容 |
| --- | --- |
| `packages/sdk/`、`crates/builder/src/workspace.rs`、`crates/builder/tests/sdk.rs` | SDK 元数据、任意包名能力解析、当前 `s31` 锁定 |
| `crates/builder/src/aot/`（原 `s31/lower/`）、`crates/runtime/`、`crates/builder/src/s31/module/` | TSX 降级、通用服务与实例生命周期、动态入口 |
| `crates/device/`、`crates/ui-rslvgl/`、`tests/integration/ui-host/` | 复用已有设备协议、View 适配及生成代码测试，不重复建设 |
| `crates/builder/src/app.rs`、`s31/image.rs` 与 `usb.rs`（后两者同属 `crates/builder/src/`） | 封装、S31 载荷验证、Mosaico 安装过程 |
| dangoOS `firmware/os/src/apps/ts/` | `capabilities.rs`、`peripherals.rs`、`photos.rs`、加载、宿主和授权 |
| dangoOS `firmware/os/Cargo.toml`、`Cargo.lock`、`tools/build_apps.py` | 发行时宿主依赖来源、工厂应用版本约束 |

起点全量入口：EmbedTS `./scripts/check.sh`，dangoOS `./tools/check.sh`。按各自仓库当前文档核对环境；测试工具依赖与最终用户的原生构建、部署依赖分开验收。参见 [Exodus 迁移与验证](exodus.md)、[架构](architecture.md)、[宿主 ABI](host-abi.md)、[TSX](tsx.md)、[测试](../tests/README.md)。

**阶段完成条件**：独立引擎构建不读取 dangoOS checkout；新增产品服务只需扩展声明与宿主实现；Photo 与其他应用权限、行为及性能回归有证据；设备未验项不得标为已通过。此轮不铺开全套 GPIO、控件库、模拟器或多架构后端。

## Phase 2 · Freedom — 0.7.0 独立原生运行

1. **Static Mode**：在动态 `.etapp` 之外提供 Rust 静态集成及 `libembedts_app.a`、`embedts_app.h`、能力清单、内存报告。目标命令形态 `embedts build src/main.ts --target <triple> --mode static --emit staticlib`。静态工程不要求加载器、文件系统、显示或 USB。
2. **C / Rust Host SDK**：定义可版本化的 ABI、回调所有权、时钟、日志、等待、错误、内存、启动/轮询/停止契约；提供真实 C 链接与 Rust 工程。静态链接不等于零堆，明确分配器和栈需求。
3. **两个参考宿主**：先在桌面无界面宿主运行真实产物，再在可用的非 S31 板上跑独立固件。以日志、定时、逻辑按键、输出、异步等待、启停及释放为验证集。
4. **移植证明**：同一 TS 业务源码分别构建 dangoOS 动态版和独立固件静态版，比较外部行为。再选另一种 CPU 架构验证跨架构能力。同一厂商的第二块板不能证明跨厂商适配；不预设必须迁移 RTOS。

### Freedom 验收项

- [x] GEN-013：共用 AOT、Runtime、Cargo 探测与离线构建，新增静态交付、能力清单、资源报告；保留 ABI 4 动态路径。
- [x] GEN-014：C ABI v1 和普通 C 宿主，验证版本、回调、时钟、异步等待、按键、可选输出、失败、取消、重启、堆回收。
- [x] GEN-015：独立 Rust 工程消费生成的 `no_std` 应用，不引入 C 分配器或 panic 策略；验证脱离仓库与动态构建回归。
- [x] GEN-016：AArch64 桌面与 RV32IMAC 无 OS 固件跨架构链接与执行；模拟结果与板测分列。
- [x] GEN-017：同源 dangoOS 动态运行与静态行为对照，核查停止、资源和原有数据。
- [x] GEN-018：非 S31 物理板的独立固件实测，记录板卡、驱动与测量边界；不以模拟器代替。

## Phase 3 · Bloom — 0.8.0 现代前端体验

- 在 Phase 1/2 的应用生命周期上实现页面与组件挂载、卸载和资源作用域。正常卸载发通知，取消、异常和强停由宿主收尾。
- 引入轻量 `signal` / `computed`，覆盖事件、计时器和传感器唤醒。静态依赖直接生成局部更新；不确定时保守重算。比较实际求值次数、更新指令和内存，不引入 Virtual DOM。
- 主题包含颜色、字体、间距、圆角，静态值编译期展开。先做 Switch、Slider、Progress、Image、Icon，再评估列表、容器、导航、输入和弹层。
- 将当前单屏 16 控件限制演进为可校验的宿主能力与资源预算，保留超限诊断。以计数器和异步设备仪表验证重复挂载、卸载、局部更新及无泄漏。

### Bloom 验收项

- [x] GEN-019：显式卸载及页面/组件挂载与卸载事件；重复挂载、失败、强停、旧句柄和残留事件检查。
- [x] GEN-020：轻量 signal/computed 与局部求值；验证无变化、批量事件、时钟/设备唤醒，记录回退边界。
- [x] GEN-021：编译期主题、基础控件与宿主预算；不把样式字面量解析下放到设备。
- [x] GEN-022：两仓回归、计数器与异步设备仪表验收；主机和 S31 的证据分开记录。

## Phase 4 · Pulse — 0.9.0 图形与资源优化

- 编译器辅助推导脏区，覆盖旧/新位置、相交、遮挡及裁剪；与完整重绘逐像素对照，不能证明安全时回退。
- 明确 View / Canvas 混合渲染的缓冲区所有权、合成顺序、触摸路由、局部刷新和 DMA 完成边界，再开放内嵌画布。此前保持互斥租用。
- dangoOS 专项：TE 等待、DMA 与绘制调度、触摸和 LVGL 优先级、跨核竞争、I²C 排队与反压、IMU 按需采样、待机和恢复。用分阶段耗时和独立物理测量验证。
- Nano / Micro / Graphics / UI / Full 是按需能力组合，共用一套运行时。评估固定容量、受限无堆子集及静态内存规划，给出每种配置的实际镜像、栈、堆和缓冲预算。

### Pulse 验收项

- [x] GEN-023：建立与板级实现无关的 RGB565 对照宿主及有界脏区算法；逐帧校验移动、消失、裁剪、遮挡、颜色、无变化及回退。
- [x] GEN-024：接通 AOT、SDK 与独立动画样例；验证求值顺序与手绘交替，同固件 S31 对照完成节奏、miss、堆和镜像，区分像素工作量与实际总线传输。
- [x] GEN-025：明确混合绘制所有权、合成、触摸及完成边界，验证同屏隔离后再开放。保留全屏互斥。
- [x] GEN-026：dangoOS 显示、输入、总线、采样与待机专项；测量各阶段及退化路径，物理验证单列。
  - [x] GEN-026a：按原生 Canvas 发布 ID 配对 ACK、UI 拷贝、TE 与驱动完成；验证影子归还唤醒、全量对照、首间隔和后续间隔。
  - [x] GEN-026b：显示忙/闲与触摸、LVGL 调度；区分合成输入、真实触控、软件上传完成与光学响应。
  - [x] GEN-026c：跨核竞争、I²C 排队和反压、IMU 按需采样、待机和唤醒恢复；物理功耗单列。
- [x] GEN-027：按五种能力组合核算镜像、栈、堆、缓冲及受限分配策略，完成两仓回归。

## Phase 5 · Ecosystem — 1.0.0 开发者生态

- 按真实宿主需求扩展 GPIO、I²C、SPI、UART、PWM、ADC、音频和网络。独立固件可开放板级资源，产品宿主可只暴露逻辑服务。原生应用与固件同信任级，能力协商不等同隔离沙箱。
- 在无界面宿主基础上实现桌面模拟器：TSX 预览、输入模拟、IMU 回放、分辨率切换、控件树、内存与帧耗时、增量构建和快速重启。
- 统一 `init / check / dev / build / push / monitor / inspect / doctor`，提供可独立安装的工具链、SDK、最小 C/Rust 工程、目标与能力矩阵和第三方扩展示例。
- 1.0 的判断依据：独立接入可复现、标准能力和扩展边界稳定、静态与动态模式都有实机证据、资源约束透明、开发者可不依赖产品仓库完成首个应用。

### Ecosystem 首批验收项

- [x] GEN-028：从 Pulse 对照宿主提前接入 `embedts dev` 离线回放，验证真实原生程序、可重放输入、控件树、脏区及无板运行。见[桌面实验](preview.md)。
- [x] GEN-029：实时模拟器。继续区分预览与设备性能。
  - [x] GEN-029a：接入 EmbedScope v1，LVGL 实时输入、控件树、日志与 RGB565 截图；源码和输入监视，保留会话的应用重启。
  - [x] GEN-029b：完善 Canvas 操作与触摸、字体、应用内存分项与连续预览刷新。
- [x] GEN-030：首个独立工程的 `init`、`monitor`、`inspect` 及目标矩阵、扩展示例与独立发行演练。

## 执行记录

每条记录包含日期、任务、两仓相关提交或变更范围、验证命令/证据、结论、待验或阻塞项及下一步。大体积日志、私有数据和设备凭据不写入本文件。

| 日期 | 任务 | 证据与结论 | 下一步 |
| --- | --- | --- | --- |
| 2026-12-14 | 规划起点 | 已记录两仓候选基线；不代表 Genesis 代码已实现 | GEN-001 |
| 2026-12-14 | GEN-001,002 | 两仓 HEAD 与冻结值一致；读取 Phase 0 独立归档并复核两套 SHA256SUMS，仅复核存档，不计作新板测。见 [Exodus 核查表](exodus.md)。新证据另存 target/genesis/ | GEN-003 迁移标准 SDK；GEN-004 拆分 profile，GEN-005/006 类型化扩展与 Photo |
| 2026-12-14 | GEN-003,004 | 0.6.0-dev.1 开发身份隔离旧候选；@embedts/sdk + embedts.contract，profile 分离 CPU、工具链、ABI、封装与传输。pnpm 离线迁移，rust 下 cargo test --locked --offline -p embedts-builder --test sdk 9 项通过；分发复验留 GEN-011。 | GEN-005 绑定扩展到 TS 符号；GEN-006 验证 Photo 与自定义宿主 |
| 2026-12-14 | GEN-005,006 | rust 下 cargo test --locked --offline -p embedts-builder --test extensions 2 项、pnpm -C typescript typecheck 通过。产品声明位于 dangoOS apps/extensions/album；在 Runtime 提取前，target/genesis/photo-proof/photo 与原工厂 main.etapp 经 cmp 字节相同。未触碰设备 Photo。 | GEN-007 提取 AOT；GEN-008 独立 Runtime 与生命周期 |
| 2026-12-14 | GEN-007 | 通用降级位于 rust/builder/src/aot，S31 仅链接与封装。cargo test --workspace --offline 通过（target/genesis/runtime.log）；新 Runtime 生成 Motion Lab 108324 B。设备 generation 7 Ready。 | GEN-008/009 真实应用生命周期与独立宿主；并行 GEN-010、011；S31 仅运行隔离 ID，不刷写 |
| 2026-12-14 | GEN-008,009 | no_std embedts-runtime、按实例持有的 ABI bridge 与 Instance 已提取；分配器和 panic 仅动态模板安装。headless 禁用 USB，用真实 TS 产物验证时钟按键、取消、失败、重复启停和借用回复，4 项通过；生成代码宿主 11 + Runtime 3 + TSX 5 通过；记录见 target/genesis/{headless3,ui-tests3,clippy3}.log。新应用在基线固件短测 1500 帧 miss=1；操作 482 帧 miss=6。长稳运行中。 | GEN-010 固件与交付集成；GEN-011 脱离 checkout 和全回归，GEN-012 接入文档 |
| 2026-12-14 | GEN-010 | dangoOS 24f5a4b：5 个工厂应用 --offline --check 与 8 个示例复编通过，载荷不含 TS 源码。协议源码一致，Photo 合成相册宿主 2 项通过；扩展单独打包，SDK 与 wrapper 离线分发验证通过。见 target/genesis/final/{rebuild.json,vendor.log,photo-host.log,distribution-check.json}。 | GEN-012 独立接入文档验收；GEN-011 两仓回归和实机长稳 |
| 2026-12-14 | GEN-012 | 按 docs/exodus.md 在临时目录用解包后的 CLI 和 SDK 运行，空 PATH 检查、仅 Rust 离线构建，计量服务自动推导必选 v3 / 可选 v2。独立 Photo 缺扩展会拒绝，加入 @dango/album 后与工厂 81,348 B 完全相同。见 target/genesis/final/{detached.json,doc-test.log,headless.log}。 | GEN-011 固件打包与实机长稳；完成分段复核及独立验收归档 |
| 2026-12-14 | GEN-011-主机 | 两仓 ./scripts/check.sh 与 ./tools/check.sh 通过；dangoOS 24f5a4b 主镜像 5,436,032 B（+2,032），内部静态区和主栈不变。Recovery、ROM、预算、main/full ZIP、SHA256SUMS 及五个载荷比对通过。新镜像未刷。第 132 个 10 s 窗出现 1 个无效磁场快照，新增分段分析及非零退出回归。见 target/genesis/final/。 | GEN-011 实机长稳存在异常，保留严格验收门槛；等 STOP 回执，导出逐段数据并核查传感器路径 |
| 2026-12-14 | GEN-011-设备 | EmbedTS fc2e761 / dangoOS 24f5a4b。基线固件上完成 1,810.016 s，45,250 帧，miss=1，STOP live=0。1 个磁场快照无效，严格验收失败。已保留原始日志及分段报告，见下方 GEN-011 实测与本地独立归档 genesis-exodus-20261214。 | GEN-011 待复验，其他 11 项已完成；未发布；关联 BMM150 读错误、任务间隔、FIFO 批次和队列水位，经授权后上诊断固件并复测 |
| 2026-12-14 | GEN-011-修复 | dangoOS 49f7de2：每次 BMM150 轮询只额外读一次失败寄存器；数据重读无新转换、溢出或再次失败仍走失效路径。Ticker 跨周期重置，BMI270 以读长度时总深度而非批长回推。注入测试覆盖数据和状态失败、无 DRDY、溢出及 55 条积压分批恢复。新增同一 uptime 下限频的 tick、mag、dequeue 诊断，未改 ABI、队列容量或应用载荷。详见 target/gen011.NzmyM1/{os1,drivers}.log。 | 重新验证提交后的固件、预算与封装；只写主镜像，按原条件实机复验。旧异常仍无逐笔证据。 |
| 2026-12-14 | GEN-011-复测 | dangoOS 49f7de2，主镜像 5,442,320 B、静态内部 449,836 B、主栈 62,072 B；两仓全检、资源预算、封装校验和 Recovery 读回通过。OTA 后台检查曾抢占只读查询，确认未安装后等待空闲再部署；已给 CLI 增加有期限的只读重试，PTY 验证拒绝重放写入。脱离 checkout 验证通过，8+5 载荷及清单不变，记录见 target/gen011.NzmyM1/。 | 旧日志复跑仍非零。等严格长稳和清理回执；自动操作独立跟踪。 |
| 2026-12-15 | GEN-011-通过 | EmbedTS 13b4c87 / dangoOS 49f7de2。两仓全检及独立分发通过。S31 同载荷长稳 45,250 帧、90,934 条三类有效快照、miss=1、STOP live=0；另有操作延误插桩。独立归档 gen011-s31-20261215-49f7de2 的 47 个文件校验通过，4 份日志复跑一致；旧归档 33 个文件未变，原失败仍返回 1。 | Exodus 12/12，未发布。Freedom 尚未开工；新版 Photo 实机、EEG 公开决策及发行专项保持独立。 |
| 2026-12-15 | Freedom 开工 | 复核 0ad2d5f / 49f7de2，桌面 arm64、RV32 目标和 Spike 已安装，串口仅见 S31。对照入口为 `typescript/examples/headless/scripts/main.ts`。新证据另存 `target/freedom.2HBzDQ/`。 | GEN-013/014 |
| 2026-12-15 | GEN-013/014 | `target/freedom.2HBzDQ/`：离线 `c2`、`rs2`、`app1` 三种产物，动态头 ABI 4，`input.button` 必需、`output.feedback` 可选。`host2.log`：arm64 C11 实链，按键真/假、缺输出、非法回执、早轮询、重入和 100 次取消通过，峰值 328 B、存活 0。`rust2.log` 独立 Rust 宿主运行通过。 | GEN-015/016 |
| 2026-12-15 | GEN-015 | 独立 `--emit rust` 工程执行、必需服务预检、取消再启动通过。直接改能力查询曾导致工厂 2048 二进制漂移，现按静态宿主启用 `local-capabilities`，保留动态代码路径。`./scripts/check.sh`、两种 feature 下 builder Clippy、离线包脱离仓库、8 个示例和 5 个工厂应用 `--offline --check` 与 Exodus 逐字节比对通过。冷构建需要宿主链接器；预热后仅 Rust PATH 复编相同归档。见 `target/freedom.2HBzDQ/{check-final.log,finish.log,final/detached-cold.json,final/rebuild.json}`。 | GEN-016 |
| 2026-12-15 | GEN-016 | `tests/integration/static/rv32/run.sh` 无 libc/OS 链接，同源 TS 的 RV32IMAC 固件在 Spike 跑过取消及两种键态，text 22,970 B、data 0、BSS 10,288 B（含栈及测试堆），栈填充水位 544 B，应用堆峰值 240 B、停止 0。最终 arm64 C 含服务回退的峰值 368 B（早期样本为 328 B），100 次取消无残留。RV32IMC 与 Linux x86_64 只构建了静态库。见 `final/{rv32.log,host.log,rust.log}`。 | GEN-017 |
| 2026-12-15 | GEN-017 | dangoOS 49f7de2 / S31 ABI 4，代次 12。原 `visible:false` 的临时包只收到 run ACK，未计通过；按注册表要求仅改临时清单的可见性和隔离 ID，应用映像与最终复编相同（50,032 B，SHA256 d616c53a…）。3 次均为 `elapsed=26 pressed=false`，与逻辑时钟 25 ms 未按下分支一致，峰值 220 B，STOP ok=true、live=0。未实测物理按下分支。临时包已移除，原 ID 集合一致、Photo 在位、Ready、串口释放；未刷机。见 `target/freedom.2HBzDQ/{s31.log,visible.log}`。 | GEN-018 |
| 2026-12-15 | GEN-018 待验 | 当前仅识别到 Mosaico S31 R1。RV32 的启动、HTIF、测试分配区和时钟属于 Spike 样例，不能当成其他板的 BSP 或实测。 | 非 S31 实板接入后先核对串口、芯片、内存图、供电与刷写授权；用同一 TS 验收物理键、反馈、真实时钟、重启和释放。 |
| 2026-12-15 | Freedom 归档 | EmbedTS 3608e6b / dangoOS 49f7de2。新建空构建缓存，离线复核两类产物首次构建用 Rust + 宿主链接器，后续仅 Rust PATH；禁 USB 构建器与默认构建器的 arm64 `.a` 相同。独立本地归档 `freedom-20261215-3608e6b` 共 44 项校验通过。无发布操作。 | GEN-018 仍待真板 |
| 2026-12-15 | GEN-018 探测 | `target/gen018.Bkn5LZ/`：USB 转串口、ESP32-C3 rev 0.4、8 MiB，ROM 读回分区表，factory 起始 0x10000、6 MiB。单独保留原始引导区、分区表与应用前 320 KiB，不入仓。原 headless 离线重编的 RV32IMC 静态交付与 Freedom 归档一致。 | ESP-IDF 独立 C 宿主；核对备份和写入范围后只写应用。 |
| 2026-12-15 | GEN-018 写入 | `idf.py … app`，ESP-IDF v6.1.1、C ABI v1。应用 180,096 B（SHA256 ce3f632e…），用户脚本显式指定串口、偏移改为 0x10000，仅写 44 个扇区。ROM 无 stub、16 B/2 ms，写 33 s，逐字节回读 26.7 s；含填充的区间及外部两段另核 ROM 摘要，非目标区未变。由板上原 v5.1.5 引导启动。见 `trial.log`、`boot1.log`。 | 复位、GPIO 与重复执行 |
| 2026-12-15 | GEN-018 通过 | `keys.log`：RTS 复位再启动，100 次等待中取消及 1,000 轮完成，计时 25–26 ms，分配请求峰值 240 B、每轮 STOP 0，主任务最少余栈 5,464 B。DTR 驱动真实 GPIO9 三次按下/松开，按下轮次反馈为 1、松开为 0，ST7789 状态条 SPI 传输完成。无软件键态注入；未手按、未目视屏幕、未验证跨芯片厂商。`archives.log`：最终 ELF 中应用归档贡献 Flash 17,930 B、BSS 16 B，非整机占用。 | Freedom 6/6，板上保留演示；Bloom 尚未开始。 |
| 2026-12-15 | GEN-018 归档 | 20d1f13：`./scripts/check.sh`、独立静态交付 4 项检查通过，误传 RV32IMAC 归档按预期被 CMake 拒绝。`gen018-c3-20261215-20d1f13` 的 31 项文件校验通过；源码、固件回读 SHA256、两次启动的 ELF 摘要前缀与按键记录已交叉核对。原厂数据与设备专用脚本不入库、不随归档。串口已释放。 | Bloom；未推送或发布。 |
| 2026-12-15 | Bloom 开工 | 起点 e34d9b7 / 49f7de2；S31 R1 串口空闲、代次 12 Ready、Photo 在位。`target/bloom.RpEvI7/health-before.log`。当前 View 仅 mount / render / poll，宿主 STOP 才释放，不存在可重复卸载协议。 | GEN-019，新操作按服务能力独立协商。 |
| 2026-12-15 | GEN-019 | ABI 4 新增独立 `view.unmount` v1，`runPage` 静态作用域与显式释放。`target/bloom.RpEvI7/`：`ui-19.log` 真实生成代码 + LVGL 连续 100 轮嵌套进出、旧别名、失败回滚、拒绝重试和取消释放；`lvgl-19.log` 残留事件清除，`workspace-19.log`、`os-19.log`、`os-fw.log` 主机回归和 TS 固件交叉构建通过。未更新 S31。 | GEN-020 |
| 2026-12-15 | GEN-020 | `target/bloom.RpEvI7/{ui-20,workspace-20}.log`：编译后直接在 arm64 测试宿主运行，双击合批、相同电量两次异步回执、时钟与未知副作用。5 次视图计算共 11 次节点求值（全量需 20），3 条单控件更新；debug future 1,096 B，Node 96 B，非设备堆。主机测试、Clippy、TS 类型检查通过。[回退边界](tsx.md#局部求值)。 | GEN-021 |
| 2026-12-15 | GEN-021 | `ff0708d` 之后 / dangoOS `281dac4`。类型化 `view.controls` v1、`view.widgets32` v1。[仪表](../tests/integration/ui-host/dashboard/scripts/main.tsx) 真实 LVGL 10 轮、每轮 100 tick，开关与两次滑动合批，图像像素、进度、事件、预算与截断检查通过。`target/bloom.RpEvI7/refine.log` 当时 debug future 1,104 B，Node 112 B，求值仍为 11/20。`os-all.log` 及 `resource-budget.json`：主镜像 5,446,496 B，比代次 12 多 4,176 B，内部静态 +32 B，ROM 无冲突。 | GEN-022 |
| 2026-12-15 | GEN-022 首轮 | EmbedTS cd4f1a3 / dangoOS 281dac4。`target/bloom.RpEvI7/`：`install.log` Recovery 仅主镜像，完整回读校验，代次 17 Ready。首次只读 `update busy` 未写入，等空闲再测。`accept-2.log`、`lease-test.log`：计数器 5、仪表 3 完成 + 1 强停、32 控件 2、前台交替 1，12 次 STOP live=0。`full-test.log` 同源仪表块体全量对照 3 次：100 tick 分配次数 2,245 → 72，但峰值 2,197 → 2,893 B。 | 收紧首帧缓冲并复测，不用较低分配次数掩盖峰值。 |
| 2026-12-15 | GEN-022 两仓 | EmbedTS `9a9d557` / dangoOS `281dac4`。`./scripts/check.sh`、`./tools/check.sh`、Clippy、`embedts_vendor.py`、工厂 `build_apps.py --offline --check` 通过。与 Freedom 比较，5 个工厂应用含 Photo、8 个示例中 7 个逐字节相同；System Demo 70,828 → 72,380 B。Spike RV32IMAC 重测 25 ms，两种键态，峰值 240 B、live=0，text 22,972 B；不是再次刷写 C3。`engine-mask.log`、`os-all.log`、`last-check.log`、`ui-mask.log`。 | [主机与设备步骤](../tests/README.md) |
| 2026-12-15 | GEN-022 S31 | 复用首帧缓冲，按 32 位掩码提交有序节点。`mask-board.log` 同板同固件：仪表直接 TSX 返回与块体返回各 3 轮，每轮 100 tick、10 次电量请求。分配 70 vs 2,245（−96.9%），应用峰值 2,357 vs 2,197 B（+160 B），映像 78,512 vs 77,224 B（+1,288 B）。相对首版局部更新，峰值降低 536 B。另强停 1 轮，无退出回调，接续两轮正常。32 控件更新索引 31，2 轮峰值 4,292 B；嵌套计数器 5 次共 10 轮挂卸。`leases.tsx` 最终二进制与首轮相同，20 次交替、40 次重叠被拒、20 次 Canvas 提交。 | 不外推为帧率、整机堆、物理按键或触摸到光子测量。 |
| 2026-12-15 | Bloom 完成 | 连同首版和对照，29 次 STOP 均 `ok=true live=0`（仅应用分配回调）；全部临时 ID 已移除，原 ID 集合一致，Photo 在位，串口释放。`archive.log`：独立归档 84 项 SHA256 通过。单独保留未验范围：实体手指、面板观感、整机长稳和系统总堆；不复用 Exodus 长稳结论。两仓仅本地提交，未发布，保留 EEG 修改。 | Pulse；混合 View/Canvas 仍禁止同时占用。 |

- 2026-12-15 · Pulse 起点 `0a86a89` / `281dac4`。`target/pulse.KqKXST/health-before.log`：重新枚举并核对 S31，代次 17 / Ready，5,446,496 B，Photo 在位，音视频和更新空闲。既有 Canvas 的 `begin(0)` 可保留像素，宿主在光栅化后已有 4 窗口合并，显示服务再对齐面板；本轮在光栅化前消除不必要的写入。Bloom 节点求值计数不能当作像素或总线证据。
- 2026-12-15 · GEN-023：`cd rust && cargo test --locked --offline -p embedts-runtime --test damage -- --nocapture`，见 `target/pulse.KqKXST/damage.log`。独立 RGB565 主机光栅与运行时单包围盒回放逐帧相等，4,096 帧全量 8,408,592 次像素写入、局部 1,185,013，1,085 帧无写入；含极端坐标、换序、消失、遮挡、换底色。另测别名手绘、失败、半透明与双缓冲回退。不是硬件带宽或 FPS。下一项为 GEN-024 编译器接入。

### 2026-12-15 · GEN-024 场景编译与 S31 实测

- `target/pulse.KqKXST/host.log`：`tests/integration/ui-host` 下 `cargo test --offline --locked --test pulse --test tsx -- --nocapture`。同源 [Pulse](../tests/integration/ui-host/pulse/scripts/main.tsx) 只换 `redraw`，192 张 480×480 RGB565 帧逐像素相等，写入 57,047,808 → 976,892，包围盒 44,236,800 → 486,768 像素。不是 DMA 字节或光学数据。
- `final-board.log` / `board/*-kq2-*.log`：同一台 S31、同一份 `281dac4` 代次 17 固件，仅装卸两份隔离程序。每轮无主动限速，192 次成功 `present`，包含首帧；间隔统计为后续 191 次，`late40` 为相邻完成相距超过 40 ms 的次数。每种 3 轮，共 1,152 次成功提交，6/6 正常退出且应用堆 live=0。早期未裁剪缓存的 `kqx` 包不混入此表。

| 模式 | 三轮耗时 ms | 合并完成 FPS | P95 / P99 ms（各轮范围） | late40 / 573 | 最慢 ms | 应用峰值 B / 分配 | .etapp B |
| --- | --- | --- | --- | --- | --- | --- | --- |
| full | 6399、6395、6392 | 30.02 | 34–38 / 34–39 | 0 | 39 | 4410 / 16 | 58064 |
| auto | 3246、3242、3259 | 59.10 | 19 / 20–21 | 2 | 49 | 4678 / 18 | 61240 |

- 代价 +268 B 峰值、+2 次分配、+3176 B 映像；两次慢间隔分别 42、49 ms，未定位，不推断面板频率、触控延迟、长稳或电流。首次 `build_apps.py --check` 发现无关程序也带入缓存，改为 AOT 按需启用 `scene` 后 `./scripts/check.sh`、Clippy、vendor、5 个工厂应用和 8 个示例通过且 13 个载荷与 Bloom 相同（`check2.log`）。无动态 profile 的独立目录 `--mode static --emit rust` 在 arm64 再编译通过（`static2.log`）。
- 纠正清单口径：`accept.log`、`individual.log` 首轮完整列表断言失败，未运行测试即卸载。旧固件把 CDC 协议回复也截为 158 B，不能证明整份应用清单（早期相同条件的 `ls` 也只能证明可见前缀）。随后严格校验测试 ID 位于截断点之前、安装后排序前缀精确相等、卸载 ACK 和恢复原始 158 B，Photo 可见、Ready、串口释放。dangoOS `010e03c` 将长回复作为一个队列记录分包发送，超限显式报错。`./tools/check.sh`、独立固件构建及预算通过（`os-all.log`，5,447,328 B），**未刷入**，待设备长行复验。下一步：复用主机像素对照做可观察的开发预览，混合渲染仍不开放。

### 2026-12-15 · GEN-028 提前接入开发预览

- 在 `1f165f3` 的像素宿主上新增 `embedts dev`。复用同一份 AOT、SDK 和原生 Runtime，在桌面临时进程执行可信应用，生成可单步回放的独立 HTML 与 JSON。浏览器不跑应用代码。`--size`、`--steps`、View 事件批次、电量和六轴样本的输入格式与教学对照见[三个可修改的实验](preview.md)。
- `target/pulse.KqKXST/dev-all.log`、`dev-lint.log`：`./scripts/check.sh`、无 USB 构建测试、Clippy 通过。`release-check.log`：复制独立 release 命令与 SDK，覆盖批量事件、IMU 超时/采样、日志转义、失败不落盘、限步、RGB565 增量和租约交替。真实 SDK 用例放在 `tests/integration/test_preview.py`，不改变 CI 首阶段只有 `rust/` 和 `scripts/` 的前提。
- `dev-preview.log`、`final-preview/`：Pulse 192 帧、Signals 7 帧、仪表 9 帧、租约 60 帧，均正常结束、输入消费完。离线 Chromium 验证播放、单步、后退像素恢复、覆盖框、事件结果和 390 px 窄屏。虚拟帧步长 16 ms 不得引用为 S31 性能。尚不支持实时点按、文件监视、完整 Canvas 操作或设备字体。下一项仍为 GEN-025，不把交替租约当作同屏合成。
- 2026-12-15 · `8b4d503` 的 release CLI 再次构建同源两包，与上述 `kq2` 真板程序逐字节一致，工厂 `--check` 再次通过（`compare-final.log`）。独立本地归档 `pulse-s31-20261215-8b4d503` 与 Bloom 归档同级，33 个文件 SHA-256 自检通过，含 4 组离线回放、应用载荷、六份设备回执和主机对照。两仓均仅本地提交，串口已释放。

### 2026-12-15 · GEN-029a · EmbedTS × EmbedScope

- 本地提交 EmbedTS `b55ed2a`、EmbedScope `4a52592`、dangoOS `536e80f`。执行命令见[实时调试](preview.md)。仅 `embedts-builder --features scope` 链接主机 LVGL 与 Agent。Inspector `--live` 只自动连接显式回环端点，不自动开启点击。协议仍为 v1；不需要在 Inspector 内链接 EmbedTS。dangoOS 只同步 vendor 适配器可选依赖，不升级产品自己的 Agent，不刷板。
- [桌面宿主](../crates/builder/src/preview/scope/mod.rs) 在所有者线程调度 LVGL、真实 ABI 4 View 请求、成对指针样本和独立截图租约。应用进程独立执行 AOT 结果；全屏互斥，Canvas 传递 RGB565 脏区，不伪造可点节点。启动输入解析成功才切换应用，不迁移信号状态。初版 macOS 连接继承非阻塞模式导致断连，已显式恢复阻塞读；首轮点按后立即读树收到旧文案，现允许应用在提交或 120 ms 上限前更新，超时仍只表示已接收输入。
- `target/scope.eeJY7E/`：实际 CLI 和 Inspector 同时连入。`live.log` 验证 Add 0/0 → 25/50、暂停和 Step 25 → 75；`reload.log`、`canvas.log` 显示原 Inspector 连接跨过无效源码、改乘数得到 25/75、切换到 Pulse。`extra.log` 验证 479×357、输入文件与导入组件分别触发重启，非法输入保留旧应用。`final.log` 最终一键启动后重新取图，初始 PNG 与早期 `view0.png` 字节一致。独立归档 `scope-desktop-20261215-b55ed2a` 与 Pulse 归档同级，20 份文件 SHA-256 自检通过。
- `scope-final.log`、`regression.log`：`cargo test -p embedts-builder --locked --offline --features scope --test scope` 含带/不带默认 USB 的两种配置；覆盖错误帧、过期 revision、并发会话与断线、跨重启截图、旧像素恢复、拒绝 Canvas 点击。Clippy、无默认 feature 测试及 `./scripts/check.sh` 通过。`cargo tree -e normal,build` 默认 CLI 不含 LVGL 或诊断栈；实时版为单一 `rs_lvgl_sys 0.8.1` 和 EmbedScope 0.6。`inspector-all.log` 五个包 55 项测试通过；`vendor.log` vendor 配对、OS 默认依赖树与 4 项 UI 回归通过。
- 证据限于 macOS arm64 主机。Inspector 自动刷新是定时取样；协议切换输入能力后需重新握手。日志中的桌面 Future 和单张 RGB565 大小不是应用堆或整机内存。未验收物理输入、显示、Linux/Windows GUI 或跨设备性能。下一项仍为 GEN-025；不要以桌面交替租约当作同屏合成。

### 2026-12-15 · GEN-025 · View 内嵌 Canvas

- 本地提交 EmbedTS `797b9fc`、dangoOS `ddf0d50`；EmbedScope 沿用 `4a52592`，无协议升级。[TSX](tsx.md#一屏里既有控件又有图形) 按节点追踪含子矩形在内的依赖，出现内嵌画布才给生成项目启用 `view-canvas`。`view.canvas` v1 每个节点一份 3–323 B 的不透明 RGB565 指令表（不含公共头），没有第二个像素平面。原生 UI 线程保留指令，经 LVGL 在原树合成；后画在上，画布输入穿透。[ACK、局部失效和 DMA 边界](host-abi.md) 与全屏 `open()` / `mount()` 互斥不变。内嵌 v1 不承诺任意 Canvas 指令、半透明、自身手势或全屏双租约。
- `target/gen025.wI3clX/`：`./scripts/check.sh`、`../esp-32/tools/check.sh`、`embedts_vendor.py`、工作区及适配器 Clippy、`--no-default-features` Runtime、`cargo test -p embedts-builder --features scope --locked --offline --test scope` 通过。见 `check.log`、`os-verified.log`、`vendor.log`、`final-scope.log`、`ui-clippy2.log`、`test-clippy.log`。独立目录 `--mode static --target aarch64-apple-darwin --emit rust` 再编译通过。在动态 s31 profile 内直接导出静态工程被正确拒绝。`compare.log`：和 GEN-024 对比，5 个工厂包 `build_apps.py --offline --check`、8 个示例中的 7 个字节一致，System Demo 72,380 → 72,376 B。
- [PARTIAL 测试](../tests/integration/ui-host/tests/mixed.rs) 按 LVGL 当前 stride 将局部更新复制到 101×77 RGB565 显示影子，每次与独立全图对照。64 次往返更新每次只刷 `(11,17)..(28,25)` 共 162 像素；另验剪裁、消失、遮挡、移动缩放至右下角、空刷新、错误批次不落地和卸载。原有全屏交替测试仍 `blocked=40 frames=20`。`mixer-1.png` / `mixer-2.png` 是 **桌面** 真实 LVGL 截图，不是设备照片。EmbedScope 实测按钮命中、画布上层点透、滑条、游标和冻结截图；`browser.log` 验证离线 Chromium 前后跳转、边界、卸载。
- `budget.json`：主镜像 5,451,840 B，较未刷入的 `536e80f` 构建 +4,512 B，内部静态 450,004 B、主栈 61,904 B 不变。`install.log`：核对旧镜像、USB 和 Recovery 身份后仅安装主应用分区，设备回读成功，S31ONE03 代次 17 → 22 / Ready，`view.canvas` 0 → 1。旧 `ls` 截至 158 B，新回复 164 B 且旧前缀一致，不据此声称已校验用户文件内容。
- [交互 Mixer](../tests/integration/ui-host/mixer/scripts/main.tsx) S31 包载荷 80,160 B。板测使用同界面、定时更新 96 tick 的 81,816 B 变体。首次隐藏清单只收到原始控制台 `@ok run`，未启动，已移除；`registry/scan.rs` 跳过隐藏项，运行回执不等于成功启动。仅改 `visible=true`，`cmp` 确认程序字节不变。`visible-test.log` 和 `board/run-*.log`：正常、强停、重新启动后正常三轮都有 `native-ui` 首帧、STOP `live=0`。两轮完整运行应用峰值 2,308 B、各 2,053 次分配，最大单次 poll 1,397 / 1,457 µs；强停未执行卸载回调。只统计应用分配，不含 LVGL、驱动和系统堆。临时包移除后 10 个应用的完整 `ls` 与实验前相同，Photo 在列，串口释放。未验证物理触摸、光学帧率或触摸到显示延迟。独立归档 `mixed-s31-20261215-797b9fc` 与 GEN-024 归档同级，42 项 SHA-256 自检通过。
- 下一项 GEN-026：先拆开测排队、UI 更新、TE 等待、DMA 和输入唤醒，再决定优化点。保留 GEN-024 两次慢间隔及本轮分配频次作对照；不要把 View ACK、桌面虚拟时钟或 `first-frame us` 的绝对时间戳当作面板完成耗时。没有推送、发版或纳入用户 EEG 改动。

### 2026-12-15 · GEN-026a · 拆开应用 ACK 和面板上传

- dangoOS `045c1bc` 以原生 Canvas 发布 ID 贯通应用和显示任务，移除单独的 `FRAME_TAKEN` 槽。`canvas-trace` 只在诊断构建中启用。`0592290` 在前台局部帧排队时，允许归还影子提前结束 UI 空闲期；保留定时器、输入和生命周期顺序、两槽所有权检查、TE、40 MHz 和 RGB565。`b8fb82a` 的 `tools/device/canvas-trace.md` 说明采集和 `display_probe.py analyze`。EmbedTS `6d35a93` 单列 `firstGap`、`restMax`，保留所有间隔计入原统计；没有修改 ABI、编译器和 SDK。
- `target/gen026.NUXx6A/`：先在代次 22 复测，然后仅用 Recovery 安装主应用到 27（诊断前）、32（诊断后）、37（默认版），每次核对 USB 及 Recovery 身份、上一版回读记录、ELF/镜像、预算、ROM 和完整应用列表。三次设备回读通过。`prod/budget.json`：默认镜像 5,454,688 B（较 GEN-025 +2,848 B），内部静态 449,996 B（−8 B）、主栈 61,912 B（+8 B），非动态内存峰值。`last-health.log`：S31ONE03 / Ready，十项 `ls` 与实验前一致，含 Photo；未读私人文件内容。临时包均移除，串口释放。
- `baseline.log`、`before.log`、`after.log`、`final.log` 使用同一对程序（EmbedTS `c0fb439`，auto 61,240 B / full 58,064 B）。诊断版各模式各跑 4 轮，每轮 192 帧，合计 3,072 组 ACK 和上传记录逐一配对，均收到 TE 边沿，无缺行、失败、重试、FIFO 错误或超时。`summary.json` 只合并轮内差值，每格 764 个间隔，单位 ms，线性插值 P95。`after_upload` 要求本次发布时上次上传尚未返回，包含显示收尾与 UI 执行，不等于纯调度耗时。

| 诊断组 | `after_upload` P95 | ACK 间隔 P95 | 驱动完成间隔 P95 | ACK >40 ms | 每轮驱动像素提交 |
| --- | ---: | ---: | ---: | ---: | ---: |
| auto 前 | 5.584 | 19.616 | 17.206 | 2 | 1,016,320 B |
| auto 后 | 1.731 | 17.043 | 16.791 | 2 | 1,016,320 B |
| full 前 | 不重叠于此统计窗口 | 34.376 | 33.787 | 0 | 88,473,600 B |
| full 后 | 同上 | 37.533 | 33.840 | 1 | 88,473,600 B |

- 两组 auto 慢间隔都在第 1 → 2 帧。优化前第 3 轮 ACK 间隔 52.404 ms：前一帧等 TE 16.147 ms、全图上传 30.007 ms，返回后 5.108 ms 才取走本帧。本帧上传只需 1.003 ms。优化后仍有 47.131 / 41.424 ms，不能推断 GEN-024 未埋点的两次慢间隔原因。full 对照的 ACK 尾部反而变长，不声称全量加速。软件时刻不是面板光学测量，串口诊断会扰动执行。
- 关闭诊断，各跑 3 轮：前后 auto 59.19 → 59.42 次提交/s，应用 P95 19–20 → 18 ms，`late40` 0 → 2 / 573（43、41 ms）；full 29.95 → 30.01 次提交/s，`late40` 两边均 0，P95 34–38 → 37–38 ms。不要把小样本均速差当成帧率突破。另在代次 37 跑 `gaps.log` 的 61,040 B 统计变体 6 轮，首间隔 38/40/38/35/44/32 ms，剩余 1,140 个间隔最大 19 ms。这组峰值 4,740 B、22 次分配，不与旧 auto 的 4,678 B、18 次混用。全部 34 轮 STOP `live=0`。
- `prod.log`、`embedts-final.log`、`vendor.log`、`scope-final.log`、`restore-scope.log`：两仓完整检查、vendor 配对、主工作区严格 Clippy 和实时 Scope 回归通过。S31 单核 `display-metrics,canvas-trace` 组合仅 `cargo check`；主机 RGB565/888 各 30 项显示测试通过，覆盖双租约、过期/取消唤醒；Python 探针覆盖缺号、时钟、重试、失败和回绕。额外对独立 UI-host `--test pulse` 使用 `-D warnings` 未过，36 条均在 `OUT_DIR` 生成的 Rust（括号、unit 绑定、浮点否定比较、return），见 `pulse-clippy.log`，未屏蔽。`pixels-updated.log` 用合成时钟验证 40 ms 不记迟到，192 帧 auto/full 逐像素相同。
- 独立本地归档 `canvas-s31-20261215-0592290` 与 GEN-025 同级，129 项 SHA-256 校验通过。`lesson/index.html` 是同源桌面像素与 8 轮 S31 auto 记录按序号对照的离线教学页；`lesson/app.pretty.rs` 是静态主机生成代码的排版副本。逐帧校验 1,536 个对齐后的载荷，Chromium 验证八组选择、单步、回退、覆盖框、窄屏、无网络。下一项 GEN-026b；尚未测物理触摸、光学、逻辑分析仪或功耗。没有推送、发版或提交用户 EEG 修改。

### 2026-12-15 · GEN-026b/c · 测量边界

dangoOS `1538a83`，新[延迟探针](../tests/integration/ui-host/latency/scripts/main.tsx)，`target/genesis-end.oms4g0/board/`。诊断固件回读通过，S31 代次 42。`display-metrics` 的 452 个 OS 测试、25 个板级测试（含第九个等待者反压、FIFO 和释放路径）、7 个日志测试通过。输入队列 → UI → LVGL 读 → 点击切换中心标记 → 驱动完成，独立于动画。两组各 2×12，首样本到标记上传返回 P95 静态 113.782、动画 146.396 ms，包含按住时间；忙组 81 次读有 15 次在租约持有中。首次采集误用 Canvas 的 `native` 而非 `native-ui` 验收，已修正并重跑，原始日志不混入。定位到末读至应用标记开始上传这一段仍有 60–71 ms P95，不能把该区间归因于单一总线或 CPU。

I²C0 和 IMU 计数未见排满或读取错误；忙组两个窗口的准入峰值 30.172/20.003 ms，采样最大间隔 47/83 ms，跨核压力并非零。既有 Core0 驱动、Core1 UI、FIFO 公平准入及无订阅待机合批策略保留。断开串口会触发 `disconnect`：前 3 轮单列；持有同一会话再测 `deadline` ×2、`screen-on` ×1，均恢复 active + frame_ready。见 dangoOS `tools/device/input-latency.md`。**这里只验收软件路径**；手指、光学、机械输入、独立总线波形、实际电流和 MCU 深睡均未测。下一步恢复默认配置、五档独立核算。

### 2026-12-15 · GEN-027 · 同固件五档

`target/genesis-end.oms4g0/prod/` 主应用回读 SHA-256 `251279368dc9110d7d931cc59c4bf5dac19941637bd07c69067589fea54e092b`，正常生产配置，代次 47 Ready。dangoOS `./tools/check.sh`、ROM 与资源门禁通过。`board/matrix.json` 是五档镜像和 10 次真机运行；所有 STOP live=0，原清单及 Photo 条目保留。见[资源预算](budgets.md)。栈给出真实配置额度，不声称测得应用专属高水位。引擎侧增加五档构建门禁，最终回归与独立分发一起复核。

### 2026-12-15 · GEN-029b · 桌面图形与输入

[Ink](preview.md#在两种宿主中画同一个点) 在 `--out` 重放 132 次轮询，三帧，画布 460,800 B，应用堆峰 35 B、结束 0 B、桌面 Future 360 B；`--scope` 用真实 `escope` 协议发两个 tap，三张独立截图与 `embedts.memory` 日志见 `target/genesis-end.oms4g0/ink*`、`live.log`。Screen 全部公开图元、波形、内置 ASCII 位图、按下/释放及 IMU 中断等待；非产品字体。离线预览 6 测、Scope 协议 3 测、严格 workspace Clippy 通过。EmbedScope `182d670`：仅本地 --live 首次连接自动采集目标周期 100 ms，慢帧不追赶，输入默认关闭；桌面 23 测及 Clippy 通过。未将桌面刷新率或堆当作真机数据。下一项 GEN-030。

### 2026-12-15 · GEN-030 · 独立工程

EmbedTS `dc38ee6`，`target/genesis-end.oms4g0/kit/`，macOS arm64，开发版 `0.6.0-dev.1`，动态 ABI 4 / C ABI 1。见[第一个工程](first-app.md)及[打包命令](../crates/builder/README.md#独立工具包)。`scripts/check_standalone.py` 在含空格的临时路径复核清单后用空 PATH 初始化三份工程，移走初始 SDK 后检查，离线构建只提供 Rust 和宿主链接工具，复用已安装目标和 Cargo 缓存。计数器三次操作 0/0 → 1/2 → 2/4 → 0/0；定时器 Tick 1–3；扩展 `meter.read@3` 必需、`meter.mark@2` 可选。S31 计数器包仅清单和 64,464 B 应用，裸映像与目录摘要相同。无屏 C / Rust 均为 `elapsed=25 pressed=true`，C 取消 100 次，峰值 368 B、结束 0 B。可选 npm 包离线安装后，原生和包装器产物逐字节一致。证据 `kit-receipt.json`、`kit-npm-receipt.json`。编辑器配置由同一份导出映射产生，三模板均通过 `tsrs --noEmit`。Linux CI 已加演练，未宣称远端通过。

`monitor --seconds 2` 在 S31 正常结束、无日志、释放端口，代次 47 / Ready，应用清单摘要不变。macOS 伪终端不能当 CDC 设备打开；直接将成对 PTY 接入同一串流实现，验证分片拼行、CRLF、错误文本、无反向命令和空闲到期。`inspect` 不执行代码；检查重定位、服务冲突和静态包结构不代表校验来源或最终链接成功。`./scripts/check.sh`、无 USB 测试、Scope 协议测试、workspace Clippy 和 dangoOS vendored 副本核对通过。开发清单闭合，Phase 0 发行及专项证据另列，不改版本号、不推送。

### 2026-12-15 · 操作负载、实机复核与归档

- `8f022f4`：[Motion Lab](motion-lab.md#录制与回放的开销) 录制时才分配缓冲，持久化读回一致才复用。代次 47 上旧/新/新/旧四轮各 20 s，完整校验、回放并导出 100 行，旧版应用堆峰值 98,314 B → 新版 41,663 B；miss 从 7、9 到 5、5，P99 从 55、55 ms 到 57、56 ms；镜像 +560 B。两轮额外插桩显示回放加载 61 ms → 同毫秒内命中，保存仍耗时 190 ms。六轮各 1,005 样本，三类有效，丢弃和缺口为零，STOP live=0。不是对新版重复 30 分钟长稳。每轮卸载临时包，清单与 Photo 条目如前；`final-health.log` 串口空闲，Ready、frame_ready=1。
- `f79cb10`：[计数器实验](inside-counter.md) 导出 Rust 与回放，四次动作三次更新，第二次 Reset 无多余提交。另有二倍与三倍对照。最终 `all-final.log`：`./scripts/check.sh`、无 USB 测试及 Clippy、实时协议 3 项、vendored 副本一致、8 个示例编译，Motion Lab 与板上试验的新载荷相同。
- `target/genesis-end.oms4g0/` 与独立本地归档 `genesis-20261215-dc38ee6/`：265 项 SHA-256 核验通过。`EmbedTS-darwin-arm64-local.zip` 仅含独立工具包，SHA-256 `da89834ee2c2cb4600f2c85f675ca7179b0226ca09e344046d2ce738fdaba6f3`。重新解压核对 24 个文件后在仓库外再次完成离线演练，回执逐字节一致。没有公开上传、打标签、改写历史或暂存用户 EEG 文件。保留 Phase 0 的四项未验范围。
