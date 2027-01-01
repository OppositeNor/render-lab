# Experiments

[Usage](../usage.md) · [简体中文](experiments.zh-CN.md)

These tools plan, run, and report headless research experiments (`lab/src/research.rs`).
The `experiment` argument of `experiment_plan` and `experiment_run` accepts a local experiment
file, a package resource key such as `<package>.experiment/<name>`, or an inline TOML document.
Inline TOML is written to the server's temporary folder for the call; the package selects the
investigation. A line break, a table header, or a `key = value` assignment marks inline TOML;
anything else is passed as a file path or resource key.

| Tool | What it returns |
| --- | --- |
| `experiment_plan(package, experiment)` | The JSON plan, equal to `render-lab ... experiment ... --dry-run --json`: the experiment settings, reference, and every run it would make. It draws no frames. |
| `experiment_run(package, experiment)` | Runs the experiment as an RPC job into the server's folder. With MCP 2025-11-25, pass `task: {}` to get a task ID; `tasks/result` waits for the final status (`out`, with `manifest` and `results` under `result`), progress arrives through `notifications/progress`, and `tasks/cancel` stops the job. Without `task`, the call returns a job number for `session_job_status` and `session_job_cancel`. |
| `experiment_report(dir)` | Runs `tools/experiments/report.py` on a run directory. The JSON block contains the report tables (`runs`, `best`, `manifest`, and the experiment metadata); the PNG blocks are every generated sweep plot, Pareto plot, pass plot, convergence plot, and the image grid, in report order. Metadata includes `report` (the HTML path) and `originals`. |

`experiment_report` needs matplotlib in the Python environment running the MCP server and the
checkout's `tools/experiments/report.py`. Generated files last until the server exits. Pass the
`out` directory from an `experiment_run` result to `experiment_report` to see its plots and grid.
