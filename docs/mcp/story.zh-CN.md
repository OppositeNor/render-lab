# 讲解稿审阅工具

[使用说明](../usage.zh-CN.md#mcp) · [English](story.md)

这些工具需要源码目录中的[视频脚本](../../tools/video/README.md)和 Python 3.11 或更高版本。
调用时使用源码包 ID（如 `godot_ssr`）和节拍 ID（如 `c1-adds`）。

| 工具 | 结果 |
| --- | --- |
| `beat_explain(package, beat)` | 英文句子、按源码顺序排列的提示及其写入和接管的通道。时间线准备好后还会列出帧号 |
| `animation_density(package)` | 各章和各节拍的动画次数与间隔。若缺少英文时间线，会给出提示 |
| `narration_lint(package, lang)` | 逐句统计并标出超限的句子，支持 `en`（默认）和 `zh-CN` |
| `prepared_compare(before, after)` | 比较用 `tools/video/compare.py save` 保存的两个本地目录 |
| `beat_preview(package, beat)` | 按索引顺序返回英文版预览图，列出每张图的帧号、文件名和选帧原因 |

前四项可在绘制期间运行。报告保留脚本的 `stdout`、`stderr` 和 `exitCode`。
退出码非零时会设置 `isError`，并保留报告中的差异或动画密度问题。

预览进入 GPU 队列，需要视频环境以及英文版全部旁白和单词时间的缓存。
工具使用当前运行的实验室程序，在临时目录中准备时间线。结果包括 `frames`、服务器退出前有效的原图路径
`originals` 和每帧的 PNG。可用 `max_side` 限制返回图片的最长边像素数，此选项需要 Pillow。完整构建请单独运行。
