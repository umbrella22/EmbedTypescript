# 把 TypeScript 静态链接到 C 或 Rust 固件

`embedts build --mode static` 复用动态应用的类型检查、AOT 和 `no_std + alloc` Runtime。应用不加载 `.etapp`，不运行 JavaScript，也不需要 dangoOS、USB、文件系统或显示器。**目标三元组描述代码生成和调用约定，不会提供板级驱动。** 每个目标要重新编译。

| 交付方式 | 消费方 | 宿主提供什么 |
| --- | --- | --- |
| `--emit staticlib` | C/C++ 链接 `libembedts_app.a`，包含 `embedts_app.h` | C ABI v1，分配、释放、致命错误、按需的时钟、日志和设备回调 |
| `--emit rust` | Cargo 以 `path` 引入生成的 `embedts-app` 源码包 | `sdk::Host`、执行器或 `Instance`、分配器和 panic 策略 |
| `app` 或默认 `build` | S31 动态加载器 | [动态 ABI 4](host-abi.md)，与静态 C ABI 独立 |

## 从已有工程导出

已有[独立工程](../guides/first-app.md)时，进入工程目录。以无屏应用的 `scripts/main.ts` 为例，先用本机目标验证；换成裸机时必须匹配固件的目标三元组、浮点 ABI 和链接脚本。以下假设 CLI 已加入 PATH：

```sh
triple=$(rustc --print host-tuple)
embedts build scripts/main.ts --mode static --target "$triple" \
  --launcher launcher.json --emit staticlib --out ../c-app
embedts inspect ../c-app
```

