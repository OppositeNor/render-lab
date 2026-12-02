# Godot Engine: VoxelGI

[English](README.md) | 简体中文

Godot 的 Forward+ 渲染器如何计算 **VoxelGI**（它的烘焙体素全局光照）：从 Godot 源码（4.7.2-stable，提交记录在
[`source-index.json`](../../../source-index.json) 中）读出，并在实验室中按引擎的默认细分跟随实现：书房外围一个 VoxelGI，
6.4 x 3.2 x 6.4 m，细分为 128，因此是一棵 8 层、128 x 64 x 128 个 5 cm 单元的八叉树。房间由 [`bake.rs`](bake.rs) 和
[`sdf.rs`](sdf.rs)（体素化器及其距离变换）烘焙，由 [`storage.rs`](storage.rs) 打包，只做一次，就像编辑器烘焙它那样
（[`world.rs`](world.rs)：房间，以及茶壶的 GI 模式为 Dynamic 时使用的、没有茶壶的房间）。Godot 在运行时所做的一切都在
GPU 上运行，每帧由一个计划调度，与 `GI::VoxelGIInstance::update` 的调度方式相同（[`update.rs`](update.rs)、
[`shaders/voxelgi_passes.wgsl`](../../../shaders/voxelgi_passes.wgsl)）：烘焙的距离场上传到一张 R8 3D 纹理；只有在
Godot 的光源缓存或 VoxelGI 的设置改变时，才上传镜头的光源并运行光照 pass（带阴影步进的直接光和面光源的 LTC 积分、反弹、
每层一次 mip 调度，以及写入 RGBA8 3D 纹理，都只处理被占据的单元）；而只要有动态物体在包围盒内，每帧都从浮点缓冲区重写纹
理，并把该物体在六个视图中绘制、照亮、缩小，再绘入纹理（[`dynamic_gpu.rs`](dynamic_gpu.rs)）。[`light.rs`](light.rs) 和
[`dynamic.rs`](dynamic.rs) 是它们的 CPU 镜像，各自逐行跟随引擎的着色器或 C++ 函数，演示用它们绘制，自检用它们与 GPU 比
较。房间由 [`shaders/voxelgi_shading.wgsl`](../../../shaders/voxelgi_shading.wgsl) 按 Forward+ 的顺序着色：深度预 pass、
场景 pass、一个 compute pass 对每个像素（或在 Godot 的半分辨率下对每个 2 x 2 块）运行屏幕 pass 的 WGSL 移植
（`voxel_gi_compute` 及其两次锥形追踪），然后是不透明 pass 的混合；[`cone.rs`](cone.rs) 是它的 CPU 镜像。自检把 GPU 写入
的纹理（只有面板时、加入额外光源时、以及绘入动态茶壶时）、它的采样器，以及光照 pass、反弹的锥和屏幕 pass 的移植与 CPU 镜
像比较。[`cost.rs`](cost.rs) 统计一次更新和一帧的开销（开销演示）。

## 演示展示的内容

| 按键 | 演示 | 跟随的 Godot 代码 |
|---|---|---|
| 1 | 带 VoxelGI 的房间 | `RenderForwardClustered::_render_scene`，VoxelGI 和 VoxelGIData 的默认值 |
| 2 | 包围盒变成单元 | `Voxelizer::begin_bake` |
| 3 | 一个三角形沿八叉树下降；一个叶节点的 4 x 4 列 | `Voxelizer::_plot_face`、`Geometry3D::triangle_box_overlap` |
| 4 | 一个单元的记录，排序后的数组 | `_fixup_plot`、`_sort`、`get_voxel_gi_octree_cells`、`get_voxel_gi_data_cells` |
| 5 | 距离场 | `Voxelizer::get_sdf_3d_image`、`edt` |
| 6 | 光照 pass | voxel_gi.glsl `MODE_COMPUTE_LIGHT`：`compute_light_at_pos`、`raymarch`、`compute_area_light` |
| 7 | 第二次反弹 | voxel_gi.glsl `MODE_SECOND_BOUNCE` |
| 8 | mip 与纹理 | voxel_gi.glsl `MODE_UPDATE_MIPMAPS`、`MODE_WRITE_TEXTURE` |
| 9 | 动态物体（场景的 GI 在 GPU 上绘入；叠加图形来自 CPU 镜像） | `GI::VoxelGIInstance::update` 的动态路径，voxel_gi.glsl `MODE_DYNAMIC_*` |
| 10 | 一个像素的锥 | gi.glsl `voxel_gi_compute`、`voxel_cone_trace`、`voxel_cone_trace_45_degrees` |
| 11 | 它的开销 | `GI::VoxelGIInstance::update` 的门控和逐层调度；半分辨率下的 `process_gi`；质量开关 |
| 12 | 不透明 pass | scene_forward_clustered.glsl 对 GI 缓冲区的使用 |

