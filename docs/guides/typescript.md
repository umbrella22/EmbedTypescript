# TypeScript 原生子集

**适用范围：EmbedTS `0.6.0-dev.7`，动态宿主 ABI 4、静态 C ABI 1。** 应用仍由 AOT 编译为原生程序，不在设备上解释 JavaScript。换用新编译器后重新构建应用；不需要为这些语法改宿主服务协议。

## 先跑一个无屏例子

把下面保存为 `sample.ts`。这三条记录分别表示「测到零」「没收到数据」「测到 3，倍率为 2」。只有第二条用缺省值。

```ts
import { print } from "@embedts/sdk/system";

interface Sample {
  sensor?: { value: number };
  scale?: number;
}

function read({ sensor, scale = 1 }: Sample, missing = -1): number {
  const value = sensor?.value;
  if (value === undefined) return missing;
  return value * scale;
}

export function main(): void {
  const samples: Sample[] = [
    { sensor: { value: 0 } },
    {},
    { sensor: { value: 3 }, scale: 2 },
  ];
  for (const sample of samples) print(`sample ${read(sample)}`);
}
```

用同版 CLI 和 SDK，在应用目录运行（输出目录要尚不存在）：

```sh
embedts check sample.ts --sdk /path/to/sdk
embedts dev sample.ts --sdk /path/to/sdk --out sample-replay
```

`check` 只做类型检查和 AOT 转换。`dev` 会编译并在桌面实际执行，`sample-replay/trace.json` 的 `meta.logs` 应为 `["sample 0", "sample -1", "sample 6"]`。例子只用日志，没有显示或传感器依赖。另见[独立工程](first-app.md)、[离线回放](replay.md)。

## 有界整数循环

从 dev.6 开始，编译器可以自动优化一部分普通 `for` 循环，无屏 TS 和有屏 TSX 共用这条路径。沿用前例的 `print`，下面的循环会依次输出 `31`、`32`、`33`、`34`。

```ts
const samples = [31, 32, 33, 34];
for (let tick = 0; tick < 12; tick += 3) {
  const index = tick / 3;
  print(`${samples[index]!}`);
}
```

编译器从起点、边界和步长证明 `tick` 只能取 0、3、6、9，最后一次更新到 12 也在范围内。因此 `tick / 3` 可以整除，下标可以直接用整数传递。读取时仍会检查数组的**当前长度**。越界时普通读取返回 `undefined`，带 `!` 的读取仍会抛出可捕获的错误。

适用范围包括部分固定步长的升序和降序循环、纯整数运算、比较和正整数常量作除数的 `Math.floor`。如果能证明计数器越过 32 位有符号整数边界后必定退出，编译器会检查最后一次更新，避免回绕。循环体可能改写计数器时，计数器沿用普通 `number` 路径。运算可能溢出、有小数或需要保留负零时，相应表达式也沿用原有语义。无需修改类型或加标记。

用配套的 dev.7 编译器和运行时重新生成并构建应用。新生成的 Rust 代码可能调用新的数组读取函数。回退时也应成套切换并重新生成应用。宿主 ABI 不变。

## 写法与限制

| 用途 | 支持的写法 | 需要留意 |
| --- | --- | --- |
| 解构 | 局部 `const` / `let`、形参、数组回调、`for-of` 可拆数据记录；支持重命名、嵌套、默认值。普通数组可用 `const [x, , z = 0] = xs` | 初始化式只执行一次；可直接拆固定数组字面量，不等于支持任意元组。无解构赋值、剩余绑定或动态键 |
| 本地函数 | 标量、数据记录或数组的默认值，可选参数、末尾 `...values: number[]` 等普通数组剩余参数 | 先算所有实参，再按形参顺序求需要的默认值。剩余参数打包会分配数组；不支持调用处展开参数。数组回调要同步，不能用可选、默认或剩余参数 |
| 缺值 | 标量、数据记录、普通数组可与 `null`、`undefined` 或两者联合；支持可选字段、`?.field`、`?.[i]`、`??` 和与缺值字面量的严格比较 | 不是任意联合类型，不支持可选调用。`0`、`false`、空字符串不会触发默认值 |
| 循环与分支 | `for` 的三项可以分别省略，`for (let x of xs)` 和 `const` 均可；数值、字符串或布尔量可用 `switch`，支持贯穿与无标签跳转 | 遍历的是普通 `T[]`，不是任意迭代器。每个 case 中的声明要用花括号包起来。长时间运行的循环应显式让出执行权 |
| 数组 | `xs[i]`、`xs[i] = n`、`xs[i]!++`；`map`、`filter`、`forEach`、`find`、`findIndex`、`some`、`every` | 稠密数组、数字索引、非可选元素；回调最多接收元素和索引。回调遍历按开始时的长度，后续追加不会延长该次遍历 |
| 记录 | 具名或推断的非递归数据形状，支持 `{ ...base, value: 2 }`、可选字段、集合字段 | 按静态字段投影，不枚举任意动态键。最多嵌套 32 层记录和数组，单个布局展开最多 1024 个字段。不可借记录转移屏幕等资源句柄 |
| 集合 | `Set<T>` 的 `add`、`Map<K,V>` 的 `set/get`；两者都有 `has/delete/clear/size` | 元素、键、值分别限单一标量类型（字符串、数字或布尔）。Map 从空构造，缺键读出 `undefined`。数值键合并正负零，所有 NaN 算同一键。不支持对象键或按插入顺序遍历 |
| 错误处理 | `throw new Error(message)`、`catch (e)`、`throw e`、`try/catch/finally`；可在清理中直接 `await` | 捕获的是可恢复消息，不是任意 JS 对象。可用 `String(e)`，或 `if (e instanceof Error)` 后读 `e.message`、`e.name`；没有异常堆栈或任意抛出值 |