把 `../c-app/libembedts_app.a` 链接到固件，包含 `../c-app/embedts_app.h` 并实现下文的 [C ABI v1](#c-abi-v1)。Rust 工程改用 `--emit rust --out ../rust-app`，并在宿主的 `Cargo.toml` 中以生成包为路径依赖。两条路径都需要宿主提供分配器和调度，`inspect` 成功并不表示已经链接。

## 仓库示例：用同一份应用验证三条路径

以下命令从仓库根目录执行。使用预编译 CLI 时把 `cli` 换成其路径。需要 Cargo、rustc、目标的 `core`/`alloc` 和项目依赖；冷构建的 Cargo `build.rs` 可能需要**构建机**的 C 链接器。构建应用不依赖 Node.js、Python 或本仓库。脱离仓库时用 `--sdk /path/to/sdk` 或配置 `embedts.workspace.json`。预装依赖后可加 `--offline --locked`。安装缺失目标可显式用 `--install-target`。

```sh
cargo build --locked -p embedts-builder
cli="$PWD/target/debug/embedts"
app=examples/headless
hosts=tests/integration/static
out=$(mktemp -d)
triple=$(rustc --print host-tuple)

# C11：用实际编译出的静态库链接，无 Rust 工程或加载器。
"$cli" build "$app/scripts/main.ts" --target "$triple" --mode static \
  --emit staticlib --launcher "$app/launcher.json" --out "$out/c"
cc -std=c11 -O2 -I"$out/c" "$hosts/host.c" "$out/c/libembedts_app.a" -o "$out/host"
"$out/host"

# Rust：让最终应用拥有分配器及 panic 策略，不要再链接上面的 C 归档。
cp -R "$hosts/rust" "$out/rust"
"$cli" build "$app/scripts/main.ts" --target "$triple" --mode static \
  --emit rust --launcher "$app/launcher.json" --out "$out/rust/app"
cargo run --locked --manifest-path "$out/rust/Cargo.toml"

# 动态对照：这一步另需 riscv32imafc-unknown-none-elf。
"$cli" app "$app" --target s31 --out "$out/dynamic"
```

[应用](../../examples/headless/scripts/main.ts) 等待 25 ms、读取主逻辑键，仅在按下且支持 `output.feedback` v1 时输出反馈，然后记录时间和键状态。[C 宿主](../../tests/integration/static/host.c) 还检查取消、重入、错误、缺失回调和回收；保留 `assert`，不要设置 `NDEBUG`。[Rust 宿主](../../tests/integration/static/rust/src/main.rs) 使用逻辑时钟。两者都应出现 `elapsed=25 pressed=true`。真实主循环允许晚于请求时间恢复。

## 能力与交付边界

[无屏抄表](../../examples/water-meter/README.md)演示自定义服务：应用只声明读取与入队，宿主提供累计量和检查点。独立 Rust 固件不引入 `embedts-ui-rslvgl`。导出包仍有通用 View 类型；这和最终 ELF 是否链接显示实现是两回事。示例提供桌面测试以及 RV32IMC / RV32IMAC / RV32IMAFC 最终链接和 Spike 验证。

- `--out` 指向**新目录**，默认 `embedts-static`。编译和报告成功后才发布目录。`--target` 传 Rust 三元组，不传 `s31`。应用工作区或清单若钉住动态 `profile`，应先解除该限制或拆分工作区。不要在同一目录混放应用源码、构建包与私人资源。
- 两种静态产物都含 `capabilities.json` 与 `memory.json`。`core` 按调用收集，不按 import 收集；`requires` 与 `optional` 复用应用服务版本规则。SDK 的 `contract.abi` 是 SDK 输入兼容性，不是 C 表版本。`--launcher` 只读取同入口服务策略，不复制 ID、资源或参数；省略时按编译器推导，标准服务默认必需。可选服务必须由应用主动 `supports()` 判断。
- C v1 主表只实现日志、时钟、异步休眠、能力查询、`input.button` v1 与 `output.feedback` v1。无时钟调用的程序不要求时钟槽。声明了不支持的服务（包括可选）、调用原始 JSON、使用启动参数等会在构建时失败。`dev.2` 起，`--native-services` 另外生成必需扩展的链接符号和独立头文件，**不改变主表布局**。支持范围见 [定长服务绑定](native-services.md)。需显示、存储或通用 JSON 扩展可选 Rust 宿主，不会自动生成驱动。TSX 和 Canvas 的现有动态路径不变。
- `--emit rust` 先为目标构建 `rlib`，交付可再编译的源码包，不把 Rust 编译器内部 ABI 当作稳定二进制接口。包不导出 C 符号，也不安装 `#[global_allocator]` 或 `#[panic_handler]`。`run(&host, &args)` 在业务入口前检查 `REQUIRED`，`OPTIONAL` 供宿主检查。默认启用 `local-capabilities`，`local_supports()` 的 `Some(false)` 表示不支持，`None` 才回退至 `system.supports` 通道。通道出错不能当作 `false`。携带本地 `rust:` 源依赖的工程暂不支持可移植源码导出。
- `embedts-builder --no-default-features` 可构建没有串口依赖的 CLI，`--version` 中 `transports` 为空，拒绝 USB 部署。构建方式为 `cargo build --locked -p embedts-builder --no-default-features`。

## C ABI v1

以生成的[头文件](../../crates/builder/src/static_app/module/embedts_app.h)为准。引入一个应用归档；单实例、单任务，不能从多个线程或中断并发进入。宿主初始化 `abi = EMBEDTS_APP_ABI`、`size = sizeof(embedts_host)`，不用的槽置 `NULL`。结构前缀至少可读两个 `uint32_t`，整表对齐且有效，`wait_ms` 必须指向可写的独立 `uint32_t`。启动时复制表，`context`、回调及分配器在 STOP 返回前有效。日志是只在调用内借用的 UTF-8 字节，不含尾零。回调不得抛异常、跨边界跳转或重入。按键编号 0–3 为主、次、左、右；按键与反馈仅允许返回 0/1，其他值按错误处理。

```c
uint32_t delay;
int32_t rc = embedts_app_start(&host, &delay);  /* 同步执行至第一次挂起或结束 */
while (rc == EMBEDTS_PENDING) {
    /* 宿主实现：等到截止时间或取消；0 也要让出一次调度。 */
    if (wait_or_cancel(delay)) break;
    rc = embedts_app_poll(&delay);
}
/* 仅由本次成功取得实例的所有者收尾。先撤销定时器，防止旧唤醒误投新实例。 */
if (rc == EMBEDTS_COMPLETE || rc == EMBEDTS_FAILED || rc == EMBEDTS_PENDING)
    embedts_app_stop();
```

`now_ms` 返回单调 `uint64_t` 毫秒，硬件计数器回绕由宿主扩展。只有 `PENDING` 写等待时长；提前轮询返回剩余时间。`COMPLETE`/`FAILED` 均须 STOP 才可重启，STOP 幂等；取消直接丢弃未完成的 future。`INVALID` 表示空指针或表头不兼容，`UNSUPPORTED` 表示缺必需回调，`STATE` 表示调用顺序错误，`BUSY` 表示回调重入。它们不把既有实例转交给调用者。TS `main` 的数字结果同动态版一样被丢弃，不作为 ABI 状态码。

`embedts_alloc(size, align)` 返回满足二幂对齐的可用内存，`embedts_free` 收到原大小和对齐。耗尽返回 NULL 将触发不可恢复的错误；`embedts_abort()` 不得返回。宿主负责平台复位或终止策略，不保证 panic 后可以回收或重启。`Instance` 使用装箱 future；静态链接**不是零堆**。执行和回调都使用调用者的栈。内存报告统计归档大小及链接前目标文件节，包含可能被裁剪的内建函数；不是最终 Flash/RAM。Rust `rlib` 还未按具体宿主单态化。未测的峰值与最终占用是 `null`，请用最终 ELF、宿主分配计数与栈水位复核。

## RV32 无操作系统验证

安装 `riscv32imac-unknown-none-elf` Rust 目标、支持 RV32 的 GNU 裸机工具链与 Spike。可设 `RISCV_PREFIX` 替代默认 `riscv64-unknown-elf-`。在上面的 shell 中执行：

```sh
"$cli" build "$app/scripts/main.ts" --mode static --target riscv32imac-unknown-none-elf \
  --emit staticlib --launcher "$app/launcher.json" --out "$out/rv32"
"$hosts/rv32/run.sh" "$out/rv32" "$out/firmware.elf"
```

[独立固件](../../tests/integration/static/rv32/firmware.c) 自带启动栈、清零、2 KiB 短任务分配区和逻辑输入。它用 `-nostdlib` 链接，包括 C 宿主、TS 程序、Runtime、HTIF 测试输出与断言。HTIF 仅用于模拟器回执与退出。逻辑时钟不是硬件定时器，栈填充水位不是最坏栈深，测试分配区不适合长期运行。**不能把此 ELF 直接刷入一块任意 RV32 板**：真板要匹配指令集、浮点 ABI、内存布局、启动、时钟、分配器和驱动。实测记录和未验项见 [平台验证范围](../knowledge/validation.md)。

## 立创实战派 ESP32-C3 真板验证

[独立 C 宿主](../../tests/integration/static/esp32c3/main/host.c) 使用 ESP-IDF v6.1.1，目标是 **ESP32-C3 实战派**，不是同名 S3、通用 C3 开发板或 Mosaico。引脚按[板厂 GPIO 和 LCD 例程](https://wiki.lckfb.com/zh-hans/szpi-esp32c3/beginner/peripheral-routines.html)：BOOT 是低有效 GPIO9，ST7789 为 240×320，SCLK/MOSI/CS/DC 分别接 GPIO3/5/4/6，低有效背光接 GPIO2。没有 Wi-Fi、NVS 初始化、dangoOS 或 LVGL。屏幕只是板级 `output.feedback` 指示器，不要求 TS 调用任何显示 API。

激活带 C3 工具链的 ESP-IDF 环境，安装 `riscv32imc-unknown-none-elf` Rust 目标，从仓库根目录运行。IDF 自身的 Python 工具仅用于构建此宿主，不是静态应用编译器的依赖。

```sh
out=$(mktemp -d)
app=examples/headless
target/debug/embedts build "$app/scripts/main.ts" --mode static --emit staticlib \
  --target riscv32imc-unknown-none-elf --launcher "$app/launcher.json" --out "$out/app" \
  --offline --locked
idf.py -C "$PWD/tests/integration/static/esp32c3" -B "$out/build" \
  -DIDF_TARGET=esp32c3 -DSDKCONFIG="$out/sdkconfig" -DEMBEDTS_APP="$out/app" app
```

**这一步只生成应用镜像 `$out/build/embedts_c3.bin`，不写板。** 构建目录的分区表不是板上的分区表。先确认设备身份、启动方式、加密和安全启动状态、既有引导程序兼容性、活动应用位置与大小，并备份所有会擦除的扇区。仅在核对一致后按实际应用偏移写入并校验；不要将应用当成从 `0x0` 写入的合并镜像，也不要用 Spike 的 `rv32imac` 归档替代 `rv32imc`。

验收时观察 UART0（115200，8N1）：

1. 启动打印 `GEN018 cancel=100 live=0`。同一个主任务在等待中取消 100 次，检查重复停止、停止后轮询及释放，然后循环运行原始 headless 应用。
2. 正常启动后短按 BOOT 再松开，勿按住复位。期待 `pressed=false → true → false`、`feedback=0 → 1 → 0`。每轮校验 TS 日志与真实输入、单调时钟及回调次数，串口只输出前 3 轮、状态变化及每 100 轮的记录。屏幕上 `TS` 下的短条应按下变亮、松开恢复。SPI 仅在状态变化时刷新短条，传输在 STOP 后完成，不计入 TS 等待时间。
3. `min_ms`/`max_ms` 是本次启动以来所有完成轮次的应用耗时范围，按毫秒取样，等待请求为 25 ms，不是帧率或最坏延迟保证。`peak`/`live` 是应用分配器请求的字节数，不含 IDF、驱动或对齐开销；`stack_free` 是主任务栈历史最小剩余字节，不是应用单独的栈开销。复位后重新验收。串口控制线驱动 GPIO 可验证电气输入，但不能代替手按或确认实际显示效果。
