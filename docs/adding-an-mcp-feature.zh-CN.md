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

## 2. 将 RPC 方法提供给 MCP

以[服务器](../packages/mcp/tools/mcp.py)中的 `camera.get` 为例。它在 `METHODS` 中，对应的工具名为
`session_camera_get`。启动时，`catalog` 调用 `describe`，仅保留当前独立会话支持的方法。
描述和输入模式都来自运行中的实验室。要添加输入输出都是 JSON 的方法，请将其 RPC 名称加入列表，并检查工具名有无冲突。

如果结果需要转换，请参考 `call` 中的 `session_read`。该工具只返回 PNG，因此 `utils.add_session_tool` 会去掉格式选项，
`call` 会请求 PNG，默认最长边为 1024 像素。图像和帧信息分别放在图像块和文本块中。RPC 出错时，工具保留错误码和详情。

构建发布版后运行 `python3 -m unittest tools/test_package_tools.py`。在 `test_mcp_stdio` 中检查工具的模式、
调用结果和错误处理。设置 `RENDER_LAB_TEST_GPU=1` 可运行离屏测试。需要 GPU 时，先打开演示，确认后续调用使用同一会话。GPU 检查逐个运行。
目前只提供列表中的方法。独立图像工具见 `add_image_tools` 和 `image_call`。请用[共享函数](../packages/mcp/tools/mcp_utils.py)
注册工具、执行命令、绘制快照并返回 PNG 图像块。命令行调用和会话请求依次执行，
成功绘制的 PNG 保留到服务器退出。下文的作业、取消、通用查询封装和共享调度是后续设计提案。

### 独立查询提案


以[查询功能提案](https://github.com/OppositeNor/render-lab/issues/44)中的布局查询为例。
`query_layout` 接受必填字符串 `package`，返回实验室提供的 `wgsl` 和 `checks` 字段。
它无需使用 GPU，也无需打开演示。选一个已安装的研究包，先试运行底层命令。

```sh
target/release/render-lab --list
target/release/render-lab --package godot_ssr layout --json
```

即使有结构体布局不一致，[命令行实现](../lab/src/cli/report.rs)也会返回检查结果。
工具应该保留这一区别。布局不一致说明检查已经完成并发现问题。
如果进程启动失败或输出的 JSON 无法解析，工具就没有拿到报告。

未来封装命令行时可以考虑以下注册表设计。此处为伪代码。

```python
from ..context import Context
from ..registry import ToolRegistry
from ..results import ToolResult


def register(registry: ToolRegistry) -> None:
    @registry.tool(gpu=False)
    async def query_layout(ctx: Context, package: str) -> ToolResult:
        """Compare Rust records with WGSL layouts for an installed investigation."""
        return await ctx.cli.json(package, "layout", "--json")
```

注册表从函数名取得工具名，从文档字符串取得说明，从参数类型生成输入模式。
服务器在内部传入 `ctx`。命令行辅助函数在运行时验证研究包，插入 `--package`，
以参数列表调用选定的二进制文件，再返回解析后的 JSON。工具的默认值、说明和模式枚举中都不要写入示例包名。

如果新建了功能模块，将它的 `register` 函数加入适配器的启动列表一次。启动时检查并拒绝重名工具。
如果要在同一模块中再加一项查询，只需增加一个带装饰器的函数。名称应能说明返回的内容。
例如，`query_resources` 返回包的资源目录，`graph_resources` 返回展示当前帧资源的图像。

## 3. 后续设计建议 · 处理共享状态和输出

- **会话工具**使用适配器的 RPC 长连接。如果调用依赖特定演示，传入 `open` 返回的 `instance`，
  这样就能发现演示已被替换。两个客户端仍然可以修改同一个演示，因此相互独立的工作应使用不同会话。
  独立查询应保持当前会话不变。
- **GPU 操作**由 RPC、命令行和脚本共用的调度器安排。绘制画面的工具声明 `gpu=True`。
  进程之间通过共享锁协调。构建程序也需要通过启动器获取同一把锁，才能避免与绘制重叠。
  任务持锁期间仍要允许查询状态和取消任务。
- **长时间任务**如 `experiment` 和 `selftest` 会返回任务 ID。保持发起任务的连接，
  转发进度，并在同一连接上调用 `job.status` 和 `job.cancel`。
  等任务进入终态后再释放 GPU。取消请求返回时，子进程[可能仍在运行](../lab/src/rpc/methods/jobs.rs)。
- **图像和文件**按调用分别存放在独立目录里。以图像内容返回 PNG，保留原图用于像素比较。
  只在请求预览缩放时调整尺寸。生成故事预览时，给[视频构建脚本](../tools/video/build.py)
  传入 `--binary`、`--prepare-dir` 和 `--cached-audio-only`，避免隐式构建并隔离输出。
- **错误处理**应保留 RPC 错误码、类别和详情，或命令行退出状态和相关的标准错误输出。
  由执行器统一处理超时。不要隐式构建实验室。

## 4. 提案测试 · 验证功能

将测试加入 `tools/test_package_tools.py`。先用模拟执行器测试 `query_layout`，
再与已安装的二进制文件对照。

| 场景 | 预期结果 |
| --- | --- |
| 列出工具 | 只有一个 `query_layout`，必填参数 `package` 为字符串。接口不暴露 `ctx`，也不固定包名列表。 |
| 指定已安装的包 | 执行器收到 `["--package", package, "layout", "--json"]`，无需获取 GPU 锁。 |
| 未提供包名或包名未知 | 在执行布局命令前返回清晰的错误。 |
| 布局不一致、JSON 无效、执行超时 | 第一种情况在 `checks` 中保留检查结果，后两种情况返回工具错误。 |
| 端到端测试 | 结构化结果与同一包的命令行输出解析后相同。当前演示、参数和相机保持不变。 |

图像要比较解码后的像素。异步任务要测试取消后紧接着发起另一次 GPU 调用。
GPU 测试逐个离屏运行。修改 Python 后运行 `python3 tools/check_sizes.py`。
修改 Rust 后按[仓库验证指南](../AGENTS.md#validation)检查。

多人并行开发时，先约定工具名称、模式和共享辅助接口。每项功能分别编写模块和测试。
由一人负责整合注册、检查命名冲突，并依次运行 GPU 测试。