每个演示在结构体面板的位置上都有一个**读数**：它展示的记录（逐字列出，附解码后的值），或它这一步的数值，由 CPU 模型计
算。它的**步骤参数**（在停靠栏中）逐步遍历八叉树的各层、一个三角形的下降、一个叶节点的各列、距离变换的各趟、一个光源的各
步及其阴影步进、各个锥及其采样、动态物体的各个视图和缩小图。在表面上**点击**会选中其下的叶单元（`cellX`、`cellY`、
`cellZ`；`scene`，script/logic.lam），在切片画中图上点击会选中该点的单元（`pickSliceCell`，script/logic.lam，以及它的故
事运行的 `marchCone` 动作）。被房间中物体挡住的单元点会变暗，因为叠加图形本身没有深度测试。

## 发现

从代码中读出（标注处在实验室的移植上测量）：

- **只有一个 VoxelGI 时，边缘淡出会被抵消。** `voxel_gi_compute` 用一个淡出系数给光照加权，它在包围盒中心为 1、在各面上
  为 0，但 `process_gi` 用淡出系数之和去除各项总和，因此只有一个包围盒时淡出被抵消；只有恰好位于某个面上的像素（淡出为
  0）得不到任何光照（gi.glsl，由自检测量）。
- **位于单元边界上的平面可能从烘焙中丢失。** 在实验室 `triangle_box_overlap` 的 f32 移植中，房间的后墙和左墙恰好位于单元
  边界上，被它们接触的两个单元都拒绝，没有烘焙进任何叶节点；实验室把包围盒偏移了四分之一个单元。某个 Godot 构建是否丢弃
  它们取决于同样的舍入。
- **父节点不保留颜色。** `_fixup_plot` 把父节点的反照率、自发光和法线清零；粗层级的光照只来自 GPU 的 mip pass。
- **面光源在光照 pass 中没有阴影**（`compute_area_light` 没有步进），它们的 LTC 积分在使用时没有除以 2 pi。
- **反弹的锥没有边界测试**（它被注释掉了）；在实验室的房间中，一个地板单元的锥走了十一步，结束时三分之二不透明（测量）。
- **GPU 的距离场 pass 被编译排除**（`voxel_gi_allocate_data` 中的 `#if 0`）；使用的是烘焙的 CPU 距离场。
- **`normal.length() > 0.5` 总是为真**（gi.glsl）：GLSL 中向量的 `.length()` 方法返回的是分量个数。
- **调试光照视图**缺少一次赋值（`color_interp.xyz *params.dynamic_range;`），因此它显示的是除以动态范围后的光照。
- **偏移的默认值不同：** VoxelGIData 的是 1.5，渲染服务器的是 1.4（`gi.h`）；从不调用 `set_bias` 的资源以 1.4 运行（读
  出，未测试）。
- **仅用于天空的方向光**在上传循环中以 `light_count--` 跳过，留下一个过时的槽位，着色器仍会计算它，同时丢掉最后一个光
  源；**动态 pass 的光源数**没有被限制在缓冲区的 32 以内；烘焙模式为 Static 或 Dynamic、原点在包围盒内的方向光可能被上传
  两次（作为配对光源和作为方向光；BVH 的零尺寸重叠测试未读）。
- **未使用的推送常量：** `aniso_strength`、`emission_scale`、`stack_size` 从未被读取。
- **8× MSAA 下的 `resolve_gi` 保留了错误的一半。** 它在八个采样的每一半中找出深度被最少采样共享的那个采样，然后
  `mix(best_index0, best_index1, min_f0 < min_f1)` 在前一半的计数较小时选择后一半的采样，与“最稀有”相反（resolve.glsl；
  读出，实验室按原样移植）。
- **材质 pass 的法线没有按编码方式解码：** 它写为 `encode24(normal) * 0.5 + 0.5`，被 `MODE_DYNAMIC_LIGHTING` 读回为
  `xyz * 2 - 1`；`encode24` 只沿法线自身方向缩放它，因此随后的归一化恢复了它的方向（scene_forward_clustered.glsl、
  voxel_gi.glsl）。

