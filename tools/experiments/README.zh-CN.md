# 实验报告

[English](README.md) | 简体中文

`report.py` 把一次研究运行的输出目录整理成表格、图表和图像网格。研究运行是在无界面模式下渲染的实验文件；其格式见
`lab/src/experiment.rs`，运行器见 `lab/src/research.rs`。

```sh
render-lab --package godot_voxelgi experiment godot_voxelgi.experiment/cones-and-bias --out runs/vgi
python3 tools/experiments/report.py runs/vgi           # runs/vgi/report/report.html
python3 tools/experiments/report.py runs/vgi --json    # 以 JSON 输出表格、报告和图像路径
python3 -m unittest tools/experiments/test_report.py
```

它需要 Python 3.10+ 和 matplotlib（测试还需要 numpy）。传入 `--json` 会以 JSON 打印报告表格、HTML 页面和生成的图像路径。

报告写出：

- `summary.md`：运行了什么（提交、GPU、分辨率），以及每次运行的各项指标，以平均值 ± 标准差表示。
- `sweep-<key>.png`：每项指标随扫描值的变化。
- `pareto.png`：质量与 GPU 时间的关系。
- `passes.png`：每个 pass 的 GPU 时间。
- `convergence.png`：在 `convergence = true` 时生成。
- `grid.png`：参考图像、每次运行的图像及其 ꟻLIP 图。
- `report.html`：以上全部内容汇于一页。

`experiments` skill（`.agents/skills/experiments/SKILL.md`）说明如何设计实验：参考、对照、重复次数和检查。
