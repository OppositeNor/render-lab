# 添加 MCP 功能

[Render Lab](../README.zh-CN.md) · [构建](../BUILD.zh-CN.md) · [English](adding-an-mcp-feature.md)

[MCP 包](../packages/mcp/manifest.toml)提供标准输入输出服务器。请按[配置说明](usage.zh-CN.md#mcp)连接客户端。
实验室负责启动 Python 工具并提供 [RPC 接口](usage.zh-CN.md)。MCP 初始化、工具选择及 RPC 结果转换由包负责。

一项功能可以包含多个相关工具。先明确智能体要做的一件事，例如“在不打断当前演示的情况下，
检查 Rust 结构体与着色器的数据布局是否一致”。列出输入、结果、副作用和 GPU 需求，再选择执行方式。

## 1. 选择后端

| 工具需要什么 | 从哪里入手 |
| --- | --- |
| 当前演示、参数、相机或画面 | 在 RPC 的 `describe` 结果里查找对应方法。可以根据可用方法自动生成 `session_*` 工具。 |
| 指定包的信息，与当前演示无关 | 单独运行命令行工具，优先使用 JSON 输出。 |
| 现有 Python 脚本生成的报告或预览 | 通过统一的执行器调用脚本，明确指定输入和输出路径。 |
| 在运行中的查看器里执行新操作 | 先给实验室的 RPC 接口添加方法，其他客户端也能使用。 |

在仓库根目录查询当前二进制文件提供的方法。

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"describe","params":{}}' |
  target/release/render-lab rpc
```

[方法表](../lab/src/rpc/methods.rs)提供参数模式、当前运行模式下的可用性、`needsSession` 和 `draws`。
例如，`perf` 已经能返回当前演示各个 pass 的耗时。封装之前先查看实际结果。
有些结果模式只说明返回对象或数组。图像和异步任务需要专门处理。

新增 RPC 方法时，让参数模式与处理函数接受相同的输入。方法在 `headless` 和 `live` 模式下的行为应当一致，
如果在某种模式下不可用，要说明原因。在 `describe` 和[使用指南](usage.zh-CN.md)中记录错误。
按 [RPC 指南](../.agents/skills/render-lab-rpc/SKILL.md)检查接口。

读取状态时，使用[查看器查询接口](../lab/src/viewer/view/query.rs)。修改状态时，参考
[`values.set`](../lab/src/rpc/methods/session.rs)，将 [`Change`](../lab/src/viewer/msg.rs)
封装成消息，指定来源为 `Source::Agent`，再将 `Msg` 交给 [`Viewer::send`](../lab/src/viewer/runtime/effects.rs)。
由 [`update`](../lab/src/viewer/model/update.rs) 验证变更，只有它能修改模型。
在 [RPC 后端](../lab/src/rpc/backend.rs)将 `Refusal` 映射为 RPC 错误。
需要执行 I/O 时，通过 [`Effect`](../lab/src/viewer/effect.rs) 交给运行时处理。

## 2. 添加模块

每项功能使用自己的文件。例如，查询功能可以在 `packages/mcp/tools/features/queries.py` 中实现，
在 `tools/mcp_tests/test_queries.py` 中测试，并在 `docs/mcp/queries.md` 和 `queries.zh-CN.md` 中说明用法。
[资源集合](../packages/mcp/resources.toml)打包整个功能目录，CI 自动发现测试，无需逐项登记。

[注册表](../packages/mcp/tools/features/__init__.py)按文件名顺序导入该目录下的 Python 模块，
调用各自的 `register(registry)`。文件名使用合法的 Python 标识符，辅助模块以下划线开头。
这里的代码以用户权限运行，只放可信的包代码。输出和测试放在目录之外。修改功能后重启服务器。

以下示例展示如何单独注册已有的 `query_values` 工具。它要求命令成功退出。如果非零退出时仍有检查结果，请按第 4 节所述使用 `utils.run_cli`。

```python
import json

from . import Context, Object, Registry, utils


def values(ctx: Context, args: Object) -> Object:
    report = ctx.cli("values", "--json", package=args["package"])
    return utils.content(json.loads(report))


def register(registry: Registry) -> None:
    schema = utils.parameters(["package"], package={"type": "string", "minLength": 1})
    registry.add("query_values", "List an investigation's values.", schema, values, gpu=False)
