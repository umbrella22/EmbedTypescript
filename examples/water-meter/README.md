# 无屏抄表：一次唤醒，一次结算尝试

这是**读取已有累计量并排队上报**的示例，不是测量水流的驱动，也不负责计费。每次宿主启动一个新任务，运行同一份 [main.ts](main.ts)，结束就 STOP。没有页面、帧循环或常驻 TS 任务。

```text
定时器或事件 → 宿主启动任务 → TS 调用 read()
                              │
                读到累计量和已入队检查点
                              │
              ┌───────────────┼───────────────┐
          非法或倒退          相同            增加
          返回错误           结束             │
                                      enqueue(起点, 终点, 差量)
                                              │
                                ┌─────────────┴─────────────┐
                            成功：两项一起提交          队满：两项都不改
                            报文入队 + 检查点前移      下次重新读累计量
```

[类型声明](port/index.d.ts)和[服务名映射](port/package.json)属于此应用的宿主扩展，不用给通用 SDK 添加水表 API。[模拟宿主](host.rs)只在内存里保留检查点和一个待发送槽位。入队不是远端确认。上报、确认和调度都由宿主负责，`main` 返回错误时也要释放任务。

| 唤醒 | 读数（L） | 入队检查点（L） | 本轮结果 |
| --- | ---: | ---: | --- |
| 1 | 1012 | 1000 → 1012 | 入队 12 L |
| 2 | 1012 | 1012 | 重复，不入队 |
| 3 | 1017 | 1012 | 上一条还没确认，队满 |
| 4 | 1020 | 1012 → 1020 | 宿主已模拟确认第一条，补入 8 L，而不是 3 L |
| 5–8 | 3、−1、1020.5、4294967296 | 1020 | 拒绝回退、负数、小数和越界；不改待发送报文 |

## 在电脑上运行

下文的 `contract`、`--native-services` 和服务回放需要**源码版** CLI。检查 `embedts --help`，不要只依赖版本号。

从仓库根目录执行。编译器导出独立 Rust 包，临时目录里的 Cargo 工程只依赖该包，无需 LVGL、dangoOS 或 JS 运行时。

```sh
cargo build --locked -p embedts-builder
cli="$PWD/target/debug/embedts"
src=examples/water-meter
work=$(mktemp -d)
mkdir "$work/src"
cp tests/integration/static/rust/Cargo.toml tests/integration/static/rust/Cargo.lock "$work/"
cp "$src/host.rs" "$work/src/main.rs"
"$cli" build "$src/main.ts" --mode static --emit rust --locked \
  --target "$(rustc --print host-tuple)" --out "$work/app"
cargo run --release --locked --manifest-path "$work/Cargo.toml"
```

```text
queued 12 L
retry next wake
queued 8 L
```

查看 `$work/app/capabilities.json`：默认 Rust 路径要求 `core: ["json", "log"]` 和 `water.read`、`water.enqueue` v1；`sdk.contract` 列举的是可用声明，不是本应用请求的服务。独立工程可复制本目录并用 `--sdk /path/to/sdk` 指向安装的 SDK。[静态 C ABI v1](../../docs/integration/static-host.md)没有 JSON 通道，C 使用下一节的链接接口。

## 不改 TS，换两种原生宿主

沿用上面的变量。`--native-services` 是静态构建选项。只把支持的扩展调用改为类型化接口，不是给固件移除所有 JSON 依赖的承诺。

```sh
"$cli" contract "$src/main.ts" > "$work/services.lock.json"
mkdir -p "$work/native/src"
cp "$work/Cargo.toml" "$work/Cargo.lock" "$work/native/"
cp "$src/host.rs" "$work/native/src/main.rs"
"$cli" build "$src/main.ts" --mode static --emit rust --native-services \
  --target "$(rustc --print host-tuple)" --out "$work/native/app" --locked
cargo run --release --locked --features native-services --manifest-path "$work/native/Cargo.toml"

"$cli" build "$src/main.ts" --mode static --emit staticlib --native-services \
  --target "$(rustc --print host-tuple)" --out "$work/c" --locked
"$cli" contract "$src/main.ts" --against "$work/c/contract.json"
cmp "$work/services.lock.json" "$work/native/app/contract.json"
cc -std=c11 -Wall -Wextra -Werror -I"$work/c" "$src/host.c" "$work/c/libembedts_app.a" -o "$work/meter"
"$work/meter"
```

