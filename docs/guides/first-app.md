# 第一个 EmbedTS 工程

目标是在电脑上看见三次点击的结果，不需要开发板、固件或相邻源码目录。`dev` 会编译并执行原生程序，请只运行可信项目。以下命令使用 macOS / Linux shell，在同一个终端执行。工程名和输出目录都要用新名字。

## 选择一种安装方式

**用 Cargo 和 npm 安装**。请准备 Rust 1.101+、Cargo 和本机链接器，在空目录运行以下命令。npm 只用来获取 SDK，设备和后续原生编译都不需要 Node.js 或 Python。

```sh
cargo install embedts-builder --version '=0.6.0-dev.8' --locked
npm install --ignore-scripts --save-exact @embed-typescript/sdk@0.6.0-dev.8
cli=embedts
sdk=node_modules/@embed-typescript/sdk/abi4
```

模板导入 `@embedts/sdk/*`，所以指向保留此包名的 `abi4` 子目录。自建工程若导入 `@embed-typescript/sdk/*`，工作区的 `sdk` 应指向 npm 包根目录。不要在同一个工程混用两种导入名。

**升级旧工程**：`init` 会复制 SDK，升级 npm 包不会自动更新工程中的副本。使用默认模板且未改动 SDK 时，可用同版 `abi4/` 或工具包 `sdk/` 的内容替换工程中的 `.embedts-src/sdk/`，保留应用源码和配置，再重新运行 `check` 和构建。

