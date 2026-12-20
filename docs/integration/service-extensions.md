# 给应用接入产品服务

当业务需要读表、处理文件或访问特定设备时，把操作定义在产品扩展里。TS 调用有类型的函数，固件负责驱动、权限和错误处理。不需要修改编译器或让所有应用依赖这款设备。

## 从仪表模板开始

先按[第一个工程](../guides/first-app.md)设置 `cli` 和 `sdk`。以下命令只检查和导出，不连接仪表：

```sh
"$cli" init meter --template extension --sdk "$sdk"
"$cli" check meter/scripts/main.ts
"$cli" build meter/scripts/main.ts --mode static --emit rust \
  --target "$(rustc --print host-tuple)" --out meter-app
"$cli" inspect meter-app
```

检查 `meter-app/capabilities.json`：`requires` 应包含 `"meter.read": 3`，`optional` 应包含 `"meter.mark": 2`。工程内四个文件决定这个结果：

| 文件（相对于 `meter/`） | 负责什么 |
| --- | --- |
| `embedts.workspace.json` | `packages` 显式加入 `.embedts-src/meter`。扩展必须在工作区内，不能越界。 |
| [`.embedts-src/meter/index.d.ts`](../../crates/builder/templates/meter.d.ts) | 定义两个函数的入参和返回类型。 |
| [`.embedts-src/meter/package.json`](../../crates/builder/templates/meter.json) | `exports` 将 `./io` 指向声明文件，`embedts.services` 按导出路径和函数名映射服务名、最低版本与可选性。 |
| [`scripts/main.ts`](../../crates/builder/templates/extension.ts) | 从 `@example/meter/io` 导入 `read` 和 `mark`，先探测再调用可选操作。 |

## 宿主应该收到什么？

- `await read("axis", 2)` 发出 `meter.read` 和位置参数 JSON 数组 `["axis",2]`。宿主校验应用身份、通道和量程后，可返回 `{"label":"X","value":42}`，示例打印 `X=42`。
- `await supports("meter.mark", 2)` 返回 `false` 时，应用跳过标记；支持时才调用 `mark(true)`。标记本身也可以返回业务值 `false`。通信失败或返回格式不符会抛错，不能笼统当作“不支持”。
- 宿主没有必需的 `meter.read` v3 时，不能靠添加声明获得读表能力。S31 应用应使用 `app` 保留 `launcher.json`，再用 `push` 做[安装前协商](host-abi.md#服务版本与二进制设备调用)。裸 `.etapp` 不含服务清单。Rust 宿主的请求与回复示例见[集成测试](../../tests/integration/headless/src/tests.rs)。

## 不靠匹配错误文本做决策

从 `0.6.0-dev.3` 起，配套的 CLI 和 SDK 提供 `serviceResult`。在上面的仪表模板中，可把 `scripts/main.ts` 改成：

```ts
import { read } from "@example/meter/io";
import { serviceResult } from "@embedts/sdk/native";
import { print } from "@embedts/sdk/system";

export async function main(): Promise<void> {
  const result = await serviceResult(read("axis", 2));
  const error = result.error;
  if (error !== undefined) {
    print(`${error.operation}: ${error.kind}`);
    if (error.code !== undefined) print(`code=${error.code}`);
    return;
  }
  const reading = result.value!;
  print(`${reading.label}=${reading.value}`);
}
```

- 直接 `await read(...)` 的行为不变。选择封装时，成功返回 `ok: true` 和 `value`，失败返回 `ok: false` 和 `error`。返回 `void` 的操作只有状态和可选错误。检查 `ok` 或 `error`，不要把业务值 `false` 当成失败。
- `error.operation` 是声明中的服务名，`message` 是诊断文本，可能包含宿主私有信息。宿主或适配器拒绝请求时 `kind` 为 `"host"`；成功回复在解析 JSON、校验字段或校验原生数值时失败为 `"decode"`。ABI 4 的结构化失败回复保留 `code`；没有结构化码的通道（包括单纯的错误字符串、当前静态 C 适配器）省略它。不会从文本末尾猜测错误码。
- 仅接受直接包住导入的产品扩展调用，由编译器推断类型。参数先求值，参数自身抛错仍交给外层 `catch`；请求只发一次，不自动重试。不能用它并发请求、捕获任意 Promise、绕过能力检查或把任务取消转为成功。静态原生服务继续使用原有签名和权限检查。
- [动态回复与取消测试](../../tests/integration/headless/src/tests.rs) · [静态 C 成败用例](../../tests/integration/test_atlas.py) · [回放与错误码边界](../../tests/integration/test_preview.py)。

## 声明限制和兼容性

- 使用本地 `.d.ts` 的单一非泛型函数、必填参数和 `Promise<T>`，调用必须 `await`。参数限 `string`、`number`、`boolean`、`number[]`；支持解码标量、数组和必填字段记录；不可用字面量或窄联合类型代替返回值中的标量。`Promise<void>` 仍须成功返回有效 JSON，例如 `null`。不支持重载、rest、任意对象入参或运行时加载 JS。
- 服务名为 1–64 字节 ASCII 字母、数字或 `._-`；最低协议版本为 1–65535 整数。按编译到的调用保守推导，不按运行时分支裁剪。多个扩展对同一服务声明不一致，或 launcher 与扩展版本、必选性冲突，构建失败。可选服务必须主动探测并处理缺失；直接调用时，拒绝、传输失败和解码失败都会抛错，不等同于 `false`。
- 扩展适合低频控制。按键、运动、绘图和 View 继续使用原有二进制接口，不能用同名扩展替换。运行时的操作授权、路径约束、并发与资源释放始终由宿主实施。

SDK 包版本、装载 ABI 与服务版本彼此独立。外部 SDK 的能力声明位于 `embedts.contract`，应用工作区的 `profile` 选择目标后端。更换单位、量程或失败语义时应重新评估服务版本，不能只看 TS 类型。

需要在无屏 C 固件中直接调用函数？静态 C ABI v1 没有通用 JSON 通道。这个模板含字符串和可选操作，不适合直接生成 C 绑定。请改看[定长服务模板](native-services.md)及其限制。
