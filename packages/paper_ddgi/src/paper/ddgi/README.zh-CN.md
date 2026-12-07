# DDGI（Majercik et al. 2019）

[English](README.md) | 简体中文

"Dynamic Diffuse Global Illumination with Ray-Traced Irradiance Fields"（Majercik, Guertin, Nowrouzezahrai, and
McGuire, JCGT 8(2), 2019）的方法，根据论文正文实现为 WGSL 程序 pass（`shaders/ddgi_passes.wgsl`、
`shaders/ddgi_shading.wgsl`），并在 CPU 上镜像实现（`cpu.rs`）。§5 把确切细节留给论文的补充参考代码（p11），这些地方实验室
取自该代码：按文件和行号阅读、引用，但不复制（这些文件没有许可证）。研究资料和故事的计划在 `../../../story/` 中；每一项论断都
通过 `source-index.json` 按章节、页码以及公式或插图引用论文，或按文件和行号引用参考代码，该文件由 `source_index.py` 生成
（`DDGI_PAPER_PDF` 和 `DDGI_SUPPLEMENT_DIR`，或询问路径）。

## 各个 pass

按论文的顺序（§4，p8；gpu.rs）：网格中的每个探针沿球面 Fibonacci 螺旋追踪 n 条光线，螺旋每帧整体随机旋转一次
（`ddgiTrace`）；每条光线的 surfel 用太阳和上一帧的探针着色（`ddgiShade`）；每个辐照度纹素以 1 − α 的速率混入其光线的余弦
加权平均（公式 1，`ddgiUpdateIrradiance`），每个距离纹素在余弦幂波瓣下混入光线距离的均值和均方（`ddgiUpdateDistance`）；
图块的边框从八面体延续过去的边缘复制而来（`ddgiGuttersIrradiance`、`ddgiGuttersDistance`）。场景 pass 读取每个像素所在单元的
八个探针，用背面、Chebyshev 可见性、压低和三线性权重加权，检验点移离表面（§5.2）。拾取 pass 在演示的点 X 上求值查询，
`ddgiReference` 对房间做路径追踪，作为参考图。

## 演示

`room`（封闭房间里的方法）、`reference`（实验室的路径追踪器，画面不变时累积平均）、`probes`（经典辐照度探针：只有三线性权重）、
`rays`（一个探针的光线和 surfel，以及光线图像）、`update`（单个纹素上的公式 1 及其读数）、`atlas`（两个图集，标出示例探针的
图块）、`octahedral`（球面展开到正方形）、`weights`（X 处的八个权重）、`bounces`（一次反弹与多次反弹）、`divergence`
（参考代码的选择，作为开关）、`chebyshev`（数学画布上的单侧 Chebyshev 检验，`script/chebyshev.lam`）。点击探针球可选取该
探针；点击场景可选取 X。`experiments/weights.toml` 在运行它的机器上，把经典探针、逐项加入的权重和更少的探针与参考图比较。

## 简化

实验室与论文不同的地方：

- 论文的场景换成了实验室的封闭房间：阳光从一扇门照进来，地上放着一个茶壶。
- 探针网格默认 8 × 4 × 8 个，最多 8 × 8 × 8 个，每个轴上的数量是 2 的幂，网格距房间的墙壁、地面和天花板各 0.3 米（这些表面上的点略在网格单元之外，查询把它归入最近的单元）。
- 探针保留的最长距离（未命中光线的距离）是相邻探针之间对角线的 1.5 倍；参考代码用包围盒除以探针数量，而不是除以探针之间的间隔。
- 两个图集都以 Rgba16Float 存储；论文的辐照度用 R11G11B10F，距离用 RG16F。
- 纹素存储其光线的余弦加权平均（参考代码的归一化方式）；辐照度是这个平均值乘以 π。参考代码中的能量系数（每条光线 0.95，结果上的 0.85 和 π/2）没有采用。
- 查询权重在正文只用文字描述的地方，采用参考代码的确切形式：背面权重 ((n·d + 1)/2)² + 0.2、Chebyshev 界取三次方、低于 0.2 的小权重被压低、检验点移动 (n + 3ω_o)·0.25、辐照度以平方根混合。
- 辐照度纹素跳过权重低于 10⁻⁶ 的光线（参考代码）；距离纹素跳过低于 0.001 的光线（正文）。
- 光线在计算通道中由实验室自己的场景求交函数与房间里的物体求交，而不是用硬件光线追踪。
- 在不更新的状态下从零开始的探针（例如单独绘制的一帧）会先在烘焙时的太阳下烘焙 150 帧；已经实时更新过的探针则按原样冻结。
- 参考图来自实验室自己的路径追踪器：四次余弦采样的漫反射反弹，在画面不变时跨帧平均。反弹光线可以击中它离开的物体。
- 太阳的阴影光线跳过表面所属的物体（实验室场景着色的做法）：茶壶不会在自己身上投下太阳阴影，DDGI 图像和参考图都是如此。

## 验证

```sh
cargo run --release -- --package paper_ddgi selftest --report /tmp/ddgi.json
DDGI_PAPER_PDF=/path/to/paper.pdf DDGI_SUPPLEMENT_DIR=/path/to/supplement python3 packages/paper_ddgi/src/paper/ddgi/source_index.py
python3 tools/video/build.py --package paper_ddgi --snapshots-only
```

`DDGI_SUPPLEMENT_DIR` 是存放 `supplement/code/` 的文件夹；请把压缩包 `supplement.zip` 也留在其中，完整的视频构建（`--video`）会在那里核对它的 SHA-256。