两边都应打印上面的三行，验证相同八次唤醒，`core` 只剩 `log`。示例宿主的 Cargo feature 仅在这个对照实验中用来选择适配实现；实际产品不必保留另一套。读 [Rust 实现](host.rs) 与 [C 实现](host.c)，对照 `src/services.rs` 与 `embedts_services.h`。协议里没有表的单位转换或确认逻辑。生成的绑定不替代对计数器和区间的校验。

只想在桌面试一次读取时，运行 `"$cli" dev "$src/main.ts" --input "$src/input.json" --out "$work/replay"`。它重放[第一个区间](input.json)并核对实际请求，不会模拟跨任务持久化。详见[服务响应脚本](../../docs/guides/replay.md#没有屏幕按顺序回放扩展服务)和[定长服务绑定](../../docs/integration/native-services.md)。

## 在 RV32 上复核最终链接

安装对应的 Rust 目标、支持 RV32 的 GNU 裸机工具链和 Spike，预取 Cargo 依赖。沿用上面的变量。可用 `RISCV_PREFIX` 指定工具链前缀，默认 `riscv64-unknown-elf-`。只装一种目标时只执行相应的一行。

```sh
tests/integration/static/rv32/run-meter.sh "$cli" imc "$work/imc"
tests/integration/static/rv32/run-meter.sh "$cli" imac "$work/imac"
tests/integration/static/rv32/run-meter.sh "$cli" imc "$work/imc-native" native
tests/integration/static/rv32/run-meter.sh "$cli" imac "$work/imac-native" native
tests/integration/static/rv32/run-meter.sh "$cli" imafc "$work/imafc-json" json
tests/integration/static/rv32/run-meter.sh "$cli" imafc "$work/imafc-native" native
for isa in imc imac imafc; do
  tests/integration/static/rv32/run-meter.sh "$cli" "$isa" "$work/$isa-c" c
done
```

[测试脚本](../../tests/integration/static/rv32/run-meter.sh)为每个目标重新导出，在 Rust `no_std + alloc` 宿主中链接**同一份**模拟服务和断言，再用 Spike 运行。Rust 模式生成 `tree.txt`，C 只负责测试分配器、启动和 HTIF 输出。选 `c` 则改为用 C ABI v1 和生成的扩展头文件，链接同一个 [host.c](host.c)，由测试平台提供分配器和日志。三种模式都保存 `symbols.txt`、`meter.elf` 和 `run.txt`，检查显示相关符号、宿主入口与日志。ELF 针对测试内存布局，**不能直接刷入开发板**。

三种宿主的体积和内存差异见 [RV32 水表资源对照](../../docs/knowledge/validation.md#rv32-水表资源对照)。text 含只读数据、测试驱动、断言与业务；bss 含预留的 2 KiB 分配区和 8 KiB 栈。不是引擎单独体积、最小设备配置或最坏资源上界。

## 接入真实设备之前

- **输入约定**：同一块表、同一计数周期、整升 `0..4294967295`。先由宿主绑定设备和初始检查点。计数回绕、换表、复位须区分周期，不能见到回退就自动清零。大整数累计量不要未经检查转成 TS `number`。
- **掉电和重放**：宿主必须检查当前起点是否仍匹配，持久化报文与检查点要么一起成功，要么一起失败。使用设备标识、计数周期和区间做幂等键，确认后再移除匹配的报文。需要测试掉电恢复、确认丢失和重复发送。这里的 `Cell` 不提供掉电持久性。
- **业务限制**：队满合并区间只保留累计差量，不保留每个时间段的用量；分时计价不能这样合并。真实的异步 I/O 需要宿主在等待完成后继续 `poll`。采集、计量、可靠存储、网络协议和低功耗唤醒均没有用模拟结果代替真机验收。
