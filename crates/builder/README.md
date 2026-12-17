# embedts-builder

`embedts` 使用 tsrs 检查应用入口，通过通用 AOT 检查可编译语法并生成 Rust。S31 后端通过 Cargo 和 rust-lld 生成 RISC-V ELF，再打包为位置无关的 `.etapp`。固件 ABI 的内存布局、重定位和宿主调用见[宿主 ABI](../../docs/integration/host-abi.md)。

## 从 crates.io 安装

需要 Rust 1.100+、Cargo 和系统链接器。标准 CLI 保留 USB 部署；实时模拟器额外需要 C 工具链和 libclang。只做模拟时可加 `--no-default-features`。不需要检出 EmbedTypescript、dangoOS 或 EmbedScope。

```sh
cargo install embedts-builder --version 0.6.0-dev.1 --locked --features scope
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.1
embedts init counter --sdk node_modules/@embed-typescript/sdk/abi4
embedts dev counter/scripts/main.tsx --scope --port 0
```

模板导入 `@embedts/sdk`，因此使用 npm 包的 `abi4` 子目录。不用 npm 时，也可以让 `--sdk` 指向独立工具包的 `sdk/` 目录（包含 `package.json`、`LICENSE` 和 `src/`）。SDK 不是 Rust 编译依赖。已有工作区可沿用其 SDK 配置。`--scope` 输出的回环地址可交给 `escope -d` 或 Inspector，二者不需要链接构建器。

## 独立工具包

从[第一个工程](../../docs/guides/first-app.md)开始。`init` 创建 TSX 计数器、无屏定时器或第三方仪表扩展；`inspect` 检查裸 `.etapp`、应用目录或静态导出；`monitor --port PORT --seconds 10` 只监听完整串口行，不发控制台命令。`init` 模板以 `@embedts/sdk` 为准，复制 SDK 的 `package.json`、`LICENSE`、`src` 下的 TypeScript 文件并生成相对路径；自定义 SDK 仍可直接配置工作区。

维护者在仓库根目录打包和自测（以下按 macOS / Linux，预装 Rust、S31 目标、宿主 C 工具链并准备 Cargo 离线缓存）：

```sh
cargo build --release --features scope --locked -p embedts-builder
python3 scripts/package_toolchain.py --standalone --binary target/release/embedts --out target/kit
python3 scripts/check_standalone.py --distribution target/kit --receipt target/kit-check.json
```

演练在独立临时目录检查完整清单、移走初始 SDK 后运行模板，再用同一份无屏程序链接 C 与 Rust 宿主。只对可信包执行，SHA-256 不是签名。Python 仅用于维护者自测，不是最终用户 CLI 的依赖。省略 `--standalone` 可保留单独分发编译器、由包管理器安装 SDK 的流程。

## 桌面调试与回放

构建 `cargo build -p embedts-builder --features scope --locked` 后可用 `embedts dev scripts/main.tsx --scope --watch [--port 0] [--inspector EXECUTABLE]`，让 EmbedScope 连接桌面原生应用。该功能使用主机 LVGL 与 libclang，默认关闭。见[启动与输入](../../docs/guides/preview.md)。

`embedts dev scripts/main.tsx --out NEW_DIR [--size 480x480] [--steps 256] [--input FILE.json]` 编译并运行可信应用，输出离线 `index.html` 和机器可读 `trace.json`。复用原生运行时和协议，不依赖产品目录。[输入、实验和限制](../../docs/guides/replay.md)。

## 独立静态应用

**源码版**：`embedts init room --template native` 创建可在仓库外运行的温度分类示例。`embedts contract room/scripts/main.ts` 导出实际使用的定长扩展签名；静态构建加 `--native-services` 可生成 C 回调声明或 Rust trait。见[从模板跑通 C 和 Rust 宿主](../../docs/guides/first-app.md)和[契约边界](../../docs/integration/native-services.md)。

