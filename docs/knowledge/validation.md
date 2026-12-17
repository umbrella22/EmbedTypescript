# 平台验证范围

选择接入方式时，先看**哪个应用、哪种宿主、运行到了哪一步**。静态包导出成功不能证明固件已链接；Spike 只验证目标指令与测试环境；真板上一个服务能运行，也不能证明另一个服务存在。

## 已验证的组合

以下是 2026 年 12 月的样例记录，不是所有版本或开发板的兼容性承诺。[定长服务绑定](../integration/native-services.md)使用源码版构建器；水表读数与队列始终来自模拟宿主。

| 目标 | 已验证 | 未覆盖 |
| --- | --- | --- |
| macOS arm64 | [水表](../../examples/water-meter/README.md)在 Rust JSON、Rust 定长、C 定长宿主各跑八次任务，覆盖队满重试与异常读数 | 真实传感器、断电持久化与远端确认 |
| RV32IMC / IMAC / IMAFC | 每种指令集各链接上述三种 ELF，Spike 中输出一致，最终应用存活分配为零 | 外设、真实功耗与实时性 |
| ESP32-C3 / ESP32-S31 | [ESP-IDF 静态水表](../../tests/integration/static/esp-meter/run.sh)使用 C 定长绑定完成最终链接和符号检查 | 未刷入或实测水表 |
| ESP32-S3 | 测试环境缺 `xtensa-esp32s3-none-elf` 目标库 | 未完成最终链接，无运行结果 |
| 立创实战派 ESP32-C3 | [静态 C 按键示例](../integration/static-host.md#立创实战派-esp32-c3-真板验证)在真板验证逻辑按键、反馈、计时和取消回收 | 不是上面的水表示例，也不是 S31 动态加载 |
| S31 + dangoOS ABI 4 | 运行[无屏电量任务](../../tests/integration/benchmarks/headless/monitor.ts)与[图形应用](budgets.md) | 该宿主没有 `water.read` 和 `water.enqueue`，固件本身仍含显示栈 |

电量任务在真板上每次相对等待 10 秒后读取，共 180 次，180 个有效样本，总时长 1,800,098 ms，最长相邻完成间隔 10,002 ms。应用堆峰值 369 B，停止后为 0 B。间隔含服务和日志开销，不是硬实时上界。桌面虚拟时钟同源回放为 1,800,000 ms，不能用来推算设备偏差。

## RV32 水表资源对照

同一份 TS 业务、八次模拟唤醒，分别链接三个宿主，再由 Spike 运行。先按[示例步骤](../../examples/water-meter/README.md#在-rv32-上复核最终链接)准备编译器、对应的 Rust 目标、裸机工具链和 Spike。

| 宿主 | IMC / IMAC text B | IMAFC text B | 堆存活峰值 B | arena 水位 B | 栈填充水位 B |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust JSON | 55,944 | 55,950 | 609 | 814 | 1,184 |
| Rust 定长 | 34,830 | 34,836 | 151 | 151 | 528 |
| C 定长 | 30,710 | 30,716 | 167 | 167 | 688 |

同一 Rust 测试宿主切换通道，text 少 21,114 B（约 37.7%），堆峰值少 458 B（约 75.2%），栈水位少 656 B（约 55.4%）。这组差额也包含适配逻辑与编译器裁剪，不代表任意程序节省比例。C 使用不同宿主，不按差值给语言排名。三组 data 均为 0；Rust bss 10,272 B，C 10,288 B，包含 2 KiB arena 和 8 KiB 栈预留。水位不是安全上界。text 包含只读数据、测试与断言；源码、链接路径和工具链会影响绝对字节数。

复现见 [RV32 脚本](../../tests/integration/static/rv32/run-meter.sh)。Rust 导出检查依赖树，三组都检查 ELF 符号与预期日志；C 归档不自带 Cargo 消费者依赖树。

## ESP-IDF 最终链接

从仓库根目录运行，需要已构建的源码版 CLI、对应的 Rust 目标库和已激活的 ESP-IDF 环境。下列脚本**不会刷写**：

```sh
lab=$(mktemp -d)
for board in esp32c3 esp32s31; do
  tests/integration/static/esp-meter/run.sh "$PWD/target/debug/embedts" "$board" "$lab/$board"
done
```
