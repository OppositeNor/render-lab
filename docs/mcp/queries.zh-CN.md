# 独立查询和快照

[配置](../usage.zh-CN.md#mcp) · [会话工具](session.zh-CN.md) · [English](queries.md)

用 `list_investigations` 查看包 ID、路径和标题，用 `packages` 查看安装详情。
若一个包提供多项调查，用 `package:engine/feature` 选定其中一项。

把选定的 `package` 传给 `query_values`、`query_layout` 或 `query_graph` 获取 JSON，
或传给 `check_scripts` 获取脚本检查的文本。这些调用会保留当前演示和相机设置。

渲染图检查失败时，工具错误包含 `exitCode` 和 `stderr`。如果命令已生成 JSON 报告，错误中还会包含 `report`。

调用 `snapshot` 时传入本地页面 `page`，例如 `loading` 或 `viewer:room`，可用 `package` 指定调查。
支持自定义尺寸的页面接受 64 到 8192 像素的 `width` 和 `height`。
返回结果包含 PNG 图像块，`path` 和 `originals` 中列出临时文件路径。如需保留文件，请在服务器退出前复制。
