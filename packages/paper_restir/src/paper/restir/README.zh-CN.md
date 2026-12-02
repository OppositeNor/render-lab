# ReSTIR（Bitterli et al. 2020）

[English](README.md) | 简体中文

"Spatiotemporal reservoir resampling for real-time ray tracing with dynamic direct lighting"
（Bitterli, Wyman, Pharr, Shirley, Lefohn, and Jarosz, ACM TOG 39(4), Article 148, 2020）的方法，根据论文的公式和算法实
现为 WGSL 程序 pass（`shaders/restir_passes.wgsl`、`shaders/restir_shading.wgsl`），并在 CPU 上镜像实现（`cpu.rs`）。它
的阴影光线使用硬件光线追踪，这是该包的要求（`requires = ["ray-tracing"]`：支持 ray query 的 Vulkan GPU）。没有阅读作者的
代码。研究资料和故事的计划在 `../../../story/` 中；每一项论断都通过 `source-index.json` 按章节、页码以及公式或算法行引用
论文，该文件由 `source_index.py` 根据 PDF 生成（`RESTIR_PAPER_PDF`，或询问路径）。

## 各个 pass

按 Alg. 5 的顺序（gpu.rs）：预 pass 写入每个像素的法线、物体、albedo 和粗糙度；流式 RIS 通过一个蓄水池（Alg. 3）为每个像
素抽取 M 个候选（按功率从别名表中抽取一盏光源，在其球面上均匀取一点；在天空下，即 `restirEnvironment`，其中四分之一是从
环境贴图的别名表中抽取的方向）；可见性复用向每个像素的样本追踪一条阴影光线，在被遮挡时把 W 置零；时间复用把每个蓄水池与
上一帧重投影像素处的蓄水池合并，M 被截断；n 轮空间复用合并圆盘中 k 个邻居的蓄水池（Alg. 4，或无偏的 Alg. 6）；这一帧的蓄
水池被保留；每个像素以 f(y) · W 着色（Alg. 3），`restirAccumulate` 打开时在静止的帧上取平均。

## 演示

`room`（按论文运行的方法）、`ris`（选取像素 P 处的 RIS 和蓄水池，其候选由 `risStep` 逐个步进）、`reservoirs`（每个阶段的
蓄水池，视图模式：光源、M、W、可见性）、`reference`（累积的流式 RIS）、`spatial`（P 的邻居和几何测试）、`bias`（Fig. 7
的一维例子）、`reuse`（P 的蓄水池在各帧之间的变化、它的阴影光线）、`methods`（论文的比较，配合实验标签页和性能面板）。点
击场景即可选取 P。`experiments/methods.toml` 在运行它的机器上把每种方法与参考结果比较。

## 简化之处

实验室与论文的不同之处：

- 论文的场景（数千到数百万个发光三角形）被替换为实验室的房间，其中有 64 盏沿环路移动的小型球形光源。
- 与论文一样，光源按功率从别名表中选取；环境贴图的纹素也从一个别名表中抽取，权重是亮度乘以立体角（论文没有给出它的权
  重）。
- 一个候选是光源球面上均匀分布的一点；位于背面的点的目标值为零，就像背对着的三角形一样。
- 光源之间不遮挡彼此的阴影光线；房间里的物体会遮挡。
- 环境贴图是实验室的天空（停靠栏中的 Environment map，除非某个节拍打开它，否则关闭）；它打开时，四分之一的候选来自它，与
  论文相同。从中抽取的方向在其纹素内均匀分布，其辐射度就是该纹素的值。它的阴影光线被墙壁和地板遮挡，而不被光源遮挡；在它
  下方，深色的天花板面板被移开。
- 两种变体都为每个像素保留一个蓄水池（N = 1）；论文的有偏结果保留四个。
- 空间邻居来自按像素旋转的 R2 序列；论文只说是"一个低差异序列"。
- 几何测试（深度的 10%，25 度）也应用于时间邻居。
- 时间邻居通过用上一帧的相机重投影像素的点来找到；房间里的物体不移动。
- 材质是实验室的 albedo 和粗糙度，经由 Lambert 之上的 GGX 电介质，与论文的统一材质相同。
- 阴影光线以硬件（ray query）对场景的三角形追踪，因此球体是它们的光栅化细分网格；光源和房间的平面不遮挡阴影光线，只是平
  面会遮挡射向天空的阴影光线。
- 单独绘制的一帧会先把同一个镜头绘制八次，这样它的时间复用之前就有帧可用。

## 验证

```sh
cargo run --release -- --package paper_restir selftest --report /tmp/restir.json
RESTIR_PAPER_PDF=/path/to/paper.pdf python3 packages/paper_restir/src/paper/restir/source_index.py
python3 tools/video/build.py --package paper_restir --snapshots-only
```
