# 实验

[使用说明](../usage.zh-CN.md) · [English](experiments.md)

这些工具规划、运行并汇报无界面研究实验（`lab/src/research.rs`）。`experiment_plan` 和
`experiment_run` 的 `experiment` 参数接受本地实验文件、包资源键（如
`<package>.experiment/<name>`）或内联 TOML 文本。内联文本会先写入本次调用的服务器临时目录；
`package` 选择调查。换行、表头或 `key = value` 赋值会识别为内联 TOML；其余按文件路径或资源键传入。

| 工具 | 返回内容 |
| --- | --- |
| `experiment_plan(package, experiment)` | JSON 计划，等同于 `render-lab ... experiment ... --dry-run --json`：实验设置、参考以及所有将运行的项。不绘制帧。 |
| `experiment_run(package, experiment)` | 将实验作为 RPC 作业运行到服务器的目录。在 MCP 2025-11-25 下传 `task: {}` 获取任务 ID；`tasks/result` 等待最终状态（顶层为 `out`，`manifest` 和 `results` 位于 `result` 下），进度通过 `notifications/progress` 发送，`tasks/cancel` 停止作业。不传 `task` 时，调用返回作业号，可传给 `session_job_status` 和 `session_job_cancel`。 |
| `experiment_report(dir)` | 在运行目录上执行 `tools/experiments/report.py`。JSON 块包含报告表格（`runs`、`best`、`manifest` 以及实验元数据）；PNG 块按报告顺序给出每个扫描图、Pareto 图、pass 图、收敛图和图像网格。元数据包含 `report`（HTML 路径）和 `originals`。 |

`experiment_report` 需要运行 MCP 服务器的 Python 环境安装 matplotlib，并需要代码仓库中的
`tools/experiments/report.py`。生成的文件保留到服务器退出。把 `experiment_run` 结果中的
`out` 目录传给 `experiment_report` 即可查看图表和图像网格。
