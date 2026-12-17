# 为什么第二次 Reset 没有重画？

打开[计数器源码](../../crates/builder/templates/counter.tsx)。假设我们依次点 **Add、Add、Reset、Reset**。四次点击都到了应用，那么数字标签会更新几次？

## 先观察，再读源码

按[第一个工程](../guides/first-app.md)设置 `cli` 和 `sdk`，不需要开发板。已有 `counter` 时跳过 `init`。输出目录须不存在。第一次构建需要本机 Rust 工具链、依赖和链接器。

```sh
"$cli" init counter --sdk "$sdk"
printf '%s\n' '{"view":[[0,2,0],[1,2,0],[2,3,0],[3,3,0]]}' > repeat.json
"$cli" dev counter/scripts/main.tsx --input repeat.json --steps 24 --out repeat
```

打开 `repeat/index.html` 单步，或读 `repeat/trace.json`。三个数字是事件轮次、从零开始的控件槽位、事件数值；不是屏幕坐标。这里槽位 2 是 Add，3 是 Reset。以下是实际回放，用的是**虚拟时间**：

| 时刻 | 发生了什么 | 数字标签 |
|---:|---|---|
| 0 ms | 挂载，收到第一次 Add | `Count 0 / Double 0` |
| 16 ms | 提交上次修改，再收到 Add | `Count 1 / Double 2` |
| 32 ms | 提交上次修改，再收到 Reset | `Count 2 / Double 4` |
| 48 ms | 提交归零，再收到 Reset | `Count 0 / Double 0` |
| 再往后 | 没有新的 `render` | 仍是 0 / 0 |

`unused_view=0` 排除了事件丢失。**一次挂载、四个输入、三次更新，合计八条记录**。应用的唤醒回调一直返回 `true`，所以 24 次轮询后 `done=false`，不是死锁。16 ms 来自示例的 `await sleep(16)`，不是引擎承诺的帧率。

## 跟着一次 Add 走进引擎

先把同一份源码导出为本机 Rust 工程，读 `native/src/app.rs`。这是编译器产物，修改请回到 TSX。下文以当前源码版生成的代码为例，局部变量名和优化策略可能随编译器版本变化。

```sh
"$cli" build counter/scripts/main.tsx --mode static --target "$(rustc --print host-tuple)" --emit rust --out native
rustfmt --edition 2024 --emit stdout native/src/app.rs
```

1. **状态在哪？** `signal(0)` 变成 `Signal::new(0.0_f64, …)`，是这个 `main` 持有的值和版本号。Add 的动作把 0 写成 1。看 [Signal::set](../../crates/runtime/src/reactive.rs)：只有值真的变了才增加版本。这里没有遍历订阅者，更没有在 `set()` 里画屏幕。
2. **谁知道两倍数依赖 count？** [编译器](../../crates/builder/src/aot/reactive.rs)分析 `computed(() => count.get() * 2)`，生成一个读取 `[v0_count.version()]` 的闭包和一个执行乘法的闭包。[memo](../../crates/runtime/src/reactive.rs) 在被读取时比较版本；版本相同复用结果，计算失败不发布缓存。若依赖无法静态确定，编译器保留每次求值，避免过期数据。
3. **什么时候画？** [run_page](../../crates/runtime/src/view.rs) 首次用 `u32::MAX` 请求全部控件。之后先处理动作，再等待应用的异步唤醒，最后求值并提交。两次写入之间如果没有唤醒，用户不一定看见中间值。
4. **为什么只改一行？** 搜索生成代码里的 `seen_1`。本例的四个槽位是标题、数字、Add、Reset。数字所在槽位 1 记住上次看到的版本，版本变了就置位 `1 << 1` 并生成新节点。`changed` 是宿主侧控件值变化的另一条来源，不是 `count` 的版本。[TSX 生成器](../../crates/builder/src/aot/jsx.rs)把候选节点放进 `Frame::Patch(mask, edits)`，运行时再按字段比较，必要时才向宿主提交。**控件位图不是像素脏区**，后者见[一帧的旅程](inside-a-frame.md)。

现在回到第二次 Reset：当前值已经是 0，版本不变，数字节点不必再求值，空补丁直接返回。这里有两道独立的优化：**不必更新的控件不求值；需要求值时，派生值也可以命中缓存**。只看回放可以证明没有多提交一帧；要证明缓存真的跳过了计算，还要读 `memo_deduplicates_and_retries_errors` 和[真实生成代码的计数测试](../../tests/integration/ui-host/tests/signals.rs)。

## 自己做一次改动

把 `* 2` 改为 `* 3`，同时把标签里的 `Double` 改成 `Triple`。用同一份输入重跑，换 `--out triple`。预期两次 Add 后得到 1/3、2/6，最后仍是 0/0。再试试把最初的 Add 换成 Reset：先预测哪一条 `render` 会消失，再去看回放。想继续追踪真机路径，可以从[宿主 ABI](../integration/host-abi.md)和[资源预算](budgets.md)接着读。
