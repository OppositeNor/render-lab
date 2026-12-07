# paper_ddgi：引用索引文字的中文（Project Fluent；lab/src/sources.rs）。英文是索引自身的，由
# src/paper/ddgi/source_index.py 写出；键名指明翻译的内容：`entry-<key>-inspect`、`chapter-<n>-title`，以及
# `mapping-<lab>-engine-name`、`-exact`、`-lab-layout`。

entry-name-inspect = 论文：Majercik、Guertin、Nowrouzezahrai 和 McGuire，JCGT 8(2)，2019。
entry-abstract-inspect = 把经典辐照度探针扩展为完整的辐照度场：用光线追踪更新，用考虑可见性、基于矩的插值读取。
entry-leaks-inspect = 光照贴图、探针和体素在可见性复杂的区域都会漏光、漏影，原因是欠采样和重建。
entry-precomputed-inspect = 光场探针是预计算的，只能处理固定的光照和几何。
entry-no-visibility-inspect = 核心问题：这些表示本身没错，但缺少可见性，无法编码考虑遮挡的辐照度场。
entry-contributions-inspect = 贡献：带 GPU 布局的动态、考虑遮挡的探针；与屏幕分辨率无关的探针光线追踪；稳健的插值；与路径追踪的对比评估；参考着色器。
entry-ibl-inspect = 基于图像的光照：密集放置探针，每个是一张球面（辐）亮度图，为漫反射和光泽查询预过滤。
entry-proxies-inspect = 美术放置的代理几何会扭曲探针查找，并限制探针之间的混合，以减少漏光。
entry-screen-space-inspect = 被反射的物体不在相机视野里时，屏幕空间光线追踪就会失败。
entry-light-field-probes-inspect = 光场探针给球面探针加上场景几何，修正漏光，但只适用于静态几何和光照；DDGI 把它扩展到动态场景。
entry-silvennoinen-inspect = Silvennoinen 和 Lehtinen 2017：稀疏探针的动态光照，但动态遮挡物只能很粗糙，探针位置也取自静态几何。
entry-voxel-cone-inspect = 体素锥追踪启发了这项工作；DDGI 存储显式的距离而不是八叉树，避免了它的漏光。
entry-octahedral-inspect = 球面数据用 Cigolle 等人的八面体映射存储：比立方体贴图畸变更小，边界更简单。
entry-storage-inspect = 每个探针在 8 × 8 个八面体 texel 中存辐照度（R11G11B10F），在 16 × 16 个中存距离和距离平方（RG16F）。
entry-atlas-inspect = 每种数据的所有探针打包进一张图集，带复制的边框，双线性过滤不会出现接缝（图 3）。
entry-frame-steps-inspect = 每一帧：从 m 个探针各追踪 n 条光线写入 surfel 缓冲，为 surfel 着色，再把结果混合进探针的 texel。
entry-all-active-inspect = 所有探针每帧都处于活动状态，所以论文的耗时是上界。
entry-previous-frame-inspect = surfel 着色读取上一帧的探针：反弹分摊到多帧，变化平滑混入；代价是光会滞后于突变。
entry-grid-inspect = 探针位于均匀三维网格的顶点，每个轴的数量是 2 的幂，各轴间距各自独立。
entry-cage-inspect = 每个点使用所在网格单元的八个探针；每个房间至少一个完整的单元；人体尺度的场景间距一到两米。
entry-fibonacci-inspect = 每个探针 n 个方向，取自随机旋转的球面 Fibonacci 螺旋，从探针中心发出，所有探针一批处理。
entry-same-rays-inspect = 参考实现每帧以相同的光线数更新每个探针。
entry-surfel-shading-inspect = surfel 用与相机像素相同的例程着色，观察方向指向探针。
entry-eq1-inspect = 公式 1：每个 texel 以 1 − α 的速率混入其光线的辐亮度，权重为 max(0, texel · ray)；α 在 0.85 到 0.98 之间。
entry-cosine-lobe-inspect = texel 按余弦波瓣更新；距离用余弦幂波瓣锐化。
entry-threshold-inspect = 在余弦幂波瓣中权重低于 0.001 的 texel 不更新。
entry-weights-inspect = 查询：取该点所在单元的八个探针，每个按其相对于该点的位置和方向加权（图 6）。
entry-backface-inspect = 柔和的背面检验：法线越背离探针，权重越小。
entry-no-ao-surfels-inspect = 相机像素可选的屏幕空间环境光遮蔽，不用于 surfel 着色。
entry-crush-inspect = 非常低的值（低于范围的 5%）用一条递减曲线压低，因为人眼在暗处能察觉微弱的光。
entry-chebyshev-inspect = 可见性：对探针的距离矩使用 Chebyshev 界，和方差阴影贴图一样。
entry-bias-inspect = 测试点被移开表面：沿法线偏移，并且（正文）朝向探针、（图 6）朝向观察者。
entry-trilinear-inspect = 由该点在单元中的位置得到三线性权重，与其他权重相乘。
entry-fig7-inspect = 图 7：一个只从门照进光的封闭房间；经典探针会漏光，每个权重消除其中一部分。
entry-small-depth-inspect = 有了这些权重，16 × 16 的中等精度距离就能代替 128 × 128 × 6 的立方体贴图。
entry-bounces-inspect = 反弹在多帧中累积，surfel 由上一帧的探针照亮；滞后在静态视图中最明显。
entry-glossy-to-matte-inspect = 在探针看到的表面上，BRDF 的光泽部分加到漫反射部分上。
entry-count-vs-resolution-inspect = 探针数量比探针分辨率更重要；探针太少会产生细微的漏光。
entry-timings-inspect = 表 2：在论文的硬件上，从光线生成到采样每个 pass 的耗时。
entry-formats-inspect = texel 格式：11 位浮点数以更少的存储保持 16 位的保真度。
entry-conclusion-inspect = 结论：没有漏光或漏影；高性能的动态漫反射、光泽和镜面全局光照。
entry-assumption-inspect = 假设：一个点处的光和它看得到的周围探针处的光相似；探针越稀疏，误差越大。
entry-future-inspect = 未来工作：其他光泽路径，以及自适应地选择要更新的探针。
entry-reference-code-inspect = 论文没有给出每个细节和参数：它们在补充材料的参考代码里。
entry-code-fibonacci-inspect = 螺旋：cos θ = 1 − (2i + 1)/n，φ = 2π · frac(i(Φ − 1))。
entry-code-rotation-inspect = 每帧一个随机旋转，随机的轴和角度，所有探针共用。
entry-code-weight-inspect = 光线对辐照度 texel 的权重：max(0, texel · ray)。
entry-code-sharpness-inspect = 光线对距离 texel 的权重：余弦的 depthSharpness 次幂。
entry-code-sharpness-default-inspect = depthSharpness 默认是 50。
entry-code-normalise-inspect = 加权和除以权重之和：texel 取的是加权平均，而不是公式 1 的和。
entry-code-hysteresis-inspect = 新的平均值由 GPU 的混合以 1 − α 混入；旧值保留 α。
entry-code-miss-inspect = 未命中的光线按保存的最长距离计。
entry-code-max-distance-inspect = 保存的最长距离：包围盒尺寸逐轴除以探针数量后的长度的 1.5 倍。
entry-code-bias-inspect = 测试点沿法线移动，再朝观察者移动三倍的距离，偏移量为法线偏移（0.25）。
entry-code-backface-inspect = 背面权重：((n · d + 1) / 2)² + 0.2，从不低于 0.2（包裹的余弦，而不是剔除）。
entry-code-chebyshev-inspect = Chebyshev 界 σ² / (σ² + max(d − μ, 0)²)，其中 σ² = |μ² − E[d²]|。
entry-code-cube-inspect = 界取立方以增强对比；点比平均距离更近时为 1。
entry-code-crush-inspect = 低于 0.2 的权重压为 w³ / 0.04，在乘三线性权重之前。
entry-code-trilinear-inspect = 最后乘上三线性权重。
entry-code-sqrt-inspect = 当 LINEAR_BLENDING 为 0 时，探针的辐照度以平方根混合，之后再平方回来。
entry-code-scale-inspect = 结果乘以 π/2（在 0.85 的能量系数之后）。
entry-code-energy-inspect = 每条光线的辐亮度在混入前乘以 0.95。
entry-code-first-frame-inspect = 第一帧 α 为 0：探针完整采用第一批光线。
entry-code-atlas-inspect = 图集：每个探针一个边长为 side + 2 texel 的图块，每行 x · y 个图块，外加一圈一个 texel 的边。

