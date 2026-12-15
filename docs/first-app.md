# 第一个 EmbedTS 工程

这是一套原生编译工具，不需要把 Node、Python 或 JS 虚拟机放到目标机上。以下示例在独立工具包根目录执行。核对 `SHA256SUMS` 后将清单中 `binary` 指向的文件重命名为 `embedts`（Windows 为 `embedts.exe`），保留同级 `sdk/`。若从源码构建，使用 `rust/target/debug/embedts`，并在 `init` 时加 `--sdk typescript/packages/sdk`。输出目录要用新名字。

## 无板上手

```sh
./embedts init counter
./embedts check counter/scripts/main.tsx
./embedts dev counter/scripts/main.tsx --input counter/.embedts-src/input.json --steps 24 --out replay
```

打开 `replay/index.html`，向前单步。输入是 Add、Add、Reset；先看到 `Count 0 / Double 0`，然后 1/2、2/4、0/0。把 `computed` 里的 `* 2` 改成 `* 3`，再次运行，换一个输出目录。`signal` 保存可变状态，`computed` 声明派生值；每次异步唤醒，编译器生成的判断决定是否需要重新计算和提交控件。**TSX 不是浏览器 DOM**。应用没在固定步数内主动退出时，`done=false` 是正常的。

如果 CLI 启用了 `scope`，也可以使用 `./embedts dev counter/scripts/main.tsx --scope --watch --port 0`。将终端地址交给 EmbedScope Inspector，或加 `--inspector /path/to/escope-desktop`。发送点击要手动启用。只执行可信源码；本地原生执行不提供沙箱。

`init` 不下载包。SDK 查找次序：显式 `--sdk`，二进制同级 `sdk`，再向当前目录的祖先查找 `node_modules/@embedts/sdk` 或 `typescript/packages/sdk`。它会复制当前 SDK 源码、清单和许可到 `.embedts-src/sdk`，并生成编辑器路径、工作区、可见 launcher 和源码。将 `.embedts-src` 和源码一起提交；它不属于设备资源。存在的路径不会覆盖。目录含空格或中文时用 `--id my-app` 指定 1–63 位字母、数字、`_`、`-` 的应用 ID。使用不会覆盖板上其他应用的新 ID。

## 安装之前先看包

```sh
./embedts doctor --target s31
./embedts app counter --locked --out built
./embedts inspect built/counter
# 以下需要已确认的匹配设备，PORT 替换为实际串口
./embedts push built/counter --port PORT --run
./embedts monitor --port PORT --seconds 10
```

`app` 从工程目录打包；`build INPUT --out file.etapp` 只生成映像。`inspect` 对目录或裸映像检查 ABI、大小、入口、重定位和摘要；只有应用目录才含服务清单。静态目录检查导出元数据与必要文件，不能代替最终链接、签名或真机验证。`monitor` 打开 CDC、设置 DTR，但不发送文本命令，不安装或重启；连接变化可能唤醒设备。默认持续读，`--seconds` 限制时长，不回放历史；要看启动日志，改用 `push ... --run --follow`，不要同时占口。

## 目标与能力矩阵

|交付|工具链与宿主|能做什么 / 限制|
|---|---|---|
|`check` / `init` / `inspect`|本机 CLI，前两项需要 SDK|无需设备、Node、Python、交叉工具或 Cargo；不执行应用|
|`dev --out` / `--scope`|本机 Rust、链接器，Scope 为可选构建|原生应用、屏幕、输入与传感器夹具；不是设备时序或完整产品服务|
|S31 动态 `app` / `build`|`riscv32imafc-unknown-none-elf`，dangoOS ABI 4|View、Canvas、逻辑按键、触摸、IMU、电量和反馈按宿主协商；USB 推送是工具特性，不是目标 ISA|
|静态 `--emit staticlib`|本机或受支持的 Rust 裸机目标；C ABI 1|时钟、日志、计时器、主按键/反馈；无 JSON、图形和任意扩展。RV32IMC C3 为已有静态板测目标，不是 S31 映像加载器|
|静态 `--emit rust`|应用源码作为独立 Cargo 依赖，宿主实现 `sdk::Host`|按实现提供请求、扩展和图形；最终链接、分配器、栈与设备初始化由宿主负责|

首次构建需匹配的 Rust 工具链、目标库、Cargo 依赖及宿主链接器。缓存齐全后再加 `--offline --locked`。无屏入门可用 `./embedts init timer --template headless`。独立工具包内还带同一份按键程序和两个可直接运行的原生宿主。以下在**工具包**根目录执行：

```sh
host=$(rustc --print host-tuple)
./embedts build examples/headless/scripts/main.ts --launcher examples/headless/launcher.json --mode static --target "$host" --emit staticlib --out c-app
./embedts inspect c-app
cc -std=c11 -Ic-app examples/host.c c-app/libembedts_app.a -o c-host
./c-host
./embedts build examples/headless/scripts/main.ts --launcher examples/headless/launcher.json --mode static --target "$host" --emit rust --out examples/rust/app
./embedts inspect examples/rust/app
cargo run --manifest-path examples/rust/Cargo.toml --locked
```

## 扩展一台仪表，而不是改编译器

```sh
./embedts init meter --template extension
./embedts build meter/scripts/main.ts --mode static --target "$(rustc --print host-tuple)" --emit rust --out meter-app
./embedts inspect meter-app
```

从 `.embedts-src/meter/index.d.ts` 看签名，`package.json` 把 `@example/meter/io` 的 `read` 映射到 `meter.read` v3，`mark` 到可选 `meter.mark` v2。导出报告应显示前者 required，后者 optional。需要实现这两个操作的宿主才能真正读表；没有扩展的桌面和产品固件不应冒充仪表。GPIO、裸 I²C、SPI、PWM、UART、ADC 或网络也应由需要它们的宿主定义访问范围，不把具体引脚塞进标准 SDK。原生应用和固件同信任级。
