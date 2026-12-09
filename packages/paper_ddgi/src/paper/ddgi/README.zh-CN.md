# DDGI（Majercik et al. 2019）

[English](README.md) | 简体中文

"Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields"（Majercik, Guertin, Nowrouzezahrai, and
McGuire, JCGT 8(2), 2019）的方法，根据论文正文实现为 WGSL 程序 pass（`shaders/ddgi_passes.wgsl`、
`shaders/ddgi_shading.wgsl`），并在 CPU 上镜像实现（`cpu.rs`）。正文没有给出公式或数值的地方，用的是实验室自己的选择，并注明。
研究资料和故事的计划在 `../../../story/` 中；每一项论断都通过 `source-index.json` 按章节、页码以及公式或插图引用论文，该文件
由 `source_index.py` 生成（`DDGI_PAPER_PDF`，或询问路径）。

## 各个 pass

按论文的顺序（§4，p8；gpu.rs）：网格中的每个探针沿球面 Fibonacci 螺旋追踪 n 条光线，螺旋每帧整体随机旋转一次
（`ddgiTrace`）；每条光线的 surfel 用太阳和上一帧的探针着色（`ddgiShade`）；每个辐照度纹素以 1 − α 的速率混入其光线的余弦
加权平均（公式 1，`ddgiUpdateIrradiance`），每个距离纹素在余弦幂波瓣下混入光线距离的均值和均方（`ddgiUpdateDistance`）；
图块的边框从八面体延续过去的边缘复制而来（`ddgiGuttersIrradiance`、`ddgiGuttersDistance`）。场景 pass 读取每个像素所在单元的
八个探针，用背面、Chebyshev 可见性和三线性权重加权，检验点移离表面，很低的辐照度被削减（§5.2）。拾取 pass 在演示的点 X 上求值查询，
`ddgiReference` 对房间做路径追踪，作为参考图。

## 演示

`room`（封闭房间里的方法）、`reference`（实验室的路径追踪器，画面不变时累积平均）、`probes`（经典辐照度探针：只有三线性权重）、
`rays`（一个探针的光线和 surfel，以及光线图像）、`update`（单个纹素上的公式 1 及其读数）、`atlas`（两个图集，标出示例探针的
图块）、`octahedral`（球面展开到正方形）、`weights`（X 处的八个权重）、`bounces`（一次反弹与多次反弹）、`chebyshev`（数学画布上的单侧 Chebyshev 检验，`script/chebyshev.lam`）。点击探针球可选取该
探针；点击场景可选取 X。`experiments/weights.toml` 在运行它的机器上，把经典探针、逐项加入的权重和更少的探针与参考图比较。

## 简化

实验室与论文不同的地方：

- 论文的场景换成了实验室的封闭房间：阳光从一扇门照进来，地上放着一个茶壶。
- 探针网格默认 8 × 4 × 8 个，最多 8 × 8 × 8 个，每个轴上的数量是 2 的幂，网格距房间的墙壁、地面和天花板各 0.3 米（这些表面上的点略在网格单元之外，查询把它归入最近的单元）。
- 探针保留的最长距离（未命中光线的距离）是相邻探针之间对角线的 1.5 倍，这是实验室的选择：论文没有给出。
- 两个图集都以 Rgba16Float 存储；论文的辐照度用 R11G11B10F，距离用 RG16F。
- 纹素存储其光线的余弦加权平均：实验室把公式 1 的和除以权重之和，印出的公式没有这一步。辐照度是这个平均值乘以 π。
- 正文只用文字描述的权重，其确切形式是实验室的：背面权重是截断余弦 max(0, n·d)；Chebyshev 检验取 0.02 米的均值偏移和 10⁻⁴ 平方米的最小方差；低于显示白色 5% 的探针辐照度按它占这 5% 的比例缩小；检验点移动 (n + ω_o)·b/2，b = 0.2 米；距离的余弦幂是 32。
- 辐照度纹素跳过权重低于 10⁻⁶ 的光线（实验室的 epsilon）；距离纹素跳过低于 0.001 的光线（正文）。
- 光线在计算通道中由实验室自己的场景求交函数与房间里的物体求交，而不是用硬件光线追踪。
- 在不更新的状态下从零开始的探针（例如单独绘制的一帧）会先在烘焙时的太阳下烘焙 150 帧；已经实时更新过的探针则按原样冻结。
- 参考图来自实验室自己的路径追踪器：四次余弦采样的漫反射反弹，在画面不变时跨帧平均。反弹光线可以击中它离开的物体。
- 太阳的阴影光线跳过表面所属的物体（实验室场景着色的做法）：茶壶不会在自己身上投下太阳阴影，DDGI 图像和参考图都是如此。

## 验证

```sh
cargo run --release -- --package paper_ddgi selftest --report /tmp/ddgi.json
DDGI_PAPER_PDF=/path/to/paper.pdf python3 packages/paper_ddgi/src/paper/ddgi/source_index.py
python3 tools/video/build.py --package paper_ddgi --snapshots-only
```

