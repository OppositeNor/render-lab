# 独立查询和快照

[配置](../usage.zh-CN.md#mcp) · [会话工具](session.zh-CN.md) · [English](queries.md)

用 `list_investigations` 查看包 ID、路径和标题，用 `packages` 查看安装详情。
若一个包提供多项调查，用 `package:engine/feature` 选定其中一项。

这些工具不会改变当前演示和相机设置。除两个脚本工具返回文本外，结果均与命令行的 JSON 一致。
参数后的 `?` 表示可选。

| 工具 | 结果 |
| --- | --- |
| `query_resources()` | 已安装资源的完整键、位置、大小和构建状态。 |
| `query_series()` | 系列各部分的顺序、时间线数量和从前面各部分继承的知识。 |
| `query_values(package, label?, scope?)` | 同时满足标签和范围筛选条件的值。范围 `camera` 匹配以 `camera.` 开头的键。 |
| `query_layout(package)` | WGSL 布局及其与 Rust 记录的对照检查。 |
| `query_graph(package)` | 渲染图及其检查结果。 |
| `query_story_keys(package)`、`query_story_schema(package)` | 分镜提示可用的键，或详细的类型、约束和未收录的条目。 |
| `query_text(package, lang)` | 解析指定语言（如 `en`、`zh-CN`）的文本表。包只需提供文本。 |
| `query_choices(package)` | 枚举名、带序号的选项和生成的 WGSL 文件。 |
| `query_actions(package)` | 动作、参数类型、是否必填及点击处理程序。 |
| `query_clips(package)` | 动画片段及轨道，时间以秒为单位。`run` 时长为零时持续运行。 |
| `query_images(package)` | 分镜图像键、标注、着色器图像种类及参数默认值。 |
| `query_knowledge(package, known?, levels?)` | 逐章列出受众的知识划分。用非空的主题键或全名数组覆盖已存的受众，设 `levels` 为真可列出相邻受众。 |
| `script_stubs(package, name?)` | 以纯文本列出脚本导入项及路径，或给出指定导入项的源码。 |
| `check_scripts(package)` | 脚本检查的文本结果。 |

命令行的 `choices`、`actions`、`clips`、`images`、`knowledge` 和 `series` 支持 `--json`。
渲染图、知识或系列检查失败时，工具错误包含 `exitCode` 和 `stderr`。如果命令已生成 JSON 报告，错误中还会包含 `report`。

调用 `snapshot` 时传入本地页面 `page`，例如 `loading` 或 `viewer:room`，可用 `package` 指定调查。
支持自定义尺寸的页面接受 64 到 8192 像素的 `width` 和 `height`。
返回结果包含 PNG 图像块，`path` 和 `originals` 中列出临时文件路径。如需保留文件，请在服务器退出前复制。