chapter-1-title = 引言
chapter-2-title = 相关工作
chapter-3-title = 探针网格
chapter-4-title = 探针光线
chapter-5-title = 为 surfel 着色并混合进探针
chapter-6-title = 图集与距离
chapter-7-title = 读取探针：权重
chapter-8-title = 反弹
chapter-9-title = 差异
chapter-10-title = 在这台机器上的实验
chapter-11-title = 结论

mapping-Probe-atlas-engine-name = 每个探针的八面体辐照度（8 × 8）和距离矩（16 × 16），带边框打包进图集（§3，图 3）
mapping-Probe-atlas-exact = 每个探针：辐照度 R11G11B10F 8 × 8，距离和距离平方 RG16F 16 × 16，每种一张图集，一个 texel 的边框，填充到 4 × 4 的写入边界。
mapping-Probe-rays-engine-name = 每个探针在这一帧的 n 条光线，以及每条光线命中的 surfel：它的位置、法线、距离，以及在那里着色得到的辐射度（§4.2–4.3）
mapping-Probe-rays-exact = 每个探针 n 条光线，沿随机旋转的球面 Fibonacci 螺旋分布；每条光线的命中点、距离，以及在其 surfel 上着色得到的辐射度。
mapping-Probe-rays-lab-layout = 光线数 × 探针数个 texel 的 surfel 图像（Rgba32Float）：位置和距离、法线和物体、辐射度；未命中的光线以距离 −1 保存。读数显示所跟随探针的光线及其平均命中距离。
mapping-Texel-update-engine-name = 按公式 1 更新的一个辐照度 texel：它原来的值、它的光线的余弦加权平均、滞后系数 α，以及它更新后的值（§4.4）
mapping-Texel-update-exact = new = α · old + (1 − α) · Σ max(0, n · ω) L / Σ max(0, n · ω)：公式 1 的和除以权重之和，与参考代码相同。
mapping-Texel-update-lab-layout = 这一帧之后读回的 texel，在 CPU 上由这一帧的光线算出的平均值（cpu.rs irradiance_mean），以及由公式 1 反解出的原值（α = 0 时未知）。
mapping-Query-weights-engine-name = 笼子里八个探针在一个点上的权重：背面、Chebyshev 可见性、压低和三线性，以及每个探针在它们总和中的份额（§5.2）
mapping-Query-weights-exact = w = crush(max(10⁻⁶, backface · chebyshev³)) · trilinear，每个探针的份额是 w / Σ w。
mapping-Query-weights-lab-layout = 拾取 pass 在 X 处求值查询，为每个探针写出它的背面和可见性因子、权重、三线性权重和辐照度（ddgiPickOut，每个点 17 个向量）。
mapping-Probe-atlas-lab-layout = 与参考代码相同的图块和边框布局（每个图块 side + 2，外圈一个 texel，没有 4 × 4 填充），两张图集都是 Rgba16Float（WGSL 无法写入 R11G11B10F 或 RG16F 的存储纹理）。
