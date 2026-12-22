# embedts-ui-rslvgl

该 `no_std` crate 在现有 LVGL 实例里运行 EmbedTS ABI 4 View 请求。宿主在 LVGL 线程创建 `Adapter`，传入有效的 `lv_obj_t` 根容器。适配器将控件安装在其子容器中。控件使用宿主显示器的主题与字体配置，沿用宿主输入设备和刷新调度。

宿主把二进制请求转给 `Adapter::request`，将字节回执交回应用。`Mount` 一次创建并发布整屏，失败时回收已创建的控件。`Render` 批量更新文字与布局，`PollActions` 按点击顺序返回控件索引。宿主管理显示切换、文件服务和像素绘制。应用退出时，宿主调用 `release` 删除适配器创建的子树并清空事件。宿主在删除根容器、显示器或 LVGL 实例前释放适配器。协议见 [宿主 ABI](../../docs/integration/host-abi.md)。

声明 `view.canvas` v1 后，应用可在 View 内嵌不接收输入的画布。每个画布只有一个原生节点，在 `LV_EVENT_DRAW_MAIN` 中用 `lv_draw_fill` 重放局部 RGB565 指令。没有额外全屏缓冲，不接管宿主的刷新或 DMA。不要把 View 请求成功当作面板传输完成。见[协议与完成边界](../../docs/integration/host-abi.md)和 [PARTIAL 像素回归](../../tests/integration/ui-host/tests/mixed.rs)。

启用 `escope` 后，`Adapter` 实现 `escope_lvgl::TreeSource`。布局变化刷新节点 revision，外部布局或样式更新后由宿主调用 `layout_changed`。节点读取得在 LVGL 线程上执行，宿主保留 EmbedScope 传输和画面采集。

已发布的 `embedts-ui-rslvgl = "0.1.1"` 使用 `rs_lvgl_sys 0.8`。本仓库的适配器也可与 0.13 共用一个原生库。验证未发布版本时，在宿主工作区根目录使用 `[patch.crates-io]`，让 `rs_lvgl_sys`、`embedts-ui-rslvgl` 和 `embedts-device` 分别指向对应源码。用 `cargo tree -i rs_lvgl_sys` 核对来源，切换版本后重新编译宿主。

适配器使用核心的 label、button，显式启用 bar、slider、switch、image。自定义 LVGL 配置也要包含这些控件。预览工具的 `scope` 功能另需 Montserrat 16、28、48。`Adapter::new` 默认单屏预算 16；配置 `.with_budget(32)` 后才能声明 `view.widgets32` v1。宿主通过 `unsafe with_fonts([body, title, heading])` 绑定三个字体槽，字体必须活得比适配器久。值事件与样式使用 `view.controls` v1，显式释放使用 `view.unmount` v1。测试使用 vendored LVGL 配置，在主机的内存显示器上检查控件创建、点击、更新和退出。

```sh
cargo test --manifest-path crates/ui-rslvgl/Cargo.toml --locked --features escope
```
