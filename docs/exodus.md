# Exodus 核查表

## 冻结基线与复跑

[Genesis](genesis.md) 的 Phase 0 记录的是旧结果。两仓 `git rev-parse HEAD` 分别为 `d7c85e4` / `b399225`。`target/tsx/final/distribution` 和 `target/tsx/os-package` 各执行 `shasum -a 256 -c SHA256SUMS`；数据用独立归档的 `board/tsx-{wave2,auto2}-b399225.json` 对照。不可复用输出目录，不能把编译通过当成板测。

| 起点 | 分类与去向 | 回归入口 |
| --- | --- | --- |
| SDK、tsconfig、pnpm、工作区、wrapper 和示例中旧包名 | 标准 `@embedts/sdk`；导入依据 manifest 的实际名字、导出和能力，而不是字符串前缀 | `crates/builder/tests/sdk.rs` 外部包，`scripts/check_distribution.py` 离线安装 |
| `workspace.rs` 原 `embedts.s31`、`app.rs`、工具链锁 | SDK 标准契约与目标 profile 分开，launcher 按服务版本协商 | Rust SDK / CLI / services 测试，wrapper 锁与坏版本 |
| `s31/lower/{device,calls}.rs`、`module/sdk.rs` | 二进制设备、View 与 Surface 属通用契约；产品操作改由扩展包声明 | 生成代码宿主、独立扩展、无可选服务、错误回复 |
| `s31/lower` 和 `s31/module` | TS/TSX 语义归 AOT；数值、容器、服务与生命周期归 Runtime | `./scripts/check.sh`，无 UI 宿主实际运行 |
| `s31/{toolchain,image}.rs`、链接模板、`.etapp` | S31 动态后端，保留三元组、ELF 重定位与镜像边界 | `scripts/build_examples.py` 与应用包 SHA，检查源码排除 |
| `usb.rs` 与服务查询 | Mosaico 传输；不参与 TS 类型或服务版本合并 | ABI、必选、可选及传输错误；见 [Motion Lab](motion-lab.md) 两组负载与长稳 |
| dangoOS `apps/builtin/tools/photo`、`firmware/os/src/apps/ts/{native,photos,capabilities}.rs` | 相册扩展、应用、权限与路径归宿主，探针仅为集成样例 | `tools/build_apps.py --offline --check`，权限负例及服务协商 |
| dangoOS `Cargo.lock`、`tools/build_apps.py`、固件/资源打包 | 从 crates.io 锁定设备契约和适配器，保留 5 个工厂载荷 | `tools/check/compiled_apps.py` 核实来源；`./tools/check.sh`、`tools/release/package.py build` / `verify`、主镜像与 Recovery 资源预算 |

## 迁移（0.6.0-dev.1，Rust 包已在 crates.io 预发布）

1. 将旧的 `@dango/sdk/*` 导入和依赖改为 `@embedts/sdk/*`。不提供旧名别名。外部 SDK 不必改名：保持 `name` 和 `exports`，将 `embedts.s31.{abi,capabilities,libraries}` 移入 `embedts.contract`，`sources` 仍在 `embedts` 下。标准 SDK 不声明具体 CPU 或产品服务。SDK 包版本、宿主 ABI 和服务版本不是同一个版本号。
2. 更新构建器和可选 wrapper。`embedts --version` 返回 `profile`（`id`、CPU、Rust 三元组、ABI、交付形式及扩展名）和独立的 `transports`。`embedts-toolchain.json` 固定 `version` 和 `profile`，而非串口能力。工作区或 launcher 可写 `"profile":"s31"`；不匹配会拒绝，当前只有这个动态后端。`--transport mosaico-usb-v1` 仅配合 `--port`，不影响生成的代码。Rust 库依赖可用 `default-features=false` 排除该传输和串口库。
3. 产品扩展由宿主提供。dangoOS 把相册声明放在 `apps/extensions/album`，只有 `photo` 有权调用。应用原 ID、`/data/appdata/photo/photos` 和确认删除流程均不变。不要改用普通应用 ID 验收生产权限。四个游戏和标准 SDK 无需安装相册扩展。
4. `.etapp` 仍为 S31 ABI 4。使用 `app` 而不是裸 `build` 发布应用目录，保留 `launcher.json` 的服务要求。旧 ABI 需要重编。能力检查不构成沙箱。

## 最小工程：构建一个不需要产品源码的应用

