# 会话工具

[配置](../usage.zh-CN.md#mcp) · [English](session.md)

每个连接使用独立的离屏 RPC 会话。用 `tools/list` 查看当前工具的参数模式。下列工具对应[使用指南](../usage.zh-CN.md)中的 RPC 方法。

1. 调用 `session_investigations` 查找包和演示，用 `session_packages` 查看安装详情。
2. 调用 `session_open`，传入 `package` 和可选的 `demo`。后续调用可传入返回的 `instance`，避免在演示已被替换后继续操作。
3. 用 `session_values_list` 读取参数，用 `session_values_set` 修改参数。相机对应的工具是 `session_camera_get` 和 `session_camera_set`。
4. 用 `session_step` 推进帧，用 `session_images_list` 查看 `session_read` 可读取的目标。后者返回元数据和 PNG，默认最长边 `maxSide` 为 1024 像素。
5. 用 `session_graph` 和 `session_perf` 查看各个 pass 及耗时。