**使用独立工具包**。跳过上述安装。到 [GitHub Releases](https://github.com/umbrella22/EmbedTypescript/releases) 选择带独立工具包的版本（从 `embedts-v0.6.0-dev.2` 预发布版开始），下载附件 `SHA256SUMS` 和符合本机的 `embedts-<版本>-<平台>.tar.gz`。Apple Silicon 选 `darwin-arm64`，Intel Mac 选 `darwin-x64`，Linux x86-64 选 `linux-x64`。核对压缩包的 SHA-256 后解到空目录。不要下载 GitHub 自动生成的 Source code；两个 `.tgz` 也不是原生 CLI 的必需品。工具包版本不代表同版已发布到 crates.io 或 npm。

在工具包根目录核对 `SHA256SUMS`（Linux 用 `sha256sum -c SHA256SUMS`，macOS 用 `shasum -a 256 -c SHA256SUMS`），将清单中 `binary` 指向的文件**复制**为 `embedts`，保留同级 `sdk/` 和原文件。设置：

```sh
cli=./embedts
sdk=./sdk
```

**从源码构建**。若要改动引擎，在仓库根目录执行：

```sh
cargo build --locked -p embedts-builder
cli=./target/debug/embedts
sdk=./packages/sdk
```

## 无板上手

```sh
"$cli" init counter --sdk "$sdk"
"$cli" check counter/scripts/main.tsx
"$cli" dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

打开 `replay/index.html`，向前单步。输入是 Add、Add、Reset；先看到 `Count 0 / Double 0`，然后 1/2、2/4、0/0。把 `computed` 里的 `* 2` 改成 `* 3`，再次运行，换一个输出目录。`signal` 保存可变状态，`computed` 声明派生值；每次异步唤醒，编译器生成的判断决定是否需要重新计算和提交控件。**TSX 不是浏览器 DOM**。应用没在固定步数内主动退出时，`done=false` 是正常的。

如果 CLI 启用了 `scope`，也可以使用 `"$cli" dev counter/scripts/main.tsx --scope --watch --port 0`。将终端地址交给 EmbedScope Inspector，或加 `--inspector /path/to/escope-desktop`。发送点击要手动启用。只执行可信源码；本地原生执行不提供沙箱。

`init` 不下载包。SDK 查找次序：显式 `--sdk`，二进制同级 `sdk`，再向当前目录的祖先查找 `node_modules/@embedts/sdk` 或 `packages/sdk`。它会复制当前 SDK 源码、清单和许可到 `.embedts-src/sdk`，并生成编辑器路径、工作区、可见 launcher 和源码。将 `.embedts-src` 和源码一起提交；它不属于设备资源。存在的路径不会覆盖。目录含空格或中文时用 `--id my-app` 指定 1–63 位字母、数字、`_`、`-` 的应用 ID。使用不会覆盖板上其他应用的新 ID。

## 不需要屏幕？试试定时器

```sh
"$cli" init timer --template headless --sdk "$sdk"
"$cli" dev timer/scripts/main.ts --out ticks
```

查看 `ticks/trace.json` 的 `meta.logs`，应依次出现 `Tick 1`、`Tick 2`、`Tick 3`。这里用的是桌面虚拟时钟，不是硬件计时精度测试。

## 可选：打包成 S31 动态应用

有匹配的 ABI 4 宿主和 `riscv32imafc-unknown-none-elf` 目标库时再做这一步。只想接入已有的 C 或 Rust 工程，可以跳过这一步。

```sh
"$cli" doctor --target s31
"$cli" app counter --locked --out built
"$cli" inspect built/counter
```

仅在确认设备身份、应用 ID 与写入权限后执行以下命令，将 `PORT` 替换为实际串口：

```sh
"$cli" push built/counter --port PORT --run
"$cli" monitor --port PORT --seconds 10
```

`app` 从工程目录打包；`build INPUT --out file.etapp` 只生成映像。`inspect` 对目录或裸映像检查 ABI、大小、入口、重定位和摘要；只有应用目录才含服务清单。静态目录检查导出元数据与必要文件，不能代替最终链接、签名或真机验证。`monitor` 打开 CDC、设置 DTR，但不发送文本命令，不安装或重启；连接变化可能唤醒设备。默认持续读，`--seconds` 限制时长，不回放历史；要看启动日志，改用 `push ... --run --follow`，不要同时占口。

## 目标与能力矩阵

|交付|工具链与宿主|能做什么 / 限制|
|---|---|---|
|`check` / `init` / `inspect`|本机 CLI，前两项需要 SDK|无需设备、Node、Python、交叉工具或 Cargo；不执行应用|
|`dev --out` / `--scope`|本机 Rust、链接器，Scope 为可选构建|原生应用、屏幕、输入与传感器夹具；不是设备时序或完整产品服务|
|S31 动态 `app` / `build`|`riscv32imafc-unknown-none-elf`，dangoOS ABI 4|View、Canvas、逻辑按键、触摸、IMU、电量和反馈按宿主协商；USB 推送是工具特性，不是目标 ISA|
|静态 `--emit staticlib`|本机或受支持的 Rust 裸机目标；C ABI 1|时钟、日志、计时器、主按键/反馈；主表无 JSON 和图形，`dev.2` 可另生成必需的定长扩展。RV32IMC C3 为已有静态板测目标，不是 S31 映像加载器|
|静态 `--emit rust`|应用源码作为独立 Cargo 依赖，宿主实现 `sdk::Host`|按实现提供请求、扩展和图形；最终链接、分配器、栈与设备初始化由宿主负责|

首次构建需匹配的 Rust 工具链、目标库、Cargo 依赖及宿主链接器。缓存齐全后再加 `--offline --locked`。

## 可选：用独立工具包链接 C 和 Rust 宿主

以下在**工具包**根目录执行。工具包内的按键示例不同于前面的计时器，两种宿主都应打印 `elapsed=25 pressed=true`。C 路径还需要支持 C11 的编译器。

```sh
host=$(rustc --print host-tuple)
"$cli" build examples/headless/scripts/main.ts --launcher examples/headless/launcher.json --mode static --target "$host" --emit staticlib --out c-app
"$cli" inspect c-app
cc -std=c11 -Ic-app examples/host.c c-app/libembedts_app.a -o c-host
./c-host
"$cli" build examples/headless/scripts/main.ts --launcher examples/headless/launcher.json --mode static --target "$host" --emit rust --out examples/rust/app
"$cli" inspect examples/rust/app
cargo run --manifest-path examples/rust/Cargo.toml --locked
```

## 扩展一台仪表，而不是改编译器

```sh
"$cli" init meter --template extension --sdk "$sdk"
"$cli" build meter/scripts/main.ts --mode static --target "$(rustc --print host-tuple)" --emit rust --out meter-app
"$cli" inspect meter-app
```

从 `meter/.embedts-src/meter/index.d.ts` 看签名，同目录的 `package.json` 把 `@example/meter/io` 的 `read` 映射到 `meter.read` v3，`mark` 到可选 `meter.mark` v2。导出报告应显示前者在 `requires`，后者在 `optional`。宿主必须实现读取，标记能力可缺省；没有扩展的桌面和产品固件不应冒充仪表。GPIO、裸 I²C、SPI、PWM、UART、ADC 或网络也应由需要它们的宿主定义访问范围，不把具体引脚塞进标准 SDK。原生应用和固件同信任级。

## 同一份 TS 接模拟服务、C 和 Rust 宿主

沿用开头的 `cli` 和 `sdk`。以下命令使用 `dev.2` 起提供的 `contract` 和 `--native-services`。示例只做温度分类，不驱动硬件。先运行到桌面回放，再按需选择 C 或 Rust 路径。需要 Rust 工具链，C 路径另需 C11 编译器。

```sh
"$cli" init room --template native --sdk "$sdk"
entry=room/scripts/main.ts
"$cli" contract "$entry" > room.lock.json
"$cli" dev "$entry" --input room/.embedts-src/input.json --out room-replay

# 路径一：C
"$cli" build "$entry" --mode static --emit staticlib --native-services \
  --target "$(rustc --print host-tuple)" --out room-app
"$cli" contract "$entry" --against room.lock.json
"$cli" inspect room-app
cc -std=c11 -Iroom-app room/.embedts-src/host.c room-app/libembedts_app.a -o room-host
./room-host

# 路径二：Rust
host=room/.embedts-src/rust
"$cli" build "$entry" --mode static --emit rust --native-services \
  --target "$(rustc --print host-tuple)" --out "$host/app"
"$cli" contract "$entry" --against "$host/app/contract.json"
"$cli" inspect "$host/app"
cargo run --locked --manifest-path "$host/Cargo.toml"
```

打开 `room-replay/index.html`，先看 `room.sample@1`，再看 `room.note@1`。回放、C 和 Rust 都应记录 `warm`。回放按输入文件核对请求，后两条路径直接调用宿主函数，不读输入文件。把 TS 的阈值从 25 改为 27，再把回放里 `note` 的预期参数改为 `[false]`。保留原锁；第二次用新路径输出回放和 C 包，Rust 则将 `.embedts-src/rust` 的清单、锁和 src 复制到新的宿主目录，并把 `host` 指向它。重跑三条路径应为 `cool`，契约仍匹配，两个宿主均不用改。静态程序仍要重新链接。

`--emit rust --native-services` 输出 `src/services.rs`，宿主实现其中的 `services::Host` 和 `sdk::Host`。数字是有限 `f64`，不是隐式整数；布尔在 C 线上为 `uint8_t` 的 0/1。只支持这两种参数、标量或扁平记录返回值和 `void`。需要字符串或数组时使用原来的 Rust JSON 模式。C 原生扩展只接必需服务，回调必须同步、短时、不可重入。`contract` 比较调用到的扩展签名，不检查传感器校准、授权或版本号背后的业务含义。