从本仓库根目录开始，准备好相应的 Rust 工具链、目标库及离线依赖缓存。下面的临时目录只包含原生工具、SDK 和应用，不要求 Node 或 Python。也可将分发包中的二进制和 `embedts-sdk-*.tgz` 解包后的 `package/` 分别放在相同位置。

```sh
cargo build --locked --offline --release -p embedts-builder
work=$(mktemp -d)
cp target/release/embedts "$work/"
mkdir "$work/sdk" "$work/app"
cp -R packages/sdk/src packages/sdk/package.json "$work/sdk/"
cp examples/headless/scripts/main.ts "$work/app/"
cd "$work"
printf '%s\n' '{"sdk":"sdk","profile":"s31"}' > embedts.workspace.json
printf '%s\n' '{"id":"example","entry":"main.ts","optional":{"output.feedback":1}}' > app/launcher.json
./embedts check app/main.ts
./embedts app app --out build --target s31 --offline
```

查看 `build/build-report.json`：`input.button` 是必需服务，`output.feedback` 是可选服务；`build/example/` 内只有编译载荷和 launcher。`.etapp` 不能直接运行在桌面 CPU。要在桌面执行同一 TS 程序，从仓库根执行：

```sh
(cd tests/integration/headless && cargo run --locked --offline && cargo test --locked --offline)
```

[build.rs](../tests/integration/headless/build.rs) 在构建时调用 `embedts_builder::check` 生成真实 Rust；[宿主](../tests/integration/headless/src/main.rs) 提供时钟、逻辑键和定时器，输出 `elapsed=25 pressed=true`。Host 使用自己的分配器，不依赖 S31、dangoOS、LVGL 或 USB。资源归属见 [Runtime](../crates/runtime/README.md)。这是 Exodus 的开发宿主；后续 [Freedom](freedom.md) 提供独立静态 `.a/.h` 和 Rust 集成。

## 新增一个类型化服务

在上述临时工程中增加 `meter` 目录，在工作区根增加 `"packages":["meter"]`。这是显式启用的相对目录，不能逃出工作区；支持包名、自定义导出路径和具名导入别名。

`meter/package.json`：

```json
{
  "name": "@fixture/meter",
  "version": "1.0.0",
  "exports": { "./io": "./index.d.ts" },
  "embedts": { "services": { "./io": {
    "read": { "service": "meter.read", "version": 3 },
    "mark": { "service": "meter.mark", "version": 2, "optional": true }
  } } }
}
```

`meter/index.d.ts`：

```ts
export function read(channel: string, scale: number): Promise<{ label: string; value: number }>;
export function mark(enabled: boolean): Promise<boolean>;
```

`app/main.ts`：

```ts
import { read as sample, mark } from "@fixture/meter/io";
import { supports } from "@embedts/sdk/device";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const reading = await sample("X", 2);
  if (await supports("meter.mark", 2)) await mark(true);
  print(`${reading.label}=${reading.value}`);
}
```

重新运行 `./embedts app app --out meter-build --offline`。应用不再使用 `output.feedback` 时应移除 launcher 中对应的手写项；构建器不会擅自删除手写依赖。结果自动加入 `requires: {"meter.read":3}`、`optional: {"meter.mark":2}`。宿主按应用身份协商，接收操作名及位置参数 JSON 数组，例如 `meter.read` 和 `["X",2]`，成功返回 `{"label":"X","value":42}`。没有实现 `meter.read` 的板子会在上传前拒绝，不能仅靠安装声明让硬件获得新能力。可运行的宿主见 [wire 测试](../tests/integration/headless/src/tests.rs)。

- 使用本地 `.d.ts` 的单一非泛型函数、必填参数和 `Promise<T>`，调用必须 `await`。参数限 `string`、`number`、`boolean`、`number[]`；支持解码标量、数组和必填字段记录；不可用字面量或窄联合类型代替返回值中的标量。`Promise<void>` 仍须成功返回有效 JSON，例如 `null`。不支持重载、rest、任意对象入参或运行时加载 JS。
- 服务名为 1–64 字节 ASCII 字母、数字或 `._-`；最低协议版本为 1–65535 整数。按编译到的调用保守推导，不按运行时分支裁剪。多个扩展对同一服务声明不一致，或 launcher 与扩展版本、必选性冲突，构建失败。可选服务必须主动探测并处理缺失；拒绝、传输失败和解码失败都会抛错，不等同于 `false`。
- 扩展适合低频控制。按键、运动、绘图和 View 继续使用原有二进制接口，不能用同名扩展替换。运行时的操作授权、路径约束、并发与资源释放始终由宿主实施。
