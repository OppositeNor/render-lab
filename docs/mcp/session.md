# Session tools

[Setup](../usage.md#mcp) · [简体中文](session.zh-CN.md)

The server keeps one private offscreen RPC session for the life of the connection.
Use `tools/list` for the available input schemas. The names below correspond to methods in
the [RPC guide](../usage.md#driving-the-lab-from-another-program-render-lab-rpc).

1. Call `session_investigations` to find a package and demonstration. Use `session_packages` for installation details.
2. Call `session_open` with `package` and optionally `demo`. Pass the returned `instance` to subsequent calls to guard against a replaced demonstration.
3. Inspect or change values with `session_values_list` and `session_values_set`. The camera equivalents are `session_camera_get` and `session_camera_set`.
4. Use `session_step` to advance frames. Use `session_images_list` to find targets for `session_read`, which returns metadata and a PNG with a default `maxSide` of 1024.
5. Call `session_graph` and `session_perf` to inspect passes and timings.