```

一个工具名只归一个模块。重名会中止注册，包括与自动生成的会话工具重名。
默认值、说明和枚举中不要写死包 ID。包资源目录用 `query_resources`，帧资源图用 `graph_resources`。

## 3. 选择注册方式

| 注册方式 | 处理函数和结果 |
| --- | --- |
| `registry.add(name, description, schema, handler, gpu=...)` | 同步处理函数接受 `(ctx, args)`，返回 MCP 工具结果。只要有可能绘制，就设 `gpu=True`。 |
| `registry.add(..., gpu=False, concurrent=True)` | 仅用于可在绘制期间独立运行、无需访问共享 RPC 会话的 CPU 工具。见 [checks.py](../packages/mcp/tools/features/checks.py)。 |
| `registry.session("camera.get")` | 根据可用 RPC 方法生成 `session_camera_get`。程序提供说明、参数模式和 GPU 标记，并验证输入。见 [session.py](../packages/mcp/tools/features/session.py)。 |
| `registry.forward(name, description, schema, method, prepare)` | 为可用的 RPC 方法定义自有参数模式。同步函数 `prepare(ctx, args)` 返回 RPC 参数，由宿主通过已有连接发送并处理结果。 |

会话模块自动注册当前连接提供的所有 RPC 方法。例如，连接提供 `reading.status` 时，目录会自动列出 `session_reading_status`。
若实验工具需要先把内联文档写入 `ctx.directory`，可以用 `forward` 注册一个不同名称的工具。
两种注册方式都要求当前连接提供该方法。宿主管理连接上的任务 ID、进度、取消和子进程清理。

`utils.parameters(required, **properties)` 创建不允许额外字段的对象模式。
独立工具和转发工具的[验证器](../packages/mcp/tools/features/_schema.py)检查对象的必填字段和额外属性、
数组元素和最小数量、字符串最小长度、整数和数值的范围、布尔值、枚举和 `oneOf`。
其他约束由处理函数检查，出错时抛出 `ValueError`，说明字段和原因。

## 4. 运行命令并返回结果

- `ctx.cli(*args, package=..., timeout=120, stdin=...)` 以参数列表调用选定的程序，返回 UTF-8 文本。
  输入文档用字节传入，默认关闭标准输入。对于 `layout --json` 这样的报告，
  使用 `utils.run_cli(*args, package=..., env=ctx.env)` 检查退出码和两个输出流，再判断检查是否完成。
- `ctx.snapshot(page, package, width=..., height=...)` 返回 PNG 路径。
  功能包中的 `images(paths, metadata, max_side=...)` 按顺序返回 PNG 图像块，并在 `originals` 中列出原图路径。
  该函数仅在缩放时需要 Pillow。用 `utils.content(value)` 返回 JSON，用 `utils.content(details, True)` 返回工具错误。
- 宿主在第一次使用时创建 `ctx.directory`。每次调用的文件写入各自的目录。成功后文件保留到服务器退出，
  独立调用失败时清理本次输出。可选依赖在处理函数内导入，以便其他工具在缺少依赖时仍能运行。
- 调用脚本时由功能模块选定脚本路径，明确传入参数、宿主环境、超时和独立的输出目录。不要隐式构建。
  故事预览需要 `--binary`、`--prepare-dir` 和 `--cached-audio-only`。完整视频构建留在 MCP 之外。

### 适配器接入

[服务器](../packages/mcp/tools/mcp.py)根据 `describe` 的结果调用 `features.catalog(methods, env=...)`，
将 `registry.tools.values()` 提供给 `tools/list`。`registry.routes` 仅供内部使用。
分派前用 `route.gpu` 判断是否需要 GPU，通过 `route.method` 选择 RPC 任务策略。
调用 `registry.invoke(name, args, output_root)`。若得到 `RpcCall`，通过原会话发送，否则直接返回工具结果。
保留 RPC 错误码、种类和详情。

宿主在线程中运行同步处理函数。直接调用会话方法的路由立即返回 `RpcCall`。
其他调用排队时，仍可查询状态和控制作业。重新构建后，宿主刷新注册表，等待 GPU 后再次核对路由和参数模式。
即使收到取消请求，也要等线程或子进程退出才释放共享锁。宿主根据 `--list` 检查 `package` 参数指定的调查。
如果命令也接受没有调查的包（如 `text`），注册时可设 `requires_investigation=False`，由命令行检查包 ID。
带路径的 `package:engine/feature` 仍由宿主检查。

## 5. 验证

先构建发布版，然后在仓库根目录执行以下检查。GPU 测试逐个运行。

```sh
python3 -B -m unittest tools/test_package_tools.py
python3 -B -m unittest discover -s tools/mcp_tests
RENDER_LAB_TEST_GPU=1 python3 -B -m unittest discover -s tools/mcp_tests
python3 tools/check_sizes.py
```

用 [McpTestCase](../tools/mcp_tests/support.py) 通过标准输入输出检查构建后的包。覆盖工具列表、成功调用、
错误参数和出错恢复。JSON 与命令行输出对照，PNG 比较解码后的像素。独立命令还应检查已打开的演示和相机保持不变。
修改 Rust 或资源时遵循[仓库检查](../AGENTS.md#validation)。