## 实验室的简化

- 房间的材质是纯色（没有纹理，没有 UV），因此烘焙的材质表各只有一种颜色。
- 包围盒偏移了四分之一个单元（见上）。
- 天花板面板代表一个同样大小的 AreaLight3D（范围 10 m，衰减 2），它的网格不参与烘焙；光照演示加入一个带阴影的
  OmniLight3D。
- 深度预 pass 只写深度；其后的场景 pass 写入 Godot 的法线-粗糙度缓冲区（RGBA8，粗糙度取自物体，动态物体则镜像写入），旁
  边是实验室的直接光和供合成使用的全精度法线；GI pass 在 `resolve_gi` 选中的 MSAA 采样上读取它们（Godot 先把该采样复制出
  来），不透明 pass 与环境的混合是一个遍历各采样的 compute pass。没有标签缓冲区（只有一个 VoxelGI）。使用 MSAA 时，
  Godot 的不透明 pass 先把 GI 的读取移到法线最接近的相邻位置（`gi_upscale_for_msaa`）；实验室的合成不做这一步，在像素中
  心双线性读取缓冲区。
- 环境的环境光和反射是实验室的天空（它的光照强度；反射是按粗糙度散开的九个方向的平均），不是 Godot 的辐射度贴图；反射由
  实验室的环境 BRDF 拟合加权。
- 动态物体由实验室的程序光栅 pass 绘制（它的网格、一次深度测试、五个颜色目标），不是 Godot 的材质管线：它的材质是物体的
  纯色、粗糙度和自发光。Godot 的十二张动态图在这里是一张光照图像和一张深度图像的十二个 mip，每个 mip 与其对应图的尺寸相
  同；每张图的推送常量作为缓冲区中的一条记录上传（实验室的调度参数只有十六个字）。CPU 镜像（dynamic.rs）不做绘制，而是穿
  过每个纹素的列投射一条射线，并保持其图不翻转；演示的点和画中图由它绘制。
- 法线-粗糙度缓冲区和动态图中的法线被缩放到接触单位立方体，不使用 Godot 的最佳拟合表（`encode24` 的
  `best_fit_normal_texture`），这只改变它们的 8 位舍入。
- 两次烘焙（房间，以及没有茶壶的房间）从一开始就放在着色的数据缓冲区中；演示切换时，计划上传所显示那次烘焙的距离场并照亮
  它的单元，就像 Godot 在 VoxelGI 的数据改变时所做的那样。
- 额外点光源在场景 pass 中的直接光是实验室的（Godot 的点光源衰减和余弦项，由实验室的光线追踪产生阴影）；在 VoxelGI 的光
  照 pass 中则是 Godot 的。
- 实验室的直接光是它自己的（面板的解析积分加光线追踪阴影），不是 Godot 的前向光源。

## 文件

| 文件 | 内容 |
|---|---|
| `mod.rs` | `Investigation`、它的场景着色、场景点击 |
| `bake.rs` | 体素化器：边界、三角形-包围盒测试、八叉树下降、叶节点采样、排序、修正 |
| `sdf.rs` | 距离场 |
| `storage.rs` | 记录、RGB9E5、光照纹理及其采样 |
| `light.rs` | 光照、mip、写入和反弹 pass（CPU 镜像） |
| `update.rs` | 程序的计划：每帧的上传、光照 pass 和动态物体，按 Godot 的顺序 |
| `dynamic_gpu.rs` | 动态物体的视图及其图的记录，供计划使用 |
| `cost.rs` | 统计一次更新和一帧的开销 |
| `dynamic.rs` | 动态物体路径 |
| `cone.rs` | 屏幕 pass（WGSL 移植的 CPU 镜像） |
| `world.rs` | 实验室的 VoxelGI、它的光源、它的变体、着色数据 |
| `demos.rs`、`shot.rs`、`controls.rs`、`values.rs`、`actions.rs` | 演示、它们的数值、停靠栏、动作 |
| `selftest.rs` | 检查 |
| `source_index.py` | 从源码检出写出 `source-index.json` |

## 验证

```sh
cargo run --release -- --package godot_voxelgi selftest --report /tmp/voxelgi.json
python3 packages/godot_voxelgi/src/godot/voxelgi/source_index.py
python3 tools/video/build.py --package godot_voxelgi --snapshots-only
python3 tools/video/build.py --package godot_voxelgi
```