`embedts build src/main.ts --mode static --target TRIPLE --emit staticlib --out NEW_DIR` 生成 C 归档、头文件、能力与内存报告。换成 `--emit rust` 生成独立 Cargo 源码包。可传 `--launcher PATH` 复用同一入口的服务策略。`--no-default-features` 也可编译 CLI（无串口传输）。[完整示例和 ABI](../../docs/integration/static-host.md)。

## S31 原生应用

```sh
embedts doctor --target s31
embedts check scripts/main.ts
embedts build scripts/main.ts --out main.etapp
embedts app . --out dist
embedts push dist/APP_ID --port PORT --run
```

- `check` 运行同一套 TypeScript 检查和 Rust 降级，报告源码位置，无需安装目标库。
- `build` 输出单个 `.etapp`，编译成功后才替换已有文件。
- `app` 创建新目录，包含 `APP_ID/launcher.json`、编译入口、应用资源与构建报告。应用 ID 来自清单。
- `app . --port PORT --run --follow` 构建到临时目录、安装并输出串口日志。应用也可先构建后使用 `push`。
- S31 是默认目标，可显式指定 `--target s31`。S31 动态交付使用 ABI 4 `.etapp`。USB 工具可显式指定 `--transport mosaico-usb-v1`，不参与目标 ABI 选择。

### Rust 目标检测

`doctor`、`app` 和动态 `build` 检查实际 Cargo 工具链中的 `riscv32imafc-unknown-none-elf` 库。交互终端可选择安装。非交互场景使用 `--install-target` 或预装目标。生成的 Rust 项目与锁定的交叉编译依赖按 ABI 缓存在 Cargo 用户目录。编译使用 Rust 工具和 Cargo 依赖缓存或仓库，原生命令无需 Node.js 或 Python。

### 源码和 SDK

入口导出零参数 `main()`，返回 `void`、`number` 或对应的 `Promise`。可用具名相对导入拆分 `.ts` 与 [`.tsx`](../../docs/guides/tsx.md) 文件（包括 `as` 别名）。依赖按顺序初始化一次，显式 `import type` 擦除。运行时循环、默认导出、星号导入和越过应用根目录的相对路径不支持。边界为入口上方最近 `launcher.json` 所在目录，找不到时为入口目录。函数须在使用前定义。系统、framebuffer、游戏辅助及 JSON 请求支持范围见 [SDK](../../packages/sdk/README.md) 和[源码示例](../../examples/README.md)。`check` 会定位未支持的导入与表达式。

`embedts.workspace.json` 的 `sdk` 相对于配置文件解析。`--sdk SDK_DIR` 相对于当前目录解析并覆盖配置。SDK 包声明的 `embedts.contract.abi` 必须匹配构建器。编译器按所选包的 `name`、`exports` 和 `embedts.contract.capabilities` 识别原生接口。应用报告记录 `.etapp` 摘要、工具链身份和 SDK 清单。

能力表将 `runtime`、`surface`、`game`、`numeric`、`host`、`storage`、`device` 或 `view` 映射到包导出。只需登记 SDK 提供的能力。例如，`"capabilities": {"runtime": "./clock"}` 将 `./clock` 导出的时钟、日志和休眠接口接到运行时。每项能力使用固定的函数契约，SDK 可自行决定包名和导出子路径。`host`、`device` 和 `numeric` 使用 `.d.ts`。原生 host 模块的成员必须由所选 SDK 的 `host` 声明提供。

`embedts.contract.capabilities` 是必填对象。`embedts.sources` 可指定包内的源码目录，默认读取 `src`。应用从包导出导入接口，例如 `@embedts/sdk/native` 和 `@embedts/sdk/system`。迁移旧 SDK 时，在清单中登记现有能力并将应用的 `dango:*` 导入改成对应的包导出。

`embedts.contract.libraries` 可选，列出由编译器直接降低的纯 TS 源码导出，如 `["./canvas"]`。这些模块只能在 SDK 包内做相对导入，不能复用原生能力的导出名。它不允许任意 npm 依赖。

