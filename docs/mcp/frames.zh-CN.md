# 离屏图像

[使用说明](../usage.zh-CN.md) · [English](frames.md)

以下工具独立渲染，不影响已打开的会话。返回的第一个文本块在 `originals` 中列出原尺寸图片的路径，
随后是 PNG 图像。服务器退出时删除这些临时文件。

| 工具 | 返回内容 |
| --- | --- |
| `snapshot(page, package?, width?, height?)` | 离屏绘制的页面。`path` 与 `originals[0]` 指向同一张图。宽度和高度均为 64–8192 像素。工具说明包含当前程序 `home --help` 中的页面语法。 |
| `demo(package, demo)` | `viewer:<demo>` 页面。 |
| `timeline_frames(package, timeline, frames, size?)` | 按请求顺序从本地时间线 JSON 绘制的帧。帧号从零开始，尺寸可填 `1280x720` 或 `720p` 等。 |
| `compare(a, b)` | 两张图、绝对差值图，以及任一 RGBA 通道不同的像素数。透明度差值会同时提高差值图三个颜色通道的亮度。 |

快照不支持 `viewer-remote` 和 `select-download-install`，因为它们会启动监听或安装包。
`compare` 的每个输入可以是 `{"page":"fields"}` 这样的快照参数对象，也可以是本地 PNG 路径。
两张图的尺寸必须相同。PNG 每个通道最多支持 8 位。工具会拒绝 16 位 PNG，以免转换时丢失差异。
四个工具都可用 `max_side` 指定预览图最长边的像素数。原图和比较分辨率保持不变。
比较和缩放需要在 `RENDER_LAB_PYTHON` 指定的解释器中安装 Pillow。
