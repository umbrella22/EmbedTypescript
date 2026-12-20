# 从 TypeScript 声明生成 C 和 Rust 服务绑定

从 `0.6.0-dev.2` 起可用。用 `embedts --help` 确认有 `contract` 和 `--native-services`。已有工程如果依赖字符串、数组或通用 JSON，继续使用 [Rust JSON 扩展](service-extensions.md)。下面的定长绑定只用于[静态接入](static-host.md)，不修改 S31 动态 ABI。

第一次尝试可先跑[温度分类模板](../guides/first-app.md#同一份-ts-接模拟服务c-和-rust-宿主)。本页用[无屏水表](../../examples/water-meter/README.md)演示如何把已审核的服务声明交给固件团队。所有命令从仓库根目录执行。

## 提取并检查契约

```text
port/index.d.ts ─── 参数、返回类型 ──┐
port/package.json ─ 服务名、版本 ────┼→ TS 符号与实际调用 → contract.json
main.ts ─────────── 导入及调用 ─────┘                      │
                                             ┌─────────────┴─────────────┐
                                       src/services.rs            embedts_services.h
                                       Rust 异步方法              C 同步链接符号
```

构建时，[调用降级](../../crates/builder/src/aot/native_service.rs)沿已解析的声明取类型，不用正则猜 TS。收集的是降级时见到的扩展调用，不是整个包的导出列表，也不是某次运行一定会触发的调用。标准 SDK 能力仍看 `capabilities.json`，不进这份锁。运行前，Rust 宿主对必需服务明确授权；C 通过链接提供必需实现，每个回调仍要验证上下文、数据和权限。

```sh
cargo build --locked -p embedts-builder
cli="$PWD/target/debug/embedts"
entry=examples/water-meter/main.ts
work=$(mktemp -d)
"$cli" contract "$entry" > "$work/services.lock.json"
"$cli" contract "$entry" --against "$work/services.lock.json"
```

把首次审核通过的锁保存在产品仓库。CI 对比旧锁，**不要每次先覆盖它**。新增、删除、版本、可选性、参数名与顺序、类型或返回字段改变都要求复核；记录字段按名称排序，重排不算变化。服务名映射为相同标识符也会报错。代码入口：[契约比较](../../crates/builder/src/contract.rs)、[绑定生成](../../crates/builder/src/static_app/bindings.rs)。

## 生成宿主接口

沿用上面的变量，以下以本机为目标。交叉编译时把 `triple` 换成固件实际使用的 Rust 目标，并用对应的工具链完成最终链接。

```sh
triple=$(rustc --print host-tuple)
"$cli" build "$entry" --mode static --native-services --target "$triple" \
  --emit staticlib --out "$work/c"
"$cli" build "$entry" --mode static --native-services --target "$triple" \
  --emit rust --out "$work/rust"
"$cli" inspect "$work/c"
"$cli" contract "$entry" --against "$work/rust/contract.json"
```

C 宿主包含 `embedts_app.h` 和 `embedts_services.h`，实现声明的函数并链接 `libembedts_app.a`。Rust 宿主把生成包作为 Cargo 路径依赖，按 `src/services.rs` 实现 trait。更改业务逻辑但保持签名不变时，宿主源码可以复用，静态固件仍需重编、链接和部署。

| 项目 | 定长路径的约束 |
| --- | --- |
| 入参 | 必选、非泛型的 `number`、`boolean`。先按源码顺序求值，再校验数值有限性。 |
| 出参 | 单个 Promise 的值为上述标量、`void` 或只含必选标量字段的扁平记录。不是字符串、数组、可选字段、嵌套对象或任意联合。 |
| 数值 | TS number → Rust f64 → C double。拒绝 NaN、无穷和未填写的数字；C 布尔为 uint8_t，仅 0/1 有效。单位、整升、量程、计数周期的语义不在类型中。 |
| Rust | 实现 `sdk::Host` 与生成的 `services::Host`。默认启用 local-capabilities；必需服务在应用副作用前、可选服务在调用时要求 `local_supports` 明确返回 `Some(true)`。拒绝后不走 JSON 重试。 |
| C | 主表仍为 ABI v1。通过带签名摘要的外部符号绑定，不手写符号名。不支持可选扩展。回调短时、同步、不重入、不保留 out 指针；0 表示完整填写成功，非零表示服务失败。 |
| 兼容性 | 只在静态构建显式使用 `--native-services`。其他类型可继续用默认 Rust JSON 通道。没有把 JSON 从整个 SDK 依赖树删掉；动态 ABI 4、TSX 和 Canvas 保留。 |

有三种不同的错误：旧的 C 对象与新签名一起链接会缺符号；将不同版本的契约或绑定文件混装，`inspect` 会核对服务策略与 SHA-256；同样的签名却把升改为毫升，前两种检查都发现不了，必须变更契约版本并重做行为测试。摘要用于发现混装，不是签名认证，也不验证驱动实现。Rust 若交换同类型参数，单靠 trait 类型不一定报错，尤其要检查契约锁。

## 队满时为什么不能前移检查点？

```text
                       上次已入队 1012 L
                              │
读数 1017 → 候选 5 L → 队满，返回 false → 检查点仍为 1012
                              │
                   宿主确认并清出旧报文
                              │
读数 1020 → 候选 8 L → 入队，返回 true  → 检查点移到 1020
```

同一份 [TS](../../examples/water-meter/main.ts) 在 [Rust](../../examples/water-meter/host.rs) 和 [C](../../examples/water-meter/host.c) 中均验证了正常、重复、队满、补入、倒退、负数、小数和越界。两边输出均为 `queued 12 L → retry next wake → queued 8 L`。队满是业务返回 false，不是传输异常；遇到服务错误不会偷偷走另一条通道重复写入。宿主示例只有内存中的单槽队列，不承诺掉电一致性、远端确认或真实计量。

先用[服务响应脚本](../guides/replay.md#没有屏幕按顺序回放扩展服务)验证一次调用，再按[完整示例](../../examples/water-meter/README.md)运行八次任务。接入真实设备时，宿主还要处理计数器回绕、换表、掉电恢复和重复报文。取消和回收可参考[生命周期测试](../../tests/integration/static/meter-lifecycle.rs)；各目标的运行证据见[平台验证范围](../knowledge/validation.md)。