本地 `async` 函数须在调用处直接 `await`，不支持并发 Promise 或异步数组回调。`try { ... } catch { ... }` 能恢复 `throw new Error(...)`、宿主及解码错误，保留嵌套 `return`。暂不支持捕获变量或跨越 try 的 `break` / `continue`；用外层 `try/finally` 做 `screen.close()`。原生 panic、内存耗尽和 STOP 不属于可捕获错误。

`app` 在生成的启动清单及报告中记录服务依赖。标准设备调用、显示、View 与存储推导为版本 1，保留手工给出的更高要求或 `optional` 声明。[类型化扩展](../../docs/integration/service-extensions.md) 使用声明版本和可选性；显式冲突在链接前拒绝。动态操作及原生 Rust 代码需要手工声明。推导按编译到的调用保守收集，不按分支判定运行时可达性。可选服务应先查询 `await supports(name, 1)` 并实现降级。`build` 单文件没有启动清单；需要安装协商时使用 `app` 和 `push`。协议见[服务版本](../../docs/integration/host-abi.md)。

### 定宽数值与 Rust 算法

`@embedts/sdk/numeric` 提供 `f32(number)`、`u32(number)` 和 `f32Buffer(capacity)` 和 `numberArray(capacity)`。后者创建长度为 0 的 `number[]`，按 `U32` 参数预留空间，仍允许 `push` 扩容。用 `f32.add`、`f32.mul` 等进行单精度运算，用 `f32.toNumber` 将结果交给 UI。每步单精度运算按 Rust `f32` 舍入。`u32` 要求 0 到 4294967295 之间的整数，`u32.add` 和 `u32.sub` 在溢出时报告应用错误。缓冲区的 `length`、`get` 和 `set` 使用 `U32`，`get` 和 `set` 检查下标，普通 `number` 使用 binary64。

在 `embedts.workspace.json` 的 `rust` 中登记应用使用的 Cargo 库。模块名的 `rust:` 后缀是 Cargo package 名，`path` 和 `types` 按配置文件目录解析。

`--workspace WORKSPACE_DIR` 让 `check`、`build` 和 `app` 从指定目录读取 `embedts.workspace.json`。暂存应用及其资源时，可以继续引用同一份 Rust 源码，复用对应的 Cargo 锁文件和编译缓存。独立构建目录保有各自的锁文件和产物，共用 Cargo 的中间构建目录。

直接引用的 Rust 库目录、`Cargo.toml` 和声明文件在解析符号链接后必须位于源工作区内。引用相邻项目时，用 `--rust-root DIR` 指定涵盖这些路径的共同目录。Rust 库及其传递依赖使用普通 Cargo 构建的信任边界。

`build` 和 `app` 可选择 `--locked` 或 `--offline`。首次混合构建先解析依赖并填充对应缓存，之后可用 `--locked` 固定这份解析结果。依赖已经可从本地取得时，可同时使用两个开关。

```json
{
  "rust": {
    "rust:eeg-spectrum": {
      "path": "native/eeg-spectrum",
      "types": "native/eeg-spectrum/index.d.ts"
    }
  }
}
```

在指定的 `.d.ts` 中声明同步函数，应用用 `import { fir_decimate } from "rust:eeg-spectrum"` 调用。标量 `number`、`boolean`、`F32`、`U32` 对应 Rust 的 `f64`、`bool`、`f32`、`u32`，返回 `void` 对应 `()`。`string` 输入借用为 `&str`。`F32Buffer` 和 `number[]` 输入分别借用为 `&[f32]` 和 `&[f64]`，输出通过对应的 `Vec` 移交所有权。

Rust 库为 S31 目标提供 `no_std` 下可用的 `pub fn`，每个导出返回 `Result<T, &'static str>`。构建器用 `.d.ts` 完成 TS 检查，用 Rust 函数签名验证链接调用。Rust 返回的错误会上报为应用错误。Cargo 将用到的库与 TS 生成代码链接到同一个 `.etapp`，并在构建缓存中记录依赖解析结果。可运行的两路实现见 [EEG Replay](../../tests/integration/benchmarks/eeg-replay/README.md)。