## 没传、传空、测到零

`x?: number` 允许省略字段，不允许显式写入 `undefined`。需要显式清除时，把它写进类型。用 `"x" in patch` 测试已声明字段的存在性，不能传动态键。局部 `let` 只有在显式允许 `undefined` 时才能省略初始化式。

```ts
interface Patch { x?: number | null | undefined }

function apply(patch: Patch): string {
  const merged = { x: 7, ...patch };
  const { x = 5 } = merged;
  return JSON.stringify({ sent: "x" in patch, x, shown: x ?? -1 });
}
```

| 输入 | 合并后的 x | 解构后 x | shown |
| --- | --- | --- | --- |
| `{}` | 7 | 7 | 7 |
| `{x: undefined}` | `undefined` | 5 | 5 |
| `{x: null}` | `null` | `null` | -1 |
| `{x: 0}` | 0 | 0 | 0 |

函数默认参数和解构默认值只认 `undefined`；`??` 同时处理两种缺值。可选链在基值缺失时短路，不会执行 `a?.[nextIndex()]` 里的函数。字段本身的 `null` 仍然是 `null`。TSX 函数组件也能用可选属性，默认值放在组件内部或单个属性的解构中。

## 集合与固定窗口

```ts
const counts = new Map<string, number>();
const history = [0, 0, 0, 0];
let cursor = 0;
for (const value of [2, 3, 0, 5, 8]) {
  counts.set("samples", (counts.get("samples") ?? 0) + 1);
  history[cursor] = value;
  cursor = (cursor + 1) % history.length;
}
// counts.get("samples") === 5，history 为 [8, 3, 0, 5]，下次覆盖槽 1。
```

Set 和 Map 会分配内存，不是定容容器。只需最近 N 个样本时，预先填好 N 个槽位再循环覆盖，避免一直 `push`。这只限定窗口长度，不意味着整个应用零分配。记录的深度和字段数限制也只用于阻止布局无限展开，不是设备栈预算。

## 三个容易踩的边界

1. **数组不靠写越界扩容。** 保留 `noUncheckedIndexedAccess`。缺失下标读取可写 `xs[i] ?? fallback`。如果业务上必须有值，用 `xs[i]!`：和普通 TS 的纯类型断言不同，这里缺值会产生可捕获错误。写入只能替换已有槽，越界报错，不生成空洞；要追加用 `push`。数组和集合在别名之间共享，复制记录不会复制其内部数组内容。
2. **本地数据不是传输协议。** 本地 `JSON.parse(text) as T` 会检验对象、必填字段和原始类型，允许声明为可选或可空的字段。序列化对象字面量时，值为 `undefined` 的标量字段会被省略；数组字面量中对应位置写成 `null`；显式的 `null` 保留。不是任意对象的反射式序列化。传输后无法区分省略和显式 `undefined`，需要区分时请显式设计协议。[服务扩展](../integration/service-extensions.md)的返回字段仍须必填，可用 `await serviceResult(read(...))` 区分宿主失败和回复解码失败。
3. **清理不是安全保护。** 正常离开、返回、可恢复错误和无标签 `break` / `continue` 会走 `finally`。清理中的返回、抛错或跳转可替换原来的结果。纯 `screen.close()` 清理保留原生作用域守卫；一般 TS 清理不保证在 STOP、原生 panic、断电时完成。设备安全状态必须由宿主或固件独立维护。

## 可复现的行为

- [静态资源探针](../../tests/integration/benchmarks/headless/measure.sh)：同一份合成采样在桌面 C 宿主和 RV32 裸机仿真分别测量，见[复验说明](../../tests/integration/benchmarks/README.md#无屏合成采样)。
- [完整合成采样](../../tests/integration/headless/telemetry.ts)：同一入口在 Node 参考环境和桌面原生回放中对比日志；[独立 CLI 测试](../../tests/integration/test_preview.py)还会运行本页示例并离线构建采样程序的 S31 镜像。
- [语言语义对照](../../tests/integration/ui-host/semantics.ts)：求值顺序、别名、跳转、错误覆盖与集合键；Node 仅作开发测试参考。
- [越界与异步清理](../../tests/integration/headless/src/tests.rs)、[编译拒绝用例](../../crates/builder/tests/check.rs)：分别验证与 JS 有意不同的行为和不支持写法的源码诊断。交叉链接通过不代表已在真板运行。
