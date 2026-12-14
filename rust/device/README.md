# embedts-device

`no_std` 的宿主接口，默认不依赖分配器、执行器、芯片 HAL、dangoOS 或 LVGL。应用表达「等触摸」「读逻辑按键」「发短音」，引脚、总线、线程归属和具体驱动留给板级代码。

- [`abi`](src/abi.rs) 定义原生应用和宿主的调用表，包括时钟、`Surface`、等待以及异步服务。设备可以拒绝打开像素画布。`Surface` 不规定 LCD 型号或分辨率。
- [`wire`](src/wire.rs) 定义服务名、两字命令和定长回复大小。构建器直接嵌入这两个源文件，部署后的应用不需要这个 crate 的源码。
- [`Device` 和 `dispatch`](src/lib.rs) 对接宿主。`dispatch` 在调用实现之前检查服务清单，不分配堆内存。输入可以异步等待；输出只做快速入队，不要在宿主回调里同步等待驱动。

`view` 特性启用依赖 `alloc` 的 [View 协议编解码器](src/view_wire.rs)，不引入 LVGL。

## 接入一块只有按键的板

```rust
use embedts_device::{Button, Device, Service};
struct Keypad { enter_down: bool }
impl Device for Keypad {
    const SERVICES: &'static [Service] = &[Service::Button];
    fn button(&self, key: Button) -> Option<bool> {
        Some(key == Button::Primary && self.enter_down)
    }
}
```

1. 从 `Device::SERVICES` 生成安装协商和运行时 `supports` 的设备条目，当前均为 v1。只列实际实现的服务，其他宿主服务另行管理。应用把可以降级的能力写入 `optional`，在启动时查询一次，不能靠捕获通信错误推断硬件缺失。
2. 在 `request_device` 解码 `Command::decode(op, arg)`，拒绝非法命令，安排 `dispatch(&provider, command).await`。`None` 是服务不可用；输出的 `Some(false)` 是请求未被接受；`Battery.valid=false` 表示没有有效样本。三者语义不同。
3. 宿主持有 `Packet`，通过 `reply_service` 借出 `as_slice()` 到下一次请求或 STOP 为止。输入等待须可被 STOP 取消，退出时释放订阅。时钟、画布、存储和加载器由宿主另行实现。不要把 Rust 对象跨 C ABI 传递。

[键盘模拟器](tests/providers.rs) 验证缺失服务不会触发输出；[完整模拟宿主](../../tests/integration/ui-host/motion.rs) 执行真实 TS 降级代码。运行 `cargo test --manifest-path rust/Cargo.toml -p embedts-device --locked --offline`。dangoOS 使用 `vendor/embedts-device` 中的 `Cargo.toml`、`src/` 与 MIT 许可副本；更新时一并同步，并用 `diff -ru rust/device/src ../esp-32/vendor/embedts-device/src` 检查。

**边界**：本 crate 可移植不等于 `.etapp` 跨 CPU 通用。当前 CLI 的目标、重定位与 USB 安装仍属于 S31 后端。其他架构还需目标工具链、加载器和相应部署传输。详见[线上协议](../../docs/host-abi.md)。
